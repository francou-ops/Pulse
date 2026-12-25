use crate::media::{OsMediaAction, OsMediaController};
use crate::models::{PlaybackState, RepeatMode, Song, StreamingQuality};
use crate::subsonic::SubsonicClient;
use rand::Rng;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::fs::File;
use std::future::Future;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::pin::Pin;
use tokio::io::AsyncWriteExt;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

pub type ProviderResult<'a, T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send + 'a>>;

pub trait PlaybackProvider: Send + Sync {
    fn account(&self) -> &str;
    fn downloads(&self) -> Option<Arc<crate::downloads::DownloadStore>>;
    fn open_audio<'a>(&'a self, id: &'a str, quality: &'a StreamingQuality) -> ProviderResult<'a, reqwest::Response>;
    fn scrobble<'a>(&'a self, id: &'a str, submission: bool) -> ProviderResult<'a, ()>;
    fn fetch_cover_art<'a>(&'a self, id: &'a str, size: u32) -> ProviderResult<'a, (Vec<u8>, String)>;
}

impl PlaybackProvider for SubsonicClient {
    fn account(&self) -> &str { &self.account }
    fn downloads(&self) -> Option<Arc<crate::downloads::DownloadStore>> { Some(self.downloads.clone()) }
    fn open_audio<'a>(&'a self, id: &'a str, quality: &'a StreamingQuality) -> ProviderResult<'a, reqwest::Response> {
        Box::pin(self.open_audio(id, quality))
    }
    fn scrobble<'a>(&'a self, id: &'a str, submission: bool) -> ProviderResult<'a, ()> {
        Box::pin(self.scrobble(id, submission))
    }
    fn fetch_cover_art<'a>(&'a self, id: &'a str, size: u32) -> ProviderResult<'a, (Vec<u8>, String)> {
        Box::pin(self.fetch_cover_art(id, size))
    }
}

#[derive(Clone)]
struct AudioFile {
    file: Arc<File>,
    transfer: Option<Arc<Transfer>>,
}

struct Transfer {
    length: Option<u64>,
    state: Mutex<TransferState>,
    changed: Condvar,
}

#[derive(Default)]
struct TransferState {
    available: u64,
    result: Option<Result<(), String>>,
}

impl Transfer {
    fn wait_for(&self, offset: u64) -> io::Result<u64> {
        let state = self.state.lock().map_err(|error| io::Error::other(error.to_string()))?;
        let state = self.changed.wait_while(state, |state|
            state.available <= offset && state.result.is_none()).map_err(|error| io::Error::other(error.to_string()))?;
        if state.available <= offset {
            if let Some(Err(error)) = &state.result {
                return Err(io::Error::other(error.clone()));
            }
        }
        Ok(state.available)
    }
}

struct AudioReader {
    file: AudioFile,
    offset: u64,
}

impl Read for AudioReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() { return Ok(0); }
        let length = if let Some(transfer) = &self.file.transfer {
            let available = transfer.wait_for(self.offset)?;
            buffer.len().min(available.saturating_sub(self.offset) as usize)
        } else { buffer.len() };
        #[cfg(unix)]
        let count = std::os::unix::fs::FileExt::read_at(&*self.file.file, &mut buffer[..length], self.offset)?;
        #[cfg(windows)]
        let count = std::os::windows::fs::FileExt::seek_read(&*self.file.file, &mut buffer[..length], self.offset)?;
        self.offset += count as u64;
        Ok(count)
    }
}

impl Seek for AudioReader {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.offset = match position {
            SeekFrom::Start(offset) => Some(offset),
            SeekFrom::Current(delta) => self.offset.checked_add_signed(delta),
            SeekFrom::End(delta) => {
                let length = match &self.file.transfer {
                    Some(transfer) => match transfer.length {
                        Some(length) => length,
                        None => transfer.wait_for(u64::MAX)?,
                    },
                    None => self.file.file.metadata()?.len(),
                };
                length.checked_add_signed(delta)
            },
        }.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid audio offset"))?;
        Ok(self.offset)
    }
}

impl AudioFile {
    fn decoder(&self) -> Result<Decoder<BufReader<AudioReader>>, rodio::decoder::DecoderError> {
        Decoder::new(BufReader::with_capacity(32 * 1024, AudioReader { file: self.clone(), offset: 0 }))
    }
}

// Native FLAC begins with its fixed-size STREAMINFO block. Read only that header.
fn apply_flac_format(bytes: &AudioFile, song: Option<&mut Song>) -> Option<Duration> {
    let song = song?;
    let mut header = [0u8; 42];
    let mut reader = AudioReader { file: bytes.clone(), offset: 0 };
    reader.read_exact(&mut header).ok()?;
    let (rate, depth, samples) = flac_stream_info(&header)?;
    song.suffix = Some("flac".into());
    song.sampling_rate = Some(rate);
    song.bit_depth = Some(depth);
    (samples > 0).then(|| Duration::from_secs_f64(samples as f64 / f64::from(rate)))
}

fn flac_stream_info(header: &[u8; 42]) -> Option<(u32, u32, u64)> {
    if &header[..4] != b"fLaC" || header[4] & 0x7f != 0 || header[5..8] != [0, 0, 34] {
        return None;
    }
    let rate = (u32::from(header[18]) << 12)
        | (u32::from(header[19]) << 4) | (u32::from(header[20]) >> 4);
    let depth = ((u32::from(header[20]) & 1) << 4) | (u32::from(header[21]) >> 4);
    let samples = (u64::from(header[21] & 0x0f) << 32)
        | u64::from(u32::from_be_bytes([header[22], header[23], header[24], header[25]]));
    (rate > 0).then_some((rate, depth + 1, samples))
}

#[cfg(test)]
mod regressions {
    use super::flac_stream_info;

    #[test]
    fn reads_sample_rate_and_depth_from_flac_stream_info() {
        let mut header = [0; 42];
        header[..8].copy_from_slice(b"fLaC\x80\x00\x00\x22");
        let rate_and_depth = (44_100u32 << 12) | (1 << 9) | (15 << 4);
        header[18..22].copy_from_slice(&rate_and_depth.to_be_bytes());
        header[22..26].copy_from_slice(&882_000u32.to_be_bytes());
        assert_eq!(flac_stream_info(&header), Some((44_100, 16, 882_000)));
        header[0] = b'X';
        assert_eq!(flac_stream_info(&header), None);
    }
}

fn volume_gain(volume: f32) -> f32 {
    if volume <= 0.0 { 0.0 } else { 10.0_f32.powf((volume - 1.0) * 1.8) }
}

struct AudioData {
    bytes: AudioFile,
    label: String,
}

pub enum AudioCommand {
    CoverReady(u64, String),
    PreferOffline(bool),
    SetClient(Option<Arc<dyn PlaybackProvider>>),
    SetQuality(StreamingQuality),
    ReloadCurrentWithQuality(StreamingQuality),
    SetScrobbleEnabled(bool),
    PlayQueue { songs: Vec<Song>, start_index: usize, position: Option<f64>, original: bool, paused: bool, offline_only: bool },
    PlayQueueIndex(usize),
    Enqueue(Song),
    EnqueueMany(Vec<Song>),
    PlayNextMany(Vec<Song>),
    TogglePause,
    Pause,
    Resume,
    Next,
    Prev,
    Seek(f64),
    SeekLyric { song_id: String, seconds: f64 },
    SetVolume(f32),
    SetShuffle(bool),
    SetRepeat(RepeatMode),
    RemoveFromQueue(usize),
    MoveQueueItem { from: usize, to: usize },
    ClearQueue,
    UpdateSongStarred { song_id: String, starred: bool },
}

#[derive(Clone)]
pub struct AudioEngine {
    tx: mpsc::UnboundedSender<AudioCommand>,
    state: Arc<Mutex<PlaybackState>>,
}

impl AudioEngine {
    pub fn new(
        artwork_cache: Arc<crate::cache::DiskCache>,
        emit_state: impl Fn(&PlaybackState) + Send + 'static,
        prefer: bool, initial_volume: f32, initial_quality: StreamingQuality,
    ) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<AudioCommand>();
        let initial_state = PlaybackState {
            volume: initial_volume.clamp(0.0, 1.0),
            quality_label: initial_quality.display_label().to_string(),
            ..Default::default()
        };
        let state = Arc::new(Mutex::new(initial_state));

        let tx_cover = tx.clone();
        let tx_media = tx.clone();
        let state_thread = Arc::clone(&state);

        thread::Builder::new()
            .name("pulse-audio".to_string())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(_) => return,
                };

                let mut media = OsMediaController::new(move |action| {
                    let _ = match action {
                        OsMediaAction::Play => tx_media.send(AudioCommand::Resume),
                        OsMediaAction::Pause => tx_media.send(AudioCommand::Pause),
                        OsMediaAction::Toggle => tx_media.send(AudioCommand::TogglePause),
                        OsMediaAction::Next => tx_media.send(AudioCommand::Next),
                        OsMediaAction::Previous => tx_media.send(AudioCommand::Prev),
                        OsMediaAction::SeekTo(secs) => tx_media.send(AudioCommand::Seek(secs)),
                    };
                });

                let mut stream_pair: Option<(OutputStream, OutputStreamHandle)> = None;
                let mut sink: Option<Sink> = None;

                let mut client: Option<Arc<dyn PlaybackProvider>> = None;
                let mut quality = initial_quality;
                let prefer_offline = std::cell::Cell::new(prefer);
                let force_server = std::cell::Cell::new(false);
                let offline_only = std::cell::Cell::new(false);
                let mut scrobble_enabled = true;

                let mut current_bytes: Option<(String, AudioFile)> = None;
                let mut prefetched: Option<(String, AudioData)> = None;
                let mut pending_prefetch: Option<tokio::sync::oneshot::Receiver<Result<(String, AudioData), String>>> = None;

                let mut track_start_offset: f64 = 0.0;
                let mut track_play_instant: Option<Instant> = None;
                let mut scrobbled_current = false;
                let mut last_emit = Instant::now();
                let mut last_media_push = Instant::now();
                let mut last_now_playing = Instant::now();
                let mut pending_quality_swap: Option<(u64, f64, bool)> = None;

                // Channel for async audio fetch results
                let (fetch_tx, mut fetch_rx) =
                    mpsc::unbounded_channel::<(u64, String, Result<AudioData, String>)>();
                let mut load_generation: u64 = 0;

                let ensure_sink =
                    |stream_pair: &mut Option<(OutputStream, OutputStreamHandle)>,
                     sink: &mut Option<Sink>,
                     vol: f32|
                     -> Result<(), String> {
                        if stream_pair.is_none() {
                            let pair = OutputStream::try_default()
                                .map_err(|e| format!("No se pudo abrir el dispositivo de audio: {e}"))?;
                            *stream_pair = Some(pair);
                        }
                        if sink.is_none() {
                            if let Some((_, handle)) = stream_pair.as_ref() {
                                let new_sink = Sink::try_new(handle)
                                    .map_err(|e| format!("Error creando sink de audio: {e}"))?;
                                new_sink.set_volume(volume_gain(vol));
                                *sink = Some(new_sink);
                            }
                        }
                        Ok(())
                    };

                let current_position = |st: &PlaybackState,
                                        offset: f64,
                                        play_instant: Option<Instant>|
                 -> f64 {
                    let raw = if st.is_playing {
                        offset
                            + play_instant
                                .map(|i| i.elapsed().as_secs_f64())
                                .unwrap_or(0.0)
                    } else {
                        offset
                    };
                    if st.duration_secs > 0.0 {
                        raw.clamp(0.0, st.duration_secs)
                    } else {
                        raw.max(0.0)
                    }
                };

                let start_loading_current =
                    |st: &mut PlaybackState,
                     client: &Option<Arc<dyn PlaybackProvider>>,
                     quality: &StreamingQuality,
                     load_generation: &mut u64,
                     fetch_tx: &mpsc::UnboundedSender<(u64, String, Result<AudioData, String>)>,
                     prefetched: &mut Option<(String, AudioData)>,
                     sink: &mut Option<Sink>,
                     stream_pair: &mut Option<(OutputStream, OutputStreamHandle)>,
                     current_bytes: &mut Option<(String, AudioFile)>,
                     track_start_offset: &mut f64,
                     track_play_instant: &mut Option<Instant>,
                     scrobbled_current: &mut bool,
                     media: &mut OsMediaController,
                     scrobble_enabled: bool,
                     rt: &tokio::runtime::Runtime| {
                        let quality = if force_server.get() { &StreamingQuality::Original } else { quality };
                        let Some(song) = st.queue.get(st.queue_index).cloned() else {
                            st.current_song = None;
                            st.is_playing = false;
                            st.is_loading = false;
                            st.position_secs = 0.0;
                            st.duration_secs = 0.0;
                            *track_start_offset = 0.0;
                            *track_play_instant = None;
                            media.update_metadata(None, None);
                            emit_state(st);
                            return;
                        };

                        *load_generation = load_generation.wrapping_add(1);
                        let gen = *load_generation;
                        *current_bytes = None;
                        st.current_song = Some(song.clone());
                        st.position_secs = 0.0;
                        st.duration_secs = song.duration as f64;
                        st.error = None;
                        *track_start_offset = 0.0;
                        *track_play_instant = None;
                        *scrobbled_current = false;
                        media.update_metadata(Some(&song), None);
                        #[cfg(not(any(target_os = "android", target_os = "ios")))]
                        if let (Some(c),Some(cid)) = (client.clone(),song.cover_art.clone()) {
                            let cache = artwork_cache.clone();
                            let ready = tx_cover.clone();
                            rt.spawn(async move {
                                let key = format!("{}_{cid}_320",c.account());
                                if cache.cover_url(&key).is_none() {
                                    if let Ok((bytes,mime)) = c.fetch_cover_art(&cid,320).await {
                                        cache.store_cover_file(&key, &bytes, &mime);
                                    }
                                }
                                if let Some(url) = cache.cover_url(&key) {
                                    let _ = ready.send(AudioCommand::CoverReady(gen,url));
                                }
                            });
                        }

                        if let Some(s) = sink.as_ref() {
                            s.stop();
                        }
                        *sink = None;

                        // Check single-slot prefetch cache for instant gapless transition
                        if let Some((ref pid, AudioData{ref bytes, label})) = prefetched.take() {
                            if pid == &song.id {
                                if ensure_sink(stream_pair, sink, st.volume).is_ok() {
                                    if let Some(s) = sink.as_ref() {
                                        if let Ok(decoder) = bytes.decoder() {
                                            if let Some(dur) = apply_flac_format(bytes, st.current_song.as_mut())
                                                .or_else(|| decoder.total_duration()) {
                                                st.duration_secs = dur.as_secs_f64();
                                            }
                                            s.append(decoder);
                                            s.play();
                                            *current_bytes = Some((song.id.clone(), bytes.clone()));
                                            st.quality_label = label;
                                            st.is_loading = false;
                                            st.is_playing = true;
                                            *track_play_instant = Some(Instant::now());
                                            media.update_playback(true, 0.0);
                                            if scrobble_enabled {
                                                if let Some(c) = client.clone() {
                                                    let sid = song.id.clone();
                                                    rt.spawn(async move {
                                                        let _ = c.scrobble(&sid, false).await;
                                                    });
                                                }
                                            }
                                            emit_state(st);
                                            return;
                                        }
                                    }
                                }
                            }
                        }

                        let Some(c) = client.clone() else {
                            st.is_loading = false;
                            st.is_playing = false;
                            st.error = Some("No hay conexión con el servidor".to_string());
                            emit_state(st);
                            return;
                        };

                        st.quality_label = quality.display_label().to_string();
                        st.is_loading = true;
                        st.is_playing = false;
                        emit_state(st);

                        let tx_res = fetch_tx.clone();
                        let song_id = song.id.clone();
                        let q = quality.clone();
                        let strict = offline_only.get();
                        let local = (!force_server.get() && (prefer_offline.get() || strict)).then(|| c.downloads()).flatten();
                        rt.spawn(async move {
                            let res = load_audio(local, c, &song_id, &q, strict).await;
                            let _ = tx_res.send((gen, song_id, res));
                        });
                    };

                let spawn_prefetch =
                    |st: &PlaybackState,
                     client: &Option<Arc<dyn PlaybackProvider>>,
                     quality: &StreamingQuality,
                     pending_prefetch: &mut Option<
                        tokio::sync::oneshot::Receiver<Result<(String, AudioData), String>>,
                    >,
                     rt: &tokio::runtime::Runtime| {
                        let Some(next_idx) = next_queue_index(st, false) else {
                            return;
                        };
                        let Some(next_song) = st.queue.get(next_idx) else {
                            return;
                        };
                        let Some(c) = client.clone() else {
                            return;
                        };
                        let sid = next_song.id.clone();
                        let q = if force_server.get() { StreamingQuality::Original } else { quality.clone() };
                        let (otx, orx) = tokio::sync::oneshot::channel();
                        *pending_prefetch = Some(orx);
                        let strict = offline_only.get();
                        let local = (!force_server.get() && (prefer_offline.get() || strict)).then(|| c.downloads()).flatten();
                        rt.spawn(async move {
                            let res = load_audio(local, c, &sid, &q, strict).await.map(|b| (sid, b));
                            let _ = otx.send(res);
                        });
                    };

                rt.block_on(async {
                    let mut tick = tokio::time::interval(Duration::from_millis(120));
                    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

                    loop {
                        tokio::select! {
                            Some(cmd) = rx.recv() => {
                                let Ok(mut st) = state_thread.lock() else { continue; };
                                match cmd {
                                    AudioCommand::CoverReady(gen,url) => {
                                        if gen == load_generation {media.update_metadata(st.current_song.as_ref(),Some(&url));}
                                    }
                                    AudioCommand::PreferOffline(value) => {
                                        prefer_offline.set(value);
                                        prefetched = None;
                                        pending_prefetch = None;
                                    }
                                    AudioCommand::SetClient(c) => {
                                        client = c;
                                    }
                                    AudioCommand::SetQuality(q) => {
                                        force_server.set(false);
                                        quality = q;
                                        prefetched = None;
                                        pending_prefetch = None;
                                        if st.current_song.is_none() {
                                            st.quality_label = quality.display_label().to_string();
                                            emit_state(&st);
                                        }
                                    }
                                    AudioCommand::ReloadCurrentWithQuality(q) => {
                                        force_server.set(false);
                                        offline_only.set(false);
                                        quality = q.clone();
                                        prefetched = None;
                                        pending_prefetch = None;
                                        if let (Some(c), Some(ref song)) = (client.clone(), st.current_song.clone()) {
                                            load_generation = load_generation.wrapping_add(1);
                                            let gen = load_generation;
                                            let pos = current_position(&st, track_start_offset, track_play_instant);
                                            let was_playing = st.is_playing || (st.is_loading && current_bytes.is_none());
                                            pending_quality_swap = Some((gen, pos, was_playing));
                                            st.is_loading = true;
                                            emit_state(&st);

                                            let tx_res = fetch_tx.clone();
                                            let sid = song.id.clone();
                                            rt.spawn(async move {
                                                let res = load_audio(None,c,&sid,&q,false).await;
                                                let _ = tx_res.send((gen, sid, res));
                                            });
                                        } else {
                                            st.quality_label = quality.display_label().to_string();
                                            emit_state(&st);
                                        }
                                    }
                                    AudioCommand::SetScrobbleEnabled(enabled) => {
                                        scrobble_enabled = enabled;
                                    }
                                    AudioCommand::PlayQueue { songs, start_index, position, original, paused, offline_only: strict } => {
                                        if songs.is_empty() {
                                            continue;
                                        }
                                        st.queue = songs;
                                        st.queue_index = start_index.min(st.queue.len() - 1);
                                        prefetched = None;
                                        pending_prefetch = None;
                                        offline_only.set(strict);
                                        force_server.set(original && !strict);
                                        let requested = if original { &StreamingQuality::Original } else { &quality };
                                        start_loading_current(
                                            &mut st, &client, requested, &mut load_generation,
                                            &fetch_tx, &mut prefetched, &mut sink, &mut stream_pair,
                                            &mut current_bytes, &mut track_start_offset,
                                            &mut track_play_instant, &mut scrobbled_current,
                                            &mut media, scrobble_enabled, &rt,
                                        );
                                        pending_quality_swap = position.filter(|v| v.is_finite() && *v >= 0.0)
                                            .or_else(|| paused.then_some(0.0))
                                            .map(|v| (load_generation, v, !paused));
                                    }
                                    AudioCommand::PlayQueueIndex(idx) => {
                                        if idx < st.queue.len() {
                                            st.queue_index = idx;
                                            prefetched = None;
                                            pending_prefetch = None;
                                            start_loading_current(
                                                &mut st, &client, &quality, &mut load_generation,
                                                &fetch_tx, &mut prefetched, &mut sink, &mut stream_pair,
                                                &mut current_bytes, &mut track_start_offset,
                                                &mut track_play_instant, &mut scrobbled_current,
                                                &mut media, scrobble_enabled, &rt,
                                            );
                                        }
                                    }
                                    AudioCommand::Enqueue(song) => {
                                        st.queue.push(song);
                                        emit_state(&st);
                                    }
                                    AudioCommand::EnqueueMany(songs) => {
                                        if !songs.is_empty() {
                                            st.queue.extend(songs);
                                            emit_state(&st);
                                        }
                                    }
                                    AudioCommand::PlayNextMany(songs) => {
                                        if !songs.is_empty() {
                                            if st.queue.is_empty() {
                                                st.queue = songs;
                                                st.queue_index = 0;
                                                prefetched = None;
                                                pending_prefetch = None;
                                                start_loading_current(
                                                    &mut st, &client, &quality, &mut load_generation,
                                                    &fetch_tx, &mut prefetched, &mut sink, &mut stream_pair,
                                                    &mut current_bytes, &mut track_start_offset,
                                                    &mut track_play_instant, &mut scrobbled_current,
                                                    &mut media, scrobble_enabled, &rt,
                                                );
                                            } else {
                                                let insert_at = (st.queue_index + 1).min(st.queue.len());
                                                for (offset, song) in songs.into_iter().enumerate() {
                                                    st.queue.insert(insert_at + offset, song);
                                                }
                                                prefetched = None;
                                                pending_prefetch = None;
                                                emit_state(&st);
                                            }
                                        }
                                    }
                                    command @ (AudioCommand::TogglePause | AudioCommand::Resume) => {
                                        if st.is_loading { continue; }
                                        if st.is_playing {
                                            if matches!(command, AudioCommand::Resume) { continue; }
                                            if let Some(s) = sink.as_ref() {
                                                s.pause();
                                            }
                                            track_start_offset = current_position(&st, track_start_offset, track_play_instant);
                                            track_play_instant = None;
                                            st.is_playing = false;
                                            st.position_secs = track_start_offset;
                                            media.update_playback(false, st.position_secs);
                                            emit_state(&st);
                                        } else if st.current_song.is_some() {
                                            if let Some(s) = sink.as_ref() {
                                                s.play();
                                                track_play_instant = Some(Instant::now());
                                                st.is_playing = true;
                                                media.update_playback(true, st.position_secs);
                                                if scrobble_enabled {
                                                    if let (Some(c), Some(ref song)) = (client.clone(), &st.current_song) {
                                                        let sid = song.id.clone();
                                                        last_now_playing = Instant::now();
                                                        rt.spawn(async move {
                                                            let _ = c.scrobble(&sid, false).await;
                                                        });
                                                    }
                                                }
                                                emit_state(&st);
                                            } else if !st.queue.is_empty() {
                                                if st.error.is_none() && st.position_secs >= st.duration_secs {
                                                    if let Some((id, bytes)) = current_bytes.take() {
                                                        prefetched = Some((id, AudioData { bytes, label: st.quality_label.clone() }));
                                                    }
                                                }
                                                start_loading_current(
                                                    &mut st, &client, &quality, &mut load_generation,
                                                    &fetch_tx, &mut prefetched, &mut sink, &mut stream_pair,
                                                    &mut current_bytes, &mut track_start_offset,
                                                    &mut track_play_instant, &mut scrobbled_current,
                                                    &mut media, scrobble_enabled, &rt,
                                                );
                                            }
                                        }
                                    }
                                    AudioCommand::Pause => {
                                        if st.is_playing {
                                            if let Some(s) = sink.as_ref() {
                                                s.pause();
                                            }
                                            track_start_offset = current_position(&st, track_start_offset, track_play_instant);
                                            track_play_instant = None;
                                            st.is_playing = false;
                                            st.position_secs = track_start_offset;
                                            media.update_playback(false, st.position_secs);
                                            emit_state(&st);
                                        }
                                    }
                                    AudioCommand::Next => {
                                        if let Some(next_idx) = next_queue_index(&st, true) {
                                            st.queue_index = next_idx;
                                            start_loading_current(
                                                &mut st, &client, &quality, &mut load_generation,
                                                &fetch_tx, &mut prefetched, &mut sink, &mut stream_pair,
                                                &mut current_bytes, &mut track_start_offset,
                                                &mut track_play_instant, &mut scrobbled_current,
                                                &mut media, scrobble_enabled, &rt,
                                            );
                                        } else {
                                            if let Some(s) = sink.as_ref() { s.stop(); }
                                            *(&mut sink) = None;
                                            st.is_playing = false;
                                            track_play_instant = None;
                                            track_start_offset = 0.0;
                                            st.position_secs = 0.0;
                                            media.update_playback(false, 0.0);
                                            emit_state(&st);
                                        }
                                    }
                                    AudioCommand::Prev => {
                                        let pos = current_position(&st, track_start_offset, track_play_instant);
                                        if pos > 3.5 || st.queue_index == 0 {
                                            // Restart current track
                                            if let Some((_, ref bytes)) = current_bytes {
                                                if ensure_sink(&mut stream_pair, &mut sink, st.volume).is_ok() {
                                                    if let Some(s) = sink.as_ref() { s.stop(); }
                                                    *(&mut sink) = None;
                                                    if ensure_sink(&mut stream_pair, &mut sink, st.volume).is_ok() {
                                                        if let Some(s) = sink.as_ref() {
                                                            if let Ok(decoder) = bytes.decoder() {
                                                                s.append(decoder);
                                                                if st.is_playing {
                                                                    s.play();
                                                                    track_play_instant = Some(Instant::now());
                                                                } else {
                                                                    s.pause();
                                                                    track_play_instant = None;
                                                                }
                                                                track_start_offset = 0.0;
                                                                st.position_secs = 0.0;
                                                                media.update_playback(st.is_playing, 0.0);
                                                                emit_state(&st);
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        } else if !st.queue.is_empty() {
                                            st.queue_index = st.queue_index.saturating_sub(1);
                                            prefetched = None;
                                            pending_prefetch = None;
                                            start_loading_current(
                                                &mut st, &client, &quality, &mut load_generation,
                                                &fetch_tx, &mut prefetched, &mut sink, &mut stream_pair,
                                                &mut current_bytes, &mut track_start_offset,
                                                &mut track_play_instant, &mut scrobbled_current,
                                                &mut media, scrobble_enabled, &rt,
                                            );
                                        }
                                    }
                                    command @ (AudioCommand::Seek(_) | AudioCommand::SeekLyric { .. }) => {
                                        let (target, restart_finished) = match command {
                                            AudioCommand::Seek(target) => (target, false),
                                            AudioCommand::SeekLyric { song_id, seconds } => {
                                                if st.current_song.as_ref().is_none_or(|song| song.id != song_id) {
                                                    continue;
                                                }
                                                let finished = !st.is_playing
                                                    && st.duration_secs > 0.0
                                                    && st.position_secs >= st.duration_secs;
                                                (seconds, finished)
                                            }
                                            _ => unreachable!(),
                                        };
                                        if !target.is_finite() || st.is_loading { continue; }
                                        let clamped = if st.duration_secs > 0.0 {
                                            target.clamp(0.0, (st.duration_secs - 0.2).max(0.0))
                                        } else {
                                            target.max(0.0)
                                        };
                                        let target_dur = Duration::from_secs_f64(clamped);

                                        // 1) Try native live seek on the active sink first (instant, zero glitch)
                                        let live_seek_ok = if let Some(s) = sink.as_ref() {
                                            !s.empty() && s.try_seek(target_dur).is_ok()
                                        } else {
                                            false
                                        };

                                        if live_seek_ok {
                                            track_start_offset = clamped;
                                            if restart_finished {
                                                if let Some(sink) = sink.as_ref() {
                                                    sink.play();
                                                }
                                                st.is_playing = true;
                                            }
                                            if st.is_playing {
                                                track_play_instant = Some(Instant::now());
                                            }
                                            st.position_secs = clamped;
                                            media.update_playback(st.is_playing, clamped);
                                            emit_state(&st);
                                        } else if let Some((_, ref bytes)) = current_bytes {
                                            // 2) Recreate decoder and seek with fallback to skip_duration
                                            let should_play = st.is_playing || restart_finished;
                                            if let Some(s) = sink.as_ref() {
                                                s.stop();
                                            }
                                            *(&mut sink) = None;
                                            if ensure_sink(&mut stream_pair, &mut sink, st.volume).is_ok() {
                                                if let Some(s) = sink.as_ref() {
                                                    if let Ok(mut decoder) = bytes.decoder() {
                                                        if decoder.try_seek(target_dur).is_ok() {
                                                            s.append(decoder);
                                                        } else {
                                                            s.append(decoder.skip_duration(target_dur));
                                                        }
                                                        if should_play {
                                                            s.play();
                                                            track_play_instant = Some(Instant::now());
                                                        } else {
                                                            s.pause();
                                                            track_play_instant = None;
                                                        }
                                                        track_start_offset = clamped;
                                                        st.position_secs = clamped;
                                                        st.is_playing = should_play;
                                                        media.update_playback(should_play, clamped);
                                                        emit_state(&st);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    AudioCommand::SetVolume(vol) => {
                                        let v = vol.clamp(0.0, 1.0);
                                        st.volume = v;
                                        if let Some(s) = sink.as_ref() {
                                            s.set_volume(volume_gain(v));
                                        }
                                        emit_state(&st);
                                    }
                                    AudioCommand::SetShuffle(s) => {
                                        st.shuffle = s;
                                        prefetched = None;
                                        pending_prefetch = None;
                                        emit_state(&st);
                                    }
                                    AudioCommand::SetRepeat(r) => {
                                        st.repeat = r;
                                        emit_state(&st);
                                    }
                                    AudioCommand::RemoveFromQueue(idx) => {
                                        if idx < st.queue.len() && idx != st.queue_index {
                                            st.queue.remove(idx);
                                            if idx < st.queue_index {
                                                st.queue_index = st.queue_index.saturating_sub(1);
                                            }
                                            emit_state(&st);
                                        }
                                    }
                                    AudioCommand::MoveQueueItem { from, to } => {
                                        if from < st.queue.len() && to < st.queue.len() && from != to {
                                            let item = st.queue.remove(from);
                                            st.queue.insert(to, item);
                                            if st.queue_index == from {
                                                st.queue_index = to;
                                            } else if from < st.queue_index && to >= st.queue_index {
                                                st.queue_index -= 1;
                                            } else if from > st.queue_index && to <= st.queue_index {
                                                st.queue_index += 1;
                                            }
                                            emit_state(&st);
                                        }
                                    }
                                    AudioCommand::ClearQueue => {
                                        load_generation = load_generation.wrapping_add(1);
                                        pending_quality_swap = None;
                                        if let Some(s) = sink.as_ref() { s.stop(); }
                                        *(&mut sink) = None;
                                        st.queue.clear();
                                        st.queue_index = 0;
                                        st.current_song = None;
                                        st.is_playing = false;
                                        st.is_loading = false;
                                        st.position_secs = 0.0;
                                        st.duration_secs = 0.0;
                                        current_bytes = None;
                                        prefetched = None;
                                        pending_prefetch = None;
                                        track_play_instant = None;
                                        track_start_offset = 0.0;
                                        media.update_metadata(None, None);
                                        emit_state(&st);
                                    }
                                    AudioCommand::UpdateSongStarred { song_id, starred } => {
                                        if let Some(ref mut cur) = st.current_song {
                                            if cur.id == song_id {
                                                cur.starred = starred;
                                            }
                                        }
                                        for item in &mut st.queue {
                                            if item.id == song_id {
                                                item.starred = starred;
                                            }
                                        }
                                        emit_state(&st);
                                    }
                                }
                            }
                            Some((gen, song_id, res)) = fetch_rx.recv() => {
                                if gen != load_generation {
                                    continue;
                                }
                                let Ok(mut st) = state_thread.lock() else { continue; };
                                match res {
                                    Ok(AudioData {bytes,label}) => {
                                        st.quality_label = label;
                                        let swap_info = pending_quality_swap
                                            .take()
                                            .filter(|(swap_gen, _, _)| *swap_gen == gen);

                                        if swap_info.is_some() {
                                            if let Some(old_sink) = sink.as_ref() {
                                                old_sink.stop();
                                            }
                                            sink = None;
                                        }

                                        if let Err(e) = ensure_sink(&mut stream_pair, &mut sink, st.volume) {
                                            st.is_loading = false;
                                            st.is_playing = false;
                                            st.error = Some(e);
                                            emit_state(&st);
                                            continue;
                                        }
                                        if let Some(s) = sink.as_ref() {
                                            match bytes.decoder() {
                                                Ok(mut decoder) => {
                                                    if let Some(dur) = apply_flac_format(&bytes, st.current_song.as_mut())
                                                        .or_else(|| decoder.total_duration()) {
                                                        st.duration_secs = dur.as_secs_f64();
                                                    }
                                                    if let Some((_, target_pos, was_playing)) = swap_info {
                                                        let clamped = if st.duration_secs > 0.0 {
                                                            target_pos.clamp(0.0, (st.duration_secs - 0.2).max(0.0))
                                                        } else {
                                                            target_pos.max(0.0)
                                                        };
                                                        if !was_playing { s.pause(); }
                                                        let target_dur = Duration::from_secs_f64(clamped);
                                                        if decoder.try_seek(target_dur).is_ok() {
                                                            s.append(decoder);
                                                        } else {
                                                            s.append(decoder.skip_duration(target_dur));
                                                        }
                                                        if was_playing {
                                                            s.play();
                                                            track_play_instant = Some(Instant::now());
                                                        } else {
                                                            s.pause();
                                                            track_play_instant = None;
                                                        }
                                                        current_bytes = Some((song_id.clone(), bytes));
                                                        st.is_loading = false;
                                                        st.is_playing = was_playing;
                                                        st.error = None;
                                                        track_start_offset = clamped;
                                                        st.position_secs = clamped;
                                                        media.update_playback(was_playing, clamped);
                                                        spawn_prefetch(&st, &client, &quality, &mut pending_prefetch, &rt);
                                                    } else {
                                                        s.append(decoder);
                                                        s.play();
                                                        current_bytes = Some((song_id.clone(), bytes));
                                                        st.is_loading = false;
                                                        st.is_playing = true;
                                                        st.error = None;
                                                        track_start_offset = 0.0;
                                                        track_play_instant = Some(Instant::now());
                                                        media.update_playback(true, 0.0);

                                                        if scrobble_enabled {
                                                            if let Some(c) = client.clone() {
                                                                let sid = song_id.clone();
                                                                last_now_playing = Instant::now();
                                                                rt.spawn(async move {
                                                                    let _ = c.scrobble(&sid, false).await;
                                                                });
                                                            }
                                                        }

                                                        // Pre-fetch next track for gapless transition
                                                        spawn_prefetch(&st, &client, &quality, &mut pending_prefetch, &rt);
                                                    }
                                                }
                                                Err(e) => {
                                                    st.is_loading = false;
                                                    st.is_playing = false;
                                                    st.error = Some(format!("No se pudo decodificar el audio: {e}"));
                                                }
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        st.is_loading = false;
                                        if pending_quality_swap.take().is_none() || current_bytes.is_none() { st.is_playing = false; }
                                        st.error = Some(e);
                                    }
                                }
                                emit_state(&st);
                            }
                            _ = tick.tick() => {
                                // Collect finished prefetch if ready
                                if let Some(ref mut orx) = pending_prefetch {
                                    if let Ok(Ok((sid, bytes))) = orx.try_recv() {
                                        prefetched = Some((sid, bytes));
                                        pending_prefetch = None;
                                    }
                                }

                                let Ok(mut st) = state_thread.lock() else { continue; };
                                if !st.is_playing {
                                    continue;
                                }

                                let pos = current_position(&st, track_start_offset, track_play_instant);
                                st.position_secs = pos;

                                // Keep Navidrome Now Playing updated every 25s while playing
                                if scrobble_enabled && last_now_playing.elapsed() >= Duration::from_secs(25) {
                                    last_now_playing = Instant::now();
                                    if let (Some(c), Some(ref song)) = (client.clone(), &st.current_song) {
                                        let sid = song.id.clone();
                                        rt.spawn(async move {
                                            let _ = c.scrobble(&sid, false).await;
                                        });
                                    }
                                }

                                // Scrobble at 50% or 240s
                                if scrobble_enabled && !scrobbled_current {
                                    let threshold = (st.duration_secs * 0.5).min(240.0);
                                    if threshold > 10.0 && pos >= threshold {
                                        scrobbled_current = true;
                                        if let (Some(c), Some(ref song)) = (client.clone(), &st.current_song) {
                                            let sid = song.id.clone();
                                            rt.spawn(async move {
                                                let _ = c.scrobble(&sid, true).await;
                                            });
                                        }
                                    }
                                }

                                // Auto-advance when current track finishes
                                let ended = sink.as_ref().map(|s| s.empty()).unwrap_or(false);
                                if ended && !st.is_loading {
                                    let transfer_error = current_bytes.as_ref()
                                        .and_then(|(_, audio)| audio.transfer.as_ref())
                                        .and_then(|transfer| transfer.state.lock().ok())
                                        .and_then(|state| state.result.as_ref().and_then(|result| result.as_ref().err()).cloned());
                                    if let Some(error) = transfer_error.or_else(|| {
                                        (st.duration_secs > pos + 4.0)
                                            .then(|| "La pista se interrumpió antes de terminar".to_owned())
                                    }) {
                                        sink = None;
                                        st.is_playing = false;
                                        track_start_offset = pos;
                                        track_play_instant = None;
                                        st.error = Some(error);
                                        media.update_playback(false, pos);
                                        emit_state(&st);
                                        continue;
                                    }
                                    if let Some(next_idx) = next_queue_index(&st, false) {
                                        st.queue_index = next_idx;
                                        start_loading_current(
                                            &mut st, &client, &quality, &mut load_generation,
                                            &fetch_tx, &mut prefetched, &mut sink, &mut stream_pair,
                                            &mut current_bytes, &mut track_start_offset,
                                            &mut track_play_instant, &mut scrobbled_current,
                                            &mut media, scrobble_enabled, &rt,
                                        );
                                        spawn_prefetch(&st, &client, &quality, &mut pending_prefetch, &rt);
                                    } else {
                                        st.is_playing = false;
                                        sink = None;
                                        st.position_secs = st.duration_secs;
                                        track_start_offset = st.duration_secs;
                                        track_play_instant = None;
                                        media.update_playback(false, st.position_secs);
                                        emit_state(&st);
                                    }
                                    continue;
                                }

                                // Throttled UI updates (~4 Hz) keep CPU & IPC overhead minimal
                                if last_emit.elapsed() >= Duration::from_millis(240) {
                                    emit_state(&st);
                                    last_emit = Instant::now();
                                }
                                if last_media_push.elapsed() >= Duration::from_secs(2) {
                                    media.update_playback(true, pos);
                                    last_media_push = Instant::now();
                                }
                            }
                        }
                    }
                });
            })
            .expect("No se pudo iniciar el hilo de audio");

        Self { tx, state }
    }

    pub fn send(&self, cmd: AudioCommand) {
        let _ = self.tx.send(cmd);
    }

    pub fn inspect<R>(&self, inspect: impl FnOnce(&PlaybackState) -> R) -> Option<R> {
        self.state.lock().ok().map(|state| inspect(&state))
    }

    pub fn snapshot(&self) -> PlaybackState {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

fn next_queue_index(st: &PlaybackState, manual: bool) -> Option<usize> {
    if st.queue.is_empty() {
        return None;
    }
    if !manual && st.repeat == RepeatMode::One {
        return Some(st.queue_index);
    }
    if st.shuffle && st.queue.len() > 1 {
        let mut rng = rand::thread_rng();
        let mut pick = rng.gen_range(0..st.queue.len());
        if pick == st.queue_index {
            pick = (pick + 1) % st.queue.len();
        }
        return Some(pick);
    }
    if st.queue_index + 1 < st.queue.len() {
        Some(st.queue_index + 1)
    } else if st.repeat == RepeatMode::All || manual {
        Some(0)
    } else {
        None
    }
}

async fn load_audio(
    local: Option<Arc<crate::downloads::DownloadStore>>,
    client: Arc<dyn PlaybackProvider>,
    id: &str,
    quality: &StreamingQuality,
    offline_only: bool,
) -> Result<AudioData, String> {
    if let Some(store) = local {
        let key = id.to_owned();
        let read = tokio::task::spawn_blocking(move || {
            let (file, track) = store.open_track(&key)?;
            let bytes = AudioFile { file: Arc::new(file), transfer: None };
            bytes.decoder().ok()?;
            Some(AudioData { bytes, label: track.quality_label })
        });
        if let Ok(Some(data)) = read.await { return Ok(data); }
    }
    if offline_only {
        return Err("La copia descargada no está disponible o está dañada".to_owned());
    }
    let id = id.to_owned();
    let quality = quality.clone();
    static TRANSFERS: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    let runtime = TRANSFERS.get_or_init(|| tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1).thread_name("pulse-transfer").enable_all().build()
        .expect("No se pudo iniciar el hilo de transferencias"));
    let (ready, receive) = tokio::sync::oneshot::channel();
    runtime.spawn(transfer_audio(client, id, quality, ready));
    receive.await.map_err(|_| "La transferencia terminó antes de abrir el audio".to_owned())?
}

async fn transfer_audio(
    client: Arc<dyn PlaybackProvider>,
    id: String,
    quality: StreamingQuality,
    ready: tokio::sync::oneshot::Sender<Result<AudioData, String>>,
) {
    let mut ready = Some(ready);
    let result = async {
        let mut response = client.open_audio(&id, &quality).await?;
        let mut file = tokio::fs::File::from_std(tempfile::tempfile().map_err(|e| e.to_string())?);
        let reader = Arc::new(file.try_clone().await.map_err(|e| e.to_string())?.into_std().await);
        let length = response.content_length();
        // Inspect the file signature because Plex may serve FLAC as application/octet-stream.
        // A known length lets the decoder seek relative to EOF without waiting for the transfer.
        let mut prefix = [0; 4];
        let mut prefix_len = 0;
        let may_stream = quality == StreamingQuality::Original && length.is_some();
        let progress = Arc::new(Transfer { length, state: Mutex::new(TransferState::default()), changed: Condvar::new() });
        let transfer = async {
            let mut received = 0;
            loop {
                if ready.as_ref().is_some_and(|sender| sender.is_closed())
                    || (ready.is_none() && Arc::strong_count(&progress) == 1) {
                    return Ok(());
                }
                let chunk = tokio::time::timeout(Duration::from_secs(20), response.chunk()).await
                    .map_err(|_| "El servidor dejó de enviar audio".to_owned())?
                    .map_err(|e| e.to_string())?;
                let Some(chunk) = chunk else { break; };
                if may_stream && prefix_len < prefix.len() {
                    let needed = (prefix.len() - prefix_len).min(chunk.len());
                    prefix[prefix_len..prefix_len + needed].copy_from_slice(&chunk[..needed]);
                    prefix_len += needed;
                }
                let progressive = may_stream && prefix_len == prefix.len() && &prefix == b"fLaC";
                file.write_all(&chunk).await.map_err(|e| e.to_string())?;
                received += chunk.len() as u64;
                if progressive {
                    file.flush().await.map_err(|e| e.to_string())?;
                    progress.state.lock().map_err(|e| e.to_string())?.available = received;
                    progress.changed.notify_all();
                }
                if progressive && received >= 192 * 1024 {
                    if let Some(sender) = ready.take() {
                        if sender.send(Ok(AudioData {
                            bytes: AudioFile { file: reader.clone(), transfer: Some(progress.clone()) },
                            label: quality.display_label().to_owned(),
                        })).is_err() { return Ok(()); }
                    }
                }
            }
            if received == 0 { return Err("El servidor envió una pista vacía".to_owned()); }
            if length.is_some_and(|length| received != length) {
                return Err("El servidor envió una pista incompleta".to_owned());
            }
            file.flush().await.map_err(|e| e.to_string())?;
            if let Some(sender) = ready.take() {
                let _ = sender.send(Ok(AudioData {
                    bytes: AudioFile { file: reader, transfer: None },
                    label: quality.display_label().to_owned(),
                }));
            }
            Ok(())
        }.await;
        if let Ok(mut state) = progress.state.lock() {
            state.result = Some(transfer.clone());
            progress.changed.notify_all();
        }
        transfer
    }.await;
    if let (Err(error), Some(sender)) = (result, ready) {
        let _ = sender.send(Err(error));
    }
}

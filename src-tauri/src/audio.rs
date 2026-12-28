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
use std::sync::atomic::{AtomicBool, Ordering};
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

#[derive(Default)]
struct ReadState {
    cancelled: AtomicBool,
    waiting: AtomicBool,
}

struct ReadGuard {
    state: Arc<ReadState>,
    transfer: Option<Arc<Transfer>>,
}

impl Drop for ReadGuard {
    fn drop(&mut self) {
        if let Some(transfer) = &self.transfer {
            // Synchronize with wait_for before waking a reader blocked at the download frontier.
            let _state = transfer.state.lock();
            self.state.cancelled.store(true, Ordering::Relaxed);
            transfer.changed.notify_all();
        } else {
            self.state.cancelled.store(true, Ordering::Relaxed);
        }
    }
}

impl Transfer {
    fn wait_for(&self, offset: u64, reader: &ReadState) -> io::Result<u64> {
        let state = self.state.lock().map_err(|e| io::Error::other(e.to_string()))?;
        let needs_data = |state: &mut TransferState| {
            state.available <= offset && state.result.is_none()
                && !reader.cancelled.load(Ordering::Relaxed)
        };
        let state = self.changed.wait_while(state, |state| {
            let waiting = needs_data(state);
            reader.waiting.store(waiting, Ordering::Relaxed);
            waiting
        }).map_err(|e| io::Error::other(e.to_string()))?;
        if reader.cancelled.load(Ordering::Relaxed) {
            return Err(io::Error::other("Audio reader cancelled"));
        }
        if state.available <= offset {
            if let Some(Err(error)) = &state.result {
                return Err(io::Error::other(error.clone()));
            }
        }
        Ok(state.available)
    }

    fn error(&self) -> Option<String> {
        self.state.lock().ok()?.result.as_ref()?.as_ref().err().cloned()
    }
}

struct AudioReader {
    file: AudioFile,
    offset: u64,
    state: Arc<ReadState>,
}

impl Read for AudioReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() { return Ok(0); }
        let length = if let Some(transfer) = &self.file.transfer {
            let available = transfer.wait_for(self.offset, &self.state)?;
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
                        None => transfer.wait_for(u64::MAX, &self.state)?,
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
    fn reader(&self, state: &Arc<ReadState>) -> AudioReader {
        AudioReader { file: self.clone(), offset: 0, state: state.clone() }
    }

    fn decoder(&self, state: &Arc<ReadState>) -> Result<TrackDecoder, rodio::decoder::DecoderError> {
        Decoder::new(BufReader::with_capacity(32 * 1024, self.reader(state)))
    }

    fn transfer_error(&self) -> Option<String> {
        self.transfer.as_ref()?.error()
    }
}

type TrackDecoder = Decoder<BufReader<AudioReader>>;

struct PreparedAudio {
    decoder: TrackDecoder,
    first_sample: Option<i16>,
    flac_info: Option<(u32, u32, u64)>,
    duration: Option<Duration>,
    offset: f64,
}

impl Iterator for PreparedAudio {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        self.first_sample.take().or_else(|| self.decoder.next())
    }
}

impl Source for PreparedAudio {
    fn current_frame_len(&self) -> Option<usize> { self.decoder.current_frame_len() }
    fn channels(&self) -> u16 { self.decoder.channels() }
    fn sample_rate(&self) -> u32 { self.decoder.sample_rate() }
    fn total_duration(&self) -> Option<Duration> {
        self.duration.map(|duration| duration.saturating_sub(Duration::from_secs_f64(self.offset)))
    }
}

fn seek_target(target: f64, duration: f64) -> f64 {
    if duration > 0.0 {
        target.clamp(0.0, (duration - 0.2).max(0.0))
    } else {
        target.max(0.0)
    }
}

fn prepare_audio(bytes: AudioFile, read: Arc<ReadState>, target: f64) -> Result<PreparedAudio, String> {
    // Read STREAMINFO independently of the decoder, including for application/octet-stream.
    let mut header = [0; 42];
    let flac_info = bytes.reader(&read).read_exact(&mut header).ok()
        .and_then(|_| flac_stream_info(&header));
    let open = || bytes.decoder(&read).map_err(|error| bytes.transfer_error()
        .unwrap_or_else(|| format!("No se pudo decodificar el audio: {error}")));
    let mut decoder = open()?;
    let duration = flac_info.and_then(|(rate, _, samples)| {
        (samples > 0).then(|| Duration::from_secs_f64(samples as f64 / f64::from(rate)))
    }).or_else(|| decoder.total_duration());
    let offset = seek_target(target, duration.map_or(0.0, |duration| duration.as_secs_f64()));
    let target = Duration::try_from_secs_f64(offset).map_err(|error| error.to_string())?;
    let missing_sample = || bytes.transfer_error()
        .unwrap_or_else(|| "No hay audio en la posición solicitada".to_owned());

    if !target.is_zero() {
        // Rodio 0.20 doesn't expose the byte length to Symphonia, so its FLAC seek
        // fails. Scan forward on this worker, allowing the reader to wait for data.
        let scan = if flac_info.is_some() {
            true
        } else if decoder.try_seek(target).is_err() {
            // A failed seek can move the demuxer. Always scan from a fresh decoder.
            decoder = open()?;
            true
        } else {
            false
        };
        if scan {
            let frames = target.as_nanos() * u128::from(decoder.sample_rate()) / 1_000_000_000;
            let mut samples = frames * u128::from(decoder.channels());
            while samples > 0 {
                if read.cancelled.load(Ordering::Relaxed) {
                    return Err("Salto cancelado".into());
                }
                let count = samples.min(8192);
                if decoder.nth(count as usize - 1).is_none() {
                    return Err(missing_sample());
                }
                samples -= count;
            }
        }
    }

    // Verify that audio exists at the target before handing the decoder to the device.
    let first_sample = decoder.next().ok_or_else(missing_sample)?;
    Ok(PreparedAudio { decoder, first_sample: Some(first_sample), flac_info, duration, offset })
}

struct DecodeJob {
    read: ReadGuard,
    result: tokio::task::JoinHandle<Result<PreparedAudio, String>>,
}

#[derive(Default)]
struct PlaybackPipeline {
    bytes: Option<AudioFile>,
    pending: Option<DecodeJob>,
    active: Option<ReadGuard>,
    want_play: bool,
    offset: f64,
}

impl PlaybackPipeline {
    fn stop(&mut self, sink: &mut Option<Sink>) {
        self.pending = None;
        self.active = None;
        *sink = None;
    }

    fn decode(&mut self, target: f64) {
        let Some(bytes) = self.bytes.clone() else { return; };
        let state = Arc::new(ReadState::default());
        let read = ReadGuard { state: state.clone(), transfer: bytes.transfer.clone() };
        self.pending = Some(DecodeJob {
            read,
            result: tokio::task::spawn_blocking(move || prepare_audio(bytes, state, target)),
        });
    }

    fn position(&self, sink: &Option<Sink>, st: &PlaybackState) -> f64 {
        match sink {
            Some(sink) => {
                let pos = self.offset + sink.get_pos().as_secs_f64();
                if st.duration_secs > 0.0 { pos.min(st.duration_secs) } else { pos }
            }
            None => st.position_secs,
        }
    }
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
#[path = "audio_regressions.rs"]
mod regressions;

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
        Self::with_output(
            artwork_cache, emit_state, prefer, initial_volume, initial_quality,
            #[cfg(test)]
            None,
        )
    }

    fn with_output(
        artwork_cache: Arc<crate::cache::DiskCache>,
        emit_state: impl Fn(&PlaybackState) + Send + 'static,
        prefer: bool, initial_volume: f32, initial_quality: StreamingQuality,
        #[cfg(test)] test_sink: Option<fn() -> Sink>,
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
                        OsMediaAction::Pause => {
                            eprintln!("Pulse audio: pausa solicitada por el control multimedia del sistema");
                            tx_media.send(AudioCommand::Pause)
                        },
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

                let mut playback = PlaybackPipeline::default();
                let mut prefetched: Option<(String, AudioData)> = None;
                let mut pending_prefetch: Option<tokio::sync::oneshot::Receiver<Result<(String, AudioData), String>>> = None;

                let mut scrobbled_current = false;
                let mut last_emit = Instant::now();
                let mut last_media_push = Instant::now();
                let mut last_now_playing = Instant::now();

                // Channel for async audio fetch results
                let (fetch_tx, mut fetch_rx) =
                    mpsc::unbounded_channel::<(u64, Result<AudioData, String>)>();
                let mut load_generation: u64 = 0;

                let ensure_sink =
                    |stream_pair: &mut Option<(OutputStream, OutputStreamHandle)>,
                     sink: &mut Option<Sink>,
                     vol: f32|
                     -> Result<(), String> {
                        #[cfg(test)]
                        if let Some(test_sink) = test_sink {
                            if sink.is_none() {
                                let output = test_sink();
                                output.set_volume(volume_gain(vol));
                                *sink = Some(output);
                            }
                            return Ok(());
                        }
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

                let start_loading_current =
                    |st: &mut PlaybackState,
                     client: &Option<Arc<dyn PlaybackProvider>>,
                     quality: &StreamingQuality,
                     load_generation: &mut u64,
                     fetch_tx: &mpsc::UnboundedSender<(u64, Result<AudioData, String>)>,
                     prefetched: &mut Option<(String, AudioData)>,
                     sink: &mut Option<Sink>,
                     playback: &mut PlaybackPipeline,
                     position: f64,
                     paused: bool,
                     scrobbled_current: &mut bool,
                     media: &mut OsMediaController,
                     rt: &tokio::runtime::Runtime| {
                        playback.stop(sink);
                        *playback = PlaybackPipeline { want_play: !paused, ..Default::default() };
                        *load_generation = load_generation.wrapping_add(1);
                        let gen = *load_generation;
                        let quality = if force_server.get() { &StreamingQuality::Original } else { quality };
                        let Some(song) = st.queue.get(st.queue_index).cloned() else {
                            st.current_song = None;
                            st.is_playing = false;
                            st.is_loading = false;
                            st.position_secs = 0.0;
                            st.duration_secs = 0.0;
                            media.update_metadata(None, None);
                            emit_state(st);
                            return;
                        };

                        st.current_song = Some(song.clone());
                        st.duration_secs = song.duration as f64;
                        st.position_secs = seek_target(position, st.duration_secs);
                        st.error = None;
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

                        st.is_loading = true;
                        st.is_playing = false;
                        media.update_playback(false, st.position_secs);
                        if let Some((id, data)) = prefetched.take() {
                            if id == song.id && data.bytes.transfer_error().is_none() {
                                let _ = fetch_tx.send((gen, Ok(data)));
                                emit_state(st);
                                return;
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
                            let _ = tx_res.send((gen, res));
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
                            biased;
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
                                        if let (Some(c), Some(song)) = (client.clone(), st.current_song.clone()) {
                                            load_generation = load_generation.wrapping_add(1);
                                            let gen = load_generation;
                                            st.position_secs = playback.position(&sink, &st);
                                            playback.stop(&mut sink);
                                            playback.bytes = None;
                                            st.is_playing = false;
                                            st.is_loading = true;
                                            st.error = None;
                                            media.update_playback(false, st.position_secs);
                                            emit_state(&st);

                                            let tx_res = fetch_tx.clone();
                                            let sid = song.id;
                                            rt.spawn(async move {
                                                let res = load_audio(None, c, &sid, &q, false).await;
                                                let _ = tx_res.send((gen, res));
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
                                            &fetch_tx, &mut prefetched, &mut sink, &mut playback,
                                            position.filter(|v| v.is_finite()).unwrap_or(0.0), paused,
                                            &mut scrobbled_current, &mut media, &rt,
                                        );
                                    }
                                    AudioCommand::PlayQueueIndex(idx) => {
                                        if idx < st.queue.len() {
                                            st.queue_index = idx;
                                            prefetched = None;
                                            pending_prefetch = None;
                                            start_loading_current(
                                                &mut st, &client, &quality, &mut load_generation,
                                                &fetch_tx, &mut prefetched, &mut sink, &mut playback, 0.0, false,
                                                &mut scrobbled_current, &mut media, &rt,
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
                                                    &fetch_tx, &mut prefetched, &mut sink, &mut playback, 0.0, false,
                                                &mut scrobbled_current, &mut media, &rt,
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
                                    command @ (AudioCommand::TogglePause | AudioCommand::Pause | AudioCommand::Resume) => {
                                        if st.current_song.is_none() { continue; }
                                        playback.want_play = match command {
                                            AudioCommand::Pause => false,
                                            AudioCommand::Resume => true,
                                            _ => !playback.want_play,
                                        };
                                        if let Some(s) = &sink {
                                            if playback.want_play { s.play(); } else { s.pause(); }
                                            st.position_secs = playback.position(&sink, &st);
                                            st.is_playing = playback.want_play;
                                            if !st.is_playing { st.is_loading = false; }
                                            media.update_playback(st.is_playing && !st.is_loading, st.position_secs);
                                            emit_state(&st);
                                        } else if !st.is_loading && playback.want_play {
                                            if st.error.is_none() {
                                                if let Some(bytes) = playback.bytes.take() {
                                                    let id = st.current_song.as_ref().unwrap().id.clone();
                                                    prefetched = Some((id, AudioData { bytes, label: st.quality_label.clone() }));
                                                }
                                            }
                                            let resume = if st.error.is_some() { st.position_secs } else { 0.0 };
                                            start_loading_current(
                                                &mut st, &client, &quality, &mut load_generation,
                                                &fetch_tx, &mut prefetched, &mut sink, &mut playback, resume, false,
                                                &mut scrobbled_current, &mut media, &rt,
                                            );
                                        }
                                    }
                                    AudioCommand::Next => {
                                        if let Some(next_idx) = next_queue_index(&st, true) {
                                            st.queue_index = next_idx;
                                            pending_prefetch = None;
                                            start_loading_current(
                                                &mut st, &client, &quality, &mut load_generation,
                                                &fetch_tx, &mut prefetched, &mut sink, &mut playback, 0.0, false,
                                                &mut scrobbled_current, &mut media, &rt,
                                            );
                                        }
                                    }
                                    command @ (AudioCommand::Seek(_) | AudioCommand::SeekLyric { .. } | AudioCommand::Prev) => {
                                        let Some(song) = &st.current_song else { continue; };
                                        let target = match command {
                                            AudioCommand::Seek(target) => target,
                                            AudioCommand::SeekLyric { song_id, seconds } => {
                                                if song.id != song_id || !seconds.is_finite() { continue; }
                                                if !st.is_loading && st.duration_secs > 0.0 && st.position_secs >= st.duration_secs {
                                                    playback.want_play = true;
                                                }
                                                seconds
                                            }
                                            AudioCommand::Prev => {
                                                if playback.position(&sink, &st) <= 3.5 && st.queue_index > 0 {
                                                    st.queue_index -= 1;
                                                    prefetched = None;
                                                    pending_prefetch = None;
                                                    start_loading_current(
                                                        &mut st, &client, &quality, &mut load_generation,
                                                        &fetch_tx, &mut prefetched, &mut sink, &mut playback, 0.0, false,
                                                        &mut scrobbled_current, &mut media, &rt,
                                                    );
                                                    continue;
                                                }
                                                0.0
                                            }
                                            _ => unreachable!(),
                                        };
                                        if !target.is_finite() { continue; }
                                        if playback.bytes.is_none() && !st.is_loading { continue; }
                                        st.position_secs = seek_target(target, st.duration_secs);
                                        if playback.bytes.is_some() {
                                            playback.stop(&mut sink);
                                            playback.decode(st.position_secs);
                                        }
                                        st.is_loading = true;
                                        st.is_playing = false;
                                        st.error = None;
                                        media.update_playback(false, st.position_secs);
                                        emit_state(&st);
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
                                        playback.stop(&mut sink);
                                        playback = PlaybackPipeline::default();
                                        st.queue.clear();
                                        st.queue_index = 0;
                                        st.current_song = None;
                                        st.is_playing = false;
                                        st.is_loading = false;
                                        st.position_secs = 0.0;
                                        st.duration_secs = 0.0;
                                        st.error = None;
                                        prefetched = None;
                                        pending_prefetch = None;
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
                            Some((gen, result)) = fetch_rx.recv() => {
                                if gen != load_generation { continue; }
                                let Ok(mut st) = state_thread.lock() else { continue; };
                                match result {
                                    Ok(AudioData { bytes, label }) => {
                                        st.quality_label = label;
                                        playback.bytes = Some(bytes);
                                        playback.decode(st.position_secs);
                                    }
                                    Err(error) => {
                                        eprintln!("Pulse audio: {error}");
                                        st.is_loading = false;
                                        st.error = Some(error);
                                        playback.want_play = false;
                                    }
                                }
                                emit_state(&st);
                            }
                            result = async {
                                match playback.pending.as_mut() {
                                    Some(job) => (&mut job.result).await,
                                    None => std::future::pending().await,
                                }
                            } => {
                                let job = playback.pending.take().unwrap();
                                let Ok(mut st) = state_thread.lock() else { continue; };
                                let result = result.map_err(|e| e.to_string()).and_then(|audio| audio);
                                match result.and_then(|audio| {
                                    ensure_sink(&mut stream_pair, &mut sink, st.volume)?;
                                    Ok(audio)
                                }) {
                                    Ok(audio) => {
                                        if let (Some((rate, depth, _)), Some(song)) =
                                            (audio.flac_info, st.current_song.as_mut())
                                        {
                                            song.suffix = Some("flac".into());
                                            song.sampling_rate = Some(rate);
                                            song.bit_depth = Some(depth);
                                        }
                                        if let Some(duration) = audio.duration {
                                            st.duration_secs = duration.as_secs_f64();
                                        }
                                        let s = sink.as_ref().unwrap();
                                        if !playback.want_play { s.pause(); }
                                        playback.offset = audio.offset;
                                        s.append(audio);
                                        playback.active = Some(job.read);
                                        st.position_secs = playback.offset;
                                        st.is_loading = false;
                                        st.is_playing = playback.want_play;
                                        st.error = None;
                                        media.update_playback(st.is_playing, st.position_secs);

                                        if pending_prefetch.is_none() && prefetched.is_none() {
                                            spawn_prefetch(&st, &client, &quality, &mut pending_prefetch, &rt);
                                        }
                                        if st.is_playing && scrobble_enabled {
                                            if let (Some(c), Some(song)) = (client.clone(), &st.current_song) {
                                                last_now_playing = Instant::now();
                                                let sid = song.id.clone();
                                                rt.spawn(async move { let _ = c.scrobble(&sid, false).await; });
                                            }
                                        }
                                    }
                                    Err(error) => {
                                        eprintln!("Pulse audio: {error}");
                                        st.is_loading = false;
                                        st.error = Some(error);
                                        playback.want_play = false;
                                    }
                                }
                                emit_state(&st);
                            }
                            _ = tick.tick() => {
                                if let Some(receiver) = &mut pending_prefetch {
                                    match receiver.try_recv() {
                                        Ok(result) => {
                                            prefetched = result.ok();
                                            pending_prefetch = None;
                                        }
                                        Err(tokio::sync::oneshot::error::TryRecvError::Closed) => pending_prefetch = None,
                                        Err(tokio::sync::oneshot::error::TryRecvError::Empty) => {}
                                    }
                                }

                                let Ok(mut st) = state_thread.lock() else { continue; };
                                if !st.is_playing { continue; }
                                let pos = playback.position(&sink, &st);
                                st.position_secs = pos;
                                let waiting = playback.active.as_ref().is_some_and(|read|
                                    read.state.waiting.load(Ordering::Relaxed));
                                if waiting != st.is_loading {
                                    st.is_loading = waiting;
                                    media.update_playback(!waiting, pos);
                                    emit_state(&st);
                                }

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
                                    let transfer_error = playback.bytes.as_ref().and_then(AudioFile::transfer_error);
                                    if let Some(error) = transfer_error.or_else(|| {
                                        (st.duration_secs > pos + 4.0)
                                            .then(|| "La pista se interrumpió antes de terminar".to_owned())
                                    }) {
                                        playback.stop(&mut sink);
                                        playback.want_play = false;
                                        st.is_playing = false;
                                        eprintln!("Pulse audio: reproducción interrumpida en {pos:.2} s: {error}");
                                        st.error = Some(error);
                                        media.update_playback(false, pos);
                                        emit_state(&st);
                                        continue;
                                    }
                                    if let Some(next_idx) = next_queue_index(&st, false) {
                                        st.queue_index = next_idx;
                                        start_loading_current(
                                            &mut st, &client, &quality, &mut load_generation,
                                            &fetch_tx, &mut prefetched, &mut sink, &mut playback, 0.0, false,
                                                &mut scrobbled_current, &mut media, &rt,
                                        );
                                        pending_prefetch = None;
                                    } else {
                                        st.is_playing = false;
                                        playback.stop(&mut sink);
                                        playback.want_play = false;
                                        st.position_secs = st.duration_secs;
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
                                if !st.is_loading && last_media_push.elapsed() >= Duration::from_secs(2) {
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
            bytes.decoder(&Arc::new(ReadState::default())).ok()?;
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

async fn open_audio_with_retry(
    client: &dyn PlaybackProvider,
    id: &str,
    quality: &StreamingQuality,
    ready: Option<&tokio::sync::oneshot::Sender<Result<AudioData, String>>>,
    transfer: Option<&Arc<Transfer>>,
) -> Result<reqwest::Response, String> {
    for attempt in 0..=3 {
        if ready.is_some_and(|sender| sender.is_closed())
            || (ready.is_none() && transfer.is_some_and(|transfer| Arc::strong_count(transfer) == 1))
        {
            return Err("Transferencia de audio cancelada".into());
        }
        let result = tokio::time::timeout(Duration::from_secs(20), client.open_audio(id, quality))
            .await
            .unwrap_or_else(|_| Err("El servidor no abrió el audio a tiempo".into()));
        match result {
            Ok(response) => return Ok(response),
            Err(error) if attempt == 3 => return Err(error),
            Err(_) => tokio::time::sleep(Duration::from_millis(250 << attempt)).await,
        }
    }
    unreachable!()
}

async fn transfer_audio(
    client: Arc<dyn PlaybackProvider>,
    id: String,
    quality: StreamingQuality,
    ready: tokio::sync::oneshot::Sender<Result<AudioData, String>>,
) {
    let mut ready = Some(ready);
    let result = async {
        let mut response = open_audio_with_retry(&*client, &id, &quality, ready.as_ref(), None).await?;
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
            let mut replay = None;
            let mut retries = 0;
            let mut verify = [0; 32 * 1024];
            loop {
                if ready.as_ref().is_some_and(|sender| sender.is_closed())
                    || (ready.is_none() && Arc::strong_count(&progress) == 1) {
                    return Ok(());
                }
                let chunk = tokio::time::timeout(Duration::from_secs(20), response.chunk()).await
                    .map_err(|_| "El servidor dejó de enviar audio".to_owned())
                    .and_then(|result| result.map_err(|e| e.without_url().to_string()));
                let chunk = match chunk {
                    Ok(Some(chunk)) => chunk,
                    Ok(None) if length.is_none_or(|length| received == length) => break,
                    error => {
                        let error = error.err().unwrap_or_else(|| "El servidor envió una pista incompleta".into());
                        if retries == 3 || (length.is_none() && received != 0) {
                            return Err(error);
                        }
                        file.flush().await.map_err(|e| e.to_string())?;

                        retries += 1;
                        tokio::time::sleep(Duration::from_millis(150 * retries)).await;

                        // Reopen after an interrupted progressive stream. Compare the
                        // replayed prefix before appending, so a changed response can't corrupt
                        // the spool. This also works with servers that don't support HTTP Range.
                        let reopened = open_audio_with_retry(
                            &*client, &id, &quality, ready.as_ref(), Some(&progress),
                        ).await?;
                        if reopened.content_length() != length {
                            return Err("El archivo de audio cambió durante la transferencia".into());
                        }
                        response = reopened;
                        replay = Some((AudioFile { file: reader.clone(), transfer: None }
                            .reader(&Arc::default()), received));
                        continue;
                    }
                };
                let mut chunk = &chunk[..];
                if let Some((reader, prefix_end)) = &mut replay {
                    while reader.offset < *prefix_end && !chunk.is_empty() {
                        let count = (*prefix_end - reader.offset).min(verify.len() as u64)
                            .min(chunk.len() as u64) as usize;
                        reader.read_exact(&mut verify[..count]).map_err(|e| e.to_string())?;
                        if verify[..count] != chunk[..count] {
                            return Err("El archivo de audio cambió durante la transferencia".into());
                        }
                        chunk = &chunk[count..];
                    }
                    if chunk.is_empty() { continue; }
                }
                if may_stream && prefix_len < prefix.len() {
                    let needed = (prefix.len() - prefix_len).min(chunk.len());
                    prefix[prefix_len..prefix_len + needed].copy_from_slice(&chunk[..needed]);
                    prefix_len += needed;
                }
                let progressive = may_stream && prefix_len == prefix.len() && &prefix == b"fLaC";
                file.write_all(chunk).await.map_err(|e| e.to_string())?;
                received += chunk.len() as u64;
                retries = 0;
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

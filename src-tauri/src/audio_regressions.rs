use super::*;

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

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::AtomicUsize;

const RATE: u32 = 8_000;
const BLOCK: u32 = 1024;
const FRONTIER: usize = 256 * 1024;

fn pcm(sample: u32) -> i16 {
    sample.wrapping_mul(7919) as i16
}

fn flac(blocks: u32) -> Vec<u8> {
    let mut data = b"fLaC\x80\0\0\x22".to_vec();
    data.extend((BLOCK as u16).to_be_bytes());
    data.extend((BLOCK as u16).to_be_bytes());
    data.extend([0; 6]); // Optional frame sizes.
    let stream_info = (u64::from(RATE) << 44) | (15 << 36) | u64::from(blocks * BLOCK);
    data.extend(stream_info.to_be_bytes());
    data.extend([0; 16]); // Optional PCM MD5.
    for frame in 0..blocks {
        let start = data.len();
        data.extend([0xff, 0xf8, 0xa4, 0x08]); // Fixed block, 1024 samples, 8 kHz, mono, 16 bit.
        let mut number = [0; 4];
        data.extend(char::from_u32(frame).unwrap().encode_utf8(&mut number).as_bytes());
        data.push(crc(&data[start..], 0x0700) as u8);
        data.push(0x02); // Verbatim subframe.
        for sample in frame * BLOCK..(frame + 1) * BLOCK {
            data.extend(pcm(sample).to_be_bytes());
        }
        data.extend(crc(&data[start..], 0x8005).to_be_bytes());
    }
    data
}

fn crc(data: &[u8], polynomial: u16) -> u16 {
    let mut crc = 0u16;
    for byte in data {
        crc ^= u16::from(*byte) << 8;
        for _ in 0..8 {
            crc = (crc << 1) ^ if crc & 0x8000 != 0 { polynomial } else { 0 };
        }
    }
    if polynomial == 0x0700 { crc >> 8 } else { crc }
}

#[test]
fn flac_seek_starts_at_the_requested_pcm_sample() {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(&flac(625)).unwrap();
    let bytes = AudioFile { file: Arc::new(file), transfer: None };
    let mut source = prepare_audio(bytes, Arc::default(), 60.25).unwrap();
    assert_eq!(source.duration, Some(Duration::from_secs(80)));
    assert_eq!(source.next(), Some(pcm(482_000)));
    assert_eq!(source.next(), Some(pcm(482_001)));
}

#[derive(Default)]
struct FixtureState {
    release: AtomicBool,
    cut_requests: AtomicUsize,
    short_requests: AtomicUsize,
    stop: AtomicBool,
}

struct Fixture {
    url: String,
    state: Arc<FixtureState>,
}

impl Fixture {
    fn start() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(FixtureState::default());
        let service = state.clone();
        thread::spawn(move || {
            let long = Arc::new(flac(625));
            let short = Arc::new(flac(16));
            while !service.stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((socket, _)) => {
                        let state = service.clone();
                        let (long, short) = (long.clone(), short.clone());
                        thread::spawn(move || {
                            let _ = serve(socket, &state, &long, &short);
                        });
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(5)),
                    Err(error) => panic!("fixture accept: {error}"),
                }
            }
        });
        Self { url, state }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.state.stop.store(true, Ordering::Relaxed);
    }
}

fn serve(mut socket: TcpStream, state: &FixtureState, long: &[u8], short: &[u8]) -> io::Result<()> {
    use std::io::BufRead;
    socket.set_read_timeout(Some(Duration::from_secs(3)))?;
    socket.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut reader = BufReader::new(&socket);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let id = line.split_ascii_whitespace().nth(1).unwrap_or("").to_owned();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" { break; }
    }
    let data = if id == "/short" { short } else { long };
    let attempt = (id == "/cut").then(|| state.cut_requests.fetch_add(1, Ordering::Relaxed));
    if attempt == Some(1) || (id == "/short" && state.short_requests.fetch_add(1, Ordering::Relaxed) == 0) {
        socket.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    }
    if attempt == Some(2) {
        // Reconnects can fail before sending even the FLAC signature.
        write!(socket, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", data.len())?;
        return Ok(());
    }
    let cut = id == "/bad" || attempt == Some(0);
    write!(socket, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n", data.len())?;
    for (index, chunk) in data.chunks(8192).enumerate() {
        if index * 8192 >= FRONTIER {
            if cut { break; }
            while !state.release.load(Ordering::Relaxed) && !state.stop.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(5));
            }
            if state.stop.load(Ordering::Relaxed) { break; }
        }
        socket.write_all(chunk)?;
        if id != "/short" { thread::sleep(Duration::from_millis(3)); }
    }
    Ok(())
}

struct HttpProvider {
    url: String,
    client: reqwest::Client,
}

impl PlaybackProvider for HttpProvider {
    fn account(&self) -> &str { "seek-test" }
    fn downloads(&self) -> Option<Arc<crate::downloads::DownloadStore>> { None }
    fn open_audio<'a>(&'a self, id: &'a str, _: &'a StreamingQuality) -> ProviderResult<'a, reqwest::Response> {
        Box::pin(async move {
            self.client.get(format!("{}/{}", self.url, id)).send().await.and_then(reqwest::Response::error_for_status).map_err(|e| e.to_string())
        })
    }
    fn scrobble<'a>(&'a self, _: &'a str, _: bool) -> ProviderResult<'a, ()> { Box::pin(async { Ok(()) }) }
    fn fetch_cover_art<'a>(&'a self, _: &'a str, _: u32) -> ProviderResult<'a, (Vec<u8>, String)> {
        Box::pin(async { Err("No artwork in this fixture".into()) })
    }
}

fn paced_sink() -> Sink {
    let (sink, mut output) = Sink::new_idle();
    thread::spawn(move || {
        let period = Duration::from_millis(20);
        let mut deadline = Instant::now();
        loop {
            let count = output.sample_rate() * u32::from(output.channels()) / 50;
            if output.nth(count.saturating_sub(1) as usize).is_none() { break; }
            // Use an absolute clock so the runner's sleep granularity doesn't slow the
            // fixture down. Limit catch-up after a stalled decoder to one period.
            let now = Instant::now();
            deadline = (deadline + period).max(now - period);
            thread::sleep(deadline.saturating_duration_since(now));
        }
    });
    sink
}

fn song(id: &str) -> Song {
    serde_json::from_value(serde_json::json!({
        "id": id, "title": id, "artist": "Fixture", "album": "Fixture",
        "duration": if id == "short" { 2 } else { 80 }, "starred": false
    })).unwrap()
}

fn queue(engine: &AudioEngine, ids: &[&str]) {
    engine.send(AudioCommand::PlayQueue {
        songs: ids.iter().map(|id| song(id)).collect(),
        start_index: 0, position: None, original: true, paused: false, offline_only: false,
    });
}

fn wait(engine: &AudioEngine, context: &str, matches: impl Fn(&PlaybackState) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let state = engine.state.try_lock().ok().map(|state| state.clone());
        if let Some(state) = state.as_ref().filter(|state| matches(state)) {
            let song = state.current_song.as_ref().map_or("-", |song| &song.id);
            eprintln!("{context}: {song} at {:.2}s (playing={}, loading={})",
                state.position_secs, state.is_playing, state.is_loading);
            return;
        }
        assert!(Instant::now() < deadline, "{context}: {state:?}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn playing(state: &PlaybackState, id: &str, near: f64) -> bool {
    state.current_song.as_ref().is_some_and(|song| song.id == id)
        && state.is_playing && !state.is_loading && state.error.is_none()
        && (state.position_secs - near).abs() < 1.0
}

#[test]
fn progressive_seek_and_playback_races() {
    let fixture = Fixture::start();
    let cache = tempfile::tempdir().unwrap();
    let engine = AudioEngine::with_output(
        Arc::new(crate::cache::DiskCache::with_base_dir(cache.path().to_owned()).unwrap()), |_| {},
        false, 0.2, StreamingQuality::Original,
        std::env::var_os("PULSE_TEST_REAL_AUDIO").is_none().then_some(paced_sink),
    );
    engine.send(AudioCommand::SetClient(Some(Arc::new(HttpProvider {
        url: fixture.url.clone(),
        client: reqwest::Client::builder().no_proxy().build().unwrap(),
    }))));
    engine.send(AudioCommand::SetScrobbleEnabled(false));

    queue(&engine, &["long", "short"]);
    wait(&engine, "track starts while HTTP is gated", |state| playing(state, "long", 0.0));
    wait(&engine, "continuous playback advances", |state| state.position_secs > 0.2);
    engine.send(AudioCommand::Seek(60.0));
    wait(&engine, "seek beyond the download frontier", |state| state.is_loading && state.position_secs == 60.0);
    engine.send(AudioCommand::SetVolume(0.1));
    wait(&engine, "controls respond during buffering", |state| state.is_loading && state.volume == 0.1);
    engine.send(AudioCommand::Seek(40.0));
    engine.send(AudioCommand::Seek(10.0));
    wait(&engine, "last seek wins while earlier ones are blocked", |state| playing(state, "long", 10.0));
    engine.send(AudioCommand::Seek(2.0));
    wait(&engine, "backward seek in buffered FLAC", |state| playing(state, "long", 2.0));

    engine.send(AudioCommand::Seek(60.0));
    wait(&engine, "second out-of-buffer seek", |state| state.is_loading && state.position_secs == 60.0);
    engine.send(AudioCommand::Next);
    wait(&engine, "Next cancels the blocked seek", |state| playing(state, "short", 0.0));
    engine.send(AudioCommand::Pause);
    wait(&engine, "pause", |state| !state.is_playing && !state.is_loading);
    engine.send(AudioCommand::SeekLyric { song_id: "long".into(), seconds: 1.5 });
    engine.send(AudioCommand::SeekLyric { song_id: "short".into(), seconds: 0.8 });
    wait(&engine, "matching lyric seek retains pause", |state| {
        !state.is_playing && !state.is_loading && state.position_secs == 0.8
    });
    engine.send(AudioCommand::Resume);
    wait(&engine, "last track ends normally", |state| {
        !state.is_playing && !state.is_loading && state.error.is_none() && state.position_secs >= 2.0
    });
    engine.send(AudioCommand::Resume);
    wait(&engine, "replay begins at zero", |state| playing(state, "short", 0.0));
    wait(&engine, "replayed track ends", |state| !state.is_playing && state.position_secs >= 2.0);
    engine.send(AudioCommand::SeekLyric { song_id: "short".into(), seconds: 0.8 });
    wait(&engine, "lyric seek restarts finished track", |state| playing(state, "short", 0.8));

    queue(&engine, &["cut"]);
    wait(&engine, "cut stream starts before EOF", |state| playing(state, "cut", 0.0));
    engine.send(AudioCommand::Seek(60.0));
    wait(&engine, "seek stays pending across reconnect", |state| state.is_loading && state.position_secs == 60.0);
    let deadline = Instant::now() + Duration::from_secs(5);
    while fixture.state.cut_requests.load(Ordering::Relaxed) < 4 {
        assert!(Instant::now() < deadline, "cut stream was not reopened");
        thread::sleep(Duration::from_millis(10));
    }
    fixture.state.release.store(true, Ordering::Relaxed);
    wait(&engine, "pending seek completes after transfer recovery", |state| playing(state, "cut", 60.0));

    queue(&engine, &["bad", "short"]);
    wait(&engine, "repeatedly interrupted stream starts", |state| playing(state, "bad", 0.0));
    engine.send(AudioCommand::Seek(60.0));
    wait(&engine, "permanent interruption surfaces an error", |state| {
        !state.is_playing && !state.is_loading && state.error.is_some()
    });
    engine.send(AudioCommand::Next);
    wait(&engine, "Next recovers after a permanent interruption", |state| playing(state, "short", 0.0));

    queue(&engine, &["short", "long"]);
    wait(&engine, "short track starts before auto advance", |state| playing(state, "short", 0.0));
    wait(&engine, "continuous playback advances the queue", |state| playing(state, "long", 0.0));
    engine.send(AudioCommand::ClearQueue);
}

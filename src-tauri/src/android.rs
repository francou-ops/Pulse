use super::*;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Default)]
struct RemoteOutput(Mutex<Option<Arc<Mutex<Value>>>>);

pub fn set_output(app: &tauri::AppHandle, output: Option<Value>) {
    if let Ok(mut target) = app.state::<RemoteOutput>().0.lock() {
        *target = output.map(|device| Arc::new(Mutex::new(device)));
    }
}

fn target(app: &tauri::AppHandle) -> Option<Arc<Mutex<Value>>> {
    app.state::<RemoteOutput>().0.lock().ok()?.clone()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

async fn refresh_remote(app: tauri::AppHandle) {
    let mut ticker = tokio::time::interval(Duration::from_millis(1500));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        ticker.tick().await;
        let Some(output) = target(&app) else { continue };
        let Some(id) = output
            .lock()
            .ok()
            .and_then(|device| device["deviceId"].as_str().map(str::to_owned))
        else {
            continue;
        };
        let Some(state) = app.try_state::<AppState>() else {
            continue;
        };
        let Ok(Ok(devices)) =
            tokio::time::timeout(Duration::from_secs(3), connect_get_devices(state)).await
        else {
            continue;
        };
        if let Some(device) = devices
            .into_iter()
            .find(|device| device["deviceId"].as_str() == Some(id.as_str()))
        {
            if let Ok(mut current) = output.lock() {
                *current = device;
            }
        }
    }
}

pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("pulsemedia")
        .setup(|app, api| {
            let bridge = api.register_android_plugin("cl.pulse.app", "PulseMediaPlugin")?;
            app.manage(bridge.clone());
            app.manage(RemoteOutput::default());
            tauri::async_runtime::spawn(refresh_remote(app.clone()));
            let app = app.clone();
            std::thread::spawn(move || {
                let mut last = String::new();
                let mut last_queue = Vec::new();
                let mut last_downloads = Vec::new();
                let mut downloads = Vec::new();
                let mut last_scan = std::time::Instant::now() - Duration::from_secs(10);
                loop {
                    std::thread::sleep(Duration::from_millis(500));
                    let Some(state) = app.try_state::<AppState>() else {
                        continue;
                    };
                    let pb = state.audio.snapshot();
                    let remote = target(&app).and_then(|snapshot| snapshot.lock().ok().map(|device| device.clone()));
                    let remote_id = remote.as_ref().and_then(|device| device["deviceId"].as_str());
                    let local_song = pb.current_song.as_ref();
                    let (id, title, artist, cover, mut data) = if let Some(device) = remote.as_ref() {
                        let remote_song = device["songId"].as_str().unwrap_or_default();
                        let id = if remote_song.is_empty() { String::new() } else {
                            format!("remote:{}:{remote_song}", remote_id.unwrap_or_default())
                        };
                        let age = now_ms().saturating_sub(device["updatedAt"].as_u64().unwrap_or_else(now_ms));
                        let reported_playing = device["isPlaying"].as_bool().unwrap_or(false);
                        let playing = reported_playing && age <= 8_000;
                        let duration = device["durationSec"].as_f64().unwrap_or(0.0);
                        let elapsed = if reported_playing { age.min(8_000) as f64 / 1000.0 } else { 0.0 };
                        let position = device["positionSec"].as_f64().unwrap_or(0.0) + elapsed;
                        let position = if duration > 0.0 { position.min(duration) } else { position };
                        (id, device["title"].as_str(), device["artist"].as_str(), device["coverArt"].as_str(), json!({
                            "playing": playing, "position": (position * 1000.0) as i64,
                            "duration": (duration * 1000.0) as i64,
                            "remoteId": remote_id, "outputName": device["deviceName"].as_str().unwrap_or_default(),
                            "volume": device["volume"].as_f64().unwrap_or(1.0)
                        }))
                    } else {
                        (local_song.map(|song| song.id.clone()).unwrap_or_default(),
                        local_song.map(|song| song.title.as_str()), local_song.map(|song| song.artist.as_str()),
                        local_song.and_then(|song| song.cover_art.as_deref()), json!({
                            "playing":pb.is_playing, "loading":pb.is_loading,
                            "position": (pb.position_secs*1000.) as i64,
                            "duration": (pb.duration_secs*1000.) as i64
                        }))
                    };
                    data["id"] = json!(id);
                    if last_scan.elapsed() >= Duration::from_secs(5) {
                        downloads = get_client(&state).map(|client| client.downloads.list()).unwrap_or_default();
                        last_scan = std::time::Instant::now();
                    }
                    let download_ids: Vec<_> = downloads.iter().take(100).map(|t| t.song.id.clone()).collect();
                    if download_ids != last_downloads {
                        data["downloads"] = json!(downloads.iter().take(100).map(|t|
                            json!({"id":t.song.id,"title":t.song.title,"artist":t.song.artist})).collect::<Vec<_>>());
                    }
                    if id != last {
                        data["title"] = json!(title.unwrap_or_default());
                        data["artist"] = json!(artist.unwrap_or_default());
                    }
                    let queue = pb.queue.iter().take(if remote_id.is_some() { 0 } else { 100 });
                    let ids: Vec<_> = queue.clone().map(|song| song.id.clone()).collect();
                    if ids != last_queue {
                        data["tracks"] = json!(queue
                            .map(|s| json!({"id":s.id,"title":s.title,"artist":s.artist}))
                            .collect::<Vec<_>>());
                    }
                    let Ok(reply) = bridge.run_mobile_plugin::<Value>("syncPlayback", data) else {
                        continue;
                    };
                    if id != last {
                        if let Some(cover) = cover {
                            let handle = app.clone();
                            let song_id = id.clone();
                            let native = bridge.clone();
                            let cover = cover.to_owned();
                            tauri::async_runtime::spawn(async move {
                                if let Ok(art) = get_cover_art(cover, Some(320), handle.state()).await {
                                    let _: Result<Value, _> = native.run_mobile_plugin(
                                        "artwork", json!({"id":song_id, "image":art.data_url}));
                                }
                            });
                        }
                    }
                    last = id;
                    last_queue = ids;
                    last_downloads = download_ids;
                    if let Some(id) = remote_id {
                        if reply["target"].as_str() != Some(id) { continue }
                        let action = match reply["command"].as_str().unwrap_or_default() {
                            "play" => "play",
                            "pause" => "pause",
                            "next" => "next",
                            "previous" => "prev",
                            "seek" => "seek",
                            "volume" => "volume",
                            _ => continue,
                        };
                        let mut payload = json!({"targetDeviceId": id, "action": action});
                        if let Some(value) = reply["value"].as_f64() {
                            payload["value"] = json!(if action == "seek" { value / 1000.0 } else { value });
                        }
                        tauri::async_runtime::block_on(async {
                            let _ = tokio::time::timeout(Duration::from_secs(2), connect_send_command(state, payload)).await;
                        });
                        continue;
                    }
                    if reply["target"].is_string() { continue }
                    match reply["command"].as_str().unwrap_or_default() {
                        "play" => state.audio.send(AudioCommand::Resume),
                        "pause" => state.audio.send(AudioCommand::Pause),
                        "next" => state.audio.send(AudioCommand::Next),
                        "previous" => state.audio.send(AudioCommand::Prev),
                        "seek" => {
                            if let Some(ms) = reply["value"].as_u64() {
                                state.audio.send(AudioCommand::Seek(ms as f64 / 1000.));
                            }
                        }
                        "offline" => {
                            let songs: Vec<_> = downloads.iter().take(100).map(|t| t.song.clone()).collect();
                            if let Some(start_index) = songs.iter().position(|song| Some(song.id.as_str()) == reply["value"].as_str()) {
                                state.audio.send(AudioCommand::PlayQueue {
                                    songs, start_index, position: None, original: false, paused: false,
                                    offline_only: true,
                                });
                            }
                        }
                        "select" => {
                            if let Some(i) = last_queue
                                .iter()
                                .position(|id| Some(id.as_str()) == reply["value"].as_str())
                            {
                                state.audio.send(AudioCommand::PlayQueueIndex(i));
                            }
                        }
                        _ => {}
                    }
                }
            });
            Ok(())
        })
        .build()
}

use super::*;
use serde_json::{json, Value};
use std::time::Duration;

pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("pulsemedia")
        .setup(|app, api| {
            let bridge = api.register_android_plugin("cl.pulse.app", "PulseMediaPlugin")?;
            app.manage(bridge.clone());
            let app = app.clone();
            std::thread::spawn(move || {
                let mut last = String::new();
                let mut last_queue = Vec::new();
                loop {
                    std::thread::sleep(Duration::from_millis(500));
                    let Some(state) = app.try_state::<AppState>() else {
                        continue;
                    };
                    let pb = state.audio.snapshot();
                    let id = pb
                        .current_song
                        .as_ref()
                        .map(|s| s.id.clone())
                        .unwrap_or_default();
                    if id.is_empty() && last.is_empty() && pb.queue.is_empty() {
                        continue;
                    }
                    let mut data = json!({
                        "id": id, "playing":pb.is_playing, "loading":pb.is_loading,
                        "position": (pb.position_secs*1000.) as i64,
                        "duration": (pb.duration_secs*1000.) as i64
                    });
                    if id != last {
                        if let Some(song) = pb.current_song {
                            data["title"] = json!(song.title);
                            data["artist"] = json!(song.artist);
                            if let Some(cover) = song.cover_art {
                                let handle = app.clone();
                                let song_id = id.clone();
                                let native = bridge.clone();
                                tauri::async_runtime::spawn(async move {
                                    if let Ok(art) =
                                        get_cover_art(cover, Some(320), handle.state()).await
                                    {
                                        let _: Result<Value, _> = native.run_mobile_plugin(
                                            "artwork",
                                            json!({"id":song_id, "image":art.data_url}),
                                        );
                                    }
                                });
                            }
                        }
                    }
                    let ids: Vec<_> = pb.queue.iter().map(|s| s.id.clone()).collect();
                    if ids != last_queue {
                        data["tracks"] = json!(pb
                            .queue
                            .iter()
                            .take(100)
                            .map(|s| json!({"id":s.id,"title":s.title,"artist":s.artist}))
                            .collect::<Vec<_>>());
                    }
                    let Ok(reply) = bridge.run_mobile_plugin::<Value>("syncPlayback", data) else {
                        continue;
                    };
                    last = id;
                    last_queue = ids;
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

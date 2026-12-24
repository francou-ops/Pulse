use super::*;
use serde_json::{json, Value};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone)]
struct Device {
    id: String,
    name: String,
}

#[derive(Default)]
pub struct Registration(Mutex<Option<Device>>);

#[tauri::command]
pub fn register_connect(
    device_id: String,
    device_name: String,
    registration: State<'_, Registration>,
) -> Result<(), String> {
    if device_id.is_empty()
        || device_id.len() > 128
        || !device_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err("Identificador Pulse Connect inválido.".into());
    }
    *registration
        .0
        .lock()
        .map_err(|_| "Registro de Pulse Connect bloqueado")? = Some(Device {
        id: device_id,
        name: device_name.chars().take(80).collect(),
    });
    Ok(())
}

#[tauri::command]
pub async fn connect_device_name(app: tauri::AppHandle) -> Option<String> {
    #[cfg(target_os = "android")]
    {
        let handle = app.state::<tauri::plugin::PluginHandle<tauri::Wry>>();
        let result = handle
            .run_mobile_plugin_async::<Value>("deviceName", json!({}))
            .await
            .ok()?;
        result["name"].as_str().map(str::to_owned)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        tokio::task::spawn_blocking(|| {
            fn name(program: &str, args: &[&str]) -> Option<String> {
                let output = std::process::Command::new(program)
                    .args(args)
                    .output()
                    .ok()?;
                let name = String::from_utf8(output.stdout).ok()?.trim().to_owned();
                (output.status.success() && !name.is_empty()).then_some(name)
            }
            if cfg!(target_os = "macos") {
                name("/usr/sbin/scutil", &["--get", "ComputerName"])
                    .or_else(|| name("/usr/sbin/scutil", &["--get", "LocalHostName"]))
                    .or_else(|| name("/bin/hostname", &["-s"]))
            } else {
                name("hostnamectl", &["--pretty"]).or_else(|| name("hostname", &["-s"]))
            }
        })
        .await
        .ok()
        .flatten()
    }
}

pub fn start(app: tauri::AppHandle) {
    let heartbeat = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(1500));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tick.tick().await;
            let Some((device, url, _)) = session(&heartbeat) else {
                continue;
            };
            publish(&heartbeat, &device, &url).await;
        }
    });

    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tick.tick().await;
            let Some((device, url, client)) = session(&app) else {
                continue;
            };
            let state = app.state::<AppState>();
            let Ok(commands) = state
                .music_req
                .connect_poll_commands(&url, &device.id)
                .await
            else {
                continue;
            };
            for command in commands {
                if !same_session(&app, &device, &url, &client) {
                    break;
                }
                apply_command(&app, &device, &url, &client, &command).await;
            }
        }
    });
}

fn session(app: &tauri::AppHandle) -> Option<(Device, String, SubsonicClient)> {
    let registration = app.state::<Registration>();
    let device = registration.0.lock().ok()?.clone()?;
    let state = app.state::<AppState>();
    let client = get_client(&state).ok()?;
    let url = state.config.lock().ok()?.music_req_url.trim().to_owned();
    (!url.is_empty()).then_some((device, url, client))
}

fn same_session(
    app: &tauri::AppHandle,
    device: &Device,
    url: &str,
    client: &SubsonicClient,
) -> bool {
    session(app).is_some_and(|(current, relay, library)| {
        current.id == device.id && relay == url && library.account == client.account
    })
}

async fn publish(app: &tauri::AppHandle, device: &Device, url: &str) {
    let state = app.state::<AppState>();
    let playback = state.audio.snapshot();
    if playback.is_loading {
        return;
    }
    let song = playback.current_song.as_ref();
    let _ = state.music_req.connect_post_state(url, json!({
        "deviceId": device.id,
        "deviceName": device.name,
        "platform": if cfg!(target_os = "android") { "android" } else { "desktop" },
        "songId": song.map(|s| &s.id),
        "title": song.map(|s| &s.title),
        "artist": song.map(|s| &s.artist),
        "album": song.map(|s| &s.album),
        "coverArt": song.and_then(|s| s.cover_art.as_deref()),
        "isPlaying": playback.is_playing,
        "positionSec": playback.position_secs,
        "durationSec": playback.duration_secs,
        "volume": playback.volume,
        "updatedAt": SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64,
    })).await;
}

async fn apply_command(
    app: &tauri::AppHandle,
    device: &Device,
    url: &str,
    client: &SubsonicClient,
    command: &Value,
) {
    let state = app.state::<AppState>();
    let action = command["action"].as_str().unwrap_or_default();
    let value = command["value"].as_f64().filter(|v| v.is_finite());
    let song_id = command["songId"]
        .as_str()
        .or_else(|| command["song_id"].as_str())
        .filter(|id| !id.is_empty());
    if let Some(id) =
        song_id.filter(|_| matches!(action, "play" | "pause" | "transfer" | "transfer_paused"))
    {
        let paused = matches!(action, "pause" | "transfer_paused");
        let Ok(song) = client.get_song(id).await else {
            return;
        };
        if !same_session(app, device, url, client) {
            return;
        }
        let snapshot = state.audio.snapshot();
        let mut songs = snapshot.queue;
        let mut start_index = songs.iter().position(|s| s.id == id);
        if let Some(queue) = command["queueIds"].as_array().filter(|q| !q.is_empty()) {
            let mut lookups = tokio::task::JoinSet::new();
            for (index, id) in queue.iter().filter_map(Value::as_str).take(12).enumerate() {
                let (id, client) = (id.to_owned(), client.clone());
                lookups.spawn(async move { (index, client.get_song(&id).await.ok()) });
            }
            let mut next = Vec::new();
            let _ = tokio::time::timeout(Duration::from_millis(2000), async {
                while let Some(result) = lookups.join_next().await {
                    if let Ok((index, Some(track))) = result {
                        next.push((index, track));
                    }
                }
            })
            .await;
            if !same_session(app, device, url, client) {
                return;
            }
            next.sort_by_key(|(index, _)| *index);
            songs = vec![song.clone()];
            songs.extend(next.into_iter().map(|(_, track)| track));
            start_index = Some(0);
        }
        let start_index = start_index.unwrap_or_else(|| {
            songs = vec![song];
            0
        });
        state.audio.send(AudioCommand::PlayQueue {
            songs,
            start_index,
            position: Some(value.unwrap_or_default().max(0.0)),
            original: false,
            paused,
                offline_only: false,
        });
        return; // The heartbeat reports actual playback after decoding.
    }
    if matches!(action, "play" | "pause") && value.is_some() {
        return;
    }
    let cmd = match action {
        "play" => AudioCommand::Resume,
        "pause" => AudioCommand::Pause,
        "toggle" => AudioCommand::TogglePause,
        "next" => AudioCommand::Next,
        "prev" => AudioCommand::Prev,
        "seek" => match value {
            Some(v) => AudioCommand::Seek(v.max(0.0)),
            None => return,
        },
        "volume" => match value {
            Some(v) => AudioCommand::SetVolume(v.clamp(0.0, 1.0) as f32),
            None => return,
        },
        _ => return,
    };
    state.audio.send(cmd);
}

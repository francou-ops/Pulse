mod lan;
#[cfg(target_os = "android")]
mod android;
mod audio;
mod cache;
mod config;
mod downloads;
mod media;
mod models;
mod music_req;
mod subsonic;

use audio::{AudioCommand, AudioEngine};
use cache::DiskCache;
use downloads::DownloadedTrack;
use models::{
    Album, AlbumDetail, AppConfig, Artist, ArtistDetail, CacheStats, ConnectionStatus,
    CoverArtPayload, HomeData, LyricsPayload, MusicReqJob, MusicReqRequestBody,
    MusicReqRequestResponse, MusicReqSearchItem, PlaybackState, Playlist, PlaylistDetail,
    RepeatMode, SearchResults, ServerLibraryArtist, Song, StarredData, StreamingQuality,
};
use music_req::MusicReqClient;
use std::sync::{Arc, Mutex};
use subsonic::SubsonicClient;
use tauri::{Emitter, Manager, State};

struct AppState {
    config: Mutex<AppConfig>,
    client: Mutex<Option<SubsonicClient>>,
    music_req: MusicReqClient,
    cache: Arc<DiskCache>,
    audio: AudioEngine,
}

fn get_client(state: &AppState) -> Result<SubsonicClient, String> {
    state
        .client
        .lock()
        .map_err(|_| "Estado interno bloqueado".to_string())?
        .clone()
        .ok_or_else(|| "No conectado a Navidrome".to_string())
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.config.lock().map(|c| c.clone()).unwrap_or_default()
}

#[tauri::command]
async fn restore_session(state: State<'_, AppState>) -> Result<ConnectionStatus, String> {
    let cfg = state
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();

    let (Some(server_url), Some(username)) = (cfg.server_url.clone(), cfg.username.clone()) else {
        return Ok(ConnectionStatus {
            connected: false,
            server_url: None,
            username: None,
            server_version: None,
            error: None,
        });
    };

    let password = match config::load_password(&username, &server_url) {
        Ok(p) => p,
        Err(e) => {
            return Ok(ConnectionStatus {
                connected: false,
                server_url: Some(server_url),
                username: Some(username),
                server_version: None,
                error: Some(e),
            });
        }
    };

    let client = SubsonicClient::new(server_url.clone(), username.clone(), password)?;
    match client.session_ping().await {
        Ok(ver) => {
            state.audio.send(AudioCommand::SetClient(Some(client.clone())));
            state.audio.send(AudioCommand::SetQuality(cfg.streaming_quality.clone()));
            state.audio.send(AudioCommand::SetScrobbleEnabled(cfg.scrobble_enabled));
            if let Ok(mut guard) = state.client.lock() {
                *guard = Some(client);
            }
            Ok(ConnectionStatus {
                connected: true,
                server_url: Some(server_url),
                username: Some(username),
                server_version: Some(ver),
                error: None,
            })
        }
        Err((true,_)) if !client.downloads.list().is_empty() => {
            state.audio.send(AudioCommand::PreferOffline(true));
            state.audio.send(AudioCommand::SetScrobbleEnabled(cfg.scrobble_enabled));
            state.audio.send(AudioCommand::SetClient(Some(client.clone())));
            *state.client.lock().map_err(|_| "Sesión bloqueada")? = Some(client);
            Ok(ConnectionStatus { connected: true, server_url: Some(server_url), username: Some(username),
                server_version: None, error: Some("Modo sin conexión".into()) })
        }
        Err((_,e)) => Ok(ConnectionStatus {
            connected: false,
            server_url: Some(server_url),
            username: Some(username),
            server_version: None,
            error: Some(e),
        }),
    }
}

#[tauri::command]
async fn connect_server(
    server_url: String,
    username: String,
    password: String,
    state: State<'_, AppState>,
) -> Result<ConnectionStatus, String> {
    let url = config::normalize_server_url(&server_url)?;
    let user = username.trim().to_string();
    if user.is_empty() || password.is_empty() {
        return Err("Usuario y contraseña son obligatorio".to_string());
    }

    let client = SubsonicClient::new(url.clone(), user.clone(), password.clone())?;
    let ver = client.ping().await?;

    // Store password strictly in native OS keyring
    config::store_password(&user, &url, &password)?;

    let mut cfg = state
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    cfg.server_url = Some(url.clone());
    cfg.username = Some(user.clone());
    config::save_config(&cfg)?;

    if let Ok(mut guard) = state.config.lock() {
        *guard = cfg.clone();
    }
    if let Ok(mut guard) = state.client.lock() {
        *guard = Some(client.clone());
    }
    state.audio.send(AudioCommand::PreferOffline(cfg.prefer_offline));
    state.audio.send(AudioCommand::SetClient(Some(client)));
    state.audio.send(AudioCommand::SetQuality(cfg.streaming_quality));
    state.audio.send(AudioCommand::SetScrobbleEnabled(cfg.scrobble_enabled));

    Ok(ConnectionStatus {
        connected: true,
        server_url: Some(url),
        username: Some(user),
        server_version: Some(ver),
        error: None,
    })
}

#[tauri::command]
fn logout(state: State<'_, AppState>) -> Result<(), String> {
    let cfg = state.config.lock().map(|c| c.clone()).unwrap_or_default();
    if let (Some(url), Some(user)) = (cfg.server_url.as_deref(), cfg.username.as_deref()) {
        let _ = config::delete_password(user, url);
    }
    let next_cfg = AppConfig {
        server_url: None,
        username: None,
        ..cfg
    };
    config::save_config(&next_cfg)?;
    if let Ok(mut guard) = state.config.lock() {
        *guard = next_cfg;
    }
    if let Ok(mut guard) = state.client.lock() {
        *guard = None;
    }
    lan::revoke_stream();
    state.audio.send(AudioCommand::ClearQueue);
    state.audio.send(AudioCommand::SetClient(None));
    Ok(())
}

#[tauri::command]
fn update_settings(
    streaming_quality: StreamingQuality,
    download_quality: Option<StreamingQuality>,
    prefer_offline: Option<bool>,
    lrclib_enabled: bool,
    scrobble_enabled: bool,
    music_req_url: Option<String>,
    music_req_api_key: Option<String>,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let mut cfg = state.config.lock().map(|c| c.clone()).unwrap_or_default();
    if let Some(q) = download_quality { cfg.download_quality = q; }
    if let Some(v) = prefer_offline { cfg.prefer_offline = v; }
    cfg.streaming_quality = streaming_quality.clone();
    cfg.lrclib_enabled = lrclib_enabled;
    cfg.scrobble_enabled = scrobble_enabled;
    if let Some(raw_url) = music_req_url {
        let normalized = config::normalize_server_url(&raw_url)?;
        cfg.music_req_url = normalized.clone();
        if let Some(api_key) = music_req_api_key {
            config::store_music_req_api_key(&normalized, &api_key)?;
        }
    }
    config::save_config(&cfg)?;
    if let Ok(mut guard) = state.config.lock() {
        *guard = cfg.clone();
    }
    state.audio.send(AudioCommand::PreferOffline(cfg.prefer_offline));
    state.audio.send(AudioCommand::SetQuality(streaming_quality));
    state.audio.send(AudioCommand::SetScrobbleEnabled(scrobble_enabled));
    Ok(cfg)
}

#[tauri::command]
fn set_quality_live(
    streaming_quality: StreamingQuality,
    apply_now: bool,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let mut cfg = state.config.lock().map(|c| c.clone()).unwrap_or_default();
    cfg.streaming_quality = streaming_quality.clone();
    config::save_config(&cfg)?;
    if let Ok(mut guard) = state.config.lock() {
        *guard = cfg.clone();
    }
    if apply_now {
        state
            .audio
            .send(AudioCommand::ReloadCurrentWithQuality(streaming_quality));
    } else {
        state.audio.send(AudioCommand::SetQuality(streaming_quality));
    }
    Ok(cfg)
}

#[tauri::command]
async fn ping_server(state: State<'_, AppState>) -> Result<String, String> {
    let client = get_client(&state)?;
    client.ping().await
}

#[tauri::command]
async fn get_home(state: State<'_, AppState>) -> Result<HomeData, String> {
    get_client(&state)?.get_home().await
}

#[tauri::command]
async fn get_albums(
    list_type: Option<String>,
    size: Option<u32>,
    offset: Option<u32>,
    state: State<'_, AppState>,
) -> Result<Vec<Album>, String> {
    let t = list_type.unwrap_or_else(|| "alphabeticalByName".to_string());
    get_client(&state)?
        .get_album_list(&t, size.unwrap_or(80), offset.unwrap_or(0))
        .await
}

#[tauri::command]
async fn get_album(id: String, state: State<'_, AppState>) -> Result<AlbumDetail, String> {
    get_client(&state)?.get_album(&id).await
}

#[tauri::command]
async fn get_artists(state: State<'_, AppState>) -> Result<Vec<Artist>, String> {
    get_client(&state)?.get_artists().await
}

#[tauri::command]
async fn get_artist(id: String, state: State<'_, AppState>) -> Result<ArtistDetail, String> {
    get_client(&state)?.get_artist(&id).await
}

#[tauri::command]
async fn get_playlists(state: State<'_, AppState>) -> Result<Vec<Playlist>, String> {
    get_client(&state)?.get_playlists().await
}

#[tauri::command]
async fn get_playlist(id: String, state: State<'_, AppState>) -> Result<PlaylistDetail, String> {
    get_client(&state)?.get_playlist(&id).await
}

#[tauri::command]
async fn get_starred(state: State<'_, AppState>) -> Result<StarredData, String> {
    get_client(&state)?.get_starred().await
}

#[tauri::command]
async fn toggle_star(
    id: String,
    kind: String,
    starred: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    get_client(&state)?.set_star(&id, &kind, starred).await?;
    if kind == "song" {
        state
            .audio
            .send(AudioCommand::UpdateSongStarred { song_id: id, starred });
    }
    Ok(())
}

#[tauri::command]
async fn search_library(query: String, state: State<'_, AppState>) -> Result<SearchResults, String> {
    get_client(&state)?.search(&query).await
}

#[tauri::command]
async fn get_cover_art(
    cover_id: String,
    size: Option<u32>,
    state: State<'_, AppState>,
) -> Result<CoverArtPayload, String> {
    let sz = size.unwrap_or(500);
    let client = get_client(&state)?;
    let cache_key = format!("{}_{cover_id}_{sz}",client.account);
    if let Some(hit) = state.cache.get_cover(&cache_key) {
        return Ok(hit);
    }
    let (bytes, mime) = client.fetch_cover_art(&cover_id, sz).await?;
    Ok(state.cache.put_cover(&cache_key, &bytes, &mime))
}

#[tauri::command]
async fn get_lyrics(song: Song, state: State<'_, AppState>) -> Result<LyricsPayload, String> {
    let client = get_client(&state)?;
    let key = format!("{}_{}",client.account,song.id);
    if let Some(cached) = state.cache.get_lyrics(&key) {
        return Ok(cached);
    }

    if let Some(nav_lyrics) = client.get_lyrics_by_song_id(&song.id).await? {
        state.cache.put_lyrics(&key, &nav_lyrics);
        return Ok(nav_lyrics);
    }

    let lrclib_enabled = state
        .config
        .lock()
        .map(|c| c.lrclib_enabled)
        .unwrap_or(true);
    if lrclib_enabled {
        if let Ok(Some(lrc)) = client
            .fetch_lrclib_lyrics(&song.artist, &song.title, &song.album, song.duration)
            .await
        {
            state.cache.put_lyrics(&key, &lrc);
            return Ok(lrc);
        }
    }

    Ok(LyricsPayload {
        source: "none".to_string(),
        synced: false,
        lines: Vec::new(),
        plain: None,
    })
}

#[tauri::command]
fn get_cache_stats(state: State<'_, AppState>) -> CacheStats {
    state.cache.stats()
}

#[tauri::command]
fn clear_cache(state: State<'_, AppState>) -> Result<(), String> {
    state.cache.clear()
}

#[tauri::command]
fn get_playback_state(state: State<'_, AppState>) -> PlaybackState {
    state.audio.snapshot()
}

#[tauri::command]
async fn get_song(id: String, state: State<'_, AppState>) -> Result<Song, String> {
    get_client(&state)?.get_song(&id).await
}

#[tauri::command]
fn set_playing(playing: bool, state: State<'_, AppState>) {
    state.audio.send(if playing { AudioCommand::Resume } else { AudioCommand::Pause });
}

#[tauri::command]
fn play_queue(paused: Option<bool>, position: Option<f64>, original: Option<bool>, songs: Vec<Song>, start_index: usize, state: State<'_, AppState>) {
    state
        .audio
        .send(AudioCommand::PlayQueue { songs, start_index, position, original: original.unwrap_or(false), paused: paused.unwrap_or(false) });
}

#[tauri::command]
fn play_queue_index(index: usize, state: State<'_, AppState>) {
    state.audio.send(AudioCommand::PlayQueueIndex(index));
}

#[tauri::command]
fn enqueue_song(song: Song, state: State<'_, AppState>) {
    state.audio.send(AudioCommand::Enqueue(song));
}

#[tauri::command]
fn enqueue_songs(songs: Vec<Song>, state: State<'_, AppState>) {
    state.audio.send(AudioCommand::EnqueueMany(songs));
}

#[tauri::command]
fn play_next_songs(songs: Vec<Song>, state: State<'_, AppState>) {
    state.audio.send(AudioCommand::PlayNextMany(songs));
}

#[tauri::command]
async fn add_to_playlist(
    playlist_id: String,
    song_ids: Vec<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    get_client(&state)?
        .add_songs_to_playlist(&playlist_id, &song_ids)
        .await
}

#[tauri::command]
async fn create_playlist(
    name: String,
    song_ids: Vec<String>,
    state: State<'_, AppState>,
) -> Result<Playlist, String> {
    get_client(&state)?.create_playlist(&name, &song_ids).await
}

#[tauri::command]
fn toggle_pause(state: State<'_, AppState>) {
    state.audio.send(AudioCommand::TogglePause);
}

#[tauri::command]
fn next_track(state: State<'_, AppState>) {
    state.audio.send(AudioCommand::Next);
}

#[tauri::command]
fn prev_track(state: State<'_, AppState>) {
    state.audio.send(AudioCommand::Prev);
}

#[tauri::command]
fn seek_to(seconds: f64, state: State<'_, AppState>) {
    state.audio.send(AudioCommand::Seek(seconds));
}

#[tauri::command]
fn set_volume(volume: f32, state: State<'_, AppState>) {
    let clamped = volume.clamp(0.0, 1.0);
    state.audio.send(AudioCommand::SetVolume(clamped));
    if let Ok(mut guard) = state.config.lock() {
        guard.volume = clamped;
        let _ = config::save_config(&guard);
    }
}

#[tauri::command]
fn set_shuffle(enabled: bool, state: State<'_, AppState>) {
    state.audio.send(AudioCommand::SetShuffle(enabled));
}

#[tauri::command]
fn set_repeat(mode: RepeatMode, state: State<'_, AppState>) {
    state.audio.send(AudioCommand::SetRepeat(mode));
}

#[tauri::command]
fn remove_from_queue(index: usize, state: State<'_, AppState>) {
    state.audio.send(AudioCommand::RemoveFromQueue(index));
}

#[tauri::command]
fn move_queue_item(from: usize, to: usize, state: State<'_, AppState>) {
    state.audio.send(AudioCommand::MoveQueueItem { from, to });
}

#[tauri::command]
fn clear_queue(state: State<'_, AppState>) {
    state.audio.send(AudioCommand::ClearQueue);
}

#[tauri::command]
async fn music_req_search(
    query: String,
    item_type: String,
    state: State<'_, AppState>,
) -> Result<Vec<MusicReqSearchItem>, String> {
    let base_url = state
        .config
        .lock()
        .map(|c| c.music_req_url.clone())
        .unwrap_or_else(|_| models::default_music_req_url());
    state.music_req.search(&base_url, &query, &item_type).await
}

#[tauri::command]
async fn music_req_request(
    body: MusicReqRequestBody,
    state: State<'_, AppState>,
) -> Result<MusicReqRequestResponse, String> {
    let base_url = state
        .config
        .lock()
        .map(|c| c.music_req_url.clone())
        .unwrap_or_else(|_| models::default_music_req_url());
    state.music_req.request_download(&base_url, &body).await
}

#[tauri::command]
async fn music_req_jobs(state: State<'_, AppState>) -> Result<Vec<MusicReqJob>, String> {
    let base_url = state
        .config
        .lock()
        .map(|c| c.music_req_url.clone())
        .unwrap_or_else(|_| models::default_music_req_url());
    state.music_req.list_jobs(&base_url).await
}

#[tauri::command]
async fn music_req_delete_job(
    job_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let base_url = state
        .config
        .lock()
        .map(|c| c.music_req_url.clone())
        .unwrap_or_else(|_| models::default_music_req_url());
    state.music_req.delete_job(&base_url, &job_id).await
}

#[tauri::command]
async fn music_req_album_tracks(
    album_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<MusicReqSearchItem>, String> {
    let base_url = state
        .config
        .lock()
        .map(|c| c.music_req_url.clone())
        .unwrap_or_else(|_| models::default_music_req_url());
    state.music_req.album_tracks(&base_url, &album_id).await
}

#[tauri::command]
async fn music_req_library(
    state: State<'_, AppState>,
) -> Result<Vec<ServerLibraryArtist>, String> {
    let base_url = state
        .config
        .lock()
        .map(|c| c.music_req_url.clone())
        .unwrap_or_else(|_| models::default_music_req_url());
    state.music_req.list_library(&base_url).await
}

#[tauri::command]
async fn music_req_delete_library(
    pin: String,
    path: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let base_url = state
        .config
        .lock()
        .map(|c| c.music_req_url.clone())
        .unwrap_or_else(|_| models::default_music_req_url());
    state
        .music_req
        .delete_library_item(&base_url, &pin, &path)
        .await
}

#[tauri::command]
async fn fetch_remote_image(
    url: String,
    state: State<'_, AppState>,
) -> Result<CoverArtPayload, String> {
    let cache_key = format!("remote_{url}");
    if let Some(hit) = state.cache.get_cover(&cache_key) {
        return Ok(hit);
    }
    let (bytes, mime) = state.music_req.fetch_image_bytes(&url).await?;
    Ok(state.cache.put_cover(&cache_key, &bytes, &mime))
}

#[tauri::command]
fn list_downloads(state: State<'_, AppState>) -> Vec<DownloadedTrack> {
    get_client(&state).map(|c| c.downloads.list()).unwrap_or_default()
}

#[tauri::command]
async fn download_song(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    song: Song,
    quality: Option<StreamingQuality>,
) -> Result<DownloadedTrack, String> {
    let client = get_client(&state)?;
    let chosen_quality = match quality {
        Some(q) => q,
        None => state
            .config
            .lock()
            .map(|c| c.download_quality.clone())
            .unwrap_or(StreamingQuality::Mp3_320),
    };
    let bytes = client.fetch_with_progress(&song.id, &chosen_quality, |received,total| {
        let _ = app.emit("download-progress", (&song.id, received, total));
    }).await?;
    client.downloads.save_track(song, chosen_quality, &bytes)
}

#[tauri::command]
fn delete_download(state: State<'_, AppState>, song_id: String) -> Result<(), String> {
    get_client(&state)?.downloads.delete(&song_id)
}

#[tauri::command]
fn clear_downloads(state: State<'_, AppState>) -> Result<(), String> {
    get_client(&state)?.downloads.clear()
}

#[tauri::command]
async fn connect_post_state(
    state: State<'_, AppState>,
    payload: serde_json::Value,
) -> Result<(), String> {
    let url = state
        .config
        .lock()
        .map(|c| c.music_req_url.clone())
        .unwrap_or_default();
    if url.trim().is_empty() {
        return Ok(());
    }
    state.music_req.connect_post_state(&url, payload).await
}

#[tauri::command]
async fn connect_get_devices(
    state: State<'_, AppState>,
) -> Result<Vec<serde_json::Value>, String> {
    let url = state
        .config
        .lock()
        .map(|c| c.music_req_url.clone())
        .unwrap_or_default();
    if url.trim().is_empty() {
        return Ok(Vec::new());
    }
    state.music_req.connect_get_devices(&url).await
}

#[tauri::command]
async fn connect_send_command(
    state: State<'_, AppState>,
    payload: serde_json::Value,
) -> Result<(), String> {
    let url = state
        .config
        .lock()
        .map(|c| c.music_req_url.clone())
        .unwrap_or_default();
    if url.trim().is_empty() {
        return Err("Configura la URL de music-req en Ajustes.".to_string());
    }
    state.music_req.connect_send_command(&url, payload).await
}

#[tauri::command]
async fn connect_poll_commands(
    state: State<'_, AppState>,
    device_id: String,
) -> Result<Vec<serde_json::Value>, String> {
    let url = state
        .config
        .lock()
        .map(|c| c.music_req_url.clone())
        .unwrap_or_default();
    if url.trim().is_empty() {
        return Ok(Vec::new());
    }
    state.music_req.connect_poll_commands(&url, &device_id).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android::plugin());
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init());

    builder
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("Pulse"));
            config::set_config_dir(data_dir.clone());
            let cfg = config::load_config();
            let cache_dir = app
                .path()
                .app_cache_dir()
                .unwrap_or_else(|_| dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("com.pulse.music"));
            let cache = Arc::new(DiskCache::with_base_dir(cache_dir).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?);
            let music_req = MusicReqClient::new().map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
            let audio = AudioEngine::new(
                app.handle().clone(),
                cfg.prefer_offline,
                cfg.volume,
                cfg.streaming_quality.clone(),
            );
            app.manage(lan::Devices::default());
            app.manage(AppState {
                config: Mutex::new(cfg),
                client: Mutex::new(None),
                music_req,
                cache,
                audio,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            restore_session,
            lan::discover_lan, lan::control_lan,
            connect_server,
            logout,
            update_settings,
            set_quality_live,
            ping_server,
            get_home,
            get_albums,
            get_album,
            get_artists,
            get_artist,
            get_playlists,
            get_playlist,
            get_starred,
            toggle_star,
            search_library,
            get_cover_art,
            get_lyrics,
            get_cache_stats,
            clear_cache,
            get_playback_state,
            get_song, set_playing, play_queue,
            play_queue_index,
            enqueue_song,
            enqueue_songs,
            play_next_songs,
            add_to_playlist,
            create_playlist,
            toggle_pause,
            next_track,
            prev_track,
            seek_to,
            set_volume,
            set_shuffle,
            set_repeat,
            remove_from_queue,
            move_queue_item,
            clear_queue,
            music_req_search,
            music_req_request,
            music_req_jobs,
            music_req_delete_job,
            music_req_album_tracks,
            music_req_library,
            music_req_delete_library,
            fetch_remote_image,
            list_downloads,
            download_song,
            delete_download,
            clear_downloads,
            connect_post_state,
            connect_get_devices,
            connect_send_command,
            connect_poll_commands,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            eprintln!("Error ejecutando Pulse: {e}");
        });
}

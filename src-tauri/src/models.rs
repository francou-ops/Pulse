use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StreamingQuality {
    Original,
    Mp3_320,
    Mp3_192,
    #[serde(rename = "opus_160", alias = "opus160")]
    Opus160,
}

impl Default for StreamingQuality {
    fn default() -> Self {
        Self::Original
    }
}

impl StreamingQuality {
    pub fn as_subsonic_params(&self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Original => None,
            Self::Mp3_320 => Some(("mp3", "320")),
            Self::Mp3_192 => Some(("mp3", "192")),
            Self::Opus160 => Some(("mp3", "128")),
        }
    }

    pub fn display_label(&self) -> &'static str {
        match self {
            Self::Original => "Original",
            Self::Mp3_320 => "MP3 320",
            Self::Mp3_192 => "MP3 192",
            Self::Opus160 => "MP3 128",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub server_url: Option<String>,
    pub username: Option<String>,
    #[serde(default)]
    pub streaming_quality: StreamingQuality,
    #[serde(default = "default_true")]
    pub lrclib_enabled: bool,
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default = "default_true")]
    pub scrobble_enabled: bool,
    #[serde(default = "default_music_req_url")]
    pub music_req_url: String,
    #[serde(default = "default_download_quality")]
    pub download_quality: StreamingQuality,
    #[serde(default = "default_true")]
    pub prefer_offline: bool,
}

fn default_true() -> bool {
    true
}

fn default_download_quality() -> StreamingQuality {
    StreamingQuality::Mp3_320
}

fn default_volume() -> f32 {
    0.8
}

pub fn default_music_req_url() -> String {
    String::new()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            server_url: None,
            username: None,
            streaming_quality: StreamingQuality::Original,
            lrclib_enabled: true,
            volume: 0.8,
            scrobble_enabled: true,
            music_req_url: default_music_req_url(),
            download_quality: default_download_quality(),
            prefer_offline: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionStatus {
    pub connected: bool,
    pub server_url: Option<String>,
    pub username: Option<String>,
    pub server_version: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Song {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub album: String,
    pub album_id: Option<String>,
    pub cover_art: Option<String>,
    pub duration: u32,
    pub track: Option<u32>,
    pub disc_number: Option<u32>,
    pub year: Option<u32>,
    pub suffix: Option<String>,
    pub bit_rate: Option<u32>,
    pub sampling_rate: Option<u32>,
    pub bit_depth: Option<u32>,
    #[serde(default)]
    pub genre: Option<String>,
    pub starred: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub cover_art: Option<String>,
    pub year: Option<u32>,
    pub song_count: u32,
    pub duration: u32,
    pub genre: Option<String>,
    pub starred: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumDetail {
    pub album: Album,
    pub songs: Vec<Song>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub cover_art: Option<String>,
    pub album_count: u32,
    pub starred: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDetail {
    pub artist: Artist,
    pub albums: Vec<Album>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub comment: Option<String>,
    pub song_count: u32,
    pub duration: u32,
    pub cover_art: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDetail {
    pub playlist: Playlist,
    pub songs: Vec<Song>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeData {
    pub recent: Vec<Album>,
    pub newest: Vec<Album>,
    pub frequent: Vec<Album>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarredData {
    pub songs: Vec<Song>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub songs: Vec<Song>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsPayload {
    pub source: String, // "navidrome" | "lrclib" | "none"
    pub synced: bool,
    pub lines: Vec<LyricLine>,
    pub plain: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverArtPayload {
    pub data_url: String,
    pub accent_rgb: String, // e.g. "236, 72, 153"
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RepeatMode {
    Off,
    All,
    One,
}

impl Default for RepeatMode {
    fn default() -> Self {
        Self::Off
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackState {
    pub current_song: Option<Song>,
    pub queue: Vec<Song>,
    pub queue_index: usize,
    pub is_playing: bool,
    pub is_loading: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub error: Option<String>,
    pub quality_label: String,
}

impl Default for PlaybackState {
    fn default() -> Self {
        Self {
            current_song: None,
            queue: Vec::new(),
            queue_index: 0,
            is_playing: false,
            is_loading: false,
            position_secs: 0.0,
            duration_secs: 0.0,
            volume: 0.8,
            shuffle: false,
            repeat: RepeatMode::Off,
            error: None,
            quality_label: "Original".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStats {
    pub cover_count: usize,
    pub lyrics_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicReqSearchItem {
    pub id: String,
    #[serde(rename = "type")]
    pub item_type: String, // "track" | "album"
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub album_id: Option<String>,
    pub year: Option<u32>,
    #[serde(default)]
    pub duration_sec: u32,
    pub cover_url: Option<String>,
    #[serde(default)]
    pub in_library: bool,
    #[serde(default)]
    pub library_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicReqRequestBody {
    #[serde(rename = "type")]
    pub item_type: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub year: Option<u32>,
    pub duration_sec: u32,
    pub cover_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replace: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replace_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicReqRequestResponse {
    pub job_id: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicReqJob {
    #[serde(rename = "type", default)]
    pub item_type: Option<String>,
    #[serde(default)]
    pub track_count: Option<u32>,
    #[serde(default)]
    pub tracks_done: Option<u32>,
    pub job_id: String,
    pub title: String,
    pub artist: String,
    pub cover_url: Option<String>,
    pub status: String, // "searching" | "downloading" | "tagging" | "done" | "error"
    #[serde(default)]
    pub progress: f32,
    #[serde(default)]
    pub speed_bytes_sec: u64,
    #[serde(default)]
    pub eta_sec: Option<u64>,
    pub error_msg: Option<String>,
    #[serde(default)]
    pub retry_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerLibraryItem {
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub track_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerLibraryArtist {
    pub artist: String,
    #[serde(default)]
    pub items: Vec<ServerLibraryItem>,
}

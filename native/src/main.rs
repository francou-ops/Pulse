#[path = "../../src-tauri/src/audio.rs"]
mod audio;
#[path = "../../src-tauri/src/cache.rs"]
mod cache;
#[path = "../../src-tauri/src/config.rs"]
mod config;
mod discovery;
#[path = "../../src-tauri/src/downloads.rs"]
mod downloads;
#[path = "../../src-tauri/src/media.rs"]
mod media;
#[path = "../../src-tauri/src/models.rs"]
mod models;
#[path = "../../src-tauri/src/music_req.rs"]
mod music_req;
mod plex;
mod plex_auth;
use discovery::{ActivityArtSource, DiscoveryCover};
mod session;
#[path = "../../src-tauri/src/subsonic.rs"]
mod subsonic;

use audio::{AudioCommand, AudioEngine, PlaybackProvider};
use cache::DiskCache;
use models::{
    Album, Artist, MusicReqJob, MusicReqRequestBody, MusicReqSearchItem, Playlist, Song,
    StreamingQuality,
};
use session::{Playback, Server, Session};
use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel, Weak};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{
    atomic::{AtomicI32, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};
use subsonic::SubsonicClient;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;

slint::include_modules!();
const PAGE: usize = 24;
const GRID_COVER: u32 = 420;
const TRACK_COVER: u32 = 96;
const GRID_COVERS_IN_MEMORY: usize = 16;
const ARTIST_COVER: u32 = 344;
const ARTIST_COVERS_IN_MEMORY: usize = 20;
const TRACK_COVERS_IN_MEMORY: usize = 40;

#[derive(Clone)]
enum Library {
    Navidrome(Arc<SubsonicClient>),
    Plex(Arc<plex::Plex>),
}

impl Library {
    async fn connect(server: &Server, credential: String) -> Result<Self, String> {
        if server.provider == "plex" {
            let client = plex::Plex::connect(&server.url, &server.user, &credential).await?;
            return Ok(Self::Plex(Arc::new(client)));
        }
        let client = SubsonicClient::new(server.url.clone(), server.user.clone(), credential)?;
        client.ping().await?;
        Ok(Self::Navidrome(Arc::new(client)))
    }

    fn playback(&self) -> Arc<dyn PlaybackProvider> {
        match self {
            Self::Navidrome(client) => client.clone(),
            Self::Plex(client) => client.clone(),
        }
    }

    async fn albums(&self, offset: usize) -> Result<Vec<Album>, String> {
        match self {
            Self::Navidrome(client) => {
                client
                    .get_album_list("alphabeticalByName", PAGE as u32, offset as u32)
                    .await
            }
            Self::Plex(client) => client.albums(offset, PAGE).await,
        }
    }

    async fn artists(&self) -> Result<Vec<Artist>, String> {
        match self {
            Self::Navidrome(client) => client.get_artists().await,
            Self::Plex(client) => client.artists().await,
        }
    }

    async fn artist(&self, id: &str) -> Result<Vec<Album>, String> {
        match self {
            Self::Navidrome(client) => Ok(client.get_artist(id).await?.albums),
            Self::Plex(client) => client.artist_albums(id).await,
        }
    }

    async fn album(&self, id: &str) -> Result<Vec<Song>, String> {
        match self {
            Self::Navidrome(client) => Ok(client.get_album(id).await?.songs),
            Self::Plex(client) => client.tracks(id).await,
        }
    }

    async fn search(&self, query: &str) -> Result<Vec<Song>, String> {
        match self {
            Self::Navidrome(client) => Ok(client.search(query).await?.songs),
            Self::Plex(client) => client.search(query).await,
        }
    }

    async fn favorite(&self, song: &Song, favorite: bool) -> Result<(), String> {
        match self {
            Self::Navidrome(client) => client.set_star(&song.id, "song", favorite).await,
            Self::Plex(client) => client.rate_track(&song.id, favorite).await,
        }
    }

    async fn favorites(&self) -> Result<Vec<Song>, String> {
        match self {
            Self::Navidrome(client) => Ok(client.get_starred().await?.songs),
            Self::Plex(client) => client.favorites().await,
        }
    }

    async fn playlists(&self) -> Result<Vec<Playlist>, String> {
        match self {
            Self::Navidrome(client) => client.get_playlists().await,
            Self::Plex(client) => client.playlists().await,
        }
    }

    async fn playlist(&self, id: &str) -> Result<Vec<Song>, String> {
        match self {
            Self::Navidrome(client) => Ok(client.get_playlist(id).await?.songs),
            Self::Plex(client) => client.playlist(id).await,
        }
    }
}

enum SearchHit {
    Artist(Artist),
    Album(Album),
    Track(Song),
}

impl SearchHit {
    fn cover(&self) -> Option<String> {
        match self {
            Self::Artist(item) => item.cover_art.clone(),
            Self::Album(item) => item.cover_art.clone(),
            Self::Track(item) => item.cover_art.clone(),
        }
    }
}

enum Input {
    Connect(Server, String),
    StartPlex,
    CancelPlex,
    PlexAuthorized(u64, Result<plex_auth::AuthorizedPlex, String>),
    PickPlex(usize),
    PlexSelected(u64, Result<(Server, String, plex::Plex), String>),
    Browse(String),
    Search(String),
    TrackFilter(String, i32),
    PlayVisible(i32, bool, bool),
    Spotlight(String),
    SpotlightReady(u64, String, Result<models::SearchResults, String>),
    RequestSearch(String, bool),
    RequestSearchReady(i32, Result<Vec<MusicReqSearchItem>, String>),
    RequestResult(i32, String),
    RequestBack,
    RequestAlbumReady(
        i32,
        Result<(MusicReqSearchItem, Result<Vec<MusicReqSearchItem>, String>), String>,
    ),
    SpotlightPlay(String, usize, bool),
    Open(i32, usize, bool, bool),
    OpenNow(bool),
    Favorite,
    Similar,
    Download,
    DownloadFinished(u64, String, Result<(), String>),
    TrackAction(i32, usize, String),
    Filter(String),
    CreatePlaylist(String),
    AddToPlaylist(i32, usize, String),
    Quality(StreamingQuality, bool, bool),
    SetRelay(String, String),
    PreferOffline(bool),
    SettingsAction(String),
    SettingsPreference(String, bool),
    Lyrics(Song),
    PollRequests,
    RequestsReady(String, Result<Vec<MusicReqJob>, String>),
    RequestAction(String, String),
    TileComplete(i32, i32),
    Artwork(String, bool),
    Tile(i32, i32),
    Exit,
}

#[derive(Clone)]
enum View {
    Empty,
    Home(Vec<Album>, Vec<(String, usize)>),
    Albums(Vec<Album>),
    Artists(Arc<[Artist]>),
    Tracks(Vec<Song>),
    Favorites(Vec<Song>, String),
    Collection {
        cover: Option<String>,
        description: String,
        songs: Vec<Song>,
        playlist: bool,
    },
    Downloads(Vec<Song>),
    Playlists(Vec<Playlist>),
    Catalog(Vec<MusicReqSearchItem>),
}

#[derive(Clone)]
struct LibraryRowData {
    title: String,
    subtitle: String,
    track: Option<TrackRowData>,
}

#[derive(Clone)]
struct TrackRowData {
    id: String,
    duration: u32,
    starred: bool,
}

impl View {
    fn tracks(&self) -> Option<Vec<&Song>> {
        match self {
            Self::Favorites(songs, genre) => Some(
                songs
                    .iter()
                    .filter(|song| {
                        genre.is_empty() || song.genre.as_deref().map(str::trim) == Some(genre)
                    })
                    .collect(),
            ),
            Self::Tracks(songs) | Self::Downloads(songs) | Self::Collection { songs, .. } => {
                Some(songs.iter().collect())
            }
            _ => None,
        }
    }

    fn song_mut(&mut self, id: &str, starred: bool) {
        match self {
            Self::Favorites(songs, _) => songs.retain(|song| song.id != id || starred),
            Self::Tracks(songs) | Self::Downloads(songs) | Self::Collection { songs, .. } => {
                for song in songs.iter_mut().filter(|song| song.id == id) {
                    song.starred = starred;
                }
            }
            _ => {}
        }
    }

    fn rows(&self) -> Vec<LibraryRowData> {
        fn row(title: &str, subtitle: &str) -> LibraryRowData {
            LibraryRowData {
                title: title.to_owned(),
                subtitle: subtitle.to_owned(),
                track: None,
            }
        }
        if let Some(tracks) = self.tracks() {
            return tracks
                .into_iter()
                .map(|song| LibraryRowData {
                    title: song.title.clone(),
                    subtitle: song.artist.clone(),
                    track: Some(TrackRowData {
                        id: song.id.clone(),
                        duration: song.duration,
                        starred: song.starred,
                    }),
                })
                .collect();
        }
        match self {
            Self::Empty => vec![],
            Self::Home(albums, _) | Self::Albums(albums) => albums
                .iter()
                .map(|album| {
                    let subtitle = match album.year {
                        Some(year) => format!("{} · {year}", album.artist),
                        None => album.artist.clone(),
                    };
                    row(&album.name, &subtitle)
                })
                .collect(),
            Self::Artists(artists) => artists
                .iter()
                .map(|a| {
                    row(
                        &a.name,
                        &if a.album_count == 0 {
                            String::new()
                        } else {
                            album_count_label(a.album_count)
                        },
                    )
                })
                .collect(),
            Self::Playlists(playlists) => playlists
                .iter()
                .map(|p| row(&p.name, &format!("{} canciones", p.song_count)))
                .collect(),
            Self::Catalog(items) => items
                .iter()
                .map(|i| row(&i.title, &format!("{} · Solicitar", i.artist)))
                .collect(),
            _ => Vec::new(),
        }
    }
}

#[derive(Clone)]
struct Location {
    view: View,
    title: String,
    offset: usize,
    more: bool,
    grid_start: usize,
    remote_pages: bool,
    navigation_section: String,
}

#[derive(Default)]
struct PlexLogin {
    generation: u64,
    task: Option<tokio::task::AbortHandle>,
    authorized: Option<plex_auth::AuthorizedPlex>,
}

impl PlexLogin {
    fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        if let Some(task) = self.task.take() {
            task.abort();
        }
        self.authorized = None;
    }
}

struct Worker {
    window: Weak<PulseWindow>,
    audio: AudioEngine,
    cache: Arc<DiskCache>,
    session: Session,
    plex_client_id: String,
    plex_login: PlexLogin,
    library: Option<Library>,
    view: View,
    offset: usize,
    more: bool,
    view_id: Arc<AtomicI32>,
    tile_slots: Arc<tokio::sync::Semaphore>,
    artist_center: Arc<AtomicI32>,
    artwork_slot: Arc<tokio::sync::Semaphore>,
    requested_tiles: RefCell<HashSet<i32>>,
    decoded_tiles: Arc<Mutex<VecDeque<usize>>>,
    grid_start: usize,
    remote_pages: bool,
    visible_title: std::cell::RefCell<String>,
    navigation_section: String,
    track_query: String,
    track_sort: i32,
    spotlight: Vec<SearchHit>,
    discovery: Vec<MusicReqSearchItem>,
    request_album: Option<MusicReqSearchItem>,
    request_album_tracks: Vec<MusicReqSearchItem>,
    request_album_revision: i32,
    discovery_query: String,
    discovery_album_mode: bool,
    pending_requests: std::collections::HashMap<(String, String, String), Instant>,
    discovery_generation: Arc<AtomicI32>,
    discovery_task: Option<tokio::task::JoinHandle<()>>,
    discovery_revision: i32,
    spotlight_task: Option<tokio::task::JoinHandle<()>>,
    spotlight_generation: Arc<AtomicI32>,
    spotlight_query: String,
    relay: music_req::MusicReqClient,
    relay_url: String,
    home_requests: Vec<MusicReqJob>,
    requests_loading: bool,
    activity_art_sources: Vec<ActivityArtSource>,
    activity_art_generation: Arc<AtomicI32>,
    discovery_slots: Arc<tokio::sync::Semaphore>,
    download_quality: StreamingQuality,
    prefer_offline: bool,
    playlists: Vec<Playlist>,
    back: Vec<Location>,
    forward: Vec<Location>,
    offline_only: bool,
    stream_only: bool,
    input: mpsc::UnboundedSender<Input>,
    queued_downloads: Vec<Song>,
    attempted_downloads: HashSet<String>,
    active_download: Option<String>,
    download_task: Option<tokio::task::AbortHandle>,
    account_epoch: u64,
}

impl Worker {
    fn location(&self) -> Location {
        Location {
            view: self.view.clone(),
            title: self.visible_title.borrow().clone(),
            offset: self.offset,
            more: self.more,
            grid_start: self.grid_start,
            remote_pages: self.remote_pages,
            navigation_section: self.navigation_section.clone(),
        }
    }

    fn history(&self) {
        let back = !self.back.is_empty();
        let forward = !self.forward.is_empty();
        let _ = self.window.upgrade_in_event_loop(move |window| {
            window.set_can_go_back(back);
            window.set_can_go_forward(forward);
        });
    }

    fn restore(&mut self, location: Location) {
        self.view = location.view;
        self.offset = location.offset;
        self.more = location.more;
        self.grid_start = location.grid_start;
        self.remote_pages = location.remote_pages;
        self.navigation_section = location.navigation_section;
        self.display(&location.title);
        self.history();
    }

    fn display(&self, title: &str) {
        let title = title.to_owned();
        *self.visible_title.borrow_mut() = title.clone();
        let mut rows = self.view.rows();
        let paged_grid = matches!(
            self.view,
            View::Albums(_) | View::Artists(_) | View::Playlists(_)
        );
        let artist_grid = matches!(self.view, View::Artists(_));
        let playlists = matches!(self.view, View::Playlists(_));
        let collection = match &self.view {
            View::Collection {
                description,
                playlist,
                ..
            } => Some((description.clone(), *playlist)),
            _ => None,
        };
        let tracks = self.view.tracks().is_some();
        let (favorite_count, genres, genre) = match &self.view {
            View::Favorites(songs, genre) => (
                songs.len() as i32,
                songs
                    .iter()
                    .filter_map(|song| song.genre.as_deref())
                    .map(str::trim)
                    .filter(|genre| !genre.is_empty())
                    .map(str::to_owned)
                    .collect::<BTreeSet<_>>(),
                genre.clone(),
            ),
            _ => (0, BTreeSet::new(), String::new()),
        };
        let navigation_section = self.navigation_section.clone();
        let albums = matches!(self.view, View::Albums(_) | View::Home(..));
        let home = matches!(self.view, View::Home(..));
        let track_page = title == "Pistas";
        let track_query = self.track_query.clone();
        let track_sort = self.track_sort;
        let more = (!artist_grid && paged_grid || track_page)
            && (self.more
                || (paged_grid && !self.remote_pages && rows.len() > self.grid_start + PAGE));
        let previous = (!artist_grid && paged_grid || track_page)
            && if self.remote_pages {
                self.offset > 0
            } else {
                self.grid_start > 0
            };
        if paged_grid && !artist_grid {
            rows = rows.into_iter().skip(self.grid_start).take(PAGE).collect();
        }
        let sections: Vec<_> = match &self.view {
            View::Home(_, sections) => sections
                .iter()
                .map(|(title, count)| GridSection {
                    title: title.as_str().into(),
                    count: *count as i32,
                })
                .collect(),
            _ if paged_grid => vec![GridSection {
                title: "".into(),
                count: rows.len() as i32,
            }],
            _ => vec![],
        };
        let id = self.view_id.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        self.requested_tiles.borrow_mut().clear();
        self.artist_center.store(0, Ordering::Relaxed);
        let decoded_tiles = self.decoded_tiles.clone();
        let generation = self.view_id.clone();
        let downloads = if tracks {
            self.library
                .as_ref()
                .and_then(|library| library.playback().downloads())
                .map(|store| store.list())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let download_size = format_bytes(downloads.iter().map(|item| item.size_bytes).sum());
        let saved: HashSet<_> = downloads.into_iter().map(|item| item.song.id).collect();
        let _ = self.window.upgrade_in_event_loop(move |window| {
            if generation.load(Ordering::Relaxed) != id {
                return;
            }
            let entries: Vec<_> = rows
                .into_iter()
                .map(|row| LibraryRow {
                    title: row.title.into(),
                    subtitle: row.subtitle.into(),
                    song_id: row
                        .track
                        .as_ref()
                        .map(|song| song.id.as_str())
                        .unwrap_or_default()
                        .into(),
                    duration: row
                        .track
                        .as_ref()
                        .map(|song| clock(f64::from(song.duration)))
                        .unwrap_or_default()
                        .into(),
                    starred: row.track.as_ref().is_some_and(|song| song.starred),
                    downloaded: row
                        .track
                        .as_ref()
                        .is_some_and(|song| saved.contains(&song.id)),
                })
                .collect();
            decoded_tiles.lock().unwrap().clear();
            window.set_track_filter(track_query.into());
            window.set_track_sort(track_sort);

            window.set_navigation_section(navigation_section.into());
            window.set_track_rows(tracks);
            window.set_playlists_screen(playlists);
            window.set_collection(collection.is_some());
            let (description, is_playlist) = collection.unwrap_or_default();
            window.set_collection_description(description.into());
            window.set_collection_playlist(is_playlist);
            window.set_collection_art(slint::Image::default());
            window.set_favorite_count(favorite_count);
            window.set_genres(ModelRc::new(VecModel::from(
                genres
                    .into_iter()
                    .map(slint::SharedString::from)
                    .collect::<Vec<_>>(),
            )));
            window.set_genre(genre.into());
            window.set_download_size(download_size.into());
            window.set_grid_rows(ModelRc::default());
            window.set_cover_tiles(ModelRc::new(VecModel::from(vec![
                slint::Image::default();
                entries.len()
            ])));
            window.set_entries(ModelRc::new(VecModel::from(entries)));
            window.set_grid_sections(ModelRc::new(VecModel::from(sections)));
            window.set_home(home);
            window.set_album_grid(albums);
            window.set_artist_grid(artist_grid);
            window.set_grid(home || paged_grid);
            window.set_view_id(id);
            update_grid_rows(&window);
            window.set_can_load_more(more);
            window.set_previous_page(previous);
            window.set_screen_title(title.into());
        });
        if matches!(self.view, View::Collection { .. }) {
            let _ = self.input.send(Input::Tile(id, -1));
        }
    }

    fn checkpoint(&self) {
        let Some(library) = &self.library else { return };
        let snapshot = self.audio.snapshot();
        if snapshot.queue.is_empty() || snapshot.is_loading {
            return;
        }
        let key = format!("playback:{}", library.playback().account());
        let session = Playback {
            queue: snapshot.queue,
            index: snapshot.queue_index,
            position: snapshot.position_secs,
            offline_only: self.offline_only,
            stream_only: self.stream_only,
        };
        if let Err(error) = self.session.set(&key, &session) {
            eprintln!("No se pudo guardar la sesión de Pulse: {error}");
        }
    }

    async fn connect(&mut self, mut server: Server, credential: String) -> Result<(), String> {
        let credential = if server.provider == "plex" {
            credential.trim().to_owned()
        } else {
            credential
        };
        server.url = if server.provider == "plex" {
            plex_auth::server_url(&server.url, true)?
        } else {
            config::normalize_server_url(&server.url)?
        };
        let user = server.user.trim();
        if server.provider == "plex" && user.is_empty() {
            server.user = "Plex".into();
        } else {
            server.user = user.to_owned();
        }
        if server.user.is_empty() || credential.is_empty() {
            return Err("Completa el usuario y la credencial".into());
        }
        let library = Library::connect(&server, credential.clone()).await?;
        self.activate_library(server, credential, library).await
    }

    async fn activate_library(
        &mut self,
        server: Server,
        credential: String,
        library: Library,
    ) -> Result<(), String> {
        self.checkpoint();
        let navidrome = matches!(library, Library::Navidrome(_));
        let quality = if navidrome {
            self.session
                .get("streaming_quality")
                .map_err(|error| error.to_string())?
                .unwrap_or_default()
        } else {
            StreamingQuality::Original
        };
        let provider = library.playback();
        let downloads: Vec<Song> = self
            .session
            .get(&format!("downloads:{}", provider.account()))
            .map_err(|error| error.to_string())?
            .unwrap_or_default();
        let playback: Option<Playback> = self
            .session
            .get(&format!("playback:{}", provider.account()))
            .map_err(|error| error.to_string())?;
        credential_entry(&server)?
            .set_password(&credential)
            .map_err(|error| format!("No se pudo guardar la credencial en el llavero: {error}"))?;
        self.session
            .set("server", &server)
            .map_err(|error| error.to_string())?;

        self.plex_login.cancel();
        if let Some(task) = self.download_task.take() {
            task.abort();
        }
        self.account_epoch = self.account_epoch.wrapping_add(1);
        self.view_id.fetch_add(1, Ordering::Relaxed);
        self.active_download = None;
        self.attempted_downloads.clear();
        self.offline_only = false;
        self.stream_only = false;
        self.audio.send(AudioCommand::ClearQueue);
        self.audio.send(AudioCommand::SetClient(Some(provider)));
        self.audio.send(AudioCommand::SetQuality(quality));
        if let Some(saved) = playback.filter(|saved| saved.index < saved.queue.len()) {
            self.offline_only = saved.offline_only;
            self.stream_only = saved.stream_only;
            self.audio.send(AudioCommand::PlayQueue {
                songs: saved.queue,
                start_index: saved.index,
                position: Some(saved.position),
                original: saved.stream_only,
                paused: true,
                offline_only: saved.offline_only,
            });
        }
        self.queued_downloads = downloads;
        self.library = Some(library);
        self.playlists.clear();
        self.cancel_request_search();
        self.close_request_album();
        self.discovery.clear();
        self.pending_requests.clear();
        if let Some(task) = self.spotlight_task.take() {
            task.abort();
        }
        self.spotlight.clear();
        self.discovery_generation.fetch_add(1, Ordering::Relaxed);
        self.spotlight_generation.fetch_add(1, Ordering::Relaxed);
        let _ = self.window.upgrade_in_event_loop(|window| {
            window.set_request_results(ModelRc::default());
            window.set_request_covers(ModelRc::default());
            window.set_request_query("".into());
            window.set_request_album_open(false);
            window.set_spotlight_open(false);
        });
        self.display_playlist_options();
        self.home_requests.clear();
        self.back.clear();
        self.forward.clear();
        self.history();
        self.publish_activity();
        let request_enabled = !self.relay_url.is_empty();
        let prefer_original = self
            .session
            .get("force_original")
            .unwrap_or_default()
            .unwrap_or(self.stream_only);
        let epoch = self.account_epoch;
        let _ = self.window.upgrade_in_event_loop(move |window| {
            window.set_account_epoch(epoch as i32);
            window.set_server_url(server.url.into());
            window.set_server_user(server.user.into());
            window.set_transcoding(navidrome);
            window.set_stream_only(prefer_original);
            window.set_request_enabled(request_enabled);
            window.set_connected(true);
            window.set_server_label(
                if navidrome {
                    "Navidrome conectado"
                } else {
                    "Plex conectado"
                }
                .into(),
            );
            window.set_connection_open(false);
            window.set_plex_waiting(false);
            window.set_plex_choices(ModelRc::default());
            window.set_connection_message("".into());
            window.set_lyrics_open(false);
            window.set_queue_open(false);
            window.set_activity_open(false);
            window.set_now_id("".into());
            window.set_now_cover("".into());
            window.set_artwork(slint::Image::default());
            window.set_large_artwork(slint::Image::default());
            window.set_accent(default_accent());
            window.set_local_id("".into());
            window.set_local_title("".into());
            reset_lyrics(&window);
        });
        self.start_download();
        if let Err(error) = self.handle_browse("Inicio").await {
            self.view = View::Empty;
            self.display("Inicio");
            let _ = self
                .window
                .upgrade_in_event_loop(move |window| window.set_status(error.into()));
        }
        Ok(())
    }

    fn start_plex(&mut self) {
        self.plex_login.cancel();
        let generation = self.plex_login.generation;
        let client_id = self.plex_client_id.clone();
        let input = self.input.clone();
        self.plex_state(true, "", Vec::new());
        self.plex_login.task = Some(
            tokio::spawn(async move {
                let result = plex_auth::authorize(&client_id).await;
                let _ = input.send(Input::PlexAuthorized(generation, result));
            })
            .abort_handle(),
        );
    }

    fn plex_choices(&self) -> Vec<slint::SharedString> {
        self.plex_login
            .authorized
            .as_ref()
            .map(|authorized| {
                authorized
                    .servers
                    .iter()
                    .map(|server| server.name.as_str().into())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn plex_state(
        &self,
        waiting: bool,
        message: impl Into<String>,
        choices: Vec<slint::SharedString>,
    ) {
        let message = message.into();
        let _ = self.window.upgrade_in_event_loop(move |window| {
            window.set_plex_waiting(waiting);
            window.set_connection_message(message.into());
            window.set_plex_choices(ModelRc::new(VecModel::from(choices)));
        });
    }

    fn pick_plex(&mut self, index: usize) -> Result<(), String> {
        let authorized = self
            .plex_login
            .authorized
            .as_ref()
            .ok_or("Inicia sesión en Plex primero")?;
        let resource = authorized
            .servers
            .get(index)
            .cloned()
            .ok_or("Elige un servidor de Plex")?;
        let username = authorized.username.clone();
        let generation = self.plex_login.generation;
        let input = self.input.clone();
        if let Some(task) = self.plex_login.task.take() {
            task.abort();
        }
        self.plex_state(true, "", self.plex_choices());
        self.plex_login.task = Some(
            tokio::spawn(async move {
                let result = resource.connect(&username).await;
                let _ = input.send(Input::PlexSelected(generation, result));
            })
            .abort_handle(),
        );
        Ok(())
    }

    fn remember_downloads(&self) -> Result<(), String> {
        let provider = self
            .library
            .as_ref()
            .ok_or("Conecta un servidor")?
            .playback();
        self.session
            .set(
                &format!("downloads:{}", provider.account()),
                &self.queued_downloads,
            )
            .map_err(|error| error.to_string())
    }

    fn start_download(&mut self) {
        if self.active_download.is_some() {
            return;
        }
        let Some(provider) = self.library.as_ref().map(Library::playback) else {
            return;
        };
        let Some(song) = self
            .queued_downloads
            .iter()
            .find(|song| !self.attempted_downloads.contains(&song.id))
            .cloned()
        else {
            return;
        };
        let id = song.id.clone();
        let _ = self.attempted_downloads.insert(id.clone());
        self.active_download = Some(id.clone());
        let local_id = song.id.clone();
        let title = song.title.clone();
        let artist = song.artist.clone();
        let _ = self.window.upgrade_in_event_loop(move |window| {
            window.set_local_id(local_id.into());
            window.set_local_title(title.into());
            window.set_local_artist(artist.into());
            window.set_local_progress(-1.0);
        });
        let input = self.input.clone();
        let quality = if matches!(self.library, Some(Library::Plex(_))) {
            StreamingQuality::Original
        } else {
            self.download_quality.clone()
        };
        let window = self.window.clone();
        let epoch = self.account_epoch;
        self.download_task = Some(
            tokio::spawn(async move {
                let result = download_track(provider, song, quality, window, epoch as i32).await;
                let _ = input.send(Input::DownloadFinished(epoch, id, result));
            })
            .abort_handle(),
        );
    }

    async fn handle_browse(&mut self, name: &str) -> Result<(), String> {
        let client = self.library.clone().ok_or("Conecta un servidor")?;
        let view = match name {
            "Inicio" => {
                self.poll_requests();
                let home = match client {
                    Library::Navidrome(client) => client.get_home().await?,
                    Library::Plex(client) => models::HomeData {
                        newest: client.recently_added(12).await?,
                        recent: Vec::new(),
                        frequent: Vec::new(),
                    },
                };
                let mut albums = Vec::new();
                let mut sections = Vec::new();
                for (title, list) in [
                    ("Escuchados recientemente", home.recent),
                    ("Añadidos hace poco", home.newest),
                    ("Más escuchados", home.frequent),
                ] {
                    if !list.is_empty() {
                        sections.push((title.to_owned(), list.len()));
                        albums.extend(list);
                    }
                }
                View::Home(albums, sections)
            }
            "Artistas" => View::Artists(client.artists().await?.into()),
            "Ajustes" => View::Empty,
            "Álbumes" => View::Albums(client.albums(0).await?),
            "Favoritos" => View::Favorites(client.favorites().await?, String::new()),
            "Playlists" => {
                self.playlists = client.playlists().await?;
                self.display_playlist_options();
                View::Playlists(self.playlists.clone())
            }
            "Descargas" => View::Downloads(
                client
                    .playback()
                    .downloads()
                    .map(|store| store.list().into_iter().map(|track| track.song).collect())
                    .unwrap_or_default(),
            ),
            "Solicitudes" => {
                self.poll_requests();
                View::Empty
            }
            _ => return Ok(()),
        };
        self.remote_pages = name == "Álbumes";
        self.more =
            self.remote_pages && matches!(&view, View::Albums(albums) if albums.len() == PAGE);
        self.offset = 0;
        self.grid_start = 0;
        self.view = view;
        self.navigation_section = name.to_owned();
        self.display(name);
        Ok(())
    }

    async fn track_page(&mut self, client: &Library, offset: usize) -> Result<(), String> {
        let sort = match self.track_sort {
            1 => "titleSort:desc",
            2 => "grandparentTitle:asc",
            _ => "titleSort:asc",
        };
        let mut tracks = match client {
            Library::Plex(client) => client.track_page(offset, sort, &self.track_query).await?,
            Library::Navidrome(client) => client.track_page(offset, &self.track_query).await?,
        };
        if matches!(client, Library::Navidrome(_)) {
            let order = self.track_sort;
            tracks.sort_by_cached_key(|song| {
                if order == 2 {
                    (song.artist.to_lowercase(), song.title.to_lowercase())
                } else {
                    (song.title.to_lowercase(), song.artist.to_lowercase())
                }
            });
            if order == 1 {
                tracks.reverse();
            }
        }
        self.more = tracks.len() == 60;
        if offset == 0 || !tracks.is_empty() {
            self.view = View::Tracks(tracks);
            self.navigation_section = "Pistas".into();
            self.remote_pages = true;
            self.offset = offset;
            self.grid_start = 0;
        }
        self.display("Pistas");
        Ok(())
    }

    async fn handle(&mut self, input: Input) -> Result<(), String> {
        let input = match input {
            Input::Connect(server, secret) => {
                self.plex_login.cancel();
                return self.connect(server, secret).await;
            }
            Input::StartPlex => {
                self.start_plex();
                return Ok(());
            }
            Input::CancelPlex => {
                self.plex_login.cancel();
                self.plex_state(false, "", Vec::new());
                return Ok(());
            }
            Input::PlexAuthorized(generation, result) => {
                if generation == self.plex_login.generation {
                    self.plex_login.task = None;
                    match result {
                        Ok(authorized) => {
                            self.plex_login.authorized = Some(authorized);
                            let choices = self.plex_choices();
                            let message = if choices.is_empty() {
                                "Tu cuenta no tiene servidores Plex disponibles"
                            } else {
                                ""
                            };
                            self.plex_state(false, message, choices);
                        }
                        Err(error) => self.plex_state(false, error, Vec::new()),
                    }
                }
                return Ok(());
            }
            Input::PickPlex(index) => return self.pick_plex(index),
            Input::PlexSelected(generation, result) => {
                if generation == self.plex_login.generation {
                    self.plex_login.task = None;
                    let error = match result {
                        Ok((server, token, plex)) => self
                            .activate_library(server, token, Library::Plex(Arc::new(plex)))
                            .await
                            .err(),
                        Err(error) => Some(error),
                    };
                    if let Some(error) = error {
                        self.plex_state(false, error, self.plex_choices());
                    }
                }
                return Ok(());
            }
            input => input,
        };
        if self.library.is_none()
            && matches!(
                input,
                Input::Artwork(..)
                    | Input::Tile(..)
                    | Input::TileComplete(..)
                    | Input::Lyrics(_)
                    | Input::PollRequests
                    | Input::RequestsReady(..)
                    | Input::RequestSearchReady(..)
                    | Input::RequestAlbumReady(..)
                    | Input::DownloadFinished(..)
            )
        {
            return Ok(());
        }
        let client = self.library.clone().ok_or("Conecta un servidor")?;
        let current_id = self.view_id.load(Ordering::Relaxed);
        let previous = match &input {
            Input::Browse(name)
                if !matches!(
                    name.as_str(),
                    "back" | "forward" | "more" | "earlier" | "refresh"
                ) =>
            {
                Some(self.location())
            }
            Input::Search(_) | Input::Similar => Some(self.location()),
            Input::Open(id, _, _, false)
                if *id == current_id
                    && matches!(
                        self.view,
                        View::Home(..)
                            | View::Albums(_)
                            | View::Artists(_)
                            | View::Playlists(_)
                            | View::Catalog(_)
                    ) =>
            {
                Some(self.location())
            }
            _ => None,
        };
        match input {
            Input::Browse(name) if name == "refresh" => {
                let title = self.visible_title.borrow().clone();
                if matches!(&self.view, View::Home(..))
                    || matches!(
                        title.as_str(),
                        "Álbumes"
                            | "Artistas"
                            | "Favoritos"
                            | "Playlists"
                            | "Descargas"
                            | "Solicitudes"
                    )
                {
                    self.handle_browse(&title).await?;
                } else {
                    match &client {
                        Library::Navidrome(client) => {
                            client.ping().await?;
                        }
                        Library::Plex(_) => {
                            client.albums(0).await?;
                        }
                    }
                }
            }
            Input::Browse(name) if name == "back" || name == "forward" => {
                let current = self.location();
                let location = if name == "back" {
                    self.back.pop().inspect(|_| self.forward.push(current))
                } else {
                    self.forward.pop().inspect(|_| self.back.push(current))
                };
                if let Some(location) = location {
                    self.restore(location);
                }
            }
            Input::Browse(name)
                if self.navigation_section == "Pistas"
                    && matches!(name.as_str(), "more" | "earlier") =>
            {
                let offset = if name == "more" {
                    self.offset + 60
                } else {
                    self.offset.saturating_sub(60)
                };
                self.track_page(&client, offset).await?;
            }
            Input::Browse(name) if name == "Pistas" => self.track_page(&client, 0).await?,
            Input::PlayVisible(id, shuffled, original) if id == current_id => {
                if matches!(self.view, View::Tracks(_) | View::Favorites(..)) {
                    let tracks = self.view.tracks().unwrap_or_default();
                    if !tracks.is_empty() {
                        self.audio.send(AudioCommand::SetShuffle(shuffled));
                        let start = if shuffled {
                            rand::random::<usize>() % tracks.len()
                        } else {
                            0
                        };
                        let tracks = tracks.into_iter().cloned().collect();
                        self.play_tracks(tracks, start, original, false);
                    }
                }
            }
            Input::PlayVisible(..) => {}
            Input::TrackFilter(query, sort) => {
                self.track_query = query.trim().into();
                self.track_sort = sort;
                self.track_page(&client, 0).await?;
            }
            Input::Spotlight(query) => {
                if let Some(task) = self.spotlight_task.take() {
                    task.abort();
                }
                self.spotlight_query = query.clone();
                self.spotlight.clear();
                self.spotlight_generation.fetch_add(1, Ordering::Relaxed);
                let input = self.input.clone();
                let epoch = self.account_epoch;
                if !query.trim().is_empty() {
                    self.spotlight_task = Some(tokio::spawn(async move {
                        let term = query.trim();
                        let offline = client
                            .playback()
                            .downloads()
                            .map(|store| {
                                let term = term.to_lowercase();
                                store
                                    .list()
                                    .into_iter()
                                    .map(|item| item.song)
                                    .filter(|song| {
                                        format!("{} {} {}", song.title, song.album, song.artist)
                                            .to_lowercase()
                                            .contains(&term)
                                    })
                                    .take(15)
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        let result = match &client {
                            Library::Navidrome(client) => client.search(term).await,
                            Library::Plex(client) => client.library_search(term).await,
                        };
                        let result = match result {
                            Err(_) if !offline.is_empty() => Ok(models::SearchResults {
                                artists: Vec::new(),
                                albums: Vec::new(),
                                songs: offline,
                            }),
                            Ok(mut results) => {
                                let local: HashSet<_> =
                                    offline.iter().map(|song| song.id.as_str()).collect();
                                results
                                    .songs
                                    .retain(|song| !local.contains(song.id.as_str()));
                                results.songs.splice(0..0, offline);
                                results.songs.truncate(15);
                                Ok(results)
                            }
                            result => result,
                        };
                        let _ = input.send(Input::SpotlightReady(epoch, query, result));
                    }));
                }
            }
            Input::SpotlightReady(epoch, query, result) => {
                if epoch == self.account_epoch && self.spotlight_query == query {
                    let message = match result {
                        Ok(results) => {
                            self.spotlight = results
                                .artists
                                .into_iter()
                                .map(SearchHit::Artist)
                                .chain(results.albums.into_iter().map(SearchHit::Album))
                                .chain(results.songs.into_iter().map(SearchHit::Track))
                                .collect();
                            if self.spotlight.is_empty() {
                                "Sin resultados".into()
                            } else {
                                String::new()
                            }
                        }
                        Err(error) => error,
                    };
                    let store = client.playback().downloads();
                    let mut last = "";
                    let rows: Vec<_> = self
                        .spotlight
                        .iter()
                        .map(|hit| {
                            let (section, title, subtitle, detail, state) = match hit {
                                SearchHit::Artist(item) => (
                                    "ARTISTAS",
                                    item.name.clone(),
                                    if item.album_count > 0 {
                                        album_count_label(item.album_count)
                                    } else {
                                        String::new()
                                    },
                                    String::new(),
                                    "",
                                ),
                                SearchHit::Album(item) => (
                                    "ÁLBUMES",
                                    item.name.clone(),
                                    item.artist.clone(),
                                    item.year.map(|year| year.to_string()).unwrap_or_default(),
                                    "",
                                ),
                                SearchHit::Track(item) => (
                                    "EN TU BIBLIOTECA",
                                    item.title.clone(),
                                    format!("{} · {}", item.artist, item.album),
                                    clock(f64::from(item.duration)),
                                    if store
                                        .as_ref()
                                        .is_some_and(|store| store.get(&item.id).is_some())
                                    {
                                        "Descargada"
                                    } else {
                                        ""
                                    },
                                ),
                            };
                            let heading = if section == last { "" } else { section };
                            last = section;
                            DiscoverItem {
                                title: title.into(),
                                subtitle: subtitle.into(),
                                detail: detail.into(),
                                heading: heading.into(),
                                state: state.into(),
                            }
                        })
                        .collect();
                    let covers = self
                        .spotlight
                        .iter()
                        .map(|hit| hit.cover().map(DiscoveryCover::Library))
                        .collect();
                    self.show_discovery(Some(query), None, rows, covers, message);
                }
            }
            Input::SpotlightPlay(query, index, original) => {
                if self.spotlight_query == query {
                    match self.spotlight.get(index) {
                        Some(SearchHit::Artist(artist)) => {
                            let title = artist.name.clone();
                            let albums = client.artist(&artist.id).await?;
                            self.open_search_view(View::Albums(albums), "Artistas", &title);
                        }
                        Some(SearchHit::Album(album)) => {
                            let title = album.name.clone();
                            let songs = client.album(&album.id).await?;
                            let view = View::Collection {
                                cover: album.cover_art.clone(),
                                description: album.artist.clone(),
                                songs,
                                playlist: false,
                            };
                            self.open_search_view(view, "Álbumes", &title);
                        }
                        Some(SearchHit::Track(song)) => {
                            let id = song.id.clone();
                            let queue: Vec<_> = self
                                .spotlight
                                .iter()
                                .filter_map(|item| {
                                    if let SearchHit::Track(song) = item {
                                        Some(song.clone())
                                    } else {
                                        None
                                    }
                                })
                                .collect();
                            if let Some(index) = queue.iter().position(|song| song.id == id) {
                                self.play_tracks(queue, index, original, false);
                            }
                        }
                        None => return Ok(()),
                    }
                    let _ = self
                        .window
                        .upgrade_in_event_loop(|window| window.set_spotlight_open(false));
                }
            }
            Input::RequestSearch(query, albums) => self.find_requests(query, albums),
            Input::RequestSearchReady(revision, result) => {
                self.finish_request_search(revision, result)
            }
            Input::RequestBack => self.close_request_album(),
            Input::RequestAlbumReady(revision, result) => {
                self.finish_request_album(revision, result)
            }
            Input::RequestResult(index, action) => self.request_result(index, &action).await?,
            Input::Browse(name) if name == "more" || name == "earlier" => {
                let backwards = name == "earlier";
                if self.remote_pages {
                    let offset = if backwards {
                        self.offset.saturating_sub(PAGE)
                    } else {
                        self.offset + PAGE
                    };
                    let page = client.albums(offset).await?;
                    if page.is_empty() {
                        self.more = false;
                    } else {
                        self.offset = offset;
                        self.more = page.len() == PAGE;
                        self.view = View::Albums(page);
                    }
                    self.display("Álbumes");
                } else {
                    self.grid_start = if backwards {
                        self.grid_start.saturating_sub(PAGE)
                    } else {
                        self.grid_start + PAGE
                    };
                    let title = self.visible_title.borrow().clone();
                    self.display(&title);
                }
            }
            Input::Browse(name) => self.handle_browse(&name).await?,
            Input::Search(query) => {
                let query = query.trim();
                if query.is_empty() {
                    return Ok(());
                }
                let request =
                    self.navigation_section == "Solicitudes" && !self.relay_url.is_empty();
                let songs = if request {
                    Vec::new()
                } else {
                    client.search(query).await?
                };
                self.more = false;
                self.view = if songs.is_empty() && !self.relay_url.is_empty() {
                    View::Catalog(self.relay.search(&self.relay_url, query, "track").await?)
                } else {
                    View::Tracks(songs)
                };
                self.navigation_section.clear();
                self.display("Buscar");
            }
            Input::Download => {
                let song = self
                    .audio
                    .inspect(|s| s.current_song.clone())
                    .flatten()
                    .ok_or("Selecciona una canción")?;
                self.queue_download(song)?;
            }
            Input::TrackAction(id, index, action) if id == current_id => {
                let Some(song) = self
                    .view
                    .tracks()
                    .and_then(|tracks| tracks.get(index).map(|song| (*song).clone()))
                else {
                    return Ok(());
                };
                match action.as_str() {
                    "star" => self.toggle_star(&client, song).await?,
                    "queue" => self.audio.send(AudioCommand::Enqueue(song)),
                    "download" => self.queue_download(song)?,
                    "server" => self.play_tracks(vec![song], 0, true, false),
                    "remove-download" => {
                        let store = client
                            .playback()
                            .downloads()
                            .ok_or("Descargas no disponibles")?;
                        store.delete(&song.id)?;
                        self.handle_browse("Descargas").await?;
                    }
                    "playlists" => {
                        self.playlists = client.playlists().await?;
                        self.display_playlist_options();
                    }
                    _ => {}
                }
            }
            Input::AddToPlaylist(id, index, playlist) if id == current_id => {
                if let (Library::Navidrome(client), Some(song)) = (
                    &client,
                    self.view
                        .tracks()
                        .and_then(|tracks| tracks.get(index).map(|song| song.id.clone())),
                ) {
                    client.add_songs_to_playlist(&playlist, &[song]).await?;
                }
            }
            Input::CreatePlaylist(name) => {
                let name = name.trim();
                if name.is_empty() {
                    return Ok(());
                }
                if let Library::Navidrome(client) = &client {
                    client.create_playlist(name, &[]).await?;
                    self.handle_browse("Playlists").await?;
                }
            }
            Input::Filter(value) => {
                if let View::Favorites(_, genre) = &mut self.view {
                    *genre = value;
                    self.display("Favoritos");
                }
            }
            Input::Quality(quality, apply_now, download) => {
                if matches!(client, Library::Plex(_)) {
                    return Ok(());
                }
                let chosen = quality_index(&quality);
                if download {
                    self.session
                        .set("download_quality", &quality)
                        .map_err(|error| error.to_string())?;
                    self.download_quality = quality;
                } else {
                    self.session
                        .set("streaming_quality", &quality)
                        .map_err(|error| error.to_string())?;
                    if apply_now {
                        self.offline_only = false;
                        self.stream_only = false;
                    }
                    self.audio.send(if apply_now {
                        AudioCommand::ReloadCurrentWithQuality(quality)
                    } else {
                        AudioCommand::SetQuality(quality)
                    });
                }
                let _ = self.window.upgrade_in_event_loop(move |window| {
                    if download {
                        window.set_download_quality(chosen);
                    } else {
                        window.set_streaming_quality(chosen);
                    }
                });
            }
            Input::SettingsPreference(name, value) => match name.as_str() {
                "offline" => self.set_prefer_offline(value)?,
                "scrobble" => {
                    self.session
                        .set("scrobble", &value)
                        .map_err(|error| error.to_string())?;
                    self.audio.send(AudioCommand::SetScrobbleEnabled(value));
                    let _ = self
                        .window
                        .upgrade_in_event_loop(move |window| window.set_scrobble(value));
                }
                "original" => {
                    self.session
                        .set("force_original", &value)
                        .map_err(|error| error.to_string())?;
                    let _ = self
                        .window
                        .upgrade_in_event_loop(move |window| window.set_stream_only(value));
                }
                _ => {}
            },
            Input::SettingsAction(action) => self.settings_action(&client, &action).await?,
            Input::PreferOffline(prefer) => self.set_prefer_offline(prefer)?,
            Input::SetRelay(url, key) => {
                let url = if url.trim().is_empty() {
                    String::new()
                } else {
                    let url = config::normalize_server_url(&url)?;
                    let parsed = reqwest::Url::parse(&url)
                        .map_err(|_| "La URL del servicio no es válida")?;
                    if !matches!(parsed.scheme(), "http" | "https")
                        || parsed.host_str().is_none()
                        || parsed.password().is_some()
                        || !parsed.username().is_empty()
                    {
                        return Err("Usa una URL HTTP o HTTPS sin credenciales".into());
                    }
                    url
                };
                if !key.trim().is_empty() && !url.is_empty() {
                    config::store_music_req_api_key(&url, key.trim())?;
                }
                self.session
                    .set("music_req_url", &url)
                    .map_err(|error| error.to_string())?;
                self.cancel_request_search();
                self.discovery.clear();
                self.close_request_album();
                self.relay_url = url.clone();
                self.home_requests.clear();
                self.pending_requests.clear();
                self.requests_loading = false;
                self.publish_activity();
                self.find_requests(self.discovery_query.clone(), self.discovery_album_mode);
                let has_key = !url.is_empty() && config::load_music_req_api_key(&url).is_some();
                let _ = self.window.upgrade_in_event_loop(move |window| {
                    window.set_relay_key_saved(has_key);
                    window.set_request_enabled(!url.is_empty());
                    window.set_relay_url(url.into());
                });
                self.settings_message("Servicio guardado", false);
                self.poll_requests();
            }
            Input::Lyrics(song) => self.load_lyrics(&client, song),
            Input::PollRequests => self.poll_requests(),
            Input::RequestsReady(url, result) if self.relay_url == url => {
                self.requests_loading = false;
                match result {
                    Ok(jobs) => self.home_requests = jobs,
                    Err(error) => {
                        let _ = self.window.upgrade_in_event_loop(move |window| {
                            window.set_activity_error(error.into())
                        });
                        return Ok(());
                    }
                }
                self.publish_activity();
            }
            Input::RequestsReady(..) => {}
            Input::RequestAction(id, action) => {
                if let Some(job) = self.home_requests.iter().find(|job| job.job_id == id) {
                    match action.as_str() {
                        "retry" => {
                            let item_type = job
                                .item_type
                                .clone()
                                .ok_or("Busca el título para volver a solicitarlo.")?;
                            let album = if item_type == "album" {
                                job.title.clone()
                            } else {
                                String::new()
                            };
                            let body = MusicReqRequestBody {
                                item_type,
                                title: job.title.clone(),
                                artist: job.artist.clone(),
                                album,
                                year: None,
                                duration_sec: 0,
                                cover_url: job.cover_url.clone(),
                                replace: None,
                                replace_path: None,
                            };
                            self.relay.request_download(&self.relay_url, &body).await?;
                        }
                        "remove" => self.relay.delete_job(&self.relay_url, &id).await?,
                        _ => {}
                    }
                    self.poll_requests();
                }
            }
            Input::TileComplete(id, index) if id == current_id => {
                self.requested_tiles.borrow_mut().remove(&index);
            }
            Input::TrackAction(..) | Input::AddToPlaylist(..) | Input::TileComplete(..) => {}
            Input::DownloadFinished(epoch, _, _) if epoch != self.account_epoch => {}
            Input::DownloadFinished(_, id, result) => {
                self.active_download = None;
                self.download_task = None;
                let _ = self.window.upgrade_in_event_loop(|window| {
                    window.set_local_id("".into());
                    window.set_local_title("".into());
                });
                if result.is_ok() {
                    let downloaded_id = id.clone();
                    let _ = self.window.upgrade_in_event_loop(move |window| {
                        let rows = window.get_entries();
                        for index in 0..rows.row_count() {
                            if let Some(mut row) = rows.row_data(index) {
                                if row.song_id.as_str() == downloaded_id {
                                    row.downloaded = true;
                                    rows.set_row_data(index, row);
                                }
                            }
                        }
                    });
                    self.queued_downloads.retain(|song| song.id != id);
                    self.attempted_downloads.remove(&id);
                    self.remember_downloads()?;
                    if matches!(self.view, View::Downloads(_)) {
                        self.handle_browse("Descargas").await?;
                    }
                }
                self.start_download();
                self.publish_activity();
                result?;
            }
            Input::Similar => {
                let Library::Plex(plex) = client else {
                    return Err(
                        "Las recomendaciones sónicas dependen de Plex y su análisis de audio"
                            .into(),
                    );
                };
                let song = self
                    .audio
                    .inspect(|s| s.current_song.clone())
                    .flatten()
                    .ok_or("Selecciona una canción")?;
                let tracks = plex.similar(&song.id).await?;
                if tracks.is_empty() {
                    return Err("Plex no devolvió recomendaciones sónicas para esta canción".into());
                }
                self.more = false;
                self.view = View::Tracks(tracks);
                self.display("Similares");
            }
            Input::OpenNow(artist) => {
                let song = self.audio.inspect(|state| state.current_song.clone()).flatten();
                if let Some(song) = song {
                    if artist {
                        if let Some(id) = song.artist_id {
                            let albums = client.artist(&id).await?;
                            self.open_search_view(View::Albums(albums), "Artistas", &song.artist);
                        }
                    } else if let Some(id) = song.album_id {
                        let songs = client.album(&id).await?;
                        self.open_search_view(View::Collection {
                            cover: song.cover_art,
                            description: song.artist,
                            songs,
                            playlist: false,
                        }, "Álbumes", &song.album);
                    }
                }
            }
            Input::Favorite => {
                let song = self
                    .audio
                    .inspect(|state| state.current_song.clone())
                    .flatten();
                if let Some(song) = song {
                    self.toggle_star(&client, song).await?;
                }
            }
            Input::Tile(id, index) => self.load_tile(client.clone(), id, index),
            Input::Artwork(cover_id, large_needed) => {
                let epoch = self.account_epoch as i32;
                let provider = client.playback();
                let cache = self.cache.clone();
                let window = self.window.clone();
                let slots = self.artwork_slot.clone();
                let audio = self.audio.clone();
                tokio::spawn(async move {
                    let Ok(_permit) = slots.acquire_owned().await else {
                        return;
                    };
                    if !audio
                        .inspect(|state| {
                            state
                                .current_song
                                .as_ref()
                                .and_then(|song| song.cover_art.as_deref())
                                == Some(cover_id.as_str())
                        })
                        .unwrap_or(false)
                    {
                        return;
                    }
                    let Ok(path) = cached_cover(&provider, &cache, &cover_id, 512).await else {
                        let _ = window.upgrade_in_event_loop(move |window| {
                            if window.get_account_epoch() == epoch
                                && window.get_now_cover().as_str() == cover_id
                            {
                                window.set_accent(default_accent());
                            }
                        });
                        return;
                    };
                    let Ok(Ok((large, small, accent))) = tokio::task::spawn_blocking(move || {
                        let accent = cover_accent(&path).unwrap_or_else(default_accent);
                        let large = decode_cover(path, GRID_COVER)?;
                        let small = image::imageops::resize(
                            &large,
                            144,
                            144,
                            image::imageops::FilterType::Lanczos3,
                        );
                        Ok::<_, String>((large_needed.then(|| mask_cover(large, 20.0)), mask_cover(small, 22.0), accent))
                    })
                    .await
                    else {
                        return;
                    };
                    let _ = window.upgrade_in_event_loop(move |window| {
                        if window.get_account_epoch() == epoch
                            && window.get_now_cover().as_str() == cover_id
                        {
                            window.set_artwork(to_slint_image(small));
                            if let Some(large) = large.filter(|_| window.get_lyrics_open()) {
                                window.set_large_artwork(to_slint_image(large));
                            }
                            window.set_accent(accent);
                        }
                    });
                });
            }
            Input::Open(id, _, _, _) if id != current_id => {}
            Input::Open(_, index, stream_only, play_album) => match &self.view {
                View::Home(albums, _) | View::Albums(albums) => {
                    if let Some(album) = albums.get(self.grid_start + index) {
                        let title = album.name.clone();
                        let songs = client.album(&album.id).await?;
                        if play_album {
                            if !songs.is_empty() {
                                self.play_tracks(songs, 0, stream_only, false);
                            }
                        } else {
                            self.view = View::Collection {
                                cover: album.cover_art.clone(),
                                description: album.artist.clone(),
                                songs,
                                playlist: false,
                            };
                            self.navigation_section = "Álbumes".into();
                            self.more = false;
                            self.display(&title);
                        }
                    }
                }
                View::Artists(artists) => {
                    if let Some(artist) = artists.get(self.grid_start + index) {
                        let title = artist.name.clone();
                        self.view = View::Albums(client.artist(&artist.id).await?);
                        self.grid_start = 0;
                        self.remote_pages = false;
                        self.more = false;
                        self.display(&title);
                    }
                }
                View::Playlists(playlists) => {
                    if let Some(playlist) = playlists.get(self.grid_start + index) {
                        let title = playlist.name.clone();
                        let songs = client.playlist(&playlist.id).await?;
                        self.view = View::Collection {
                            cover: playlist.cover_art.clone(),
                            description: format!(
                                "{} canciones · {} min",
                                songs.len(),
                                songs
                                    .iter()
                                    .map(|song| u64::from(song.duration))
                                    .sum::<u64>()
                                    .div_ceil(60)
                            ),
                            songs,
                            playlist: true,
                        };
                        self.display(&title);
                    }
                }
                View::Tracks(_)
                | View::Downloads(_)
                | View::Favorites(..)
                | View::Collection { .. } => {
                    let tracks = match &self.view {
                        View::Favorites(all, _) if index == usize::MAX => all.clone(),
                        _ => self
                            .view
                            .tracks()
                            .unwrap_or_default()
                            .into_iter()
                            .cloned()
                            .collect::<Vec<_>>(),
                    };
                    let index = if index == usize::MAX { 0 } else { index };
                    if let Some(selected) = tracks.get(index) {
                        let is_current = self
                            .audio
                            .inspect(|state| {
                                state
                                    .current_song
                                    .as_ref()
                                    .is_some_and(|song| song.id == selected.id)
                            })
                            .unwrap_or(false);
                        if play_album && is_current {
                            self.audio.send(AudioCommand::TogglePause);
                        } else {
                            self.play_tracks(
                                tracks,
                                index,
                                stream_only,
                                matches!(self.view, View::Downloads(_)),
                            );
                        }
                    }
                }
                View::Catalog(items) => {
                    if let Some(item) = items.get(index) {
                        self.relay
                            .request_download(
                                &self.relay_url,
                                &MusicReqRequestBody {
                                    item_type: item.item_type.clone(),
                                    title: item.title.clone(),
                                    artist: item.artist.clone(),
                                    album: item.album.clone(),
                                    year: item.year,
                                    duration_sec: item.duration_sec,
                                    cover_url: item.cover_url.clone(),
                                    replace: None,
                                    replace_path: None,
                                },
                            )
                            .await?;
                        self.poll_requests();
                        let _ = self
                            .window
                            .upgrade_in_event_loop(|window| window.set_activity_open(true));
                    }
                }
                _ => {}
            },
            Input::Connect(..)
            | Input::StartPlex
            | Input::CancelPlex
            | Input::PlexAuthorized(..)
            | Input::PickPlex(_)
            | Input::PlexSelected(..)
            | Input::Exit => {}
        }
        if let Some(previous) = previous {
            if previous.title != self.visible_title.borrow().as_str()
                || self.view_id.load(Ordering::Relaxed) != current_id
                    && matches!(self.view, View::Tracks(_) | View::Albums(_))
            {
                if !previous.title.is_empty() {
                    if self.back.len() == 12 {
                        self.back.remove(0);
                    }
                    self.back.push(previous);
                    self.forward.clear();
                    self.history();
                }
            }
        }
        Ok(())
    }

    fn play_tracks(&mut self, songs: Vec<Song>, index: usize, stream_only: bool, downloads: bool) {
        self.offline_only = downloads && self.prefer_offline && !stream_only;
        self.stream_only = stream_only;
        self.audio.send(AudioCommand::PlayQueue {
            songs,
            start_index: index,
            position: None,
            original: stream_only,
            paused: false,
            offline_only: self.offline_only,
        });
    }

    fn queue_download(&mut self, song: Song) -> Result<(), String> {
        if !self
            .queued_downloads
            .iter()
            .any(|queued| queued.id == song.id)
        {
            self.queued_downloads.push(song.clone());
            if let Err(error) = self.remember_downloads() {
                self.queued_downloads.pop();
                return Err(error);
            }
        }
        if self.active_download.as_deref() != Some(song.id.as_str()) {
            self.attempted_downloads.remove(&song.id);
        }
        self.start_download();
        self.publish_activity();
        Ok(())
    }

    async fn toggle_star(&mut self, client: &Library, song: Song) -> Result<(), String> {
        let starred = !song.starred;
        client.favorite(&song, starred).await?;
        self.audio.send(AudioCommand::UpdateSongStarred {
            song_id: song.id.clone(),
            starred,
        });
        self.view.song_mut(&song.id, starred);
        for location in self.back.iter_mut().chain(self.forward.iter_mut()) {
            location.view.song_mut(&song.id, starred);
        }
        if matches!(self.view, View::Favorites(..)) {
            self.display("Favoritos");
        } else {
            let _ = self.window.upgrade_in_event_loop(move |window| {
                let rows = window.get_entries();
                for (index, mut row) in rows.iter().enumerate() {
                    if row.song_id.as_str() == song.id {
                        row.starred = starred;
                        rows.set_row_data(index, row);
                    }
                }
            });
        }
        Ok(())
    }

    fn display_playlist_options(&self) {
        let playlists: Vec<_> = self
            .playlists
            .iter()
            .map(|playlist| PlaylistOption {
                id: playlist.id.as_str().into(),
                name: playlist.name.as_str().into(),
            })
            .collect();
        let _ = self.window.upgrade_in_event_loop(move |window| {
            window.set_playlist_options(ModelRc::new(VecModel::from(playlists)));
        });
    }

    fn poll_requests(&mut self) {
        if self.requests_loading || self.relay_url.is_empty() {
            return;
        }
        self.requests_loading = true;
        let relay = self.relay.clone();
        let url = self.relay_url.clone();
        let input = self.input.clone();
        tokio::spawn(async move {
            let result = relay.list_jobs(&url).await;
            let _ = input.send(Input::RequestsReady(url, result));
        });
    }

    fn publish_activity(&mut self) {
        self.refresh_discovery_status();
        let mut jobs: Vec<_> = self.home_requests.iter().collect();
        jobs.sort_by_key(|job| request_order(&job.status));
        let running = jobs
            .iter()
            .filter(|job| request_order(&job.status) < 3)
            .count();
        let queued = jobs.iter().filter(|job| job.status == "queued").count();
        let count = match (running, queued, jobs.len()) {
            (0, 0, 0) => "Sin pedidos".into(),
            (0, 0, count) => format!("{count} pedidos"),
            (0, queued, _) => format!("{queued} en espera"),
            (running, 0, _) => format!("{running} en curso"),
            (running, queued, _) => format!("{running} en curso · {queued} en espera"),
        };
        let requests: Vec<_> = jobs.iter().map(|job| request_row(job)).collect();
        let sources = jobs
            .iter()
            .map(|job| ActivityArtSource {
                id: job.job_id.clone(),
                title: job.title.clone(),
                artist: job.artist.clone(),
                kind: job.item_type.clone().unwrap_or_else(|| "track".into()),
                imported: job.status == "done",
                url: job.cover_url.clone(),
            })
            .collect();
        self.update_activity_art(sources);
        let local: Vec<_> = self
            .queued_downloads
            .iter()
            .map(|song| {
                let status = if self.active_download.as_deref() == Some(song.id.as_str()) {
                    "Descargando"
                } else if self.attempted_downloads.contains(&song.id) {
                    "Reintentar desde la lista de canciones"
                } else {
                    "En espera"
                };
                RequestPreview {
                    id: song.id.as_str().into(),
                    title: song.title.as_str().into(),
                    artist: song.artist.as_str().into(),
                    status: status.into(),
                    progress: -1.0,
                    ..Default::default()
                }
            })
            .collect();
        let preview = requests.first().cloned().unwrap_or_default();
        let _ = self.window.upgrade_in_event_loop(move |window| {
            window.set_request_active_jobs(running + queued > 0);
            window.set_request_count(count.into());
            window.set_request_total(requests.len() as i32);
            window.set_request_preview(preview);
            window.set_activity_jobs(ModelRc::new(VecModel::from(requests)));
            window.set_local_jobs(ModelRc::new(VecModel::from(local)));
            window.set_activity_error("".into());
        });
    }

    fn load_lyrics(&self, library: &Library, song: Song) {
        let epoch = self.account_epoch as i32;
        let library = library.clone();
        let cache = self.cache.clone();
        let window = self.window.clone();
        let key = format!("native_{}_{}", library.playback().account(), song.id);
        tokio::spawn(async move {
            let cached = cache.get_lyrics(&key);
            let cached = match cached {
                Some(lyrics)
                    if lyrics.source == "plex"
                        && lyrics
                            .plain
                            .as_deref()
                            .is_some_and(|text| text.trim_start().starts_with(['{', '[', '<'])) =>
                {
                    let parsed = lyrics.plain.as_deref().and_then(plex::parse_plex_lyrics);
                    if let Some(value) = &parsed {
                        cache.put_lyrics(&key, value);
                    }
                    parsed
                }
                other => other,
            };
            let lyrics = if let Some(lyrics) = cached {
                Ok(Some(lyrics))
            } else {
                let result = match library {
                    Library::Navidrome(client) => client.get_lyrics_by_song_id(&song.id).await,
                    Library::Plex(client) => client.lyrics(&song.id).await,
                };
                if let Ok(Some(lyrics)) = &result {
                    cache.put_lyrics(&key, lyrics);
                }
                result
            };
            let _ = window.upgrade_in_event_loop(move |window| {
                if window.get_account_epoch() != epoch || window.get_now_id().as_str() != song.id {
                    return;
                }
                window.set_lyrics_loading(false);
                match lyrics {
                    Ok(Some(mut lyrics)) => {
                        lyrics.lines.sort_by_key(|line| line.time_ms);
                        let lines: Vec<_> = lyrics
                            .lines
                            .into_iter()
                            .map(|line| Lyric {
                                time: line.time_ms as f32 / 1000.0,
                                text: line.text.into(),
                            })
                            .collect();
                        window.set_lyrics_lines(ModelRc::new(VecModel::from(lines)));
                        window.set_plain_lyrics(lyrics.plain.unwrap_or_default().into());
                    }
                    Ok(None) => window
                        .set_lyrics_message("No se encontraron letras en la biblioteca".into()),
                    Err(error) => window.set_lyrics_message(error.into()),
                }
            });
        });
    }

    fn load_tile(&self, library: Library, id: i32, index: i32) {
        if self.view_id.load(Ordering::Relaxed) != id
            || !self.requested_tiles.borrow_mut().insert(index)
        {
            return;
        }
        let song_cover = |song: &Song| song.cover_art.clone();
        let target = (self.grid_start as i32 + index).max(0) as usize;
        let album_count_id = match (&self.view, &library) {
            (View::Artists(rows), Library::Plex(_)) => rows
                .get(target)
                .filter(|artist| artist.album_count == 0)
                .map(|artist| artist.id.clone()),
            _ => None,
        };
        let (cover, playlist, mut collage, size, radius, limit) = match &self.view {
            View::Home(rows, _) | View::Albums(rows) => (
                rows.get(target).and_then(|row| row.cover_art.clone()),
                None,
                Vec::new(),
                GRID_COVER,
                25.0,
                GRID_COVERS_IN_MEMORY,
            ),
            View::Artists(rows) => (
                rows.get(target).and_then(|row| row.cover_art.clone()),
                None,
                Vec::new(),
                ARTIST_COVER,
                25.0,
                ARTIST_COVERS_IN_MEMORY,
            ),
            View::Playlists(rows) => (
                rows.get(target).and_then(|row| row.cover_art.clone()),
                rows.get(target)
                    .filter(|row| row.song_count != 0)
                    .map(|row| row.id.clone()),
                Vec::new(),
                GRID_COVER,
                25.0,
                GRID_COVERS_IN_MEMORY,
            ),
            View::Collection {
                cover,
                songs,
                playlist,
                ..
            } if index < 0 => (
                cover.clone(),
                None,
                if *playlist {
                    playlist_cover_ids(songs)
                } else {
                    Vec::new()
                },
                GRID_COVER,
                38.0,
                GRID_COVERS_IN_MEMORY,
            ),
            _ => (
                self.view
                    .tracks()
                    .and_then(|tracks| tracks.get(target).and_then(|song| song_cover(song))),
                None,
                Vec::new(),
                TRACK_COVER,
                24.0,
                TRACK_COVERS_IN_MEMORY,
            ),
        };
        if cover.is_none() && playlist.is_none() && collage.is_empty() && album_count_id.is_none() {
            return;
        }
        let cache = self.cache.clone();
        let window = self.window.clone();
        let slots = self.tile_slots.clone();
        let generation = self.view_id.clone();
        let decoded = self.decoded_tiles.clone();
        let center = self.artist_center.clone();
        let input = self.input.clone();
        tokio::spawn(async move {
            let Ok(_permit) = slots.acquire_owned().await else {
                return;
            };
            if generation.load(Ordering::Relaxed) != id {
                return;
            }
            if size == ARTIST_COVER
                && center.load(Ordering::Relaxed) > 0
                && center.load(Ordering::Relaxed).abs_diff(index)
                    > (ARTIST_COVERS_IN_MEMORY + 4) as u32
            {
                let _ = input.send(Input::TileComplete(id, index));
                return;
            }
            let count = async {
                if let (Some(artist), Library::Plex(plex)) = (album_count_id, &library) {
                    plex.artist_album_count(&artist).await.ok()
                } else {
                    None
                }
            };
            let artwork = async {
                let provider = library.playback();
                let fetched_size = if size == GRID_COVER { 512 } else { size };
                let single = if let Some(cover) = cover {
                    let mut result = cached_cover(&provider, &cache, &cover, fetched_size).await;
                    if result.is_err() && generation.load(Ordering::Relaxed) == id {
                        result = cached_cover(&provider, &cache, &cover, size).await;
                    }
                    result.ok()
                } else {
                    None
                };
                let mut tiles = Vec::new();
                if single.is_none() {
                    if let Some(playlist) = playlist {
                        if let Ok(songs) = library.playlist(&playlist).await {
                            collage = playlist_cover_ids(&songs);
                        }
                    }
                    for cover in collage {
                        if generation.load(Ordering::Relaxed) != id {
                            return None;
                        }
                        if let Ok(path) = cached_cover(&provider, &cache, &cover, 256).await {
                            tiles.push(path);
                        }
                    }
                }
                tokio::task::spawn_blocking(move || {
                    let cover = if let Some(path) = single {
                        decode_cover(path, size).ok()
                    } else {
                        playlist_collage(tiles, size)
                    }?;
                    Some(mask_cover(cover, radius))
                })
                .await
                .ok()
                .flatten()
            };
            let (pixels, count) = tokio::join!(artwork, count);
            let _ = window.upgrade_in_event_loop(move |window| {
                if window.get_view_id() != id {
                    return;
                }
                if let Some(count) = count {
                    let entries = window.get_entries();
                    if let Some(mut entry) = entries.row_data(index as usize) {
                        entry.subtitle = album_count_label(count).into();
                        entries.set_row_data(index as usize, entry);
                    }
                }
                if let Some(pixels) = pixels {
                    if index < 0 {
                        window.set_collection_art(to_slint_image(pixels));
                    } else {
                        let model = window.get_cover_tiles();
                        let index = index as usize;
                        let mut decoded = decoded.lock().unwrap();
                        decoded.retain(|&tile| tile != index);
                        if decoded.len() >= limit {
                            let remove = if size == ARTIST_COVER {
                                let visible = center.load(Ordering::Relaxed).max(0) as usize;
                                let farthest = decoded
                                    .iter()
                                    .enumerate()
                                    .max_by_key(|(_, tile)| tile.abs_diff(visible));
                                if let Some((position, tile)) = farthest {
                                    if index.abs_diff(visible) <= tile.abs_diff(visible) {
                                        decoded.remove(position)
                                    } else {
                                        None
                                    }
                                } else {
                                    None
                                }
                            } else {
                                decoded.pop_front()
                            };
                            if let Some(old_index) = remove {
                                model.set_row_data(old_index, slint::Image::default());
                            } else {
                                let _ = input.send(Input::TileComplete(id, index as i32));
                                return;
                            }
                        }
                        model.set_row_data(index, to_slint_image(pixels));
                        decoded.push_back(index);
                    }
                }
                let _ = input.send(Input::TileComplete(id, index));
            });
        });
    }

    fn set_prefer_offline(&mut self, value: bool) -> Result<(), String> {
        self.session
            .set("prefer_offline", &value)
            .map_err(|error| error.to_string())?;
        self.prefer_offline = value;
        self.audio.send(AudioCommand::PreferOffline(value));
        let _ = self
            .window
            .upgrade_in_event_loop(move |window| window.set_prefer_offline(value));
        Ok(())
    }

    fn settings_message(&self, message: impl Into<String>, failed: bool) {
        let message = message.into();
        let _ = self.window.upgrade_in_event_loop(move |window| {
            window.set_settings_message(message.into());
            window.set_settings_failed(failed);
        });
    }

    async fn settings_action(&mut self, library: &Library, action: &str) -> Result<(), String> {
        match action {
            "clear-message" => self.settings_message("", false),
            "check-server" => {
                match library {
                    Library::Navidrome(client) => {
                        client.ping().await?;
                    }
                    Library::Plex(client) => {
                        client.albums(0, 1).await?;
                    }
                }
                self.settings_message("Conexión correcta con tu biblioteca", false);
            }
            "cache-stats" | "clear-cache" => {
                let clear = action == "clear-cache";
                let _permit = if clear {
                    Some(
                        self.tile_slots
                            .clone()
                            .acquire_many_owned(3)
                            .await
                            .map_err(|error| error.to_string())?,
                    )
                } else {
                    None
                };
                let cache = self.cache.clone();
                let stats = tokio::task::spawn_blocking(move || -> Result<_, String> {
                    if clear {
                        cache.clear()?;
                    }
                    Ok(cache.stats())
                })
                .await
                .map_err(|error| error.to_string())??;
                let total = format_bytes(stats.total_bytes);
                let count = format!(
                    "{} portadas · {} letras",
                    stats.cover_count, stats.lyrics_count
                );
                let _ = self.window.upgrade_in_event_loop(move |window| {
                    window.set_cache_size(total.into());
                    window.set_cache_items(count.into());
                });
                self.settings_message(if clear { "Caché limpiada" } else { "" }, false);
            }
            "logout" => self.logout()?,
            _ => {}
        }
        Ok(())
    }

    fn logout(&mut self) -> Result<(), String> {
        self.plex_login.cancel();
        self.checkpoint();
        let saved: Option<Server> = self
            .session
            .get("server")
            .map_err(|error| error.to_string())?;
        self.session
            .remove("server")
            .map_err(|error| error.to_string())?;
        if let Some(server) = saved {
            if let Ok(entry) = credential_entry(&server) {
                let _ = entry.delete_credential();
            }
        }
        if let Some(task) = self.download_task.take() {
            task.abort();
        }
        self.account_epoch = self.account_epoch.wrapping_add(1);
        self.audio.send(AudioCommand::ClearQueue);
        self.audio.send(AudioCommand::SetClient(None));
        self.library = None;
        self.view = View::Empty;
        self.grid_start = 0;
        self.offset = 0;
        self.more = false;
        self.remote_pages = false;
        self.back.clear();
        self.forward.clear();
        self.navigation_section.clear();
        self.active_download = None;
        self.attempted_downloads.clear();
        self.queued_downloads.clear();
        self.offline_only = false;
        self.stream_only = false;
        self.history();
        self.display("Inicio");
        self.publish_activity();
        let epoch = self.account_epoch;
        let _ = self.window.upgrade_in_event_loop(move |window| {
            window.set_account_epoch(epoch as i32);
            window.set_connected(false);
            window.set_settings_message("".into());
            window.set_activity_open(false);
            window.set_local_id("".into());
            window.set_local_title("".into());
            window.set_queue_open(false);
            window.set_queue_rows(ModelRc::default());
            window.set_lyrics_open(false);
            window.set_has_song(false);
            window.set_now_id("".into());
            window.set_now_cover("".into());
            window.set_artwork(slint::Image::default());
            window.set_large_artwork(slint::Image::default());
            window.set_accent(default_accent());
            reset_lyrics(&window);
        });
        Ok(())
    }

    async fn run(mut self, mut receiver: mpsc::UnboundedReceiver<Input>) {
        if let Ok(Some(server)) = self.session.get::<Server>("server") {
            if let Ok(password) = credential_entry(&server)
                .and_then(|entry| entry.get_password().map_err(|error| error.to_string()))
            {
                if let Err(error) = self.connect(server, password).await {
                    let _ = self.window.upgrade_in_event_loop(move |window| {
                        window.set_connection_message(error.into())
                    });
                }
            }
        }
        let mut last_plex: Option<(Arc<plex::Plex>, String, f64, f64)> = None;
        let mut timeline_job: Option<tokio::task::JoinHandle<()>> = None;
        let mut ticker = tokio::time::interval(Duration::from_secs(5));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    self.checkpoint();
                    if timeline_job.as_ref().is_none_or(|job| job.is_finished()) {
                        let current = match &self.library {
                            Some(Library::Plex(plex)) => self.audio.inspect(|state| {
                                state.current_song.as_ref().map(|song| {
                                    let status = if state.is_loading { "buffering" } else if state.is_playing { "playing" } else if state.position_secs >= state.duration_secs { "stopped" } else { "paused" };
                                    (plex.clone(), song.id.clone(), status, state.position_secs, state.duration_secs)
                                })
                            }).flatten(),
                            _ => None,
                        };
                        let previous = last_plex.take().filter(|(old, id, _, _)| {
                            current.as_ref().is_none_or(|(server, current_id, ..)| !Arc::ptr_eq(old, server) || id != current_id)
                        });
                        last_plex = current.as_ref().filter(|(_, _, status, ..)| *status != "stopped")
                            .map(|(plex, id, _, position, duration)| (plex.clone(), id.clone(), *position, *duration));
                        if previous.is_some() || current.is_some() {
                            timeline_job = Some(tokio::spawn(async move {
                                if let Some((plex, id, position, duration)) = previous {
                                    let _ = plex.timeline(&id, "stopped", position, duration).await;
                                }
                                if let Some((plex, id, status, position, duration)) = current {
                                    let _ = plex.timeline(&id, status, position, duration).await;
                                }
                            }));
                        }
                    }
                },
                message = receiver.recv() => {
                    let Some(message) = message else { break };
                    if matches!(message, Input::Exit) { break; }
                    let busy = !matches!(message, Input::Spotlight(_) | Input::SpotlightReady(..) | Input::Artwork(..) | Input::Tile(..) | Input::TileComplete(..)
                        | Input::Lyrics(_) | Input::PollRequests | Input::RequestsReady(..) | Input::RequestSearch(..) | Input::RequestSearchReady(..) | Input::RequestAlbumReady(..)
                        | Input::StartPlex | Input::CancelPlex | Input::PlexAuthorized(..) | Input::PlexSelected(..));
                    let connection = matches!(message, Input::Connect(..) | Input::PickPlex(_));
                    let activity = matches!(message, Input::RequestAction(..) | Input::DownloadFinished(..));
                    let settings = matches!(message, Input::SettingsAction(..) | Input::SettingsPreference(..) | Input::SetRelay(..) | Input::Quality(..));
                    let error = self.handle(message).await.err();
                    if busy {
                        let _ = self.window.upgrade_in_event_loop(move |window| {
                            window.set_busy(false);
                            let error = error.unwrap_or_default();
                            if connection {
                                window.set_connection_message(error.into());
                                return;
                            }
                            if settings {
                                window.set_settings_busy(false);
                                if !error.is_empty() {
                                    window.set_settings_failed(true);
                                    window.set_settings_message(error.as_str().into());
                                }
                            }
                            if activity && window.get_activity_open() && !error.is_empty() {
                                window.set_activity_error(error.as_str().into());
                            }
                            window.set_status(error.into());
                        });
                    }
                }
            }
        }
        self.checkpoint();
    }
}

fn update_grid_rows(window: &PulseWindow) {
    let columns = window.get_columns().max(1);
    let mut rows = Vec::new();
    let mut first = 0;
    let mut headings = 0;
    for section in window.get_grid_sections().iter() {
        for offset in (0..section.count).step_by(columns as usize) {
            let title = if offset == 0 {
                section.title.clone()
            } else {
                "".into()
            };
            let has_heading = !title.is_empty();
            rows.push(GridRow {
                first: first + offset,
                count: columns.min(section.count - offset),
                title,
                row: rows.len() as i32,
                headings_before: headings,
            });
            headings += i32::from(has_heading);
        }
        first += section.count;
    }
    window.set_grid_headings(headings);
    window.set_grid_rows(ModelRc::new(VecModel::from(rows)));
}

fn glow_mask() -> slint::Image {
    // CSS ellipses are relative to the full 340 px header. Both layers use the same accent.
    let mut mask = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(480, 340);
    for (index, pixel) in mask.make_mut_slice().iter_mut().enumerate() {
        let x = (index % 480) as f32 / 479.0;
        let y = (index / 480) as f32 / 339.0;
        let primary = (1.0 - ((x - 0.20) / 0.80).hypot(y / 0.60) / 0.70).max(0.0) * 0.22;
        let secondary = (1.0 - ((x - 0.90) / 0.60).hypot((y - 0.10) / 0.45) / 0.65).max(0.0) * 0.08;
        *pixel = slint::Rgba8Pixel::new(
            255,
            255,
            255,
            ((primary + secondary * (1.0 - primary)) * 255.0).round() as u8,
        );
    }
    slint::Image::from_rgba8(mask)
}

fn quality_index(quality: &StreamingQuality) -> i32 {
    match quality {
        StreamingQuality::Original => 0,
        StreamingQuality::Mp3_320 => 1,
        StreamingQuality::Mp3_192 => 2,
        StreamingQuality::Opus160 => 3,
    }
}

fn quality_at(index: i32) -> Option<StreamingQuality> {
    match index {
        0 => Some(StreamingQuality::Original),
        1 => Some(StreamingQuality::Mp3_320),
        2 => Some(StreamingQuality::Mp3_192),
        3 => Some(StreamingQuality::Opus160),
        _ => None,
    }
}

fn format_bytes(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb < 1.0 {
        format!("{:.0} KB", mb * 1024.0)
    } else if mb < 1024.0 {
        format!("{mb:.1} MB")
    } else {
        format!("{:.2} GB", mb / 1024.0)
    }
}

fn request_order(status: &str) -> i32 {
    match status {
        "downloading" => 0,
        "tagging" => 1,
        "searching" => 2,
        "queued" => 3,
        "error" => 4,
        _ => 5,
    }
}

fn request_row(job: &MusicReqJob) -> RequestPreview {
    let progress = job.progress.clamp(0.0, 100.0);
    let status = match job.status.as_str() {
        "queued" => "En espera".to_owned(),
        "searching" => "Buscando".to_owned(),
        "downloading" => format!("Descargando · {progress:.0}%"),
        "tagging" => "Preparando".to_owned(),
        "done" => "Importado".to_owned(),
        "error" => "No se pudo descargar".to_owned(),
        _ => "Solicitado".to_owned(),
    };
    let detail = job.error_msg.clone().unwrap_or_else(|| {
        if job.status == "downloading" && job.speed_bytes_sec > 0 {
            let speed = format!("{}/s", format_bytes(job.speed_bytes_sec));
            match job.eta_sec {
                Some(eta) => format!("{speed} · ~{} restantes", clock(eta as f64)),
                None => speed,
            }
        } else {
            String::new()
        }
    });
    RequestPreview {
        id: job.job_id.as_str().into(),
        title: job.title.as_str().into(),
        artist: job.artist.as_str().into(),
        status: status.into(),
        detail: detail.into(),
        active: request_order(&job.status) < 4,
        progress: if job.status == "downloading" {
            progress / 100.0
        } else {
            -1.0
        },
        failed: job.status == "error",
    }
}

fn playlist_cover_ids(songs: &[Song]) -> Vec<String> {
    let mut seen = HashSet::new();
    songs
        .iter()
        .filter_map(|song| song.cover_art.as_ref())
        .filter(|cover| seen.insert(*cover))
        .take(4)
        .cloned()
        .collect()
}

async fn cached_cover(
    provider: &Arc<dyn PlaybackProvider>,
    cache: &Arc<DiskCache>,
    cover: &str,
    size: u32,
) -> Result<PathBuf, String> {
    let key = format!("{}_{cover}_{size}", provider.account());
    if cache.cover_url(&key).is_none() {
        let (bytes, mime) = provider.fetch_cover_art(cover, size).await?;
        let cache = Arc::clone(cache);
        let cache_key = key.clone();
        tokio::task::spawn_blocking(move || cache.store_cover_without_accent(&cache_key, &bytes, &mime))
            .await
            .map_err(|error| error.to_string())?;
    }
    cache
        .cover_url(&key)
        .and_then(|url| reqwest::Url::parse(&url).ok())
        .and_then(|url| url.to_file_path().ok())
        .ok_or_else(|| "Carátula no disponible".into())
}

fn default_accent() -> slint::Color {
    slint::Color::from_rgb_u8(168, 85, 247)
}

fn cover_accent(path: &std::path::Path) -> Option<slint::Color> {
    let accent = DiskCache::accent_for_cover(path)?;
    let mut channels = accent.split(',')
        .map(|component| component.trim().parse::<u8>().ok());
    let color = [channels.next()??, channels.next()??, channels.next()??];
    // Accent text and icons must remain readable even when the cover is nearly black.
    let luminance = |rgb: [u8; 3]| {
        let [r, g, b] = rgb.map(|channel| {
            let srgb = f32::from(channel) / 255.0;
            if srgb <= 0.04045 {
                srgb / 12.92
            } else {
                ((srgb + 0.055) / 1.055).powf(2.4)
            }
        });
        r * 0.2126 + g * 0.7152 + b * 0.0722
    };
    let [r, g, b] = (0..=20)
        .map(|step| {
            let blend = step as f32 / 20.0;
            color.map(|channel| {
                (f32::from(channel) + f32::from(255 - channel) * blend).round() as u8
            })
        })
        .find(|rgb| luminance(*rgb) >= 0.20)?;
    Some(slint::Color::from_rgb_u8(r, g, b))
}

fn playlist_collage(paths: Vec<PathBuf>, size: u32) -> Option<image::RgbaImage> {
    if paths.len() == 1 {
        return decode_cover(paths.into_iter().next()?, size).ok();
    }
    let part = size / 2;
    let covers: Vec<_> = paths
        .into_iter()
        .filter_map(|path| decode_cover(path, part).ok())
        .collect();
    let order = match covers.len() {
        0 => return None,
        1 => [0, 0, 0, 0],
        2 => [0, 1, 1, 0],
        3 => [0, 1, 2, 0],
        _ => [0, 1, 2, 3],
    };
    let mut image = image::RgbaImage::new(size, size);
    for (index, cover) in order.into_iter().enumerate() {
        image::imageops::replace(
            &mut image,
            &covers[cover],
            (index % 2) as i64 * i64::from(part),
            (index / 2) as i64 * i64::from(part),
        );
    }
    Some(image)
}

fn to_slint_image(image: image::RgbaImage) -> slint::Image {
    let buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
        image.as_raw(),
        image.width(),
        image.height(),
    );
    slint::Image::from_rgba8(buffer)
}

fn decode_cover(path: PathBuf, size: u32) -> Result<image::RgbaImage, String> {
    let reader = image::ImageReader::open(path)
        .and_then(|reader| reader.with_guessed_format())
        .map_err(|error| error.to_string())?;
    decode_image(reader, size)
}

fn decode_image<R: std::io::BufRead + std::io::Seek>(
    mut reader: image::ImageReader<R>,
    size: u32,
) -> Result<image::RgbaImage, String> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(20 * 1024 * 1024);
    reader.limits(limits);
    let cover = reader.decode().map_err(|error| error.to_string())?;
    if cover.width() == size && cover.height() == size {
        return Ok(cover.into_rgba8());
    }
    Ok(cover
        .resize_to_fill(size, size, image::imageops::FilterType::Lanczos3)
        .into_rgba8())
}

fn mask_cover(mut image: image::RgbaImage, radius: f32) -> image::RgbaImage {
    let size = image.width();
    // Slint's software renderer only clips children to a rectangle. Mask the decoded pixels.
    let corner = (radius.ceil() as u32).min(size / 2);
    for y in 0..corner {
        for x in 0..corner {
            let distance = (radius - x as f32 - 0.5).hypot(radius - y as f32 - 0.5);
            let opacity = (radius + 0.5 - distance).clamp(0.0, 1.0);
            for (x, y) in [
                (x, y),
                (size - 1 - x, y),
                (x, size - 1 - y),
                (size - 1 - x, size - 1 - y),
            ] {
                let pixel = image.get_pixel_mut(x, y);
                pixel[3] = (f32::from(pixel[3]) * opacity).round() as u8;
            }
        }
    }
    image
}

async fn download_track(
    provider: Arc<dyn PlaybackProvider>,
    song: Song,
    quality: StreamingQuality,
    window: Weak<PulseWindow>,
    epoch: i32,
) -> Result<(), String> {
    let store = provider
        .downloads()
        .ok_or("El servidor no admite descargas")?;
    let mut response = provider.open_audio(&song.id, &quality).await?;
    let total = response.content_length();
    let staged = store.stage_download()?;
    let mut file = tokio::fs::File::from_std(staged.reopen().map_err(|e| e.to_string())?);
    let mut received = 0;
    let mut report = Instant::now();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Descarga interrumpida")?
    {
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        received += chunk.len() as u64;
        if report.elapsed() >= Duration::from_millis(150) {
            report = Instant::now();
            let progress = total
                .filter(|total| *total > 0)
                .map(|total| (received as f32 / total as f32).clamp(0.0, 1.0))
                .unwrap_or(-1.0);
            let _ = window.upgrade_in_event_loop(move |window| {
                if window.get_account_epoch() == epoch {
                    window.set_local_progress(progress);
                }
            });
        }
    }
    if received == 0 || total.is_some_and(|bytes| bytes != received) {
        return Err("El servidor envió una descarga incompleta".into());
    }
    file.sync_all().await.map_err(|e| e.to_string())?;
    drop(file);
    tokio::task::spawn_blocking(move || {
        let check = staged.reopen().map_err(|error| error.to_string())?;
        rodio::Decoder::new(std::io::BufReader::new(check)).map_err(|error| error.to_string())?;
        store.save_staged(song, quality, staged).map(|_| ())
    })
    .await
    .map_err(|error| error.to_string())?
}

fn credential_entry(server: &Server) -> Result<keyring::Entry, String> {
    let account = format!("{}@{}:{}", server.user, server.provider, server.url);
    keyring::Entry::new("cl.pulse.native.preview", &account).map_err(|error| error.to_string())
}

struct PendingSeek {
    song: String,
    seconds: f64,
    started: Instant,
}

fn seek_to(
    window: &PulseWindow,
    engine: &AudioEngine,
    pending: &RefCell<Option<PendingSeek>>,
    seconds: f64,
    lyric: bool,
) {
    let Some((song, duration)) = engine.inspect(|state| {
        (
            state.current_song.as_ref().map(|song| song.id.clone()),
            state.duration_secs,
        )
    }) else {
        return;
    };
    let Some(song) = song else { return };
    if song != window.get_now_id().as_str() || duration <= 0.0 || !seconds.is_finite() {
        return;
    }
    let seconds = seconds.clamp(0.0, (duration - 0.2).max(0.0));
    *pending.borrow_mut() = Some(PendingSeek {
        song: song.clone(),
        seconds,
        started: Instant::now(),
    });
    update_position(window, seconds, duration);
    engine.send(if lyric {
        AudioCommand::SeekLyric {
            song_id: song,
            seconds,
        }
    } else {
        AudioCommand::Seek(seconds)
    });
}

fn update_position(window: &PulseWindow, position: f64, duration: f64) {
    window.set_elapsed(clock(position).into());
    window.set_progress(if duration > 0.0 {
        (position / duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    });
    if window.get_lyrics_open() {
        let position = position as f32 + 0.25;
        let line = window
            .get_lyrics_lines()
            .iter()
            .take_while(|line| line.time <= position)
            .count() as i32
            - 1;
        if window.get_active_lyric() != line {
            window.set_active_lyric(line);
        }
    }
}

fn reset_lyrics(window: &PulseWindow) {
    window.set_lyrics_lines(ModelRc::default());
    window.set_plain_lyrics("".into());
    window.set_lyrics_message("".into());
    window.set_active_lyric(-1);
    window.set_lyrics_loading(false);
}

fn request_lyrics(window: &PulseWindow, sender: &mpsc::UnboundedSender<Input>, song: Song) {
    reset_lyrics(window);
    window.set_lyrics_loading(true);
    let _ = sender.send(Input::Lyrics(song));
}

fn audio_badge(song: &Song, quality: &str) -> (String, String) {
    if !quality.is_empty() && quality != "Original" {
        let mut fields = quality.split_whitespace();
        let format = fields.next().unwrap_or("AUDIO").to_uppercase();
        let detail = fields
            .next()
            .map(|rate| format!("{rate}kbps"))
            .unwrap_or_default();
        return (format, detail);
    }
    let mut detail = Vec::new();
    if let Some(depth) = song.bit_depth.filter(|depth| *depth > 0) {
        detail.push(format!("{depth}b"));
    }
    if let Some(rate) = song.sampling_rate.filter(|rate| *rate > 0) {
        let khz = format!("{:.3}", f64::from(rate) / 1000.0);
        detail.push(format!(
            "{}kHz",
            khz.trim_end_matches('0').trim_end_matches('.')
        ));
    } else if let Some(rate) = song.bit_rate.filter(|rate| *rate > 0) {
        detail.push(format!("{rate}kbps"));
    }
    (
        song.suffix.as_deref().unwrap_or("AUDIO").to_uppercase(),
        detail.join(" · "),
    )
}

fn album_count_label(count: u32) -> String {
    if count == 1 {
        "1 álbum".into()
    } else {
        format!("{count} álbumes")
    }
}

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u32;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn main() -> anyhow::Result<()> {
    let root: PathBuf = dirs::data_local_dir()
        .ok_or_else(|| anyhow::anyhow!("No hay directorio de datos"))?
        .join("PulseNative");
    let session = Session::open(&root)?;
    let plex_client_id: String = if let Some(id) = session.get("plex_client_id")? {
        id
    } else {
        let id = format!("{:032x}", rand::random::<u128>());
        session.set("plex_client_id", &id)?;
        id
    };
    config::set_config_dir(root.clone());
    let cache = Arc::new(DiskCache::with_base_dir(root.join("cache")).map_err(anyhow::Error::msg)?);
    let streaming_quality: StreamingQuality = session.get("streaming_quality")?.unwrap_or_default();
    let download_quality: StreamingQuality = session.get("download_quality")?.unwrap_or_default();
    let prefer_offline = session.get("prefer_offline")?.unwrap_or(true);
    let scrobble = session.get("scrobble")?.unwrap_or(true);
    let relay_url: String = session
        .get("music_req_url")?
        .unwrap_or_else(|| std::env::var("PULSE_MUSIC_REQ_URL").unwrap_or_default());
    let audio = AudioEngine::new(
        cache.clone(),
        |_| {},
        prefer_offline,
        0.8,
        streaming_quality.clone(),
    );
    audio.send(AudioCommand::SetScrobbleEnabled(scrobble));
    #[cfg(target_os = "macos")]
    {
        use slint::winit_030::winit::{platform::macos::WindowAttributesExtMacOS, window::Theme};
        slint::BackendSelector::new()
            .backend_name("winit".into())
            .renderer_name("software".into())
            .with_winit_window_attributes_hook(|attributes| {
                attributes
                    .with_theme(Some(Theme::Dark))
                    .with_title_hidden(true)
                    .with_titlebar_transparent(true)
                    .with_fullsize_content_view(true)
            })
            .select()?;
    }
    let window = PulseWindow::new()?;
    #[cfg(target_os = "macos")]
    {
        window.set_macos_overlay(true);
        let weak = window.as_weak();
        window.on_drag_window(move || {
            use slint::winit_030::WinitWindowAccessor;
            if let Some(window) = weak.upgrade() {
                window.window().with_winit_window(|native| {
                    let _ = native.drag_window();
                });
            }
        });
    }
    window.set_glow_mask(glow_mask());
    window.set_app_version(format!("Versión experimental {}", env!("CARGO_PKG_VERSION")).into());
    window.set_scrobble(scrobble);
    window.set_relay_key_saved(
        !relay_url.is_empty() && config::load_music_req_api_key(&relay_url).is_some(),
    );
    window.set_streaming_quality(quality_index(&streaming_quality));
    window.set_download_quality(quality_index(&download_quality));
    window.set_relay_url(relay_url.as_str().into());
    window.set_prefer_offline(prefer_offline);
    let weak = window.as_weak();
    window.on_reflow_grid(move || {
        if let Some(window) = weak.upgrade() {
            update_grid_rows(&window);
        }
    });
    let (sender, receiver) = mpsc::unbounded_channel();
    let artist_center = Arc::new(AtomicI32::new(0));
    let worker = Worker {
        window: window.as_weak(),
        cache,
        audio: audio.clone(),
        session,
        plex_client_id,
        plex_login: PlexLogin::default(),
        library: None,
        view: View::Empty,
        offset: 0,
        more: false,
        view_id: Arc::new(AtomicI32::new(0)),
        tile_slots: Arc::new(tokio::sync::Semaphore::new(3)),
        artist_center: artist_center.clone(),
        artwork_slot: Arc::new(tokio::sync::Semaphore::new(1)),
        requested_tiles: RefCell::new(HashSet::new()),
        decoded_tiles: Arc::new(Mutex::new(VecDeque::new())),
        grid_start: 0,
        remote_pages: false,
        visible_title: std::cell::RefCell::new(String::new()),
        relay: music_req::MusicReqClient::new().map_err(anyhow::Error::msg)?,
        relay_url,
        home_requests: Vec::new(),
        requests_loading: false,
        activity_art_sources: Vec::new(),
        activity_art_generation: Arc::new(AtomicI32::new(0)),
        discovery_slots: Arc::new(tokio::sync::Semaphore::new(3)),
        download_quality,
        prefer_offline,
        playlists: Vec::new(),
        navigation_section: String::new(),
        track_query: String::new(),
        track_sort: 0,
        spotlight: Vec::new(),
        discovery: Vec::new(),
        request_album: None,
        request_album_tracks: Vec::new(),
        request_album_revision: 0,
        discovery_query: String::new(),
        discovery_album_mode: false,
        pending_requests: Default::default(),
        discovery_generation: Arc::new(AtomicI32::new(0)),
        discovery_task: None,
        discovery_revision: 0,
        spotlight_task: None,
        spotlight_generation: Arc::new(AtomicI32::new(0)),
        spotlight_query: String::new(),
        back: Vec::new(),
        forward: Vec::new(),
        offline_only: false,
        stream_only: false,
        input: sender.clone(),
        queued_downloads: Vec::new(),
        attempted_downloads: HashSet::new(),
        active_download: None,
        download_task: None,
        account_epoch: 0,
    };
    let worker_thread = std::thread::Builder::new()
        .name("pulse-library".into())
        .spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(worker.run(receiver));
            Ok::<_, std::io::Error>(())
        })?;
    let send = sender.clone();
    let weak = window.as_weak();
    window.on_connect(move |url, user, password, plex| {
        if let Some(window) = weak.upgrade() {
            window.set_busy(true);
            window.set_connection_message("".into());
        }
        let server = Server {
            provider: if plex { "plex" } else { "navidrome" }.into(),
            url: url.into(),
            user: user.trim().into(),
        };
        let _ = send.send(Input::Connect(server, password.into()));
    });
    let send = sender.clone();
    window.on_start_plex(move || {
        let _ = send.send(Input::StartPlex);
    });
    let send = sender.clone();
    window.on_cancel_plex(move || {
        let _ = send.send(Input::CancelPlex);
    });
    let send = sender.clone();
    window.on_pick_plex(move |index| {
        if index >= 0 {
            let _ = send.send(Input::PickPlex(index as usize));
        }
    });
    let send = sender.clone();
    let browse_timer = Timer::default();
    window.on_browse(move |view| {
        let view: String = view.into();
        if matches!(
            view.as_str(),
            "back" | "forward" | "more" | "earlier" | "refresh"
        ) {
            browse_timer.stop();
            let _ = send.send(Input::Browse(view));
        } else {
            let send = send.clone();
            browse_timer.start(
                TimerMode::SingleShot,
                Duration::from_millis(65),
                move || {
                    let _ = send.send(Input::Browse(view.clone()));
                },
            );
        }
    });
    let send = sender.clone();
    window.on_play_visible(move |id, shuffled, original| {
        let _ = send.send(Input::PlayVisible(id, shuffled, original));
    });
    let send = sender.clone();
    window.on_filter_tracks(move |query, sort| {
        let _ = send.send(Input::TrackFilter(query.into(), sort));
    });
    let send = sender.clone();
    window.on_request_search(move |query, albums| {
        let _ = send.send(Input::RequestSearch(query.into(), albums));
    });
    let send = sender.clone();
    window.on_request_result(move |index, action| {
        let _ = send.send(Input::RequestResult(index, action.into()));
    });
    let send = sender.clone();
    window.on_request_back(move || {
        let _ = send.send(Input::RequestBack);
    });
    let weak = window.as_weak();
    window.on_toggle_spotlight(move || {
        let Some(window) = weak.upgrade() else { return };
        window.set_spotlight_open(!window.get_spotlight_open());
    });
    let send = sender.clone();
    window.on_spotlight_search(move |query| {
        let _ = send.send(Input::Spotlight(query.into()));
    });
    let send = sender.clone();
    window.on_spotlight_play(move |query, index, original| {
        if index >= 0 {
            let _ = send.send(Input::SpotlightPlay(query.into(), index as usize, original));
        }
    });
    let send = sender.clone();
    window.on_search(move |query| {
        let _ = send.send(Input::Search(query.into()));
    });
    let send = sender.clone();
    window.on_open_row(move |id, index, stream, play_album| {
        let index = if index < 0 {
            usize::MAX
        } else {
            index as usize
        };
        let _ = send.send(Input::Open(id, index, stream, play_album));
    });
    let send = sender.clone();
    let earlier = sender.clone();
    window.on_earlier_page(move || {
        let _ = earlier.send(Input::Browse("earlier".into()));
    });
    window.on_load_more(move || {
        let _ = send.send(Input::Browse("more".into()));
    });
    let send = sender.clone();
    window.on_toggle_favorite(move || {
        let _ = send.send(Input::Favorite);
    });
    let send = sender.clone();
    window.on_similar(move || {
        let _ = send.send(Input::Similar);
    });
    let send = sender.clone();
    window.on_download(move || {
        let _ = send.send(Input::Download);
    });
    let engine = audio.clone();
    let tile_events = sender.clone();
    let weak = window.as_weak();
    window.on_artist_center_changed(move |center| artist_center.store(center, Ordering::Relaxed));
    window.on_load_cover(move |id, index| {
        let Some(window) = weak.upgrade() else { return };
        if id == window.get_view_id()
            && index >= 0
            && window
                .get_cover_tiles()
                .row_data(index as usize)
                .is_some_and(|image| image.size().width == 0)
        {
            let _ = tile_events.send(Input::Tile(id, index));
        }
    });
    let controls = audio.clone();
    window.on_toggle_shuffle(move || {
        if let Some(shuffle) = controls.inspect(|state| state.shuffle) {
            controls.send(AudioCommand::SetShuffle(!shuffle));
        }
    });
    let controls = audio.clone();
    window.on_cycle_repeat(move || {
        use models::RepeatMode::*;
        if let Some(mode) = controls.inspect(|state| state.repeat) {
            controls.send(AudioCommand::SetRepeat(match mode {
                Off => All,
                All => One,
                One => Off,
            }));
        }
    });
    let send = sender.clone();
    window.on_track_action(move |view, index, action| {
        if index >= 0 {
            let _ = send.send(Input::TrackAction(view, index as usize, action.into()));
        }
    });
    let send = sender.clone();
    window.on_filter_genre(move |genre| {
        let _ = send.send(Input::Filter(genre.into()));
    });
    let send = sender.clone();
    window.on_new_playlist(move |name| {
        let _ = send.send(Input::CreatePlaylist(name.into()));
    });
    let send = sender.clone();
    window.on_add_to_playlist(move |view, index, playlist| {
        if index >= 0 {
            let _ = send.send(Input::AddToPlaylist(view, index as usize, playlist.into()));
        }
    });
    let send = sender.clone();
    window.on_select_quality(move |index, apply_now, download| {
        if let Some(quality) = quality_at(index) {
            let _ = send.send(Input::Quality(quality, apply_now, download));
        }
    });
    let send = sender.clone();
    window.on_open_now(move |artist| { let _ = send.send(Input::OpenNow(artist)); });
    let weak = window.as_weak();
    window.on_release_large_artwork(move || {
        if let Some(window) = weak.upgrade() {
            window.set_large_artwork(slint::Image::default());
        }
    });
    let send = sender.clone();
    let player = audio.clone();
    let weak = window.as_weak();
    window.on_request_lyrics(move || {
        if let (Some(window), Some(song)) = (
            weak.upgrade(),
            player.inspect(|state| state.current_song.clone()).flatten(),
        ) {
            if let Some(cover) = &song.cover_art {
                let _ = send.send(Input::Artwork(cover.clone(), true));
            }
            request_lyrics(&window, &send, song);
        }
    });
    let send = sender.clone();
    let weak = window.as_weak();
    window.on_save_relay(move |url, key| {
        if let Some(window) = weak.upgrade() {
            window.set_settings_busy(true);
            window.set_settings_message("".into());
        }
        let _ = send.send(Input::SetRelay(url.into(), key.into()));
    });
    let send = sender.clone();
    let weak = window.as_weak();
    window.on_settings_action(move |action| {
        if let Some(window) = weak.upgrade() {
            window.set_settings_busy(action != "clear-message");
            window.set_settings_message("".into());
        }
        let _ = send.send(Input::SettingsAction(action.into()));
    });
    let send = sender.clone();
    window.on_settings_preference(move |name, value| {
        let _ = send.send(Input::SettingsPreference(name.into(), value));
    });
    let send = sender.clone();
    window.on_prefer_copy(move |prefer| {
        let _ = send.send(Input::PreferOffline(prefer));
    });
    let send = sender.clone();
    window.on_poll_requests(move || {
        let _ = send.send(Input::PollRequests);
    });
    let send = sender.clone();
    window.on_request_action(move |id, action| {
        let _ = send.send(Input::RequestAction(id.into(), action.into()));
    });
    let request_timer = Timer::default();
    let send = sender.clone();
    let weak = window.as_weak();
    request_timer.start(TimerMode::Repeated, Duration::from_secs(4), move || {
        if let Some(window) = weak.upgrade() {
            if window.get_request_enabled()
                && (window.get_home()
                    || window.get_activity_open()
                    || window.get_screen_title() == "Solicitudes")
            {
                let _ = send.send(Input::PollRequests);
            }
        }
    });

    let pending_volume = Rc::new(Cell::new(None::<(f32, Instant)>));
    let pending = pending_volume.clone();
    let controls = audio.clone();
    let weak = window.as_weak();
    window.on_adjust_volume(move |volume| {
        if let Some(window) = weak.upgrade() {
            let volume = (volume.clamp(0.0, 1.0) * 1000.0).round() / 1000.0;
            if window.get_volume() != volume {
                window.set_volume(volume);
                pending.set(Some((volume, Instant::now())));
                controls.send(AudioCommand::SetVolume(volume));
            }
        }
    });
    window.on_previous(move || engine.send(AudioCommand::Prev));
    let engine = audio.clone();
    window.on_next(move || engine.send(AudioCommand::Next));
    let engine = audio.clone();
    window.on_play_queue_index(move |index| {
        if index >= 0 {
            engine.send(AudioCommand::PlayQueueIndex(index as usize));
        }
    });
    let pending_seek = Rc::new(RefCell::new(None));
    let seek_preview = pending_seek.clone();
    let engine = audio.clone();
    window.on_toggle(move || {
        seek_preview.borrow_mut().take();
        engine.send(AudioCommand::TogglePause);
    });
    let next_seek = pending_seek.clone();
    let engine = audio.clone();
    let weak = window.as_weak();
    window.on_seek(move |fraction| {
        if let Some(window) = weak.upgrade() {
            seek_to(
                &window,
                &engine,
                &next_seek,
                f64::from(fraction.clamp(0.0, 1.0)) * f64::from(window.get_duration_seconds()),
                false,
            );
        }
    });
    let next_seek = pending_seek.clone();
    let engine = audio.clone();
    let weak = window.as_weak();
    window.on_seek_seconds(move |seconds| {
        if let Some(window) = weak.upgrade() {
            seek_to(&window, &engine, &next_seek, f64::from(seconds), true);
        }
    });

    let timer = Timer::default();
    let weak = window.as_weak();
    let sender_art = sender.clone();
    let last_error = std::cell::RefCell::new(None::<String>);
    timer.start(TimerMode::Repeated, Duration::from_millis(120), move || {
        let Some(window) = weak.upgrade() else { return };
        let Some((
            song,
            playing,
            position,
            duration,
            error,
            shuffle,
            repeat,
            volume,
            quality,
            loading,
        )) = audio.inspect(|state| {
            (
                state.current_song.clone(),
                state.is_playing,
                state.position_secs,
                state.duration_secs,
                state.error.clone(),
                state.shuffle,
                state.repeat,
                state.volume,
                state.quality_label.clone(),
                state.is_loading,
            )
        })
        else {
            return;
        };
        window.set_playback_loading(loading);
        window.set_playing(playing);
        window.set_has_song(song.is_some());
        let (format, detail) = song
            .as_ref()
            .map(|song| audio_badge(song, &quality))
            .unwrap_or_default();
        window.set_quality_label(format.into());
        window.set_quality_detail(detail.into());
        window.set_shuffle(shuffle);
        window.set_repeat_mode(match repeat {
            models::RepeatMode::Off => 0,
            models::RepeatMode::All => 1,
            models::RepeatMode::One => 2,
        });
        match pending_volume.get() {
            Some((target, since))
                if (volume - target).abs() >= 0.001
                    && since.elapsed() < Duration::from_millis(650) => {}
            _ => {
                pending_volume.set(None);
                window.set_volume(volume);
            }
        }
        window.set_duration(clock(duration).into());
        window.set_duration_seconds(duration as f32);
        window.set_can_seek(song.is_some() && duration > 0.0);
        let song_id = song
            .as_ref()
            .map(|song| song.id.as_str())
            .unwrap_or_default();
        let position = {
            let mut pending = pending_seek.borrow_mut();
            match pending.as_ref() {
                Some(seek)
                    if seek.song == song_id
                        && (position - seek.seconds).abs() > 0.45
                        && seek.started.elapsed() < Duration::from_millis(900) =>
                {
                    seek.seconds
                }
                _ => {
                    *pending = None;
                    position
                }
            }
        };
        update_position(&window, position, duration);
        if window.get_queue_open() {
            let rows = window.get_queue_rows();
            if let Some((index, queue)) = audio.inspect(|state| {
                let changed = rows.row_count() != state.queue.len()
                    || rows.iter().zip(&state.queue).any(|(row, song)| {
                        row.title.as_str() != song.title || row.artist.as_str() != song.artist
                    });
                let queue = changed.then(|| {
                    state
                        .queue
                        .iter()
                        .map(|song| QueueRow {
                            title: song.title.as_str().into(),
                            artist: song.artist.as_str().into(),
                        })
                        .collect::<Vec<_>>()
                });
                (state.queue_index, queue)
            }) {
                window.set_queue_index(index as i32);
                if let Some(queue) = queue {
                    window.set_queue_rows(ModelRc::new(VecModel::from(queue)));
                }
            }
        }
        if *last_error.borrow() != error {
            window.set_playback_error(error.clone().unwrap_or_default().into());
            *last_error.borrow_mut() = error;
        }
        if let Some(song) = song {
            window.set_now_title(song.title.as_str().into());
            window.set_now_artist(song.artist.as_str().into());
            window.set_now_has_album(song.album_id.is_some());
            window.set_now_has_artist(song.artist_id.is_some());
            window.set_favorite(song.starred);
            if window.get_now_id().as_str() != song.id {
                window.set_now_id(song.id.as_str().into());
                let cover = song.cover_art.as_deref().unwrap_or_default();
                if window.get_now_cover().as_str() != cover {
                    window.set_now_cover(cover.into());
                    window.set_artwork(slint::Image::default());
                    window.set_large_artwork(slint::Image::default());
                    if cover.is_empty() {
                        window.set_accent(default_accent());
                    } else {
                        let _ = sender_art.send(Input::Artwork(cover.to_owned(), window.get_lyrics_open()));
                    }
                }
                if window.get_lyrics_open() {
                    request_lyrics(&window, &sender_art, song);
                } else {
                    reset_lyrics(&window);
                }
            }
        } else if !window.get_now_id().is_empty() {
            window.set_now_id("".into());
            window.set_now_cover("".into());
            window.set_now_title("Nada reproduciéndose".into());
            window.set_now_artist("".into());
            window.set_artwork(slint::Image::default());
            window.set_large_artwork(slint::Image::default());
            window.set_favorite(false);
            window.set_accent(default_accent());
            window.set_lyrics_open(false);
            reset_lyrics(&window);
        }
    });
    let result = window.run();
    let _ = sender.send(Input::Exit);
    let _ = worker_thread.join();
    result?;
    Ok(())
}

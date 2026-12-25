#[path = "../../src-tauri/src/audio.rs"]
mod audio;
#[path = "../../src-tauri/src/cache.rs"]
mod cache;
#[path = "../../src-tauri/src/config.rs"]
mod config;
#[path = "../../src-tauri/src/downloads.rs"]
mod downloads;
#[path = "../../src-tauri/src/media.rs"]
mod media;
#[path = "../../src-tauri/src/models.rs"]
mod models;
#[path = "../../src-tauri/src/music_req.rs"]
mod music_req;
mod plex;
mod session;
#[path = "../../src-tauri/src/subsonic.rs"]
mod subsonic;

use audio::{AudioCommand, AudioEngine, PlaybackProvider};
use cache::DiskCache;
use models::{
    Album, Artist, MusicReqJob, MusicReqRequestBody, MusicReqSearchItem, Playlist, Song, StreamingQuality,
};
use session::{Playback, Server, Session};
use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel, Weak};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicI32, Ordering},
    Arc,
};
use std::time::Duration;
use subsonic::SubsonicClient;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;

slint::include_modules!();
const PAGE: usize = 24;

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

enum Input {
    Connect(Server, String),
    Browse(String),
    Search(String),
    Open(i32, usize, bool, bool),
    Favorite,
    Similar,
    Download,
    DownloadFinished(String, Result<(), String>),
    Artwork(String, String),
    Tile(i32, usize),
    Exit,
}

#[derive(Clone)]
enum View {
    Empty,
    Home(Vec<Album>, Vec<(String, usize)>),
    Albums(Vec<Album>),
    Artists(Vec<Artist>),
    Tracks(Vec<Song>),
    Downloads(Vec<Song>),
    Playlists(Vec<Playlist>),
    Catalog(Vec<MusicReqSearchItem>),
    Jobs(Vec<LibraryRowData>),
}

#[derive(Clone)]
struct LibraryRowData {
    title: String,
    subtitle: String,
}

impl View {
    fn rows(&self) -> Vec<LibraryRowData> {
        fn row(title: &str, subtitle: &str) -> LibraryRowData {
            LibraryRowData {
                title: title.to_owned(),
                subtitle: subtitle.to_owned(),
            }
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
                .map(|a| row(&a.name, &format!("{} álbumes", a.album_count)))
                .collect(),
            Self::Tracks(tracks) | Self::Downloads(tracks) => tracks
                .iter()
                .map(|s| row(&s.title, &format!("{} · {}", s.artist, s.album)))
                .collect(),
            Self::Playlists(playlists) => playlists
                .iter()
                .map(|p| row(&p.name, &format!("{} pistas", p.song_count)))
                .collect(),
            Self::Catalog(items) => items
                .iter()
                .map(|i| row(&i.title, &format!("{} · Solicitar", i.artist)))
                .collect(),
            Self::Jobs(jobs) => jobs
                .iter()
                .map(|job| row(&job.title, &job.subtitle))
                .collect(),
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
}

struct Worker {
    window: Weak<PulseWindow>,
    audio: AudioEngine,
    cache: Arc<DiskCache>,
    session: Session,
    library: Option<Library>,
    view: View,
    offset: usize,
    more: bool,
    view_id: Arc<AtomicI32>,
    tile_slots: Arc<tokio::sync::Semaphore>,
    requested_tiles: std::cell::RefCell<HashSet<usize>>,
    grid_start: usize,
    remote_pages: bool,
    visible_title: std::cell::RefCell<String>,
    relay: music_req::MusicReqClient,
    relay_url: String,
    home_requests: Vec<MusicReqJob>,
    back: Vec<Location>,
    forward: Vec<Location>,
    offline_only: bool,
    stream_only: bool,
    input: mpsc::UnboundedSender<Input>,
    queued_downloads: Vec<Song>,
    attempted_downloads: HashSet<String>,
    downloading: bool,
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
        self.display(&location.title);
        self.history();
    }

    fn display(&self, title: &str) {
        let title = title.to_owned();
        *self.visible_title.borrow_mut() = title.clone();
        let mut rows = self.view.rows();
        let paged_grid = matches!(self.view, View::Albums(_) | View::Artists(_));
        let albums = matches!(self.view, View::Albums(_) | View::Home(..));
        let home = matches!(self.view, View::Home(..));
        let more = paged_grid
            && (self.more || (!self.remote_pages && rows.len() > self.grid_start + PAGE));
        let previous = paged_grid
            && if self.remote_pages { self.offset > 0 } else { self.grid_start > 0 };
        if paged_grid {
            rows = rows.into_iter().skip(self.grid_start).take(PAGE).collect();
        }
        let sections: Vec<_> = match &self.view {
            View::Home(_, sections) => sections.iter().map(|(title, count)| GridSection {
                title: title.as_str().into(),
                count: *count as i32,
            }).collect(),
            _ if paged_grid => vec![GridSection { title: "".into(), count: rows.len() as i32 }],
            _ => vec![],
        };
        let id = self.view_id.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        self.requested_tiles.borrow_mut().clear();
        let jobs = &self.home_requests;
        let request_total = jobs.len() as i32;
        let running = jobs.iter().filter(|job| matches!(job.status.as_str(), "downloading" | "tagging" | "searching")).count();
        let queued = jobs.iter().filter(|job| job.status == "queued").count();
        let request_count = match (running, queued, jobs.len()) {
            (0, 0, 0) => "Sin pedidos".to_owned(),
            (0, 0, count) => format!("{count} pedidos"),
            (0, queued, _) => format!("{queued} en espera"),
            (running, 0, _) => format!("{running} en curso"),
            (running, queued, _) => format!("{running} en curso · {queued} en espera"),
        };
        let request = jobs.iter().min_by_key(|job| match job.status.as_str() {
            "downloading" => 0, "tagging" => 1, "searching" => 2, "queued" => 3, "error" => 4, _ => 5,
        }).map(|job| RequestPreview {
            title: job.title.as_str().into(),
            artist: match job.item_type.as_deref() {
                Some("album") => format!("Álbum · {}", job.artist),
                Some("track") => format!("Canción · {}", job.artist),
                _ => job.artist.clone(),
            }.into(),
            status: match job.status.as_str() {
                "queued" => "En espera".into(),
                "searching" => "Buscando".into(),
                "downloading" => format!("Descargando · {:.0}%", job.progress.clamp(0.0, 100.0)).into(),
                "tagging" => "Preparando".into(),
                "done" => "Importado".into(),
                "error" => "No se pudo descargar".into(),
                _ => "Solicitado".into(),
            },
            progress: if job.status == "downloading" { job.progress.clamp(0.0, 100.0) / 100.0 } else { 0.0 },
            failed: job.status == "error",
        }).unwrap_or_default();
        let _ = self.window.upgrade_in_event_loop(move |window| {
            let entries: Vec<_> = rows.into_iter().map(|row| LibraryRow {
                title: row.title.into(),
                subtitle: row.subtitle.into(),
                artwork: slint::Image::default(),
            }).collect();
            window.set_screen_title(title.into());
            window.set_grid_rows(ModelRc::default());
            window.set_entries(ModelRc::new(VecModel::from(entries)));
            window.set_grid_sections(ModelRc::new(VecModel::from(sections)));
            window.set_home(home);
            window.set_album_grid(albums);
            window.set_grid(home || paged_grid);
            window.set_request_count(request_count.into());
            window.set_request_total(request_total);
            window.set_request_preview(request);
            window.set_view_id(id);
            update_grid_rows(&window);
            window.set_can_load_more(more);
            window.set_previous_page(previous);
        });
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
        server.url = config::normalize_server_url(&server.url)?;
        if server.user.trim().is_empty() || credential.is_empty() {
            return Err("Completa el usuario y la credencial".into());
        }
        let library = Library::connect(&server, credential.clone()).await?;
        let label = if server.provider == "plex" {
            "Plex conectado"
        } else {
            "Navidrome conectado"
        };
        credential_entry(&server)?
            .set_password(&credential)
            .map_err(|error| format!("No se pudo guardar la credencial en el llavero: {error}"))?;
        self.session
            .set("server", &server)
            .map_err(|e| e.to_string())?;
        let provider = library.playback();
        let key = format!("playback:{}", provider.account());
        self.audio.send(AudioCommand::SetClient(Some(provider)));
        if let Ok(Some(saved)) = self.session.get::<Playback>(&key) {
            if saved.index < saved.queue.len() {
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
        }
        let download_key = format!("downloads:{}", library.playback().account());
        self.queued_downloads = self
            .session
            .get(&download_key)
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        self.library = Some(library);
        self.back.clear();
        self.forward.clear();
        self.history();
        self.start_download();
        let request_enabled = !self.relay_url.is_empty();
        let self_stream_only = self.stream_only;
        let _ = self.window.upgrade_in_event_loop(move |window| {
            window.set_server_url(server.url.into());
            window.set_stream_only(self_stream_only);
            window.set_request_enabled(request_enabled);
            window.set_connected(true);
            window.set_server_label(label.into());
        });
        self.handle_browse("Inicio").await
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
        if self.downloading {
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
        self.downloading = true;
        let input = self.input.clone();
        tokio::spawn(async move {
            let result = download_original(provider, song).await;
            let _ = input.send(Input::DownloadFinished(id, result));
        });
    }

    async fn handle_browse(&mut self, name: &str) -> Result<(), String> {
        let client = self.library.as_ref().ok_or("Conecta un servidor")?;
        let view = match name {
            "Inicio" => {
                let (home, requests) = tokio::join!(
                    async {
                        match client {
                            Library::Navidrome(client) => client.get_home().await,
                            Library::Plex(client) => Ok(models::HomeData {
                                newest: client.recently_added(12).await?,
                                recent: Vec::new(),
                                frequent: Vec::new(),
                            }),
                        }
                    },
                    async {
                        if self.relay_url.is_empty() {
                            Vec::new()
                        } else {
                            self.relay.list_jobs(&self.relay_url).await.unwrap_or_default()
                        }
                    }
                );
                let home = home?;
                self.home_requests = requests;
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
            "Artistas" => View::Artists(client.artists().await?),
            "Ajustes" => View::Empty,
            "Álbumes" => View::Albums(client.albums(0).await?),
            "Favoritos" => View::Tracks(client.favorites().await?),
            "Playlists" => View::Playlists(client.playlists().await?),
            "Descargas" => View::Downloads(
                client
                    .playback()
                    .downloads()
                    .map(|store| store.list().into_iter().map(|track| track.song).collect())
                    .unwrap_or_default(),
            ),
            "Solicitudes" if !self.relay_url.is_empty() => View::Jobs(
                self.relay
                    .list_jobs(&self.relay_url)
                    .await?
                    .into_iter()
                    .map(|job| LibraryRowData {
                        title: job.title,
                        subtitle: format!("{} · {} · {:.0}%", job.artist, job.status, job.progress),
                    })
                    .collect(),
            ),
            "Solicitudes" => return Err("Configura el servicio music-req de tu biblioteca".into()),
            _ => return Ok(()),
        };
        self.remote_pages = name == "Álbumes";
        self.more = self.remote_pages && matches!(&view, View::Albums(albums) if albums.len() == PAGE);
        self.offset = 0;
        self.grid_start = 0;
        self.view = view;
        self.display(name);
        Ok(())
    }

    async fn handle(&mut self, input: Input) -> Result<(), String> {
        if let Input::Connect(server, secret) = input {
            return self.connect(server, secret).await;
        }
        let client = self.library.as_ref().ok_or("Conecta un servidor")?;
        let current_id = self.view_id.load(Ordering::Relaxed);
        let previous = match &input {
            Input::Browse(name) if !matches!(name.as_str(), "back" | "forward" | "more" | "earlier" | "refresh") => Some(self.location()),
            Input::Search(_) | Input::Similar => Some(self.location()),
            Input::Open(id, _, _, false)
                if *id == current_id && matches!(
                    self.view,
                    View::Home(..) | View::Albums(_) | View::Artists(_) | View::Playlists(_) | View::Catalog(_)
                ) => Some(self.location()),
            _ => None,
        };
        match input {
            Input::Browse(name) if name == "refresh" => {
                let title = self.visible_title.borrow().clone();
                if matches!(&self.view, View::Home(..)) || matches!(title.as_str(), "Álbumes" | "Artistas" | "Favoritos" | "Playlists" | "Descargas" | "Solicitudes") {
                    self.handle_browse(&title).await?;
                } else {
                    match client {
                        Library::Navidrome(client) => { client.ping().await?; }
                        Library::Plex(_) => { client.albums(0).await?; }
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
                let songs = client.search(query.trim()).await?;
                self.more = false;
                self.view = if songs.is_empty() && !self.relay_url.is_empty() {
                    View::Catalog(
                        self.relay
                            .search(&self.relay_url, query.trim(), "track")
                            .await?,
                    )
                } else {
                    View::Tracks(songs)
                };
                self.display("Buscar");
            }
            Input::Download => {
                let song = self
                    .audio
                    .inspect(|s| s.current_song.clone())
                    .flatten()
                    .ok_or("Selecciona una canción")?;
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
                self.attempted_downloads.remove(&song.id);
                self.start_download();
            }
            Input::DownloadFinished(id, result) => {
                self.downloading = false;
                if result.is_ok() {
                    self.queued_downloads.retain(|song| song.id != id);
                    self.attempted_downloads.remove(&id);
                    self.remember_downloads()?;
                    if matches!(self.view, View::Downloads(_)) {
                        self.handle_browse("Descargas").await?;
                    }
                }
                self.start_download();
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
            Input::Favorite => {
                let song = self.audio.inspect(|s| s.current_song.clone()).flatten();
                if let Some(song) = song {
                    let starred = !song.starred;
                    client.favorite(&song, starred).await?;
                    self.audio.send(AudioCommand::UpdateSongStarred {
                        song_id: song.id,
                        starred,
                    });
                }
            }
            Input::Tile(id, index) => {
                if self.view_id.load(Ordering::Relaxed) != id
                    || !self.requested_tiles.borrow_mut().insert(index)
                {
                    return Ok(());
                }
                let cover = match &self.view {
                    View::Home(rows, _) | View::Albums(rows) => rows
                        .get(self.grid_start + index)
                        .and_then(|row| row.cover_art.clone()),
                    View::Artists(rows) => rows
                        .get(self.grid_start + index)
                        .and_then(|row| row.cover_art.clone()),
                    _ => None,
                };
                let Some(cover) = cover else {
                    return Ok(());
                };
                let provider = client.playback();
                let cache = self.cache.clone();
                let window = self.window.clone();
                let slots = self.tile_slots.clone();
                let generation = self.view_id.clone();
                tokio::spawn(async move {
                    let Ok(_permit) = slots.acquire_owned().await else {
                        return;
                    };
                    if generation.load(Ordering::Relaxed) != id {
                        return;
                    }
                    let key = format!("{}_{cover}_260", provider.account());
                    if cache.cover_url(&key).is_none() {
                        let Ok((bytes, mime)) = provider.fetch_cover_art(&cover, 260).await else {
                            return;
                        };
                        cache.store_cover_file(&key, &bytes, &mime);
                    }
                    let path = cache
                        .cover_url(&key)
                        .and_then(|url| reqwest::Url::parse(&url).ok())
                        .and_then(|url| url.to_file_path().ok());
                    let Some(path) = path else {
                        return;
                    };
                    let Ok(Ok((width, height, bytes))) =
                        tokio::task::spawn_blocking(move || read_cover(path, 260, 15.0)).await
                    else {
                        return;
                    };
                    let _ = window.upgrade_in_event_loop(move |window| {
                        if window.get_view_id() != id {
                            return;
                        }
                        let model = window.get_entries();
                        if let Some(mut row) = model.row_data(index) {
                            row.artwork = slint::Image::from_rgba8(slint::SharedPixelBuffer::<
                                slint::Rgba8Pixel,
                            >::clone_from_slice(
                                &bytes, width, height
                            ));
                            model.set_row_data(index, row);
                        }
                    });
                });
            }
            Input::Artwork(song_id, cover_id) => {
                let provider = client.playback();
                let key = format!("{}_{cover_id}_96", provider.account());
                if self.cache.cover_url(&key).is_none() {
                    let (bytes, mime) = provider.fetch_cover_art(&cover_id, 96).await?;
                    self.cache.store_cover_file(&key, &bytes, &mime);
                }
                let path = self
                    .cache
                    .cover_url(&key)
                    .and_then(|url| reqwest::Url::parse(&url).ok())
                    .and_then(|url| url.to_file_path().ok());
                let Some(path) = path else {
                    return Ok(());
                };
                let accent = std::fs::read_to_string(path.with_extension("meta"))
                    .ok()
                    .and_then(|metadata| {
                        let mut channels = metadata
                            .lines()
                            .nth(1)?
                            .split(',')
                            .map(|component| component.trim().parse::<u8>().ok());
                        Some((channels.next()??, channels.next()??, channels.next()??))
                    });
                let pixels = tokio::task::spawn_blocking(move || read_cover(path, 96, 16.0))
                    .await
                    .map_err(|error| error.to_string())??;
                let audio = self.audio.clone();
                let _ = self.window.upgrade_in_event_loop(move |window| {
                    if audio
                        .inspect(|state| {
                            state
                                .current_song
                                .as_ref()
                                .is_some_and(|song| song.id == song_id)
                        })
                        .unwrap_or(false)
                    {
                        let (width, height, bytes) = pixels;
                        let buffer =
                            slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                                &bytes, width, height,
                            );
                        window.set_artwork(slint::Image::from_rgba8(buffer));
                        if let Some((r, g, b)) = accent {
                            window.set_accent(slint::Color::from_rgb_u8(r, g, b));
                        }
                    }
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
                            self.view = View::Tracks(songs);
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
                    if let Some(playlist) = playlists.get(index) {
                        let title = playlist.name.clone();
                        self.view = View::Tracks(client.playlist(&playlist.id).await?);
                        self.display(&title);
                    }
                }
                View::Tracks(tracks) | View::Downloads(tracks) if index < tracks.len() => {
                    self.play_tracks(tracks.clone(), index, stream_only, matches!(self.view, View::Downloads(_)));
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
                        self.handle_browse("Solicitudes").await?;
                    }
                }
                _ => {}
            },
            Input::Connect(_, _) | Input::Exit => {}
        }
        if let Some(previous) = previous {
            if previous.title != self.visible_title.borrow().as_str()
                || self.view_id.load(Ordering::Relaxed) != current_id && matches!(self.view, View::Tracks(_) | View::Albums(_))
            {
                if !previous.title.is_empty() {
                    if self.back.len() == 12 { self.back.remove(0); }
                    self.back.push(previous);
                    self.forward.clear();
                    self.history();
                }
            }
        }
        Ok(())
    }

    fn play_tracks(&mut self, songs: Vec<Song>, index: usize, stream_only: bool, downloads: bool) {
        self.offline_only = downloads && !stream_only;
        self.stream_only = stream_only;
        self.audio.send(AudioCommand::PlayQueue {
            songs, start_index: index, position: None, original: stream_only,
            paused: false, offline_only: self.offline_only,
        });
    }

    async fn run(mut self, mut receiver: mpsc::UnboundedReceiver<Input>) {
        if let Ok(Some(server)) = self.session.get::<Server>("server") {
            if let Ok(password) = credential_entry(&server)
                .and_then(|entry| entry.get_password().map_err(|error| error.to_string()))
            {
                if let Err(error) = self.connect(server, password).await {
                    let _ = self
                        .window
                        .upgrade_in_event_loop(move |window| window.set_status(error.into()));
                }
            }
        }
        let mut ticker = tokio::time::interval(Duration::from_secs(5));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = ticker.tick() => self.checkpoint(),
                message = receiver.recv() => {
                    let Some(message) = message else { break };
                    if matches!(message, Input::Exit) { break; }
                    let busy = !matches!(message, Input::Artwork(_, _) | Input::Tile(_, _));
                    let error = self.handle(message).await.err();
                    if busy {
                        let _ = self.window.upgrade_in_event_loop(move |window| {
                            window.set_busy(false);
                            window.set_status(error.unwrap_or_default().into());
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
    if window.get_home() {
        rows.push(GridRow { summary: true, ..Default::default() });
    }
    let mut first = 0;
    for section in window.get_grid_sections().iter() {
        for offset in (0..section.count).step_by(columns as usize) {
            rows.push(GridRow {
                first: first + offset,
                count: columns.min(section.count - offset),
                title: if offset == 0 { section.title.clone() } else { "".into() },
                summary: false,
            });
        }
        first += section.count;
    }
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
        *pixel = slint::Rgba8Pixel::new(255, 255, 255, ((primary + secondary * (1.0 - primary)) * 255.0).round() as u8);
    }
    slint::Image::from_rgba8(mask)
}

fn read_cover(path: PathBuf, size: u32, radius: f32) -> Result<(u32, u32, Vec<u8>), String> {
    let mut reader = image::ImageReader::open(path)
        .and_then(|reader| reader.with_guessed_format())
        .map_err(|error| error.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(20 * 1024 * 1024);
    reader.limits(limits);
    let mut image = reader
        .decode()
        .map_err(|error| error.to_string())?
        .resize_to_fill(size, size, image::imageops::FilterType::Triangle)
        .into_rgba8();
    // Slint's software renderer only clips children to a rectangle. Mask the decoded pixels.
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let edge_x = x.min(size - 1 - x) as f32 + 0.5;
        let edge_y = y.min(size - 1 - y) as f32 + 0.5;
        if edge_x < radius && edge_y < radius {
            let distance = (radius - edge_x).hypot(radius - edge_y);
            pixel[3] = (f32::from(pixel[3]) * (radius + 0.5 - distance).clamp(0.0, 1.0)).round() as u8;
        }
    }
    Ok((size, size, image.into_raw()))
}

async fn download_original(provider: Arc<dyn PlaybackProvider>, song: Song) -> Result<(), String> {
    let store = provider
        .downloads()
        .ok_or("El servidor no admite descargas")?;
    let mut response = provider
        .open_audio(&song.id, &StreamingQuality::Original)
        .await?;
    let total = response.content_length();
    let staged = store.stage_download()?;
    let mut file = tokio::fs::File::from_std(staged.reopen().map_err(|e| e.to_string())?);
    let mut received = 0;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Descarga interrumpida")?
    {
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        received += chunk.len() as u64;
    }
    if received == 0 || total.is_some_and(|bytes| bytes != received) {
        return Err("El servidor envió una descarga incompleta".into());
    }
    file.sync_all().await.map_err(|e| e.to_string())?;
    drop(file);
    tokio::task::spawn_blocking(move || {
        let check = staged.reopen().map_err(|error| error.to_string())?;
        rodio::Decoder::new(std::io::BufReader::new(check)).map_err(|error| error.to_string())?;
        store
            .save_staged(song, StreamingQuality::Original, staged)
            .map(|_| ())
    })
    .await
    .map_err(|error| error.to_string())?
}

fn credential_entry(server: &Server) -> Result<keyring::Entry, String> {
    let account = format!("{}@{}:{}", server.user, server.provider, server.url);
    keyring::Entry::new("cl.pulse.native.preview", &account).map_err(|error| error.to_string())
}

fn audio_badge(song: &Song, quality: &str) -> (String, String) {
    if !quality.is_empty() && quality != "Original" {
        let mut fields = quality.split_whitespace();
        let format = fields.next().unwrap_or("AUDIO").to_uppercase();
        let detail = fields.next().map(|rate| format!("{rate}kbps")).unwrap_or_default();
        return (format, detail);
    }
    let mut detail = Vec::new();
    if let Some(depth) = song.bit_depth.filter(|depth| *depth >= 16) {
        detail.push(format!("{depth}b"));
    }
    if let Some(rate) = song.sampling_rate.filter(|rate| *rate > 0) {
        let khz = f64::from(rate) / 1000.0;
        let precision = usize::from(rate % 1000 != 0);
        detail.push(format!("{khz:.precision$}kHz"));
    } else if let Some(rate) = song.bit_rate.filter(|rate| *rate > 0) {
        detail.push(format!("{rate}kbps"));
    }
    (song.suffix.as_deref().unwrap_or("AUDIO").to_uppercase(), detail.join(" · "))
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
    config::set_config_dir(root.clone());
    let cache = Arc::new(DiskCache::with_base_dir(root.join("cache")).map_err(anyhow::Error::msg)?);
    let audio = AudioEngine::new(cache.clone(), |_| {}, true, 0.8, StreamingQuality::Original);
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
        window.set_ui_font("Helvetica Neue".into());
        let weak = window.as_weak();
        window.on_drag_window(move || {
            use slint::winit_030::WinitWindowAccessor;
            if let Some(window) = weak.upgrade() {
                window.window().with_winit_window(|native| { let _ = native.drag_window(); });
            }
        });
    }
    window.set_glow_mask(glow_mask());
    let weak = window.as_weak();
    window.on_reflow_grid(move || {
        if let Some(window) = weak.upgrade() {
            update_grid_rows(&window);
        }
    });
    let (sender, receiver) = mpsc::unbounded_channel();
    let worker = Worker {
        window: window.as_weak(),
        cache,
        audio: audio.clone(),
        session,
        library: None,
        view: View::Empty,
        offset: 0,
        more: false,
        view_id: Arc::new(AtomicI32::new(0)),
        tile_slots: Arc::new(tokio::sync::Semaphore::new(3)),
        requested_tiles: std::cell::RefCell::new(HashSet::new()),
        grid_start: 0,
        remote_pages: false,
        visible_title: std::cell::RefCell::new(String::new()),
        relay: music_req::MusicReqClient::new().map_err(anyhow::Error::msg)?,
        relay_url: std::env::var("PULSE_MUSIC_REQ_URL").unwrap_or_default(),
        home_requests: Vec::new(),
        back: Vec::new(),
        forward: Vec::new(),
        offline_only: false,
        stream_only: false,
        input: sender.clone(),
        queued_downloads: Vec::new(),
        attempted_downloads: HashSet::new(),
        downloading: false,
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
        }
        let server = Server {
            provider: if plex { "plex" } else { "navidrome" }.into(),
            url: url.into(),
            user: user.trim().into(),
        };
        let _ = send.send(Input::Connect(server, password.into()));
    });
    let send = sender.clone();
    window.on_browse(move |view| {
        let _ = send.send(Input::Browse(view.into()));
    });
    let send = sender.clone();
    window.on_search(move |query| {
        let _ = send.send(Input::Search(query.into()));
    });
    let send = sender.clone();
    window.on_open_row(move |id, index, stream, play_album| {
        if index >= 0 {
            let _ = send.send(Input::Open(id, index as usize, stream, play_album));
        }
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
    window.on_load_cover(move |id, index| {
        if index >= 0 {
            let _ = tile_events.send(Input::Tile(id, index as usize));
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
    let controls = audio.clone();
    window.on_adjust_volume(move |volume| controls.send(AudioCommand::SetVolume(volume)));
    window.on_toggle(move || engine.send(AudioCommand::TogglePause));
    let engine = audio.clone();
    window.on_previous(move || engine.send(AudioCommand::Prev));
    let engine = audio.clone();
    window.on_next(move || engine.send(AudioCommand::Next));
    let engine = audio.clone();
    window.on_seek(move |fraction| {
        if let Some(duration) = engine.inspect(|state| state.duration_secs) {
            engine.send(AudioCommand::Seek(
                duration * f64::from(fraction.clamp(0.0, 1.0)),
            ));
        }
    });

    let timer = Timer::default();
    let weak = window.as_weak();
    let sender_art = sender.clone();
    let visible_song = std::cell::RefCell::new(None::<String>);
    let last_error = std::cell::RefCell::new(None::<String>);
    timer.start(TimerMode::Repeated, Duration::from_millis(200), move || {
        let Some(window) = weak.upgrade() else { return };
        let Some((song, playing, position, duration, error, shuffle, repeat, volume, quality, loading)) = audio
            .inspect(|state| {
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
        window.set_playing(playing);
        window.set_has_song(song.is_some());
        let (format, detail) = song.as_ref()
            .filter(|_| !loading)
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
        window.set_volume(volume);
        window.set_elapsed(clock(position).into());
        window.set_duration(clock(duration).into());
        window.set_progress(if duration > 0.0 {
            (position / duration).clamp(0.0, 1.0) as f32
        } else {
            0.0
        });
        if *last_error.borrow() != error {
            window.set_playback_error(error.clone().unwrap_or_default().into());
            *last_error.borrow_mut() = error;
        }
        if let Some(song) = song {
            window.set_now_title(song.title.into());
            window.set_now_artist(song.artist.into());
            window.set_favorite(song.starred);
            if visible_song.borrow().as_deref() != Some(&song.id) {
                *visible_song.borrow_mut() = Some(song.id.clone());
                window.set_artwork(slint::Image::default());
                if let Some(cover) = song.cover_art {
                    let _ = sender_art.send(Input::Artwork(song.id, cover));
                } else {
                    window.set_accent(slint::Color::from_rgb_u8(168, 85, 247));
                }
            }
        } else if visible_song.borrow_mut().take().is_some() {
            window.set_now_title("Nada reproduciéndose".into());
            window.set_now_artist("".into());
            window.set_artwork(slint::Image::default());
            window.set_favorite(false);
            window.set_accent(slint::Color::from_rgb_u8(168, 85, 247));
        }
    });
    let result = window.run();
    let _ = sender.send(Input::Exit);
    let _ = worker_thread.join();
    result?;
    Ok(())
}

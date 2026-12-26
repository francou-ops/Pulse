use super::*;

#[derive(Eq, PartialEq, Hash)]
pub(super) enum DiscoveryCover {
    Library(String),
    Remote(String),
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct ActivityArtSource {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub kind: String,
    pub imported: bool,
    pub url: Option<String>,
}

fn remote_cover_url(server: &str, url: &str) -> Option<String> {
    if url.trim().is_empty() {
        return None;
    }
    let base = reqwest::Url::parse(server).ok()?;
    let url = base.join(url).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.to_string())
}

async fn load_discovery_cover(
    provider: &Arc<dyn PlaybackProvider>,
    cache: &Arc<DiskCache>,
    relay: &music_req::MusicReqClient,
    cover: DiscoveryCover,
) -> Result<image::RgbaImage, String> {
    let (path, bytes) = match cover {
        DiscoveryCover::Library(id) => (Some(cached_cover(provider, cache, &id, 96).await?), None),
        DiscoveryCover::Remote(url) => {
            let (bytes, _) =
                tokio::time::timeout(Duration::from_secs(4), relay.fetch_image_bytes(&url))
                    .await
                    .map_err(|_| "La carátula tardó demasiado")??;
            (None, Some(bytes))
        }
    };
    tokio::task::spawn_blocking(move || {
        if let Some(path) = path {
            decode_cover(path, 96)
        } else {
            let reader = image::ImageReader::new(std::io::Cursor::new(bytes.unwrap_or_default()))
                .with_guessed_format()
                .map_err(|error| error.to_string())?;
            decode_image(reader, 96)
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

async fn activity_cover(
    library: &Library,
    cache: &Arc<DiskCache>,
    relay: &music_req::MusicReqClient,
    relay_url: &str,
    item: ActivityArtSource,
) -> Option<image::RgbaImage> {
    let provider = library.playback();
    if let Some(url) = item
        .url
        .as_deref()
        .and_then(|url| remote_cover_url(relay_url, url))
    {
        if let Ok(image) =
            load_discovery_cover(&provider, cache, relay, DiscoveryCover::Remote(url)).await
        {
            return Some(image);
        }
    }
    let same = |title: &str, artist: &str| {
        title.trim().to_lowercase() == item.title.trim().to_lowercase()
            && artist.trim().to_lowercase() == item.artist.trim().to_lowercase()
    };
    if item.imported {
        let cover = if item.kind == "album" {
            let albums = match library {
                Library::Plex(plex) => plex.library_search(&item.title).await,
                Library::Navidrome(client) => client.search(&item.title).await,
            };
            albums.ok().and_then(|result| {
                result
                    .albums
                    .into_iter()
                    .find(|album| same(&album.name, &album.artist))
                    .and_then(|album| album.cover_art)
            })
        } else {
            library.search(&item.title).await.ok().and_then(|songs| {
                songs
                    .into_iter()
                    .find(|song| same(&song.title, &song.artist))
                    .and_then(|song| song.cover_art)
            })
        };
        if let Some(cover) = cover {
            if let Ok(image) =
                load_discovery_cover(&provider, cache, relay, DiscoveryCover::Library(cover)).await
            {
                return Some(image);
            }
        }
    }
    let query = format!("{} {}", item.title, item.artist);
    let item = relay
        .search(relay_url, &query, &item.kind)
        .await
        .ok()?
        .into_iter()
        .find(|candidate| {
            candidate.cover_url.is_some()
                && (same(&candidate.title, &candidate.artist)
                    || (candidate.artist.trim().to_lowercase()
                        == item.artist.trim().to_lowercase()
                        && candidate
                            .title
                            .to_lowercase()
                            .starts_with(&format!("{} (", item.title.trim().to_lowercase()))))
        })?;
    load_discovery_cover(
        &provider,
        cache,
        relay,
        DiscoveryCover::Remote(remote_cover_url(relay_url, item.cover_url.as_deref()?)?),
    )
    .await
    .ok()
}

impl Worker {
    pub(super) fn update_activity_art(&mut self, sources: Vec<ActivityArtSource>) {
        if self.activity_art_sources == sources {
            return;
        }
        let old = std::mem::replace(&mut self.activity_art_sources, sources.clone());
        let reuse: Vec<_> = sources
            .iter()
            .map(|source| old.iter().position(|item| item == source))
            .collect();
        let generation = self.activity_art_generation.clone();
        let id = generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let load = self.activity_art_generation.clone();
        let window = self.window.clone();
        let library = self.library.clone();
        let slots = self.discovery_slots.clone();
        let cache = self.cache.clone();
        let relay = self.relay.clone();
        let url = self.relay_url.clone();
        let runtime = tokio::runtime::Handle::current();
        let _ = self.window.upgrade_in_event_loop(move |ui| {
            if load.load(Ordering::Relaxed) != id {
                return;
            }
            let old = ui.get_activity_covers();
            let images: Vec<_> = reuse
                .into_iter()
                .map(|index| {
                    index
                        .and_then(|index| old.row_data(index))
                        .unwrap_or_default()
                })
                .collect();
            ui.set_request_art(images.first().cloned().unwrap_or_default());
            ui.set_activity_covers(ModelRc::new(VecModel::from(images.clone())));
            let Some(library) = library else { return };
            for (index, (source, image)) in sources.into_iter().zip(images).enumerate() {
                if image.size().width > 0 {
                    continue;
                }
                let (generation, window, library, slots, cache, relay, url) = (
                    generation.clone(),
                    window.clone(),
                    library.clone(),
                    slots.clone(),
                    cache.clone(),
                    relay.clone(),
                    url.clone(),
                );
                runtime.spawn(async move {
                    let Ok(_permit) = slots.acquire().await else {
                        return;
                    };
                    if generation.load(Ordering::Relaxed) != id {
                        return;
                    }
                    let Ok(Some(image)) = tokio::time::timeout(
                        Duration::from_secs(12),
                        activity_cover(&library, &cache, &relay, &url, source),
                    )
                    .await
                    else {
                        return;
                    };
                    let _ = window.upgrade_in_event_loop(move |ui| {
                        if generation.load(Ordering::Relaxed) == id {
                            let image = to_slint_image(mask_cover(image, 19.0));
                            ui.get_activity_covers().set_row_data(index, image.clone());
                            if index == 0 {
                                ui.set_request_art(image);
                            }
                        }
                    });
                });
            }
        });
    }

    pub(super) fn open_search_view(&mut self, view: View, section: &str, title: &str) {
        if self.back.len() == 12 {
            self.back.remove(0);
        }
        self.back.push(self.location());
        self.forward.clear();
        self.view = view;
        self.navigation_section = section.into();
        self.grid_start = 0;
        self.offset = 0;
        self.remote_pages = false;
        self.more = false;
        self.display(title);
        self.history();
    }

    pub(super) fn cancel_request_search(&mut self) {
        self.discovery_revision = self.discovery_revision.wrapping_add(1);
        if let Some(task) = self.discovery_task.take() {
            task.abort();
        }
    }

    pub(super) fn find_requests(&mut self, query: String, albums: bool) {
        self.cancel_request_search();
        self.discovery_query = query.clone();
        self.discovery_album_mode = albums;
        self.close_request_album();
        self.discovery.clear();
        if query.trim().is_empty() || self.relay_url.is_empty() {
            self.publish_discovery("");
            return;
        }
        self.publish_discovery("Buscando…");
        let relay = self.relay.clone();
        let url = self.relay_url.clone();
        let revision = self.discovery_revision;
        let input = self.input.clone();
        self.discovery_task = Some(tokio::spawn(async move {
            let result = relay
                .search(&url, query.trim(), if albums { "album" } else { "track" })
                .await;
            let _ = input.send(Input::RequestSearchReady(revision, result));
        }));
    }

    pub(super) fn finish_request_search(
        &mut self,
        revision: i32,
        result: Result<Vec<MusicReqSearchItem>, String>,
    ) {
        if revision == self.discovery_revision {
            self.discovery_task = None;
            let message = match result {
                Ok(items) => {
                    self.discovery = items;
                    if self.discovery.is_empty() {
                        "Sin resultados".into()
                    } else {
                        String::new()
                    }
                }
                Err(error) => error,
            };
            self.publish_discovery(&message);
        }
    }

    pub(super) fn close_request_album(&mut self) {
        self.request_album_revision = self.request_album_revision.wrapping_add(1);
        self.request_album = None;
        self.request_album_tracks.clear();
        let _ = self.window.upgrade_in_event_loop(|window| {
            window.set_request_album_open(false);
            window.set_request_album_tracks(ModelRc::default());
            window.set_request_album_cover(slint::Image::default());
        });
    }

    fn open_request_album(&mut self, item: MusicReqSearchItem, index: i32) {
        self.request_album_revision = self.request_album_revision.wrapping_add(1);
        self.request_album = None;
        self.request_album_tracks.clear();
        let revision = self.request_album_revision;
        let title = if item.item_type == "album" {
            item.title.clone()
        } else {
            item.album.clone()
        };
        let artist = item.artist.clone();
        let _ = self.window.upgrade_in_event_loop(move |window| {
            window.set_request_album_ticket(revision);
            window.set_request_album_cover(
                window
                    .get_request_covers()
                    .row_data(index as usize)
                    .unwrap_or_default(),
            );
            window.set_request_album_info(DiscoverItem {
                title: title.into(),
                subtitle: artist.into(),
                ..Default::default()
            });
            window.set_request_album_tracks(ModelRc::default());
            window.set_request_album_message("Cargando pistas…".into());
            window.set_request_album_available(false);
            window.set_request_album_loading(true);
            window.set_request_album_open(true);
        });
        let relay = self.relay.clone();
        let url = self.relay_url.clone();
        let input = self.input.clone();
        let provider = self.library.as_ref().map(Library::playback);
        let cache = self.cache.clone();
        let slots = self.discovery_slots.clone();
        let window = self.window.clone();
        tokio::spawn(async move {
            let result = async {
                let album = if item.item_type == "album" {
                    item
                } else if let Some(id) = item.album_id.clone() {
                    MusicReqSearchItem {
                        id,
                        title: item.album.clone(),
                        duration_sec: 0,
                        in_library: false,
                        item_type: "album".into(),
                        ..item
                    }
                } else {
                    relay
                        .search(&url, &format!("{} {}", item.artist, item.album), "album")
                        .await?
                        .into_iter()
                        .find(|album| {
                            album.title.eq_ignore_ascii_case(&item.album)
                                && album.artist.eq_ignore_ascii_case(&item.artist)
                        })
                        .ok_or("No se encontró el álbum en Music Request")?
                };
                let cover = album
                    .cover_url
                    .as_deref()
                    .and_then(|uri| remote_cover_url(&url, uri));
                if let (Some(cover), Some(provider)) = (cover, provider) {
                    let relay = relay.clone();
                    let title = album.title.clone();
                    tokio::spawn(async move {
                        let Ok(_permit) = slots.acquire().await else {
                            return;
                        };
                        let Ok(image) = load_discovery_cover(
                            &provider,
                            &cache,
                            &relay,
                            DiscoveryCover::Remote(cover),
                        )
                        .await
                        else {
                            return;
                        };
                        let _ = window.upgrade_in_event_loop(move |ui| {
                            if ui.get_request_album_open()
                                && ui.get_request_album_ticket() == revision
                                && ui.get_request_album_info().title.as_str() == title
                            {
                                ui.set_request_album_cover(to_slint_image(mask_cover(image, 12.0)));
                            }
                        });
                    });
                }
                let tracks = relay.album_tracks(&url, &album.id).await.map(|mut tracks| {
                    for track in &mut tracks {
                        if track.cover_url.is_none() {
                            track.cover_url = album.cover_url.clone();
                        }
                        if track.album.is_empty() {
                            track.album = album.title.clone();
                        }
                        if track.album_id.is_none() {
                            track.album_id = Some(album.id.clone());
                        }
                    }
                    tracks
                });
                Ok((album, tracks))
            }
            .await;
            let _ = input.send(Input::RequestAlbumReady(revision, result));
        });
    }

    pub(super) fn finish_request_album(
        &mut self,
        revision: i32,
        result: Result<(MusicReqSearchItem, Result<Vec<MusicReqSearchItem>, String>), String>,
    ) {
        if revision != self.request_album_revision {
            return;
        }
        let message = match result {
            Ok((album, tracks)) => {
                self.request_album = Some(album);
                match tracks {
                    Ok(tracks) => {
                        self.request_album_tracks = tracks;
                        if self.request_album_tracks.is_empty() {
                            "No se encontraron pistas para este álbum".into()
                        } else {
                            String::new()
                        }
                    }
                    Err(error) => error,
                }
            }
            Err(error) => error,
        };
        self.publish_request_album();
        let available = self.request_album.is_some();
        let _ = self.window.upgrade_in_event_loop(move |window| {
            window.set_request_album_available(available);
            window.set_request_album_loading(false);
            window.set_request_album_message(message.into());
        });
    }

    pub(super) async fn request_result(&mut self, index: i32, action: &str) -> Result<(), String> {
        let item = match action {
            "download-album" => self.request_album.as_ref(),
            "download-track" | "track-artist" => self.request_album_tracks.get(index as usize),
            _ => self.discovery.get(index as usize),
        }
        .cloned()
        .ok_or("El resultado ya no está disponible")?;
        match action {
            "artist" | "track-artist" => {
                let query = item.artist.clone();
                let _ = self.window.upgrade_in_event_loop(move |window| {
                    window.set_request_query(query.into());
                    window.set_request_albums(true);
                });
                self.find_requests(item.artist, true);
            }
            "album" => self.open_request_album(item, index),
            "download" | "download-album" | "download-track" => {
                if !self
                    .request_state(&item, &self.downloaded_keys())
                    .is_empty()
                {
                    return Ok(());
                }
                let key = Self::request_key(&item);
                self.pending_requests
                    .retain(|_, started| started.elapsed() < Duration::from_secs(45));
                self.pending_requests.insert(key.clone(), Instant::now());
                self.refresh_discovery_status();
                let result = self
                    .relay
                    .request_download(
                        &self.relay_url,
                        &MusicReqRequestBody {
                            item_type: item.item_type,
                            title: item.title,
                            artist: item.artist,
                            album: item.album,
                            year: item.year,
                            duration_sec: item.duration_sec,
                            cover_url: item.cover_url,
                            replace: None,
                            replace_path: None,
                        },
                    )
                    .await;
                if let Err(error) = result {
                    self.pending_requests.remove(&key);
                    self.refresh_discovery_status();
                    let message = error.clone();
                    let _ = self.window.upgrade_in_event_loop(move |window| {
                        if window.get_request_album_open() {
                            window.set_request_album_message(message.into());
                        }
                    });
                    return Err(error);
                }
                self.poll_requests();
            }
            _ => {}
        }
        Ok(())
    }

    fn request_key(item: &MusicReqSearchItem) -> (String, String, String) {
        (
            item.item_type.clone(),
            item.title.trim().to_lowercase(),
            item.artist.trim().to_lowercase(),
        )
    }

    fn downloaded_keys(&self) -> HashSet<(String, String, String)> {
        self.library
            .as_ref()
            .and_then(|library| library.playback().downloads())
            .map(|store| {
                store
                    .list()
                    .into_iter()
                    .map(|download| {
                        let song = download.song;
                        (
                            song.title.trim().to_lowercase(),
                            song.artist.trim().to_lowercase(),
                            song.album.trim().to_lowercase(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn request_state(
        &self,
        item: &MusicReqSearchItem,
        saved: &HashSet<(String, String, String)>,
    ) -> String {
        if item.item_type == "track"
            && saved.contains(&(
                item.title.trim().to_lowercase(),
                item.artist.trim().to_lowercase(),
                item.album.trim().to_lowercase(),
            ))
        {
            return "Descargada".into();
        }
        if item.in_library {
            return "En biblioteca".into();
        }
        self.home_requests
            .iter()
            .filter(|job| {
                job.item_type
                    .as_ref()
                    .is_none_or(|kind| kind == &item.item_type)
                    && job.title.eq_ignore_ascii_case(&item.title)
                    && job.artist.eq_ignore_ascii_case(&item.artist)
            })
            .filter(|job| job.status != "error")
            .min_by_key(|job| request_order(&job.status))
            .map_or_else(
                || {
                    if self
                        .pending_requests
                        .get(&Self::request_key(item))
                        .is_some_and(|started| started.elapsed() < Duration::from_secs(45))
                    {
                        "En cola".into()
                    } else {
                        String::new()
                    }
                },
                |job| match job.status.as_str() {
                    "done" => "En biblioteca".into(),
                    "queued" => "En cola".into(),
                    "downloading" => format!("{:.0}%", job.progress.clamp(0.0, 100.0)),
                    "searching" => "Buscando".into(),
                    "tagging" => "Preparando".into(),
                    _ => String::new(),
                },
            )
    }

    pub(super) fn refresh_discovery_status(&self) {
        self.publish_request_album();
        if self.discovery.is_empty() {
            return;
        }
        let saved = self.downloaded_keys();
        let statuses: Vec<_> = self
            .discovery
            .iter()
            .map(|item| self.request_state(item, &saved))
            .collect();
        let _ = self.window.upgrade_in_event_loop(move |window| {
            let rows = window.get_request_results();
            for (index, status) in statuses.into_iter().enumerate() {
                if let Some(mut row) = rows.row_data(index) {
                    if row.state.as_str() != status.as_str() {
                        row.state = status.into();
                        rows.set_row_data(index, row);
                    }
                }
            }
        });
    }

    fn publish_request_album(&self) {
        let Some(album) = &self.request_album else {
            return;
        };
        let saved = self.downloaded_keys();
        let info = DiscoverItem {
            title: album.title.as_str().into(),
            subtitle: album.artist.as_str().into(),
            detail: album
                .year
                .map(|year| year.to_string())
                .unwrap_or_default()
                .into(),
            state: self.request_state(album, &saved).into(),
            ..Default::default()
        };
        let tracks = self
            .request_album_tracks
            .iter()
            .map(|track| DiscoverItem {
                title: track.title.as_str().into(),
                subtitle: track.artist.as_str().into(),
                detail: if track.duration_sec > 0 {
                    clock(f64::from(track.duration_sec)).into()
                } else {
                    "—".into()
                },
                state: self.request_state(track, &saved).into(),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        let _ = self.window.upgrade_in_event_loop(move |window| {
            window.set_request_album_info(info);
            let model = window.get_request_album_tracks();
            if model.row_count() != tracks.len() {
                window.set_request_album_tracks(ModelRc::new(VecModel::from(tracks)));
            } else {
                for (index, track) in tracks.into_iter().enumerate() {
                    if model.row_data(index).as_ref() != Some(&track) {
                        model.set_row_data(index, track);
                    }
                }
            }
        });
    }

    fn publish_discovery(&self, message: &str) {
        let saved = self.downloaded_keys();
        let rows = self
            .discovery
            .iter()
            .map(|item| DiscoverItem {
                title: item.title.as_str().into(),
                subtitle: item.artist.as_str().into(),
                detail: if item.item_type == "album" {
                    "Ver pistas".into()
                } else {
                    format!("{} · {}", item.album, clock(f64::from(item.duration_sec))).into()
                },
                state: self.request_state(item, &saved).into(),
                heading: "".into(),
            })
            .collect();
        let covers = self
            .discovery
            .iter()
            .map(|item| {
                item.cover_url
                    .as_deref()
                    .and_then(|url| remote_cover_url(&self.relay_url, url))
                    .map(DiscoveryCover::Remote)
            })
            .collect();
        let query = self.discovery_query.clone();
        self.show_discovery(
            None,
            Some((query, self.discovery_album_mode)),
            rows,
            covers,
            message.into(),
        );
    }

    pub(super) fn show_discovery(
        &self,
        spotlight: Option<String>,
        request: Option<(String, bool)>,
        rows: Vec<DiscoverItem>,
        covers: Vec<Option<DiscoveryCover>>,
        message: String,
    ) {
        let is_spotlight = spotlight.is_some();
        let generation = if is_spotlight {
            &self.spotlight_generation
        } else {
            &self.discovery_generation
        }
        .clone();
        let id = generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let count = rows.len();
        let query = spotlight.clone();
        let _ = self.window.upgrade_in_event_loop(move |window| {
            let art = ModelRc::new(VecModel::from(vec![slint::Image::default(); count]));
            let rows = ModelRc::new(VecModel::from(rows));
            if let Some(query) = query {
                if !window.get_spotlight_open() || window.get_spotlight_query().as_str() != query {
                    return;
                }
                window.set_spotlight_rows(rows);
                window.set_spotlight_art(art);
                window.set_spotlight_message(message.into());
            } else if let Some((query, albums)) = request {
                if window.get_request_query().as_str() != query
                    || window.get_request_albums() != albums
                {
                    return;
                }
                window.set_request_results(rows);
                window.set_request_covers(art);
                window.set_request_message(message.into());
            }
        });
        let Some(provider) = self.library.as_ref().map(Library::playback) else {
            return;
        };
        let window = self.window.clone();
        let cache = self.cache.clone();
        let relay = self.relay.clone();
        let slots = self.discovery_slots.clone();
        let mut grouped = Vec::<(DiscoveryCover, Vec<usize>)>::new();
        let mut by_cover = std::collections::HashMap::new();
        for (index, cover) in covers.into_iter().enumerate() {
            if let Some(cover) = cover {
                by_cover.entry(cover).or_insert_with(Vec::new).push(index);
            }
        }
        grouped.extend(by_cover);
        grouped.sort_by_key(|(_, indices)| indices[0]);
        for (cover, indices) in grouped {
            let (slots, generation, provider, cache, relay, window, spotlight) = (
                slots.clone(),
                generation.clone(),
                provider.clone(),
                cache.clone(),
                relay.clone(),
                window.clone(),
                spotlight.clone(),
            );
            tokio::spawn(async move {
                let Ok(_permit) = slots.acquire().await else {
                    return;
                };
                if generation.load(Ordering::Relaxed) != id {
                    return;
                }
                let Ok(image) = load_discovery_cover(&provider, &cache, &relay, cover).await else {
                    return;
                };

                let control = generation.clone();
                let query = spotlight.clone();
                let _ = window.upgrade_in_event_loop(move |window| {
                    if control.load(Ordering::Relaxed) != id {
                        return;
                    }
                    let art = if let Some(query) = query {
                        if window.get_spotlight_query().as_str() != query
                            || !window.get_spotlight_open()
                        {
                            return;
                        }
                        window.get_spotlight_art()
                    } else {
                        window.get_request_covers()
                    };
                    let image = to_slint_image(mask_cover(image, 19.0));
                    for index in indices {
                        art.set_row_data(index, image.clone());
                    }
                });
            });
        }
    }
}

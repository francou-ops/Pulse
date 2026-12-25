use super::*;

#[derive(Eq, PartialEq, Hash)]
pub(super) enum DiscoveryCover {
    Library(String),
    Remote(String),
}

impl Worker {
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

    pub(super) async fn find_requests(
        &mut self,
        query: String,
        albums: bool,
    ) -> Result<(), String> {
        if self.relay_url.is_empty() {
            return Err("Configura Music Request primero".into());
        }
        let query = query.trim().to_owned();
        self.discovery_query = query.clone();
        self.discovery_album_mode = albums;
        self.discovery_album.clear();
        self.discovery.clear();
        if !query.is_empty() {
            self.discovery = self
                .relay
                .search(
                    &self.relay_url,
                    &query,
                    if albums { "album" } else { "track" },
                )
                .await?;
        }
        self.publish_discovery(if !query.is_empty() && self.discovery.is_empty() {
            "Sin resultados"
        } else {
            ""
        });
        Ok(())
    }

    pub(super) async fn request_result(&mut self, index: i32, action: &str) -> Result<(), String> {
        let item = self
            .discovery
            .get(index as usize)
            .cloned()
            .ok_or("El resultado ya no está disponible")?;
        match action {
            "artist" => self.find_requests(item.artist, true).await?,
            "album" => {
                let album = if item.item_type == "album" {
                    item
                } else if let Some(id) = item.album_id.clone() {
                    MusicReqSearchItem {
                        id,
                        title: item.album.clone(),
                        item_type: "album".into(),
                        ..item
                    }
                } else {
                    let albums = self
                        .relay
                        .search(
                            &self.relay_url,
                            &format!("{} {}", item.artist, item.album),
                            "album",
                        )
                        .await?;
                    albums
                        .into_iter()
                        .find(|album| {
                            album.title.eq_ignore_ascii_case(&item.album)
                                && album.artist.eq_ignore_ascii_case(&item.artist)
                        })
                        .ok_or("No se encontró el álbum en Music Request")?
                };
                let mut tracks = self.relay.album_tracks(&self.relay_url, &album.id).await?;
                for track in &mut tracks {
                    if track.cover_url.is_none() {
                        track.cover_url = album.cover_url.clone();
                    }
                    if track.album_id.is_none() {
                        track.album_id = Some(album.id.clone());
                    }
                }
                self.discovery_album = album.title;
                self.discovery = tracks;
                self.publish_discovery(if self.discovery.is_empty() {
                    "El álbum no tiene pistas disponibles"
                } else {
                    ""
                });
            }
            "download" => {
                if !self
                    .request_state(&item, &self.downloaded_keys())
                    .is_empty()
                {
                    return Ok(());
                }
                let key = Self::request_key(&item);
                self.relay
                    .request_download(
                        &self.relay_url,
                        &MusicReqRequestBody {
                            item_type: item.item_type,
                            title: item.title.clone(),
                            artist: item.artist.clone(),
                            album: item.album,
                            year: item.year,
                            duration_sec: item.duration_sec,
                            cover_url: item.cover_url,
                            replace: None,
                            replace_path: None,
                        },
                    )
                    .await?;
                self.pending_requests
                    .retain(|_, started| started.elapsed() < Duration::from_secs(45));
                self.pending_requests.insert(key, Instant::now());
                let _ = self.window.upgrade_in_event_loop(move |window| {
                    let rows = window.get_request_results();
                    if let Some(mut row) = rows.row_data(index as usize) {
                        if row.title.as_str() == item.title {
                            row.state = "En cola".into();
                            rows.set_row_data(index as usize, row);
                        }
                    }
                });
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
    ) -> &'static str {
        if item.item_type == "track"
            && saved.contains(&(
                item.title.trim().to_lowercase(),
                item.artist.trim().to_lowercase(),
                item.album.trim().to_lowercase(),
            ))
        {
            return "Descargada";
        }
        if item.in_library {
            return "En biblioteca";
        }
        self.home_requests
            .iter()
            .filter(|job| {
                job.title.eq_ignore_ascii_case(&item.title)
                    && job.artist.eq_ignore_ascii_case(&item.artist)
            })
            .min_by_key(|job| request_order(&job.status))
            .map_or_else(
                || {
                    if self
                        .pending_requests
                        .get(&Self::request_key(item))
                        .is_some_and(|started| started.elapsed() < Duration::from_secs(45))
                    {
                        "En cola"
                    } else {
                        ""
                    }
                },
                |job| match job.status.as_str() {
                    "done" => "En biblioteca",
                    "queued" => "En cola",
                    "downloading" => "Descargando",
                    "searching" => "Buscando",
                    "tagging" => "Preparando",
                    _ => "",
                },
            )
    }

    pub(super) fn refresh_discovery_status(&self) {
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
                    if row.state.as_str() != status {
                        row.state = status.into();
                        rows.set_row_data(index, row);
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
            .map(|item| item.cover_url.clone().map(DiscoveryCover::Remote))
            .collect();
        let query = self.discovery_query.clone();
        let album = self.discovery_album.clone();
        let mode = self.discovery_album_mode;
        let _ = self.window.upgrade_in_event_loop(move |window| {
            window.set_request_query(query.into());
            window.set_request_albums(mode);
            window.set_request_album(album.into());
        });
        self.show_discovery(None, rows, covers, message.into());
    }

    pub(super) fn show_discovery(
        &self,
        spotlight: Option<String>,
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
                if window.get_spotlight_query().as_str() != query {
                    return;
                }
                window.set_spotlight_rows(rows);
                window.set_spotlight_art(art);
                window.set_spotlight_message(message.into());
            } else {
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
        let slots = self.tile_slots.clone();
        let mut grouped = Vec::<(DiscoveryCover, Vec<usize>)>::new();
        let mut by_cover = std::collections::HashMap::new();
        for (index, cover) in covers.into_iter().enumerate() {
            if let Some(cover) = cover {
                by_cover.entry(cover).or_insert_with(Vec::new).push(index);
            }
        }
        grouped.extend(by_cover);
        grouped.sort_by_key(|(_, indices)| indices[0]);
        tokio::spawn(async move {
            for (cover, indices) in grouped {
                let Ok(_permit) = slots.acquire().await else {
                    return;
                };
                if generation.load(Ordering::Relaxed) != id {
                    return;
                }
                let image = match cover {
                    DiscoveryCover::Library(cover) => {
                        let Ok(path) = cached_cover(&provider, &cache, &cover, 96).await else {
                            continue;
                        };
                        tokio::task::spawn_blocking(move || decode_cover(path, 96)).await
                    }
                    DiscoveryCover::Remote(url) => {
                        let Ok((bytes, _)) = relay.fetch_image_bytes(&url).await else {
                            continue;
                        };
                        tokio::task::spawn_blocking(move || {
                            let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
                                .with_guessed_format()
                                .map_err(|error| error.to_string())?;
                            decode_image(reader, 96)
                        })
                        .await
                    }
                };
                let Ok(Ok(image)) = image else { continue };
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
            }
        });
    }
}

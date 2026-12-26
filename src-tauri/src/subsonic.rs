use crate::models::{
    Album, AlbumDetail, Artist, ArtistDetail, HomeData, LyricLine, LyricsPayload, Playlist,
    PlaylistDetail, SearchResults, Song, StarredData, StreamingQuality,
};
use md5::{Digest, Md5};
use rand::Rng;
use reqwest::Client;
use serde_json::Value;
use std::time::Duration;

const API_VERSION: &str = "1.16.1";
const CLIENT_NAME: &str = "Pulse";

#[derive(Clone)]
pub struct SubsonicAuth {
    pub server_url: String,
    pub username: String,
    pub password: String,
}

#[derive(Clone)]
pub struct SubsonicClient {
    http: Client,
    auth: SubsonicAuth,
    pub downloads: std::sync::Arc<crate::downloads::DownloadStore>,
    pub account: String,
}

impl SubsonicClient {
    pub fn new(server_url: String, username: String, password: String) -> Result<Self, String> {
        let http = Client::builder()
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(8))
            .user_agent("Pulse/0.1.0")
            .build()
            .map_err(|e| format!("Error inicializando cliente HTTP: {e}"))?;
        let account = hex::encode(sha2::Sha256::digest(format!("{}\0{}",server_url.trim_end_matches('/'),username)));
        let base = crate::config::config_dir()?;
        let scoped = base.join("accounts").join(&account);
        let previous = crate::config::load_config();
        let legacy = base.join("downloads");
        if previous.username.as_ref() == Some(&username) && previous.server_url.as_ref() == Some(&server_url)
            && legacy.join("index.json").is_file() && !scoped.join("downloads").exists() {
            std::fs::create_dir_all(&scoped).and_then(|_|std::fs::rename(&legacy,scoped.join("downloads")))
                .map_err(|e|format!("Error migrando descargas: {e}"))?;
        }
        Ok(Self {
            account,
            downloads: std::sync::Arc::new(crate::downloads::DownloadStore::new(scoped)),
            http,
            auth: SubsonicAuth {
                server_url: server_url.trim_end_matches('/').to_string(),
                username,
                password,
            },
        })
    }

    fn auth_params(&self) -> Vec<(String, String)> {
        let salt = generate_salt();
        let token = md5_hex(&format!("{}{}", self.auth.password, salt));
        vec![
            ("u".to_string(), self.auth.username.clone()),
            ("t".to_string(), token),
            ("s".to_string(), salt),
            ("v".to_string(), API_VERSION.to_string()),
            ("c".to_string(), CLIENT_NAME.to_string()),
            ("f".to_string(), "json".to_string()),
        ]
    }

    async fn get_json(&self, endpoint: &str, extra: &[(&str, &str)]) -> Result<Value, String> {
        self.request_json(endpoint, extra).await.map_err(|(_,message)| message)
    }

    // Only network failures may open an existing offline session.
    async fn request_json(&self, endpoint: &str, extra: &[(&str, &str)]) -> Result<Value, (bool, String)> {
        let url = format!("{}/rest/{}", self.auth.server_url, endpoint);
        let mut params = self.auth_params();
        for (k, v) in extra {
            params.push(((*k).to_string(), (*v).to_string()));
        }

        let resp = self
            .http
            .get(&url)
            .query(&params)
            .send()
            .await
            .map_err(|e| (e.is_connect() || e.is_timeout(), friendly_network_error(&e, &self.auth.server_url)))?;

        let status = resp.status();
        if !status.is_success() {
            return Err((false,format!("El servidor respondió HTTP {status}")));
        }

        let body: Value = resp
            .json()
            .await
            .map_err(|_| (false, "Respuesta inválida del servidor".to_owned()))?;

        let root = body
            .get("subsonic-response")
            .ok_or_else(|| (false,"Respuesta sin campo subsonic-response".to_string()))?;

        if root.get("status").and_then(|s| s.as_str()) != Some("ok") {
            let msg = root
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .unwrap_or("Error de autenticación o API en Navidrome");
            return Err((false,msg.to_string()));
        }

        Ok(root.clone())
    }

    pub async fn ping(&self) -> Result<String, String> {
        self.session_ping().await.map_err(|(_,msg)|msg)
    }

    pub async fn session_ping(&self) -> Result<String, (bool,String)> {
        let root = self.request_json("ping.view", &[]).await?;
        let ver = root
            .get("serverVersion")
            .or_else(|| root.get("version"))
            .and_then(|v| v.as_str())
            .unwrap_or("OpenSubsonic")
            .to_string();
        Ok(ver)
    }

    pub async fn get_home(&self) -> Result<HomeData, String> {
        let (recent_res, newest_res, frequent_res) = tokio::join!(
            self.get_album_list("recent", 12, 0),
            self.get_album_list("newest", 12, 0),
            self.get_album_list("frequent", 12, 0),
        );
        Ok(HomeData {
            recent: recent_res?,
            newest: newest_res.unwrap_or_default(),
            frequent: frequent_res.unwrap_or_default(),
        })
    }

    pub async fn get_album_list(
        &self,
        list_type: &str,
        size: u32,
        offset: u32,
    ) -> Result<Vec<Album>, String> {
        let size_s = size.to_string();
        let offset_s = offset.to_string();
        let root = self
            .get_json(
                "getAlbumList2.view",
                &[
                    ("type", list_type),
                    ("size", &size_s),
                    ("offset", &offset_s),
                ],
            )
            .await?;

        let albums = root
            .get("albumList2")
            .and_then(|l| l.get("album"))
            .and_then(|a| a.as_array())
            .map(|arr| arr.iter().filter_map(parse_album).collect())
            .unwrap_or_default();
        Ok(albums)
    }

    pub async fn get_song(&self, id: &str) -> Result<Song, String> {
        self.get_json("getSong.view", &[("id", id)]).await?.get("song")
            .and_then(parse_song).ok_or_else(|| "Canción no encontrada".into())
    }

    pub async fn get_album(&self, id: &str) -> Result<AlbumDetail, String> {
        let root = self.get_json("getAlbum.view", &[("id", id)]).await?;
        let album_val = root
            .get("album")
            .ok_or_else(|| "Álbum no encontrado".to_string())?;
        let album = parse_album(album_val).ok_or_else(|| "Datos de álbum inválidos".to_string())?;
        let songs = album_val
            .get("song")
            .and_then(|s| s.as_array())
            .map(|arr| arr.iter().filter_map(parse_song).collect())
            .unwrap_or_default();
        Ok(AlbumDetail { album, songs })
    }

    pub async fn get_artists(&self) -> Result<Vec<Artist>, String> {
        let root = self.get_json("getArtists.view", &[]).await?;
        let mut artists = Vec::new();
        if let Some(indexes) = root
            .get("artists")
            .and_then(|a| a.get("index"))
            .and_then(|i| i.as_array())
        {
            for idx in indexes {
                if let Some(arr) = idx.get("artist").and_then(|a| a.as_array()) {
                    for item in arr {
                        if let Some(artist) = parse_artist(item) {
                            artists.push(artist);
                        }
                    }
                }
            }
        }
        Ok(artists)
    }

    pub async fn get_artist(&self, id: &str) -> Result<ArtistDetail, String> {
        let root = self.get_json("getArtist.view", &[("id", id)]).await?;
        let artist_val = root
            .get("artist")
            .ok_or_else(|| "Artista no encontrado".to_string())?;
        let artist =
            parse_artist(artist_val).ok_or_else(|| "Datos de artista inválidos".to_string())?;
        let mut albums: Vec<Album> = artist_val
            .get("album")
            .and_then(|a| a.as_array())
            .map(|arr| arr.iter().filter_map(parse_album).collect())
            .unwrap_or_default();
        // Sort discography newest year first
        albums.sort_by(|a, b| b.year.unwrap_or(0).cmp(&a.year.unwrap_or(0)));
        Ok(ArtistDetail { artist, albums })
    }

    pub async fn get_playlists(&self) -> Result<Vec<Playlist>, String> {
        let root = self.get_json("getPlaylists.view", &[]).await?;
        let playlists = root
            .get("playlists")
            .and_then(|p| p.get("playlist"))
            .and_then(|a| a.as_array())
            .map(|arr| arr.iter().filter_map(parse_playlist).collect())
            .unwrap_or_default();
        Ok(playlists)
    }

    pub async fn get_playlist(&self, id: &str) -> Result<PlaylistDetail, String> {
        let root = self.get_json("getPlaylist.view", &[("id", id)]).await?;
        let pl_val = root
            .get("playlist")
            .ok_or_else(|| "Playlist no encontrada".to_string())?;
        let playlist =
            parse_playlist(pl_val).ok_or_else(|| "Datos de playlist inválidos".to_string())?;
        let songs = pl_val
            .get("entry")
            .and_then(|e| e.as_array())
            .map(|arr| arr.iter().filter_map(parse_song).collect())
            .unwrap_or_default();
        Ok(PlaylistDetail { playlist, songs })
    }

    pub async fn add_songs_to_playlist(
        &self,
        playlist_id: &str,
        song_ids: &[String],
    ) -> Result<(), String> {
        let mut params: Vec<(&str, &str)> = vec![("playlistId", playlist_id)];
        for id in song_ids {
            params.push(("songIdToAdd", id.as_str()));
        }
        let _ = self.get_json("updatePlaylist.view", &params).await?;
        Ok(())
    }

    pub async fn create_playlist(
        &self,
        name: &str,
        song_ids: &[String],
    ) -> Result<Playlist, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("El nombre de la playlist no puede estar vacío".to_string());
        }
        let mut params: Vec<(&str, &str)> = vec![("name", trimmed)];
        for id in song_ids {
            params.push(("songId", id.as_str()));
        }
        let root = self.get_json("createPlaylist.view", &params).await?;
        root.get("playlist")
            .and_then(parse_playlist)
            .ok_or_else(|| "Playlist creada pero respuesta inválida del servidor".to_string())
    }

    pub async fn get_starred(&self) -> Result<StarredData, String> {
        let root = self.get_json("getStarred2.view", &[]).await?;
        let starred = root.get("starred2");
        let songs = starred
            .and_then(|s| s.get("song"))
            .and_then(|a| a.as_array())
            .map(|arr| arr.iter().filter_map(parse_song).collect())
            .unwrap_or_default();
        let albums = starred
            .and_then(|s| s.get("album"))
            .and_then(|a| a.as_array())
            .map(|arr| arr.iter().filter_map(parse_album).collect())
            .unwrap_or_default();
        let artists = starred
            .and_then(|s| s.get("artist"))
            .and_then(|a| a.as_array())
            .map(|arr| arr.iter().filter_map(parse_artist).collect())
            .unwrap_or_default();
        Ok(StarredData {
            songs,
            albums,
            artists,
        })
    }

    pub async fn set_star(&self, id: &str, kind: &str, starred: bool) -> Result<(), String> {
        let endpoint = if starred { "star.view" } else { "unstar.view" };
        let param_name = match kind {
            "album" => "albumId",
            "artist" => "artistId",
            _ => "id",
        };
        let _ = self.get_json(endpoint, &[(param_name, id)]).await?;
        Ok(())
    }

    pub async fn track_page(&self, offset: usize, query: &str) -> Result<Vec<Song>, String> {
        let root = self.get_json("search3.view", &[
            ("query", query), ("songCount", "60"), ("songOffset", &offset.to_string()),
            ("albumCount", "0"), ("artistCount", "0"),
        ]).await?;
        Ok(root["searchResult3"]["song"].as_array().into_iter().flatten().filter_map(parse_song).collect())
    }

    pub async fn search(&self, query: &str) -> Result<SearchResults, String> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(SearchResults {
                songs: Vec::new(),
                albums: Vec::new(),
                artists: Vec::new(),
            });
        }
        let root = self
            .get_json(
                "search3.view",
                &[
                    ("query", q),
                    ("songCount", "15"),
                    ("albumCount", "8"),
                    ("artistCount", "6"),
                ],
            )
            .await?;
        let sr = root.get("searchResult3");
        let songs = sr
            .and_then(|s| s.get("song"))
            .and_then(|a| a.as_array())
            .map(|arr| arr.iter().filter_map(parse_song).collect())
            .unwrap_or_default();
        let albums = sr
            .and_then(|s| s.get("album"))
            .and_then(|a| a.as_array())
            .map(|arr| arr.iter().filter_map(parse_album).collect())
            .unwrap_or_default();
        let artists = sr
            .and_then(|s| s.get("artist"))
            .and_then(|a| a.as_array())
            .map(|arr| arr.iter().filter_map(parse_artist).collect())
            .unwrap_or_default();
        Ok(SearchResults {
            songs,
            albums,
            artists,
        })
    }

    pub async fn scrobble(&self, song_id: &str, submission: bool) -> Result<(), String> {
        let sub = if submission { "true" } else { "false" };
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis().to_string())
            .unwrap_or_default();
        if now_ms.is_empty() {
            let _ = self
                .get_json("scrobble.view", &[("id", song_id), ("submission", sub)])
                .await?;
        } else {
            let _ = self
                .get_json(
                    "scrobble.view",
                    &[("id", song_id), ("submission", sub), ("time", &now_ms)],
                )
                .await?;
        }
        Ok(())
    }

    pub async fn fetch_cover_art(&self, cover_id: &str, size: u32) -> Result<(Vec<u8>, String), String> {
        let url = format!("{}/rest/getCoverArt.view", self.auth.server_url);
        let mut params = self.auth_params();
        params.push(("id".to_string(), cover_id.to_string()));
        params.push(("size".to_string(), size.to_string()));

        let resp = self
            .http
            .get(&url)
            .query(&params)
            .send()
            .await
            .map_err(|e| friendly_network_error(&e, &self.auth.server_url))?;

        if !resp.status().is_success() {
            return Err(format!("No se pudo obtener portada (HTTP {})", resp.status()));
        }

        let mime = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("image/jpeg")
            .split(';')
            .next()
            .unwrap_or("image/jpeg")
            .to_string();

        if mime.contains("json") || mime.contains("xml") {
            return Err("El servidor no devolvió una imagen de portada".to_string());
        }

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Error descargando portada: {e}"))?;
        Ok((bytes.to_vec(), mime))
    }

    pub async fn fetch_audio_bytes(
        &self,
        song_id: &str,
        quality: &StreamingQuality,
    ) -> Result<Vec<u8>, String> {
        self.fetch_with_progress(song_id, quality, |_,_| {}).await
    }

    pub async fn open_audio(&self, song_id: &str, quality: &StreamingQuality) -> Result<reqwest::Response, String> {
        let url = format!("{}/rest/stream.view", self.auth.server_url);
        let mut params = self.auth_params();
        params.push(("id".to_string(), song_id.to_string()));
        if let Some((format, max_bit_rate)) = quality.as_subsonic_params() {
            params.push(("format".to_string(), format.to_string()));
            params.push(("maxBitRate".to_string(), max_bit_rate.to_string()));
        }

        let stream_client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(180))
            .user_agent("Pulse/0.1.0")
            .build()
            .map_err(|e| format!("Error creando cliente de streaming: {e}"))?;

        let resp = stream_client
            .get(&url)
            .query(&params)
            .send()
            .await
            .map_err(|e| friendly_network_error(&e, &self.auth.server_url))?;

        if !resp.status().is_success() {
            return Err(format!("Error al streamear audio (HTTP {})", resp.status()));
        }

        Ok(resp)
    }

    pub async fn fetch_with_progress(&self, song_id: &str, quality: &StreamingQuality,
        progress: impl Fn(usize, Option<u64>)) -> Result<Vec<u8>, String> {
        let mut resp = self.open_audio(song_id, quality).await?;
        let total = resp.content_length();
        let mut bytes = Vec::new();
        let mut last = std::time::Instant::now();
        while let Some(chunk) = resp.chunk().await.map_err(|_| "Stream interrumpido")? {
            bytes.extend_from_slice(&chunk);
            if last.elapsed().as_millis() >= 250 {
                progress(bytes.len(), total);
                last = std::time::Instant::now();
            }
        }
        progress(bytes.len(), total);
        if bytes.is_empty() {
            return Err("El stream de audio llegó vacío".to_string());
        }
        Ok(bytes)
    }

    pub async fn get_lyrics_by_song_id(&self, song_id: &str) -> Result<Option<LyricsPayload>, String> {
        let root = match self
            .get_json("getLyricsBySongId.view", &[("id", song_id)])
            .await
        {
            Ok(v) => v,
            Err(_) => return Ok(None),
        };

        let structured = root
            .get("lyricsList")
            .and_then(|l| l.get("structuredLyrics"))
            .and_then(|s| s.as_array());

        if let Some(list) = structured {
            // Prefer synced lyrics first
            let synced_entry = list
                .iter()
                .find(|entry| entry.get("synced").and_then(|b| b.as_bool()).unwrap_or(false))
                .or_else(|| list.first());

            if let Some(entry) = synced_entry {
                let is_synced = entry.get("synced").and_then(|b| b.as_bool()).unwrap_or(false);
                if let Some(lines_arr) = entry.get("line").and_then(|l| l.as_array()) {
                    if is_synced {
                        let lines: Vec<LyricLine> = lines_arr
                            .iter()
                            .filter_map(|line| {
                                let text = line.get("value").and_then(|v| v.as_str())?.to_string();
                                let time_ms = line.get("start").and_then(|t| t.as_u64()).unwrap_or(0);
                                Some(LyricLine { time_ms, text })
                            })
                            .collect();
                        if !lines.is_empty() {
                            return Ok(Some(LyricsPayload {
                                source: "navidrome".to_string(),
                                synced: true,
                                lines,
                                plain: None,
                            }));
                        }
                    } else {
                        let plain = lines_arr
                            .iter()
                            .filter_map(|l| l.get("value").and_then(|v| v.as_str()))
                            .collect::<Vec<_>>()
                            .join("\n");
                        if !plain.trim().is_empty() {
                            return Ok(Some(LyricsPayload {
                                source: "navidrome".to_string(),
                                synced: false,
                                lines: Vec::new(),
                                plain: Some(plain),
                            }));
                        }
                    }
                }
            }
        }

        Ok(None)
    }

    pub async fn fetch_lrclib_lyrics(
        &self,
        artist: &str,
        title: &str,
        album: &str,
        duration_secs: u32,
    ) -> Result<Option<LyricsPayload>, String> {
        let dur = duration_secs.to_string();
        let resp = self
            .http
            .get("https://lrclib.net/api/get")
            .query(&[
                ("artist_name", artist),
                ("track_name", title),
                ("album_name", album),
                ("duration", &dur),
            ])
            .send()
            .await
            .map_err(|e| format!("Error consultando lrclib.net: {e}"))?;

        if resp.status().as_u16() == 404 {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Ok(None);
        }

        let json: Value = resp
            .json()
            .await
            .map_err(|e| format!("Respuesta inválida de lrclib.net: {e}"))?;

        if let Some(synced) = json.get("syncedLyrics").and_then(|v| v.as_str()) {
            let lines = parse_lrc(synced);
            if !lines.is_empty() {
                return Ok(Some(LyricsPayload {
                    source: "lrclib".to_string(),
                    synced: true,
                    lines,
                    plain: None,
                }));
            }
        }

        if let Some(plain) = json.get("plainLyrics").and_then(|v| v.as_str()) {
            if !plain.trim().is_empty() {
                return Ok(Some(LyricsPayload {
                    source: "lrclib".to_string(),
                    synced: false,
                    lines: Vec::new(),
                    plain: Some(plain.to_string()),
                }));
            }
        }

        Ok(None)
    }
}

pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for raw in lrc.lines() {
        let trimmed = raw.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        let Some(end_bracket) = trimmed.find(']') else {
            continue;
        };
        let tag = &trimmed[1..end_bracket];
        let text = trimmed[end_bracket + 1..].trim().to_string();
        if let Some(time_ms) = parse_lrc_timestamp(tag) {
            lines.push(LyricLine { time_ms, text });
        }
    }
    lines.sort_by_key(|l| l.time_ms);
    lines
}

fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    let (mins_s, rest) = tag.split_once(':')?;
    let mins: u64 = mins_s.trim().parse().ok()?;
    let secs: f64 = rest.trim().parse().ok()?;
    if secs < 0.0 || secs >= 600.0 {
        return None;
    }
    Some(mins * 60_000 + (secs * 1000.0).round() as u64)
}

fn generate_salt() -> String {
    const CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::thread_rng();
    (0..12)
        .map(|_| {
            let idx = rng.gen_range(0..CHARSET.len());
            CHARSET[idx] as char
        })
        .collect()
}

fn md5_hex(input: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

fn friendly_network_error(err: &reqwest::Error, server_url: &str) -> String {
    if err.is_timeout() {
        format!("Tiempo de espera agotado conectando a {server_url}. Verifica Tailscale o la red.")
    } else if err.is_connect() {
        format!("No se pudo conectar a {server_url}. Verifica que Navidrome esté encendido y accesible.")
    } else {
        "Error de red al contactar con el servidor".into()
    }
}

fn parse_song(v: &Value) -> Option<Song> {
    let id = v.get("id")?.as_str()?.to_string();
    let title = v
        .get("title")
        .and_then(|s| s.as_str())
        .unwrap_or("Sin título")
        .to_string();
    Some(Song {
        id,
        title,
        artist: v
            .get("artist")
            .and_then(|s| s.as_str())
            .unwrap_or("Artista desconocido")
            .to_string(),
        artist_id: v.get("artistId").and_then(|s| s.as_str()).map(String::from),
        album: v
            .get("album")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string(),
        album_id: v.get("albumId").and_then(|s| s.as_str()).map(String::from),
        cover_art: v.get("coverArt").and_then(|s| s.as_str()).map(String::from),
        duration: v.get("duration").and_then(|n| n.as_u64()).unwrap_or(0) as u32,
        track: v.get("track").and_then(|n| n.as_u64()).map(|n| n as u32),
        disc_number: v
            .get("discNumber")
            .and_then(|n| n.as_u64())
            .map(|n| n as u32),
        year: v.get("year").and_then(|n| n.as_u64()).map(|n| n as u32),
        suffix: v.get("suffix").and_then(|s| s.as_str()).map(String::from),
        bit_rate: v.get("bitRate").and_then(|n| n.as_u64()).map(|n| n as u32),
        sampling_rate: v
            .get("samplingRate")
            .and_then(|n| n.as_u64())
            .map(|n| n as u32),
        bit_depth: v.get("bitDepth").and_then(|n| n.as_u64()).map(|n| n as u32),
        genre: v.get("genre").and_then(|s| s.as_str()).map(String::from),
        starred: v.get("starred").is_some(),
    })
}

fn parse_album(v: &Value) -> Option<Album> {
    let id = v.get("id")?.as_str()?.to_string();
    let name = v
        .get("name")
        .or_else(|| v.get("title"))
        .and_then(|s| s.as_str())
        .unwrap_or("Álbum sin nombre")
        .to_string();
    Some(Album {
        id,
        name,
        artist: v
            .get("artist")
            .and_then(|s| s.as_str())
            .unwrap_or("Artista desconocido")
            .to_string(),
        artist_id: v.get("artistId").and_then(|s| s.as_str()).map(String::from),
        cover_art: v.get("coverArt").and_then(|s| s.as_str()).map(String::from),
        year: v.get("year").and_then(|n| n.as_u64()).map(|n| n as u32),
        song_count: v.get("songCount").and_then(|n| n.as_u64()).unwrap_or(0) as u32,
        duration: v.get("duration").and_then(|n| n.as_u64()).unwrap_or(0) as u32,
        genre: v.get("genre").and_then(|s| s.as_str()).map(String::from),
        starred: v.get("starred").is_some(),
    })
}

fn parse_artist(v: &Value) -> Option<Artist> {
    let id = v.get("id")?.as_str()?.to_string();
    let name = v
        .get("name")
        .and_then(|s| s.as_str())
        .unwrap_or("Artista desconocido")
        .to_string();
    Some(Artist {
        id,
        name,
        cover_art: v.get("coverArt").and_then(|s| s.as_str()).map(String::from),
        album_count: v.get("albumCount").and_then(|n| n.as_u64()).unwrap_or(0) as u32,
        starred: v.get("starred").is_some(),
    })
}

fn parse_playlist(v: &Value) -> Option<Playlist> {
    let id = v.get("id")?.as_str()?.to_string();
    let name = v
        .get("name")
        .and_then(|s| s.as_str())
        .unwrap_or("Playlist")
        .to_string();
    Some(Playlist {
        id,
        name,
        comment: v.get("comment").and_then(|s| s.as_str()).map(String::from),
        song_count: v.get("songCount").and_then(|n| n.as_u64()).unwrap_or(0) as u32,
        duration: v.get("duration").and_then(|n| n.as_u64()).unwrap_or(0) as u32,
        cover_art: v.get("coverArt").and_then(|s| s.as_str()).map(String::from),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_lrc() {
        let sample = "[ti:Test]\n[00:12.34]First line\n[01:05.50]Second line\n[02:00.00]Third\n";
        let lines = parse_lrc(sample);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].time_ms, 12340);
        assert_eq!(lines[0].text, "First line");
        assert_eq!(lines[1].time_ms, 65500);
        assert_eq!(lines[2].time_ms, 120000);
    }

    #[test]
    fn test_md5_hex() {
        assert_eq!(md5_hex("sesamec19b2d"), "26719a1196d2a940705a59634eb18eab");
    }
}

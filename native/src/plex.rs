use crate::audio::{PlaybackProvider, ProviderResult};
use crate::models::{Album, Song, StreamingQuality};
use reqwest::{Client, RequestBuilder};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone)]
pub struct Plex {
    url: String,
    http: Client,
    token: reqwest::header::HeaderValue,
    account: String,
    section: String,
    downloads: Arc<crate::downloads::DownloadStore>,
}

impl Plex {
    pub async fn connect(url: &str, user: &str, token: &str) -> Result<Self, String> {
        let account = hex::encode(Sha256::digest(format!("plex\0{url}\0{user}")));
        let scoped = crate::config::config_dir()?.join("accounts").join(&account);
        let mut plex = Self {
            url: url.to_owned(),
            http: Client::builder()
                .connect_timeout(Duration::from_secs(8))
                .read_timeout(Duration::from_secs(20))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|e| e.to_string())?,
            token: token
                .parse::<reqwest::header::HeaderValue>()
                .map_err(|_| "Token de Plex inválido")?,
            account,
            downloads: Arc::new(crate::downloads::DownloadStore::new(scoped)),
            section: String::new(),
        };
        plex.token.set_sensitive(true);
        let sections = plex.json("/library/sections").await?;
        plex.section = items(&sections, "Directory")
            .iter()
            .find(|item| item["type"] == "artist")
            .and_then(|item| item["key"].as_str())
            .filter(|id| id.bytes().all(|b| b.is_ascii_digit()))
            .ok_or_else(|| "Plex no tiene una biblioteca de música accesible".to_owned())?
            .to_owned();
        Ok(plex)
    }

    fn request(&self, path: &str) -> Result<RequestBuilder, String> {
        if !path.starts_with('/') || path.starts_with("//") {
            return Err("Ruta de Plex inválida".into());
        }
        Ok(self
            .http
            .get(format!("{}{path}", self.url))
            .header("X-Plex-Token", self.token.clone())
            .header("X-Plex-Product", "Pulse Native")
            .header("X-Plex-Platform", "Desktop")
            .header("X-Plex-Device-Name", "Pulse Native")
            .header("X-Plex-Provides", "player")
            .header("X-Plex-Client-Identifier", &self.account)
            .header("Accept", "application/json"))
    }

    async fn send(request: RequestBuilder) -> Result<reqwest::Response, String> {
        let response = request
            .send()
            .await
            .map_err(|_| "No se pudo conectar con Plex".to_owned())?;
        if !response.status().is_success() {
            return Err(format!(
                "Plex respondió HTTP {}",
                response.status().as_u16()
            ));
        }
        Ok(response)
    }

    async fn json(&self, path: &str) -> Result<Value, String> {
        Self::send(self.request(path)?)
            .await?
            .json()
            .await
            .map_err(|_| "Respuesta JSON de Plex inválida".into())
    }

    pub async fn albums(&self, offset: usize, count: usize) -> Result<Vec<Album>, String> {
        self.album_page(offset, count, "").await
    }

    pub async fn recently_added(&self, count: usize) -> Result<Vec<Album>, String> {
        self.album_page(0, count, "&sort=addedAt:desc").await
    }

    async fn album_page(
        &self,
        offset: usize,
        count: usize,
        sort: &str,
    ) -> Result<Vec<Album>, String> {
        let path = format!("/library/sections/{}/all?type=9{sort}", self.section);
        let response: Value = Self::send(self.request(&path)?.query(&[
            ("X-Plex-Container-Start", offset),
            ("X-Plex-Container-Size", count),
        ]))
        .await?
        .json()
        .await
        .map_err(|_| "Respuesta de álbumes de Plex inválida")?;
        Ok(items(&response, "Metadata")
            .iter()
            .filter_map(parse_album)
            .collect())
    }

    pub async fn artists(&self) -> Result<Vec<crate::models::Artist>, String> {
        let response = self
            .json(&format!("/library/sections/{}/all?type=8", self.section))
            .await?;
        Ok(items(&response, "Metadata")
            .iter()
            .filter_map(parse_artist)
            .collect())
    }

    pub async fn artist_album_count(&self, id: &str) -> Result<u32, String> {
        let path = format!("/library/metadata/{}/children", numeric_id(id)?);
        let data: Value = Self::send(self.request(&path)?.timeout(Duration::from_secs(4)).query(
            &[
                ("X-Plex-Container-Start", "0"),
                ("X-Plex-Container-Size", "1"),
            ],
        ))
        .await?
        .json()
        .await
        .map_err(|_| "Respuesta de artista inválida")?;
        if let Some(count) = number(&data["MediaContainer"], "totalSize") {
            return Ok(count);
        }
        if number(&data["MediaContainer"], "size") == Some(0) {
            return Ok(0);
        }
        Ok(self.artist_albums(id).await?.len() as u32)
    }

    pub async fn artist_albums(&self, id: &str) -> Result<Vec<Album>, String> {
        let response = self
            .json(&format!("/library/metadata/{}/children", numeric_id(id)?))
            .await?;
        Ok(items(&response, "Metadata")
            .iter()
            .filter_map(|value| {
                Some(Album {
                    id: field(value, "ratingKey")?,
                    name: field(value, "title")?,
                    artist: field(value, "parentTitle").unwrap_or_default(),
                    artist_id: field(value, "parentRatingKey"),
                    cover_art: field(value, "thumb"),
                    song_count: number(value, "leafCount").unwrap_or(0),
                    duration: 0,
                    year: number(value, "year"),
                    genre: None,
                    starred: rating(value),
                })
            })
            .collect())
    }

    pub async fn tracks(&self, album: &str) -> Result<Vec<Song>, String> {
        let response = self
            .json(&format!(
                "/library/metadata/{}/children",
                numeric_id(album)?
            ))
            .await?;
        Ok(items(&response, "Metadata")
            .iter()
            .filter_map(song)
            .collect())
    }

    pub async fn search(&self, query: &str) -> Result<Vec<Song>, String> {
        let path = format!("/library/sections/{}/all?type=10", self.section);
        let response: Value = Self::send(
            self.request(&path)?
                .query(&[("title", query), ("X-Plex-Container-Size", "50")]),
        )
        .await?
        .json()
        .await
        .map_err(|_| "Respuesta de búsqueda de Plex inválida")?;
        Ok(items(&response, "Metadata")
            .iter()
            .filter_map(song)
            .collect())
    }

    pub async fn library_search(
        &self,
        query: &str,
    ) -> Result<crate::models::SearchResults, String> {
        let hubs = Self::send(
            self.request("/hubs/search")?
                .timeout(Duration::from_secs(5))
                .query(&[
                    ("query", query),
                    ("sectionId", self.section.as_str()),
                    ("limit", "15"),
                ]),
        )
        .await;
        let hubs = match hubs {
            Ok(response) => response.json::<Value>().await.ok(),
            Err(_) => None,
        };
        let mut results =
            hubs.as_ref()
                .map(parse_music_hubs)
                .unwrap_or(crate::models::SearchResults {
                    artists: Vec::new(),
                    albums: Vec::new(),
                    songs: Vec::new(),
                });
        if results.artists.is_empty() && results.albums.is_empty() && results.songs.is_empty() {
            let (artists, albums, songs) = tokio::join!(
                self.search_type(8, "title", query),
                self.search_type(9, "title", query),
                self.search_type(10, "title", query),
            );
            if hubs.is_none() && artists.is_err() && albums.is_err() && songs.is_err() {
                return Err("No se pudo buscar en la biblioteca de Plex".into());
            }
            if let Ok(rows) = artists {
                results.artists = items(&rows, "Metadata")
                    .iter()
                    .filter_map(parse_artist)
                    .take(6)
                    .collect();
            }
            if let Ok(rows) = albums {
                results.albums = items(&rows, "Metadata")
                    .iter()
                    .filter_map(parse_album)
                    .take(8)
                    .collect();
            }
            if let Ok(rows) = songs {
                results.songs = items(&rows, "Metadata")
                    .iter()
                    .filter_map(song)
                    .take(15)
                    .collect();
            }
        }
        let crate::models::SearchResults {
            artists,
            mut albums,
            mut songs,
        } = results;
        if let Some(artist) = artists
            .first()
            .filter(|_| albums.is_empty() || songs.is_empty())
        {
            let (artist_albums, artist_tracks) = tokio::join!(
                self.artist_albums(&artist.id),
                self.search_type(10, "artist.id", &artist.id)
            );
            for album in artist_albums.unwrap_or_default().into_iter().take(8) {
                if albums.len() < 8 && !albums.iter().any(|entry| entry.id == album.id) {
                    albums.push(album);
                }
            }
            if let Ok(tracks) = artist_tracks {
                for track in items(&tracks, "Metadata").iter().filter_map(song) {
                    if songs.len() < 15 && !songs.iter().any(|entry| entry.id == track.id) {
                        songs.push(track);
                    }
                }
            }
        }
        Ok(crate::models::SearchResults {
            songs,
            albums,
            artists,
        })
    }

    async fn search_type(&self, kind: u32, field: &str, query: &str) -> Result<Value, String> {
        let path = format!("/library/sections/{}/all?type={kind}", self.section);
        Self::send(
            self.request(&path)?
                .timeout(Duration::from_secs(8))
                .query(&[
                    (field, query),
                    ("X-Plex-Container-Start", "0"),
                    ("X-Plex-Container-Size", "20"),
                ]),
        )
        .await?
        .json()
        .await
        .map_err(|_| "Respuesta de búsqueda de Plex inválida".into())
    }

    pub async fn track_page(
        &self,
        offset: usize,
        sort: &str,
        query: &str,
    ) -> Result<Vec<Song>, String> {
        let path = format!("/library/sections/{}/all?type=10", self.section);
        let json = Self::send(self.request(&path)?.query(&[
            ("sort", sort),
            ("title", query),
            ("X-Plex-Container-Start", &offset.to_string()),
            ("X-Plex-Container-Size", "60"),
        ]))
        .await?
        .json()
        .await
        .map_err(|_| "Respuesta de pistas de Plex inválida")?;
        Ok(items(&json, "Metadata").iter().filter_map(song).collect())
    }

    pub async fn timeline(
        &self,
        id: &str,
        state: &str,
        position: f64,
        duration: f64,
    ) -> Result<(), String> {
        let id = numeric_id(id)?;
        let path = format!("/library/metadata/{id}");
        Self::send(
            self.request("/:/timeline")?
                .header("X-Plex-Session-Identifier", &self.account)
                .timeout(Duration::from_secs(4))
                .query(&[
                    ("ratingKey", id),
                    ("key", &path),
                    ("state", state),
                    ("time", &((position * 1000.0) as u64).to_string()),
                    ("duration", &((duration * 1000.0) as u64).to_string()),
                ]),
        )
        .await
        .map(|_| ())
    }

    pub async fn lyrics(&self, id: &str) -> Result<Option<crate::models::LyricsPayload>, String> {
        let data = self
            .json(&format!(
                "/library/metadata/{}?includeLyrics=1",
                numeric_id(id)?
            ))
            .await?;
        let Some(stream) = items(&data, "Metadata")
            .iter()
            .flat_map(|track| track["Media"].as_array().into_iter().flatten())
            .flat_map(|media| media["Part"].as_array().into_iter().flatten())
            .flat_map(|part| part["Stream"].as_array().into_iter().flatten())
            .filter(|stream| stream["streamType"].as_u64() == Some(4))
            .filter_map(|stream| stream["key"].as_str())
            .find(|key| key.starts_with("/library/streams/"))
        else {
            return Ok(None);
        };
        let mut response = Self::send(self.request(stream)?).await?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| "Letras incompletas en Plex")?
        {
            if bytes.len() + chunk.len() > 512 * 1024 {
                return Err("El archivo de letras es demasiado grande".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        let text = String::from_utf8(bytes).map_err(|_| "Las letras de Plex no están en UTF-8")?;
        Ok(parse_plex_lyrics(&text))
    }

    pub async fn playlists(&self) -> Result<Vec<crate::models::Playlist>, String> {
        let response = self.json("/playlists?playlistType=audio").await?;
        Ok(items(&response, "Metadata")
            .iter()
            .filter_map(|value| {
                Some(crate::models::Playlist {
                    id: field(value, "ratingKey")?,
                    name: field(value, "title")?,
                    comment: field(value, "summary"),
                    song_count: number(value, "leafCount").unwrap_or(0),
                    duration: number(value, "duration").unwrap_or(0) / 1000,
                    cover_art: field(value, "composite"),
                })
            })
            .collect())
    }

    pub async fn playlist(&self, id: &str) -> Result<Vec<Song>, String> {
        let response = self
            .json(&format!("/playlists/{}/items", numeric_id(id)?))
            .await?;
        Ok(items(&response, "Metadata")
            .iter()
            .filter_map(song)
            .collect())
    }

    pub async fn favorites(&self) -> Result<Vec<Song>, String> {
        let path = format!("/library/sections/{}/all?type=10", self.section);
        let response: Value = Self::send(
            self.request(&path)?
                .query(&[("userRating>=", "10"), ("X-Plex-Container-Size", "200")]),
        )
        .await?
        .json()
        .await
        .map_err(|_| "Respuesta de favoritos de Plex inválida")?;
        Ok(items(&response, "Metadata")
            .iter()
            .filter(|value| rating(value))
            .filter_map(song)
            .collect())
    }

    pub async fn similar(&self, id: &str) -> Result<Vec<Song>, String> {
        let response = self
            .json(&format!(
                "/library/metadata/{}/nearest?limit=30",
                numeric_id(id)?
            ))
            .await?;
        Ok(items(&response, "Metadata")
            .iter()
            .filter_map(song)
            .collect())
    }

    pub async fn rate_track(&self, id: &str, favorite: bool) -> Result<(), String> {
        let request = self.request("/:/rate")?.query(&[
            ("key", numeric_id(id)?),
            ("identifier", "com.plexapp.plugins.library"),
            ("rating", if favorite { "10" } else { "-1" }),
        ]);
        Self::send(request).await.map(|_| ())
    }
}

impl PlaybackProvider for Plex {
    fn account(&self) -> &str {
        &self.account
    }
    fn downloads(&self) -> Option<Arc<crate::downloads::DownloadStore>> {
        Some(self.downloads.clone())
    }
    fn open_audio<'a>(
        &'a self,
        id: &'a str,
        _quality: &'a StreamingQuality,
    ) -> ProviderResult<'a, reqwest::Response> {
        Box::pin(async move {
            let response = self
                .json(&format!("/library/metadata/{}", numeric_id(id)?))
                .await?;
            let track = items(&response, "Metadata")
                .first()
                .ok_or("Pista de Plex no encontrada")?;
            let key = track["Media"][0]["Part"][0]["key"]
                .as_str()
                .filter(|key| key.starts_with("/library/parts/"))
                .ok_or("Plex no ofreció un archivo original")?;
            let audio = Self::send(self.request(key)?).await?;
            if audio.status() == reqwest::StatusCode::PARTIAL_CONTENT {
                return Err("Plex devolvió solo una parte de la pista".into());
            }
            Ok(audio)
        })
    }
    fn scrobble<'a>(&'a self, id: &'a str, submission: bool) -> ProviderResult<'a, ()> {
        Box::pin(async move {
            if !submission {
                return Ok(());
            }
            Self::send(self.request("/:/scrobble")?.query(&[
                ("key", numeric_id(id)?),
                ("identifier", "com.plexapp.plugins.library"),
            ]))
            .await
            .map(|_| ())
        })
    }
    fn fetch_cover_art<'a>(
        &'a self,
        id: &'a str,
        size: u32,
    ) -> ProviderResult<'a, (Vec<u8>, String)> {
        Box::pin(async move {
            let size = size.to_string();
            let transcode = self
                .request("/photo/:/transcode")?
                .timeout(Duration::from_secs(4))
                .query(&[("url", id), ("width", &size), ("height", &size)]);
            match plex_image(transcode).await {
                Ok(image) => Ok(image),
                Err(_) if id.starts_with("/library/metadata/") => {
                    plex_image(self.request(id)?.timeout(Duration::from_secs(4))).await
                }
                Err(error) => Err(error),
            }
        })
    }
}

async fn plex_image(request: RequestBuilder) -> Result<(Vec<u8>, String), String> {
    const LIMIT: usize = 5 * 1024 * 1024;
    let mut response = Plex::send(request).await?;
    let mime = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .filter(|value| value.starts_with("image/"))
        .ok_or("Plex no devolvió una imagen")?
        .to_owned();
    if response
        .content_length()
        .is_some_and(|length| length > LIMIT as u64)
    {
        return Err("Carátula de Plex demasiado grande".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Portada de Plex incompleta")?
    {
        if bytes.len() + chunk.len() > LIMIT {
            return Err("Carátula de Plex demasiado grande".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok((bytes, mime))
}

fn parse_music_hubs(response: &Value) -> crate::models::SearchResults {
    let hubs = items(response, "Hub");
    let entries = |kind| {
        hubs.iter()
            .filter(move |hub| hub["type"].as_str() == Some(kind))
            .flat_map(|hub| hub["Metadata"].as_array().into_iter().flatten())
    };
    crate::models::SearchResults {
        artists: entries("artist").filter_map(parse_artist).take(6).collect(),
        albums: entries("album").filter_map(parse_album).take(8).collect(),
        songs: entries("track").filter_map(song).take(15).collect(),
    }
}

pub(crate) fn parse_plex_lyrics(text: &str) -> Option<crate::models::LyricsPayload> {
    use crate::models::{LyricLine, LyricsPayload};
    let text = text.trim().trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return None;
    }
    if text.starts_with('{') || text.starts_with("[{") {
        let json: Value = serde_json::from_str(text).ok()?;
        let lyrics = items(&json, "Lyrics");
        // Prefer timed lyrics when Plex supplies several streams.
        for entry in lyrics
            .iter()
            .filter(|v| v["timed"].as_bool() == Some(true))
            .chain(lyrics.iter().filter(|v| v["timed"].as_bool() != Some(true)))
        {
            let mut lines = Vec::new();
            let mut plain = Vec::new();
            let timed = entry["timed"].as_bool() == Some(true);
            for line in entry["Line"].as_array().into_iter().flatten() {
                let spans = line["Span"].as_array().into_iter().flatten();
                let text = spans
                    .clone()
                    .filter_map(|span| span["text"].as_str())
                    .collect::<String>();
                let text = if text.is_empty() {
                    line["text"].as_str().unwrap_or("")
                } else {
                    &text
                };
                if text.trim().is_empty() {
                    continue;
                }
                plain.push(text.to_owned());
                let offset = number(line, "startOffset")
                    .or_else(|| spans.filter_map(|span| number(span, "startOffset")).next());
                if let Some(offset) = offset.filter(|_| timed) {
                    lines.push(LyricLine {
                        time_ms: u64::from(offset),
                        text: text.to_owned(),
                    });
                }
            }
            if !plain.is_empty() {
                let synced = timed && lines.len() == plain.len();
                return Some(LyricsPayload {
                    source: "plex".into(),
                    synced,
                    plain: (!synced).then(|| plain.join("\n")),
                    lines: if synced { lines } else { Vec::new() },
                });
            }
        }
        return None;
    }
    if text.starts_with('<') {
        return None;
    }
    let lines = crate::subsonic::parse_lrc(text);
    Some(LyricsPayload {
        source: "plex".into(),
        synced: !lines.is_empty(),
        plain: lines.is_empty().then(|| text.to_owned()),
        lines,
    })
}

fn numeric_id(id: &str) -> Result<&str, String> {
    if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
        Ok(id)
    } else {
        Err("Identificador de Plex inválido".into())
    }
}

fn items<'a>(response: &'a Value, key: &str) -> &'a [Value] {
    response["MediaContainer"][key]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn field(value: &Value, key: &str) -> Option<String> {
    value[key]
        .as_str()
        .map(str::to_owned)
        .or_else(|| value[key].as_u64().map(|n| n.to_string()))
}

fn number(value: &Value, key: &str) -> Option<u32> {
    value[key].as_u64().and_then(|n| n.try_into().ok())
}

fn rating(value: &Value) -> bool {
    value["userRating"].as_f64().unwrap_or(0.0) >= 9.5
}

fn song(value: &Value) -> Option<Song> {
    let media = &value["Media"][0];
    let audio = media["Part"][0]["Stream"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|stream| number(stream, "streamType") == Some(2))
        .unwrap_or(&Value::Null);
    Some(Song {
        id: field(value, "ratingKey")?,
        title: field(value, "title")?,
        artist: field(value, "grandparentTitle").unwrap_or_default(),
        artist_id: field(value, "grandparentRatingKey"),
        album: field(value, "parentTitle").unwrap_or_default(),
        album_id: field(value, "parentRatingKey"),
        cover_art: field(value, "parentThumb").or_else(|| field(value, "thumb")),
        duration: number(value, "duration").unwrap_or(0) / 1000,
        track: number(value, "index"),
        disc_number: number(value, "parentIndex"),
        year: number(value, "year"),
        suffix: field(&value["Media"][0], "container"),
        bit_rate: number(&value["Media"][0], "bitrate"),
        sampling_rate: number(audio, "samplingRate").or_else(|| number(media, "audioSamplingRate")),
        bit_depth: number(audio, "bitDepth").or_else(|| number(media, "audioBitDepth")),
        genre: None,
        starred: rating(value),
    })
}

fn parse_album(value: &Value) -> Option<Album> {
    Some(Album {
        id: field(value, "ratingKey")?,
        name: field(value, "title")?,
        artist: field(value, "parentTitle").unwrap_or_default(),
        artist_id: field(value, "parentRatingKey"),
        cover_art: field(value, "thumb"),
        song_count: 0,
        duration: 0,
        year: number(value, "year"),
        genre: None,
        starred: rating(value),
    })
}

fn parse_artist(value: &Value) -> Option<crate::models::Artist> {
    Some(crate::models::Artist {
        id: field(value, "ratingKey")?,
        name: field(value, "title")?,
        cover_art: field(value, "thumb"),
        album_count: number(value, "childCount")
            .or_else(|| number(value, "albumCount"))
            .unwrap_or(0),
        starred: rating(value),
    })
}

#[cfg(test)]
mod regressions {
    use super::*;

    #[tokio::test]
    async fn fetches_timed_lyrics_stream_from_plex_metadata() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let fixture = tokio::spawn(async move {
            for (path, body) in [
                ("/library/metadata/1?includeLyrics=1", r#"{"MediaContainer":{"Metadata":[{"Media":[{"Part":[{"Stream":[{"streamType":3,"key":"/library/streams/subtitles"},{"streamType":4,"key":"/library/streams/lyrics"}]}]}]}]}}"#),
                ("/library/streams/lyrics", "[00:03.00]Primera línea\n[01:00.00]Segunda línea"),
            ] {
                let (socket, _) = listener.accept().await.unwrap();
                let mut socket = BufReader::new(socket);
                let mut line = String::new();
                socket.read_line(&mut line).await.unwrap();
                let matches = line.split_ascii_whitespace().nth(1) == Some(path);
                loop {
                    line.clear();
                    if socket.read_line(&mut line).await.unwrap() == 0 || line == "\r\n" { break; }
                }
                let status = if matches { "200 OK" } else { "404 Not Found" };
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            }
        });
        let cache = tempfile::tempdir().unwrap();
        let plex = Plex {
            url,
            http: Client::builder().no_proxy().timeout(Duration::from_secs(3)).build().unwrap(),
            token: reqwest::header::HeaderValue::from_static("fixture"),
            account: "lyrics-test".into(),
            section: "1".into(),
            downloads: Arc::new(crate::downloads::DownloadStore::new(cache.path().to_owned())),
        };
        let lyrics = plex.lyrics("1").await.unwrap().unwrap();
        assert!(lyrics.synced);
        assert_eq!(lyrics.lines.len(), 2);
        assert_eq!(lyrics.lines[1].time_ms, 60_000);
        assert_eq!(lyrics.lines[1].text, "Segunda línea");
        fixture.await.unwrap();
    }

    #[test]
    fn decodes_timed_plex_spans_without_rendering_the_envelope() {
        let body = r#"{"MediaContainer":{"Lyrics":[{"timed":true,"Line":[
            {"startOffset":30,"Span":[{"text":"Línea "},{"text":"de prueba"}]},
            {"Span":[{"text":"Segunda línea","startOffset":1900}]}
        ]}]}}"#;
        let parsed = parse_plex_lyrics(body).unwrap();
        assert!(parsed.synced);
        assert!(parsed.plain.is_none());
        assert_eq!(parsed.lines[0].time_ms, 30);
        assert_eq!(parsed.lines[0].text, "Línea de prueba");
        assert_eq!(parsed.lines[1].time_ms, 1900);
    }

    #[test]
    fn keeps_lrc_and_plain_text_and_rejects_unknown_json() {
        let timed = parse_plex_lyrics("[00:01.50]Prueba").unwrap();
        assert_eq!(timed.lines[0].time_ms, 1500);
        assert_eq!(
            parse_plex_lyrics("Prueba").unwrap().plain.as_deref(),
            Some("Prueba")
        );
        assert!(parse_plex_lyrics(r#"{"error":"missing"}"#).is_none());
    }
}

use crate::config;
use crate::models::{
    MusicReqJob, MusicReqRequestBody, MusicReqRequestResponse, MusicReqSearchItem,
    ServerLibraryArtist,
};
use reqwest::{Client, RequestBuilder};
use std::time::Duration;

#[derive(Clone)]
pub struct MusicReqClient {
    http: Client,
}

impl MusicReqClient {
    pub fn new() -> Result<Self, String> {
        let http = Client::builder()
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(6))
            .user_agent("Pulse/0.2.0")
            .build()
            .map_err(|e| format!("Error inicializando cliente music-req: {e}"))?;
        Ok(Self { http })
    }

    fn apply_auth(&self, req: RequestBuilder, base_url: &str) -> RequestBuilder {
        if let Some(key) = config::load_music_req_api_key(base_url) {
            req.header("X-API-Key", &key)
                .header("Authorization", format!("Bearer {key}"))
        } else {
            req
        }
    }

    pub async fn search(
        &self,
        raw_base_url: &str,
        query: &str,
        item_type: &str,
    ) -> Result<Vec<MusicReqSearchItem>, String> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let base_url = config::normalize_server_url(raw_base_url)?;
        let kind = if item_type == "album" {
            "album"
        } else {
            "track"
        };
        let url = format!("{base_url}/api/search");
        let req = self
            .http
            .get(&url)
            .query(&[("q", q), ("type", kind)]);
        let resp = self
            .apply_auth(req, &base_url)
            .send()
            .await
            .map_err(|e| friendly_error(&e, &base_url))?;

        if !resp.status().is_success() {
            return Err(format!("music-req respondió HTTP {}", resp.status()));
        }

        resp.json::<Vec<MusicReqSearchItem>>()
            .await
            .map_err(|e| format!("Respuesta inválida de music-req /api/search: {e}"))
    }

    pub async fn request_download(
        &self,
        raw_base_url: &str,
        body: &MusicReqRequestBody,
    ) -> Result<MusicReqRequestResponse, String> {
        let base_url = config::normalize_server_url(raw_base_url)?;
        let url = format!("{base_url}/api/request");
        let req = self.http.post(&url).json(body);
        let resp = self
            .apply_auth(req, &base_url)
            .send()
            .await
            .map_err(|e| friendly_error(&e, &base_url))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let detail = resp.text().await.unwrap_or_default();
            if detail.trim().is_empty() {
                return Err(format!("music-req rechazó la solicitud (HTTP {status})"));
            }
            return Err(format!("music-req error HTTP {status}: {detail}"));
        }

        resp.json::<MusicReqRequestResponse>()
            .await
            .map_err(|e| format!("Respuesta inválida de music-req /api/request: {e}"))
    }

    pub async fn list_jobs(&self, raw_base_url: &str) -> Result<Vec<MusicReqJob>, String> {
        let base_url = config::normalize_server_url(raw_base_url)?;
        let url = format!("{base_url}/api/jobs");
        let req = self.http.get(&url);
        let resp = self
            .apply_auth(req, &base_url)
            .send()
            .await
            .map_err(|e| friendly_error(&e, &base_url))?;

        if !resp.status().is_success() {
            return Err(format!("music-req respondió HTTP {}", resp.status()));
        }

        resp.json::<Vec<MusicReqJob>>()
            .await
            .map_err(|e| format!("Respuesta inválida de music-req /api/jobs: {e}"))
    }

    pub async fn delete_job(&self, raw_base_url: &str, job_id: &str) -> Result<(), String> {
        let base_url = config::normalize_server_url(raw_base_url)?;
        let url = format!("{base_url}/api/jobs/{job_id}");
        let req = self.http.delete(&url);
        let resp = self
            .apply_auth(req, &base_url)
            .send()
            .await
            .map_err(|e| friendly_error(&e, &base_url))?;

        if !resp.status().is_success() {
            return Err(format!(
                "No se pudo cancelar/limpiar el trabajo (HTTP {})",
                resp.status()
            ));
        }
        Ok(())
    }

    pub async fn album_tracks(
        &self,
        raw_base_url: &str,
        album_id: &str,
    ) -> Result<Vec<MusicReqSearchItem>, String> {
        let base_url = config::normalize_server_url(raw_base_url)?;
        let mut url = reqwest::Url::parse(&format!("{base_url}/api/album"))
            .map_err(|_| "URL de Music Request inválida")?;
        url.path_segments_mut().map_err(|_| "URL de Music Request inválida")?
            .push(album_id).push("tracks");
        let req = self.http.get(&url);
        let resp = self
            .apply_auth(req, &base_url)
            .send()
            .await
            .map_err(|e| friendly_error(&e, &base_url))?;

        if !resp.status().is_success() {
            return Err(format!("music-req respondió HTTP {}", resp.status()));
        }

        resp.json::<Vec<MusicReqSearchItem>>()
            .await
            .map_err(|e| format!("Respuesta inválida de music-req /api/album/tracks: {e}"))
    }

    pub async fn list_library(
        &self,
        raw_base_url: &str,
    ) -> Result<Vec<ServerLibraryArtist>, String> {
        let base_url = config::normalize_server_url(raw_base_url)?;
        let url = format!("{base_url}/api/library");
        let req = self.http.get(&url);
        let resp = self
            .apply_auth(req, &base_url)
            .send()
            .await
            .map_err(|e| friendly_error(&e, &base_url))?;

        if !resp.status().is_success() {
            return Err(format!("music-req respondió HTTP {}", resp.status()));
        }

        resp.json::<Vec<ServerLibraryArtist>>()
            .await
            .map_err(|e| format!("Respuesta inválida de music-req /api/library: {e}"))
    }

    pub async fn delete_library_item(
        &self,
        raw_base_url: &str,
        pin: &str,
        path: &str,
    ) -> Result<(), String> {
        let base_url = config::normalize_server_url(raw_base_url)?;
        let url = format!("{base_url}/api/library");
        let payload = serde_json::json!({
            "pin": pin,
            "path": path,
        });
        let req = self.http.delete(&url).json(&payload);
        let resp = self
            .apply_auth(req, &base_url)
            .send()
            .await
            .map_err(|e| friendly_error(&e, &base_url))?;

        let status = resp.status();
        if status.as_u16() == 403 {
            return Err("PIN incorrecto".to_string());
        }
        if !status.is_success() {
            let detail = resp.text().await.unwrap_or_default();
            if detail.trim().is_empty() {
                return Err(format!("Error borrando del servidor (HTTP {status})"));
            }
            return Err(format!("Error borrando del servidor (HTTP {status}): {detail}"));
        }
        Ok(())
    }

    pub async fn fetch_image_bytes(&self, image_url: &str) -> Result<(Vec<u8>, String), String> {
        if !image_url.starts_with("http://") && !image_url.starts_with("https://") {
            return Err("URL de imagen inválida".to_string());
        }
        let mut resp = self
            .http
            .get(image_url)
            .send()
            .await
            .map_err(|e| format!("Error descargando portada remota: {e}"))?;

        if !resp.status().is_success() {
            return Err(format!("HTTP {} obteniendo portada remota", resp.status()));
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

        if !mime.starts_with("image/") {
            return Err("La URL no devolvió una imagen válida".to_string());
        }

        const LIMIT: usize = 5 * 1024 * 1024;
        if resp.content_length().is_some_and(|length| length > LIMIT as u64) {
            return Err("Imagen remota demasiado grande".into());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|_| "Portada remota incompleta")? {
            if bytes.len() + chunk.len() > LIMIT { return Err("Imagen remota demasiado grande".into()); }
            bytes.extend_from_slice(&chunk);
        }
        Ok((bytes, mime))
    }

    pub async fn connect_post_state(
        &self,
        raw_base_url: &str,
        payload: serde_json::Value,
    ) -> Result<(), String> {
        let base_url = config::normalize_server_url(raw_base_url)?;
        let url = format!("{base_url}/api/connect/state");
        let req = self.http.post(&url).json(&payload);
        let resp = self
            .apply_auth(req, &base_url)
            .send()
            .await
            .map_err(|e| friendly_error(&e, &base_url))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} enviando estado Connect", resp.status()));
        }
        Ok(())
    }

    pub async fn connect_get_devices(
        &self,
        raw_base_url: &str,
    ) -> Result<Vec<serde_json::Value>, String> {
        let base_url = config::normalize_server_url(raw_base_url)?;
        let url = format!("{base_url}/api/connect/devices");
        let req = self.http.get(&url);
        let resp = self
            .apply_auth(req, &base_url)
            .send()
            .await
            .map_err(|e| friendly_error(&e, &base_url))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} obteniendo dispositivos Connect", resp.status()));
        }
        resp.json::<Vec<serde_json::Value>>()
            .await
            .map_err(|e| format!("Error leyendo dispositivos Connect: {e}"))
    }

    pub async fn connect_send_command(
        &self,
        raw_base_url: &str,
        payload: serde_json::Value,
    ) -> Result<(), String> {
        let base_url = config::normalize_server_url(raw_base_url)?;
        let url = format!("{base_url}/api/connect/command");
        let req = self.http.post(&url).json(&payload);
        let resp = self
            .apply_auth(req, &base_url)
            .send()
            .await
            .map_err(|e| friendly_error(&e, &base_url))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} enviando comando Connect", resp.status()));
        }
        Ok(())
    }

    pub async fn connect_poll_commands(
        &self,
        raw_base_url: &str,
        device_id: &str,
    ) -> Result<Vec<serde_json::Value>, String> {
        let base_url = config::normalize_server_url(raw_base_url)?;
        let url = format!("{base_url}/api/connect/commands/{device_id}");
        let req = self.http.get(&url);
        let resp = self
            .apply_auth(req, &base_url)
            .send()
            .await
            .map_err(|e| friendly_error(&e, &base_url))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} consultando comandos Connect", resp.status()));
        }
        resp.json::<Vec<serde_json::Value>>()
            .await
            .map_err(|e| format!("Error leyendo comandos Connect: {e}"))
    }
}

fn friendly_error(err: &reqwest::Error, base_url: &str) -> String {
    if err.is_timeout() {
        format!("Tiempo de espera agotado conectando a music-req ({base_url}).")
    } else if err.is_connect() {
        format!(
            "No se pudo conectar a music-req ({base_url}). Verifica que el servicio esté encendido."
        )
    } else {
        format!("Error de red con music-req: {err}")
    }
}

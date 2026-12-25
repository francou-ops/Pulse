use crate::{plex::Plex, session::Server};
use reqwest::{header::HeaderValue, Client, Method, Url};
use serde::Deserialize;
use std::{process::Command, time::Duration};
use tokio::time::{sleep, Instant};

const PLEX_API: &str = "https://plex.tv/api/v2";
const PRODUCT: &str = "Pulse Native";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pin {
    id: u64,
    code: String,
    expires_in: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PinStatus {
    auth_token: Option<String>,
}

#[derive(Deserialize)]
struct Account {
    username: String,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resource {
    pub name: String,
    provides: String,
    access_token: Option<String>,
    #[serde(default)]
    connections: Vec<Connection>,
}

#[derive(Clone, Deserialize)]
struct Connection {
    uri: String,
    #[serde(default)]
    local: bool,
    #[serde(default)]
    relay: bool,
}

pub struct AuthorizedPlex {
    pub username: String,
    pub servers: Vec<Resource>,
}

impl Resource {
    pub async fn connect(&self, username: &str) -> Result<(Server, String, Plex), String> {
        let token = self
            .access_token
            .as_deref()
            .filter(|token| !token.is_empty())
            .ok_or("Plex no concedió acceso a este servidor")?;
        let mut endpoints: Vec<_> = self
            .connections
            .iter()
            .filter_map(|connection| {
                let url = server_url(&connection.uri, false).ok()?;
                (url.starts_with("https://"))
                    .then_some(((connection.relay, !connection.local), url))
            })
            .collect();
        endpoints.sort_by_key(|(priority, _)| *priority);
        let mut seen = std::collections::HashSet::new();
        endpoints.retain(|(_, url)| seen.insert(url.clone()));
        if endpoints.is_empty() {
            return Err(
                "Plex no anunció una conexión HTTPS. Puedes usar dirección y token.".into(),
            );
        }

        for tier in [(false, false), (false, true), (true, false), (true, true)] {
            let mut attempts = tokio::task::JoinSet::new();
            for (_, url) in endpoints
                .iter()
                .filter(|(priority, _)| *priority == tier)
                .take(3)
            {
                let server = Server {
                    provider: "plex".into(),
                    url: url.clone(),
                    user: username.into(),
                };
                let token = token.to_owned();
                attempts.spawn(async move {
                    let plex = Plex::connect(&server.url, &server.user, &token).await?;
                    Ok::<_, String>((server, token, plex))
                });
            }
            while let Some(result) = attempts.join_next().await {
                if let Ok(Ok(connection)) = result {
                    return Ok(connection);
                }
            }
        }
        Err("No se pudo acceder a una biblioteca de música en este servidor de Plex".into())
    }
}

pub fn server_url(address: &str, manual: bool) -> Result<String, String> {
    let address = address.trim().trim_end_matches('/');
    let without_scheme = !address.contains("://");
    let mut url = Url::parse(&if without_scheme && manual {
        format!("http://{address}")
    } else {
        address.to_owned()
    })
    .map_err(|_| "Escribe una dirección válida de Plex")?;
    if !matches!(url.scheme(), "https" | "http")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Usa una dirección HTTP o HTTPS de Plex sin credenciales en la URL".into());
    }
    let authority = address.split('/').next().unwrap_or_default();
    let explicit_port = authority
        .rsplit_once(':')
        .is_some_and(|(_, port)| port.parse::<u16>().is_ok());
    if manual && without_scheme && !explicit_port {
        url.set_port(Some(32400))
            .map_err(|_| "Puerto de Plex inválido")?;
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

pub async fn authorize(client_id: &str) -> Result<AuthorizedPlex, String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "No se pudo preparar la conexión con Plex")?;
    let platform = if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    };
    let request = |method: Method, path: &str| {
        client
            .request(method, format!("{PLEX_API}{path}"))
            .header("Accept", "application/json")
            .header("X-Plex-Client-Identifier", client_id)
            .header("X-Plex-Product", PRODUCT)
            .header("X-Plex-Platform", platform)
            .header("X-Plex-Version", env!("CARGO_PKG_VERSION"))
    };
    let pin: Pin = response(request(Method::POST, "/pins").query(&[("strong", "true")])).await?;
    let mut params = Url::parse("https://app.plex.tv/auth/").map_err(|_| "URL de Plex inválida")?;
    let query = params
        .query_pairs_mut()
        .append_pair("clientID", client_id)
        .append_pair("code", &pin.code)
        .append_pair("context[device][product]", PRODUCT)
        .append_pair("context[device][platform]", platform)
        .append_pair("context[device][deviceName]", PRODUCT)
        .finish()
        .query()
        .unwrap_or_default()
        .to_owned();
    params.set_query(None);
    params.set_fragment(Some(&format!("!?{query}")));
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let status =
        tokio::task::spawn_blocking(move || Command::new(opener).arg(params.as_str()).status())
            .await;
    if !matches!(status, Ok(Ok(status)) if status.success()) {
        return Err("No se pudo abrir el navegador para iniciar sesión en Plex".into());
    }

    let end = Instant::now() + Duration::from_secs(pin.expires_in.min(600));
    let mut poll = tokio::time::interval(Duration::from_secs(2));
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let token = loop {
        poll.tick().await;
        if Instant::now() >= end {
            return Err("El enlace de Plex venció. Inicia sesión de nuevo.".into());
        }
        let path = format!("/pins/{}", pin.id);
        let status: PinStatus = response(request(Method::GET, &path)).await?;
        if let Some(token) = status.auth_token.filter(|token| !token.is_empty()) {
            break token;
        }
    };
    let mut token = HeaderValue::from_str(&token).map_err(|_| "Plex devolvió un token inválido")?;
    token.set_sensitive(true);
    let (account, mut servers): (Account, Vec<Resource>) = tokio::try_join!(
        response(request(Method::GET, "/user").header("X-Plex-Token", token.clone())),
        response(
            request(Method::GET, "/resources")
                .header("X-Plex-Token", token)
                .query(&[("includeHttps", "1"), ("includeRelay", "1")])
        ),
    )?;
    servers.retain(|server| {
        server
            .provides
            .split(',')
            .any(|kind| kind.trim() == "server")
    });
    servers.sort_by(|one, other| one.name.to_lowercase().cmp(&other.name.to_lowercase()));
    Ok(AuthorizedPlex {
        username: account.username,
        servers,
    })
}

async fn response<T: serde::de::DeserializeOwned>(
    request: reqwest::RequestBuilder,
) -> Result<T, String> {
    let response = request
        .send()
        .await
        .map_err(|_| "No se pudo conectar con plex.tv")?;
    if !response.status().is_success() {
        return Err(format!(
            "Plex respondió HTTP {}",
            response.status().as_u16()
        ));
    }
    response
        .json()
        .await
        .map_err(|_| "Plex devolvió una respuesta inválida".into())
}

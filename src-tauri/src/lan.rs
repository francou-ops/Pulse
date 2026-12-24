// Discovery is opt-in. Only accept endpoints advertised by the responding LAN peer.
use super::*;
use mdns_sd::{ServiceDaemon, ServiceEvent};
use reqwest::{Client, Url};
use rust_cast::{
    channels::{
        media::{LoadOptions, Media, StreamType},
        receiver::CastDeviceApp,
    },
    CastDevice,
};
use std::{
    collections::HashMap,
    net::{Ipv4Addr, UdpSocket},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

#[derive(Clone)]
enum Target {
    Cast(u16),
    Dlna { endpoint: Url, namespace: String },
}
#[derive(Clone)]
struct Device {
    ip: Ipv4Addr,
    name: String,
    target: Target,
}
#[derive(Default)]
pub struct Devices {
    discovered: Mutex<HashMap<String, Device>>,
    active: Mutex<Option<(String, Device)>>,
}
static STREAM: AtomicU64 = AtomicU64::new(0);

pub fn revoke_stream() {
    STREAM.fetch_add(1, Ordering::SeqCst);
}

fn message(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn local_url(url: &Url, ip: Ipv4Addr) -> bool {
    url.scheme() == "http" && url.host_str() == Some(ip.to_string().as_str()) && ip.is_private()
}
fn http() -> Result<Client, String> {
    Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(4))
        .build()
        .map_err(message)
}

fn discover() -> Vec<Device> {
    let mut devices = Vec::new();
    let daemon = ServiceDaemon::new().ok();
    let events = daemon
        .as_ref()
        .and_then(|d| d.browse("_googlecast._tcp.local.").ok());
    let socket = UdpSocket::bind("0.0.0.0:0").ok();
    let mut locations = HashMap::new();
    if let Some(socket) = socket {
        let _ = socket.set_read_timeout(Some(Duration::from_millis(250)));
        for target in [
            "urn:schemas-upnp-org:device:MediaRenderer:1",
            "urn:schemas-upnp-org:service:AVTransport:1",
            "ssdp:all",
        ] {
            let query = format!("M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {target}\r\n\r\n");
            let _ = socket.send_to(query.as_bytes(), "239.255.255.250:1900");
        }
        let start = Instant::now();
        let mut buf = [0; 8192];
        while start.elapsed() < Duration::from_secs(5) {
            let Ok((n, addr)) = socket.recv_from(&mut buf) else {
                continue;
            };
            let std::net::IpAddr::V4(ip) = addr.ip() else {
                continue;
            };
            for line in String::from_utf8_lossy(&buf[..n]).lines() {
                if let Some((k, v)) = line.split_once(':') {
                    if k.eq_ignore_ascii_case("location") {
                        if let Ok(url) = Url::parse(v.trim()) {
                            if local_url(&url, ip) {
                                if locations.len() < 24 {
                                    locations.insert((ip, url.clone()), ());
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(events) = events {
        while let Ok(event) = events.try_recv() {
            if let ServiceEvent::ServiceResolved(info) = event {
                for ip in info.get_addresses_v4() {
                    if ip.is_private() && info.get_port() != 0 {
                        devices.push(Device {
                            ip: *ip,
                            name: info
                                .get_property_val_str("fn")
                                .unwrap_or("Chromecast")
                                .into(),
                            target: Target::Cast(info.get_port()),
                        });
                    }
                }
            }
        }
    }
    if let Some(d) = daemon {
        let _ = d.shutdown();
    }
    tauri::async_runtime::block_on(async {
        let mut tasks = tokio::task::JoinSet::new();
        for ((ip, url), ()) in locations {
            tasks.spawn(async move {
                let mut response = http().ok()?.get(url.clone()).send().await.ok()?;
                let mut bytes = Vec::new();
                while let Some(chunk) = response.chunk().await.ok()? {
                    if bytes.len() + chunk.len() > 512000 {
                        return None;
                    }
                    bytes.extend_from_slice(&chunk);
                }
                let xml = roxmltree::Document::parse(std::str::from_utf8(&bytes).ok()?).ok()?;
                let name = xml
                    .descendants()
                    .find(|n| n.has_tag_name("friendlyName"))?
                    .text()?
                    .to_owned();
                let service = xml
                    .descendants()
                    .find(|n| {
                        n.has_tag_name("serviceType")
                            && n.text().unwrap_or_default().contains(":AVTransport:")
                    })?
                    .parent()?;
                let namespace = service
                    .children()
                    .find(|n| n.has_tag_name("serviceType"))?
                    .text()?
                    .trim();
                let version =
                    namespace.strip_prefix("urn:schemas-upnp-org:service:AVTransport:")?;
                version.parse::<u8>().ok()?;
                let path = service
                    .children()
                    .find(|n| n.has_tag_name("controlURL"))?
                    .text()?;
                let endpoint = url.join(path).ok()?;
                local_url(&endpoint, ip).then_some(Device {
                    ip,
                    name,
                    target: Target::Dlna {
                        endpoint,
                        namespace: namespace.to_owned(),
                    },
                })
            });
        }
        while let Some(result) = tasks.join_next().await {
            if let Ok(Some(device)) = result {
                devices.push(device);
            }
        }
    });
    devices
}

#[tauri::command]
pub async fn discover_lan(
    app: tauri::AppHandle,
    devices: State<'_, Devices>,
) -> Result<Vec<(String, String)>, String> {
    #[cfg(target_os = "android")]
    app.state::<tauri::plugin::PluginHandle<tauri::Wry>>()
        .run_mobile_plugin_async::<serde_json::Value>("prepareDiscovery", serde_json::json!({}))
        .await
        .map_err(message)?;
    #[cfg(not(target_os = "android"))]
    let _ = app;
    let found = tokio::task::spawn_blocking(discover)
        .await
        .map_err(message)?;
    let mut map = devices.discovered.lock().map_err(message)?;
    map.clear();
    for d in found {
        let protocol = match d.target {
            Target::Cast(_) => "Cast",
            Target::Dlna { .. } => "DLNA",
        };
        map.insert(format!("{protocol} {}", d.ip), d);
    }
    Ok(map
        .iter()
        .map(|(id, d)| (id.clone(), d.name.clone()))
        .collect())
}

// Never forward a Navidrome token. Expose only this track for a limited time.
fn serve(ip: Ipv4Addr, bytes: Vec<u8>) -> Result<String, String> {
    use tiny_http::{Header, Response, Server};
    let route = UdpSocket::bind("0.0.0.0:0").map_err(message)?;
    route.connect((ip, 8009)).map_err(message)?;
    let server = Server::http((route.local_addr().map_err(message)?.ip(), 0)).map_err(message)?;
    let path = format!("/{}.mp3", hex::encode(rand::random::<[u8; 24]>()));
    let url = format!("http://{}{}", server.server_addr(), path);
    let token = STREAM.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let start = Instant::now();
        while token == STREAM.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(3600)
        {
            let Ok(Some(req)) = server.recv_timeout(Duration::from_secs(1)) else {
                continue;
            };
            if req.url() != path || req.remote_addr().map(|a| a.ip()) != Some(ip.into()) {
                let _ = req.respond(Response::empty(404));
                continue;
            }
            let range = req
                .headers()
                .iter()
                .find(|h| h.field.equiv("Range"))
                .map(|h| h.value.as_str());
            let (begin, end) = match byte_range(range, bytes.len()) {
                Some(r) => r,
                None => {
                    let _ = req.respond(Response::empty(416));
                    continue;
                }
            };
            let mut response = Response::new(
                if range.is_some() {
                    206.into()
                } else {
                    200.into()
                },
                vec![],
                &bytes[begin..=end],
                Some(end - begin + 1),
                None,
            );
            for (k, v) in [
                ("Content-Type", "audio/mpeg"),
                ("Accept-Ranges", "bytes"),
                ("Access-Control-Allow-Origin", "*"),
                ("transferMode.dlna.org", "Streaming"),
                ("contentFeatures.dlna.org", "DLNA.ORG_PN=MP3;DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000"),
            ] {
                response.add_header(Header::from_bytes(k, v).unwrap());
            }
            if range.is_some() {
                response.add_header(
                    Header::from_bytes(
                        "Content-Range",
                        format!("bytes {begin}-{end}/{}", bytes.len()),
                    )
                    .unwrap(),
                );
            }
            let _ = req.respond(response);
        }
    });
    Ok(url)
}

fn byte_range(range: Option<&str>, size: usize) -> Option<(usize, usize)> {
    let last = size.checked_sub(1)?;
    let Some(range) = range else {
        return Some((0, last));
    };
    let (a, b) = range.strip_prefix("bytes=")?.split_once('-')?;
    if a.is_empty() {
        let length = b.parse::<usize>().ok()?;
        return (length > 0).then_some((size.saturating_sub(length), last));
    }
    let start = a.parse::<usize>().ok()?;
    let end = if b.is_empty() {
        last
    } else {
        b.parse::<usize>().ok()?.min(last)
    };
    (start <= end).then_some((start, end))
}

fn cast(
    ip: Ipv4Addr,
    port: u16,
    action: String,
    url: Option<String>,
    position: f64,
) -> Result<(), String> {
    let device =
        CastDevice::connect_without_host_verification(ip.to_string(), port).map_err(message)?;
    device.connection.connect("receiver-0").map_err(message)?;
    if let Some(content_id) = url {
        let app = device
            .receiver
            .launch_app(&CastDeviceApp::DefaultMediaReceiver)
            .map_err(message)?;
        device
            .connection
            .connect(app.transport_id.clone())
            .map_err(message)?;
        device
            .media
            .load_with_opts(
                app.transport_id,
                app.session_id,
                &Media {
                    content_id,
                    stream_type: StreamType::Buffered,
                    content_type: "audio/mpeg".into(),
                    metadata: None,
                    duration: None,
                },
                LoadOptions {
                    current_time: position,
                    autoplay: true,
                },
            )
            .map_err(message)?;
    } else {
        let app = device
            .receiver
            .get_status()
            .map_err(message)?
            .applications
            .into_iter()
            .find(|a| a.app_id == "CC1AD845")
            .ok_or("Receptor inactivo")?;
        let dest = app.transport_id;
        device.connection.connect(dest.clone()).map_err(message)?;
        let session = device
            .media
            .get_status(dest.clone(), None)
            .map_err(message)?
            .entries
            .into_iter()
            .next()
            .ok_or("Sin audio")?
            .media_session_id;
        match action.as_str() {
            "Play" => device.media.play(dest, session),
            "Pause" => device.media.pause(dest, session),
            _ => device.media.stop(dest, session),
        }
        .map_err(message)?;
    }
    Ok(())
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn dlna_metadata(url: &str, song: &Song, size: usize) -> String {
    let title = xml_escape(&song.title);
    let artist = xml_escape(&song.artist);
    let url = xml_escape(url);
    format!(
        r#"<DIDL-Lite xmlns="urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:upnp="urn:schemas-upnp-org:metadata-1-0/upnp/"><item id="1" parentID="0" restricted="1"><dc:title>{title}</dc:title><upnp:artist>{artist}</upnp:artist><upnp:class>object.item.audioItem.musicTrack</upnp:class><res protocolInfo="http-get:*:audio/mpeg:DLNA.ORG_PN=MP3" size="{size}">{url}</res></item></DIDL-Lite>"#
    )
}

async fn soap(url: &Url, ns: &str, action: &str, values: &str) -> Result<(), String> {
    let body = format!(
        r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body><u:{action} xmlns:u="{ns}"><InstanceID>0</InstanceID>{values}</u:{action}></s:Body></s:Envelope>"#
    );
    let mut response = http()?
        .post(url.clone())
        .header("Content-Type", "text/xml; charset=utf-8")
        .header("SOAPAction", format!("\"{ns}#{action}\""))
        .body(body)
        .send()
        .await
        .map_err(|_| format!("La TV no respondió a {action}."))?;
    if response.status().is_success() {
        return Ok(());
    }
    let status = response.status();
    let mut bytes = Vec::new();
    while let Ok(Some(chunk)) = response.chunk().await {
        if bytes.len() + chunk.len() > 16_384 {
            break;
        }
        bytes.extend_from_slice(&chunk);
    }
    let fault = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|text| roxmltree::Document::parse(text).ok())
        .and_then(|xml| {
            let code = xml
                .descendants()
                .find(|n| n.has_tag_name("errorCode"))?
                .text()?
                .parse::<u16>()
                .ok()?;
            Some(code)
        });
    let detail = fault
        .map(|code| format!("DLNA {code}"))
        .unwrap_or_else(|| format!("HTTP {status}"));
    Err(format!("La TV rechazó {action} ({detail})."))
}

async fn load_dlna(
    endpoint: &Url,
    ns: &str,
    url: &str,
    song: &Song,
    size: usize,
    position: f64,
) -> Result<(), String> {
    let meta = xml_escape(&dlna_metadata(url, song, size));
    let uri = xml_escape(url);
    let values =
        format!("<CurrentURI>{uri}</CurrentURI><CurrentURIMetaData>{meta}</CurrentURIMetaData>");
    soap(endpoint, ns, "SetAVTransportURI", &values).await?;
    soap(endpoint, ns, "Play", "<Speed>1</Speed>").await?;
    let seconds = position as u64;
    if seconds > 0 {
        let target = format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        );
        // Some receivers cannot seek in a newly loaded HTTP stream.
        let _ = soap(
            endpoint,
            ns,
            "Seek",
            &format!("<Unit>REL_TIME</Unit><Target>{target}</Target>"),
        )
        .await;
    }
    Ok(())
}

#[tauri::command]
pub async fn control_lan(
    id: String,
    action: String,
    devices: State<'_, Devices>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if !matches!(action.as_str(), "Load" | "Play" | "Pause" | "Stop") {
        return Err("Acción desconocida".into());
    }
    let load = action == "Load";
    let stop = action == "Stop";
    let saved_route = devices.active.lock().map_err(message)?.clone();
    let mut device = saved_route
        .filter(|(key, _)| !load && key == &id)
        .map(|(_, device)| device)
        .or_else(|| devices.discovered.lock().ok()?.get(&id).cloned())
        .ok_or("Busca dispositivos nuevamente")?;
    let playback = state.audio.snapshot();
    let position = playback.position_secs.max(0.0);
    if load {
        let song = playback
            .current_song
            .as_ref()
            .ok_or("Selecciona una canción")?;
        let bytes = get_client(&state)?
            .fetch_audio_bytes(&song.id, &StreamingQuality::Mp3_320)
            .await?;
        let size = bytes.len();
        let url = serve(device.ip, bytes)?;
        let result = match &device.target {
            Target::Cast(port) => {
                let (ip, port, cast_url) = (device.ip, *port, url.clone());
                let result = tokio::task::spawn_blocking(move || {
                    cast(ip, port, "Load".into(), Some(cast_url), position)
                })
                .await
                .map_err(message)?;
                match result {
                    Ok(()) => Ok(()),
                    Err(err) => {
                        let fallback = devices
                            .discovered
                            .lock()
                            .map_err(message)?
                            .values()
                            .find(|candidate| {
                                candidate.ip == device.ip
                                    && matches!(candidate.target, Target::Dlna { .. })
                            })
                            .cloned();
                        if let Some(fallback) = fallback {
                            device = fallback;
                            if let Target::Dlna {
                                endpoint,
                                namespace,
                            } = &device.target
                            {
                                load_dlna(endpoint, namespace, &url, song, size, position).await
                            } else {
                                Err(err)
                            }
                        } else if err.contains("UnsupportedCertVersion") {
                            Err("La TV anuncia Google Cast, pero su certificado no es compatible. No se encontró una salida DLNA para esa misma TV.".into())
                        } else {
                            Err(err)
                        }
                    }
                }
            }
            Target::Dlna {
                endpoint,
                namespace,
            } => load_dlna(endpoint, namespace, &url, song, size, position).await,
        };
        if let Err(error) = result {
            revoke_stream();
            return Err(error);
        }
        *devices.active.lock().map_err(message)? = Some((id, device));
    } else {
        match device.target {
            Target::Cast(port) => {
                tokio::task::spawn_blocking(move || cast(device.ip, port, action, None, 0.0))
                    .await
                    .map_err(message)??;
            }
            Target::Dlna {
                endpoint,
                namespace,
            } => {
                let values = if action == "Play" {
                    "<Speed>1</Speed>"
                } else {
                    ""
                };
                soap(&endpoint, &namespace, &action, values).await?;
            }
        }
    }
    if load
        && state.audio.snapshot().current_song.as_ref().map(|s| &s.id)
            == playback.current_song.as_ref().map(|s| &s.id)
    {
        state.audio.send(AudioCommand::Pause);
    }
    if stop {
        *devices.active.lock().map_err(message)? = None;
        revoke_stream();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discovery_keeps_control_on_advertising_peer() {
        let peer = Ipv4Addr::new(192, 168, 1, 20);
        assert!(local_url(
            &Url::parse(&format!("http://{peer}/control")).unwrap(),
            peer
        ));
        assert!(!local_url(
            &Url::parse("http://localhost/control").unwrap(),
            peer
        ));
        assert!(!local_url(
            &Url::parse("http://example.org/control").unwrap(),
            peer
        ));
    }

    #[test]
    fn media_ranges() {
        assert_eq!(byte_range(Some("bytes=2-"), 5), Some((2, 4)));
        assert_eq!(byte_range(Some("bytes=0-50"), 5), Some((0, 4)));
        assert_eq!(byte_range(Some("bytes=5-"), 5), None);
        assert_eq!(byte_range(Some("bytes=4-1"), 5), None);
        assert_eq!(byte_range(None, 0), None);
        assert_eq!(byte_range(Some("bytes=-2"), 5), Some((3, 4)));
    }
}

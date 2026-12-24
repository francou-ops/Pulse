// Browse published media services and check only local endpoints without credentials.
use mdns_sd::{ServiceDaemon, ServiceEvent};
use std::{
    collections::HashSet,
    net::IpAddr,
    time::{Duration, Instant},
};

fn advertised_endpoints() -> Vec<String> {
    let Ok(daemon) = ServiceDaemon::new() else {
        return Vec::new();
    };
    let receivers: Vec<_> = [
        "_navidrome._tcp.local.",
        "_subsonic._tcp.local.",
        "_opensubsonic._tcp.local.",
    ]
    .into_iter()
    .filter_map(|kind| daemon.browse(kind).ok())
    .collect();
    let deadline = Instant::now() + Duration::from_millis(1900);
    let mut urls = HashSet::new();
    while Instant::now() < deadline && urls.len() < 16 {
        for receiver in &receivers {
            while let Ok(event) = receiver.try_recv() {
                if let ServiceEvent::ServiceResolved(info) = event {
                    for ip in info.get_addresses_v4() {
                        if ip.is_private() && info.get_port() != 0 && urls.len() < 16 {
                            urls.insert(format!("http://{ip}:{}", info.get_port()));
                        }
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(65));
    }
    let _ = daemon.shutdown();
    urls.into_iter().collect()
}

#[tauri::command]
pub async fn discover_music_servers(app: tauri::AppHandle) -> Result<Vec<String>, String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        app.state::<tauri::plugin::PluginHandle<tauri::Wry>>()
            .run_mobile_plugin_async::<serde_json::Value>("prepareDiscovery", serde_json::json!({}))
            .await
            .map_err(|error| error.to_string())?;
    }
    #[cfg(not(target_os = "android"))]
    let _ = app;
    let browse = tokio::task::spawn_blocking(advertised_endpoints);
    let conventional_name = tokio::time::timeout(
        Duration::from_millis(900),
        tokio::net::lookup_host(("navidrome.local", 4533)),
    );
    let (found, resolved) = tokio::join!(browse, conventional_name);
    let mut candidates: HashSet<_> = found.unwrap_or_default().into_iter().collect();
    if let Ok(Ok(addrs)) = resolved {
        for address in addrs.take(8) {
            if let IpAddr::V4(ip) = address.ip() {
                if ip.is_private() {
                    candidates.insert(format!("http://{ip}:4533"));
                }
            }
        }
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(2))
        .build()
        .map_err(|error| error.to_string())?;
    let mut probes = tokio::task::JoinSet::new();
    for base in candidates {
        let client = client.clone();
        probes.spawn(async move {
            let mut response = client
                .get(format!("{base}/rest/ping.view"))
                .query(&[("f", "json"), ("v", "1.16.1"), ("c", "Pulse")])
                .send()
                .await
                .ok()?;
            let mut data = Vec::new();
            while let Some(chunk) = response.chunk().await.ok()? {
                if data.len() + chunk.len() > 16_384 {
                    return None;
                }
                data.extend_from_slice(&chunk);
            }
            let root: serde_json::Value = serde_json::from_slice(&data).ok()?;
            matches!(
                root["subsonic-response"]["status"].as_str(),
                Some("ok" | "failed")
            )
            .then_some(base)
        });
    }
    let mut verified = Vec::new();
    while let Some(result) = probes.join_next().await {
        if let Ok(Some(url)) = result {
            verified.push(url);
        }
    }
    verified.sort();
    Ok(verified)
}

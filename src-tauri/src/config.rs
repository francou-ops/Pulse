use crate::models::AppConfig;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
const KEYRING_SERVICE: &str = "com.pulse.music";

static CONFIG_DIR_OVERRIDE: OnceLock<PathBuf> = OnceLock::new();

pub fn set_config_dir(dir: PathBuf) {
    let _ = CONFIG_DIR_OVERRIDE.set(dir);
}

pub fn config_dir() -> Result<PathBuf, String> {
    let dir = if let Some(override_dir) = CONFIG_DIR_OVERRIDE.get() {
        override_dir.clone()
    } else {
        dirs::config_dir()
            .ok_or_else(|| {
                "No se pudo determinar el directorio de configuración del sistema".to_string()
            })?
            .join("com.pulse.music")
    };
    if !dir.exists() {
        fs::create_dir_all(&dir)
            .map_err(|e| format!("No se pudo crear directorio de config: {e}"))?;
    }
    Ok(dir)
}

fn config_path() -> Result<PathBuf, String> {
    Ok(config_dir()?.join("config.json"))
}

pub fn load_config() -> AppConfig {
    let path = match config_path() {
        Ok(p) => p,
        Err(_) => return AppConfig::default(),
    };
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return AppConfig::default(),
    };
    serde_json::from_str(&content).unwrap_or_default()
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let path = config_path()?;
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Error serializando configuración: {e}"))?;
    fs::write(path, json).map_err(|e| format!("Error guardando configuración: {e}"))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn store_password(username: &str, server_url: &str, password: &str) -> Result<(), String> {
    let account = keyring_account(username, server_url);
    let entry = keyring::Entry::new(KEYRING_SERVICE, &account)
        .map_err(|e| format!("Error accediendo al llavero del sistema: {e}"))?;
    entry
        .set_password(password)
        .map_err(|e| format!("No se pudo guardar la contraseña en el llavero: {e}"))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn load_password(username: &str, server_url: &str) -> Result<String, String> {
    let account = keyring_account(username, server_url);
    let entry = keyring::Entry::new(KEYRING_SERVICE, &account)
        .map_err(|e| format!("Error accediendo al llavero del sistema: {e}"))?;
    entry
        .get_password()
        .map_err(|e| format!("No se encontró la contraseña en el llavero: {e}"))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn delete_password(username: &str, server_url: &str) -> Result<(), String> {
    let account = keyring_account(username, server_url);
    let entry = keyring::Entry::new(KEYRING_SERVICE, &account)
        .map_err(|e| format!("Error accediendo al llavero del sistema: {e}"))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Error eliminando credencial del llavero: {e}")),
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn keyring_account(username: &str, server_url: &str) -> String {
    format!("{username}@{server_url}")
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn store_music_req_api_key(server_url: &str, api_key: &str) -> Result<(), String> {
    let account = format!("music-req@{server_url}");
    let entry = keyring::Entry::new(KEYRING_SERVICE, &account)
        .map_err(|e| format!("Error accediendo al llavero del sistema: {e}"))?;
    if api_key.trim().is_empty() {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("Error eliminando clave de music-req del llavero: {e}")),
        }
    } else {
        entry
            .set_password(api_key.trim())
            .map_err(|e| format!("No se pudo guardar la API key en el llavero: {e}"))
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn load_music_req_api_key(server_url: &str) -> Option<String> {
    let account = format!("music-req@{server_url}");
    let entry = keyring::Entry::new(KEYRING_SERVICE, &account).ok()?;
    entry.get_password().ok().filter(|s| !s.trim().is_empty())
}

// Mobile sandbox fallback until Android Keystore Kotlin plugin is linked in Phase 2
#[cfg(any(target_os = "android", target_os = "ios"))]
fn mobile_secrets_path() -> Result<PathBuf, String> {
    Ok(config_dir()?.join(".secrets.json"))
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn load_mobile_secrets() -> std::collections::HashMap<String, String> {
    let Ok(path) = mobile_secrets_path() else {
        return std::collections::HashMap::new();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return std::collections::HashMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn save_mobile_secrets(map: &std::collections::HashMap<String, String>) -> Result<(), String> {
    let path = mobile_secrets_path()?;
    let raw = serde_json::to_string(map).map_err(|e| format!("Error guardando secreto: {e}"))?;
    fs::write(&path, raw).map_err(|e| format!("Error escribiendo secreto: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn store_password(username: &str, server_url: &str, password: &str) -> Result<(), String> {
    let mut map = load_mobile_secrets();
    map.insert(format!("{username}@{server_url}"), password.to_string());
    save_mobile_secrets(&map)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn load_password(username: &str, server_url: &str) -> Result<String, String> {
    load_mobile_secrets()
        .get(&format!("{username}@{server_url}"))
        .cloned()
        .ok_or_else(|| "No se encontró la contraseña guardada".to_string())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn delete_password(username: &str, server_url: &str) -> Result<(), String> {
    let mut map = load_mobile_secrets();
    map.remove(&format!("{username}@{server_url}"));
    save_mobile_secrets(&map)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn store_music_req_api_key(server_url: &str, api_key: &str) -> Result<(), String> {
    let mut map = load_mobile_secrets();
    let key = format!("music-req@{server_url}");
    if api_key.trim().is_empty() {
        map.remove(&key);
    } else {
        map.insert(key, api_key.trim().to_string());
    }
    save_mobile_secrets(&map)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn load_music_req_api_key(server_url: &str) -> Option<String> {
    load_mobile_secrets()
        .get(&format!("music-req@{server_url}"))
        .cloned()
        .filter(|s| !s.trim().is_empty())
}

pub fn normalize_server_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("La URL del servidor no puede estar vacía".to_string());
    }
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        Ok(format!("http://{trimmed}"))
    } else {
        Ok(trimmed.to_string())
    }
}

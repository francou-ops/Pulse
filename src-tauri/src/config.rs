use crate::models::AppConfig;
use std::fs;
use std::path::PathBuf;

const KEYRING_SERVICE: &str = "com.pulse.music";

pub fn config_dir() -> Result<PathBuf, String> {
    let base = dirs::config_dir()
        .ok_or_else(|| "No se pudo determinar el directorio de configuración del sistema".to_string())?;
    let dir = base.join("com.pulse.music");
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

/// Store password exclusively in the native OS keyring (macOS Keychain / Linux Secret Service).
pub fn store_password(username: &str, server_url: &str, password: &str) -> Result<(), String> {
    let account = keyring_account(username, server_url);
    let entry = keyring::Entry::new(KEYRING_SERVICE, &account)
        .map_err(|e| format!("Error accediendo al llavero del sistema: {e}"))?;
    entry
        .set_password(password)
        .map_err(|e| format!("No se pudo guardar la contraseña en el llavero: {e}"))
}

pub fn load_password(username: &str, server_url: &str) -> Result<String, String> {
    let account = keyring_account(username, server_url);
    let entry = keyring::Entry::new(KEYRING_SERVICE, &account)
        .map_err(|e| format!("Error accediendo al llavero del sistema: {e}"))?;
    entry
        .get_password()
        .map_err(|e| format!("No se encontró la contraseña en el llavero: {e}"))
}

pub fn delete_password(username: &str, server_url: &str) -> Result<(), String> {
    let account = keyring_account(username, server_url);
    let entry = keyring::Entry::new(KEYRING_SERVICE, &account)
        .map_err(|e| format!("Error accediendo al llavero del sistema: {e}"))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Error eliminando credencial del llavero: {e}")),
    }
}

fn keyring_account(username: &str, server_url: &str) -> String {
    format!("{username}@{server_url}")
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

pub fn load_music_req_api_key(server_url: &str) -> Option<String> {
    let account = format!("music-req@{server_url}");
    let entry = keyring::Entry::new(KEYRING_SERVICE, &account).ok()?;
    entry.get_password().ok().filter(|s| !s.trim().is_empty())
}

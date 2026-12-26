use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::models::{Song, StreamingQuality};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadedTrack {
    pub song: Song,
    pub quality: StreamingQuality,
    pub quality_label: String,
    pub size_bytes: u64,
    pub downloaded_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct DownloadIndex {
    #[serde(default)]
    generations: HashMap<String, u64>,
    tracks: HashMap<String, DownloadedTrack>,
}

pub struct DownloadStore {
    dir: PathBuf,
    index_path: PathBuf,
    index: Mutex<DownloadIndex>,
}

impl DownloadStore {
    pub fn new(base_dir: PathBuf) -> Self {
        let dir = base_dir.join("downloads");
        let _ = fs::create_dir_all(&dir);
        let index_path = dir.join("index.json");
        let index = fs::read_to_string(&index_path)
            .ok()
            .and_then(|s| serde_json::from_str::<DownloadIndex>(&s).ok())
            .unwrap_or_default();
        Self {
            dir,
            index_path,
            index: Mutex::new(index),
        }
    }

    fn file_path(&self, index: &DownloadIndex, song_id: &str) -> PathBuf {
        if let Some(generation) = index.generations.get(song_id) {
            return self.dir.join(format!(
                "{:x}.{generation}.audio",
                Sha256::digest(song_id.as_bytes())
            ));
        }
        // Legacy files from 0.3.22.

        let safe_id: String = song_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.dir.join(format!("{safe_id}.audio"))
    }

    fn persist(&self, index: &DownloadIndex) -> Result<(), String> {
        let json = serde_json::to_string_pretty(index)
            .map_err(|e| format!("Error serializando índice de descargas: {e}"))?;
        let tmp = self.dir.join("index.tmp");
        fs::write(&tmp, json)
            .and_then(|_| fs::rename(tmp, &self.index_path))
            .map_err(|e| format!("Error guardando índice de descargas: {e}"))
    }

    pub fn list(&self) -> Vec<DownloadedTrack> {
        let guard = self.index.lock().unwrap();
        let mut items: Vec<DownloadedTrack> = guard
            .tracks
            .values()
            .filter(|t| self.file_path(&guard, &t.song.id).exists())
            .cloned()
            .collect();
        items.sort_by(|a, b| b.downloaded_at.cmp(&a.downloaded_at));
        items
    }

    pub fn get(&self, song_id: &str) -> Option<DownloadedTrack> {
        let guard = self.index.lock().unwrap();
        let track = guard.tracks.get(song_id)?.clone();
        if self.file_path(&guard, song_id).exists() {
            Some(track)
        } else {
            None
        }
    }

    pub fn open_track(&self, song_id: &str) -> Option<(fs::File, DownloadedTrack)> {
        let guard = self.index.lock().ok()?;
        let track = guard.tracks.get(song_id)?.clone();
        let file = fs::File::open(self.file_path(&guard, song_id)).ok()?;
        (file.metadata().ok()?.len() == track.size_bytes).then_some((file, track))
    }

    pub fn read_bytes(&self, song_id: &str) -> Option<(Vec<u8>, DownloadedTrack)> {
        let guard = self.index.lock().ok()?;
        let track = guard.tracks.get(song_id)?.clone();
        let bytes = fs::read(self.file_path(&guard, song_id)).ok()?;
        if bytes.len() as u64 != track.size_bytes {
            return None;
        }
        Some((bytes, track))
    }

    pub fn save_track(
        &self,
        song: Song,
        quality: StreamingQuality,
        bytes: &[u8],
    ) -> Result<DownloadedTrack, String> {
        self.commit_track(song, quality, bytes.len() as u64, |path| {
            fs::write(path, bytes).map_err(|e| format!("Error escribiendo archivo offline: {e}"))
        })
    }

    pub fn stage_download(&self) -> Result<tempfile::NamedTempFile, String> {
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        tempfile::Builder::new().prefix(".pulse-download-").tempfile_in(&self.dir).map_err(|e| e.to_string())
    }

    pub fn save_staged(
        &self,
        song: Song,
        quality: StreamingQuality,
        file: tempfile::NamedTempFile,
    ) -> Result<DownloadedTrack, String> {
        let size = file.as_file().metadata().map_err(|e| e.to_string())?.len();
        self.commit_track(song, quality, size, |path| {
            file.persist(path).map(|_| ()).map_err(|error| error.to_string())
        })
    }

    fn commit_track(
        &self,
        song: Song,
        quality: StreamingQuality,
        size_bytes: u64,
        write: impl FnOnce(&std::path::Path) -> Result<(), String>,
    ) -> Result<DownloadedTrack, String> {
        let _ = fs::create_dir_all(&self.dir);
        let mut guard = self.index.lock().map_err(|_| "Índice bloqueado")?;
        let old = guard
            .tracks
            .contains_key(&song.id)
            .then(|| self.file_path(&guard, &song.id));
        let mut next = guard.clone();
        next.generations.insert(song.id.clone(), rand::random());
        let path = self.file_path(&next, &song.id);
        write(&path)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let track = DownloadedTrack {
            song: song.clone(),
            quality_label: quality.display_label().to_string(),
            quality,
            size_bytes,
            downloaded_at: now,
        };
        next.tracks.insert(song.id, track.clone());
        if let Err(error) = self.persist(&next) {
            let _ = fs::remove_file(path);
            return Err(error);
        }
        *guard = next;
        if let Some(old) = old {
            let _ = fs::remove_file(old);
        }
        Ok(track)
    }

    pub fn delete(&self, song_id: &str) -> Result<(), String> {
        let mut guard = self.index.lock().unwrap();
        let mut next = guard.clone();
        if next.tracks.remove(song_id).is_none() {
            return Ok(());
        }
        let path = self.file_path(&guard, song_id);
        next.generations.remove(song_id);
        self.persist(&next)?;
        *guard = next;
        let _ = fs::remove_file(path);
        Ok(())
    }

    pub fn clear(&self) -> Result<(), String> {
        let mut guard = self.index.lock().unwrap();
        self.persist(&DownloadIndex::default())?;
        for id in guard.tracks.keys() {
            let _ = fs::remove_file(self.file_path(&guard, id));
        }
        *guard = DownloadIndex::default();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> Song {
        serde_json::from_value(serde_json::json!({
            "id":id,"title":"Pulse","album":"A","artist":"B","duration":10,"starred":false
        }))
        .unwrap()
    }

    #[test]
    fn colliding_ids_replace_restart_and_delete() {
        let base = std::env::temp_dir().join(format!("pulse-{}", rand::random::<u64>()));
        let store = DownloadStore::new(base.clone());
        let save = |id, bytes: &[u8]| {
            store
                .save_track(track(id), StreamingQuality::Original, bytes)
                .unwrap()
        };
        save("../a", b"one");
        save("___a", b"two");
        save("../a", b"three");
        let reopened = DownloadStore::new(base.clone());
        assert_eq!(reopened.read_bytes("../a").unwrap().0, b"three");
        reopened.delete("../a").unwrap();
        assert_eq!(reopened.read_bytes("___a").unwrap().0, b"two");
        assert!(reopened.read_bytes("../a").is_none());
        reopened.clear().unwrap();
        assert!(DownloadStore::new(base.clone()).list().is_empty());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn failed_index_commit_keeps_previous_audio() {
        let base = std::env::temp_dir().join(format!("pulse-{}", rand::random::<u64>()));
        let store = DownloadStore::new(base.clone());
        store
            .save_track(track("a"), StreamingQuality::Original, b"one")
            .unwrap();
        fs::create_dir(store.dir.join("index.tmp")).unwrap();
        assert!(store
            .save_track(track("a"), StreamingQuality::Original, b"two")
            .is_err());
        assert_eq!(store.read_bytes("a").unwrap().0, b"one");
        fs::remove_dir_all(base).unwrap();
    }
}

use crate::models::Song;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Serialize, Deserialize)]
pub struct Server {
    pub provider: String,
    pub url: String,
    pub user: String,
}

#[derive(Serialize, Deserialize)]
pub struct Playback {
    pub queue: Vec<Song>,
    pub index: usize,
    pub position: f64,
    #[serde(default)]
    pub offline_only: bool,
    #[serde(default)]
    pub stream_only: bool,
}

pub struct Session(Connection);

impl Session {
    pub fn open(root: &Path) -> anyhow::Result<Self> {
        std::fs::create_dir_all(root)?;
        let db = Connection::open(root.join("session.sqlite"))?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS session (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )?;
        Ok(Self(db))
    }

    pub fn get<T: serde::de::DeserializeOwned>(&self, key: &str) -> anyhow::Result<Option<T>> {
        let json: Option<String> = self
            .0
            .query_row("SELECT value FROM session WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()?;
        json.map(|text| serde_json::from_str(&text).map_err(Into::into))
            .transpose()
    }

    pub fn remove(&self, key: &str) -> anyhow::Result<()> {
        self.0.execute("DELETE FROM session WHERE key=?1", [key])?;
        Ok(())
    }

    pub fn set(&self, key: &str, value: &impl Serialize) -> anyhow::Result<()> {
        let json = serde_json::to_string(value)?;
        self.0.execute(
            "INSERT INTO session(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, json],
        )?;
        Ok(())
    }
}

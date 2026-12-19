//! Settings persisted as one JSON blob in SQLite (kv table). Local only.
use crate::{filesystem, AppError, AppResult};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub selected_version: Option<String>,
    pub player_name: String,
    pub java_path: String,
    pub ram_mb: u32,
    pub jvm_args: String,
    pub game_dir: String,
    pub language: String,
    pub animations: bool,
    pub background_effects: bool,
    /// "keep" | "minimize" | "close"
    pub on_launch: String,
    /// "fps" | "balanced" | "lowmem" | "custom"
    pub perf_profile: String,
    pub high_priority: bool,
    /// Azure app (client) ID for Microsoft sign-in. Public identifier, not a secret.
    pub ms_client_id: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            selected_version: None,
            player_name: "Player".into(),
            java_path: String::new(),
            ram_mb: 4096,
            jvm_args: String::new(),
            game_dir: String::new(),
            language: "en".into(),
            animations: true,
            background_effects: true,
            on_launch: "keep".into(),
            perf_profile: "fps".into(),
            high_priority: true,
            ms_client_id: String::new(),
        }
    }
}

impl Settings {
    /// Clamp/validate so a bad value from the UI can never reach the launch command line.
    pub fn sanitized(mut self) -> Settings {
        self.ram_mb = self.ram_mb.clamp(512, 65536);
        self.player_name = self.player_name.trim().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(16).collect();
        if self.player_name.len() < 3 {
            self.player_name = "Player".into();
        }
        if !matches!(self.on_launch.as_str(), "keep" | "minimize" | "close") {
            self.on_launch = "keep".into();
        }
        let id = self.ms_client_id.trim().to_ascii_lowercase();
        self.ms_client_id = if id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') { id } else { String::new() };
        if !matches!(self.perf_profile.as_str(), "fps" | "balanced" | "lowmem" | "custom") {
            self.perf_profile = "fps".into();
        }
        self
    }
}

pub(crate) fn open_db_at(path: &Path) -> AppResult<Connection> {
    let c = Connection::open(path)?;
    c.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;
         CREATE TABLE IF NOT EXISTS kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    )?;
    Ok(c)
}

pub(crate) fn db_path() -> AppResult<PathBuf> {
    Ok(filesystem::data_root()?.join("spy.db"))
}

pub fn load_from(path: &Path) -> AppResult<Settings> {
    let c = open_db_at(path)?;
    let v: Option<String> = c.query_row("SELECT value FROM kv WHERE key='settings'", [], |r| r.get(0)).ok();
    Ok(match v {
        Some(json) => serde_json::from_str(&json).unwrap_or_default(),
        None => Settings::default(),
    })
}

pub fn save_to(path: &Path, s: &Settings) -> AppResult<Settings> {
    let s = s.clone().sanitized();
    let c = open_db_at(path)?;
    c.execute(
        "INSERT INTO kv(key,value) VALUES('settings',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![serde_json::to_string(&s)?],
    )?;
    Ok(s)
}

pub fn load() -> AppResult<Settings> {
    load_from(&db_path()?)
}

pub fn resolve_game_dir(s: &Settings) -> AppResult<PathBuf> {
    if s.game_dir.trim().is_empty() {
        filesystem::default_game_dir()
    } else {
        Ok(PathBuf::from(s.game_dir.trim()))
    }
}

pub mod commands {
    use super::*;

    #[tauri::command]
    pub fn get_settings() -> AppResult<Settings> {
        load()
    }

    #[tauri::command]
    pub fn save_settings(settings: Settings) -> AppResult<Settings> {
        save_to(&db_path()?, &settings)
    }
}

#[allow(dead_code)]
fn _assert_err_used(_: AppError) {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_and_sanitize() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("t.db");
        assert_eq!(load_from(&p).unwrap(), Settings::default());
        let mut s = Settings::default();
        s.ram_mb = 1;
        s.player_name = "a b!".into();
        s.on_launch = "rm -rf".into();
        let saved = save_to(&p, &s).unwrap();
        assert_eq!(saved.ram_mb, 512);
        assert_eq!(saved.player_name, "Player");
        assert_eq!(saved.on_launch, "keep");
        assert_eq!(load_from(&p).unwrap(), saved);
    }
}

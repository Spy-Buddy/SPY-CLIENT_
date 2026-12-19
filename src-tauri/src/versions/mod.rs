//! Official Mojang version manifest, fetched dynamically and cached on disk. Nothing hardcoded.
use crate::{filesystem, settings, AppResult};
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime};

const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const CACHE_TTL: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub release_time: String,
    #[serde(default)]
    pub sha1: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Latest {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub latest: Latest,
    pub versions: Vec<VersionEntry>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionList {
    pub manifest: Manifest,
    /// "network" | "cache" | "stale-cache" (offline fallback)
    pub source: String,
}

fn cache_fresh(p: &std::path::Path) -> bool {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .map(|age| age < CACHE_TTL)
        .unwrap_or(false)
}

pub async fn get_manifest(force: bool) -> AppResult<VersionList> {
    let cache = filesystem::cache_dir()?.join("version_manifest_v2.json");
    if !force && cache_fresh(&cache) {
        if let Ok(m) = serde_json::from_slice::<Manifest>(&std::fs::read(&cache)?) {
            return Ok(VersionList { manifest: m, source: "cache".into() });
        }
    }
    let client = reqwest::Client::builder().timeout(Duration::from_secs(15)).build()?;
    match client.get(MANIFEST_URL).send().await.and_then(|r| r.error_for_status()) {
        Ok(resp) => {
            let bytes = resp.bytes().await?;
            let m: Manifest = serde_json::from_slice(&bytes)?;
            std::fs::write(&cache, &bytes)?;
            Ok(VersionList { manifest: m, source: "network".into() })
        }
        Err(e) => {
            // Offline: fall back to whatever we cached last time rather than failing.
            if let Ok(bytes) = std::fs::read(&cache) {
                if let Ok(m) = serde_json::from_slice::<Manifest>(&bytes) {
                    return Ok(VersionList { manifest: m, source: "stale-cache".into() });
                }
            }
            Err(e.into())
        }
    }
}

/// Versions that have a completed install marker in the game directory.
pub fn installed(game_dir: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(game_dir.join("versions")) {
        for e in rd.flatten() {
            let id = e.file_name().to_string_lossy().to_string();
            if crate::minecraft::profile::is_installed(game_dir, &id) { out.push(id); }
        }
    }
    out.sort();
    out
}

pub mod commands {
    use super::*;

    #[tauri::command]
    pub async fn fetch_versions(force: Option<bool>) -> AppResult<VersionList> {
        get_manifest(force.unwrap_or(false)).await
    }

    #[tauri::command]
    pub fn installed_versions() -> AppResult<Vec<String>> {
        let s = settings::load()?;
        Ok(installed(&settings::resolve_game_dir(&s)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_manifest_shape() {
        let j = r#"{"latest":{"release":"1.21.11","snapshot":"x"},"versions":[{"id":"1.21.11","type":"release","url":"u","time":"t","releaseTime":"2025-12-09T00:00:00+00:00","sha1":"s","complianceLevel":1}]}"#;
        let m: Manifest = serde_json::from_str(j).unwrap();
        assert_eq!(m.versions[0].kind, "release");
    }
    #[test]
    fn installed_needs_json_and_jar() {
        let d = tempfile::tempdir().unwrap();
        let v = d.path().join("versions/1.21.11");
        std::fs::create_dir_all(&v).unwrap();
        std::fs::write(v.join("1.21.11.json"), "{}").unwrap();
        assert!(installed(d.path()).is_empty());
        std::fs::write(v.join("1.21.11.jar"), "").unwrap();
        assert_eq!(installed(d.path()), vec!["1.21.11"]);
    }
}

//! Mod loader installs. Fabric/Quilt: official meta APIs, no code executed.
//! Forge/NeoForge: their official installer jar must be run (hash-checked, user-initiated).
use super::download::*;
use super::install::{install, Progress};
use super::model::VersionJson;
use super::profile::is_installed;
use super::rules::plan_libraries;
use crate::{filesystem, launcher, settings, AppError, AppResult};
use futures_util::{stream, StreamExt};
use serde_json::Value;
use std::path::Path;
use tauri::{AppHandle, Emitter};

fn safe_token(s: &str) -> AppResult<()> {
    if !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+')) { Ok(()) }
    else { Err(AppError::Msg(format!("invalid version string: {s}"))) }
}

fn meta_base(kind: &str) -> AppResult<&'static str> {
    match kind {
        "fabric" => Ok("https://meta.fabricmc.net/v2/versions/loader"),
        "quilt" => Ok("https://meta.quiltmc.org/v3/versions/loader"),
        _ => Err(AppError::Msg(format!("unknown loader: {kind}"))),
    }
}

/// Newest stable loader from a Fabric/Quilt "versions/loader/<mc>" response.
pub fn pick_loader_version(list: &Value) -> Option<String> {
    let arr = list.as_array()?;
    let ok = |e: &&Value| e["loader"]["stable"].as_bool().unwrap_or_else(|| !e["loader"]["version"].as_str().unwrap_or("").contains('-'));
    arr.iter().find(ok).or_else(|| arr.first()).and_then(|e| e["loader"]["version"].as_str()).map(String::from)
}

pub fn forge_versions(promos: &Value, mc: &str) -> Vec<String> {
    let mut out = vec![];
    for suffix in ["recommended", "latest"] {
        if let Some(v) = promos["promos"][format!("{mc}-{suffix}")].as_str() {
            if !out.contains(&v.to_string()) { out.push(v.to_string()); }
        }
    }
    out
}

/// NeoForge versions are "<minor>.<patch>.<build>" for Minecraft 1.<minor>.<patch>.
pub fn neoforge_versions(xml: &str, mc: &str) -> Vec<String> {
    let p: Vec<&str> = mc.split('.').collect();
    if p.len() < 2 || p[0] != "1" { return vec![]; }
    let prefix = format!("{}.{}.", p[1], p.get(2).copied().unwrap_or("0"));
    let mut v: Vec<String> = xml.split("<version>").skip(1).filter_map(|s| s.split("</version>").next()).filter(|s| s.starts_with(&prefix)).map(String::from).collect();
    v.reverse();
    // stable builds first
    v.sort_by_key(|s| s.contains("beta") || s.contains("alpha"));
    v
}

pub fn installer_url(kind: &str, mc: &str, ver: &str) -> String {
    match kind {
        "forge" => format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{mc}-{ver}/forge-{mc}-{ver}-installer.jar"),
        _ => format!("https://maven.neoforged.net/releases/net/neoforged/neoforge/{ver}/neoforge-{ver}-installer.jar"),
    }
}

pub async fn list_versions(kind: &str, mc: &str) -> AppResult<Vec<String>> {
    safe_token(mc)?;
    let c = http_client()?;
    match kind {
        "fabric" | "quilt" => {
            let v: Value = c.get(format!("{}/{mc}", meta_base(kind)?)).send().await?.error_for_status()?.json().await?;
            Ok(v.as_array().map(|a| a.iter().filter_map(|e| e["loader"]["version"].as_str().map(String::from)).collect()).unwrap_or_default())
        }
        "forge" => {
            let v: Value = c.get("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json").send().await?.error_for_status()?.json().await?;
            Ok(forge_versions(&v, mc))
        }
        "neoforge" => {
            let x = c.get("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml").send().await?.error_for_status()?.text().await?;
            Ok(neoforge_versions(&x, mc))
        }
        _ => Err(AppError::Msg(format!("unknown loader: {kind}"))),
    }
}

pub async fn install_loader(app: &AppHandle, kind: &str, mc: &str, version: Option<String>) -> AppResult<String> {
    safe_token(mc)?;
    if let Some(v) = &version { safe_token(v)?; }
    let s = settings::load()?;
    let gd = settings::resolve_game_dir(&s)?;
    if !is_installed(&gd, mc) { install(app, mc).await?; }
    match kind {
        "fabric" | "quilt" => install_meta_loader(app, kind, mc, version, &gd).await,
        "forge" | "neoforge" => install_with_installer(app, kind, mc, version, &gd).await,
        _ => Err(AppError::Msg(format!("unknown loader: {kind}"))),
    }
}

async fn install_meta_loader(app: &AppHandle, kind: &str, mc: &str, version: Option<String>, gd: &Path) -> AppResult<String> {
    let c = http_client()?;
    let base = meta_base(kind)?;
    let loader = match version {
        Some(v) => v,
        None => {
            let list: Value = c.get(format!("{base}/{mc}")).send().await?.error_for_status()?.json().await?;
            pick_loader_version(&list).ok_or_else(|| AppError::Msg(format!("{kind} has no loader for Minecraft {mc}.")))?
        }
    };
    safe_token(&loader)?;
    let bytes = c.get(format!("{base}/{mc}/{loader}/profile/json")).send().await?.error_for_status()?.bytes().await?;
    let v: VersionJson = serde_json::from_slice(&bytes)?;
    if v.inherits_from.as_deref() != Some(mc) { return Err(AppError::Msg("loader profile does not match the Minecraft version".into())); }
    let id = filesystem::sanitize_id(&v.id);
    let plan = plan_libraries(&v, gd)?;
    let total = plan.downloads.len();
    let emit = |done: usize| { let _ = app.emit("install-progress", Progress { version: id.clone(), stage: "loader".into(), done, total }); };
    emit(0);
    let mut results = Box::pin(stream::iter(plan.downloads).map(|j| { let c = c.clone(); async move { fetch_verified(&c, &j.url, &j.dest, &j.sha1).await } }).buffer_unordered(6));
    let mut done = 0;
    while let Some(r) = results.next().await { r?; done += 1; emit(done); }
    let dir = gd.join("versions").join(&id);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(format!("{id}.json")), &bytes)?;
    let _ = app.emit("install-progress", Progress { version: id.clone(), stage: "done".into(), done: total, total });
    Ok(id)
}

async fn install_with_installer(app: &AppHandle, kind: &str, mc: &str, version: Option<String>, gd: &Path) -> AppResult<String> {
    let ver = match version {
        Some(v) => v,
        None => list_versions(kind, mc).await?.into_iter().next().ok_or_else(|| AppError::Msg(format!("{kind} has no build for Minecraft {mc}.")))?,
    };
    safe_token(&ver)?;
    let url = installer_url(kind, mc, &ver);
    let cache = filesystem::cache_dir()?.join("installers");
    let jar = cache.join(format!("{kind}-{mc}-{ver}-installer.jar"));
    let c = http_client()?;
    let _ = app.emit("install-progress", Progress { version: format!("{kind} {ver}"), stage: "installer".into(), done: 0, total: 1 });
    fetch_verified(&c, &url, &jar, "").await?; // hash from the maven repository's .sha1
    let before: std::collections::HashSet<String> = std::fs::read_dir(gd.join("versions")).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
    // Older installers insist on a launcher_profiles.json.
    let lp = gd.join("launcher_profiles.json");
    if !lp.exists() { std::fs::write(&lp, r#"{"profiles":{},"version":3}"#)?; }
    let p = launcher::prepare(mc)?;
    let (java, gd2, jar2) = (p.java.clone(), gd.to_path_buf(), jar.clone());
    let _ = app.emit("install-progress", Progress { version: format!("{kind} {ver}"), stage: "running installer".into(), done: 0, total: 1 });
    let out = tokio::task::spawn_blocking(move || {
        let mut cmd = std::process::Command::new(java);
        cmd.arg("-jar").arg(jar2).arg("--installClient").arg(&gd2);
        filesystem::no_window(&mut cmd).output()
    }).await.map_err(|e| AppError::Msg(e.to_string()))??;
    if !out.status.success() {
        let tail: Vec<String> = String::from_utf8_lossy(&out.stderr).lines().rev().take(6).map(String::from).collect();
        return Err(AppError::Msg(format!("The {kind} installer failed: {}", tail.into_iter().rev().collect::<Vec<_>>().join(" | "))));
    }
    let after = std::fs::read_dir(gd.join("versions"))?.flatten().map(|e| e.file_name().to_string_lossy().to_string());
    let id = after.filter(|n| !before.contains(n)).find(|n| n.contains(kind)).or_else(|| {
        std::fs::read_dir(gd.join("versions")).ok()?.flatten().map(|e| e.file_name().to_string_lossy().to_string()).find(|n| n.contains(&ver))
    }).ok_or_else(|| AppError::Msg("The installer finished but no new profile was found.".into()))?;
    let _ = app.emit("install-progress", Progress { version: id.clone(), stage: "done".into(), done: 1, total: 1 });
    Ok(id)
}

pub mod commands {
    use super::*;

    #[tauri::command]
    pub async fn list_loader_versions(kind: String, mc: String) -> AppResult<Vec<String>> { list_versions(&kind, &mc).await }

    #[tauri::command]
    pub async fn install_loader_cmd(app: AppHandle, kind: String, mc: String, version: Option<String>) -> AppResult<String> {
        install_loader(&app, &kind, &mc, version).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn picks_stable_fabric_loader() {
        let l = json!([{"loader":{"version":"0.17.0-beta.1","stable":false}},{"loader":{"version":"0.16.14","stable":true}}]);
        assert_eq!(pick_loader_version(&l).unwrap(), "0.16.14");
        let q = json!([{"loader":{"version":"0.28.0-beta.2"}},{"loader":{"version":"0.27.1"}}]);
        assert_eq!(pick_loader_version(&q).unwrap(), "0.27.1");
        assert!(pick_loader_version(&json!([])).is_none());
    }
    #[test]
    fn forge_promotions() {
        let p = json!({"promos":{"1.21.1-latest":"52.0.40","1.21.1-recommended":"52.0.2","1.20.1-latest":"47.4.0"}});
        assert_eq!(forge_versions(&p, "1.21.1"), vec!["52.0.2", "52.0.40"]);
        assert!(forge_versions(&p, "1.99").is_empty());
    }
    #[test]
    fn neoforge_mapping() {
        let x = "<versions><version>21.1.5</version><version>21.1.172</version><version>21.4.0-beta</version><version>21.4.100</version></versions>";
        assert_eq!(neoforge_versions(x, "1.21.1"), vec!["21.1.172", "21.1.5"]);
        assert_eq!(neoforge_versions(x, "1.21.4"), vec!["21.4.100", "21.4.0-beta"]);
        assert!(neoforge_versions(x, "26.1").is_empty());
    }
    #[test]
    fn installer_urls_are_official() {
        for (k, v) in [("forge", "52.0.2"), ("neoforge", "21.1.172")] {
            assert!(super::super::rules::check_url(&installer_url(k, "1.21.1", v)).is_ok());
        }
        assert!(safe_token("../x").is_err() && safe_token("1.21.1").is_ok());
    }
}

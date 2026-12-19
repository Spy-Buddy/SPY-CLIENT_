use super::download::*;
use super::model::*;
use super::rules::*;
use crate::{filesystem, settings, versions, AppError, AppResult};
use futures_util::{stream, StreamExt};
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

static BUSY: AtomicBool = AtomicBool::new(false);
struct BusyGuard;
impl Drop for BusyGuard {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub version: String,
    pub stage: String,
    pub done: usize,
    pub total: usize,
}

pub fn read_version_json(game_dir: &Path, id: &str) -> AppResult<VersionJson> {
    let sid = filesystem::sanitize_id(id);
    let p = game_dir.join("versions").join(&sid).join(format!("{sid}.json"));
    let bytes = std::fs::read(&p).map_err(|_| AppError::Msg(format!("{id} is not installed")))?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub async fn install(app: &AppHandle, id: &str) -> AppResult<()> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err(AppError::Msg("Another installation is already running.".into()));
    }
    let _guard = BusyGuard;
    let emit = |stage: &str, done: usize, total: usize| {
        let _ = app.emit("install-progress", Progress { version: id.into(), stage: stage.into(), done, total });
    };

    let s = settings::load()?;
    let gd = settings::resolve_game_dir(&s)?;
    let sid = filesystem::sanitize_id(id);
    emit("metadata", 0, 1);

    let list = versions::get_manifest(false).await?;
    let entry = list.manifest.versions.iter().find(|v| v.id == id).cloned()
        .ok_or_else(|| AppError::Msg(format!("{id} is not in Mojang's version list")))?;

    let client = http_client()?;
    let tmp_json = filesystem::cache_dir()?.join(format!("{sid}.version.json"));
    fetch_verified(&client, &entry.url, &tmp_json, &entry.sha1).await?;
    let v: VersionJson = serde_json::from_slice(&std::fs::read(&tmp_json)?)?;
    if v.inherits_from.is_some() {
        return Err(AppError::Msg("Loader profiles (Fabric/Forge) are installed by the mod manager in Stage 3.".into()));
    }

    let vdir = gd.join("versions").join(&sid);
    let plan = plan_libraries(&v, &gd)?;
    let mut jobs = vec![Job { url: v.downloads.client.url.clone(), sha1: v.downloads.client.sha1.clone(), dest: vdir.join(format!("{sid}.jar")) }];
    jobs.extend(plan.downloads.iter().cloned());

    let idx_dest = gd.join("assets").join("indexes").join(format!("{}.json", filesystem::sanitize_id(&v.asset_index.id)));
    fetch_verified(&client, &v.asset_index.url, &idx_dest, &v.asset_index.sha1).await?;
    let idx: AssetIndex = serde_json::from_slice(&std::fs::read(&idx_dest)?)?;
    let mut seen = HashSet::new();
    for obj in idx.objects.values() {
        if !valid_sha1(&obj.hash) {
            return Err(AppError::Msg("asset index contains an invalid hash".into()));
        }
        if seen.insert(obj.hash.clone()) {
            let pre = &obj.hash[..2];
            jobs.push(Job {
                url: format!("https://resources.download.minecraft.net/{pre}/{}", obj.hash),
                sha1: obj.hash.clone(),
                dest: gd.join("assets").join("objects").join(pre).join(&obj.hash),
            });
        }
    }

    let total = jobs.len();
    let done = Arc::new(AtomicUsize::new(0));
    let step = (total / 200).max(1);
    emit("download", 0, total);
    let results = stream::iter(jobs)
        .map(|j| {
            let c = client.clone();
            let done = done.clone();
            async move {
                fetch_verified(&c, &j.url, &j.dest, &j.sha1).await?;
                Ok::<usize, AppError>(done.fetch_add(1, Ordering::SeqCst) + 1)
            }
        })
        .buffer_unordered(8);
    futures_util::pin_mut!(results);
    while let Some(r) = results.next().await {
        let n = r?;
        if n % step == 0 || n == total {
            emit("download", n, total);
        }
    }

    emit("natives", total, total);
    for jar in &plan.native_jars {
        extract_natives(jar, &vdir.join("natives"))?;
    }
    // The version JSON is written last: its presence marks a complete install.
    std::fs::copy(&tmp_json, vdir.join(format!("{sid}.json")))?;
    let _ = std::fs::remove_file(&tmp_json);
    emit("done", total, total);
    Ok(())
}

/// Extract only native libraries (flattened, traversal-safe) from a legacy natives jar.
pub fn extract_natives(jar: &Path, out: &Path) -> AppResult<usize> {
    std::fs::create_dir_all(out)?;
    let mut z = zip::ZipArchive::new(std::fs::File::open(jar)?).map_err(|e| AppError::Msg(e.to_string()))?;
    let mut n = 0;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| AppError::Msg(e.to_string()))?;
        if e.is_dir() { continue; }
        let Some(name) = e.enclosed_name() else { continue };
        if name.starts_with("META-INF") { continue; }
        let Some(file) = name.file_name().map(|f| f.to_owned()) else { continue };
        let ext = Path::new(&file).extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
        if !matches!(ext.as_str(), "dll" | "so" | "dylib" | "jnilib") { continue; }
        std::io::copy(&mut e, &mut std::fs::File::create(out.join(&file))?)?;
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn natives_extraction_is_flat_and_safe() {
        let d = tempfile::tempdir().unwrap();
        let jar = d.path().join("n.jar");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&jar).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            for name in ["lwjgl.dll", "sub/openal.dll", "META-INF/x.dll", "../evil.dll", "readme.txt"] {
                w.start_file(name, o).unwrap();
                w.write_all(b"x").unwrap();
            }
            w.finish().unwrap();
        }
        let out = d.path().join("natives");
        assert_eq!(extract_natives(&jar, &out).unwrap(), 2);
        assert!(out.join("lwjgl.dll").is_file() && out.join("openal.dll").is_file());
        assert!(!d.path().join("evil.dll").exists() && !out.join("readme.txt").exists());
    }
}

use super::rules::check_url;
use crate::{AppError, AppResult};
use sha1::{Digest, Sha1};
use std::path::Path;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

pub fn http_client() -> AppResult<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .user_agent("SPY-CLIENT/0.1")
        .build()?)
}

pub fn file_sha1(p: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha1::new();
    std::io::copy(&mut f, &mut h)?;
    Ok(hex::encode(h.finalize()))
}

pub fn valid_sha1(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Download `url` to `dest` and verify SHA-1. Existing files with a matching hash are never re-downloaded.
pub async fn fetch_verified(client: &reqwest::Client, url: &str, dest: &Path, sha1: &str) -> AppResult<()> {
    check_url(url)?;
    // Maven-hosted loader libraries often ship without a hash in metadata: use the repository's .sha1 file.
    let sha1 = if sha1.is_empty() { fetch_sidecar(client, url).await? } else { sha1.to_string() };
    if !valid_sha1(&sha1) {
        return Err(AppError::Msg(format!("missing or invalid SHA-1 for {url}")));
    }
    let want = sha1.to_ascii_lowercase();
    if dest.is_file() && file_sha1(dest).map(|h| h == want).unwrap_or(false) {
        return Ok(());
    }
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let mut last = AppError::Msg("download failed".into());
    for attempt in 0..3u64 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(600 * attempt)).await;
        }
        match try_once(client, url, dest, &want).await {
            Ok(()) => return Ok(()),
            Err(e) => last = e,
        }
    }
    Err(last)
}

pub async fn fetch_sidecar(client: &reqwest::Client, url: &str) -> AppResult<String> {
    let body = client.get(format!("{url}.sha1")).send().await?.error_for_status()?.text().await?;
    Ok(body.split_whitespace().next().unwrap_or("").to_string())
}

async fn try_once(client: &reqwest::Client, url: &str, dest: &Path, want: &str) -> AppResult<()> {
    let mut part = dest.as_os_str().to_owned();
    part.push(".part");
    let part = std::path::PathBuf::from(part);
    let mut resp = client.get(url).send().await?.error_for_status()?;
    let mut f = tokio::fs::File::create(&part).await?;
    let mut h = Sha1::new();
    while let Some(chunk) = resp.chunk().await? {
        h.update(&chunk);
        f.write_all(&chunk).await?;
    }
    f.flush().await?;
    drop(f);
    if hex::encode(h.finalize()) != want {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(AppError::Msg(format!("hash mismatch, discarded download: {url}")));
    }
    tokio::fs::rename(&part, dest).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn existing_verified_file_is_not_redownloaded() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.jar");
        std::fs::write(&p, b"hello").unwrap();
        let sha = file_sha1(&p).unwrap();
        assert_eq!(sha, "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d");
        // No network is available in tests: success proves the cache path short-circuited.
        let c = http_client().unwrap();
        fetch_verified(&c, "https://piston-data.mojang.com/x/a.jar", &p, &sha).await.unwrap();
    }

    #[tokio::test]
    async fn rejects_unofficial_host_and_bad_hash() {
        let d = tempfile::tempdir().unwrap();
        let c = http_client().unwrap();
        let p = d.path().join("b.jar");
        assert!(fetch_verified(&c, "https://example.com/b.jar", &p, &"a".repeat(40)).await.is_err());
        assert!(fetch_verified(&c, "https://piston-data.mojang.com/b.jar", &p, "nothex").await.is_err());
    }
}

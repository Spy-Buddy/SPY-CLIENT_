use crate::{filesystem::no_window, AppError, AppResult};
use std::path::{Path, PathBuf};
use std::process::Command;

/// "1.8.0_392" -> 8, "21.0.3" -> 21, "17" -> 17
pub fn parse_java_major(output: &str) -> Option<u32> {
    let after = output.split("version \"").nth(1)?;
    let v = after.split('"').next()?;
    let mut parts = v.split(|c| c == '.' || c == '_' || c == '-' || c == '+');
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 { parts.next()?.parse().ok() } else { Some(first) }
}

pub fn probe(java: &Path) -> Option<u32> {
    let mut c = Command::new(java);
    c.arg("-version");
    let out = no_window(&mut c).output().ok()?;
    parse_java_major(&String::from_utf8_lossy(&out.stderr))
}

fn exe_name() -> &'static str { if cfg!(windows) { "java.exe" } else { "java" } }

fn candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(h) = std::env::var("JAVA_HOME") { v.push(PathBuf::from(h).join("bin").join(exe_name())); }
    v.push(PathBuf::from(exe_name()));
    let mut roots: Vec<PathBuf> = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Ok(p) = std::env::var(var) {
            let p = PathBuf::from(p);
            for sub in ["Java", "Eclipse Adoptium", "Microsoft", "Zulu", "BellSoft", "Amazon Corretto", "Semeru", "Programs/Eclipse Adoptium"] { roots.push(p.join(sub)); }
        }
    }
    roots.push(PathBuf::from("/usr/lib/jvm"));
    for r in roots {
        if let Ok(rd) = std::fs::read_dir(&r) {
            for e in rd.flatten() { v.push(e.path().join("bin").join(exe_name())); }
        }
    }
    v
}

/// Pick the installed Java closest to (and not below) what the version requires.
/// Returns the launch executable (javaw on Windows) and its major version.
pub fn find_java(configured: &str, required: u32) -> AppResult<(PathBuf, u32)> {
    let configured = configured.trim();
    if !configured.is_empty() {
        let p = PathBuf::from(configured);
        let m = probe(&p).ok_or_else(|| AppError::Msg(format!("The configured Java does not run: {configured}")))?;
        if m < required { return Err(AppError::Msg(format!("This version needs Java {required}+, but the configured Java is {m}."))); }
        return Ok((p, m));
    }
    let mut best: Option<(PathBuf, u32)> = None;
    for c in candidates() {
        if let Some(m) = probe(&c) {
            if m >= required && best.as_ref().map(|b| m < b.1).unwrap_or(true) { best = Some((c, m)); }
        }
    }
    let (p, m) = best.ok_or_else(|| AppError::Msg(format!("Java {required} or newer was not found. Install Temurin {required} from adoptium.net or set the Java path in Settings.")))?;
    Ok((windowless(p), m))
}

fn windowless(p: PathBuf) -> PathBuf {
    if cfg!(windows) {
        let w = p.with_file_name("javaw.exe");
        if w.is_file() { return w; }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_versions() {
        assert_eq!(parse_java_major("openjdk version \"21.0.13.1\" 2026-11-17"), Some(21));
        assert_eq!(parse_java_major("java version \"1.8.0_392\""), Some(8));
        assert_eq!(parse_java_major("openjdk version \"17\" 2021-09-14"), Some(17));
        assert_eq!(parse_java_major("openjdk version \"22-ea\""), Some(22));
        assert_eq!(parse_java_major("garbage"), None);
    }
}

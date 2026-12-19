//! options.txt tuning. Only touches keys we manage and only for versions whose schema is known.
use crate::{AppError, AppResult};
use std::path::Path;

pub fn supported(version_id: &str) -> bool {
    let mut p = version_id.split('.');
    matches!((p.next(), p.next().and_then(|m| m.parse::<u32>().ok())), (Some("1"), Some(19..=21)))
        && version_id.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

pub fn preset(name: &str) -> Vec<(&'static str, &'static str)> {
    match name {
        "balanced" => vec![
            ("renderDistance", "12"), ("simulationDistance", "10"), ("maxFps", "260"), ("enableVsync", "false"),
            ("graphicsMode", "1"), ("particles", "1"), ("entityShadows", "true"), ("mipmapLevels", "4"),
            ("biomeBlendRadius", "2"), ("entityDistanceScaling", "1.0"), ("ao", "true"),
        ],
        _ => vec![
            ("renderDistance", "8"), ("simulationDistance", "6"), ("maxFps", "260"), ("enableVsync", "false"),
            ("graphicsMode", "0"), ("particles", "2"), ("entityShadows", "false"), ("mipmapLevels", "2"),
            ("biomeBlendRadius", "1"), ("entityDistanceScaling", "0.75"), ("ao", "false"),
        ],
    }
}

/// Replace managed keys in place, append missing ones, keep every other line untouched.
pub fn merge(existing: &str, managed: &[(&str, &str)]) -> String {
    let mut lines: Vec<String> = existing.lines().map(|l| l.to_string()).collect();
    for (k, v) in managed {
        let prefix = format!("{k}:");
        match lines.iter().position(|l| l.starts_with(&prefix)) {
            Some(i) => lines[i] = format!("{k}:{v}"),
            None => lines.push(format!("{k}:{v}")),
        }
    }
    lines.join("\n") + "\n"
}

pub fn apply(options_path: &Path, version_id: &str, name: &str) -> AppResult<Vec<String>> {
    if !supported(version_id) {
        return Err(AppError::Msg(format!("The options preset is only verified for Minecraft 1.19 to 1.21.x, not {version_id}.")));
    }
    let existing = std::fs::read_to_string(options_path).unwrap_or_default();
    let backup = options_path.with_extension("txt.spy-backup");
    if options_path.is_file() && !backup.exists() {
        std::fs::copy(options_path, &backup)?;
    }
    let p = preset(name);
    if let Some(parent) = options_path.parent() { std::fs::create_dir_all(parent)?; }
    std::fs::write(options_path, merge(&existing, &p))?;
    Ok(p.iter().map(|(k, v)| format!("{k}:{v}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn merge_preserves_other_keys() {
        let out = merge("fov:90.0\nrenderDistance:32\nlang:en_us\n", &[("renderDistance", "8"), ("maxFps", "260")]);
        assert_eq!(out, "fov:90.0\nrenderDistance:8\nlang:en_us\nmaxFps:260\n");
    }
    #[test]
    fn version_gate() {
        for v in ["1.21.11", "1.21", "1.19.4", "1.20.1"] { assert!(supported(v), "{v}"); }
        for v in ["1.18.2", "1.8.9", "26.1", "24w14a", "1.21-pre1"] { assert!(!supported(v), "{v}"); }
    }
    #[test]
    fn apply_writes_backup_once() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("options.txt");
        std::fs::write(&p, "fov:70.0\n").unwrap();
        apply(&p, "1.21.11", "fps").unwrap();
        apply(&p, "1.21.11", "fps").unwrap();
        assert_eq!(std::fs::read_to_string(d.path().join("options.txt.spy-backup")).unwrap(), "fov:70.0\n");
        assert!(std::fs::read_to_string(&p).unwrap().contains("fov:70.0"));
        assert!(apply(&p, "1.8.9", "fps").is_err());
    }
}

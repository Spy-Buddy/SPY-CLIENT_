//! Rule evaluation + library planning. Decides which files are needed on THIS machine.
use super::model::*;
use crate::{AppError, AppResult};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub fn current_os() -> &'static str {
    match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "osx",
        _ => "linux",
    }
}

fn our_arch() -> &'static str {
    if cfg!(target_pointer_width = "64") { "x86_64" } else { "x86" }
}

fn rule_applies(r: &Rule) -> bool {
    if let Some(os) = &r.os {
        if let Some(n) = &os.name {
            if n != current_os() { return false; }
        }
        if let Some(a) = &os.arch {
            if a != our_arch() { return false; }
        }
    }
    // The launcher enables no optional features (demo mode, custom resolution, quick play),
    // so any rule demanding a feature == true cannot apply.
    if let Some(f) = &r.features {
        if f.values().any(|v| *v) { return false; }
    }
    true
}

/// Mojang semantics: no rules = allowed; otherwise the last applicable rule decides; default deny.
pub fn rules_allow(rules: &[Rule]) -> bool {
    if rules.is_empty() { return true; }
    let mut allowed = false;
    for r in rules {
        if rule_applies(r) { allowed = r.action == "allow"; }
    }
    allowed
}

const ALLOWED_HOSTS: &[&str] = &[
    "piston-meta.mojang.com",
    "piston-data.mojang.com",
    "launchermeta.mojang.com",
    "launcher.mojang.com",
    "libraries.minecraft.net",
    "resources.download.minecraft.net",
    // Official mod-loader infrastructure
    "meta.fabricmc.net",
    "maven.fabricmc.net",
    "meta.quiltmc.org",
    "maven.quiltmc.org",
    "maven.minecraftforge.net",
    "files.minecraftforge.net",
    "maven.neoforged.net",
    "repo1.maven.org",
];

/// Only official Mojang hosts over HTTPS. Anything else is refused, even if metadata says otherwise.
pub fn check_url(url: &str) -> AppResult<()> {
    let rest = url.strip_prefix("https://").ok_or_else(|| AppError::Msg(format!("refusing non-HTTPS url: {url}")))?;
    let host = rest.split('/').next().unwrap_or("");
    if ALLOWED_HOSTS.contains(&host) { Ok(()) } else { Err(AppError::Msg(format!("refusing unofficial host: {host}"))) }
}

/// Relative paths from remote metadata must stay inside their folder.
pub fn safe_rel(p: &str) -> AppResult<String> {
    let bad = p.is_empty() || p.starts_with('/') || p.starts_with('\\') || p.contains(':') || p.contains('\\')
        || p.split('/').any(|c| c == ".." || c.is_empty());
    if bad { Err(AppError::Msg(format!("unsafe path in metadata: {p}"))) } else { Ok(p.to_string()) }
}

#[derive(Debug, Clone)]
pub struct Job {
    pub url: String,
    pub sha1: String,
    pub dest: PathBuf,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub downloads: Vec<Job>,
    pub classpath: Vec<PathBuf>,
    /// Legacy classifier jars whose .dll/.so files must be extracted.
    pub native_jars: Vec<PathBuf>,
}

/// "group:artifact:version[:classifier]" -> "group/path/artifact/version/artifact-version[-classifier].jar"
pub fn maven_path(name: &str) -> Option<String> {
    let name = name.split('@').next()?;
    let p: Vec<&str> = name.split(':').collect();
    if p.len() < 3 || p.iter().any(|x| x.is_empty()) { return None; }
    let (g, a, v) = (p[0].replace('.', "/"), p[1], p[2]);
    let file = match p.get(3) { Some(c) => format!("{a}-{v}-{c}.jar"), None => format!("{a}-{v}.jar") };
    Some(format!("{g}/{a}/{v}/{file}"))
}

pub fn plan_libraries(v: &VersionJson, game_dir: &Path) -> AppResult<Plan> {
    let mut plan = Plan::default();
    let mut seen = HashSet::new();
    let lib_root = game_dir.join("libraries");
    let mut add = |plan: &mut Plan, rel: String, url: &str, sha1: &str, native: bool| -> AppResult<()> {
        let rel = safe_rel(&rel)?;
        if !seen.insert(rel.clone()) { return Ok(()); }
        let dest = lib_root.join(&rel);
        // Empty URL = file produced locally by a loader installer; it must already exist.
        if !url.is_empty() { plan.downloads.push(Job { url: url.to_string(), sha1: sha1.to_string(), dest: dest.clone() }); }
        if native { plan.native_jars.push(dest) } else { plan.classpath.push(dest) }
        Ok(())
    };
    for lib in &v.libraries {
        if let Some(r) = &lib.rules {
            if !rules_allow(r) { continue; }
        }
        match &lib.downloads {
            Some(d) => {
                if let Some(a) = &d.artifact {
                    let rel = a.path.clone().or_else(|| maven_path(&lib.name)).ok_or_else(|| AppError::Msg(format!("library {} has no path", lib.name)))?;
                    add(&mut plan, rel, &a.url, &a.sha1, false)?;
                }
                if let (Some(n), Some(c)) = (&lib.natives, &d.classifiers) {
                    if let Some(cl) = n.get(current_os()) {
                        let key = cl.replace("${arch}", if cfg!(target_pointer_width = "64") { "64" } else { "32" });
                        if let Some(a) = c.get(&key) {
                            let rel = a.path.clone().ok_or_else(|| AppError::Msg(format!("native {} has no path", lib.name)))?;
                            add(&mut plan, rel, &a.url, &a.sha1, true)?;
                        }
                    }
                }
            }
            None => {
                let Some(rel) = maven_path(&lib.name) else { continue };
                let base = lib.url.clone().unwrap_or_else(|| "https://libraries.minecraft.net/".into());
                let url = format!("{}/{}", base.trim_end_matches('/'), rel);
                add(&mut plan, rel, &url, lib.sha1.as_deref().unwrap_or(""), false)?;
            }
        }
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(action: &str, os: Option<&str>, feat: Option<(&str, bool)>) -> Rule {
        Rule {
            action: action.into(),
            os: os.map(|n| OsRule { name: Some(n.into()), arch: None }),
            features: feat.map(|(k, v)| [(k.to_string(), v)].into_iter().collect()),
        }
    }

    #[test]
    fn rules_follow_mojang_semantics() {
        assert!(rules_allow(&[]));
        assert!(rules_allow(&[rule("allow", None, None)]));
        let only_other_os = if current_os() == "windows" { "osx" } else { "windows" };
        assert!(!rules_allow(&[rule("allow", Some(only_other_os), None)]));
        assert!(rules_allow(&[rule("allow", None, None), rule("disallow", Some(only_other_os), None)]));
        assert!(!rules_allow(&[rule("allow", None, Some(("is_demo_user", true)))]));
    }

    #[test]
    fn urls_are_allowlisted() {
        assert!(check_url("https://piston-data.mojang.com/v1/objects/a/client.jar").is_ok());
        assert!(check_url("https://resources.download.minecraft.net/ab/abcd").is_ok());
        assert!(check_url("http://piston-data.mojang.com/x").is_err());
        assert!(check_url("https://evil.com/piston-data.mojang.com/x").is_err());
        assert!(check_url("https://piston-data.mojang.com@evil.com/x").is_err());
    }

    #[test]
    fn maven_coordinates() {
        assert_eq!(maven_path("net.fabricmc:fabric-loader:0.16.9").unwrap(), "net/fabricmc/fabric-loader/0.16.9/fabric-loader-0.16.9.jar");
        assert_eq!(maven_path("org.lwjgl:lwjgl:3.3.3:natives-windows").unwrap(), "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-windows.jar");
        assert!(maven_path("broken").is_none());
    }

    #[test]
    fn paths_cannot_escape() {
        assert!(safe_rel("org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3.jar").is_ok());
        for bad in ["../x", "/etc/passwd", "a/../../b", "C:/x", "a\\b", "a//b", ""] {
            assert!(safe_rel(bad).is_err(), "{bad}");
        }
    }
}

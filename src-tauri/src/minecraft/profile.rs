//! Loader profiles (Fabric/Quilt/Forge/NeoForge) inherit from a vanilla version. Merge them like Mojang's launcher does.
use super::model::*;
use crate::{filesystem, AppError, AppResult};
use std::collections::HashSet;
use std::path::Path;

pub struct Resolved {
    pub version: VersionJson,
    /// Folder holding the client jar and natives (the vanilla parent for loader profiles).
    pub jar_id: String,
}

fn read(game_dir: &Path, id: &str) -> AppResult<VersionJson> {
    let sid = filesystem::sanitize_id(id);
    let p = game_dir.join("versions").join(&sid).join(format!("{sid}.json"));
    let bytes = std::fs::read(&p).map_err(|_| AppError::Msg(format!("{id} is not installed")))?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn lib_key(name: &str) -> String {
    let p: Vec<&str> = name.split('@').next().unwrap_or("").split(':').collect();
    // group:artifact[:classifier]; version is dropped so the child's newer version wins
    match p.len() { 0..=2 => name.to_string(), 3 => format!("{}:{}", p[0], p[1]), _ => format!("{}:{}:{}", p[0], p[1], p[3]) }
}

pub fn merge(parent: VersionJson, child: VersionJson) -> VersionJson {
    let mut seen = HashSet::new();
    let libraries = child.libraries.into_iter().chain(parent.libraries).filter(|l| seen.insert(lib_key(&l.name))).collect();
    let arguments = match (parent.arguments, child.arguments) {
        (None, None) => None,
        (p, c) => {
            let (p, c) = (p.unwrap_or_default(), c.unwrap_or_default());
            Some(Arguments { jvm: p.jvm.into_iter().chain(c.jvm).collect(), game: p.game.into_iter().chain(c.game).collect() })
        }
    };
    VersionJson {
        id: child.id,
        kind: if child.kind.is_empty() { parent.kind } else { child.kind },
        main_class: if child.main_class.is_empty() { parent.main_class } else { child.main_class },
        arguments,
        minecraft_arguments: child.minecraft_arguments.or(parent.minecraft_arguments),
        asset_index: if child.asset_index.id.is_empty() { parent.asset_index } else { child.asset_index },
        downloads: if child.downloads.client.url.is_empty() { parent.downloads } else { child.downloads },
        libraries,
        java_version: child.java_version.or(parent.java_version),
        inherits_from: None,
    }
}

pub fn resolve(game_dir: &Path, id: &str) -> AppResult<Resolved> {
    let child = read(game_dir, id)?;
    match child.inherits_from.clone() {
        None => Ok(Resolved { jar_id: filesystem::sanitize_id(&child.id), version: child }),
        Some(pid) => {
            let parent = read(game_dir, &pid)?;
            if parent.inherits_from.is_some() { return Err(AppError::Msg("nested loader profiles are not supported".into())); }
            Ok(Resolved { jar_id: filesystem::sanitize_id(&parent.id), version: merge(parent, child) })
        }
    }
}

/// Forge's JVM arguments reference `${version_name}.jar` (to ignore the vanilla jar on its module path).
pub fn needs_named_jar(v: &VersionJson) -> bool {
    v.arguments.as_ref().map(|a| a.jvm.iter().any(|x| matches!(x, Arg::Plain(s) if s.contains("${version_name}.jar")))).unwrap_or(false)
}

/// A profile is installed when its JSON exists and either it has its own jar or its parent does.
pub fn is_installed(game_dir: &Path, id: &str) -> bool {
    let sid = filesystem::sanitize_id(id);
    let dir = game_dir.join("versions").join(&sid);
    if !dir.join(format!("{sid}.json")).is_file() { return false; }
    if dir.join(format!("{sid}.jar")).is_file() { return true; }
    match read(game_dir, id).ok().and_then(|v| v.inherits_from) {
        Some(p) => { let ps = filesystem::sanitize_id(&p); game_dir.join("versions").join(&ps).join(format!("{ps}.jar")).is_file() }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VANILLA: &str = r#"{"id":"1.21.11","type":"release","mainClass":"net.minecraft.client.main.Main",
      "assetIndex":{"id":"27","sha1":"a","url":"u"},"downloads":{"client":{"sha1":"b","size":1,"url":"https://piston-data.mojang.com/c.jar"}},
      "javaVersion":{"majorVersion":21},
      "libraries":[{"name":"org.ow2.asm:asm:9.6","downloads":{"artifact":{"path":"org/ow2/asm/asm/9.6/asm-9.6.jar","sha1":"c","size":1,"url":"https://libraries.minecraft.net/x"}}}],
      "arguments":{"game":["--username","${auth_player_name}"],"jvm":["-cp","${classpath}"]}}"#;
    // Shaped like Fabric meta's profile JSON: no assetIndex/downloads, maven libraries, newer ASM.
    const FABRIC: &str = r#"{"id":"fabric-loader-0.16.14-1.21.11","inheritsFrom":"1.21.11","type":"release",
      "mainClass":"net.fabricmc.loader.impl.launch.knot.KnotClient",
      "arguments":{"game":[],"jvm":["-DFabricMcEmu= net.minecraft.client.main.Main "]},
      "libraries":[{"name":"net.fabricmc:fabric-loader:0.16.14","url":"https://maven.fabricmc.net/","sha1":"d"},
                   {"name":"org.ow2.asm:asm:9.7.1","url":"https://maven.fabricmc.net/"}]}"#;

    #[test]
    fn fabric_profile_merges_like_mojang_launcher() {
        let m = merge(serde_json::from_str(VANILLA).unwrap(), serde_json::from_str(FABRIC).unwrap());
        assert_eq!(m.id, "fabric-loader-0.16.14-1.21.11");
        assert_eq!(m.main_class, "net.fabricmc.loader.impl.launch.knot.KnotClient");
        assert_eq!(m.asset_index.id, "27");
        assert_eq!(m.java_version.unwrap().major_version, 21);
        let asm: Vec<_> = m.libraries.iter().filter(|l| l.name.contains("asm")).collect();
        assert_eq!(asm.len(), 1, "duplicate ASM must be removed");
        assert!(asm[0].name.ends_with("9.7.1"), "child's newer ASM wins");
        assert_eq!(m.arguments.unwrap().jvm.len(), 2 + 1);
    }

    #[test]
    fn fabric_libraries_plan_from_maven() {
        let m = merge(serde_json::from_str(VANILLA).unwrap(), serde_json::from_str(FABRIC).unwrap());
        let plan = super::super::rules::plan_libraries(&m, Path::new("/g")).unwrap();
        let loader = plan.downloads.iter().find(|j| j.url.contains("fabric-loader")).unwrap();
        assert_eq!(loader.url, "https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.16.14/fabric-loader-0.16.14.jar");
        assert_eq!(loader.sha1, "d");
        let asm = plan.downloads.iter().find(|j| j.url.contains("asm-9.7.1")).unwrap();
        assert_eq!(asm.sha1, "", "no hash in metadata -> resolved from the repository .sha1 at download time");
    }

    #[test]
    fn resolve_uses_parent_jar_and_installed_check() {
        let d = tempfile::tempdir().unwrap();
        for (id, json) in [("1.21.11", VANILLA), ("fabric-loader-0.16.14-1.21.11", FABRIC)] {
            let dir = d.path().join("versions").join(id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(format!("{id}.json")), json).unwrap();
        }
        assert!(!is_installed(d.path(), "fabric-loader-0.16.14-1.21.11"), "parent jar missing");
        std::fs::write(d.path().join("versions/1.21.11/1.21.11.jar"), "").unwrap();
        assert!(is_installed(d.path(), "fabric-loader-0.16.14-1.21.11"));
        let r = resolve(d.path(), "fabric-loader-0.16.14-1.21.11").unwrap();
        assert_eq!(r.jar_id, "1.21.11");
        assert!(!needs_named_jar(&r.version));
    }
}

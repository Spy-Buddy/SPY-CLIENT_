use crate::minecraft::model::*;
use crate::minecraft::rules::rules_allow;
use crate::{AppError, AppResult};
use md5::{Digest, Md5};
use std::collections::HashMap;
use std::path::PathBuf;

/// Deterministic offline UUID (same scheme as vanilla offline mode), dashless.
pub fn offline_uuid(name: &str) -> String {
    let mut b: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}").as_bytes()).into();
    b[6] = (b[6] & 0x0f) | 0x30;
    b[8] = (b[8] & 0x3f) | 0x80;
    hex::encode(b)
}

pub struct LaunchCtx<'a> {
    pub v: &'a VersionJson,
    pub game_dir: PathBuf,
    pub instance_dir: PathBuf,
    pub natives_dir: PathBuf,
    pub classpath: String,
    pub player: String,
    pub uuid: String,
    pub token: String,
    pub user_type: String,
    pub pre_jvm: Vec<String>,
}

fn expand(args: &[Arg]) -> Vec<String> {
    let mut out = vec![];
    for a in args {
        match a {
            Arg::Plain(s) => out.push(s.clone()),
            Arg::Conditional { rules, value } if rules_allow(rules) => match value {
                StrOrVec::One(s) => out.push(s.clone()),
                StrOrVec::Many(m) => out.extend(m.iter().cloned()),
            },
            _ => {}
        }
    }
    out
}

pub fn build_args(c: &LaunchCtx) -> AppResult<Vec<String>> {
    let (jvm, game) = match &c.v.arguments {
        Some(a) => (expand(&a.jvm), expand(&a.game)),
        None => (
            vec!["-Djava.library.path=${natives_directory}".to_string(), "-cp".into(), "${classpath}".into()],
            c.v.minecraft_arguments.clone().unwrap_or_default().split_whitespace().map(String::from).collect(),
        ),
    };
    let p = |x: &PathBuf| x.to_string_lossy().to_string();
    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("auth_player_name", c.player.clone());
    vars.insert("version_name", c.v.id.clone());
    vars.insert("game_directory", p(&c.instance_dir));
    vars.insert("assets_root", p(&c.game_dir.join("assets")));
    vars.insert("assets_index_name", c.v.asset_index.id.clone());
    vars.insert("auth_uuid", c.uuid.clone());
    vars.insert("auth_access_token", c.token.clone());
    vars.insert("clientid", String::new());
    vars.insert("auth_xuid", String::new());
    vars.insert("user_type", c.user_type.clone());
    vars.insert("version_type", if c.v.kind.is_empty() { "release".into() } else { c.v.kind.clone() });
    vars.insert("natives_directory", p(&c.natives_dir));
    vars.insert("launcher_name", "SPY-CLIENT".into());
    vars.insert("launcher_version", env!("CARGO_PKG_VERSION").into());
    vars.insert("classpath", c.classpath.clone());
    vars.insert("classpath_separator", if cfg!(windows) { ";".into() } else { ":".into() });
    vars.insert("library_directory", p(&c.game_dir.join("libraries")));
    vars.insert("user_properties", "{}".into());

    let sub = |s: String| -> String {
        let mut s = s;
        for (k, v) in &vars { s = s.replace(&format!("${{{k}}}"), v); }
        s
    };
    let version_part: Vec<String> = jvm.into_iter().map(&sub).chain(std::iter::once(c.v.main_class.clone())).chain(game.into_iter().map(&sub)).collect();
    if let Some(bad) = version_part.iter().find(|a| a.contains("${")) {
        return Err(AppError::Msg(format!("Unresolved launch placeholder: {bad}")));
    }
    let mut out = c.pre_jvm.clone();
    out.extend(version_part);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const FIXTURE: &str = r#"{
      "id":"1.21.11","type":"release","mainClass":"net.minecraft.client.main.Main",
      "assetIndex":{"id":"27","sha1":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","url":"https://piston-meta.mojang.com/x"},
      "downloads":{"client":{"sha1":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","size":1,"url":"https://piston-data.mojang.com/c.jar"}},
      "javaVersion":{"majorVersion":21},
      "libraries":[],
      "arguments":{
        "game":["--username","${auth_player_name}","--version","${version_name}","--gameDir","${game_directory}",
                "--assetsDir","${assets_root}","--assetIndex","${assets_index_name}","--uuid","${auth_uuid}",
                "--accessToken","${auth_access_token}","--userType","${user_type}",
                {"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"}],
        "jvm":[{"rules":[{"action":"allow","os":{"name":"windows"}}],"value":"-XX:HeapDumpPath=x"},
               "-Djava.library.path=${natives_directory}","-Dminecraft.launcher.brand=${launcher_name}","-cp","${classpath}"]
      }}"#;

    #[test]
    fn offline_uuid_is_v3_dashless() {
        let u = offline_uuid("Spy");
        assert_eq!(u.len(), 32);
        assert_eq!(&u[12..13], "3");
        assert_eq!(u, offline_uuid("Spy"));
        assert_ne!(u, offline_uuid("Spy2"));
    }

    #[test]
    fn builds_a_complete_command() {
        let v: VersionJson = serde_json::from_str(FIXTURE).unwrap();
        let ctx = LaunchCtx {
            v: &v, game_dir: "/g".into(), instance_dir: "/g/instances/1.21.11".into(), natives_dir: "/g/versions/1.21.11/natives".into(),
            classpath: "/g/libraries/a.jar:/g/versions/1.21.11/1.21.11.jar".into(), player: "Spy".into(), uuid: offline_uuid("Spy"), token: "0".into(), user_type: "legacy".into(),
            pre_jvm: vec!["-Xmx4096M".into()],
        };
        let a = build_args(&ctx).unwrap();
        assert_eq!(a[0], "-Xmx4096M");
        let main = a.iter().position(|x| x == "net.minecraft.client.main.Main").unwrap();
        assert!(a[..main].contains(&"-cp".to_string()));
        assert!(!a.contains(&"--demo".to_string()), "demo feature must stay off");
        let i = a.iter().position(|x| x == "--username").unwrap();
        assert_eq!(a[i + 1], "Spy");
        assert!(a.iter().all(|x| !x.contains("${")));
        if !cfg!(windows) { assert!(!a.contains(&"-XX:HeapDumpPath=x".to_string())); }
    }

    #[test]
    fn unresolved_placeholder_is_an_error() {
        let mut v: VersionJson = serde_json::from_str(FIXTURE).unwrap();
        v.minecraft_arguments = Some("--x ${mystery}".into());
        v.arguments = None;
        let ctx = LaunchCtx { v: &v, game_dir: "/g".into(), instance_dir: "/i".into(), natives_dir: "/n".into(), classpath: "c".into(), player: "P".into(), uuid: "u".into(), token: "0".into(), user_type: "legacy".into(), pre_jvm: vec![] };
        assert!(build_args(&ctx).is_err());
    }
}

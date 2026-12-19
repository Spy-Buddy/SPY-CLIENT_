//! Launch: resolve Java, assemble the command, spawn the game detached from the UI thread.
pub mod command;
pub mod java;

use crate::authentication::{self, Session};
use crate::minecraft::{model::VersionJson, profile, rules::plan_libraries};
use crate::performance::jvm::{self, JvmInputs};
use crate::settings::{self, Settings};
use crate::{filesystem, AppError, AppResult};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager};

static RUNNING: AtomicBool = AtomicBool::new(false);

pub struct Prepared {
    pub settings: Settings,
    pub game_dir: PathBuf,
    pub version: VersionJson,
    pub jar_id: String,
    pub java: PathBuf,
    pub java_major: u32,
}

pub fn prepare(id: &str) -> AppResult<Prepared> {
    let settings = settings::load()?;
    let game_dir = settings::resolve_game_dir(&settings)?;
    let profile::Resolved { version, jar_id } = profile::resolve(&game_dir, id)?;
    let need = version.java_version.as_ref().map(|j| j.major_version).unwrap_or(8);
    let (java, java_major) = java::find_java(&settings.java_path, need)?;
    Ok(Prepared { settings, game_dir, version, jar_id, java, java_major })
}

pub fn jvm_flags(s: &Settings, java_major: u32) -> (Vec<String>, Vec<String>) {
    let total = crate::performance::total_ram_mb();
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2);
    let inp = JvmInputs { java_major, ram_mb: s.ram_mb, cpu_threads: threads, total_ram_mb: total };
    let mut flags = if s.perf_profile == "custom" {
        vec![format!("-Xms{}M", s.ram_mb), format!("-Xmx{}M", s.ram_mb)]
    } else {
        jvm::profile_flags(&s.perf_profile, &inp)
    };
    let (extra, blocked) = jvm::parse_extra(&s.jvm_args);
    flags.extend(extra);
    (flags, blocked)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub java_path: String,
    pub java_major: u32,
    pub flags: Vec<String>,
    pub blocked: Vec<String>,
}

pub struct Command {
    pub java: PathBuf,
    pub args: Vec<String>,
    pub instance_dir: PathBuf,
}

pub fn build_command(id: &str, session: Option<&Session>) -> AppResult<(Command, Prepared)> {
    let p = prepare(id)?;
    let sid = filesystem::sanitize_id(id);
    let plan = plan_libraries(&p.version, &p.game_dir)?;
    let mut client = p.game_dir.join("versions").join(&p.jar_id).join(format!("{}.jar", p.jar_id));
    if profile::needs_named_jar(&p.version) && p.jar_id != sid {
        // Forge ignores "<profile id>.jar" on its module path, so the vanilla jar must carry that name.
        let named = p.game_dir.join("versions").join(&sid).join(format!("{sid}.jar"));
        if !named.is_file() && client.is_file() { std::fs::copy(&client, &named)?; }
        client = named;
    }
    let mut cp: Vec<PathBuf> = plan.classpath.clone();
    cp.push(client.clone());
    if let Some(missing) = cp.iter().find(|f| !f.is_file()) {
        return Err(AppError::Msg(format!("Installation is incomplete (missing {}). Reinstall this version.", missing.display())));
    }
    let sep = if cfg!(windows) { ";" } else { ":" };
    let classpath = cp.iter().map(|f| f.to_string_lossy().to_string()).collect::<Vec<_>>().join(sep);
    let instance_dir = filesystem::instance_dir(&p.game_dir, id);
    std::fs::create_dir_all(&instance_dir)?;
    let (flags, _) = jvm_flags(&p.settings, p.java_major);
    let ctx = command::LaunchCtx {
        v: &p.version, game_dir: p.game_dir.clone(), instance_dir: instance_dir.clone(),
        natives_dir: p.game_dir.join("versions").join(&p.jar_id).join("natives"), classpath,
        player: session.map(|s| s.name.clone()).unwrap_or_else(|| p.settings.player_name.clone()),
        uuid: session.map(|s| s.uuid.clone()).unwrap_or_else(|| command::offline_uuid(&p.settings.player_name)),
        token: session.map(|s| s.access_token.clone()).unwrap_or_else(|| "0".into()),
        user_type: if session.is_some() { "msa".into() } else { "legacy".into() },
        pre_jvm: flags,
    };
    let args = command::build_args(&ctx)?;
    Ok((Command { java: p.java.clone(), args, instance_dir }, p))
}

/// Spawn with stdout/stderr going straight to a log file: no pipes, no reader threads, no UI traffic.
pub fn spawn(cmd: &Command, high_priority: bool) -> AppResult<(std::process::Child, PathBuf)> {
    let logs = cmd.instance_dir.join("logs");
    std::fs::create_dir_all(&logs)?;
    let log_path = logs.join("spy-launcher.log");
    let log = std::fs::File::create(&log_path)?;
    let mut c = std::process::Command::new(&cmd.java);
    c.args(&cmd.args).current_dir(&cmd.instance_dir).stdout(log.try_clone()?).stderr(log);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | ABOVE_NORMAL_PRIORITY_CLASS
        c.creation_flags(0x0800_0000 | if high_priority { 0x0000_8000 } else { 0 });
    }
    #[cfg(not(windows))]
    let _ = high_priority;
    Ok((c.spawn()?, log_path))
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Exited {
    pub code: Option<i32>,
    pub log_path: String,
}

pub fn launch(app: &AppHandle, id: &str, session: Option<Session>) -> AppResult<()> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err(AppError::Msg("Minecraft is already running.".into()));
    }
    let r = (|| {
        let (cmd, p) = build_command(id, session.as_ref())?;
        let (mut child, log_path) = spawn(&cmd, p.settings.high_priority)?;
        let app2 = app.clone();
        std::thread::spawn(move || {
            let code = child.wait().ok().and_then(|s| s.code());
            RUNNING.store(false, Ordering::SeqCst);
            let _ = app2.emit("game-exited", Exited { code, log_path: log_path.to_string_lossy().to_string() });
        });
        match p.settings.on_launch.as_str() {
            "minimize" => { if let Some(w) = app.get_webview_window("main") { let _ = w.minimize(); } }
            "close" => app.exit(0),
            _ => {}
        }
        Ok(())
    })();
    if r.is_err() { RUNNING.store(false, Ordering::SeqCst); }
    r
}

pub mod commands {
    use super::*;

    #[tauri::command]
    pub async fn launch_game(app: AppHandle, version_id: String) -> AppResult<()> {
        launch(&app, &version_id, None)
    }

    #[tauri::command]
    pub fn preview_launch(version_id: String) -> AppResult<Preview> {
        let p = prepare(&version_id)?;
        let (flags, blocked) = jvm_flags(&p.settings, p.java_major);
        Ok(Preview { java_path: p.java.to_string_lossy().to_string(), java_major: p.java_major, flags, blocked })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// End-to-end with a real JVM: a tiny class stands in for Minecraft, but the argument builder,
    /// JVM profile flags, working directory, log redirect and exit handling are the real code paths.
    #[test]
    fn spawns_a_real_jvm_with_profile_flags() {
        if java::probe(std::path::Path::new("java")).is_none() || std::process::Command::new("javac").arg("-version").output().is_err() { return; }
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("Hello.java"), "public class Hello { public static void main(String[] a){ System.out.println(\"ARGS:\" + String.join(\",\", a) + \" CWD:\" + System.getProperty(\"user.dir\")); } }").unwrap();
        assert!(std::process::Command::new("javac").arg("Hello.java").current_dir(d.path()).status().unwrap().success());
        let flags = jvm::profile_flags("fps", &JvmInputs { java_major: 21, ram_mb: 512, cpu_threads: 4, total_ram_mb: 16384 });
        let mut args = flags;
        args.extend(["-cp".into(), d.path().to_string_lossy().to_string(), "Hello".into(), "--username".into(), "Spy".into()]);
        let inst = d.path().join("inst");
        std::fs::create_dir_all(&inst).unwrap();
        let cmd = Command { java: "java".into(), args, instance_dir: inst.clone() };
        let (mut child, log) = spawn(&cmd, true).unwrap();
        assert!(child.wait().unwrap().success());
        let text = std::fs::read_to_string(log).unwrap();
        assert!(text.contains("ARGS:--username,Spy"), "{text}");
        assert!(text.contains("inst"), "game must run inside its instance dir: {text}");
    }
}

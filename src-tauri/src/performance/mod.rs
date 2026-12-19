//! Performance tooling: JVM profiles, options.txt presets, GPU preference. No polling, no background threads.
pub mod jvm;
pub mod options;

use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    pub total_ram_mb: u64,
    pub os: String,
    pub cpu_threads: usize,
    pub java_found: bool,
}

pub fn total_ram_mb() -> u64 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.total_memory() / 1024 / 1024
}

pub mod commands {
    use super::*;
    use crate::{filesystem, launcher, settings, AppError, AppResult};

    #[tauri::command]
    pub fn system_info() -> AppResult<SystemInfo> {
        let java_found = crate::launcher::java::find_java("", 8).is_ok();
        Ok(SystemInfo {
            total_ram_mb: total_ram_mb(),
            os: std::env::consts::OS.into(),
            cpu_threads: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
            java_found,
        })
    }

    #[tauri::command]
    pub fn recommended_ram(profile: String) -> u32 {
        jvm::recommended_ram(total_ram_mb(), &profile)
    }

    #[tauri::command]
    pub fn apply_fps_preset(version_id: String, preset: String) -> AppResult<Vec<String>> {
        let s = settings::load()?;
        let gd = settings::resolve_game_dir(&s)?;
        options::apply(&filesystem::instance_dir(&gd, &version_id).join("options.txt"), &version_id, &preset)
    }

    /// Windows: ask Windows to run this Java on the high-performance GPU (per-user registry value, fully reversible).
    #[tauri::command]
    pub fn set_gpu_preference(version_id: String, high: bool) -> AppResult<String> {
        if !cfg!(windows) { return Err(AppError::Msg("GPU preference is a Windows setting.".into())); }
        let p = launcher::prepare(&version_id)?;
        let exe = p.java.to_string_lossy().to_string();
        let key = r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences";
        let mut c = std::process::Command::new("reg");
        if high { c.args(["add", key, "/v", &exe, "/t", "REG_SZ", "/d", "GpuPreference=2;", "/f"]); }
        else { c.args(["delete", key, "/v", &exe, "/f"]); }
        let out = filesystem::no_window(&mut c).output()?;
        if !out.status.success() && high { return Err(AppError::Msg(String::from_utf8_lossy(&out.stderr).trim().to_string())); }
        Ok(exe)
    }
}

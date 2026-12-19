//! All paths live here. Everything is under one local data root; nothing leaves the machine.
use crate::{AppError, AppResult};
use std::path::{Path, PathBuf};

pub fn data_root() -> AppResult<PathBuf> {
    let base = dirs::data_dir().ok_or_else(|| AppError::Msg("no user data directory".into()))?;
    let root = base.join("SpyClient");
    std::fs::create_dir_all(&root)?;
    Ok(root)
}

/// Default shared game directory (libraries, assets, versions).
pub fn default_game_dir() -> AppResult<PathBuf> {
    let d = data_root()?.join("minecraft");
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

pub fn cache_dir() -> AppResult<PathBuf> {
    let d = data_root()?.join("cache");
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

/// Each installation gets its own instance directory so mods/saves never mix between versions.
pub fn instance_dir(game_dir: &Path, version_id: &str) -> PathBuf {
    game_dir.join("instances").join(sanitize_id(version_id))
}

/// Version ids come from remote metadata or the user; never let them escape the instances folder.
pub fn sanitize_id(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect::<String>()
        .trim_matches('.')
        .to_string()
}

/// Stop child processes from flashing a console window on Windows.
pub fn no_window(cmd: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Open a folder or https URL with the OS default handler (no shell involved).
pub fn open_target(target: &str) -> AppResult<()> {
    #[cfg(target_os = "windows")]
    let prog = "explorer";
    #[cfg(target_os = "macos")]
    let prog = "open";
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let prog = "xdg-open";
    let mut c = std::process::Command::new(prog);
    c.arg(target);
    no_window(&mut c).spawn()?;
    Ok(())
}

pub mod commands {
    use super::*;
    use crate::settings;

    #[tauri::command]
    pub fn open_game_dir() -> AppResult<()> {
        let s = settings::load()?;
        let dir = settings::resolve_game_dir(&s)?;
        std::fs::create_dir_all(&dir)?;
        open_in_file_manager(&dir)
    }

    fn open_in_file_manager(p: &Path) -> AppResult<()> {
        #[cfg(target_os = "windows")]
        let prog = "explorer";
        #[cfg(target_os = "macos")]
        let prog = "open";
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        let prog = "xdg-open";
        std::process::Command::new(prog).arg(p).spawn()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sanitize_blocks_traversal() {
        assert_eq!(sanitize_id("../../evil"), "_.._evil");
        assert!(!sanitize_id("1.21.11/../x").contains('/'));
        assert_eq!(sanitize_id("1.21.11"), "1.21.11");
    }
}

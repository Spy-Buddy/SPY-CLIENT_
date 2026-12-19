//! Minecraft files: official-only downloads with SHA-1 verification, install and native extraction.
pub mod download;
pub mod install;
pub mod loaders;
pub mod model;
pub mod profile;
pub mod rules;

pub mod commands {
    use crate::{filesystem, settings, AppError, AppResult};

    #[tauri::command]
    pub async fn install_version(app: tauri::AppHandle, version_id: String) -> AppResult<()> {
        super::install::install(&app, &version_id).await
    }

    #[tauri::command]
    pub fn delete_version(version_id: String) -> AppResult<()> {
        let s = settings::load()?;
        let gd = settings::resolve_game_dir(&s)?;
        let dir = gd.join("versions").join(filesystem::sanitize_id(&version_id));
        if !dir.starts_with(gd.join("versions")) || !dir.is_dir() {
            return Err(AppError::Msg("version is not installed".into()));
        }
        // Only the version folder is removed. Worlds, mods and options in instances/ are kept.
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}

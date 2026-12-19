//! SPY CLIENT core. Rust owns every system operation; the React UI only presents.
pub mod authentication;
pub mod filesystem;
pub mod launcher;
pub mod minecraft;
pub mod mod_manager;
pub mod performance;
pub mod settings;
pub mod versions;

use serde::Serialize;

/// Error type returned to the frontend as a plain string.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    Msg(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("network: {0}")]
    Net(#[from] reqwest::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            settings::commands::get_settings,
            settings::commands::save_settings,
            versions::commands::fetch_versions,
            versions::commands::installed_versions,
            performance::commands::system_info,
            filesystem::commands::open_game_dir,
            mod_manager::commands::count_mods,
            launcher::commands::launch_game,
            minecraft::loaders::commands::list_loader_versions,
            minecraft::loaders::commands::install_loader_cmd,
            launcher::commands::preview_launch,
            minecraft::commands::install_version,
            minecraft::commands::delete_version,
            performance::commands::recommended_ram,
            performance::commands::apply_fps_preset,
            performance::commands::set_gpu_preference,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SPY CLIENT");
}

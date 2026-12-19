//! Mod manager. Stage 1: count mods per instance. Stage 3: import, loader detection,
//! enable/disable (.jar <-> .jar.disabled), duplicate and dependency checks.
//! Mods are only ever copied and read as zip metadata, never executed by the launcher.
use std::path::Path;

pub fn count_enabled(mods_dir: &Path) -> usize {
    std::fs::read_dir(mods_dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().map(|x| x.eq_ignore_ascii_case("jar")).unwrap_or(false))
                .count()
        })
        .unwrap_or(0)
}

pub mod commands {
    use crate::{filesystem, settings, AppResult};

    #[tauri::command]
    pub fn count_mods(version_id: String) -> AppResult<usize> {
        let s = settings::load()?;
        let gd = settings::resolve_game_dir(&s)?;
        Ok(super::count_enabled(&filesystem::instance_dir(&gd, &version_id).join("mods")))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn counts_only_jars() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.jar"), "").unwrap();
        std::fs::write(d.path().join("b.jar.disabled"), "").unwrap();
        std::fs::write(d.path().join("c.txt"), "").unwrap();
        assert_eq!(super::count_enabled(d.path()), 1);
    }
}

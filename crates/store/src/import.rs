//! Brings in the files used before the database, once. They are left in place.

use std::io;
use std::path::Path;
use std::time::SystemTime;

use rusqlite::Connection;

use crate::insert;

/// (file below the home folder, name in the database)
const FILES: [(&str, &str); 5] = [
    (".config/rgb-fan-controller/custom_mode.json", "custom_mode"),
    (".config/rgb-fan-controller/gpu_offsets.json", "gpu_offsets"),
    (".config/rgb-fan-controller/last-state.txt", "lighting"),
    (".config/rgb-fan-controller/battery-saved-state.json", "battery_saved_state"),
    (".local/state/control-center/factory_tables.json", "factory_tables"),
];
/// Lighting profiles, one file each.
const PROFILE_FOLDER: &str = ".config/rgb-fan-controller/profiles";

pub(crate) fn old_files(connection: &Connection, home: &Path) -> io::Result<()> {
    for (file, name) in FILES {
        one(connection, &home.join(file), name)?;
    }
    let Ok(entries) = std::fs::read_dir(home.join(PROFILE_FOLDER)) else {
        return Ok(());
    };
    for entry in entries {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == "json")
            && let Some(stem) = path.file_stem()
        {
            one(connection, &path, &format!("profile/{}", stem.to_string_lossy()))?;
        }
    }
    Ok(())
}

/// A missing file is nothing to import; an unreadable one stops the import.
fn one(connection: &Connection, path: &Path, name: &str) -> io::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let body = std::fs::read_to_string(path)?;
    // The file's time is kept: saved battery values are only good for one boot.
    let saved_at = std::fs::metadata(path)?.modified().unwrap_or_else(|_| SystemTime::now());
    insert(connection, name, Some(&body), saved_at)?;
    log::info!("imported {} into the database", path.display());
    Ok(())
}

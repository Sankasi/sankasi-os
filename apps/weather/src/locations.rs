//! BL3504: Persist saved weather locations to XDG_STATE_HOME atomically.
//!
//! Locations are stored as a JSON array of `Place` at
//! `$XDG_STATE_HOME/sankasi/weather-locations.json`. Writes use the
//! write-to-tmp + rename pattern for crash safety.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::model::Place;
use std::path::PathBuf;

/// Path to the persisted locations file.
pub fn locations_path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME").unwrap_or_else(|| "/tmp".into());
            PathBuf::from(home).join(".local").join("state")
        });
    base.join("sankasi").join("weather-locations.json")
}

/// Load saved locations from disk. Returns an empty vec on any error
/// (missing file, parse failure, etc.) — the app starts clean.
pub fn load() -> Vec<Place> {
    load_from(&locations_path())
}

/// `load` from a given file (the app's own file, or a test's).
pub fn load_from(path: &std::path::Path) -> Vec<Place> {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    serde_json::from_str(&content).unwrap_or_default()
}

/// Persist locations to disk atomically (write-to-tmp + rename).
/// Creates parent directories if needed. Returns Err on I/O failure.
pub fn save(places: &[Place]) -> Result<(), String> {
    save_to(&locations_path(), places)
}

/// `save` to a given file.
pub fn save_to(path: &std::path::Path, places: &[Place]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("mkdir: {e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(places).map_err(|e| format!("serialize: {e}"))?;
    std::fs::write(&tmp, &json).map_err(|e| format!("write tmp: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("rename: {e}"))?;
    Ok(())
}

/// Tests: a file for one UI's saved places that nothing else shares and that does not exist until something is saved (so a test that never
/// adds a place leaves nothing behind, and a place saved by another run or test cannot reach it). BL3551.
#[cfg(test)]
pub(crate) fn scratch_file() -> PathBuf {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static CLEANUP: std::sync::Once = std::sync::Once::new();
    // the directories a test saved into are removed when the test process ends
    extern "C" fn remove_scratch() {
        let prefix = format!("sk-weather-test-{}-", std::process::id());
        if let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with(&prefix) {
                    let _ = std::fs::remove_dir_all(e.path());
                }
            }
        }
    }
    extern "C" {
        fn atexit(cb: extern "C" fn()) -> i32;
    }
    CLEANUP.call_once(|| unsafe {
        atexit(remove_scratch);
    });
    std::env::temp_dir().join(format!("sk-weather-test-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst))).join("weather-locations.json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PlaceSource;
    use serial_test::serial;

    #[test]
    #[serial]
    fn bl3504_save_and_load_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_STATE_HOME", dir.path());

        let places = vec![
            Place { name: "London".into(), lat: 51.5, lon: -0.12, source: PlaceSource::Manual },
            Place { name: "Tokyo".into(), lat: 35.68, lon: 139.69, source: PlaceSource::Manual },
            Place { name: "Auto".into(), lat: 0.0, lon: 0.0, source: PlaceSource::Auto },
        ];

        save(&places).expect("BL3504: save must succeed");
        let loaded = load();
        assert_eq!(loaded.len(), 3, "BL3504: must load all 3 places");
        assert_eq!(loaded[0].name, "London");
        assert_eq!(loaded[1].name, "Tokyo");
        assert_eq!(loaded[2].source, PlaceSource::Auto);

        std::env::remove_var("XDG_STATE_HOME");
    }

    #[test]
    #[serial]
    fn bl3504_load_missing_file_returns_empty() {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_STATE_HOME", dir.path());
        let loaded = load();
        assert!(loaded.is_empty(), "BL3504: missing file must return empty vec");
        std::env::remove_var("XDG_STATE_HOME");
    }

    #[test]
    #[serial]
    fn bl3504_save_creates_parent_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("deeply").join("nested");
        std::env::set_var("XDG_STATE_HOME", &nested);

        let places = vec![Place { name: "Test".into(), lat: 0.0, lon: 0.0, source: PlaceSource::Manual }];
        save(&places).expect("BL3504: save must create parent dirs");
        assert!(locations_path().exists(), "BL3504: file must exist after save");

        std::env::remove_var("XDG_STATE_HOME");
    }
}
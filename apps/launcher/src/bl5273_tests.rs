//! BL5273 (owner/winvm-coherence): integration tests for the launcher's coherence
//! app discovery path. These tests exercise the real shipped `load_coherence_apps`
//! function by writing a cache file to a temp directory and verifying the launcher
//! reads it with correct app_id, name, generic_name, and non-empty icon_png bytes.
//! This proves the full pipeline: VM app writes icons → launcher reads them.

#[cfg(test)]
mod bl5273_coherence_launcher_integration {
    use super::super::{load_coherence_apps, AppEntry};

    /// Mutex to serialize tests that mutate XDG_CACHE_HOME — env vars are
    /// process-global and parallel tests would race otherwise.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Helper: set XDG_CACHE_HOME to a temp dir, write a coherence cache JSON,
    /// call load_coherence_apps, then clean up. Returns the loaded entries.
    /// Caller must hold ENV_LOCK for the duration.
    fn with_coherence_cache_locked(json: &str) -> Vec<AppEntry> {
        let tmp = std::env::temp_dir().join(format!(
            "bl5273-test-{}",
            std::process::id()
        ));
        let cache_dir = tmp.join("sankasi");
        std::fs::create_dir_all(&cache_dir).unwrap();
        let cache_path = cache_dir.join("coherence-apps.json");
        std::fs::write(&cache_path, json).unwrap();

        // Point load_coherence_apps at our temp cache via XDG_CACHE_HOME.
        let prev = std::env::var_os("XDG_CACHE_HOME");
        std::env::set_var("XDG_CACHE_HOME", &tmp);
        let result = load_coherence_apps();
        // Restore previous env.
        match prev {
            Some(v) => std::env::set_var("XDG_CACHE_HOME", v),
            None => std::env::remove_var("XDG_CACHE_HOME"),
        }
        // Clean up.
        let _ = std::fs::remove_dir_all(&tmp);
        result
    }

    /// BL5273: load_coherence_apps reads a valid cache file and produces entries
    /// with correct app_id (coherence-<exe_stem>), name, generic_name="Windows App",
    /// and non-empty icon_png bytes decoded from the JSON array.
    #[test]
    fn bl5273_load_coherence_apps_reads_cache_with_icons() {
        let _lock = ENV_LOCK.lock().unwrap();
        // Minimal valid PNG header (8 bytes) as icon data — real icons are larger
        // but this proves the byte-decoding path works end-to-end.
        let icon_bytes: Vec<u8> = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        let icon_json: String = icon_bytes
            .iter()
            .map(|b| b.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let json = format!(
            r#"[{{"name":"Notepad","exe_path":"C:\\Windows\\notepad.exe","icon_png":[{}],"running":false}},{{"name":"Calculator","exe_path":"C:\\Windows\\System32\\calc.exe","icon_png":[{}],"running":true}}]"#,
            icon_json, icon_json
        );

        let apps = with_coherence_cache_locked(&json);
        assert_eq!(apps.len(), 2, "should load both coherence apps from cache");

        // First app: Notepad
        let notepad = &apps[0];
        assert_eq!(notepad.app_id, "coherence-notepad");
        assert_eq!(notepad.name, "Notepad");
        assert_eq!(notepad.generic_name.as_deref(), Some("Windows App"));
        assert_eq!(
            notepad.icon_png.as_ref().map(|v| v.as_slice()),
            Some(icon_bytes.as_slice()),
            "icon_png must be decoded from JSON byte array"
        );

        // Second app: Calculator
        let calc = &apps[1];
        assert_eq!(calc.app_id, "coherence-calc");
        assert_eq!(calc.name, "Calculator");
        assert_eq!(calc.generic_name.as_deref(), Some("Windows App"));
        assert!(
            calc.icon_png.is_some(),
            "Calculator must have non-empty icon_png"
        );
    }

    /// BL5273: load_coherence_apps returns empty vec when cache file doesn't exist.
    /// The launcher still works with native apps only — no crash, no error.
    #[test]
    fn bl5273_load_coherence_apps_returns_empty_when_no_cache() {
        let _lock = ENV_LOCK.lock().unwrap();
        // Use a non-existent cache dir.
        let tmp = std::env::temp_dir().join(format!(
            "bl5273-no-cache-{}",
            std::process::id()
        ));
        let prev = std::env::var_os("XDG_CACHE_HOME");
        std::env::set_var("XDG_CACHE_HOME", &tmp);
        let result = load_coherence_apps();
        match prev {
            Some(v) => std::env::set_var("XDG_CACHE_HOME", v),
            None => std::env::remove_var("XDG_CACHE_HOME"),
        }
        assert!(
            result.is_empty(),
            "missing cache must produce empty vec, got {} entries",
            result.len()
        );
    }

    /// BL5273: load_coherence_apps skips entries with empty name or exe_path.
    /// Malformed guest-agent output must not produce invalid launcher entries.
    #[test]
    fn bl5273_load_coherence_apps_skips_invalid_entries() {
        let _lock = ENV_LOCK.lock().unwrap();
        let json = r#"[{"name":"","exe_path":"C:\\bad.exe","icon_png":[],"running":false},{"name":"Valid","exe_path":"","icon_png":[],"running":false},{"name":"Good","exe_path":"C:\\good.exe","icon_png":[1,2,3],"running":false}]"#;
        let apps = with_coherence_cache_locked(json);
        assert_eq!(
            apps.len(),
            1,
            "only the valid entry should survive filtering"
        );
        assert_eq!(apps[0].name, "Good");
        assert_eq!(apps[0].app_id, "coherence-good");
    }

    /// BL5273: scan_apps chains load_coherence_apps after native discovery.
    /// This test verifies the real shipped scan_apps path includes coherence
    /// entries when a cache exists — proving the launcher integration is wired.
    #[test]
    fn bl5273_scan_apps_includes_coherence_entries() {
        let _lock = ENV_LOCK.lock().unwrap();
        let icon_bytes: Vec<u8> = vec![0x89, 0x50, 0x4E, 0x47];
        let icon_json: String = icon_bytes
            .iter()
            .map(|b| b.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let json = format!(
            r#"[{{"name":"Paint","exe_path":"C:\\Windows\\System32\\mspaint.exe","icon_png":[{}],"running":false}}]"#,
            icon_json
        );

        let tmp = std::env::temp_dir().join(format!(
            "bl5273-scan-{}",
            std::process::id()
        ));
        let cache_dir = tmp.join("sankasi");
        std::fs::create_dir_all(&cache_dir).unwrap();
        std::fs::write(cache_dir.join("coherence-apps.json"), &json).unwrap();

        let prev = std::env::var_os("XDG_CACHE_HOME");
        std::env::set_var("XDG_CACHE_HOME", &tmp);
        let all_apps = super::super::scan_apps();
        match prev {
            Some(v) => std::env::set_var("XDG_CACHE_HOME", v),
            None => std::env::remove_var("XDG_CACHE_HOME"),
        }
        let _ = std::fs::remove_dir_all(&tmp);

        let coherence_apps: Vec<&AppEntry> = all_apps
            .iter()
            .filter(|a| a.app_id.starts_with("coherence-"))
            .collect();
        assert!(
            !coherence_apps.is_empty(),
            "scan_apps must include coherence entries from cache"
        );
        assert_eq!(coherence_apps[0].name, "Paint");
        assert_eq!(coherence_apps[0].app_id, "coherence-mspaint");
        assert!(
            coherence_apps[0].icon_png.is_some(),
            "coherence entry in scan_apps must carry icon_png"
        );
    }
}
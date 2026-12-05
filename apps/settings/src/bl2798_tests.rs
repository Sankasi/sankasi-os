//! BL2798: import/export default app associations with diff preview.

use super::*;
use std::collections::HashMap;

/// Helper: set up a temp XDG config dir for isolated testing.
struct TempHome {
    _dir: tempfile::TempDir,
}

impl TempHome {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
        crate::tenv::set_var("HOME", dir.path());
        TempHome { _dir: dir }
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        crate::tenv::remove_var("HOME");
    }
}

#[test]
fn bl2798_export_writes_xdg_mime_format() {
    let _home = TempHome::new();
    let dir = tempfile::tempdir().unwrap();
    let export_path = dir.path().join("exported.list");

    // Set up a known association to export
    let _ = set_default_app("text/plain", "gedit.desktop");

    let result = export_associations(&export_path);
    assert!(result.is_ok(), "BL2798: export must succeed: {:?}", result.err());

    let content = std::fs::read_to_string(&export_path).unwrap();
    assert!(
        content.contains("[Default Applications]"),
        "BL2798: exported file must contain [Default Applications] section"
    );
    assert!(
        content.contains("text/plain="),
        "BL2798: exported file must contain the text/plain association"
    );
}

#[test]
fn bl2798_read_import_file_parses_xdg_mime_format() {
    let dir = tempfile::tempdir().unwrap();
    let import_path = dir.path().join("import.list");
    std::fs::write(
        &import_path,
        "[Default Applications]\ntext/html=firefox.desktop\nimage/png=eog.desktop\n",
    )
    .unwrap();

    let result = read_import_file(&import_path);
    assert!(result.is_ok(), "BL2798: read_import_file must succeed");
    let map = result.unwrap();
    assert_eq!(map.get("text/html").map(|s| s.as_str()), Some("firefox.desktop"));
    assert_eq!(map.get("image/png").map(|s| s.as_str()), Some("eog.desktop"));
}

#[test]
fn bl2798_import_diff_detects_added_removed_changed() {
    let _home = TempHome::new();

    // Set up current state: text/plain=gedit, image/png=eog
    set_default_app("text/plain", "gedit.desktop").unwrap();
    set_default_app("image/png", "eog.desktop").unwrap();

    // Import file has: text/plain=kate (changed), video/mp4=vlc (added), no image/png (removed)
    let mut import = HashMap::new();
    import.insert("text/plain".into(), "kate.desktop".into());
    import.insert("video/mp4".into(), "vlc.desktop".into());

    let (added, removed, changed) = import_diff(&import);

    assert!(
        added.iter().any(|(m, d)| m == "video/mp4" && d == "vlc.desktop"),
        "BL2798: diff must detect video/mp4 as added"
    );
    assert!(
        removed.iter().any(|(m, _)| m == "image/png"),
        "BL2798: diff must detect image/png as removed"
    );
    assert!(
        changed.iter().any(|(m, old, new)| m == "text/plain" && old == "gedit.desktop" && new == "kate.desktop"),
        "BL2798: diff must detect text/plain as changed from gedit to kate"
    );
}

#[test]
fn bl2798_apply_import_sets_all_entries() {
    let _home = TempHome::new();

    let mut import = HashMap::new();
    import.insert("text/plain".into(), "nano.desktop".into());
    import.insert("application/pdf".into(), "evince.desktop".into());

    let errors = apply_import(&import);
    assert!(errors.is_empty(), "BL2798: apply_import must succeed without errors: {:?}", errors);

    assert_eq!(
        get_default_app("text/plain").as_deref(),
        Some("nano.desktop"),
        "BL2798: text/plain must be set to nano.desktop after import"
    );
    assert_eq!(
        get_default_app("application/pdf").as_deref(),
        Some("evince.desktop"),
        "BL2798: application/pdf must be set to evince.desktop after import"
    );
}

#[test]
fn bl2798_export_modify_import_roundtrip() {
    let _home = TempHome::new();
    let dir = tempfile::tempdir().unwrap();
    let export_path = dir.path().join("roundtrip.list");

    // Set initial defaults
    set_default_app("text/plain", "gedit.desktop").unwrap();
    set_default_app("image/png", "eog.desktop").unwrap();

    // Export
    export_associations(&export_path).unwrap();

    // Modify two defaults
    set_default_app("text/plain", "kate.desktop").unwrap();
    set_default_app("image/png", "gimp.desktop").unwrap();

    // Verify they changed
    assert_eq!(get_default_app("text/plain").as_deref(), Some("kate.desktop"));
    assert_eq!(get_default_app("image/png").as_deref(), Some("gimp.desktop"));

    // Import the exported file (which has the original values)
    let imported = read_import_file(&export_path).unwrap();
    let errors = apply_import(&imported);
    assert!(errors.is_empty(), "BL2798: roundtrip import must succeed: {:?}", errors);

    // Assert both reverted to exported values
    assert_eq!(
        get_default_app("text/plain").as_deref(),
        Some("gedit.desktop"),
        "BL2798: text/plain must revert to gedit.desktop after importing exported file"
    );
    assert_eq!(
        get_default_app("image/png").as_deref(),
        Some("eog.desktop"),
        "BL2798: image/png must revert to eog.desktop after importing exported file"
    );
}

#[test]
fn bl2798_cancel_import_preserves_current_state() {
    let _home = TempHome::new();

    set_default_app("text/plain", "gedit.desktop").unwrap();

    // Read import file but don't apply (simulating cancel)
    let dir = tempfile::tempdir().unwrap();
    let import_path = dir.path().join("cancel.list");
    std::fs::write(
        &import_path,
        "[Default Applications]\ntext/plain=kate.desktop\n",
    )
    .unwrap();

    let imported = read_import_file(&import_path).unwrap();
    let (_added, _removed, _changed) = import_diff(&imported);

    // Don't call apply_import — simulating user clicking Cancel on diff preview
    // Current state must be unchanged
    assert_eq!(
        get_default_app("text/plain").as_deref(),
        Some("gedit.desktop"),
        "BL2798: cancelling import must preserve current associations"
    );

    // Verify the imported data was parsed correctly (would have changed if applied)
    assert_eq!(imported.get("text/plain").map(|s| s.as_str()), Some("kate.desktop"));
}
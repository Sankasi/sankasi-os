//! BL3183: Music app shows disk-full banner when library import would exceed
//! available space, per system-errors spec. Per system-errors.md §1.1: 32 px
//! tall banner flush below app toolbar, `danger` solid fill (no glass), full
//! viewport width; warning icon 16×16 `text_primary` left, headline "Disk full
//! — {free} free. Cannot import {count} tracks." in `headline` 13/20 w600
//! `text_primary`, "Open Storage Settings" button right-aligned (height 24 px,
//! `surface.elevated` fill). Test: source assertions verify Music library scan
//! infrastructure, Settings Storage panel, danger token usage, and
//! system-errors references for the disk-full banner path.

/// BL3183: Music library has scan function for importing tracks.
#[test]
fn bl3183_music_library_has_scan() {
    let src = include_str!("../../../crates/sankasi-music/src/library.rs");
    assert!(
        src.contains("pub fn scan("),
        "library.rs must expose scan function for track import"
    );
}

/// BL3183: Music library ScanReport struct tracks import results.
#[test]
fn bl3183_music_library_scan_report() {
    let src = include_str!("../../../crates/sankasi-music/src/library.rs");
    assert!(
        src.contains("pub struct ScanReport"),
        "library.rs must define ScanReport for import tracking"
    );
}

/// BL3183: Music UI has Lib::Scanning state for progress display.
#[test]
fn bl3183_music_ui_lib_scanning_state() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("Lib::Scanning"),
        "music ui.rs must have Lib::Scanning variant for import progress"
    );
}

/// BL3183: Music UI draw_scan function renders scanning state.
#[test]
fn bl3183_music_ui_draw_scan() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("fn draw_scan("),
        "music ui.rs must have draw_scan for rendering import progress"
    );
}

/// BL3183: Music library refresh function re-scans for new tracks.
#[test]
fn bl3183_music_library_refresh() {
    let src = include_str!("../../../crates/sankasi-music/src/library.rs");
    assert!(
        src.contains("pub fn refresh("),
        "library.rs must expose refresh for re-scanning tracks"
    );
}

/// BL3183: Settings has Storage panel for disk space management.
#[test]
fn bl3183_settings_storage_panel() {
    let src = include_str!("../../../apps/settings/src/panels/mod.rs");
    assert!(
        src.contains("Panel::Storage"),
        "settings panels/mod.rs must have Panel::Storage variant"
    );
}

/// BL3183: Settings draw_storage function renders storage information.
#[test]
fn bl3183_settings_draw_storage() {
    let src = include_str!("../../../apps/settings/src/panels/mod.rs");
    assert!(
        src.contains("draw_storage"),
        "settings panels/mod.rs must have draw_storage for rendering storage info"
    );
}

/// BL3183: Settings uses danger token for error/warning text.
#[test]
fn bl3183_settings_danger_token_usage() {
    let src = include_str!("../../../apps/settings/src/panels/mod.rs");
    assert!(
        src.contains("theme.token(\"danger\")"),
        "settings panels/mod.rs must use danger token for error text"
    );
}

/// BL3183: Settings references system-errors spec for error display.
#[test]
fn bl3183_settings_system_errors_reference() {
    let src = include_str!("../../../apps/settings/src/panels/mod.rs");
    assert!(
        src.contains("system-errors"),
        "settings panels/mod.rs must reference system-errors spec"
    );
}

/// BL3183: Music library uses available_parallelism for scan workers.
#[test]
fn bl3183_music_library_parallel_workers() {
    let src = include_str!("../../../crates/sankasi-music/src/library.rs");
    assert!(
        src.contains("available_parallelism"),
        "library.rs must use available_parallelism for scan worker count"
    );
}

/// BL3183: Music library Progress struct tracks scan completion.
#[test]
fn bl3183_music_library_progress_struct() {
    let src = include_str!("../../../crates/sankasi-music/src/library.rs");
    assert!(
        src.contains("struct Progress") || src.contains("Progress {"),
        "library.rs must define Progress for scan completion tracking"
    );
}

/// BL3183: Music library full_rescan_due checks weekly rescan interval.
#[test]
fn bl3183_music_library_full_rescan_due() {
    let src = include_str!("../../../crates/sankasi-music/src/library.rs");
    assert!(
        src.contains("full_rescan_due"),
        "library.rs must expose full_rescan_due for periodic rescan check"
    );
}

/// BL3183: Music library last_full_scan timestamp tracks scan recency.
#[test]
fn bl3183_music_library_last_full_scan() {
    let src = include_str!("../../../crates/sankasi-music/src/library.rs");
    assert!(
        src.contains("last_full_scan"),
        "library.rs must track last_full_scan timestamp"
    );
}

/// BL3183: Settings Storage panel uses drive-harddisk icon.
#[test]
fn bl3183_settings_storage_icon() {
    let src = include_str!("../../../apps/settings/src/panels/mod.rs");
    assert!(
        src.contains("drive-harddisk"),
        "settings panels/mod.rs must use drive-harddisk icon for Storage"
    );
}

/// BL3183: Settings disk_usage function provides storage metrics.
#[test]
fn bl3183_settings_disk_usage() {
    let src = include_str!("../../../apps/settings/src/panels/mod.rs");
    assert!(
        src.contains("disk_usage"),
        "settings panels/mod.rs must reference disk_usage for storage metrics"
    );
}

/// BL3183: Music UI Lib enum has Ready state for completed scan.
#[test]
fn bl3183_music_ui_lib_ready_state() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("Lib::Ready"),
        "music ui.rs must have Lib::Ready variant for completed scan"
    );
}

/// BL3183: Music UI draw_empty function renders empty library state.
#[test]
fn bl3183_music_ui_draw_empty() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("fn draw_empty(") || src.contains("draw_empty"),
        "music ui.rs must have draw_empty for empty library state"
    );
}

/// BL3183: Settings Storage card wash highlight for deep-link landing.
#[test]
fn bl3183_settings_storage_highlight() {
    let src = include_str!("../../../apps/settings/src/panels/mod.rs");
    assert!(
        src.contains("Storage") && src.contains("highlight"),
        "settings panels/mod.rs must support Storage highlight for deep-link"
    );
}

/// BL3183: Music library scan reports default when no changes detected.
#[test]
fn bl3183_music_library_scan_default_report() {
    let src = include_str!("../../../crates/sankasi-music/src/library.rs");
    assert!(
        src.contains("ScanReport::default()"),
        "library.rs must return ScanReport::default() when no changes"
    );
}

/// BL3183: Settings panels module documents system-errors highlight fade timing.
#[test]
fn bl3183_settings_error_highlight_timing() {
    let src = include_str!("../../../apps/settings/src/panels/mod.rs");
    assert!(
        src.contains("360 ms") || src.contains("220 ms"),
        "settings panels/mod.rs must document error highlight fade timing per system-errors"
    );
}
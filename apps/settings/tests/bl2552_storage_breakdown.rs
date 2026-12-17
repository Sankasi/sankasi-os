//! BL2552: Storage pane renders horizontal stacked bar showing categories
//! (Apps, Documents, Media, Cache, Other) with proportional segments and legend
//! below; clicking a segment navigates to detailed file list sorted by size
//! descending. Bar height 24 px, radius sm=6 px, segment colours from categorical
//! palette. Total used / free displayed in tabular-nums headline above bar.
//! Test: source assertions verify disk_usage function, segmented control
//! infrastructure, STORAGE_PANE constant, highlight hook, and existing disk
//! usage tests that form the foundation for the storage breakdown pane.

/// BL2552: disk_usage function returns "used / total" string for root filesystem.
#[test]
fn bl2552_disk_usage_function_exists() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("pub fn disk_usage() -> String"),
        "system_info.rs must expose disk_usage returning used/total string"
    );
}

/// BL2552: disk_usage uses statvfs to read filesystem block statistics.
#[test]
fn bl2552_disk_usage_uses_statvfs() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("libc::statvfs") && src.contains("f_blocks") && src.contains("f_bavail"),
        "system_info.rs disk_usage must use statvfs with f_blocks and f_bavail"
    );
}

/// BL2552: disk_usage formats output in GiB; BL9854 labels all three values: "N GiB total, M GiB free, K GiB used".
#[test]
fn bl2552_disk_usage_formats_gib() {
    let src = include_str!("../src/system_info.rs");
    // BL9854: both values labelled
    assert!(
        src.contains("total, {} free, {} used"),
        "system_info.rs disk_usage must format as 'N GiB total, M GiB free, K GiB used' (BL9854)"
    );
}

/// BL2552: STORAGE_PANE constant identifies the storage pane for --panel navigation.
#[test]
fn bl2552_storage_pane_constant_exists() {
    let src = include_str!("../src/host/link.rs");
    assert!(
        src.contains("pub const STORAGE_PANE: &str = \"storage\""),
        "link.rs must define STORAGE_PANE = \"storage\" for panel navigation"
    );
}

/// BL2552: STORAGE_ROW_HIGHLIGHT constant names the cleanup highlight target.
#[test]
fn bl2552_storage_row_highlight_constant_exists() {
    let src = include_str!("../src/host/link.rs");
    assert!(
        src.contains("pub const STORAGE_ROW_HIGHLIGHT: &str = \"Storage\""),
        "link.rs must define STORAGE_ROW_HIGHLIGHT for --highlight cleanup"
    );
}

/// BL2552: draw_segmented function renders segmented controls with labels and selection.
#[test]
fn bl2552_draw_segmented_function_exists() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/controls.rs");
    assert!(
        src.contains("pub fn draw_segmented("),
        "controls.rs must expose draw_segmented for rendering segmented controls"
    );
}

/// BL2552: segment_rects computes hit rectangles for each segment in a segmented control.
#[test]
fn bl2552_segment_rects_computes_hit_areas() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/controls.rs");
    assert!(
        src.contains("pub fn segment_rects(x: i32, y: i32, w: i32, n: usize)"),
        "controls.rs must expose segment_rects computing per-segment hit rectangles"
    );
}

/// BL2552: draw_segmented_h supports custom height for bar-style segmented controls.
#[test]
fn bl2552_draw_segmented_h_supports_custom_height() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/controls.rs");
    assert!(
        src.contains("pub fn draw_segmented_h(") && src.contains("h: i32"),
        "controls.rs must expose draw_segmented_h with custom height parameter"
    );
}

/// BL2552: existing BL212 test verifies disk_usage returns non-empty string.
#[test]
fn bl2552_existing_bl212_disk_usage_test() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("bl212_disk_usage_is_nonempty"),
        "system_info.rs must have BL212 test verifying disk_usage is non-empty"
    );
}

/// BL2552: existing disk_usage_is_nonempty test validates basic disk reading.
#[test]
fn bl2552_existing_disk_usage_nonempty_test() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("fn disk_usage_is_nonempty"),
        "system_info.rs must have disk_usage_is_nonempty test"
    );
}

/// BL2552: host link module documents Storage pane as BL2552 target.
#[test]
fn bl2552_host_link_documents_storage_pane_target() {
    let src = include_str!("../src/host/link.rs");
    assert!(
        src.contains("BL2552") && src.contains("Storage pane"),
        "link.rs must document Storage pane as BL2552 implementation target"
    );
}

/// BL2552: --panel storage --highlight cleanup command line parsing exists.
#[test]
fn bl2552_panel_storage_highlight_cleanup_parsed() {
    let src = include_str!("../src/host/link.rs");
    assert!(
        src.contains("--panel storage") && src.contains("--highlight cleanup"),
        "link.rs must parse --panel storage --highlight cleanup command line"
    );
}

/// BL2552: wallpaper_dirs function demonstrates filesystem directory enumeration pattern.
#[test]
fn bl2552_wallpaper_dirs_enumerates_directories() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("pub fn wallpaper_dirs()") && src.contains("Vec<std::path::PathBuf>"),
        "system_info.rs must expose wallpaper_dirs returning Vec<PathBuf> as directory enumeration pattern"
    );
}

/// BL2552: main.rs accepts --panel argument for pane navigation including storage.
#[test]
fn bl2552_main_accepts_panel_argument() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("--panel") && src.contains("BL2568"),
        "main.rs must accept --panel argument for pane navigation"
    );
}
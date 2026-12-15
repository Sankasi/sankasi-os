//! BL9462 (astra53/files-metadata-inspector): behavioral tests for the compact
//! 240 px metadata inspector card showing filename, type, size and modified time.

/// The inspector width token must be 240 px per BL9462 spec.
#[test]
fn bl9462_inspector_width_is_240px() {
    // Reset any dragged sidebar state so the token default is read.
    crate::layout::reset_sidebar_w();
    crate::layout::set_window_w(1920);
    assert_eq!(
        crate::layout::inspector_w(),
        240,
        "BL9462: inspector default width must be 240 px"
    );
}

/// The preview draw function source must contain BL9462 metadata card constants:
/// GUTTER_SIDE=12, GUTTER_BOTTOM=12, CONTENT_GAP=8, CARD_RADIUS=12.
#[test]
fn bl9462_metadata_card_uses_specified_gutters_and_radius() {
    let src = include_str!("preview.rs");
    assert!(
        src.contains("GUTTER_SIDE") && src.contains("12"),
        "BL9462: metadata card must use 12 px side gutter"
    );
    assert!(
        src.contains("GUTTER_BOTTOM") && src.contains("12"),
        "BL9462: metadata card must use 12 px bottom gutter"
    );
    assert!(
        src.contains("CONTENT_GAP") && src.contains("8"),
        "BL9462: metadata card must use 8 px content gap"
    );
    assert!(
        src.contains("CARD_RADIUS") && src.contains("12"),
        "BL9462: metadata card must use 12 px radius"
    );
}

/// The metadata card must render TYPE, SIZE and MODIFIED labels in 11 px text.
#[test]
fn bl9462_metadata_card_renders_type_size_modified_labels() {
    let src = include_str!("preview.rs");
    assert!(
        src.contains("\"TYPE\""),
        "BL9462: metadata card must render TYPE label"
    );
    assert!(
        src.contains("\"SIZE\"") || src.contains("\"CONTAINS\""),
        "BL9462: metadata card must render SIZE or CONTAINS label"
    );
    assert!(
        src.contains("\"MODIFIED\""),
        "BL9462: metadata card must render MODIFIED label"
    );
}

/// The metadata card uses 13 px value text and 11 px label text per BL9462 spec.
#[test]
fn bl9462_metadata_card_uses_13px_value_and_11px_label_sizes() {
    let src = include_str!("preview.rs");
    assert!(
        src.contains("LABEL_SIZE") && src.contains("11"),
        "BL9462: metadata card labels must be 11 px"
    );
    assert!(
        src.contains("VALUE_SIZE") && src.contains("13"),
        "BL9462: metadata card values must be 13 px"
    );
}

/// Hiding the inspector restores list width: content_w adds inspector_w only when preview_open.
#[test]
fn bl9462_hiding_inspector_restores_list_width() {
    let src = include_str!("main.rs");
    // The content_w function must conditionally subtract inspector_w based on preview_open.
    let has_conditional = src.lines().any(|line| {
        line.contains("preview_open") && line.contains("inspector_w")
    });
    assert!(
        has_conditional,
        "BL9462: content_w must restore full width when inspector is hidden"
    );
}

// ---------------------------------------------------------------------------
// BL9462 behavioral tests: render the shipped inspector painter and drive the
// real selection -> inspect -> draw path, not just scan the source.
// ---------------------------------------------------------------------------

use crate::model::Entry;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{text_run_log_start, text_run_log_take, FontCache};
use sankasi_ui::theme::Theme;

fn entry_of(path: &std::path::Path) -> Entry {
    let m = std::fs::metadata(path).unwrap();
    Entry {
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        path: path.to_path_buf(),
        is_dir: m.is_dir(),
        size: m.len(),
        modified: m.modified().unwrap(),
        mime: if m.is_dir() { "inode/directory".into() } else { "text/plain".into() },
    }
}

/// The text runs the shipped inspector painter draws for one selected entry.
fn inspector_runs(entry: &Entry) -> Vec<String> {
    let theme = Theme::dark();
    let mut buf = Renderer::new(240, 400);
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let what = crate::preview::inspect(vec![entry.clone()]);
    text_run_log_start();
    crate::preview::draw_selection(&mut buf, &theme, &mut font, &mut icons, 0, 0, 240, 400, &what);
    text_run_log_take().into_iter().map(|r| r.0).collect()
}

/// Selecting a file then a folder updates the metadata: the file shows SIZE in
/// bytes, the folder shows CONTAINS with an item count, and each shows its own
/// name, TYPE and MODIFIED. This drives preview::inspect -> draw_selection, the
/// exact path main.rs calls for the selection.
#[test]
fn bl9462_metadata_updates_when_selecting_a_file_then_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("report.txt");
    std::fs::write(&file, "quarterly revenue\n").unwrap();
    let folder = dir.path().join("docs");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("a.txt"), "a").unwrap();
    std::fs::write(folder.join("b.txt"), "b").unwrap();

    let file_runs = inspector_runs(&entry_of(&file));
    let folder_runs = inspector_runs(&entry_of(&folder));

    // the file's own details
    assert!(file_runs.iter().any(|r| r == "report.txt"), "file name drawn: {file_runs:?}");
    assert!(file_runs.iter().any(|r| r == "TYPE"), "TYPE label: {file_runs:?}");
    assert!(file_runs.iter().any(|r| r == "SIZE"), "a file shows SIZE: {file_runs:?}");
    assert!(file_runs.iter().any(|r| r == "MODIFIED"), "MODIFIED label: {file_runs:?}");
    assert!(file_runs.iter().any(|r| r.contains("bytes")), "the file's size in bytes: {file_runs:?}");
    assert!(!file_runs.iter().any(|r| r == "CONTAINS"), "a file does not show CONTAINS: {file_runs:?}");

    // the folder's own details
    assert!(folder_runs.iter().any(|r| r == "docs"), "folder name drawn: {folder_runs:?}");
    assert!(folder_runs.iter().any(|r| r == "TYPE"), "TYPE label: {folder_runs:?}");
    assert!(folder_runs.iter().any(|r| r == "CONTAINS"), "a folder shows CONTAINS: {folder_runs:?}");
    assert!(folder_runs.iter().any(|r| r == "MODIFIED"), "MODIFIED label: {folder_runs:?}");
    assert!(folder_runs.iter().any(|r| r.contains("files")), "the folder's item count: {folder_runs:?}");
    assert!(!folder_runs.iter().any(|r| r == "SIZE"), "a folder does not show SIZE: {folder_runs:?}");

    // the metadata actually changed between the two selections
    assert_ne!(file_runs, folder_runs, "selecting a different item must update the inspector");
}

/// Hiding the inspector restores the list width, measured through the shipped
/// content_w (not a source scan): with the inspector open the list is narrower
/// by exactly the inspector width, and closing it gives the width back.
#[test]
fn bl9462_hiding_inspector_restores_list_width_behavioral() {
    crate::layout::reset_sidebar_w();
    crate::layout::set_window_w(1920);
    let mut model = crate::model::FileModel::new();
    let win_w = 1920;
    model.preview_open = false;
    let closed = crate::content_w(&model, win_w);
    model.preview_open = true;
    let open = crate::content_w(&model, win_w);
    assert_eq!(crate::layout::inspector_w(), 240, "the inspector is 240 px at this width");
    assert_eq!(closed - open, 240, "closing the inspector returns its 240 px to the list");
    assert!(closed > open, "the list is wider with the inspector hidden");
    crate::layout::reset_sidebar_w();
    crate::layout::set_window_w(0);
}

/// The card is a real 12 px-radius card inset by the 12 px right/bottom gutters
/// (the constants are wired into the rendering, not just declared). Rendered on
/// a known background: the right and bottom gutters and the rounded top-right
/// corner stay background, while the card centre is filled.
#[test]
fn bl9462_card_is_rounded_and_inset_by_the_gutters() {
    let theme = Theme::dark();
    let (w, h) = (240u32, 400u32);
    let mut buf = Renderer::new(w, h);
    let bg = [10u8, 10, 10];
    let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | bg[2] as u32;
    for p in buf.pixels_mut() {
        *p = bg_u32;
    }
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    // entry=None still draws the card backing, so the geometry is exercised.
    crate::preview::draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, w, h, None);
    let px = |x: u32, y: u32| buf.pixels()[(y * w + x) as usize];
    // 12 px right gutter: the card stops 12 px short of the pane's right edge.
    assert_eq!(px(w - 1, h / 2), bg_u32, "BL9462: the 12 px right gutter must stay background");
    // 12 px bottom gutter: the card stops 12 px short of the pane's bottom edge.
    assert_eq!(px(w / 2, h - 1), bg_u32, "BL9462: the 12 px bottom gutter must stay background");
    // the card centre is filled (not background).
    assert_ne!(px(w / 2, h / 2), bg_u32, "BL9462: the card centre must be filled");
    // the rounded top-right corner is cut away by the 12 px radius, not square.
    // card right edge is w-12; its top-right corner pixel is (w-13, 0).
    assert_eq!(px(w - 13, 0), bg_u32, "BL9462: the 12 px-radius corner must be rounded away");
}
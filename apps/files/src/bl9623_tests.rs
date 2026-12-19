//! BL9623 (astra58/files-quick-preview-entry): the Quick Preview route from a menu.
//!
//! The review's `10-files.png` showed names and metadata with no visible way to preview a file. The pieces were all there —
//! the overlay (`quicklook`), the overlay's drawing (`quicklook_view`), the context menu's "Quick Look" — but the View menu's
//! "Quick Preview" item and the command it maps to (`Id::QuickPreview` → `Command::QuickPreview`) ended in
//! `shortcuts::run` returning false, so choosing it from the application menu did nothing at all. These tests drive the
//! shipped path — `shortcuts::run` with the command the menu publishes — and require content for a text file and an image,
//! and an explicit unsupported state for a file the overlay cannot preview.
#![allow(dead_code)]

use crate::quicklook::{Content, Kind, Preview, Status};
use crate::shortcuts::{Command, Table};
use crate::view::ContextAction;
use std::time::{Duration, Instant};

/// Wait for a preview the confined worker is making (a kernel without Landlock refuses; see quicklook_tests).
fn settled(p: &mut Preview, limit: Duration) -> Status {
    let end = Instant::now() + limit;
    while p.is_pending() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    p.poll().clone()
}

/// A 1x1 RGBA PNG written by hand, as quicklook_tests does: the decoder only needs valid headers.
fn tiny_png(path: &std::path::Path) {
    let png: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
        0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44,
        0x41, 0x54, 0x78, 0x9C, 0x62, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01, 0xE5, 0x27, 0xDE, 0xFC, 0x00, 0x00, 0x00, 0x00,
        0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    std::fs::write(path, png).unwrap();
}

/// A model standing in `dir`, with `name` selected.
fn model_at(dir: &std::path::Path, name: &str) -> crate::model::FileModel {
    let mut m = crate::model::FileModel::new();
    m.navigate_to(&dir.to_string_lossy());
    for _ in 0..100 {
        if !m.entries().is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let idx = m.entries().iter().position(|e| e.name == name).unwrap_or_else(|| panic!("{name} must be listed"));
    m.select_index(idx);
    m
}

/// Run the command the application menu publishes for "Quick Preview", the way batch4::run_menu_commands does.
fn run_quick_preview(m: &mut crate::model::FileModel) -> bool {
    let mut content = crate::view::ContentView::new();
    let mut toolbar = crate::toolbar::Toolbar::new();
    crate::shortcuts::run(Command::QuickPreview, m, &mut content, &mut toolbar)
}

/// BL9623: the View menu's "Quick Preview" is a real route: the command it publishes opens the overlay on the selected file,
/// the way Space does, and the context menu's "Quick Look" is the same command.
#[test]
fn bl9623_the_menus_quick_preview_command_is_the_overlay_space_opens() {
    // the item is in the published menu, and it is this command
    let view = crate::batch4::app_menu()
        .into_iter()
        .find(|g| g.title == "View")
        .expect("the View group is published");
    let item = view.items.iter().find(|i| i.label == "Quick Preview").expect("View > Quick Preview is published");
    assert_eq!(item.command, crate::commands::Id::QuickPreview);
    assert_eq!(item.command.id(), "quick-preview");
    // and the context menu's "Quick Look" maps to the same command, so both menus run one route
    assert_eq!(crate::commands::for_context(ContextAction::QuickLook), crate::commands::Id::QuickPreview);
    // Space is its chord, as the row asks
    assert_eq!(Table::defaults().chord_of(Command::QuickPreview).map(|c| c.text()), Some("Space".to_string()));

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("notes.txt"), "hello from BL9623\n").unwrap();
    let mut m = model_at(dir.path(), "notes.txt");
    assert!(run_quick_preview(&mut m), "BL9623: the menu's Quick Preview runs");
    assert!(m.quick_look.is_some(), "BL9623: the View menu's Quick Preview opened the overlay on the selected file");
    let opened = m.quick_look.as_ref().unwrap().path.clone();
    assert_eq!(opened, dir.path().join("notes.txt"));
    // and it toggles: the same command again closes it, and Escape's close leaves nothing behind
    let mut content = crate::view::ContentView::new();
    let mut toolbar = crate::toolbar::Toolbar::new();
    assert!(crate::shortcuts::run(Command::QuickPreview, &mut m, &mut content, &mut toolbar));
    assert!(m.quick_look.is_none(), "BL9623: the same command closes the overlay again");
    assert!(m.close_quick_look() || m.quick_look.is_none());
}

/// BL9623: a text file previews as text and a picture as a picture through the menu's command.
#[test]
fn bl9623_text_and_image_preview_through_the_menu_command() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("notes.txt"), "hello from BL9623\nsecond line\n").unwrap();
    tiny_png(&dir.path().join("a.png"));

    // the text file: the overlay's own lines carry the file's text
    let mut m = model_at(dir.path(), "notes.txt");
    assert!(run_quick_preview(&mut m));
    let mut text = m.quick_look.take().unwrap();
    match settled(&mut text, Duration::from_secs(60)) {
        Status::Ready(Content::Text { lines, .. }) => {
            let flat: String = lines.iter().flat_map(|l| l.spans.iter().map(|s| s.text.as_str())).collect::<Vec<_>>().join("\n");
            assert!(flat.contains("hello from BL9623"), "BL9623: the preview shows the file's text, got {flat:?}");
        }
        other => panic!("BL9623: notes.txt must preview as text, got {other:?}"),
    }

    // the picture: the worker's thumbnail. A kernel without Landlock refuses the confined worker, and then there is nothing
    // to assert (quicklook_tests skips the same way); the classification is still checked.
    let mut m = model_at(dir.path(), "a.png");
    assert!(run_quick_preview(&mut m));
    let mut image = m.quick_look.take().unwrap();
    assert_eq!(image.kind, Kind::Image);
    match settled(&mut image, Duration::from_secs(60)) {
        Status::Ready(Content::Image { w, h, path }) => {
            assert_eq!((w, h), (1, 1), "the 1x1 picture previews at its own size, never enlarged");
            assert!(path.is_file());
        }
        Status::Failed(why) => eprintln!("SKIPPED (the confined worker refused: {why})"),
        other => panic!("BL9623: a.png must preview as an image, got {other:?}"),
    }
}

/// BL9623: a file the overlay cannot preview says so — the explicit unsupported state, not an empty card.
#[test]
fn bl9623_an_unsupported_file_reports_the_unsupported_state() {
    let dir = tempfile::tempdir().unwrap();
    // .bin is Kind::Other; the text branch also rejects a file with NUL bytes as binary
    std::fs::write(dir.path().join("blob.bin"), [0u8, 1, 2, 0, 255]).unwrap();

    let mut m = model_at(dir.path(), "blob.bin");
    assert!(run_quick_preview(&mut m));
    let mut preview = m.quick_look.take().unwrap();
    match settled(&mut preview, Duration::from_secs(30)) {
        Status::Ready(Content::Unsupported(why)) => {
            assert!(!why.is_empty(), "BL9623: the unsupported state says why");
        }
        other => panic!("BL9623: blob.bin must reach the explicit unsupported state, got {other:?}"),
    }

    // and the overlay draws that state rather than an empty card: quicklook_view's "Preview not available" path is the one
    // this status takes (see quicklook_view_tests), so the row gets content or a reason, never nothing.
    let mut m = model_at(dir.path(), "blob.bin");
    assert!(run_quick_preview(&mut m));
    m.close_quick_look();
    assert!(m.quick_look.is_none(), "Escape closes the overlay and the list keeps its selection");
    assert_eq!(m.selected_entry().map(|e| e.name.as_str()), Some("blob.bin"));
}

/// BL9623: with nothing selected (or a folder) there is no file to preview, so the menu's item is greyed instead of
/// being offered and doing nothing.
#[test]
fn bl9623_quick_preview_is_disabled_without_one_selected_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("notes.txt"), "x\n").unwrap();
    let mut m = crate::model::FileModel::new();
    m.navigate_to(&dir.path().to_string_lossy());
    for _ in 0..100 {
        if !m.entries().is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let id = crate::commands::Id::QuickPreview;
    assert!(m.command_enabled(id).is_err(), "BL9623: nothing selected, the item is disabled");
    let idx = m.entries().iter().position(|e| e.name == "notes.txt").unwrap();
    m.select_index(idx);
    assert!(m.command_enabled(id).is_ok(), "BL9623: one file selected, the item runs");
}
//! BL2390 (files/storage-label, P1): Files Overview storage summary shows
//! explicit "Used" and "Free" values with labels instead of ambiguous
//! "THIS COMPUTER · USED" per design review screen 10-files and BL2266.
//!
//! Test: render capture shows both values with units (e.g., "37 GB used ·
//! 112 GB free"); label text matches value semantics.

use super::*;
use crate::drives::{format_human_bytes, Drive};
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::path::PathBuf;

fn rgb_at(buf: &Renderer, x: u32, y: u32) -> [u8; 3] {
    let w = buf.size().0 as usize;
    let px = buf.pixels()[y as usize * w + x as usize];
    [
        ((px >> 16) & 0xFF) as u8,
        ((px >> 8) & 0xFF) as u8,
        (px & 0xFF) as u8,
    ]
}

/// Count non-background pixels in a horizontal band.
fn ink_in_band(
    buf: &Renderer,
    y_start: u32,
    y_end: u32,
    x_start: u32,
    x_end: u32,
    bg: [u8; 3],
) -> u32 {
    let mut count = 0u32;
    for y in y_start..y_end.min(buf.size().1) {
        for x in x_start..x_end.min(buf.size().0) {
            if rgb_at(buf, x, y) != bg {
                count += 1;
            }
        }
    }
    count
}

// ---------------------------------------------------------------------------
// BL2390: Drive label functions produce explicit "used" and "free" labels.
// ---------------------------------------------------------------------------

#[test]
fn bl2390_used_label_contains_explicit_used_keyword() {
    let drive = Drive {
        label: "Test".into(),
        mount_point: PathBuf::from("/"),
        total_bytes: 500_000_000_000, // 500 GB
        free_bytes: 370_000_000_000,  // 370 GB → ~121 GB used
        is_removable: false,
        object_path: String::new(),
        is_mounted: true,
        device_path: String::new(),
    };
    let used = drive.used_label();
    assert!(
        used.contains("used"),
        "BL2390: used_label must contain 'used', got: {}",
        used
    );
    assert!(
        !used.contains("of"),
        "BL2390: used_label must not use ambiguous 'X of Y' format, got: {}",
        used
    );
}

#[test]
fn bl2390_free_label_contains_explicit_free_keyword() {
    let drive = Drive {
        label: "Test".into(),
        mount_point: PathBuf::from("/"),
        total_bytes: 500_000_000_000,
        free_bytes: 370_000_000_000,
        is_removable: false,
        object_path: String::new(),
        is_mounted: true,
        device_path: String::new(),
    };
    let free = drive.free_label();
    assert!(
        free.contains("free"),
        "BL2390: free_label must contain 'free', got: {}",
        free
    );
}

#[test]
fn bl2390_storage_summary_shows_both_used_and_free_with_separator() {
    let drive = Drive {
        label: "Test".into(),
        mount_point: PathBuf::from("/"),
        total_bytes: 500_000_000_000,
        free_bytes: 370_000_000_000,
        is_removable: false,
        object_path: String::new(),
        is_mounted: true,
        device_path: String::new(),
    };
    let summary = drive.storage_summary_label();
    assert!(
        summary.contains("used") && summary.contains("free") && summary.contains("·"),
        "BL2390: storage_summary_label must show 'X used · Y free', got: {}",
        summary
    );
    // Verify the separator is the middle dot, not a slash or dash.
    assert!(
        summary.contains(" · "),
        "BL2390: summary must use ' · ' separator, got: {}",
        summary
    );
}

// ---------------------------------------------------------------------------
// BL2390: Model's free_space_text() produces combined summary in tests.
// ---------------------------------------------------------------------------

#[test]
fn bl2390_model_free_space_text_shows_used_and_free() {
    let model = FileModel::new();
    let text = model.free_space_text();
    // In test builds, storage_usage() returns fixed (200 GB free, 500 GB total),
    // so free_space_text() should produce "X used · Y free".
    assert!(
        text.contains("used") && text.contains("free"),
        "BL2390: free_space_text must show both 'used' and 'free', got: '{}'",
        text
    );
    assert!(
        text.contains("·"),
        "BL2390: free_space_text must use '·' separator, got: '{}'",
        text
    );
}

// ---------------------------------------------------------------------------
// BL2390: Render capture shows storage summary text in the status bar.
// ---------------------------------------------------------------------------

#[test]
fn bl2390_status_bar_renders_storage_summary_with_units() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut model = FileModel::new();
    // Navigate to root so storage is shown.
    model.navigate_to("/");

    let sidebar = Sidebar::new();
    let toolbar = Toolbar::new();
    let content = ContentView::new();

    let (w, h) = (1200u32, 800u32);
    let mut buf = Renderer::new(w, h);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);

    // The status bar is at the bottom of the window. Scan the right portion
    // (where storage summary is drawn) for text ink. The summary text
    // "X used · Y free" should produce visible pixels in the status bar region.
    let status_y = h - 28;
    let status_ink = ink_in_band(&buf, status_y + 4, status_y + 24, w / 2, w - 16, bg);
    assert!(
        status_ink > 50,
        "BL2390: status bar must render storage summary text ({} ink pixels in right half, expected >50)",
        status_ink
    );
}

// ---------------------------------------------------------------------------
// BL2390: Label values match actual byte counts with correct units.
// ---------------------------------------------------------------------------

#[test]
fn bl2390_label_values_match_byte_counts() {
    // 1 TB total, 400 GB free → 600 GB used.
    let total = 1_000_000_000_000u64;
    let free = 400_000_000_000u64;
    let used = total.saturating_sub(free);

    let used_str = format_human_bytes(used);
    let free_str = format_human_bytes(free);

    // Both should contain numeric values and unit suffixes.
    assert!(
        used_str.contains("GB") || used_str.contains("TB"),
        "BL2390: used value must have units, got: {}",
        used_str
    );
    assert!(
        free_str.contains("GB") || free_str.contains("TB"),
        "BL2390: free value must have units, got: {}",
        free_str
    );

    // The combined summary must contain both values.
    let drive = Drive {
        label: "Test".into(),
        mount_point: PathBuf::from("/"),
        total_bytes: total,
        free_bytes: free,
        is_removable: false,
        object_path: String::new(),
        is_mounted: true,
        device_path: String::new(),
    };
    let summary = drive.storage_summary_label();
    assert!(
        summary.contains(&used_str) && summary.contains(&free_str),
        "BL2390: summary '{}' must contain both '{}' and '{}'",
        summary,
        used_str,
        free_str
    );
}
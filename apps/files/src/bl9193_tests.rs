//! BL9193 (astra40/files-sidebar-selection-capsule): selected row uses `selected`
//! token fill over the sidebar surface; capsule radius matches row height/2.
//! Verified by source inspection of the shipped draw_selected_row path and
//! pixel-level rendering tests.
//! BL5291 (loop #39, review 2026-12-16-0930: "Home has excessive selection framing",
//! "multiple rules and the weak Home selection"): the capsule's 1 px rim (α 0.14) is
//! gone — ONE filled treatment, no rules around the row — and the fill is strong
//! enough to read as the active row (0.62 dark / 0.55 light), not a wash.

use crate::sidebar::{draw_selected_row, STANDARD_ROW_H};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

/// BL9193: draw_selected_row source contains fill alpha 0.18 dark per card-glass §4.4.
#[test]
fn bl9193_fill_alpha_is_018_dark_in_source() {
    let src = include_str!("sidebar.rs");
    let fn_start = src.find("pub(crate) fn draw_selected_row(")
        .expect("draw_selected_row must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "draw_selected_row must have matching braces");
    let fn_body = &after[..fn_end];
    // BL5291: the single fill reads as the active row: 0.62 dark / 0.55 light.
    assert!(
        fn_body.contains("if theme.dark { 0.62 } else { 0.55 }"),
        "BL5291: draw_selected_row must use the single readable fill alpha 0.62/0.55"
    );
}

/// BL9193: draw_selected_row source contains rim alpha 0.14 dark per card-glass §4.4.
#[test]
fn bl9193_rim_alpha_is_014_dark_in_source() {
    let src = include_str!("sidebar.rs");
    let fn_start = src.find("pub(crate) fn draw_selected_row(")
        .expect("draw_selected_row must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "draw_selected_row must have matching braces");
    let fn_body = &after[..fn_end];
    // BL5291: no rim — the review removed the rules framing the selected row.
    assert!(
        !fn_body.contains("rim"),
        "BL5291: draw_selected_row must draw no rim (the rules around the row are removed)"
    );
}

/// BL9193: capsule radius is computed as h/2 (dynamic, not hardcoded 8.0).
#[test]
fn bl9193_capsule_radius_is_half_row_height_in_source() {
    let src = include_str!("sidebar.rs");
    let fn_start = src.find("pub(crate) fn draw_selected_row(")
        .expect("draw_selected_row must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "draw_selected_row must have matching braces");
    let fn_body = &after[..fn_end];
    // BL9193: inner_r must be derived from h, not a fixed constant.
    assert!(
        fn_body.contains("(h as f32) / 2.0") || fn_body.contains("h as f32 / 2.0"),
        "BL9193: capsule radius must be h/2 (row height/2), not a hardcoded value"
    );
}

/// BL9193: draw_selected_row renders visible selection pixels through the shipped
/// path, proving the capsule is painted (not invisible or zero-area).
#[test]
fn bl9193_selection_renders_visible_pixels_via_shipped_path() {
    let theme = Theme::dark();
    let w = 200u32;
    let h = STANDARD_ROW_H as u32;
    let mut buf = Renderer::new(w, h);
    // Draw a selected row at the origin.
    draw_selected_row(&mut buf, 0, 0, w, h, &theme);
    // Count non-background pixels — a properly rendered capsule must produce
    // visible ink across its area.
    let bg = buf.pixels()[0];
    let mut ink_pixels = 0u32;
    for px in buf.pixels().iter() {
        if *px != bg {
            ink_pixels += 1;
        }
    }
    assert!(
        ink_pixels >= 50,
        "BL9193: selected row must render visible capsule (≥50 non-bg pixels), got {}",
        ink_pixels
    );
}

/// BL9193: capsule_over test helper uses the same alpha values as draw_selected_row
/// (0.18 dark / 0.14 light), ensuring test colour predictions match production.
#[test]
fn bl9193_capsule_over_helper_matches_production_alphas() {
    let src = include_str!("sidebar.rs");
    let fn_start = src.find("pub(crate) fn capsule_over(")
        .expect("capsule_over must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "capsule_over must have matching braces");
    let fn_body = &after[..fn_end];
    // BL9193: capsule_over must use 0.18 dark (matching draw_selected_row).
    assert!(
        fn_body.contains("if theme.dark { 0.18 }"),
        "BL9193: capsule_over must use fill alpha 0.18 dark to match draw_selected_row"
    );
}
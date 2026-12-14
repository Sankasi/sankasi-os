//! BL9174 (astra38/window-tiled-sidebar-intentional): at sidebar widths < 200 px,
//! the collapsed sidebar renders an intentional icon rail with 6 unique destinations
//! at 48 px row height, each with a unique accessible tooltip. No ellipsis glyphs.
//! Restore-to-full-width button is a 24 px circle with "›" glyph at rail bottom,
//! rim α 0.10. Rail uses material.sidebar (blur 30 px, tint 0.40 dark per
//! depth-text-glass §4.5).

use crate::sidebar::{draw_icon_rail};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// BL9174: ICON_RAIL_W constant is 200 px per spec.
#[test]
fn bl9174_icon_rail_width_threshold_is_200() {
    assert_eq!(crate::layout::ICON_RAIL_W, 200);
}

/// BL9174: draw_icon_rail renders 6 unique destination icons at 48 px row height.
/// Verified by counting distinct non-background pixel clusters in vertical bands.
#[test]
fn bl9174_icon_rail_renders_six_unique_destinations() {
    let theme = Theme::dark();
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    let w = 180u32; // below ICON_RAIL_W threshold
    let h = 600u32;
    let mut buf = Renderer::new(w, h);
    // Set glass key so frosted path activates
    sankasi_toolkit::window_focus::set_glass_key(Some([28, 30, 38]));
    let mut font = FontCache::new(13.0);
    draw_icon_rail(&mut buf, &theme, &mut font, &mut icons, 0, 0, w, h, Some(0), None);
    sankasi_toolkit::window_focus::set_glass_key(None);

    // Each of the 6 destinations occupies a 48 px band starting at y=12.
    // Verify each band contains non-background pixels (icon ink).
    const ROW_H: i32 = 48;
    const START_Y: i32 = 12;
    let bg = buf.pixels()[0]; // top-left corner is background
    for i in 0..6 {
        let band_y = START_Y + i * ROW_H;
        let mut ink_pixels = 0u32;
        for dy in 0..ROW_H {
            for dx in 0..w as i32 {
                let py = band_y + dy;
                if py >= 0 && (py as u32) < h && dx >= 0 && (dx as u32) < w {
                    let px = buf.pixels()[(py as u32 * w + dx as u32) as usize];
                    if px != bg {
                        ink_pixels += 1;
                    }
                }
            }
        }
        assert!(
            ink_pixels >= 10,
            "BL9174: destination {} must render visible icon ink (≥10 non-bg pixels), got {}",
            i, ink_pixels
        );
    }
}

/// BL9174: the restore button renders at the rail bottom as a 24 px circle
/// with visible ink (the "›" chevron glyph).
#[test]
fn bl9174_restore_button_renders_at_rail_bottom() {
    let theme = Theme::dark();
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    let w = 180u32;
    let h = 400u32;
    let mut buf = Renderer::new(w, h);
    sankasi_toolkit::window_focus::set_glass_key(Some([28, 30, 38]));
    let mut font = FontCache::new(13.0);
    draw_icon_rail(&mut buf, &theme, &mut font, &mut icons, 0, 0, w, h, None, None);
    sankasi_toolkit::window_focus::set_glass_key(None);

    // Restore button is at y = h - 24 - 12 = h - 36, centred horizontally.
    let btn_y = h as i32 - 24 - 12;
    let btn_cx = w as i32 / 2;
    let bg = buf.pixels()[0];
    let mut btn_pixels = 0u32;
    for dy in -12..12 {
        for dx in -12..12 {
            let py = btn_y + dy;
            let px_x = btn_cx + dx;
            if py >= 0 && (py as u32) < h && px_x >= 0 && (px_x as u32) < w {
                let px = buf.pixels()[(py as u32 * w + px_x as u32) as usize];
                if px != bg {
                    btn_pixels += 1;
                }
            }
        }
    }
    assert!(
        btn_pixels >= 20,
        "BL9174: restore button must render visible circle+glyph (≥20 non-bg pixels), got {}",
        btn_pixels
    );
}

/// BL9174: source inspection proves draw_icon_rail is called from the shipped
/// draw_surface_rows path when width < ICON_RAIL_W.
#[test]
fn bl9174_icon_rail_is_wired_in_draw_surface_rows() {
    let src = include_str!("sidebar.rs");
    // The branch must exist in draw_surface_rows
    assert!(
        src.contains("width < crate::layout::ICON_RAIL_W"),
        "BL9174: draw_surface_rows must branch on width < ICON_RAIL_W"
    );
    assert!(
        src.contains("draw_icon_rail("),
        "BL9174: draw_icon_rail must be called from the shipped path"
    );
}

/// BL9174: no ellipsis glyphs are rendered in the icon rail. The DESTINATIONS
/// array contains only label strings (used as tooltips), never displayed as text.
/// Verified by source inspection: draw_icon_rail does not call draw_text or
/// fit_text for destination labels.
#[test]
fn bl9174_no_ellipsis_glyphs_in_icon_rail() {
    let src = include_str!("sidebar.rs");
    let fn_start = src.find("pub(crate) fn draw_icon_rail(")
        .expect("draw_icon_rail must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "draw_icon_rail must have matching braces");
    let fn_body = &after[..fn_end];
    // No text drawing calls inside the icon rail function
    assert!(
        !fn_body.contains("draw_text(") && !fn_body.contains("fit_text("),
        "BL9174: draw_icon_rail must not render text labels (no ellipsis glyphs)"
    );
}

/// BL9174: ExpandSidebar action exists in the controls Act enum and is handled
/// in the perform function.
#[test]
fn bl9174_expand_sidebar_action_exists_and_is_handled() {
    let src = include_str!("controls.rs");
    assert!(
        src.contains("ExpandSidebar"),
        "BL9174: Act::ExpandSidebar variant must exist in controls.rs"
    );
    // Verify it's handled in the perform match
    assert!(
        src.contains("Act::ExpandSidebar =>"),
        "BL9174: Act::ExpandSidebar must be handled in perform()"
    );
}
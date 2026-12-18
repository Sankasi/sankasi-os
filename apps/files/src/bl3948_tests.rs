//! BL3948: remove duplicate storage indicator from footer. The sidebar already
//! shows per-drive capacity bars with used/free labels; the footer's redundant
//! meter bar and "X used · Y free" text created visual duplication and an
//! unresolved lower sidebar area (design defect-hunt review 1 Dec 11:04).

use super::*;
use crate::sidebar::Sidebar;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

/// Render a frame and count non-background pixels in the footer region
/// to the right of where status text ends (where the storage meter was).
fn footer_right_pixels(model: &FileModel) -> u32 {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    let sidebar = Sidebar::new();
    let toolbar = crate::toolbar::Toolbar::new();
    let content = crate::view::ContentView::new();
    let w = 1280u32;
    let h = 720u32;
    let mut buf = Renderer::new(w, h);
    buf.clear(theme.token("window").unwrap_or(theme.panel));
    draw_frame(&mut buf, &theme, &mut font, &mut icons, model, &sidebar, &toolbar, &content);

    // Footer region: bottom 28px, rightmost 200px (where meter + summary were).
    // Skip the first pixel row (status_y) which contains the scrolling-edge
    // highlight line — that is a legitimate UI element, not storage residue.
    let statusbar_h = 28u32;
    let footer_y_start = h - statusbar_h + 1;
    let footer_x_start = w - 200;
    // BL4236: statusbar fills with window bg (draw_frame uses window_focus::root(window)),
    // not sidebar colour. Match what draw_frame actually paints.
    // BL10000 (files/body-not-solid-light-unreadable, P0): the footer band is the owner's solid body now
    // (draw_frame fills layout::body_rects with it in every path), so that — not the theme's window token — is the
    // background a storage meter would have to stand out against.
    let bg = crate::view::body_fill(&theme);
    let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
    let mut non_bg = 0u32;
    for y in footer_y_start..h {
        for x in footer_x_start..w {
            let idx = (y * w + x) as usize;
            if buf.pixels()[idx] != bg_u32 {
                non_bg += 1;
            }
        }
    }
    non_bg
}

#[test]
fn bl3948_footer_no_longer_renders_storage_meter_or_summary() {
    let model = FileModel::new();
    let pixels = footer_right_pixels(&model);
    // With the footer storage indicator removed, the rightmost 200px of the
    // footer should be entirely background colour (no meter bar, no text).
    assert_eq!(
        pixels, 0,
        "BL3948: footer must not render any storage indicator pixels (got {} non-bg pixels)",
        pixels
    );
}

#[test]
fn bl3948_sidebar_still_renders_storage_rows() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let _model = FileModel::new();
    let sidebar = Sidebar::new();
    let w = 256u32;
    let h = 720u32;
    let mut buf = Renderer::new(w, h);
    let bg = theme.token("sidebar").unwrap_or(theme.side);
    let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
    buf.clear(bg);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, w, None);

    // The sidebar storage card starts below places and contains at least one
    // row with ink (capacity bar, labels). Check that some non-background
    // pixels exist in the storage card region.
    let storage_card_y = 24 + 180 + 12 + 18; // approximate: places card + gap + header
    let mut ink = 0u32;
    for y in storage_card_y..(storage_card_y + 120).min(h) {
        for x in 8..w.saturating_sub(8) {
            let idx = (y * w + x) as usize;
            if buf.pixels()[idx] != bg_u32 {
                ink += 1;
            }
        }
    }
    assert!(
        ink > 100,
        "BL3948: sidebar must still render storage rows with visible ink (got {} pixels)",
        ink
    );
}


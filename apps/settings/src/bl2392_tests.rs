//! BL2392 (settings/frame-proportions, P1): Settings floating window initial proportions fit content
//! without excessive vertical vacancy: header clearance ≥ 12 px above pane heading, outer corners
//! exactly 14 px (lg), and visible scroll continuation cue when content overflows per design review
//! shared Settings frame finding and depth-text-glass-rev1.md §4.1. Test: render capture of sparse
//! pane (About) shows balanced vertical distribution; dense pane (Keyboard) shows bottom fade
//! gradient or scrollbar.

use super::*;
use crate::panels::Panel;
use sankasi_ui::theme::Theme;

/// The panel index matching `want`, or panic.
fn pane_index(want: fn(&Panel) -> bool) -> usize {
    PANELS.iter().position(|p| want(p)).expect("panel not found")
}

/// Render a full Settings frame at the given size with the given active panel.
fn render_pane(w: u32, h: u32, panel: usize) -> Renderer {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new(w, h);
    let mut state = SettingsState::new();
    state.set_active_panel(panel);
    let mut fm = FocusManager::new();
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    buf
}

fn rgb_at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * buf.size().0 + x as u32) as usize])
}

/// The window surface colour (the panel token used for the content area background).
fn window_bg(theme: &Theme) -> [u8; 3] {
    theme.token("window").unwrap_or(theme.panel)
}

#[test]
fn bl2392_header_clearance_at_least_12px_above_pane_heading() {
    // draw_frame_hover places content at content_y = 16 (line 1039 of main.rs).
    // This is the gap between the top of the window and the first pane element (the heading/card).
    // BL2392 requires this clearance to be ≥ 12 px.
    let about = pane_index(|p| matches!(p, Panel::About));
    let buf = render_pane(1280, 900, about);
    let theme = Theme::dark();
    let bg = window_bg(&theme);

    // Scan the content column (past the sidebar + 32 px margin) for the first non-background pixel.
    let content_x = layout::SIDEBAR_W as i32 + 40;
    let mut first_content_y = None;
    for y in 0..buf.size().1 as i32 {
        let p = rgb_at(&buf, content_x, y);
        if (0..3).any(|c| (p[c] as i32 - bg[c] as i32).unsigned_abs() > 10) {
            first_content_y = Some(y);
            break;
        }
    }
    let heading_y = first_content_y.expect("About pane must have visible content");
    assert!(
        heading_y >= 12,
        "BL2392: header clearance must be ≥ 12 px above pane heading, got {} px",
        heading_y
    );
}

#[test]
fn bl2392_outer_corners_exactly_14px_lg_radius() {
    // BL2392 requires outer corners to be exactly 14 px (lg role).
    // Verify the PANEL_RADIUS constant matches 14.
    assert_eq!(
        sankasi_toolkit::glass::PANEL_RADIUS,
        14,
        "BL2392: PANEL_RADIUS must be exactly 14 px (lg)"
    );

    // Also verify via pixel sampling: render the About pane and check that the content area's
    // top-left corner has the expected rounded geometry. The content area starts at
    // (SIDEBAR_W, 0) and fills to the right edge. At 3 px inside from the top-left of the
    // content area, the pixel should be the window surface (inside the 14 px arc).
    let about = pane_index(|p| matches!(p, Panel::About));
    let buf = render_pane(1280, 900, about);
    let theme = Theme::dark();
    let bg = window_bg(&theme);
    let cx = layout::SIDEBAR_W as i32;

    // 3 px inside the corner arc (diagonal ~4.2 from corner, well within 14 px radius):
    // should be the window surface colour, not the outer background.
    let inner = rgb_at(&buf, cx + 3, 3);
    let diff = (0..3).map(|c| (inner[c] as i32 - bg[c] as i32).unsigned_abs()).max().unwrap_or(0);
    assert!(
        diff <= 15,
        "BL2392: 3 px inside top-left corner must be window surface ({:?}), not outer background; diff={}",
        inner,
        diff
    );
}

#[test]
fn bl2392_dense_keyboard_pane_shows_scroll_continuation_cue() {
    // The Keyboard pane is dense and should overflow at 900 px height, triggering either a
    // scrollbar or a bottom edge fade gradient (EDGE_FADE_H = 32 px).
    let keyboard = pane_index(|p| matches!(p, Panel::Keyboard));
    let buf = render_pane(1280, 900, keyboard);
    let theme = Theme::dark();
    let bg = window_bg(&theme);
    let (_, h) = buf.size();

    // Check for bottom edge fade: scan the bottom 32 rows of the content area for a gradient
    // (pixels that progressively blend toward the background). The fade uses EDGE_FADE_MAX = 0.92
    // alpha blending, so we look for pixels in the bottom region that are neither fully background
    // nor fully content-coloured.
    let content_x = layout::SIDEBAR_W as i32 + 100;
    // BL3937: the cue ends where the 44 px Reset footer band of the Keyboard pane starts
    let footer = crate::panels::links_ui::FOOTER_H;
    let fade_region_top = h as i32 - footer - 32;
    let mut gradient_pixels = 0;
    for y in fade_region_top..(h as i32 - footer) {
        let p = rgb_at(&buf, content_x, y);
        let diff_from_bg = (0..3).map(|c| (p[c] as i32 - bg[c] as i32).unsigned_abs()).max().unwrap_or(0);
        if diff_from_bg > 3 && diff_from_bg < 200 {
            gradient_pixels += 1;
        }
    }

    // Also check for a scrollbar: a narrow vertical element near the right edge of the content area
    // that differs from the background.
    let scrollbar_x = buf.size().0 as i32 - 8; // BL9005 (BL4388): the 4 px thumb sits at width-10..width-6
    let has_scrollbar = (layout::ROW_H as i32..h as i32 - 32)
        .filter(|&y| {
            let p = rgb_at(&buf, scrollbar_x, y);
            (0..3).any(|c| (p[c] as i32 - bg[c] as i32).unsigned_abs() > 10)
        })
        .count()
        > 20;

    assert!(
        gradient_pixels > 5 || has_scrollbar,
        "BL2392: dense Keyboard pane must show bottom fade gradient ({} gradient pixels found) or scrollbar ({}) at 900 px height",
        gradient_pixels,
        has_scrollbar
    );
}

#[test]
fn bl2392_sparse_about_pane_has_balanced_vertical_distribution() {
    // The About pane is sparse: its content should not be bunched at the very top with excessive
    // vertical vacancy below. We verify that the content occupies a reasonable portion of the
    // available vertical space (at least 15% of the window height).
    let about = pane_index(|p| matches!(p, Panel::About));
    let buf = render_pane(1280, 900, about);
    let theme = Theme::dark();
    let bg = window_bg(&theme);
    let (_, h) = buf.size();

    let content_x = layout::SIDEBAR_W as i32 + 100;

    // Find the first and last rows with non-background content.
    let mut first = None;
    let mut last = None;
    for y in 0..h as i32 {
        let p = rgb_at(&buf, content_x, y);
        if (0..3).any(|c| (p[c] as i32 - bg[c] as i32).unsigned_abs() > 10) {
            if first.is_none() {
                first = Some(y);
            }
            last = Some(y);
        }
    }
    let first = first.expect("About pane must have visible content");
    let last = last.expect("About pane must have visible content extent");

    let content_span = last - first;
    let ratio = content_span as f64 / h as f64;
    assert!(
        ratio >= 0.15,
        "BL2392: sparse About pane content must occupy ≥ 15% of window height (got {:.1}%, span={} px of {} px)",
        ratio * 100.0,
        content_span,
        h
    );
}

// ── BL4038: Keyboard pane pill reflow — repeat controls above footer ────────

#[test]
fn bl4038_keyboard_repeat_controls_above_footer_clearance() {
    // Render the Keyboard pane at 900×508 (scale 2 implied by the render pipeline).
    let keyboard = pane_index(|p| matches!(p, Panel::Keyboard));
    let buf = render_pane(900, 508, keyboard);
    let theme = Theme::dark();
    let bg = window_bg(&theme);
    let (_, h) = buf.size();

    // The footer clearance is 32 px from look-and-feel.md §6.1.
    // Repeat controls (Key Repeat section) must be fully above this zone.
    // We scan the bottom 32 px of the content area for any non-background pixels
    // that belong to the repeat controls (sliders, labels, toggle).
    let _content_x = layout::SIDEBAR_W as i32 + 100;
    let footer_zone_top = h as i32 - 32;
    let mut repeat_pixels_in_footer = 0;

    // Scan a vertical slice through the right side where sliders are drawn.
    let slider_x = buf.size().0 as i32 - 100;
    for y in footer_zone_top..h as i32 {
        let p = rgb_at(&buf, slider_x, y);
        let diff_from_bg = (0..3)
            .map(|c| (p[c] as i32 - bg[c] as i32).unsigned_abs())
            .max()
            .unwrap_or(0);
        if diff_from_bg > 10 {
            repeat_pixels_in_footer += 1;
        }
    }

    assert_eq!(
        repeat_pixels_in_footer, 0,
        "BL4038: repeat controls must be fully above the 32 px footer clearance; found {} control pixels in footer zone",
        repeat_pixels_in_footer
    );
}

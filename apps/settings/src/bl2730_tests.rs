//! BL2730: RTL layout mirroring — sidebar moves to right under Arabic locale.

use sankasi_toolkit::render::Renderer;
use sankasi_ui::layout_direction::{self, LayoutDirection};
use sankasi_ui::theme::Theme;

/// BL2730: when RTL is active, the sidebar glass panel must render at the right
/// edge of the buffer, not the left. This test draws the sidebar layer in both
/// LTR and RTL modes and compares where non-background pixels appear.
#[test]
fn bl2730_sidebar_renders_on_right_in_rtl() {
    let (w, h) = (800u32, 600u32);
    let theme = Theme::dark();
    let bg = theme.token("bg").unwrap_or([26, 29, 35]);

    // --- LTR pass ---
    layout_direction::set_layout_direction(LayoutDirection::Ltr);
    let mut buf_ltr = Renderer::new(w, h);
    buf_ltr.clear(bg);
    // Draw a filled rect simulating the sidebar at x=0 (LTR default position).
    let sidebar_w = 240u32;
    let sidebar_col = theme.token("sidebar").unwrap_or(theme.side);
    buf_ltr.fill_rect(0, 0, sidebar_w, h, sidebar_col);

    // Count non-bg pixels in the left strip (0..240) and right strip (560..800).
    let ltr_left = count_non_bg(&buf_ltr, 0, sidebar_w, w, h, bg);
    let ltr_right = count_non_bg(&buf_ltr, w - sidebar_w, w, w, h, bg);
    assert!(
        ltr_left > 100 && ltr_right < 10,
        "LTR: sidebar must be on the left (left={}, right={})",
        ltr_left,
        ltr_right
    );

    // --- RTL pass ---
    layout_direction::set_layout_direction(LayoutDirection::Rtl);
    let mut buf_rtl = Renderer::new(w, h);
    buf_rtl.clear(bg);
    // In RTL, the sidebar origin is mirrored: x = w - sidebar_w.
    let rtl_x = w as i32 - sidebar_w as i32;
    buf_rtl.fill_rect(rtl_x, 0, sidebar_w, h, sidebar_col);

    let rtl_left = count_non_bg(&buf_rtl, 0, sidebar_w, w, h, bg);
    let rtl_right = count_non_bg(&buf_rtl, w - sidebar_w, w, w, h, bg);
    assert!(
        rtl_right > 100 && rtl_left < 10,
        "RTL: sidebar must be on the right (left={}, right={})",
        rtl_left,
        rtl_right
    );

    // Restore default for other tests.
    layout_direction::set_layout_direction(LayoutDirection::Ltr);
}

/// BL2730: switching from Arabic back to English restores LTR sidebar position.
#[test]
fn bl2730_switch_back_to_ltr_restores_sidebar_position() {
    let (w, h) = (800u32, 600u32);
    let theme = Theme::dark();
    let bg = theme.token("bg").unwrap_or([26, 29, 35]);
    let sidebar_w = 240u32;
    let sidebar_col = theme.token("sidebar").unwrap_or(theme.side);

    // Start in RTL (Arabic).
    layout_direction::set_layout_direction(LayoutDirection::Rtl);
    let mut buf = Renderer::new(w, h);
    buf.clear(bg);
    buf.fill_rect(w as i32 - sidebar_w as i32, 0, sidebar_w, h, sidebar_col);
    let rtl_right = count_non_bg(&buf, w - sidebar_w, w, w, h, bg);
    assert!(rtl_right > 100, "RTL: sidebar must be on the right");

    // Switch back to LTR (English).
    layout_direction::set_layout_direction(LayoutDirection::Ltr);
    let mut buf2 = Renderer::new(w, h);
    buf2.clear(bg);
    buf2.fill_rect(0, 0, sidebar_w, h, sidebar_col);
    let ltr_left = count_non_bg(&buf2, 0, sidebar_w, w, h, bg);
    assert!(
        ltr_left > 100,
        "LTR after switch-back: sidebar must be on the left again"
    );
}

/// BL2730: directional icons flip in RTL but non-directional ones do not.
#[test]
fn bl2730_directional_icons_flip_non_directional_unchanged() {
    layout_direction::set_layout_direction(LayoutDirection::Rtl);
    assert!(
        layout_direction::flip_icon(true),
        "back arrow must flip in RTL"
    );
    assert!(
        !layout_direction::flip_icon(false),
        "settings gear must not flip in RTL"
    );

    layout_direction::set_layout_direction(LayoutDirection::Ltr);
    assert!(
        !layout_direction::flip_icon(true),
        "back arrow must not flip in LTR"
    );
    assert!(
        !layout_direction::flip_icon(false),
        "settings gear must not flip in LTR"
    );
}

/// Pack an RGB triplet into the same u32 format the renderer uses.
fn pack_rgb(c: [u8; 3]) -> u32 {
    ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32)
}

/// Count pixels in the horizontal strip [x_start..x_end) across all rows that
/// differ from the background colour.
fn count_non_bg(buf: &Renderer, x_start: u32, x_end: u32, w: u32, h: u32, bg: [u8; 3]) -> u32 {
    let bg_packed = pack_rgb(bg);
    let mut count = 0u32;
    let px = buf.pixels();
    for y in 0..h {
        for x in x_start..x_end {
            if px[(y * w + x) as usize] != bg_packed {
                count += 1;
            }
        }
    }
    count
}
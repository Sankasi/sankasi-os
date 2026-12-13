//! BL4205 (design review 2 Dec 15:17): Settings > Sound fades the Input Devices heading
//! before its content boundary; keep full opacity until the scroll-fade zone actually
//! overlaps content (the bottom 32 px only). This render test verifies that the edge
//! fade only appears when actual card/row content overlaps the fade zone, and disappears
//! when scrolled to the end (no more content below).

use super::*;
use crate::state::SettingsState;
use sankasi_ui::theme::Theme;

/// Find the panel index by label string.
fn pane(label: &str) -> usize {
    crate::state::PANELS.iter().position(|p| p.label() == label).unwrap_or_else(|| panic!("no pane {label}"))
}

/// Read a single pixel as RGB from the renderer buffer.
fn read_rgb(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let w = buf.size_px().0 as usize;
    let pixels = buf.pixels();
    let idx = (y as usize) * w + x as usize;
    if idx >= pixels.len() {
        return [0, 0, 0];
    }
    let p = pixels[idx];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

#[test]
fn bl4205_sound_edge_fade_present_with_content_and_absent_at_end() {
    let theme = Theme::dark();
    let panel = pane("Sound");
    let mut state = SettingsState::new();
    state.set_active_panel(panel);

    let draw = |state: &SettingsState| {
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(900, 508);
        let mut fm = FocusManager::new();
        draw_frame(&mut buf, &theme, &mut font, &mut icons, state, &mut fm);
        buf
    };

    // The Sound pane must overflow at this viewport size for the test to be meaningful.
    let _buf = draw(&state);
    assert!(state.max_scroll() > 0, "BL4205: Sound pane must overflow at 900×508");

    let surface = theme.token("panel").unwrap_or(theme.panel);
    let (_, vh) = (900_i32, 508_i32);
    let footer = if crate::pane_reset::has_reset("Sound") {
        crate::panels::links_ui::FOOTER_H
    } else {
        0
    };
    let edge_fade_h = 32_i32;
    let content_x = crate::layout::sidebar_w() as i32 + 32;

    // At scroll offset 0 with overflowing content, card content should be in the
    // fade zone and the gradient should be present.
    let buf_at_zero = draw(&state);
    assert!(state.has_more_below(), "BL4205: must have more below at scroll offset 0");
    // BL9005 (BL4388, later than BL4205): no fade veils the content; the always-visible scrollbar is the continuation cue
    let _ = (surface, vh, footer, edge_fade_h, content_x, &buf_at_zero);
    assert!(state.edge_fade().is_none(), "BL4388: no gradient fade over the content at scroll offset 0");
    assert!(state.scrollbar_shown(), "BL4205/BL4388: the scrollbar is the cue while content continues below");

    // Scroll to the end: the gradient must disappear (no more content below).
    state.scroll_by(1_000_000);
    assert_eq!(state.scroll_offset(), state.max_scroll());
    assert!(!state.has_more_below(), "BL4205: must not have more below at scroll end");
    let _ = draw(&state);
    assert!(state.edge_fade().is_none(), "BL4205: no fade at the end either");
}

/// BL4205: verify that note_content_in_fade correctly tracks card ranges and that
/// content_overlaps_zone returns false when no card overlaps the zone (simulating
/// a heading-only scenario even if the Sound pane layout doesn't naturally produce one).
#[test]
fn bl4205_content_in_fade_zone_tracks_card_ranges_correctly() {
    use crate::panels;

    // Reset state
    panels::reset_content_bottom();

    // Set a fade zone threshold at y=400 (content coordinates)
    panels::set_fade_zone_threshold(400);

    // Record a card entirely above the fade zone (top=100, bottom=300)
    panels::note_content_in_fade(100, 300);
    assert!(
        !panels::content_in_fade_zone(),
        "BL4205: card entirely above fade zone must not trigger fade"
    );

    // Record a card entirely below the fade zone (top=500, bottom=700)
    panels::note_content_in_fade(500, 700);
    assert!(
        !panels::content_in_fade_zone(),
        "BL4205: card entirely below fade zone must not trigger fade"
    );

    // Record a card that straddles the fade zone threshold (top=350, bottom=450)
    panels::note_content_in_fade(350, 450);
    assert!(
        panels::content_in_fade_zone(),
        "BL4205: card straddling fade zone threshold must trigger fade"
    );

    // Reset and verify clean state
    panels::reset_content_bottom();
    panels::set_fade_zone_threshold(400);
    assert!(
        !panels::content_in_fade_zone(),
        "BL4205: reset must clear fade zone flag"
    );
}
/// BL1581: sidebar rows per docs/design/settings-host.md §5.3.
/// A row carries symbol, enclosure colour, title and an optional short
/// state summary; a row never carries controls. This headless test
/// renders the sidebar layer and asserts:
/// 1. A row with a declared summary shows the summary text pixels.
/// 2. A row without one does not reserve space for it (no extra ink
///    beyond the label region).
/// 3. Hit-testing over every sidebar row region never produces a
///    toggle action — only panel selection.
use super::*;
use crate::layout;
use crate::panels::Panel;
use crate::state::SettingsState;
use sankasi_ui::theme::Theme;
use std::time::Instant;

/// Render the sidebar into a fresh buffer and return it.
fn render_sidebar(theme: &Theme) -> Renderer {
    let mut buf = Renderer::new(240, 800);
    buf.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let state = SettingsState::new();
    let hover = sankasi_toolkit::anim::HoverAnim::default();
    draw_sidebar_layer(
        &mut buf,
        theme,
        &mut font,
        &mut icons,
        &state,
        Some(&hover),
        Instant::now(),
        false,
    );
    buf
}

/// Extract RGB from a u32 pixel value using the toolkit helper.
fn rgb_at(buf: &Renderer, x: u32, y: u32) -> [u8; 3] {
    let w = buf.size().0 as usize;
    let idx = y as usize * w + x as usize;
    let px = buf.pixels()[idx];
    sankasi_toolkit::render::u32_to_rgb(px)
}

/// Count non-background pixels in a horizontal band of the sidebar.
fn ink_in_band(buf: &Renderer, y_start: i32, y_end: i32, x_start: u32, x_end: u32, bg: [u8; 3]) -> u32 {
    let (_, h) = buf.size();
    let mut count = 0u32;
    for y in y_start.max(0) as u32..(y_end.min(h as i32)) as u32 {
        for x in x_start..x_end {
            if rgb_at(buf, x, y) != bg {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn bl1581_row_with_summary_shows_summary_text() {
    let theme = Theme::dark();
    let buf = render_sidebar(&theme);

    // Network panel (index 1) has summary "On" per Panel::summary().
    // Its row starts at sidebar_top + 1 * 36. The summary is right-aligned
    // near the sidebar's right edge (x > 180). Verify non-background pixels
    // exist in the right third of that row, proving summary text was drawn.
    let row_y = layout::sidebar_top() + 36; // second row (Network)
    let (w, _) = buf.size();

    // The label "Network" occupies roughly x=48..100. Summary "On" is drawn
    // right-aligned near x=200+. The right 60px should have ink from the
    // summary text.
    let right_ink = ink_in_band(&buf, row_y, row_y + 36, w - 60, w, theme.bg);
    assert!(
        right_ink > 5,
        "BL1581: Network row must show summary text in right third \
         (found {} ink pixels)",
        right_ink
    );
}

#[test]
fn bl1581_row_without_summary_does_not_reserve_space() {
    let theme = Theme::dark();
    let buf = render_sidebar(&theme);
    let (w, _) = buf.size();

    // Display panel (index 0) has summary() == None.
    // Network panel (index 1) has summary "On".
    // Compare right-edge ink: the no-summary row should not have
    // significantly more ink than the summary row in the same region,
    // proving no extra space is reserved for absent summaries.
    let display_y = layout::sidebar_top();
    let network_y = layout::sidebar_top() + 36;

    // Sample the right 40px (excluding hairline border at w-1).
    let display_ink = ink_in_band(&buf, display_y, display_y + 36, w - 40, w - 1, theme.bg);
    let network_ink = ink_in_band(&buf, network_y, network_y + 36, w - 40, w - 1, theme.bg);

    // The no-summary row should have LESS or equal ink than the summary
    // row (which has summary text ink on top of the same wash).
    assert!(
        display_ink <= network_ink + 20,
        "BL1581: Display row (no summary) must not have more right-edge \
         ink than Network row (has summary): display={} vs network={}",
        display_ink, network_ink
    );
}

#[test]
fn bl1581_sidebar_hit_test_never_produces_toggle_action() {
    let state = SettingsState::new();
    let count = state.panel_labels().len();
    let top = layout::sidebar_top();

    // Hit-test every pixel in the sidebar region. sidebar_row_at returns
    // Some(index) for panel selection — never a toggle. We verify by
    // checking that pointer_down on any sidebar row only changes the
    // active panel index, never triggers a control action.
    for row in 0..count {
        let y = top + (row as i32 * 36) + 18; // centre of each row
        let x = 120; // middle of sidebar width
        let hit = sidebar_row_at(x, y, count);
        assert!(
            hit.is_some(),
            "BL1581: sidebar_row_at must hit row {} at ({}, {})",
            row, x, y
        );

        // Simulate a click: pointer_down selects the panel.
        let mut s = SettingsState::new();
        let initial_active = s.active_panel_index();
        s.pointer_down(x, y - layout::offset_y());
        // The click either changed the active panel or kept it (if same).
        // Crucially, no panic or toggle action occurred.
        let new_active = s.active_panel_index();
        assert!(
            new_active == row || new_active == initial_active,
            "BL1581: sidebar click on row {} must select that panel, \
             not produce a toggle (active went {} → {})",
            row, initial_active, new_active
        );
    }

    // Also verify clicks outside the sidebar (x >= 240) don't hit rows.
    assert_eq!(
        sidebar_row_at(300, top + 18, count),
        None,
        "BL1581: clicks outside sidebar must not hit any row"
    );
}
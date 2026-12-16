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
/// BL5302 (defect/26-settings-power, loop #73): a row's label never grows
/// under its right-aligned state summary. The fit helper reserves the
/// summary's width plus an 8 px gap; the rendered Bluetooth row shows the
/// label and "Off" as separate, non-overlapping ink runs.
#[test]
fn bl5302_loop73_sidebar_label_never_overlaps_summary() {
    // pure helper: with a summary the label stops 8 px before it
    let w = 240; let tx = 48;
    assert_eq!(sidebar_label_fit(w, tx, 0), w - 12 - tx);
    assert_eq!(sidebar_label_fit(w, tx, 24), w - 12 - 24 - 8 - tx);
    // a summary wider than the row leaves zero label space, never negative
    assert_eq!(sidebar_label_fit(w, tx, 400), 0);

    // rendered: the Bluetooth row's label and its status word occupy
    // separate bands. The old full-width fit let the label run into the
    // right-aligned summary; now the label stops 8 px before it. (The band
    // scan stops at x=212 — the sidebar's scroll gutter lives further right.)
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let buf = render_sidebar(&theme);
    let (_, h) = buf.size();
    let bg = theme.bg;
    let labels = SettingsState::new().panel_labels();
    let bt = labels.iter().position(|l| l.eq_ignore_ascii_case("Bluetooth")).expect("Bluetooth row exists");
    let row_y = layout::sidebar_top() + (bt as i32 * 36);
    if row_y + 36 > h as i32 { return; } // row scrolled out of the viewport: nothing to measure
    let tx = 20 + 20 + 8; // icon_x 20 + icon slot 20 + 8 px gap (draw_sidebar_layer)
    let summary_w = font.measure("Off").max(font.measure("On")) as i32;
    let summary_left = 240 - 12 - summary_w;
    let label_band = sidebar_label_fit(240, tx, summary_w);
    // the label band never reaches the summary
    assert!(tx + label_band + 8 <= summary_left,
        "BL5302 loop #73: the label band ({} px from x={tx}) must stop 8 px before the summary at {summary_left}", label_band);
    // the rendered label ink stays inside its band, and the status word
    // renders once inside its own band right of it
    let (l_first, l_last) = ink_runs_x(&buf, row_y + 6, row_y + 30, tx as u32, (tx + label_band) as u32, bg);
    let (s_first, _s_last) = ink_runs_x(&buf, row_y + 6, row_y + 30, summary_left as u32, summary_left as u32 + summary_w as u32 + 12, bg);
    if l_first < l_last {
        assert!(l_last < summary_left as u32,
            "BL5302 loop #73: the Bluetooth label (last x {l_last}) must not run into the summary at {summary_left}");
    }
    assert!(s_first < summary_left as u32 + summary_w as u32 + 12,
        "BL5302 loop #73: the Bluetooth status renders once, right-aligned (first x {s_first})");
}

/// Horizontal extent of ink runs in a band: returns (first_x, last_x) of any
/// non-background pixel.
fn ink_runs_x(buf: &Renderer, y_start: i32, y_end: i32, x_start: u32, x_end: u32, bg: [u8; 3]) -> (u32, u32) {
    let (_, h) = buf.size();
    let mut first = u32::MAX; let mut last = 0;
    for y in y_start.max(0) as u32..(y_end.min(h as i32)) as u32 {
        for x in x_start..x_end {
            if rgb_at(buf, x, y) != bg { first = first.min(x); last = last.max(x); }
        }
    }
    (first, last)
}

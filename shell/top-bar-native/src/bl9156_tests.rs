//! BL9156 (astra38/bar-calendar-empty-region): quick-event creation row below
//! the calendar grid eliminates the dead grey slab. The row is always rendered
//! regardless of event count, uses an 8 px gutter, a 36 px capsule with "+"
//! glyph and "Add event…" placeholder, rim α 0.10, and text_secondary_on_glass
//! for the placeholder text.

use super::*;

/// BL9156: the quick-event row constants match the spec (8 px gutter, 36 px capsule).
#[test]
fn bl9156_quick_event_row_dimensions_match_spec() {
    assert_eq!(
        QUICK_EVENT_GUTTER, 8.0,
        "BL9156: quick-event gutter must be 8 px per spec"
    );
    assert_eq!(
        QUICK_EVENT_ROW_H, 36.0,
        "BL9156: quick-event capsule must be 36 px tall per spec"
    );
}

/// BL9156: draw_quick_event_row renders visible pixels (capsule backing, rim,
/// "+" glyph, placeholder text) at the expected y position below the grid.
#[test]
fn bl9156_quick_event_row_renders_visible_pixels() {
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        let pw = 320.0_f32;
        let scale = 1.0_f32;
        let canvas_w = pw as u32;
        let canvas_h = 500u32;
        // Canvas tall enough for the quick-event row at y=400.
        let mut pm = Pixmap::new(canvas_w, canvas_h).unwrap();
        let mut text = crate::text::TextRenderer::new(13.0);
        let y = 400.0_f32;

        // Fill background so we can detect non-background pixels.
        let bg = theme.panel;
        let bg_u32 = ((bg[0] as u32) << 24) | ((bg[1] as u32) << 16) | ((bg[2] as u32) << 8) | 255;
        for px in pm.data_mut().chunks_exact_mut(4) {
            px[0] = bg[0]; px[1] = bg[1]; px[2] = bg[2]; px[3] = 255;
        }

        let end_y =
            draw_quick_event_row(&mut pm, &mut text, pw, y, &theme, scale);

        // The row must advance y by exactly QUICK_EVENT_ROW_H.
        assert!(
            (end_y - y - QUICK_EVENT_ROW_H).abs() < 0.01,
            "BL9156: draw_quick_event_row must return y + {} (got {})",
            QUICK_EVENT_ROW_H,
            end_y - y
        );

        // Count non-background pixels in the row region — there must be ink
        // from the capsule backing, rim highlight, "+" glyph and placeholder.
        let pad = crate::popover_data::PAD as u32;
        let row_top = y as u32;
        let row_bot = (y + QUICK_EVENT_ROW_H) as u32;
        let mut ink = 0u32;
        let data = pm.data();
        for py in row_top..row_bot.min(canvas_h) {
            for px in pad..(canvas_w - pad) {
                let idx = ((py * canvas_w + px) * 4) as usize;
                if data[idx] != bg[0] || data[idx + 1] != bg[1] || data[idx + 2] != bg[2] {
                    ink += 1;
                }
            }
        }
        assert!(
            ink > 100,
            "BL9156: quick-event row must have visible ink (>100 non-bg pixels), got {ink}"
        );
    }
}

/// BL9156: calendar_content_end includes the quick-event row height so the
/// popover reserves space for it and no dead grey slab appears below the grid.
#[test]
fn bl9156_calendar_height_includes_quick_event_row() {
    let c = crate::popover_data::PopupContent {
        cal_weeks: 6,
        cal_clocks: 0,
        cal_events: 0,
        ..Default::default()
    };
    let h = crate::popover_data::calendar_height(&c);
    // The height must be large enough to contain the grid plus the quick-event
    // row. Without the row, the old height was ~420 px; with the 44 px addition
    // (8 px gutter + 36 px capsule) it must be ≥ 460 px.
    // BL9341: the 14 px band under the grid is gone, so the floor is the six-row grid bottom + 8 px gutter + 36 px row (454 at 1x)
    let grid_bottom = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0 + pd::CAL_GRID_WEEKS as f32 * pd::CAL_ROW_H;
    let floor = grid_bottom + pd::CAL_QUICK_EVENT_GUTTER + pd::CAL_QUICK_EVENT_ROW_H;
    assert!(
        h as f32 >= floor,
        "BL9156: calendar_height must include quick-event row (≥{floor} px), got {h}"
    );
}

/// BL9156: the quick-event placeholder text constant matches the spec.
#[test]
fn bl9156_placeholder_text_matches_spec() {
    assert_eq!(
        QUICK_EVENT_PLACEHOLDER,
        "Add event\u{2026}",
        "BL9156: placeholder must be 'Add event…'"
    );
}

/// BL9156: source inspection confirms draw_levels calls draw_quick_event_row
/// after the calendar grid, proving the row is wired into the shipped path.
#[test]
fn bl9156_draw_levels_calls_quick_event_row() {
    let src = include_str!("calendar_panel.rs");
    let fn_start = src.find("fn draw_levels(").expect("draw_levels exists");
    let fn_body = &src[fn_start..];
    let fn_end = fn_body.find("\n}\n").unwrap_or(fn_body.len());
    let body = &fn_body[..fn_end];
    assert!(
        body.contains("draw_quick_event_row"),
        "BL9156: draw_levels must call draw_quick_event_row in the shipped rendering path"
    );
    // BL5605 (loop #73): the gutter is the flow's term — `CalFlow::quick_top` is the grid's last row plus
    // QUICK_EVENT_GUTTER — so the painter places the pill at the flow's band instead of tallying it by hand.
    assert!(
        body.contains("flow.quick_top"),
        "BL9156: draw_levels must place the row at the flow's quick_top (the grid plus QUICK_EVENT_GUTTER)"
    );
    let flow = pd::CalFlow::of(&pd::PopupContent::default());
    let grid_bottom = pd::cal_grid_top() + pd::CAL_GRID_WEEKS as f32 * pd::CAL_CELL_H;
    assert_eq!(
        flow.quick_top - grid_bottom, QUICK_EVENT_GUTTER,
        "BL9156/BL5605: the flow keeps the 8 px gutter between the grid and the row"
    );
}
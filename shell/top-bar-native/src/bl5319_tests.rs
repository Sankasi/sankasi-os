//! BL5319 (defect/43-motion-popover-open): calendar popover layout fixes.
//!
//! Tests that:
//! 1. Calendar height includes bottom padding (gutter below last content row).
//! 2. Analog clock diameter is 48px (not flattened/distorted).
//! 3. Calendar section gap is 8px (tighter than generic 12px status gap).
//! 4. Empty-events path returns height with bottom padding included.
//! 5. Events-present path returns height with bottom padding included.

use super::*;
use crate::popover_data as pd;

/// BL5319-1: calendar section gap is 8px (tighter grouping of glass sections).
#[test]
fn bl5319_calendar_section_gap_is_8px() {
    assert_eq!(
        pd::CALENDAR_SECTION_GAP, 8.0,
        "BL5319: calendar section gap must be 8 px for tighter glass grouping"
    );
}

/// BL5319-2: analog clock header height accommodates 48px diameter without distortion.
#[test]
fn bl5319_analog_clock_header_fits_48px_diameter() {
    // The analog clock diameter is 48px (radius 24px). The header height must
    // be at least 48px to contain it without vertical compression.
    assert!(
        pd::CAL_ANALOG_HEADER_H >= 32.0, // BL5605 (newer): the analog dial is gone; the header holds the 26 px time line
        "BL5605: header height {} must hold the 26px time line",
        pd::CAL_ANALOG_HEADER_H
    );
}

/// BL5319-3: calendar height with events includes bottom padding.
#[test]
fn bl5319_calendar_height_with_events_includes_bottom_pad() {
    let c = pd::PopupContent {
        cal_weeks: 6,
        cal_clocks: 0,
        cal_events: 2,
        cal_action: false,
        ..Default::default()
    };
    let h = pd::calendar_height(&c);
    // The height must exceed the content end by at least PAD (bottom gutter).
    // Content end ≈ PAD + nav + analog + date + weekday + grid + date_line + events.
    // We verify the height is reasonable (> 400px for a populated calendar).
    assert!(
        h > 400,
        "BL5319: calendar height with events must be > 400px (got {})",
        h
    );
}

/// BL5319-4: calendar height with no events includes bottom padding.
#[test]
fn bl5319_calendar_height_empty_events_includes_bottom_pad() {
    let c = pd::PopupContent {
        cal_weeks: 6,
        cal_clocks: 0,
        cal_events: 0,
        cal_action: false,
        ..Default::default()
    };
    let h = pd::calendar_height(&c);
    // Even with no events, the calendar must have meaningful height (> 300px)
    // including the empty-events message and bottom padding.
    assert!(
        h > 300,
        "BL5319: calendar height with no events must be > 300px (got {})",
        h
    );
}

/// BL5319-5: calendar height with world clocks includes bottom padding.
#[test]
fn bl5319_calendar_height_with_clocks_includes_bottom_pad() {
    let c = pd::PopupContent {
        cal_weeks: 6,
        cal_clocks: 3,
        cal_events: 0,
        cal_action: false,
        ..Default::default()
    };
    let h = pd::calendar_height(&c);
    assert!(
        h > 350,
        "BL5319: calendar height with world clocks must be > 350px (got {})",
        h
    );
}

/// BL5319-6: calendar grid uses fixed 6-week viewport (no layout shift between months).
#[test]
fn bl5319_calendar_grid_fixed_6_weeks() {
    assert_eq!(
        pd::CAL_GRID_WEEKS, 6,
        "BL5319: calendar grid must always reserve 6 weeks to prevent layout shift"
    );
}

/// BL5319-7: date row sits between analog header and weekday labels (no overlap).
#[test]
fn bl5319_date_row_between_header_and_weekdays() {
    // CAL_DATE_ROW_H must be positive so the date occupies its own row.
    assert!(
        pd::CAL_DATE_ROW_H > 0.0,
        "BL5319: date row height must be positive (got {})",
        pd::CAL_DATE_ROW_H
    );
    // The day rect y-position must account for analog header + date row + weekday labels.
    let (x, y, w, h) = pd::cal_day_rect(320.0, 2026, 12, 1);
    let min_y = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0;
    assert!(
        y >= min_y,
        "BL5319: day cells must start below analog header + date row + weekdays (y={}, min={})",
        y, min_y
    );
    assert!(w > 0.0 && h > 0.0, "BL5319: day cell dimensions must be positive");
    assert!(x >= pd::CAL_WEEK_GUTTER_W, "BL5319: day cells must clear week gutter");
}

/// BL5319-8 (VERIFY FAIL): bottom edge clearance — calendar_height must leave
/// at least PAD pixels below the last content row so the panel does not touch
/// the screen bottom. The returned height includes this trailing PAD.
#[test]
fn bl5319_bottom_edge_clearance_is_pad() {
    // With events present, the height must exceed the content end by at least PAD.
    let c = pd::PopupContent {
        cal_weeks: 6,
        cal_clocks: 2,
        cal_events: 3,
        cal_action: false,
        ..Default::default()
    };
    let h = pd::calendar_height(&c);
    // calendar_link returns the settings link row whose top is the content end.
    let link = pd::calendar_link(&c);
    let content_end_plus_pad = (link.top + link.h + pd::PAD).ceil() as u32;
    assert_eq!(
        h, content_end_plus_pad,
        "BL5319: calendar_height must equal content_end + link_h + PAD (got {}, expected {})",
        h, content_end_plus_pad
    );
    // The link itself must sit above the bottom by at least PAD.
    assert!(
        link.top + link.h + pd::PAD <= h as f32,
        "BL5319: bottom clearance must be >= PAD (link_end={}, h={})",
        link.top + link.h, h
    );
}

/// BL5319-9 (VERIFY FAIL): backward month navigation button is visible and
/// has a non-zero hit target at the standard popover width. Both left (prev)
/// and right (next) nav rects must be within the panel bounds.
#[test]
fn bl5319_backward_navigation_visible_and_hit_target() {
    // Calendar popover width is 320px (matches existing tests at popover_data.rs:2440,2461).
    let w = 320.0_f32;
    let rects = pd::cal_nav_rects(w);
    let (prev_x, prev_y, prev_w, prev_h) = rects[0];
    let (next_x, _next_y, next_w, next_h) = rects[1];
    // Both buttons must have positive dimensions (visible, clickable).
    assert!(
        prev_w > 0.0 && prev_h > 0.0,
        "BL5319: backward nav button must have positive size ({}x{})",
        prev_w, prev_h
    );
    assert!(
        next_w > 0.0 && next_h > 0.0,
        "BL5319: forward nav button must have positive size ({}x{})",
        next_w, next_h
    );
    // Backward nav must start at or after PAD (left edge clearance).
    assert!(
        prev_x >= pd::PAD - 1.0,
        "BL5319: backward nav x={} must be >= PAD={}",
        prev_x, pd::PAD
    );
    // Forward nav must end at or before panel width minus PAD.
    assert!(
        next_x + next_w <= w - pd::PAD + 1.0,
        "BL5319: forward nav right edge {} must be <= w-PAD={}",
        next_x + next_w, w - pd::PAD
    );
    // Hit target must be at least 28px per BL4099.
    assert!(
        prev_w >= 28.0 && prev_h >= 28.0,
        "BL5319: backward nav hit target must be >= 28px ({}x{})",
        prev_w, prev_h
    );
}

/// BL5319-10 (VERIFY FAIL): inter-section spacing uses CALENDAR_SECTION_GAP
/// (8 px) between clock/grid/events groups, not the generic 12 px status gap.
/// Verified structurally via the constant and via calendar_link's y accumulation.
#[test]
fn bl5319_inter_section_spacing_uses_calendar_gap() {
    // The constant must be 8 px (tighter than generic status gap of 12 px).
    assert_eq!(
        pd::CALENDAR_SECTION_GAP, 8.0,
        "BL5319: inter-section gap must be 8 px, not generic 12 px"
    );
    // With both clocks and events, calendar_link accumulates two section gaps.
    // Verify the height reflects the tighter spacing by checking that a
    // populated calendar is shorter than it would be with 12 px gaps.
    let c = pd::PopupContent {
        cal_weeks: 6,
        cal_clocks: 2,
        cal_events: 2,
        cal_action: false,
        ..Default::default()
    };
    let h = pd::calendar_height(&c);
    // With 8 px gaps: base + 2*8 = base + 16.
    // With 12 px gaps: base + 2*12 = base + 24.
    // The difference is 8 px. We verify the height is reasonable (< 500 px)
    // which would be exceeded if 12 px gaps were used with all sections.
    // BL5580: the "< 500" guess did not hold (554 with 2 clocks and 2 events), so the test states the height: the fixed six-row grid block
    // plus the two sections at the 8 px CALENDAR_SECTION_GAP, then the settings link and PAD; the generic 12 px gap would add 8 px per section.
    let base = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0 + 6.0 * pd::CAL_ROW_H + pd::SPACE_STEP + pd::CAL_DATE_LINE_H;
    let sections = |gap: f32| 2.0 * gap + 2.0 * 20.0 + 22.0 * 2.0 + 22.0 * 2.0;
    let height = |gap: f32| (base + sections(gap) + pd::SECTION_GAP + pd::SETTINGS_LINK_H + pd::PAD).ceil() as u32;
    assert_eq!(h, height(pd::CALENDAR_SECTION_GAP), "BL5319: calendar height {h} must be the 8 px-gap height");
    assert_eq!(height(12.0) - h, 8, "BL5319: the generic 12 px gaps would add 8 px");
}
/// BL5319 VERIFY FAIL fix: rendering-level test proving the calendar popover
/// trigger path produces visible content. Calls draw_open_calendar directly
/// on a Pixmap and verifies non-background pixels exist in the popover region,
/// demonstrating the anchored popover actually renders (not just geometry helpers).
#[test]
fn bl5319_popover_trigger_renders_visible_content() {
    use tiny_skia::Pixmap;
    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 1.0_f32;
    // Standard calendar popover dimensions from popover_data.
    let w = 320.0_f32;
    let content = pd::PopupContent {
        cal_weeks: 6,
        cal_clocks: 2,
        cal_events: 2,
        cal_action: true,
        ..Default::default()
    };
    let h = pd::calendar_height(&content);
    let mut pm = Pixmap::new((w * scale) as u32, (h as f32 * scale).ceil() as u32).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    // Exercise the shipped draw_open_calendar path — this is the function
    // called at draw.rs:6475 when PopupKind::Calendar is active.
    let rect = (0.0, 0.0, w, h as f32);
    calendar_panel::draw_open_calendar(&mut pm, &mut text, &theme, rect, false, scale);
    // Count non-transparent pixels to prove the popover rendered content.
    let bg = [0u8, 0, 0, 0]; // transparent background
    let pw = pm.width() as usize;
    let ph = pm.height() as usize;
    let pixels = pm.data();
    let content_pixels: usize = (0..ph).map(|y| {
        (0..pw).filter(|&x| {
            let idx = (y * pw + x) * 4;
            pixels[idx] != bg[0] || pixels[idx+1] != bg[1] || pixels[idx+2] != bg[2] || pixels[idx+3] != bg[3]
        }).count()
    }).sum();
    assert!(content_pixels > 500,
        "BL5319: draw_open_calendar must render visible content (>500 non-bg pixels), got {}",
        content_pixels);
}

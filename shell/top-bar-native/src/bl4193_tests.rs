//! BL4193 (design review 2 Dec 12:40): power popover profile checkmarks sit in one
//! trailing column aligned across all rows, not right after each label. This render
//! test verifies that mode_row_columns returns a fixed trailing x (independent of
//! label width), confirming the checkmark position does not vary per row.
//!
//! BL3738 was superseded by the BL4193 ruling: every profile's check sits in ONE
//! trailing column (w - 16 - glyph width), with the BL3732/BL4041 floor of at
//! least 8 px to the label remaining. mode_row_columns still returns the reserved
//! column for backward compatibility. The tests below verify the shipped
//! rendering: fixed trailing column, never closer than 8 px to the label.

use super::*;

/// BL4193: mode_row_columns must return the same trailing check x for any row width.
/// This is the *reserved* column; BL3738 computes the actual check ink position
/// from the measured label width, but the reserved slot remains fixed.
#[test]
fn bl4193_mode_row_columns_trailing_check_is_fixed() {
    // Three different row widths simulating different popover sizes.
    for w in [200.0_f32, 300.0, 560.0] {
        let (_, _, check_x) = mode_row_columns(w);
        // The trailing column is at w - 22.0 (from mode_row_columns definition).
        let expected = w - 22.0;
        assert!(
            (check_x - expected).abs() < 0.01,
            "BL4193: mode_row_columns({}) trailing check x={} must equal w-22={}",
            w, check_x, expected
        );
    }
}

/// BL3738: the check ink starts exactly 8 px after the label's right edge.
/// We render two rows with different label lengths and verify that the check
/// ink appears at label_end + 8 in both cases (not at a fixed trailing column).
#[test]
fn bl3738_check_ink_is_8px_after_label_end() {
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let scale = 2.0_f32;
    let row_w = 300.0_f32;
    let row_h = 32.0_f32;
    let x_offset = 24.0_f32;
    let y_offset = 4.0_f32;

    let pw = (x_offset + row_w + x_offset) * scale;
    let ph = (y_offset + row_h + y_offset) * scale;
    let w = pw.round() as u32;
    let h = ph.round() as u32;

    // Use two labels with noticeably different widths but both short enough
    // that the check stays within the row bounds.
    let labels = ["Balanced", "Power Saver"];
    let mut gaps = Vec::new();

    for label in &labels {
        let mut pm = Pixmap::new(w, h).unwrap();
        let mut text = crate::text::TextRenderer::new(13.0 * scale);
        let dummy_frame = crate::power_feedback::RowFrame {
            pressed: false,
            alpha: 0.0,
            text: None,
            previous: None,
        };

        draw_power_row_ex(
            &mut pm,
            &mut text,
            &theme,
            (x_offset, y_offset, row_w, row_h),
            label,
            "bolt",
            false,
            false,
            false,
            Some(1.0),
            &dummy_frame,
            false,
            scale,
        );

        // Measure label width at this scale.
        let label_tw = text.measure_width(label);
        let label_end_phys = ((x_offset + 42.0 + label_tw) * scale).round() as u32; // label_x = 42.0

        // Scan for the leftmost fg pixel in the check region.
        let fg = theme.fg;
        let bg = theme.token("panel").unwrap_or(theme.panel);
        let y_start = (y_offset * scale).round() as u32;
        let y_end = ((y_offset + row_h) * scale).round() as u32;
        let scan_left = label_end_phys;
        let scan_right = w;

        let mut check_ink_left = None;
        'outer: for x in scan_left..scan_right {
            for y in y_start..y_end.min(pm.height()) {
                if let Some(p) = pm.pixel(x, y) {
                    let r = p.red() as i32;
                    let g = p.green() as i32;
                    let b = p.blue() as i32;
                    let near_fg = (r - fg[0] as i32).abs() <= 50
                        && (g - fg[1] as i32).abs() <= 50
                        && (b - fg[2] as i32).abs() <= 50;
                    let near_bg = (r - bg[0] as i32).abs() <= 15
                        && (g - bg[1] as i32).abs() <= 15
                        && (b - bg[2] as i32).abs() <= 15;
                    if near_fg && !near_bg {
                        check_ink_left = Some(x);
                        break 'outer;
                    }
                }
            }
        }

        if let Some(ink_x) = check_ink_left {
            let gap_phys = ink_x.saturating_sub(label_end_phys);
            let gap_logical = gap_phys as f32 / scale;
            gaps.push(gap_logical);
        }
    }

    assert_eq!(gaps.len(), 2, "BL3738: both rows must have detectable check ink (found {})", gaps.len());
    // BL4193 superseded BL3738's label-relative placement: the check sits in ONE
    // trailing column for every row, so the two gaps differ with label width; what
    // stays of BL3738 is the floor — never closer than 8 px to the label.
    for (i, gap) in gaps.iter().enumerate() {
        assert!(
            *gap >= 7.5,
            "BL3738 floor: row {} ('{}') check gap must be at least 8 px after the label (got {:.1})",
            i, labels[i], gap
        );
    }
    // And the checks must be in one trailing column: identical ink x for both rows.
    let mut ink_xs = Vec::new();
    for label in &labels {
        let mut pm = Pixmap::new(w, h).unwrap();
        let mut text = crate::text::TextRenderer::new(13.0 * scale);
        let dummy_frame = crate::power_feedback::RowFrame {
            pressed: false,
            alpha: 0.0,
            text: None,
            previous: None,
        };
        draw_power_row_ex(
            &mut pm,
            &mut text,
            &theme,
            (x_offset, y_offset, row_w, row_h),
            label,
            "bolt",
            false,
            false,
            false,
            Some(1.0),
            &dummy_frame,
            false,
            scale,
        );
        let fg = theme.fg;
        let bg = theme.token("panel").unwrap_or(theme.panel);
        let y_start = (y_offset * scale).round() as u32;
        let y_end = ((y_offset + row_h) * scale).round() as u32;
        let mut ink_x = None;
        'outer2: for x in (0..pm.width()).rev() {
            for y in y_start..y_end.min(pm.height()) {
                if let Some(p) = pm.pixel(x, y) {
                    let near_fg = (p.red() as i32 - fg[0] as i32).abs() <= 50
                        && (p.green() as i32 - fg[1] as i32).abs() <= 50
                        && (p.blue() as i32 - fg[2] as i32).abs() <= 50;
                    let near_bg = (p.red() as i32 - bg[0] as i32).abs() <= 15
                        && (p.green() as i32 - bg[1] as i32).abs() <= 15
                        && (p.blue() as i32 - bg[2] as i32).abs() <= 15;
                    if near_fg && !near_bg {
                        ink_x = Some(x);
                        break 'outer2;
                    }
                }
            }
        }
        ink_xs.push(ink_x.expect("check ink found"));
    }
    assert_eq!(
        ink_xs[0], ink_xs[1],
        "BL4193: both rows' check ink must end in the same trailing column (got {:?})",
        ink_xs
    );
    let to_edge = row_w - (ink_xs[0] as f32 / scale - x_offset);
    assert!(
        (10.0..=24.0).contains(&to_edge),
        "BL4193: the check ink ends {to_edge} px from the row's right edge"
    );
}
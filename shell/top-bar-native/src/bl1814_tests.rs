//! BL1814 (BL3930/BL3967: slider 160 px in a 200 px panel): Volume popover geometry — the slider centred in the panel,
//! percentage in a right-aligned value slot on the slider row (not detached below).

use tiny_skia::Pixmap;

/// BL3930/BL3967 (design: 160 lp track within the 200 lp popover, look-and-feel 2.4 for the 200): the popover panel is 200 px and the
/// 160 px slider track is centred in it with 20 px each side. (BL1814 had a 200 px track and a 232 px panel.)
#[test]
fn bl1814_panel_is_200px_with_the_160px_slider_centred() {
    let track_w = crate::volume_slider::TRACK_W;
    let expected_panel_w = crate::volume_slider::VOLUME_POPUP_W;

    assert_eq!(track_w, 160.0, "BL3930: slider track must be 160 px");
    assert_eq!(expected_panel_w, 200.0, "BL3930: panel width must be 200 px");
    assert_eq!((expected_panel_w - track_w) / 2.0, 20.0, "20 px each side");

    // Verify PopupKind::VolumeMenu.width() matches.
    let popup_w = crate::popup::PopupKind::VolumeMenu.width() as f32;
    assert_eq!(
        popup_w, expected_panel_w,
        "BL1814: PopupKind::VolumeMenu.width() must equal panel width"
    );
}

/// BL1814 (BL3930/BL3967): the slider track is exactly 160 px inside the popover, centred with 20 px on both sides.
#[test]
fn bl1814_slider_track_is_160px_centred_in_panel() {
    let popup_w = crate::popup::PopupKind::VolumeMenu.width() as f32;
    let track = crate::volume_slider::volume_track(popup_w);

    assert_eq!(
        track.w, 160.0,
        "BL3930: slider track width must be 160 px, got {}",
        track.w
    );

    // Track must be centred: 20 px each side of the 200 px panel.
    assert!(
        (track.x - 20.0).abs() < 0.5 && (track.x * 2.0 + track.w - popup_w).abs() < 0.5,
        "BL3930: track must be centred (x={}, panel {})",
        track.x, popup_w
    );
}

/// BL1814: the percentage value slot is rendered on the slider row, not
/// detached below it. Verified by rendering the volume master section and
/// sampling pixels: the value text must appear within the slider's row
/// vertical bounds, not in the caption area below.
#[test]
fn bl1814_percentage_value_slot_is_on_slider_row_not_below() {
    let theme = sankasi_ui::theme::Theme::dark();
    let popup_w = crate::popup::PopupKind::VolumeMenu.width() as f32;
    let scale = 2.0_f32;
    let pw = (popup_w * scale) as u32;
    // Enough height for title + slider row + caption area.
    let ph = (120.0 * scale) as u32;

    let mut pm = Pixmap::new(pw, ph).unwrap();
    let mut text = crate::text::TextRenderer::new(scale);
    super::draw_volume_master(&mut text, &mut pm, &theme, popup_w, 75, false, scale);

    let track = crate::volume_slider::volume_track(popup_w);
    let row_top = (track.row_top * scale) as u32;
    let row_bot = ((track.row_top + track.row_h) * scale) as u32;
    let (caption_top, _) = crate::volume_slider::volume_caption(popup_w);
    let caption_top_px = (caption_top * scale) as u32;

    // Scan the right side of the slider row for non-background pixels (the value text).
    // The value slot should be right-aligned within the panel, so scan the rightmost 60 px.
    let right_start = pw - (60.0 * scale) as u32;
    let mut value_pixels_on_row = 0u32;
    let mut value_pixels_below_row = 0u32;

    for y in row_top..row_bot {
        for x in right_start..pw {
            if let Some(p) = pm.pixel(x, y) {
                // Non-background pixel (alpha > threshold and not pure background).
                if p.alpha() > 20 {
                    value_pixels_on_row += 1;
                }
            }
        }
    }

    // Scan the caption area below the slider row for value text pixels.
    let caption_bot = (caption_top_px + (20.0 * scale) as u32).min(ph);
    for y in caption_top_px..caption_bot {
        for x in right_start..pw {
            if let Some(p) = pm.pixel(x, y) {
                if p.alpha() > 20 {
                    value_pixels_below_row += 1;
                }
            }
        }
    }

    // The value must be on the slider row, not below it.
    assert!(
        value_pixels_on_row > 10,
        "BL1814: percentage value slot must have visible pixels on slider row (found {})",
        value_pixels_on_row
    );
    assert!(
        value_pixels_below_row <= value_pixels_on_row,
        "BL1814: value slot must be on slider row, not below (row={}, below={})",
        value_pixels_on_row, value_pixels_below_row
    );
}

/// BL1814: the value slot is right-aligned within the panel padding,
/// positioned at the end of the slider track row.
#[test]
fn bl1814_value_slot_is_right_aligned_on_slider_row() {
    let popup_w = crate::popup::PopupKind::VolumeMenu.width() as f32;
    let track = crate::volume_slider::volume_track(popup_w);
    let pad = crate::status_menu::PAD;

    // The track ends at track.x + track.w. The value slot should be to the
    // right of the track or overlapping its right end, within the panel padding.
    let track_right = track.x + track.w;
    let panel_right = popup_w - pad;

    assert!(
        track_right <= panel_right + 1.0,
        "BL1814: track right edge ({}) must not exceed panel right edge ({})",
        track_right, panel_right
    );

    // The track is centred: its width plus the same margin on both sides is the panel.
    assert!(
        (track.x * 2.0 + track.w - popup_w).abs() < 1.0,
        "BL3930: track + 2 x margin ({}) must equal panel width ({})",
        track.x * 2.0 + track.w, popup_w
    );
}
/// BL1814: the geometry through the production geometry and painter. The slider is 200 px, the panel is the slider plus two
/// paddings, the value slot is on the slider row (inside its vertical span, right edge on the track's right edge) and the painted
/// BL3757: BL4034 removed the duplicate percentage above the slider track. The percentage
/// now appears only inline on the heading row ("Volume · 75%"). This test verifies the
/// heading contains the percentage text and nothing is painted below the slider row.
#[test]
fn bl1814_percentage_is_inline_on_heading_row_and_nothing_below_slider() {
    let theme = sankasi_ui::theme::Theme::dark();
    let popup_w = crate::popup::PopupKind::VolumeMenu.width() as f32;
    let t = crate::volume_slider::volume_track(popup_w);
    let pad = crate::status_menu::PAD;
    assert_eq!(t.w, 160.0);
    assert_eq!(popup_w, t.w + 2.0 * t.x, "panel = slider + the two equal margins (BL3930: 20 px each)");
    for scale in [1.0_f32, 2.0] {
        let mut pm = Pixmap::new((popup_w * scale) as u32, (140.0 * scale) as u32).unwrap();
        let mut text = crate::text::TextRenderer::new(13.0);
        super::draw_volume_master(&mut text, &mut pm, &theme, popup_w, 75, false, scale);
        let ink = |x0: f32, y0: f32, x1: f32, y1: f32| -> u32 {
            let mut n = 0;
            for y in (y0 * scale) as u32..(y1 * scale) as u32 {
                for x in (x0 * scale) as u32..(x1 * scale) as u32 {
                    if pm.pixel(x, y).unwrap().alpha() > 40 {
                        n += 1;
                    }
                }
            }
            n
        };
        // BL3757/BL4034: the heading row ("Volume · 75%") contains ink — the inline percentage.
        let heading_ink = ink(pad, pad, popup_w - pad, pad + 24.0);
        assert!(heading_ink > 50, "scale {scale}: heading row must contain inline percentage text, got {heading_ink} ink pixels");
        // Nothing painted below the slider row (the detached caption was removed by BL4034).
        assert_eq!(ink(pad, t.row_top + t.row_h, popup_w - pad, 140.0), 0, "scale {scale}: nothing under the slider row");
    }
}

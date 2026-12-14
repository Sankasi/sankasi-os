//! BL5097 (loop23/volume-popover-layout, P1): the Sound popover's no-device state is a
//! broad frosted recovery surface - the speaker icon on its disc, a one-line reason, a
//! Retry pill on its own reserved row (never overlapping the reason line), and the
//! Sound settings… link under the card - on the shipped draw path.

#[allow(dead_code)]
fn px(pm: &tiny_skia::Pixmap, x: f32, y: f32) -> [u8; 4] {
    let p = pm.pixel(x as u32, y as u32).unwrap().demultiply();
    [p.red(), p.green(), p.blue(), p.alpha()]
}

fn render_no_device(theme: &sankasi_ui::theme::Theme) -> tiny_skia::Pixmap {
    let mut pm = tiny_skia::Pixmap::new(200, 220).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    let avail = sankasi_audio_state::AudioAvailability { has_output: false, discovering: false };
    crate::draw::draw_volume_master_typed_avail(&mut text, &mut pm, theme, 200.0, 50, false, 1.0, None, Some(&avail));
    pm
}

/// BL5097: the recovery layout's boxes do not intersect - the Retry pill's reserved row
/// is clear of the one-line reason band, on the shipped geometry the painter and the
/// click dispatch share.
#[test]
fn bl5097_retry_and_reason_boxes_do_not_intersect() {
    let theme = sankasi_ui::theme::Theme::dark();
    let pm = render_no_device(&theme);
    let (reason_x, reason_y, reason_w, reason_h) = crate::draw::volume_no_device_reason_rect(200.0);
    let (rx, ry, rw, rh) = crate::draw::volume_rescan_rect(200.0);
    let overlap_x = reason_x < rx + rw && rx < reason_x + reason_w;
    let overlap_y = reason_y < ry + rh && ry < reason_y + reason_h;
    assert!(!(overlap_x && overlap_y),
        "BL5097: the Retry pill ({rx},{ry},{rw},{rh}) must not overlap the reason band ({reason_x},{reason_y},{reason_w},{reason_h})");
    // both boxes carry real ink on the render: the reason text and the pill are drawn
    let band_ink = |bx: f32, by: f32, bw: f32, bh: f32| -> i32 {
        let mut n = 0;
        for x in (bx as u32)..((bx + bw) as u32) {
            for y in (by as u32)..((by + bh) as u32) {
                if px(&pm, x as f32, y as f32)[3] > 0 { n += 1; }
            }
        }
        n
    };
    assert!(band_ink(reason_x, reason_y, reason_w, reason_h) > 10, "BL5097: the one-line reason is drawn");
    assert!(band_ink(rx, ry, rw, rh) > (rw * rh) as i32 / 3, "BL5097: the Retry pill fills its reserved row");
}

/// BL5097: the no-device state is a broad frosted Sound surface, not the cramped 52 px
/// capsule: the card spans the popover's inner width and is 96 px tall, and the painter
/// drew it (the popup grows to fit - the height maths shares the same step).
#[test]
fn bl5097_no_device_state_is_a_broad_frosted_surface() {
    let theme = sankasi_ui::theme::Theme::dark();
    let pm = render_no_device(&theme);
    let pad = crate::status_menu::PAD;
    let (cx, cy, cw, ch) = crate::draw::volume_no_device_card(200.0);
    assert_eq!((cx, cw), (pad, 200.0 - pad * 2.0), "BL5097: the card spans the popover's inner width");
    assert!(ch >= 90.0, "BL5097: the card is broad (96 px), got {ch}");
    let mid = px(&pm, cx + cw / 2.0, cy + ch / 2.0);
    // BL5609 (newer): frosted glass, translucent
    assert!(mid[3] > 60, "BL5097: the frosted card is drawn: {mid:?}");
    // the Sound settings… link starts under the card on both the painter and the height maths
    let link = crate::popover_data::volume_link(&crate::popover_data::PopupContent::default());
    assert!(link.top >= crate::draw::volume_no_device_end(200.0) - 0.5,
        "BL5097: the Sound settings… link sits under the recovery card");
}

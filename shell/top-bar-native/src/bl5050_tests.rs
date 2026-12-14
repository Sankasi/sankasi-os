//! BL5050 (loop17/audio-unavailable-1of5, P1): the volume popover with no output device is a compact
//! glass card - a circular icon disc with the speaker glyph, the honest "No output device" wording
//! Settings > Sound shows, over the card's thin edge and rim light - on the shipped draw path
//! (draw_volume_master_typed_avail, which the live popup calls).

#[allow(dead_code)]
fn px(pm: &tiny_skia::Pixmap, x: f32, y: f32) -> [u8; 4] {
    let p = pm.pixel(x as u32, y as u32).unwrap().demultiply();
    [p.red(), p.green(), p.blue(), p.alpha()]
}

fn render_no_device(theme: &sankasi_ui::theme::Theme) -> tiny_skia::Pixmap {
    let mut pm = tiny_skia::Pixmap::new(200, 160).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    let avail = sankasi_audio_state::AudioAvailability { has_output: false, discovering: false };
    crate::draw::draw_volume_master_typed_avail(&mut text, &mut pm, theme, 200.0, 50, false, 1.0, None, Some(&avail));
    pm
}

/// BL5050: the no-device popover draws the glass card: an inset rounded surface with the material's
/// edge line, not just a bare text caption on the panel.
#[test]
fn bl5050_no_device_state_is_a_glass_card_not_a_bare_caption() {
    let theme = sankasi_ui::theme::Theme::dark();
    let pm = render_no_device(&theme);
    let pad = crate::status_menu::PAD;
    // BL5097: the card is the broad recovery surface (full-width minus pads, 96 px tall)
    let (card_x, card_y, card_w, card_h) = crate::draw::volume_no_device_card(200.0);
    // the card's fill is present (nearly opaque inset surface) with rounded corners
    let mid = px(&pm, card_x + card_w / 2.0, card_y + card_h / 2.0);
    // BL5609 (newer): the recovery card is frosted glass (translucent), not an opaque charcoal slab
    assert!(mid[3] > 60, "the glass card is drawn: {mid:?}");
    assert_eq!(px(&pm, card_x + 1.0, card_y + 1.0)[3], 0, "the corner is cut by the 14 px radius");
    // the material's thin edge line hugs the card's perimeter
    let edge = px(&pm, card_x + card_w / 2.0, card_y + 1.0);
    assert!(edge[3] > 0, "the card carries its edge line: {edge:?}");
}

/// BL5050: the honest state wording (the same string Settings > Sound shows) is drawn inside the card,
/// and the speaker icon sits on its circular disc.
#[test]
fn bl5050_no_device_card_shows_the_settings_wording_and_speaker_disc() {
    let theme = sankasi_ui::theme::Theme::dark();
    let pm = render_no_device(&theme);
    let pad = crate::status_menu::PAD;
    let (_, card_y, _, card_h) = crate::draw::volume_no_device_card(200.0);
    let cy = card_y + 28.0; // BL5097: the disc sits on the card's upper half
    // the icon disc at 26 px from the card's left
    let disc = px(&pm, pad + 26.0, cy);
    assert!(disc[3] > 0, "the circular icon disc is drawn");
    // the wording's ink fills the band right of the disc
    let mut ink = 0;
    for x in (pad as u32 + 58)..(200 - pad as u32 - 8) {
        for y in (cy - 8.0) as u32..(cy + 8.0) as u32 {
            if px(&pm, x as f32, y as f32)[3] > 0 { ink += 1; }
        }
    }
    assert!(ink > 10, "the 'No output device' wording is drawn inside the card: {ink}");
    assert_eq!(sankasi_audio_state::NO_OUTPUT_DEVICE, "No output device", "same wording as Settings > Sound");
}

/// BL5075: the no-device card carries a high-contrast Rescan pill, and the Control
/// Centre's volume row reads the same audio state - the shared honest wording when
/// there is no output device, never "Volume 40%" beside Sound's "No output device".
#[test]
fn bl5075_no_device_card_has_a_rescan_pill_and_cc_volume_row_matches_the_shared_state() {
    use crate::control_center as cc;
    let theme = sankasi_ui::theme::Theme::dark();

    // the popover card: the Rescan pill is drawn in the accent inside the card's right half
    let pm = render_no_device(&theme);
    let pad = crate::status_menu::PAD;
    let (rx, ry, rw, rh) = crate::draw::volume_rescan_rect(200.0);
    let mut pill_ink = 0;
    let mut pill_fg = 0;
    for x in (rx as u32)..((rx + rw) as u32) {
        for y in (ry as u32)..((ry + rh) as u32) {
            let p = px(&pm, x as f32, y as f32);
            if p[3] > 200 { pill_ink += 1; }
            if [p[0], p[1], p[2]] == theme.accent { pill_fg += 1; }
        }
    }
    assert!(pill_ink > (rw * rh) as i32 / 2, "BL5075: the Rescan pill fills its capsule: {pill_ink}");
    // the pill is the accent-tinted capsule; its label draws in near-full accent ink over it.
    // Count pixels whose ink is closer to the accent than to the pill's blended background:
    // a labelled, high-contrast pill has a real band of accent-dominant pixels mid-capsule.
    let mut label_ink = 0;
    for x in ((rx + 4.0) as u32)..((rx + rw - 4.0) as u32) {
        for y in ((ry + 4.0) as u32)..((ry + rh - 4.0) as u32) {
            let p = px(&pm, x as f32, y as f32);
            let dist = |c: [u8; 3]| (p[0] as i32 - c[0] as i32).abs() + (p[1] as i32 - c[1] as i32).abs() + (p[2] as i32 - c[2] as i32).abs();
            // BL5609 (newer): Retry is a white capsule with dark ink, so the label is the dark pixels on it
            if (p[0] as i32 + p[1] as i32 + p[2] as i32) < 300 { label_ink += 1; }
        }
    }
    assert!(label_ink > 15, "BL5075: the Rescan pill draws its label in the accent (high contrast): {label_ink}");
    // the pill rect is the one the click dispatch uses
    let (dx, dy, dw, dh) = crate::draw::volume_rescan_rect(200.0);
    assert_eq!((dx, dy, dw, dh), (rx, ry, rw, rh));

    // the Control Centre: one audio state on every surface. Without output the volume
    // row shows the shared wording (never a percentage); with output it shows "40%".
    let layout = cc::layout(false);
    let mut text = crate::text::TextRenderer::new(13.0);
    let scale = 1.0f32;
    let mut render_row = |has_output: bool| {
        let mut pm = tiny_skia::Pixmap::new((cc::WIDTH * scale).ceil() as u32, (layout.height * scale).ceil() as u32).unwrap();
        let data = cc::CcData { volume: 40, has_output, ..Default::default() };
        super::cc_sections::draw_quick_sections(&mut pm, &mut text, &theme, &data, &layout, None, scale);
        pm
    };
    let ink_in = |pm: &tiny_skia::Pixmap, g: &cc::Row2, needle: [u8; 3]| -> i32 {
        let mut n = 0;
        for y in (g.y as u32)..((g.y + g.h) as u32) {
            for x in (g.x as u32)..((g.x + g.w) as u32) {
                let p = pm.pixel(x, y).unwrap().demultiply();
                if [p.red(), p.green(), p.blue()] == needle { n += 1; }
            }
        }
        n
    };
    let no_dev = render_row(false);
    let with_dev = render_row(true);
    let vol = &layout.volume;
    // with a device: the percentage renders (some fg ink in the value area)
    assert!(ink_in(&with_dev, vol, theme.fg) + ink_in(&with_dev, vol, theme.mut_) > 20,
        "BL5075: the volume row with a device shows its value");
    // without a device: the muted-value branch is replaced - the row must NOT show "40%".
    // The shared wording draws with the glass-tuned muted ink (BL5069), not the raw mut_
    // token; compare against the with-device render: the no-device value is the long honest
    // wording, so it draws far more glass-muted ink than "40%".
    let glass_mut = crate::draw::glass_muted_ink(&theme);
    let muted_nod = ink_in(&no_dev, vol, glass_mut);
    let muted_dev = ink_in(&with_dev, vol, glass_mut);
    assert!(muted_nod > muted_dev + 30,
        "BL5075: without a device the volume row shows the shared wording, not the percentage (nod {muted_nod} vs dev {muted_dev})");
    // and it is the exact shared string, the one Settings > Sound shows
    assert_eq!(sankasi_audio_state::NO_OUTPUT_DEVICE, "No output device");

    // Acceptance captures: the no-device state and the with-device state.
    if let Ok(dir) = std::env::var("BL5075_EVIDENCE") {
        std::fs::create_dir_all(&dir).unwrap();
        let save = |pm: &tiny_skia::Pixmap, name: &str| {
            let mut scaled = tiny_skia::Pixmap::new((pm.width() as u32) * 2, (pm.height() as u32) * 2).unwrap();
            scaled.draw_pixmap(0, 0, pm.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::from_scale(2.0, 2.0), None);
            scaled.save_png(format!("{dir}/{name}")).unwrap();
        };
        save(&no_dev, "bl5075-no-device.png");
        save(&with_dev, "bl5075-with-device.png");
    }
}

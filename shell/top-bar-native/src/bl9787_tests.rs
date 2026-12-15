//! BL9787 (owner/battery-single-glyph): the owner's 8:21 capture showed a bolt battery
//! glyph plus a separate "82%" label; the percentage and the plug/bolt status belong in
//! ONE battery glyph. These tests drive the shipped stateless painter
//! (draw::paint_battery_glyph) at 1x and 2x for the four states the row names —
//! AC-charging, AC-full, on battery at 82 % and at 15 % — and assert one glyph each
//! with the number readable inside it.
use sankasi_ui::theme::Theme;

fn at(pm: &tiny_skia::Pixmap, x: u32, y: u32) -> [u8; 4] {
    let w = pm.width() as usize;
    let i = ((y as usize) * w + x as usize) * 4;
    [pm.data()[i], pm.data()[i + 1], pm.data()[i + 2], pm.data()[i + 3]]
}

/// (charging, percent, ac_online) for the four states the row's test names.
const STATES: [(bool, u8, bool); 4] = [(true, 82, true), (false, 100, true), (false, 82, false), (false, 15, false)];

#[test]
fn bl9787_one_glyph_with_the_percent_inside_in_every_state() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        for scale in [1.0_f32, 2.0] {
            for (charging, percent, ac) in STATES {
                let slot = crate::bar::BAR_TRAY_W;
                let mut pm = tiny_skia::Pixmap::new((64.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
                crate::draw::paint_battery_glyph(&mut pm, &theme, true, 0.0, 0.0, slot, 28.0, charging, percent, ac, scale, 0.0);
                let w = pm.width() as usize;
                let ink_col = |col: usize| (0..pm.height() as usize).any(|row| pm.data()[(row * w + col) * 4 + 3] > 0);
                let end = (slot * scale) as usize;
                assert!((0..end).any(ink_col), "{charging}/{percent}/{ac} at {scale}x: the glyph draws");
                assert!(!(end..(64.0 * scale) as usize).any(ink_col),
                    "{charging}/{percent}/{ac} at {scale}x: ONE glyph — no separate label right of the slot");
                // the percentage is white text inside the body: near-white ink in the
                // body's left/middle band (the bolt/plug occupies the right inside)
                let bx = ((slot - 26.0) / 2.0 - 1.0) * scale;
                let by = ((28.0 - 18.0) / 2.0) * scale;
                let mut white = 0usize;
                for y in (by + 2.0 * scale) as u32..(by + 12.0 * scale) as u32 {
                    for x in (bx + 2.0 * scale) as u32..(bx + 14.0 * scale) as u32 {
                        let c = at(&pm, x, y);
                        if c[3] > 200 && c[0] > 200 && c[1] > 200 && c[2] > 200 { white += 1; }
                    }
                }
                assert!(white >= 8, "{charging}/{percent}/{ac} at {scale}x: the number reads inside the body ({white} white px)");
            }
        }
    }
}

#[test]
fn bl9787_fill_and_overlay_follow_the_state() {
    let theme = Theme::dark();
    let scale = 2.0_f32;
    let slot = crate::bar::BAR_TRAY_W;
    let body_px = |pm: &tiny_skia::Pixmap| -> [u8; 4] {
        // interior top-left: above the 9 px number's top edge and left of the bolt
        let bx = ((slot - 26.0) / 2.0 - 1.0) * scale;
        let by = ((28.0 - 18.0) / 2.0) * scale;
        at(pm, bx as u32 + 4, by as u32 + 4)
    };
    let render = |charging: bool, percent: u8, ac: bool| {
        let mut pm = tiny_skia::Pixmap::new((64.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
        crate::draw::paint_battery_glyph(&mut pm, &theme, true, 0.0, 0.0, slot, 28.0, charging, percent, ac, scale, 0.0);
        pm
    };
    let success = theme.token("success").unwrap_or([52, 168, 83]);
    let danger = theme.token("danger").unwrap_or([224, 82, 82]);
    let dark = |c: [u8; 3]| -> [u8; 3] { [0, 1, 2].map(|k| (c[k] as f32 * 0.55).round() as u8) };
    // charging: green fill; low: red fill; normal: dark neutral
    let ch = body_px(&render(true, 82, true));
    let g = dark(success);
    assert!((0..3).all(|k| (ch[k] as i32 - g[k] as i32).abs() <= 6), "charging fill is the darkened success green: {ch:?}");
    let low = body_px(&render(false, 15, false));
    let r = dark(danger);
    assert!((0..3).all(|k| (low[k] as i32 - r[k] as i32).abs() <= 6), "under 20% fill is the darkened danger red: {low:?}");
    let norm = body_px(&render(false, 82, false));
    assert!(norm[0] < 60 && norm[1] < 60 && norm[2] < 60, "normal fill is the dark interior: {norm:?}");
    // the bolt (charging) and the plug (AC full) overlay at the right inside the body
    let overlay_white = |pm: &tiny_skia::Pixmap| -> usize {
        let bx = ((slot - 26.0) / 2.0 - 1.0) * scale;
        let by = ((28.0 - 18.0) / 2.0) * scale;
        let mut n = 0;
        for y in (by + 3.0 * scale) as u32..(by + 11.0 * scale) as u32 {
            for x in (bx + 18.0 * scale) as u32..(bx + 24.0 * scale) as u32 {
                let c = at(pm, x, y);
                if c[3] > 200 && c[0] > 235 && c[1] > 235 && c[2] > 235 { n += 1; }
            }
        }
        n
    };
    assert!(overlay_white(&render(true, 82, true)) >= 4, "charging overlays the bolt inside the glyph");
    assert!(overlay_white(&render(false, 100, true)) >= 4, "AC full overlays the plug inside the glyph");
    // on battery neither overlay is drawn: the right inside carries only the number,
    // so its white ink there is thinner than the bolt's solid stroke
    let on_batt = overlay_white(&render(false, 82, false));
    let bolt = overlay_white(&render(true, 82, true));
    assert!(on_batt < bolt, "on battery: no bolt overlay inside the glyph ({on_batt} vs {bolt})");
}

#[test]
fn bl9787_bolt_and_plug_helpers_paint() {
    let mut pm = tiny_skia::Pixmap::new(20, 20).unwrap();
    crate::draw::draw_battery_bolt(&mut pm, 2.0, 2.0, [255, 255, 255], 2.0);
    let n = pm.data().chunks(4).filter(|c| c[3] > 200 && c[0] > 235).count();
    assert!(n > 10, "bolt helper paints white ink: {n}");
    let mut pm2 = tiny_skia::Pixmap::new(20, 20).unwrap();
    crate::draw::draw_battery_plug(&mut pm2, 2.0, 2.0, [255, 255, 255], 2.0);
    let n2 = pm2.data().chunks(4).filter(|c| c[3] > 200 && c[0] > 235).count();
    assert!(n2 > 10, "plug helper paints white ink: {n2}");
}

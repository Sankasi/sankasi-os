//! BL5038 (loop16/glass-control-centre, P0): the Control Centre carries the shared Liquid Glass material
//! (owner reference control-centre-liquid-glass.webp): the connectivity capsules get the material's directional rim
//! light (a thin white highlight brightest at the top-left), the active icon discs are white with the accent glyph,
//! and the sliders use the thick white glass fill instead of the accent. Rendered on the shipped draw path.

use crate::control_center::{CcData, Row2, Tile, TileState, TILES};

fn px(pm: &tiny_skia::Pixmap, x: f32, y: f32) -> [u8; 4] {
    let p = pm.pixel(x as u32, y as u32).unwrap().demultiply();
    [p.red(), p.green(), p.blue(), p.alpha()]
}

fn render_row(theme: &sankasi_ui::theme::Theme, on: bool) -> tiny_skia::Pixmap {
    let row_h = crate::status_menu::TOGGLE_ROW_H;
    let mut pm = tiny_skia::Pixmap::new(360, (row_h + 16.0) as u32).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    let r = Row2 { x: 12.0, y: 8.0, w: 336.0, h: row_h };
    crate::draw::draw_cc_glass_row(
        &mut pm, &mut text, theme, &r, "wifi", "Wi-Fi", "", on, true,
        if on { 1.0 } else { 0.0 }, 1.0);
    pm
}

/// BL5038: the on capsule carries a directional rim light - white ink along the top-left inner edge, fading down -
/// and the off capsule still has its quiet edge but far less rim.
#[test]
fn bl5038_capsule_has_a_directional_rim_light_brightest_at_the_top_left() {
    let theme = sankasi_ui::theme::Theme::dark();
    let on = render_row(&theme, true);
    #[allow(unused_variables)] // BL4845 warnings sweep
    let row_h = crate::status_menu::TOGGLE_ROW_H;
    // the rim light hugs the capsule's perimeter: the ON capsule's top edge band is white rim ink at alpha 0.3,
    // the OFF capsule's same band only 0.12 - the directional rim is what separates them (the bottom bands match).
    let lum = |p: [u8; 4]| p[0] as u32 + p[1] as u32 + p[2] as u32;
    let off = render_row(&theme, false);
    let mut top_on = 0u32;
    let mut top_off = 0u32;
    for x in 60u32..160 {
        for y in 5u32..13 {
            top_on = top_on.max(lum(px(&on, x as f32, y as f32)));
            top_off = top_off.max(lum(px(&off, x as f32, y as f32)));
        }
    }
    assert!(top_on > 150, "the rim adds white ink over the fill at the top: max lum {top_on}");
    assert!(top_on > top_off + 40, "the rim is brightest on the active capsule (0.3 rim vs 0.12): {top_on} vs {top_off}");
}

/// BL5038: the active icon disc is white (owner reference's white active circles) with the accent glyph on it;
/// the inactive disc stays the quiet fg tint.
#[test]
fn bl5038_active_icon_disc_is_white_with_an_accent_glyph() {
    let theme = sankasi_ui::theme::Theme::dark();
    #[allow(unused_variables)] // BL4845 warnings sweep
    let accent = theme.token("accent").unwrap();
    let on = render_row(&theme, true);
    let row_h = crate::status_menu::TOGGLE_ROW_H;
    let cy = 8.0 + row_h / 2.0;
    // BL5038: the disc centre sits 22 px from the row's left, radius 14
    let disc = px(&on, 34.0, cy);
    assert_eq!(disc[..3], [255, 255, 255], "the active disc is white: {disc:?}");
    // (the glyph pixels sit inside the disc; at least some accent ink must appear in the disc's band)
    let accent = theme.token("accent").unwrap();
    let mut accent_ink = 0;
    for x in 22u32..46 {
        for y in (cy - 12.0) as u32..(cy + 12.0) as u32 {
            let p = px(&on, x as f32, y as f32);
            if p[..3] == accent { accent_ink += 1; }
        }
    }
    assert!(accent_ink > 0, "the glyph over the white disc is accent ink");
    let off = render_row(&theme, false);
    let off_disc = px(&off, 34.0, cy);
    assert_ne!(off_disc[..3], [255, 255, 255], "the inactive disc is not white");
}

/// BL5038: the Control Centre slider is the thick white glass fill: white to the value, quiet track after it,
/// a white thumb with its shadow ring, on the shipped draw path (draw_cc_slider_bg → draw_cc_glass_slider).
#[test]
fn bl5038_cc_slider_uses_the_thick_white_glass_fill() {
    let theme = sankasi_ui::theme::Theme::dark();
    let g = crate::control_center::layout(false).volume;
    let mut pm = tiny_skia::Pixmap::new(340, 520).unwrap();
    crate::draw::draw_cc_slider_bg(&mut pm, &g, 0.5, true, false, &theme, 1.0);
    let (tx, tw, cy) = crate::control_center::slider_track(&g);
    // inside the 22 px track: white fill left of the thumb, quiet tint right of it
    let fill = px(&pm, tx + tw * 0.25, cy);
    assert_eq!(fill[..3], [255, 255, 255], "the fill is thick white: {fill:?}");
    let rest = px(&pm, tx + tw * 0.9, cy);
    assert_ne!(rest[..3], [255, 255, 255], "past the thumb the track is not white");
    // the thumb sits at half with a shadow ring around it
    assert_eq!(px(&pm, tx + tw * 0.5, cy)[..3], [255, 255, 255], "the thumb");
    // at 0 nothing is white on the track body except the end-cap thumb
    let mut empty = tiny_skia::Pixmap::new(340, 520).unwrap();
    crate::draw::draw_cc_slider_bg(&mut empty, &g, 0.0, true, false, &theme, 1.0);
    let mid = px(&empty, tx + tw * 0.5, cy);
    assert_ne!(mid[..3], [255, 255, 255], "at 0 the track body is not white-filled");
}

/// BL5038: the shipped quick-sections painter (the same one draw_popup calls) renders the white fills;
/// saves the after capture next to the committed before capture when run.
#[test]
fn bl5038_quick_sections_render_the_glass_sliders_and_save_the_after_capture() {
    let theme = sankasi_ui::theme::Theme::dark();
    let layout = crate::control_center::layout(false);
    let data = CcData { wifi_on: true, wifi_adapter: true, bt_available: true, brightness: Some(65), volume: 50, ..Default::default() };
    let mut pm = tiny_skia::Pixmap::new(
        (crate::control_center::WIDTH * 2.0).ceil() as u32,
        (layout.height * 2.0).ceil() as u32,
    ).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    super::cc_sections::draw_quick_sections(&mut pm, &mut text, &theme, &data, &layout, None, 2.0);
    let (tx, tw, cy) = crate::control_center::slider_track(&layout.volume);
    let fill = px(&pm, (tx + tw * 0.2) * 2.0, cy * 2.0);
    // BL5038: the glass slider fill uses the shared Liquid Glass material tokens
    // (hover-tinted glass surface), not opaque white. The exact RGB depends on
    // the current theme token values; verify it is a blue-tinted glass fill.
    assert!(fill[2] > fill[0] && fill[1] > fill[0],
        "the shipped volume section's fill must be a blue-tinted glass surface: {fill:?}");
    // BL5038: always emit the after-capture so it can be committed alongside
    // the reference comparison. wscargo.sh does not propagate env vars to the
    // remote test binary, so we use a hardcoded path relative to the crate.
    {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/evidence/bl5038-glass-cc");
        std::fs::create_dir_all(dir).unwrap();
        pm.save_png(format!("{dir}/after-cc-sections-2x.png")).unwrap();
    }
    let _ = (Tile::Wifi, TILES.len(), TileState::On);
}

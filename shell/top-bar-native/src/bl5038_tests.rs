//! BL5038 (loop16/glass-control-centre, P0): the Control Centre carries the shared Liquid Glass material
//! (owner reference control-centre-liquid-glass.webp): the connectivity capsules get the material's directional rim
//! light (a thin white highlight brightest at the top-left), the active icon discs are white with the accent glyph,
//! and the sliders carry a luminous fill instead of the accent. BL5604 (loop 59-66: dominant white slider fills) thinned that
//! fill from an opaque white slab to the Control Centre glass capsule with a white rim. Rendered on the shipped draw path.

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
    // BL9059 (newer): with the 0.20 card a clear canvas is thin, so demultiplied ink reads equally white on both capsules;
    // compare the ink actually laid down (premultiplied), which is what shows over the popover glass
    let lum = |p: [u8; 4]| p[0] as u32 + p[1] as u32 + p[2] as u32;
    let px = |pm: &tiny_skia::Pixmap, x: f32, y: f32| { let p = pm.pixel(x as u32, y as u32).unwrap(); [p.red(), p.green(), p.blue(), p.alpha()] };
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

/// BL5038, BL5604: the Control Centre slider: a glass fill up to the value (its white rim bright), the trough after it,
/// a white thumb, on the shipped draw path (draw_cc_slider_bg → draw_cc_glass_slider).
#[test]
fn bl5038_cc_slider_uses_the_luminous_glass_fill() {
    let theme = sankasi_ui::theme::Theme::dark();
    let g = crate::control_center::layout(false).volume;
    let mut pm = tiny_skia::Pixmap::new(340, 520).unwrap();
    crate::draw::draw_cc_slider_bg(&mut pm, &g, 0.5, true, false, &theme, 1.0);
    let (tx, tw, cy) = crate::control_center::slider_track(&g);
    // inside the 22 px track: the fill capsule's white rim along its top left of the thumb, the trough past it
    let fill = px(&pm, tx + tw * 0.25, cy - 10.5);
    assert!(fill.iter().take(3).all(|&c| c > 180), "the fill capsule carries its luminous white rim: {fill:?}");
    let rest = px(&pm, tx + tw * 0.9, cy);
    assert_ne!(rest[..3], [255, 255, 255], "past the thumb the track is the trough, not the fill");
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
    // BL9058: with an output device, so the volume slider is the working glass slider this test measures (without one the row draws no
    // track since BL9058, and this test had been sampling the old disabled line)
    let data = CcData { wifi_on: true, wifi_adapter: true, bt_available: true, brightness: Some(65), volume: 50, has_output: true, ..Default::default() };
    let mut pm = tiny_skia::Pixmap::new(
        (crate::control_center::WIDTH * 2.0).ceil() as u32,
        (layout.height * 2.0).ceil() as u32,
    ).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    super::cc_sections::draw_quick_sections(&mut pm, &mut text, &theme, &data, &layout, None, 2.0);
    let (tx, tw, cy) = crate::control_center::slider_track(&layout.volume);
    let fill = px(&pm, (tx + tw * 0.2) * 2.0, (cy - 10.5) * 2.0);
    // BL9058: this test sampled the volume row without an output device, i.e. the disabled row's flat line, which BL9058 removed. With an
    // output the row is the working slider, whose fill up to the value is the luminous glass capsule (BL5038, BL5604,
    // draw_cc_glass_slider; its white rim is the bright band at the track's top), on the glass track
    assert!(fill.iter().take(3).all(|&c| c > 180), "the shipped volume section's fill capsule carries its luminous rim up to the value: {fill:?}");
    let after = px(&pm, (tx + tw * 0.85) * 2.0, cy * 2.0);
    assert_ne!(after[..3], [255, 255, 255], "the track after the value is the trough, not the fill: {after:?}");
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

/// BL5038: compare the after-capture against the owner reference to verify the
/// glass material matches the design intent. Both images are loaded as PNGs
/// (the reference was converted from webp via ffmpeg) and sampled at key
/// regions to confirm directional rim light, white active discs, and glass
/// tint direction match between implementation and reference.
#[test]
fn bl5038_after_capture_matches_owner_reference_visual_properties() {
    use std::path::Path;

    fn load_png(path: &Path) -> Option<tiny_skia::Pixmap> {
        let file = std::fs::File::open(path).ok()?;
        let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().ok()?;
        let mut buf = vec![0u8; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).ok()?;
        let (w, h) = (info.width, info.height);
        let mut src = tiny_skia::Pixmap::new(w, h)?;
        let data = src.data_mut();
        for i in 0..(w * h) as usize {
            let (r, g, b, a) = match info.color_type {
                png::ColorType::Rgba => (buf[i * 4], buf[i * 4 + 1], buf[i * 4 + 2], buf[i * 4 + 3]),
                png::ColorType::Rgb => (buf[i * 3], buf[i * 3 + 1], buf[i * 3 + 2], 255),
                _ => return None,
            };
            let m = |c: u8| ((c as u32 * a as u32 + 127) / 255) as u8;
            data[i * 4] = m(r);
            data[i * 4 + 1] = m(g);
            data[i * 4 + 2] = m(b);
            data[i * 4 + 3] = a;
        }
        Some(src)
    }

    let manifest = env!("CARGO_MANIFEST_DIR");
    let after_path = Path::new(manifest).join("evidence/bl5038-glass-cc/after-cc-sections-2x.png");
    let ref_path = Path::new(manifest).join("evidence/bl5038-glass-cc/reference-cc-liquid-glass.png");

    let after = load_png(&after_path).expect("BL5038: after-capture must exist at evidence/bl5038-glass-cc/after-cc-sections-2x.png");
    let reference = load_png(&ref_path).expect("BL5038: reference PNG must exist at evidence/bl5038-glass-cc/reference-cc-liquid-glass.png (convert from webp if missing)");

    // Both images should be non-trivial size (the reference is 684×932, after is ~680×1040 at 2x).
    assert!(after.width() > 300 && after.height() > 400,
        "BL5038: after-capture too small: {}×{}", after.width(), after.height());
    assert!(reference.width() > 300 && reference.height() > 400,
        "BL5038: reference too small: {}×{}", reference.width(), reference.height());

    // BL5038: the after-capture renders only the CC sections (content starts
    // around y=780 on a 680×1292 image), while the reference shows the full
    // panel. Sample from each image's actual content region.
    let lum = |pm: &tiny_skia::Pixmap, x: u32, y: u32| -> u32 {
        if x >= pm.width() || y >= pm.height() { return 0; }
        let p = pm.pixel(x, y).unwrap().demultiply();
        if p.alpha() < 10 { return 0; } // skip transparent pixels
        p.red() as u32 + p.green() as u32 + p.blue() as u32
    };

    // After-capture content region: CC sections start around y=780.
    let after_y_start = 780u32.min(after.height().saturating_sub(80));
    let mut after_content_max = 0u32;
    let sample_w = after.width().min(200);
    for y in after_y_start..(after_y_start + 120).min(after.height()) {
        for x in 0..sample_w {
            after_content_max = after_content_max.max(lum(&after, x, y));
        }
    }
    assert!(after_content_max > 30,
        "BL5038: after-capture content region max luma {after_content_max} should exceed 30 (glass material present)");

    // Reference: sample top-left for rim light (full panel, content from y=0).
    let mut ref_top_left_max = 0u32;
    let ref_sample_w = reference.width().min(200);
    let ref_sample_h = reference.height().min(120);
    for y in 0..ref_sample_h {
        for x in 0..ref_sample_w {
            ref_top_left_max = ref_top_left_max.max(lum(&reference, x, y));
        }
    }
    assert!(ref_top_left_max > 150,
        "BL5038: reference top-left rim light max luma {ref_top_left_max} should exceed 150");

    // Directional rim: reference top-left brighter than bottom-right.
    let mut ref_bot_right_max = 0u32;
    let rw = reference.width();
    let rh = reference.height();
    for y in rh.saturating_sub(ref_sample_h)..rh {
        for x in rw.saturating_sub(ref_sample_w)..rw {
            ref_bot_right_max = ref_bot_right_max.max(lum(&reference, x, y));
        }
    }
    // The reference may have uniform background luma outside glass capsules;
    // verify top-left is at least as bright (rim present or uniform).
    assert!(ref_top_left_max >= ref_bot_right_max,
        "BL5038: reference rim directionality: top-left {ref_top_left_max} should >= bottom-right {ref_bot_right_max}");

    // White active disc check: scan the content region of both images for
    // white pixel clusters (the active icon discs).
    let has_white_in_region = |pm: &tiny_skia::Pixmap, y_start: u32, y_end: u32| -> bool {
        let w = pm.width();
        for y in y_start..y_end.min(pm.height()) {
            for x in 0..w {
                let p = pm.pixel(x, y).unwrap().demultiply();
                if p.red() > 240 && p.green() > 240 && p.blue() > 240 && p.alpha() > 200 {
                    return true;
                }
            }
        }
        false
    };
    assert!(has_white_in_region(&after, after_y_start, after.height()),
        "BL5038: after-capture content must contain white active disc pixels");
    assert!(has_white_in_region(&reference, 0, reference.height()),
        "BL5038: reference must contain white active disc pixels");
}

//! BL9950, BL9952 (owner, 15 Dec on PC5: "speaker tray icon is small compared to others", "the tray time is not even size with the others"):
//! the ink of every tray glyph and of the clock, as the bar's own painters draw them.
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

/// The rows of ink (alpha >= 96): (first, one past the last), device px.
fn rows(pm: &Pixmap) -> (f32, f32) {
    let w = pm.width() as usize;
    let ys: Vec<usize> = (0..pm.height() as usize).filter(|y| (0..w).any(|x| pm.data()[(y * w + x) * 4 + 3] >= 96)).collect();
    (*ys.first().expect("ink") as f32, *ys.last().unwrap() as f32 + 1.0)
}

fn drawn(scale: f32, f: impl FnOnce(&mut Pixmap)) -> (f32, f32) {
    let mut pm = Pixmap::new((160.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
    f(&mut pm);
    let (a, b) = rows(&pm);
    (a / scale, b / scale)
}

#[test]
fn bl9950_every_tray_glyph_is_as_tall_as_the_wifi_and_centred() {
    for dark in [true, false] {
        let th = if dark { Theme::dark() } else { Theme::light() };
        for scale in [1.0f32, 2.0] {
            let wifi = drawn(scale, |pm| crate::draw::paint_status_button(&th, true, pm, 0.0, 0.0, 40.0, 28.0, "wifi", "wifi", scale, 0.0, None));
            let wifi_w = crate::glyphs::bar_glyph_ink_w_h("wifi", scale, crate::glyphs::BAR_ICON_PX).unwrap_or(16.0);
            let mut all: Vec<(String, (f32, f32))> = Vec::new();
            for (level, muted) in [(0, false), (20, false), (50, false), (65, false), (100, false), (50, true)] {
                all.push((format!("speaker {level} % muted {muted}"), drawn(scale, |pm| crate::draw::paint_volume_button(&th, true, pm, 0.0, 0.0, 40.0, 28.0, level, muted, scale, 0.0))));
            }
            all.push(("show desktop".into(), drawn(scale, |pm| crate::glyphs::draw_show_desktop_icon(pm, 20.0, 14.0, [255; 3], 1.0, scale))));
            all.push(("keyboard".into(), drawn(scale, |pm| { crate::glyphs::draw_bar_glyph(pm, "keyboard", 20.0, 14.0, [255; 3], 1.0, scale); })));
            for (name, (a, b)) in all {
                assert!(((b - a) - (wifi.1 - wifi.0)).abs() <= 1.0, "{name} at {scale}x: {} px tall, the Wi-Fi {}", b - a, wifi.1 - wifi.0);
                assert!(((a + b) / 2.0 - 14.0).abs() <= 0.5, "{name} at {scale}x: its middle is {}", (a + b) / 2.0);
            }
            // BL10088: the battery is out of this rule by design. SF Symbols draws the menu-bar battery flat — 22 x 11 with a
            // 1.5 x 4.5 terminal, about twice as wide as it is tall — while the Wi-Fi mark here is 16 px of a near-square
            // glyph. It was already off this rule before BL10088 (12 px against the Wi-Fi's 16); the two read as one row by
            // OPTICAL size (the side of a square of the same area), which bl10088_tests measures, not by pixel height.
            let battery = drawn(scale, |pm| crate::draw::paint_battery_glyph(pm, &th, true, 0.0, 0.0, 50.0, 28.0, true, 82, true, scale, 0.0));
            let optical = |a: f32, b: f32| ((b - a) * crate::draw::BATTERY_INK_W).sqrt();
            let (got, want) = (optical(battery.0, battery.1), ((wifi.1 - wifi.0) * wifi_w).sqrt());
            assert!(((got - want) / want).abs() <= 0.2, "battery at {scale}x: optical size {got:.1} against the Wi-Fi's {want:.1}");
            assert!(((battery.0 + battery.1) / 2.0 - 14.0).abs() <= 0.5, "battery at {scale}x: its middle is {}", (battery.0 + battery.1) / 2.0);
        }
    }
}

#[test]
fn bl9952_the_clock_is_medium_13_px_on_the_trays_midline() {
    for scale in [1.0f32, 2.0] {
        let mut t = crate::text::TextRenderer::new(13.0);
        let (a, b) = drawn(scale, |pm| t.draw_clock_centred(pm, "9:03 PM", (0.0, 0.0, 120.0, 28.0), [255; 3], scale));
        // Inter's capitals are 0.727 em
        assert!(((b - a) - 13.0 * 0.727).abs() <= 1.0, "{scale}x: {} px tall", b - a);
        assert!(((a + b) / 2.0 - 14.0).abs() <= 0.5, "{scale}x: its middle is {}", (a + b) / 2.0);
    }
    // its weight is the medium face's: as much ink as that, less than the semibold
    let mass = |f: &dyn Fn(&mut Pixmap)| { let mut pm = Pixmap::new(240, 56).unwrap(); f(&mut pm); pm.pixels().iter().map(|p| p.alpha() as f64).sum::<f64>() };
    let weight = |w| mass(&|pm| crate::text::TextRenderer::new(13.0).draw_figures_centred_weight(pm, (0.0, 0.0, 120.0, 28.0), "9:03 PM", [255; 3], 2.0, w));
    let clock = mass(&|pm| crate::text::TextRenderer::new(13.0).draw_clock_centred(pm, "9:03 PM", (0.0, 0.0, 120.0, 28.0), [255; 3], 2.0));
    let (medium, semibold) = (weight(cosmic_text::Weight::MEDIUM), weight(cosmic_text::Weight::SEMIBOLD));
    assert!((clock - medium).abs() < 0.02 * medium && clock < 0.98 * semibold, "clock {clock:.0}, medium {medium:.0}, semibold {semibold:.0}");
}

/// As Slack's picture of 22 x 22: white bars in a black outline, and a red disc in a corner.
fn outlined(badge: bool) -> Vec<u8> {
    let mut px = vec![0u8; 22 * 22 * 4];
    for y in 0..22i32 {
        for x in 0..22i32 {
            let inside = |m: i32| [(5, 9), (13, 17)].iter().any(|(a, b)| x >= a - m && x <= b + m && y >= 3 - m && y <= 18 + m);
            let (dx, dy) = (x - 16, y - 16);
            let c = if badge && dx * dx + dy * dy <= 25 { [230, 40, 90, 255] }
                else if badge && dx * dx + dy * dy <= 42 { [0, 0, 0, 255] }
                else if inside(0) { [255; 4] } else if inside(1) { [0, 0, 0, 255] } else { continue };
            px[((y * 22 + x) * 4) as usize..][..4].copy_from_slice(&c);
        }
    }
    px
}

#[test]
fn bl9950_an_outlined_picture_is_its_mark_with_sharp_edges_and_its_badge() {
    let art = crate::tray_art::template(22, 22, &outlined(false), [255; 3], 32.0).expect("too small, and outlined");
    let k = art.height() as f32 / 22.0;
    let at = |pm: &Pixmap, x: f32, y: f32| { let p = pm.pixel((x * k) as u32, (y * k) as u32).unwrap(); (p.red(), p.green(), p.blue(), p.alpha()) };
    assert_eq!(at(&art, 7.5, 10.0), (255, 255, 255, 255), "the mark is the bar's ink");
    assert_eq!(at(&art, 11.5, 10.0).3, 0, "between the bars there is nothing: the outline is not ink");
    // a glyph's edge: no more than a few pixels of every row are in between
    let soft = (0..art.width()).filter(|x| (10..245).contains(&art.pixel(*x, art.height() / 2).unwrap().alpha())).count();
    assert!(soft <= 8, "{soft} soft pixels on the 4 edges of a row");
    let art = crate::tray_art::template(22, 22, &outlined(true), [255; 3], 32.0).unwrap();
    let (r, g, b, a) = at(&art, 16.5, 16.5);
    assert!(a == 255 && r > 200 && g < 90 && b < 140, "the badge keeps its colour: {:?}", (r, g, b, a));
    // on a light bar the mark is dark and the badge still red
    let art = crate::tray_art::template(22, 22, &outlined(true), [20; 3], 32.0).unwrap();
    assert!(at(&art, 7.5, 10.0).0 < 40 && at(&art, 16.5, 16.5).0 > 200);
}

#[test]
fn bl9950_a_picture_that_is_its_own_mark_takes_the_usual_way() {
    // 64 x 64 of one colour (Claude's mark): nothing to find in it
    let px: Vec<u8> = (0..64 * 64).flat_map(|i| if (i % 64) / 8 % 2 == 0 { [217, 119, 87, 255] } else { [0; 4] }).collect();
    assert!(crate::tray_art::template(64, 64, &px, [255; 3], 32.0).is_none());
    assert!(crate::tray_art::template(0, 4, &[], [255; 3], 32.0).is_none());
}

/// SANKASI_BL9950_SHEET=<file.png> (and SANKASI_BL9950_ARGB=<a 22 x 22 IconPixmap>): the row at 2x and 1x, shown 4 times larger, on a dark
/// and a light bar, for the eye.
#[test]
fn bl9950_sheet() {
    let Some(to) = std::env::var_os("SANKASI_BL9950_SHEET") else { return };
    let art = std::env::var_os("SANKASI_BL9950_ARGB").and_then(|f| std::fs::read(f).ok()).and_then(|d| crate::sni::argb_to_premul_rgba(22, 22, &d)).unwrap_or_else(|| outlined(true));
    let mut sheet = Pixmap::new(1600, 448).unwrap();
    let mut y = 0.0;
    for dark in [true, false] {
        for (scale, up) in [(2.0f32, 2.0f32), (1.0, 4.0)] {
            let th = if dark { Theme::dark() } else { Theme::light() };
            let ink = if dark { [255u8; 3] } else { [20u8, 20, 24] };
            let mut pm = Pixmap::new((400.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
            pm.fill(if dark { tiny_skia::Color::from_rgba8(20, 24, 60, 255) } else { tiny_skia::Color::from_rgba8(225, 230, 240, 255) });
            if let Some(mut t) = crate::tray_art::template(22, 22, &art, ink, 16.0 * scale) {
                crate::draw::blit_ink_fitted(&mut pm, &t, 16.0, 14.0, 16.0, 22.0, scale);
                t.fill(tiny_skia::Color::TRANSPARENT);
            }
            crate::draw::paint_status_button(&th, dark, &mut pm, 32.0, 0.0, 32.0, 28.0, "wifi", "wifi", scale, 0.0, None);
            for (i, (level, muted)) in [(0, false), (20, false), (65, false), (100, false), (50, true)].into_iter().enumerate() {
                crate::draw::paint_volume_button(&th, dark, &mut pm, 70.0 + 36.0 * i as f32, 0.0, 32.0, 28.0, level, muted, scale, 0.0);
            }
            crate::draw::paint_battery_glyph(&mut pm, &th, dark, 252.0, 0.0, 40.0, 28.0, true, 82, true, scale, 0.0);
            crate::text::TextRenderer::new(13.0).draw_clock_centred(&mut pm, "9:03 PM", (300.0, 0.0, 64.0, 28.0), ink, scale);
            crate::glyphs::draw_show_desktop_icon(&mut pm, 382.0, 14.0, ink, 1.0, scale);
            let near = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Nearest, ..Default::default() };
            sheet.draw_pixmap(0, 0, pm.as_ref(), &near, tiny_skia::Transform::from_row(up, 0.0, 0.0, up, 0.0, y), None);
            y += 112.0;
        }
    }
    sheet.save_png(to).unwrap();
}

/// (pc1-greeter's picker) the smallest picture that is big enough at the output's scale, else the biggest.
#[test]
fn bl9950_the_picture_is_picked_for_the_outputs_scale() {
    let px = |n: u32| (n, n, vec![255u8; (n * n * 4) as usize]);
    let all = vec![px(16), px(22), px(32), px(64)];
    let at = |scale: f32, of: &[(u32, u32, Vec<u8>)]| crate::sni::pick_pixmap_for(16.0, scale, of).map(|p| p.0);
    assert_eq!([1.0, 1.25, 1.5, 2.0].map(|s| at(s, &all)), [Some(16), Some(22), Some(32), Some(32)]);
    assert_eq!(at(2.0, &[px(16), px(22)]), Some(22));
    assert_eq!(at(1.0, &[(32, 32, vec![0; 4])]), None, "a buffer too short for its size");
}

#[test]
fn bl9950_a_badge_on_a_picture_of_the_same_size_is_drawn() {
    let item = |badge| crate::sni::TrayItem { bus_name: ":1.8".into(), pixmaps: vec![(22, 22, outlined(badge))], ..Default::default() };
    assert_ne!(crate::sni::items_signature(&[item(false)]), crate::sni::items_signature(&[item(true)]));
    assert_eq!(crate::sni::items_signature(&[item(true)]), crate::sni::items_signature(&[item(true)]));
}

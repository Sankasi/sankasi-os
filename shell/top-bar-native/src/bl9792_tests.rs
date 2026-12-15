//! BL9792 (owner/tray-icon-sizes): the owner's 9:20 capture showed tray glyphs at
//! mixed sizes — system glyphs at 24 px optical against 18 px StatusNotifier pixmaps.
//! Every tray item now draws into the same 18 px optical box (BAR_ICON_PX), SNI
//! pixmaps fit 18 px with aspect kept, the battery body is 18 px tall, the privacy
//! marks and the avatar disc join the same box, and the island keeps equal 28 px
//! slots with 8 px gaps (BL9772). These tests measure the shipped painters' ink.
use sankasi_ui::theme::Theme;

/// Tight ink bounding box (alpha > 0) of a pixmap, in logical px at `scale`.
fn ink_box(pm: &tiny_skia::Pixmap, scale: f32) -> (f32, f32, f32, f32) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let (mut x0, mut y0, mut x1, mut y1) = (w as f32, h as f32, 0.0_f32, 0.0_f32);
    for y in 0..h {
        for x in 0..w {
            if pm.data()[(y * w + x) * 4 + 3] > 0 {
                x0 = x0.min(x as f32);
                y0 = y0.min(y as f32);
                x1 = x1.max(x as f32 + 1.0);
                y1 = y1.max(y as f32 + 1.0);
            }
        }
    }
    (x0 / scale, y0 / scale, x1 / scale, y1 / scale)
}

#[test]
fn bl9792_every_tray_glyph_is_18_px_tall() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        for scale in [1.0_f32, 2.0] {
            let side = (40.0 * scale) as u32;
            let mut case = |name: &str, pm: &tiny_skia::Pixmap| {
                let (_, y0, _, y1) = ink_box(pm, scale);
                let h = y1 - y0;
                assert!((17.0..=19.0).contains(&h), "{name} at {scale}x: ink height {h} must be 18 +/- 1");
            };
            for icon in ["sliders", "wifi"] {
                let mut pm = tiny_skia::Pixmap::new(side, side).unwrap();
                crate::draw::paint_status_button(&theme, true, &mut pm, 0.0, 0.0, 28.0, 28.0, icon, icon, scale, 0.0, None);
                case(icon, &pm);
            }
            let mut pm = tiny_skia::Pixmap::new(side, side).unwrap();
            crate::draw::paint_bell_button(&theme, true, &mut pm, 0.0, 0.0, 28.0, 28.0, "bell", 0, scale, 0.0, false);
            case("bell", &pm);
            let mut pm = tiny_skia::Pixmap::new(side, side).unwrap();
            crate::draw::paint_network_button(&theme, true, &mut pm, 0.0, 0.0, 28.0, 28.0, "wifi", "wifi", None, scale, 0.0, false);
            case("network", &pm);
            let mut pm = tiny_skia::Pixmap::new(side, side).unwrap();
            crate::draw::paint_volume_button(&theme, true, &mut pm, 0.0, 0.0, 28.0, 28.0, 75, false, scale, 0.0);
            case("volume", &pm);
            let mut pm = tiny_skia::Pixmap::new(side, side).unwrap();
            crate::draw::paint_battery_glyph(&mut pm, &theme, true, 0.0, 0.0, 28.0, 28.0, true, 82, true, scale, 0.0);
            case("battery", &pm);
            let mut pm = tiny_skia::Pixmap::new(side, side).unwrap();
            crate::draw::paint_privacy_glyph(&mut pm, dark, crate::privacy::Kind::Mic, 0.0, 0.0, 28.0, 28.0, scale);
            case("privacy-mic", &pm);
            let mut pm = tiny_skia::Pixmap::new(side, side).unwrap();
            crate::glyphs::draw_show_desktop_icon(&mut pm, 20.0, 20.0, [255, 255, 255], 1.0, scale);
            case("show-desktop", &pm);
        }
    }
}

/// SNI pixmaps fit the same 18 px box with their aspect kept, never cropped.
#[test]
fn bl9792_sni_pixmaps_fit_18_with_aspect() {
    let rgba = vec![255u8; 32 * 24 * 4];
    let fit = crate::draw::scaled_tray_pixmap(32, 24, &rgba, 18).expect("fit");
    assert_eq!((fit.width(), fit.height()), (18, 18));
    // the 4:3 source letterboxes inside the square: top/bottom rows transparent
    let clear = |y: u32| (0..18).all(|x| fit.data()[(y as usize * 18 + x as usize) * 4 + 3] == 0);
    assert!(clear(0) && clear(17), "aspect kept: letterbox rows stay clear");
    let mid = (9 * 18 + 9) * 4;
    assert!(fit.data()[mid + 3] > 0, "the icon itself is drawn");
}

/// The island slots stay equal (28 px) with 8 px gaps while the glyphs unify.
#[test]
fn bl9792_island_slots_stay_equal_28_with_8_gaps() {
    let mut l = crate::bar::BarLayout::new();
    let app_row: Vec<crate::bar::Element> = (0..3)
        .map(|i| crate::bar::Element::TrayIcon { bus_name: format!(":1.{i}"), icon_name: "box".into(), title: format!("T{i}") })
        .collect();
    l.compute_with_power_and_mode_ac(1920.0, 28.0, &app_row, "Files", &|t: &str| t.len() as f32 * 7.0, &|t: &str| t.len() as f32 * 7.0, 0, "", &[], crate::bar::ClockFormat::Twelve, (true, false, 82), crate::bar::TopBarClockMode::TimeOnly, true);
    let mut island: Vec<&(crate::bar::Element, f32, f32, f32)> = l
        .elements
        .iter()
        .filter(|(e, ..)| !matches!(e, crate::bar::Element::AppGrid | crate::bar::Element::MenuBarTitles { .. } | crate::bar::Element::AppIcon { .. } | crate::bar::Element::AppOverflow { .. } | crate::bar::Element::CentreTitle { .. }))
        .collect();
    island.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    for (e, _, _, w) in &island {
        if !matches!(e, crate::bar::Element::DateTime(_) | crate::bar::Element::Power { .. }) {
            assert_eq!(*w, crate::bar::BAR_TRAY_W, "{e:?} in a 28 px slot");
        }
    }
    for pair in island.windows(2) {
        let gap = pair[1].1 - (pair[0].1 + pair[0].3);
        assert!((gap - 8.0).abs() < 0.01, "{:?} -> {:?}: gap {gap} != 8", pair[0].0, pair[1].0);
    }
}

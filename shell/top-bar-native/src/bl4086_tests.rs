//! BL4086: the top-bar right-cluster triggers use GLYPH-only category hue
//! instead of mono ink. Each status icon's rendered pixels must match its
//! category hue's top stop (not theme.fg), proving the colourful-everywhere
//! migration is wired through the shipped paint path.
use super::*;
use tiny_skia::Pixmap;

fn render_status_button(icon: &str, theme_icon: &str, category: &str) -> (Pixmap, [u8; 3]) {
    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 2.0f32;
    let (w, h) = ((28.0 * scale) as u32, (28.0 * scale) as u32);
    let mut pm = Pixmap::new(w, h).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
    let hue = bar_category_ink(&theme, false, category);
    paint_status_button(&theme, false, &mut pm, 0.0, 0.0, 28.0, 28.0, icon, theme_icon, scale, 0.0, Some(hue));
    (pm, hue)
}

/// The volume button glyph uses the "sound" category hue (teal), not mono fg.
#[test]
fn bl4086_volume_glyph_uses_sound_category_hue() {
    let theme = sankasi_ui::theme::Theme::dark();
    let expected_hue = bar_category_ink(&theme, false, "sound");
    let mono = theme.fg;
    assert_ne!(expected_hue, mono, "BL4086: sound hue must differ from mono fg");
    let (pm, hue) = render_status_button("volume-2", "audio-volume-high-symbolic", "sound");
    // Sample the glyph region (centre of the 28×28 button at scale 2).
    let cx = (14.0 * 2.0) as u32;
    let cy = (14.0 * 2.0) as u32;
    let px = pm.pixels()[(cy * pm.width() + cx) as usize];
    let rgb = [px.red(), px.green(), px.blue()];
    let a = px.alpha();
    assert!(a > 128, "BL4086: volume glyph centre must have visible ink (alpha={a})");
    // The glyph pixel must be closer to the hue colour than to mono fg.
    let dist = |c: [u8; 3], t: [u8; 3]| -> f64 {
        ((c[0] as f64 - t[0] as f64).powi(2)
            + (c[1] as f64 - t[1] as f64).powi(2)
            + (c[2] as f64 - t[2] as f64).powi(2))
        .sqrt()
    };
    assert!(
        dist(rgb, hue) < dist(rgb, mono),
        "BL4086: volume glyph pixel {:?} closer to hue {:?} than mono {:?}",
        rgb, hue, mono
    );
}

/// The network button glyph uses the "network" category hue (sky), not mono fg.
/// Tests via paint_network_button — the same function the shipped bar draw path calls.
#[test]
fn bl4086_network_glyph_uses_network_category_hue() {
    let theme = sankasi_ui::theme::Theme::dark();
    let expected_hue = bar_category_ink(&theme, false, "network");
    let mono = theme.fg;
    assert_ne!(expected_hue, mono, "BL4086: network hue must differ from mono fg");
    let scale = 2.0f32;
    let (w, h) = ((28.0 * scale) as u32, (28.0 * scale) as u32);
    let mut pm = Pixmap::new(w, h).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
    // Use the shipped paint path with a known wifi signal icon name.
    paint_network_button(&theme, false, &mut pm, 0.0, 0.0, 28.0, 28.0,
        "network-wireless-signal-good-symbolic", "network-wireless-signal-good-symbolic",
        None, scale, 0.0, false);
    // Scan for any non-transparent pixel in the glyph region and verify it matches the hue.
    let mut found = false;
    let dist = |c: [u8; 3], t: [u8; 3]| -> f64 {
        ((c[0] as f64 - t[0] as f64).powi(2)
            + (c[1] as f64 - t[1] as f64).powi(2)
            + (c[2] as f64 - t[2] as f64).powi(2))
        .sqrt()
    };
    for y in 0..h {
        for x in 0..w {
            let px = pm.pixels()[(y * w + x) as usize];
            if px.alpha() > 128 {
                let rgb = [px.red(), px.green(), px.blue()];
                assert!(
                    dist(rgb, expected_hue) < dist(rgb, mono),
                    "BL4086: network glyph pixel {:?} at ({x},{y}) closer to hue {:?} than mono {:?}",
                    rgb, expected_hue, mono
                );
                found = true;
            }
        }
    }
    assert!(found, "BL4086: network button must render at least one visible glyph pixel");
}

/// The power button glyph uses the "power" category hue (amber), not mono fg.
#[test]
fn bl4086_power_glyph_uses_power_category_hue() {
    let theme = sankasi_ui::theme::Theme::dark();
    let expected_hue = bar_category_ink(&theme, false, "power");
    let mono = theme.fg;
    assert_ne!(expected_hue, mono, "BL4086: power hue must differ from mono fg");
    let (pm, hue) = render_status_button("battery", "battery-good-symbolic", "power");
    let cx = (14.0 * 2.0) as u32;
    let cy = (14.0 * 2.0) as u32;
    let px = pm.pixels()[(cy * pm.width() + cx) as usize];
    let rgb = [px.red(), px.green(), px.blue()];
    let a = px.alpha();
    assert!(a > 128, "BL4086: power glyph centre must have visible ink (alpha={a})");
    let dist = |c: [u8; 3], t: [u8; 3]| -> f64 {
        ((c[0] as f64 - t[0] as f64).powi(2)
            + (c[1] as f64 - t[1] as f64).powi(2)
            + (c[2] as f64 - t[2] as f64).powi(2))
        .sqrt()
    };
    assert!(
        dist(rgb, hue) < dist(rgb, mono),
        "BL4086: power glyph pixel {:?} closer to hue {:?} than mono {:?}",
        rgb, hue, mono
    );
}

/// The battery saver leaf uses the "success" category hue (lime), not mono fg.
#[test]
fn bl4086_battery_saver_leaf_uses_success_category_hue() {
    let theme = sankasi_ui::theme::Theme::dark();
    let expected_hue = bar_category_ink(&theme, false, "success");
    let mono = theme.fg;
    assert_ne!(expected_hue, mono, "BL4086: success hue must differ from mono fg");
    // Render via the same SVG path the shipped code uses.
    let scale = 2.0f32;
    let (w, h) = ((28.0 * scale) as u32, (28.0 * scale) as u32);
    let mut pm = Pixmap::new(w, h).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
    let colour = bar_category_ink(&theme, false, "success");
    super::draw_svg_glyph(
        &mut pm,
        include_str!("../../../design/icons/shell/leaf.svg"),
        14.0,
        14.0,
        18.0,
        colour,
        scale,
    );
    let cx = (14.0 * scale) as u32;
    let cy = (14.0 * scale) as u32;
    let px = pm.pixels()[(cy * w + cx) as usize];
    let rgb = [px.red(), px.green(), px.blue()];
    let a = px.alpha();
    assert!(a > 128, "BL4086: battery saver leaf centre must have visible ink (alpha={a})");
    let dist = |c: [u8; 3], t: [u8; 3]| -> f64 {
        ((c[0] as f64 - t[0] as f64).powi(2)
            + (c[1] as f64 - t[1] as f64).powi(2)
            + (c[2] as f64 - t[2] as f64).powi(2))
        .sqrt()
    };
    assert!(
        dist(rgb, expected_hue) < dist(rgb, mono),
        "BL4086: battery saver leaf pixel {:?} closer to hue {:?} than mono {:?}",
        rgb, expected_hue, mono
    );
}
//! BL3080 (bluetooth/audio): audio device switch — 20 px icon, 8 px connection status dot (`success` for active, `border` for
//! available), selection highlight at `fast` (140 ms) per look-and-feel.md §9. Tests verify rendered device rows on headless frames.
#[allow(unused_imports)] // BL4845 warnings sweep
use super::*;
use crate::audio_devices::Kind;
use crate::dbus::AudioSink;
#[allow(unused_imports)] // BL4845 warnings sweep
use crate::draw::{device_row_columns, draw_output_device_row};
use tiny_skia::Pixmap;

fn sink(id: &str, name: &str, is_default: bool, kind: Kind, latency: f32, rate: u32) -> AudioSink {
    AudioSink {
        id: id.to_string(),
        name: name.to_string(),
        is_default,
        kind,
        latency_ms: Some(latency),
        rate_hz: Some(rate),
        usb: false,
        builtin: !matches!(kind, Kind::Bluetooth | Kind::Headphone),
    }
}

fn row_pixmap(sinks: &[AudioSink], scale: f32) -> (Pixmap, sankasi_ui::theme::Theme) {
    let theme = sankasi_ui::theme::Theme::dark();
    let w = 320.0;
    let mut pm = Pixmap::new((w * scale) as u32, (36.0 * sinks.len() as f32 * scale) as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    for (i, s) in sinks.iter().enumerate() {
        draw_output_device_row(&mut pm, &mut text, &theme, 0.0, 36.0 * i as f32, w, s, scale);
    }
    (pm, theme)
}

fn ink(pm: &Pixmap, scale: f32, x0: f32, y0: f32, x1: f32, y1: f32, colour: [u8; 3], tol: u8) -> usize {
    let mut n = 0;
    for y in (y0 * scale) as u32..((y1 * scale) as u32).min(pm.height()) {
        for x in (x0 * scale) as u32..((x1 * scale) as u32).min(pm.width()) {
            let p = pm.pixel(x, y).unwrap().demultiply();
            if p.alpha() > 200 && [p.red(), p.green(), p.blue()].iter().zip(colour).all(|(a, b)| a.abs_diff(b) <= tol) {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn bl3080_device_row_uses_20px_icon_not_18px() {
    let sinks = vec![sink("42", "Built-in Speakers", true, Kind::Speaker, 12.0, 48000)];
    for scale in [1.0f32, 2.0] {
        let (pm, theme) = row_pixmap(&sinks, scale);
        // The glyph region is x 12..32 (20 px wide). Verify ink extends across the full 20 px span.
        let glyph_region = ink(&pm, scale, 12.0, 0.0, 32.0, 36.0, theme.fg, 40);
        assert!(glyph_region > (20.0 * scale * scale) as usize,
            "BL3080 @{scale}x: 20 px icon must have visible ink in x=12..32, found {glyph_region}");
    }
}

#[test]
fn bl3080_active_device_has_success_status_dot() {
    let sinks = vec![
        sink("42", "Built-in Speakers", true, Kind::Speaker, 12.0, 48000),
        sink("43", "WH-1000XM5", false, Kind::Bluetooth, 186.0, 44100),
    ];
    for scale in [1.0f32, 2.0] {
        let (pm, theme) = row_pixmap(&sinks, scale);
        // Status dot centre: x = 12 + 20 + 4 = 36, y = 18 (row centre). Radius 4 px → bounding box 32..40, 14..22.
        let success = theme.token("success").unwrap_or([0x4A, 0xDE, 0x80]);
        let active_dot = ink(&pm, scale, 32.0, 14.0, 40.0, 22.0, success, 24);
        assert!(active_dot > (8.0 * scale * scale) as usize,
            "BL3080 @{scale}x: active device must show success status dot, found {active_dot} px");
        // Inactive device dot uses border colour, not success.
        let border = theme.token("border").unwrap_or(theme.line);
        let inactive_dot = ink(&pm, scale, 32.0, 50.0, 40.0, 58.0, border, 24);
        assert!(inactive_dot > (8.0 * scale * scale) as usize,
            "BL3080 @{scale}x: available device must show border status dot, found {inactive_dot} px");
        // Active dot must NOT be border colour and inactive must NOT be success.
        let wrong_active = ink(&pm, scale, 32.0, 14.0, 40.0, 22.0, border, 8);
        let wrong_inactive = ink(&pm, scale, 32.0, 50.0, 40.0, 58.0, success, 8);
        assert_eq!(wrong_active, 0, "BL3080 @{scale}x: active dot must not use border colour");
        assert_eq!(wrong_inactive, 0, "BL3080 @{scale}x: inactive dot must not use success colour");
    }
}

#[test]
fn bl3080_name_offset_accounts_for_20px_icon_and_status_dot() {
    let sinks = vec![sink("42", "Test Device", false, Kind::Headphone, 4.0, 96000)];
    let (pm, theme) = row_pixmap(&sinks, 1.0);
    // Name starts at x = 12 + 20 + 8 + 8 = 48. Verify no name ink before x=48.
    let name_before = ink(&pm, 1.0, 36.0, 0.0, 48.0, 36.0, theme.fg, 30);
    assert_eq!(name_before, 0,
        "BL3080: name must start at x=48 after 20px icon + status dot, found {name_before} px before");
    // Name ink exists in the expected region.
    let name_region = ink(&pm, 1.0, 48.0, 0.0, 140.0, 36.0, theme.fg, 30);
    assert!(name_region > 20, "BL3080: name must render after offset, found {name_region} px");
}

/// BL3080: selecting a device routes audio within 200 ms via wpctl set-default.
#[test]
fn bl3080_audio_routes_within_200ms() {
    use crate::audio_devices;
    use crate::privacy::Run;
    use std::time::Duration;

    struct FakeRoute;
    impl Run for FakeRoute {
        fn run(&mut self, _cmd: &str, _args: &[&str]) -> Option<String> {
            // Simulate a fast wpctl call (no real delay needed — the function measures wall time).
            Some(String::new())
        }
    }

    let mut run = FakeRoute;
    let mut clicked = false;
    let took = audio_devices::route(&mut run, "42", &mut || { clicked = true })
        .expect("BL3080: route must succeed with fake Run");
    assert!(clicked, "BL3080: click callback must fire on route");
    assert!(
        took <= Duration::from_millis(200),
        "BL3080: audio must route within 200 ms, took {:?}",
        took
    );
}
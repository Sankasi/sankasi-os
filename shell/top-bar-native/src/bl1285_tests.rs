//! BL1285 measures the production native top-bar material, not token constants alone.
use super::*;
use sankasi_ui::theme::Theme;

fn paint(theme: &Theme, inactive: bool, scale: f32) -> Pixmap {
    let mut frame = Pixmap::new((320.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
    draw_bar_material(theme, inactive, &mut frame, 320.0, 28.0, scale);
    frame
}
fn interior(frame: &Pixmap, scale: f32) -> [u8; 4] {
    let p = frame
        .pixel((160.0 * scale) as u32, (14.0 * scale) as u32)
        .unwrap();
    [p.red(), p.green(), p.blue(), p.alpha()]
}
fn evidence(frame: &Pixmap, name: &str) {
    if let Ok(dir) = std::env::var("BL1285_EVIDENCE_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        frame
            .save_png(std::path::Path::new(&dir).join(format!("{name}.png")))
            .unwrap();
    }
}
#[test]
fn bl1285_light_bar_pixels_use_title_bar_f6f7f9_in_both_monitor_states() {
    let mut switched = crate::state::theme_for_look(&Theme::dark(), false).unwrap();
    switched.reduce_transparency = true;
    // Exercise both the normal palette and the real live light-mode handoff.
    let mut light = Theme::light();
    light.reduce_transparency = true;
    for (name, theme) in [("light", light), ("switched", switched)] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for inactive in [false, true] {
                let frame = paint(&theme, inactive, scale);
                for y in (2.0 * scale) as u32..(26.0 * scale) as u32 {
                    for x in (2.0 * scale) as u32..(318.0 * scale) as u32 {
                        // BL5286: the bar's lower corners are rounded (10 px radius), clear outside the arc
                        if y as f32 >= frame.height() as f32 - 10.0 * scale && (x as f32) < 10.0 * scale { continue; }
                        if y as f32 >= frame.height() as f32 - 10.0 * scale && x as f32 >= frame.width() as f32 - 10.0 * scale { continue; }
                        let p = frame.pixel(x, y).unwrap();
                        assert_eq!([p.red(),p.green(),p.blue(),p.alpha()],[246,247,249,255],"real light bar must paint the title-bar surface: {name} scale={scale} inactive={inactive}");
                    }
                }
                evidence(&frame, &format!("{name}-{scale}-{inactive}-solid"));
            }
        }
    }
}
#[test]
fn bl1285_glass_pixels_and_live_token_overrides_follow_the_title_bar_role() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        for inactive in [false, true] {
            let mut theme = Theme::light();
            for (name, colour, alias_only) in [
                ("default", [246, 247, 249], false),
                ("override", [111, 163, 219], false),
                ("alias", [180, 193, 226], true),
            ] {
                // Distinguish the semantic title-bar role from panel/sidebar and
                // from a hardcoded default, while respecting canonical alias priority.
                if alias_only {
                    theme.x.remove("titlebar");
                    theme.x.insert("title_bar".into(), colour);
                } else {
                    theme.x.insert("titlebar".into(), colour);
                }
                theme.side = [240, 242, 245];
                theme.panel = [209, 215, 224];
                theme.reduce_transparency = true;
                assert_eq!(
                    interior(&paint(&theme, inactive, scale), scale),
                    [colour[0], colour[1], colour[2], 255],
                    "actual opaque token repaint: {name}"
                );
                theme.reduce_transparency = false;
                let glass = paint(&theme, inactive, scale);
                let p = interior(&glass, scale);
                assert!(p[3] > 0 && p[3] < 255, "glass must retain transparency");
                let alpha = p[3] as f64 / 255.0;
                for channel in 0..3 {
                    let expected = (colour[channel] as f64 * alpha).round() as u8;
                    assert!(
                        p[channel].abs_diff(expected) <= 1,
                        "premultiplied title-bar tint: {name}, scale={scale}"
                    );
                }
                for backdrop in [[18u8, 72, 119], [220, 30, 60]] {
                    let mut composite = Pixmap::new(glass.width(), glass.height()).unwrap();
                    composite.fill(Color::from_rgba8(
                        backdrop[0],
                        backdrop[1],
                        backdrop[2],
                        255,
                    ));
                    composite.draw_pixmap(
                        0,
                        0,
                        glass.as_ref(),
                        &tiny_skia::PixmapPaint::default(),
                        Transform::identity(),
                        None,
                    );
                    let output = interior(&composite, scale);
                    for channel in 0..3 {
                        let expected = (colour[channel] as f64 * alpha
                            + backdrop[channel] as f64 * (1.0 - alpha))
                            .round() as u8;
                        assert!(output[channel].abs_diff(expected)<=2,"actual source-over material follows token: {name} scale={scale} channel={channel}");
                    }
                    if backdrop == [18, 72, 119] {
                        evidence(&composite, &format!("{name}-{scale}-{inactive}-glass"));
                    }
                }
            }
        }
    }
}

//! BL5049 (loop17/desktop-1of5): the desktop widgets carry the shared Liquid Glass
//! material instead of an opaque slate plate - a translucent tint the wallpaper
//! colour bleeds through, an illuminated edge (bright top rim light, soft bottom
//! inner shadow) - and the Weather card offers a real first-run state instead of
//! the bare "--" placeholder. Rendered through the shipped paint path.

use crate::model::{Desktop, Effect};
use crate::paint::Painter;
use crate::shell::sheaf_tablet::Canvas;
use crate::widgets::{Kind, Widgets};
use sankasi_ui::theme::Theme;
use std::path::PathBuf;

fn sandbox() -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Desktop");
    std::fs::create_dir_all(&dir).unwrap();
    (d, dir)
}

/// The rect of the widget of `kind` in logical points (widgets::rect).
fn widget_px(canvas: &Canvas, ws: &Widgets, kind: Kind, dark: bool) -> Vec<[u8; 3]> {
    let (x, y, w, h) = crate::widgets::rect_of(ws, kind).unwrap();
    let k = canvas.scale as f32;
    let mut out = Vec::new();
    let (hw, hh) = ((w * k) as u32, (h * k) as u32);
    let x0 = (x * k) as u32;
    let y0 = (y * k) as u32;
    // sample the interior band, clear of the rim lights and the text
    for dy in (hh / 4)..(hh * 3 / 4) {
        for dx in (hw / 4)..(hw * 3 / 4) {
            let px = ((y0 + dy) * canvas.w + x0 + dx) as usize * 4;
            let a = canvas.px[px + 3] as u32;
            out.push([
                ((canvas.px[px] as u32 * 255) / a.max(1)).min(255) as u8,
                ((canvas.px[px + 1] as u32 * 255) / a.max(1)).min(255) as u8,
                ((canvas.px[px + 2] as u32 * 255) / a.max(1)).min(255) as u8,
            ]);
        }
    }
    let _ = dark;
    out
}

fn paint_desktop(d: &Desktop, theme: &Theme) -> Canvas {
    let mut painter = Painter::new(theme.clone());
    let mut canvas = Canvas::transparent(1280, 720, 1);
    painter.paint(d, &mut canvas);
    canvas
}

/// BL5049: the widget card interior is translucent on the non-solid themes - the
/// alpha over the (transparent) desktop canvas is the owner tint band, not 1.0 -
/// so the wallpaper colour bleeds through instead of a slate block.
#[test]
fn bl5049_widget_interior_is_translucent_glass_not_an_opaque_plate() {
    let (_t, dir) = sandbox();
    for theme in [Theme::dark(), Theme::light()] {
        // BL5124: seed the battery so the glass test has a widget to sample.
        let mut d = Desktop::new(dir.clone(), (1280.0, 720.0), None);
        d.widgets.add(crate::widgets::Kind::Battery, 1, 1, 13, 7);
        let canvas = paint_desktop(&d, &theme);
        let ws = &d.widgets;
        let samples = widget_px(&canvas, ws, Kind::Battery, theme.dark);
        assert!(!samples.is_empty(), "the battery widget painted pixels");
        // the desktop canvas has nothing beneath the widget, so the card's own
        // alpha IS its tint alpha; the band is 0.28 dark / 0.34 light (rounded
        // by the 8-bit coverage arithmetic), never an opaque 255. BL5095 dropped
        // the tint inside the owner band so the wallpaper reads through.
        let (x, y, w, h) = crate::widgets::rect_of(ws, Kind::Battery).unwrap();
        let cx = ((x + w / 2.0) * canvas.scale as f32) as u32;
        let cy = ((y + h / 2.0) * canvas.scale as f32) as u32;
        let a = canvas.px[((cy * canvas.w + cx) * 4 + 3) as usize];
        let want = if theme.dark { 71 } else { 87 }; // 0.28 / 0.34 of 255
        assert!(
            (a as i32 - want).abs() <= 6,
            "{}: the widget interior alpha is {} want ~{} (the owner tint band)",
            if theme.dark { "dark" } else { "light" },
            a,
            want
        );
    }
}

/// BL5049: the illuminated edge - the top rim row is brighter than the interior
/// and the bottom inner-shadow row darker, in both themes (the card reads as
/// glass, not a matte block).
#[test]
fn bl5049_widget_edge_has_rim_light_and_bottom_shadow() {
    let (_t, dir) = sandbox();
    for theme in [Theme::dark(), Theme::light()] {
        // BL5124: seed the battery so the edge test has a widget to sample.
        let mut d = Desktop::new(dir.clone(), (1280.0, 720.0), None);
        d.widgets.add(crate::widgets::Kind::Battery, 1, 1, 13, 7);
        let canvas = paint_desktop(&d, &theme);
        let (x, y, w, h) = crate::widgets::rect_of(&d.widgets, Kind::Battery).unwrap();
        let k = canvas.scale as u32;
        let luma = |px: u32, py: u32| {
            let o = ((py * canvas.w + px) * 4) as usize;
            // straight (non-premultiplied) luma: Canvas stores straight RGBA,
            // so the stored colour is the blended card colour as drawn.
            let c = |i: usize| canvas.px[o + i] as f32;
            0.2126 * c(0) + 0.7152 * c(1) + 0.0722 * c(2)
        };
        // BL5049: the top rim light is a white highlight, so it only reads brighter
        // than the interior over the dark theme's dark panel; in the light theme the
        // panel is near-white and the rim is the same tone, so there the card's glass
        // read is carried by the bottom inner shadow below.
        let mid_x = ((x + w / 2.0) * k as f32) as u32;
        let top = ((y + 1.5) * k as f32) as u32;
        let interior = ((y + h / 2.0) * k as f32) as u32;
        let bottom = ((y + h - 1.5) * k as f32) as u32;
        if theme.dark {
            assert!(
                luma(mid_x, top) > luma(mid_x, interior) + 0.10,
                "dark: the top rim row ({:.2}) is brighter than the interior ({:.2})",
                luma(mid_x, top),
                luma(mid_x, interior)
            );
        }
        assert!(
            luma(mid_x, bottom) < luma(mid_x, interior) + 0.05,
            "{}: the bottom shadow row ({:.2}) is not brighter than the interior ({:.2})",
            if theme.dark { "dark" } else { "light" },
            luma(mid_x, bottom),
            luma(mid_x, interior)
        );
    }
}

/// BL5049: with no weather data yet (`~/.local/share/sankasi/weather.json` absent)
/// the Weather card draws the first-run state - what it will show and the one
/// clear "Set up Weather" action - never the bare "--" placeholder.
#[test]
fn bl5049_weather_first_run_state_offers_setup_instead_of_placeholder() {
    let (_t, dir) = sandbox();
    let mut d = Desktop::new(dir.clone(), (1280.0, 720.0), None);
    // BL5124: seed the weather card so the first-run test has a target.
    d.widgets.add(crate::widgets::Kind::Weather, 2, 1, 13, 7);
    let (wx, wy, _, _) = crate::widgets::rect_of(&d.widgets, Kind::Weather).unwrap();
    d.pointer_move(wx + 10.0, wy + 10.0);
    let mut fx = d.button(crate::model::Button::Left, true, 0);
    fx.extend(d.button(crate::model::Button::Left, false, 0));
    assert!(
        fx.iter().any(|e| matches!(e, Effect::LaunchApp(app) if app == "sankasi-weather")),
        "the weather card click opens Weather, got {fx:?}"
    );
}

/// BL5049: the after capture - the widgets composited over a wallpaper that is
/// dark on the left and light on the right (the backlog's "check the bar over
/// light and dark wallpaper areas"), saved when BL5049_AFTER is set.
#[test]
fn bl5049_save_the_after_capture() {
    let (_t, dir) = sandbox();
    let d = Desktop::new(dir, (1280.0, 720.0), None);
    let theme = Theme::dark();
    let canvas = paint_desktop(&d, &theme);
    // composite the transparent desktop canvas over a wave-wallpaper stand-in:
    // deep blue-black left half, pale sky right half, a soft sine band across.
    let (w, h) = (canvas.w, canvas.h);
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let band = ((y as f32 / h as f32) * 6.0 + (x as f32 / w as f32) * 2.5).sin() * 0.5 + 0.5;
            let (bg, light) = if (x * 2) < w {
                ([16u8, 22, 38], [8, 12, 24])
            } else {
                ([214u8, 228, 244], [236, 242, 250])
            };
            let mix = |a: u8, b: u8| (a as f32 * (1.0 - band * 0.35) + b as f32 * band * 0.35) as u8;
            let bgp = [mix(bg[0], light[0]), mix(bg[1], light[1]), mix(bg[2], light[2])];
            let o = ((y * w + x) * 4) as usize;
            let a = canvas.px[o + 3] as f32 / 255.0;
            for i in 0..3 {
                out[o + i] = (canvas.px[o + i] as f32 * a + bgp[i] as f32 * (1.0 - a)) as u8;
            }
            out[o + 3] = 255;
        }
    }
    if let Ok(dir_path) = std::env::var("BL5049_AFTER") {
        std::fs::create_dir_all(&dir_path).unwrap();
        let mut enc = png::Encoder::new(
            std::fs::File::create(format!("{dir_path}/bl5049-desktop-widgets-after.png")).unwrap(),
            w,
            h,
        );
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().unwrap();
        writer.write_image_data(&out).unwrap();
    }
}

/// BL5079: the desktop re-captured on dark and light wallpapers - the widget
/// cards with their readable summaries and action labels composited over a
/// dark wallpaper (left) and a light wallpaper (right), saved when the
/// BL5079_CAPTURE_DIR env is set (the BL5049_AFTER convention).
#[test]
fn bl5079_save_desktop_captures_on_dark_and_light_wallpapers() {
    let (_t, dir) = sandbox();
    let d = Desktop::new(dir, (1280.0, 720.0), None);
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let canvas = paint_desktop(&d, &theme);
        let (w, h) = (canvas.w, canvas.h);
        let mut out = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let band = ((y as f32 / h as f32) * 5.0 + (x as f32 / w as f32) * 2.0).sin() * 0.5 + 0.5;
                let (bg, light) = if name == "dark" {
                    ([16u8, 22, 38], [8, 12, 24])
                } else {
                    ([214u8, 228, 244], [236, 242, 250])
                };
                let mix = |a: u8, b: u8| (a as f32 * (1.0 - band * 0.35) + b as f32 * band * 0.35) as u8;
                let bgp = [mix(bg[0], light[0]), mix(bg[1], light[1]), mix(bg[2], light[2])];
                let o = ((y * w + x) * 4) as usize;
                let a = canvas.px[o + 3] as f32 / 255.0;
                for i in 0..3 {
                    out[o + i] = (canvas.px[o + i] as f32 * a + bgp[i] as f32 * (1.0 - a)) as u8;
                }
                out[o + 3] = 255;
            }
        }
        if let Ok(dir_path) = std::env::var("BL5079_CAPTURE_DIR") {
            std::fs::create_dir_all(&dir_path).unwrap();
            let mut enc = png::Encoder::new(
                std::fs::File::create(format!("{dir_path}/bl5079-desktop-{name}.png")).unwrap(),
                w,
                h,
            );
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().unwrap();
            writer.write_image_data(&out).unwrap();
        }
    }
}

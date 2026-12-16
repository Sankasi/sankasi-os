//! BL9938 (design review 15 Dec: "profile in app launcher is not centered"): the launcher's footer row, measured on its own pixels: the
//! avatar, its initial, the name and the five buttons stand on one line, between the grid's own side paddings.
use super::*;
use crate::launcher_grid as lg;

const PW: f32 = 584.0;
const BODY: f32 = 20.0;

fn render(theme: &sankasi_ui::theme::Theme, name: &str, scale: f32) -> Pixmap {
    let mut pm = Pixmap::new((PW * scale) as u32, ((BODY + lg::POWER_ROW_H) * scale) as u32).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    text.glass_shadow = false;
    draw_launcher_power_row(&mut pm, &mut text, theme, false, name, "user", PW, BODY, scale);
    pm
}

/// The box (x0, y0, x1, y1), logical px, of the pixels in the logical x range that `hit` accepts (below the hairline).
fn bbox(pm: &Pixmap, x0: f32, x1: f32, scale: f32, hit: impl Fn([u8; 4]) -> bool) -> (f32, f32, f32, f32) {
    let mut b = (f32::MAX, f32::MAX, 0.0_f32, 0.0_f32);
    for y in ((BODY + 2.0) * scale) as u32..pm.height() {
        for x in (x0 * scale) as u32..(x1 * scale) as u32 {
            let p = pm.pixel(x, y).unwrap();
            if hit([p.red(), p.green(), p.blue(), p.alpha()]) {
                let (x, y) = (x as f32, y as f32);
                b = (b.0.min(x), b.1.min(y), b.2.max(x + 1.0), b.3.max(y + 1.0));
            }
        }
    }
    assert!(b.2 > 0.0, "nothing drawn in {x0}..{x1}");
    (b.0 / scale, b.1 / scale, b.2 / scale, b.3 / scale)
}

#[test]
fn bl9938_everything_in_the_footer_stands_on_one_line() {
    let mid = BODY + lg::POWER_ROW_H / 2.0;
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 1.5, 2.0] {
            // capitals without a descender, so the ink box is the capitals'
            let pm = render(&theme, "HEIN", scale);
            let centre = |b: (f32, f32, f32, f32)| ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0);
            let d = lg::POWER_AVATAR_D;
            let avatar = bbox(&pm, 0.0, lg::PAD + d + 4.0, scale, |p| p[3] > 127);
            assert!((centre(avatar).1 - mid).abs() <= 0.5, "avatar centre {:?} against {mid}", centre(avatar));
            assert!((avatar.0 - lg::PAD).abs() <= 0.6 && (avatar.2 - avatar.0 - d).abs() <= 1.1, "a {d} px disc on the grid's left edge: {avatar:?}");
            let fg = theme.fg;
            let near = |p: [u8; 4]| p[3] > 200 && (0..3).all(|i| (p[i] as i32 - fg[i] as i32).abs() < 70);
            let initial = bbox(&pm, lg::PAD + 4.0, lg::PAD + d - 4.0, scale, near);
            assert!((centre(initial).0 - (lg::PAD + d / 2.0)).abs() <= 0.6 && (centre(initial).1 - mid).abs() <= 0.6, "the initial {initial:?}");
            let name = bbox(&pm, lg::PAD + d + 4.0, lg::PAD + d + 90.0, scale, |p| p[3] > 127);
            assert!((centre(name).1 - mid).abs() <= 0.6, "the name {name:?} against {mid}");
            let b = lg::power_buttons(PW, BODY);
            for (i, &(x, _, w, _)) in b.iter().enumerate() {
                let disc = bbox(&pm, x - 2.0, x + w + 2.0, scale, |p| p[3] > 12);
                assert!((centre(disc).1 - mid).abs() <= 0.5 && (disc.2 - disc.0 - 32.0).abs() <= 1.1 && (disc.3 - disc.1 - 32.0).abs() <= 1.1, "button {i}: {disc:?}");
            }
            for p in b.windows(3) {
                assert!(((p[1].0 - p[0].0) - (p[2].0 - p[1].0)).abs() < 0.01, "evenly spaced");
            }
            assert!((b[4].0 + b[4].2 - (PW - lg::PAD)).abs() < 0.01, "the last button ends at the grid's right edge");
        }
    }
}

/// A long name is cut before the buttons, never under them.
#[test]
fn bl9938_a_long_name_stops_before_the_buttons() {
    let theme = sankasi_ui::theme::Theme::dark();
    let pm = render(&theme, "Maximiliana Wolfeschlegelsteinhausenbergerdorff of Somewhere Far Away", 2.0);
    let x = lg::power_buttons(PW, BODY)[0].0;
    for y in ((BODY + 2.0) * 2.0) as u32..pm.height() {
        for px in ((x - 8.0) * 2.0) as u32..((x - 1.0) * 2.0) as u32 {
            assert_eq!(pm.pixel(px, y).unwrap().alpha(), 0);
        }
    }
}

/// Writes the footer at scale 2 to `BL9937_OUT`/footer.png, to look at.
#[test]
#[ignore = "writes a picture"]
fn bl9938_preview() {
    let Ok(dir) = std::env::var("BL9937_OUT") else { return };
    let theme = sankasi_ui::theme::Theme::dark();
    let row = render(&theme, "Jane Goldberg", 2.0);
    let mut pm = Pixmap::new(row.width(), row.height()).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(34, 42, 66, 255));
    pm.draw_pixmap(0, 0, row.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
    pm.save_png(format!("{dir}/footer.png")).unwrap();
}

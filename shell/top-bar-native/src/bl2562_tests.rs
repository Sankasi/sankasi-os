//! BL2562: the Airplane Mode row and glyph, drawn (docs/design/network-flows.md 3.2 to 3.4).
use super::*;

fn white_in(pm: &Pixmap, x: u32, y: u32, w: u32, h: u32) -> usize {
    let mut n = 0;
    for yy in y..y + h {
        for xx in x..x + w {
            let p = pm.pixel(xx, yy).unwrap();
            if p.alpha() > 200 && p.red() > 240 && p.green() > 240 && p.blue() > 240 {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn bl2562_the_airplane_glyph_fits_its_18_px_box_and_is_one_flat_colour() {
    let mut pm = Pixmap::new(40, 40).unwrap();
    glyphs::draw_airplane_glyph(&mut pm, 20.0, 20.0, [255, 255, 255], 1.0, 1.0);
    let (mut x0, mut y0, mut x1, mut y1) = (99u32, 99u32, 0u32, 0u32);
    for y in 0..40 {
        for x in 0..40 {
            let p = pm.pixel(x, y).unwrap();
            if p.alpha() > 40 {
                assert!(p.red() == p.green() && p.green() == p.blue(), "flat single colour, no gradient");
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
        }
    }
    assert!(x1 - x0 + 1 <= 18 && y1 - y0 + 1 <= 18, "within 18 x 18: {}x{}", x1 - x0 + 1, y1 - y0 + 1);
    assert!(x1 - x0 + 1 >= 10 && y1 - y0 + 1 >= 12, "and not tiny: {}x{}", x1 - x0 + 1, y1 - y0 + 1);
}

#[test]
fn bl2562_the_row_switch_is_36_by_20_off_in_switch_off_on_in_accent_with_a_spinner_only_while_enabling() {
    let theme = sankasi_ui::theme::Theme::dark();
    let mut text = crate::text::TextRenderer::new(13.0);
    // BL4395/BL4726: the airplane row switch off track now uses the toolkit's standard
    // neutral track (switch_track(false, true, dark)) instead of the switch_off token.
    let off = sankasi_toolkit::standard::switch_track(false, true, theme.dark);
    let mut draw = |position: f32, spin: Option<f32>| {
        let mut pm = Pixmap::new(320, 40).unwrap();
        draw_airplane_row(&mut pm, &mut text, &theme, 16.0, 2.0, 288.0, position, spin, false, 1.0);
        pm
    };
    let (sx, sy) = (16 + 288 - 36, 2 + 8);
    let near = |p: tiny_skia::PremultipliedColorU8, c: [u8; 3]| (p.red() as i32 - c[0] as i32).abs() < 10 && (p.green() as i32 - c[1] as i32).abs() < 10;
    let off_pm = draw(0.0, None);
    assert!(near(off_pm.pixel(sx + 32, sy + 10).unwrap(), off), "the off track on the right of the thumb");
    assert_eq!(off_pm.pixel(sx + 17, sy - 1).unwrap().alpha(), 0, "20 px high");
    assert_eq!(off_pm.pixel(sx - 1, sy + 10).unwrap().alpha(), 0, "36 px wide");
    let on_pm = draw(1.0, None);
    assert!(near(on_pm.pixel(sx + 4, sy + 10).unwrap(), theme.accent), "the accent track on the left of the thumb");
    // the thumb is 16 px: its centre is white, with no spinner arc on it
    let thumb_x = sx + 36 - 10 - 8;
    let plain = white_in(&on_pm, thumb_x, sy + 2, 16, 16);
    let spinning = draw(1.0, Some(90.0));
    let with_arc = white_in(&spinning, thumb_x, sy + 2, 16, 16);
    // enabling: the white arc takes the thumb's place on the accent track (the thumb disc is not drawn while it spins)
    assert!(plain > 150 && with_arc > 10 && with_arc < 90, "a white 12 px arc instead of the white thumb: {plain} -> {with_arc}");
    assert_ne!(on_pm.data(), spinning.data());
}

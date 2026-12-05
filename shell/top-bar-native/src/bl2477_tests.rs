//! BL2477: the bar and its popovers are opaque with increased contrast, and their text reaches 7:1 on the pixels actually drawn.
use crate::draw::{draw_bar_material_for_test, draw_popup_chrome};
use sankasi_ui::theme::{contrast, A11yPrefs, Theme};
use tiny_skia::Pixmap;

fn hc(dark: bool) -> Theme {
    let base = if dark { Theme::dark() } else { Theme::light() };
    base.with_a11y(A11yPrefs { increased_contrast: true, ..Default::default() })
}

fn pixel(pm: &Pixmap, x: u32, y: u32) -> ([u8; 3], u8) {
    let p = pm.pixel(x, y).unwrap();
    // the pixmap is premultiplied: an opaque pixel is its own colour
    ([p.red(), p.green(), p.blue()], p.alpha())
}

#[test]
fn bl2477_the_bar_and_a_popover_are_opaque_and_readable_in_high_contrast() {
    for dark in [true, false] {
        let t = hc(dark);
        let mut bar = Pixmap::new(400, 28).unwrap();
        draw_bar_material_for_test(&t, false, &mut bar, 400.0, 28.0, 1.0);
        let (bg, alpha) = pixel(&bar, 200, 10);
        assert_eq!(alpha, 255, "the top bar is solid (hc {})", if dark { "dark" } else { "light" });
        assert!(contrast(t.fg, bg) >= 7.0, "bar text {:?} on {bg:?}: {:.2}:1", t.fg, contrast(t.fg, bg));

        let mut popover = Pixmap::new(300, 200).unwrap();
        draw_popup_chrome(&mut popover, &t, 10.0, 1.0);
        let (bg, alpha) = pixel(&popover, 150, 100);
        assert_eq!(alpha, 255, "the popover is solid");
        assert!(contrast(t.fg, bg) >= 7.0, "popover text on {bg:?}: {:.2}:1", contrast(t.fg, bg));
    }
}

#[test]
fn bl2477_without_it_the_glass_stays_glass() {
    for dark in [true, false] {
        let t = if dark { Theme::dark() } else { Theme::light() }.with_a11y(A11yPrefs::default());
        let mut bar = Pixmap::new(400, 28).unwrap();
        draw_bar_material_for_test(&t, false, &mut bar, 400.0, 28.0, 1.0);
        assert!(pixel(&bar, 200, 10).1 < 255, "the bar is translucent without the switch (dark {dark})");
    }
}

#[test]
fn bl2477_the_hc_ring_is_the_single_solid_one() {
    for dark in [true, false] {
        assert!(sankasi_toolkit::focus::focus_ring_pair(&hc(dark)).is_none(), "section 2.4: no two-stroke ring in the hc themes");
    }
}

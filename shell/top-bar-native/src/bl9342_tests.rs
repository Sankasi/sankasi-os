//! BL9342 (astra48/calendar-footer-glass): the calendar footer capsules (Open Calendar, Date & Time settings…) are status-popover glass
//! with a bright rim (>= 0.40 alpha of white) and sit on the e1 shadow: darker just under the capsule than further away, with the
//! capsule's own glass not darkened by it.

use super::*;
use tiny_skia::{Color, Pixmap};

const GREY: u8 = 128;

fn canvas(scale: f32) -> Pixmap {
    let mut pm = Pixmap::new((320.0 * scale) as u32, (120.0 * scale) as u32).unwrap();
    pm.fill(Color::from_rgba8(GREY, GREY, GREY, 255));
    pm
}

fn lum(pm: &Pixmap, x: f32, y: f32, scale: f32) -> u8 {
    pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap().demultiply().green()
}

/// (x, y, w, h) of the capsule in each render, logical.
fn renders(theme: &sankasi_ui::theme::Theme, scale: f32) -> Vec<(&'static str, Pixmap, (f32, f32, f32, f32))> {
    let mut text = crate::text::TextRenderer::new(13.0);
    let rect = (16.0, 40.0, 288.0, 36.0);
    let mut a = canvas(scale);
    draw_open_calendar(&mut a, &mut text, theme, rect, false, scale);
    let mut b = canvas(scale);
    let link = crate::popover_data::Row { top: 40.0, h: 36.0 };
    crate::draw::draw_settings_link(&mut b, &mut text, theme, 320.0, link, crate::draw::LinkState::Rest, 0.0, false, theme.line, scale, "Date & Time settings…");
    vec![("Open Calendar", a, rect), ("Date & Time settings…", b, rect)]
}

#[test]
fn bl9342_footer_capsules_sit_on_the_e1_shadow() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            for (name, pm, (x, y, w, h)) in renders(&theme, scale) {
                let cx = x + w / 2.0;
                // e1: contact y 1 / blur 2 plus the ambient layer: 1-2 px under the bottom edge is shaded, 12 px under it is not
                let near = lum(&pm, cx, y + h + 1.5, scale);
                // (the dark ambient layer is y 4 / blur 12: it reaches about 16 px down)
                let far = lum(&pm, cx, y + h + 24.0, scale);
                assert_eq!(far, GREY, "{name} {scale}x dark={}: nothing 24 px under the capsule", theme.dark);
                assert!(near + 3 <= far, "{name} {scale}x dark={}: e1 shadow under the capsule ({near} vs {far})", theme.dark);
                // the shadow falls down: 20 px above the capsule the backdrop is untouched, and it is lighter just above than just below
                assert_eq!(lum(&pm, cx, y - 20.0, scale), GREY, "{name} {scale}x: nothing 20 px above the capsule");
                assert!(lum(&pm, cx, y - 1.5, scale) > near, "{name} {scale}x: the shadow is offset downward");
            }
        }
    }
}

/// BL9342 (astra48): the footer capsules' rim. BL5605 (loop #73: "broad outlined actions dominate the lower half")
/// takes the calendar footer off its bright 0.40 rim and onto the popover family's one rest rim: every row carries
/// the same rim at the same strength, measured here on the shipped painters.
#[test]
fn bl9342_footer_rows_carry_one_rim_at_the_family_strength() {
    let theme = sankasi_ui::theme::Theme::dark();
    let rest = crate::draw::FOOTER_RIM_REST;
    let mut measured = Vec::new();
    for scale in [1.0_f32, 2.0] {
        for (name, pm, (x, y, w, _h)) in renders(&theme, scale) {
            // the top edge of the capsule, mid-way along: the brightest pixel of the 1 px rim row against the grey backdrop
            let cx = ((x + w / 2.0) * scale) as u32;
            let top = (y * scale) as u32;
            let rim = (top..top + (2.0 * scale) as u32 + 1).map(|yy| pm.pixel(cx, yy).unwrap().demultiply().green()).max().unwrap();
            // the rim over the capsule's own glass (measured just inside it): white at alpha a reads body + a * (255 - body)
            let body = lum(&pm, x + w / 2.0, y + 8.0, scale);
            let a = (rim as f32 - body as f32) / (255.0 - body as f32);
            assert!(a >= rest - 0.06 && a <= rest + 0.10,
                "{name} {scale}x: rim reads as {a:.2} alpha of white (want the family's {rest:.2})");
            measured.push((name.to_string(), scale, a));
        }
    }
    // one treatment: Open Calendar and Date & Time settings… read the same at both scales
    let mut lo = f32::MAX;
    let mut hi = f32::MIN;
    for m in &measured { lo = lo.min(m.2); hi = hi.max(m.2); }
    assert!(hi - lo <= 0.06, "the footer rows' rims differ by {:.2} ({lo:.2}..{hi:.2})", hi - lo);
}

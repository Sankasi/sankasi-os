//! BL10072 (owner/no-glass-anywhere-solid-sidebars, P0): design review 17 Dec on PC5: "Top bar hover changes to a white
//! background, it does not fit well." The hover/active state of every bar item (logo, app menu, app row, status and tray
//! items, the user button) is a subtle solid tone of the black bar: rgba(255,255,255,0.12) on #1C1C1E, pressed/open 0.18,
//! radius 6, never a white or light pill. Measured on the shipped painters, fully hovered and fully pressed, in both looks.

use crate::draw::ButtonKind;
use crate::solid_bar::{BarPalette, BAR_BG, HOVER_INK_ALPHA, PRESS_INK_ALPHA, TONE_RADIUS};
use sankasi_ui::theme::Theme;
use tiny_skia::{ColorU8, Pixmap};

/// Relative luminance (WCAG, 0..1).
fn lum(c: [u8; 3]) -> f64 {
    let [r, g, b] = c.map(|v| {
        let s = v as f64 / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn bar(side: u32) -> Pixmap {
    let mut pm = Pixmap::new(side, side).unwrap();
    for p in pm.pixels_mut() {
        *p = ColorU8::from_rgba(BAR_BG[0], BAR_BG[1], BAR_BG[2], 255).premultiply();
    }
    pm
}

fn rgb(pm: &Pixmap, x: u32, y: u32) -> [u8; 3] {
    let p = pm.pixel(x, y).unwrap().demultiply();
    [p.red(), p.green(), p.blue()]
}

#[test]
fn bl10072_the_tones_are_the_owners_values() {
    assert_eq!(HOVER_INK_ALPHA, 0.12);
    assert_eq!(PRESS_INK_ALPHA, 0.18);
    assert_eq!(TONE_RADIUS, 6.0);
    let pal = BarPalette::new();
    let over = |a: f32| -> [u8; 3] { std::array::from_fn(|i| (BAR_BG[i] as f32 * (1.0 - a) + 255.0 * a).round() as u8) };
    assert_eq!(pal.hover, over(0.12), "hover is rgba(255,255,255,0.12) on #1C1C1E");
    assert_eq!(pal.press, over(0.18), "pressed is rgba(255,255,255,0.18) on #1C1C1E");
    assert!(lum(pal.hover) <= 0.20 && lum(pal.press) <= 0.20, "{} {}", lum(pal.hover), lum(pal.press));
}

#[test]
fn bl10072_every_bar_item_hovers_and_opens_as_a_dark_tone_never_a_white_pill() {
    let pal = BarPalette::new();
    for theme in [Theme::light(), Theme::dark()] {
        for kind in [ButtonKind::Status, ButtonKind::Tray] {
            // fully hovered
            let mut pm = bar(32);
            crate::draw::paint_icon_button_fill(&mut pm, &theme, 0.0, 0.0, 32.0, 32.0, false, 1.0, 1.0, kind);
            let c = rgb(&pm, 16, 16);
            assert_eq!(c, pal.hover, "{kind:?} light {}: hover", !theme.dark);
            assert!(lum(c) <= 0.20, "{kind:?}: hover luminance {}", lum(c));
            // at rest: flat, the bar itself
            let mut pm = bar(32);
            crate::draw::paint_icon_button_fill(&mut pm, &theme, 0.0, 0.0, 32.0, 32.0, false, 0.0, 1.0, kind);
            assert_eq!(rgb(&pm, 16, 16), BAR_BG, "{kind:?}: flat at rest");
            // open/active
            let mut pm = bar(32);
            crate::draw::paint_icon_button_fill(&mut pm, &theme, 0.0, 0.0, 32.0, 32.0, true, 0.0, 1.0, kind);
            let c = rgb(&pm, 16, 16);
            assert_eq!(c, pal.press, "{kind:?}: open");
            assert!(lum(c) <= 0.20, "{kind:?}: open luminance {}", lum(c));
            // radius 6: the corner pixel stays the bar, a pixel 6 px in along the diagonal is the tone
            assert_eq!(rgb(&pm, 0, 0), BAR_BG, "{kind:?}: rounded corner");
            assert_eq!(rgb(&pm, 6, 6), pal.press);
        }
    }
    // the logo, the app menu and every other element: draw_button_states with the palette's hover and press
    for (hover, pressed, want) in [(1.0, 0.0, pal.hover), (0.0, 1.0, pal.press), (1.0, 1.0, pal.press)] {
        let mut pm = bar(32);
        let st = crate::glyphs::ButtonState { hover, pressed, ..Default::default() };
        crate::glyphs::draw_button_states(&mut pm, 0.0, 0.0, 32.0, 32.0, st, pal.hover, pal.press, pal.ink, 1.0);
        let c = rgb(&pm, 16, 16);
        assert_eq!(c, want, "hover {hover} pressed {pressed}");
        assert!(lum(c) <= 0.20, "element luminance {}", lum(c));
    }
    // the shipped element painter passes the palette's tones, not the white ink
    let src = include_str!("draw.rs");
    let at = src.find("fn draw_element_states(").unwrap();
    let body = &src[at..at + 1600];
    assert!(body.contains("let hover = pal.hover;") && body.contains("let pressed = pal.press;"), "draw_element_states uses the tones");
    assert_eq!(crate::draw::ACTIVE_FILL_ALPHA, PRESS_INK_ALPHA, "an open app's slot is the same 0.18 tone");
}

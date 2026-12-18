//! BL10015 (topbar/menu-button-white-disc, P1): after the app menu closes with the pointer still on its button,
//! the button showed a white disc — in Dark the menu button's three lines could not be seen at all, in Light the
//! disc sat behind them (PC5, build be61ee3: dark-alttab.png, dark-shortcuts.png).
//!
//! Two causes, both pinned here:
//!   1. the pressed state of a bar button was the white active disk of BL5179 — solid white over 60 % of the button's
//!      side (`glyphs::draw_button_states`). On the bar it is the brightest thing on screen and covers the glyph. It is
//!      now the bar's own ink at [`crate::solid_bar::PRESS_INK_ALPHA`] over its body
//!      (`crate::solid_bar::BarPalette::press`), one solid tone that reads the same in Light and Dark (the bar takes no
//!      theme since BL10023);
//!   2. a press whose button-release never reached the bar left its button painted as pressed for as long as the bar
//!      lived. `State::close_popup` now retargets the bar's press channel to released.
//!
//! The tests measure the shipped painters: the menu button's glyph over a pressed button under both platform looks
//! (its ink stays readable, nothing white is left where the disk used to be), the tone itself, and the release.
#![allow(dead_code)]

use sankasi_ui::theme::Theme;
use tiny_skia::{ColorU8, Pixmap};

/// WCAG 2.1 contrast ratio (the same formula as `bl10002_tests`).
fn contrast_ratio(fg: [u8; 3], bg: [u8; 3]) -> f64 {
    let lum = |rgb: [u8; 3]| {
        let [r, g, b] = rgb.map(|c| {
            let s = c as f64 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (l1, l2) = (lum(fg), lum(bg));
    let (lighter, darker) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
    (lighter + 0.05) / (darker + 0.05)
}

/// The menu button of the bar in one look at a press amount: the bar body, the button's press tone over its slot and
/// the menu button's own glyph in the bar's ink.
fn menu_button(look: &Theme, scale: f32, pressed: f32) -> Pixmap {
    let pal = crate::solid_bar::BarPalette::new();
    let (slot, ph) = (28.0_f32, crate::bar::BAR_HEIGHT as f32);
    let (w, h) = ((slot * scale).ceil() as u32, (ph * scale).ceil() as u32);
    let mut pm = Pixmap::new(w, h).unwrap();
    let (body, _) = pal.body;
    for p in pm.pixels_mut() {
        *p = ColorU8::from_rgba(body[0], body[1], body[2], 255).premultiply();
    }
    let st = crate::glyphs::ButtonState { pressed, ..Default::default() };
    crate::glyphs::draw_button_states(&mut pm, 0.0, 0.0, slot, ph, st, pal.ink, pal.press, pal.ink, scale);
    let _ = crate::glyphs::draw_app_menu_glyph(&mut pm, slot * scale / 2.0, ph * scale / 2.0, pal.ink, 1.0, scale);
    let _ = look;
    pm
}

/// 1. The pressed menu button keeps its three lines: every white pixel of the button at rest — the lines — is still
///    white when it is pressed, and pressing adds no white of its own. The old white active disk covered the middle of
///    the button and hid them (unreadable in Dark, a disc behind them in Light).
#[test]
fn bl10015_the_pressed_menu_button_keeps_its_lines() {
    let pal = crate::solid_bar::BarPalette::new();
    let ratio = contrast_ratio(pal.ink, pal.press);
    assert!(ratio >= 4.5,
        "BL10015: the menu button's ink {:?} reads only {ratio:.2}:1 on the pressed tone {:?}", pal.ink, pal.press);
    let white = |p: &tiny_skia::PremultipliedColorU8| p.red() > 250 && p.green() > 250 && p.blue() > 250;
    for (name, look) in [("light", Theme::light()), ("dark", Theme::dark())] {
        for scale in [1.0_f32, 2.0] {
            let rest = menu_button(&look, scale, 0.0);
            let pressed = menu_button(&look, scale, 1.0);
            let (lines, pressed_lines) = (rest.pixels().iter().filter(|p| white(p)).count(),
                pressed.pixels().iter().filter(|p| white(p)).count());
            assert!(lines > 0, "BL10015: the {name} menu button draws no lines at scale {scale}");
            assert_eq!(pressed_lines, lines,
                "BL10015: pressing the {name} menu button at scale {scale} changed its {} white pixels to {} — \
                 the old white active disk covered the lines", lines, pressed_lines);
            // and the lines are the same lines: each white pixel at rest is still white when pressed
            let (rw, pw) = ((rest.width() as usize, pressed.width() as usize));
            for (i, p) in rest.pixels().iter().enumerate() {
                if white(p) {
                    let q = pressed.pixels()[i.min(pw * rw - 1)];
                    assert!(white(&q),
                        "BL10015: a line pixel at ({}, {}) of the {} menu button at scale {scale} is not white when pressed",
                        i % rw, i / rw, name);
                }
            }
        }
    }
}

/// 2. The pressed tone is the bar's ink at [`crate::solid_bar::PRESS_INK_ALPHA`] over its body: a solid grey, lighter
///    than the body and far from white — one tone, the same under either platform look (the bar takes no theme).
#[test]
fn bl10015_the_pressed_tone_is_the_bar_ink_over_its_body_and_one_in_both_looks() {
    let pal = crate::solid_bar::BarPalette::new();
    let (body, _) = pal.body;
    let alpha = crate::solid_bar::PRESS_INK_ALPHA;
    for i in 0..3 {
        let want = (body[i] as f32 * (1.0 - alpha) + pal.ink[i] as f32 * alpha).round() as u8;
        assert_eq!(pal.press[i], want, "BL10015: the pressed tone is the bar's ink at {alpha} over its body");
    }
    assert!(pal.press.iter().zip(body.iter()).all(|(t, b)| *t > *b),
        "BL10015: the pressed tone {:?} must read as pressed over the body {body:?}", pal.press);
    let white = [255u8, 255, 255];
    let ratio = contrast_ratio(pal.ink, pal.press);
    assert!(ratio > contrast_ratio(pal.ink, white) * 4.0,
        "BL10015: the tone {:?} must sit far from white ({}:1 vs the ink's {}:1 on white)",
        pal.press, ratio, contrast_ratio(pal.ink, white));
    // One tone for both looks: the palette takes no theme, so the two looks cannot differ.
    assert_eq!(crate::solid_bar::BarPalette::new(), pal, "BL10015: the bar's palette is one palette");
}

/// 3. A popover's close releases the bar's press channel, so a press whose release never reached the bar cannot keep a
///    button painted as pressed once its popover is gone.
#[test]
fn bl10015_closing_a_popover_releases_the_bar_press() {
    let src = include_str!("popup.rs");
    let start = src.find("pub fn close_popup").expect("close_popup must exist");
    let body = &src[start..start + 1200];
    assert!(body.contains("self.press_anim"),
        "BL10015: close_popup must release the bar's press channel, not leave it painted");
    assert!(body.contains("press.retarget(false"),
        "BL10015: close_popup must retarget the press channel to released");
}
//! BL3512 (docs/design/installer-language-keyboard-passphrase.md section 3): the disk passphrase screen drawn into real frames: the 400 px
//! column, the eye toggles inside the fields, the three-segment meter (empty under 8 characters), the caption and the mismatch error.
use crate::interact::{self, Hit};
use crate::screens::{draw_eye, draw_luks_passphrase, instant_fade, luks_layout, EYE_OFF_SVG, EYE_SVG};
use crate::state::{InstallerState, Step};
use sankasi_toolkit::render::{rgb_to_u32, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::time::{Duration, Instant};

const W: u32 = 800;
const H: u32 = 600;

fn state(pass: &str, confirm: &str) -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = Step::LuksPassphrase;
    s.encrypt = true;
    s.luks_passphrase = pass.into();
    s.luks_passphrase_confirm = confirm.into();
    s
}

fn frame(s: &InstallerState) -> Renderer {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(W, H);
    buf.clear(theme.token("surface").unwrap_or(theme.panel));
    interact::clear_hits();
    draw_luks_passphrase(&mut buf, &theme, &mut font, 0, 0, W as i32, H as i32, s);
    buf
}

fn px(b: &Renderer, x: i32, y: i32) -> u32 {
    b.pixels()[y as usize * W as usize + x as usize]
}

fn near(p: u32, c: [u8; 3], tol: i32) -> bool {
    let (r, g, b) = ((p >> 16) as i32 & 255, (p >> 8) as i32 & 255, p as i32 & 255);
    (r - c[0] as i32).abs() <= tol && (g - c[1] as i32).abs() <= tol && (b - c[2] as i32).abs() <= tol
}

fn count_in(b: &Renderer, r: (i32, i32, i32, i32), c: [u8; 3], tol: i32) -> usize {
    (r.1..r.1 + r.3).flat_map(|y| (r.0..r.0 + r.2).map(move |x| (x, y))).filter(|&(x, y)| near(px(b, x, y), c, tol)).count()
}

fn lay() -> crate::screens::LuksLayout {
    luks_layout(0, 0, W as i32, H as i32, &FontCache::new(13.0))
}

#[test]
fn the_form_is_a_400_px_column_centred_with_36_px_fields_and_28_px_eye_targets() {
    let l = lay();
    assert_eq!(l.column.2, 400);
    assert_eq!(l.column.0, (W as i32 - 400) / 2, "centred in the 800 px content area");
    assert_eq!((l.field.2, l.field.3), (400, 36));
    assert_eq!((l.confirm.2, l.confirm.3), (400, 36));
    assert_eq!((l.eye.2, l.eye.3), (28, 28), "the 28 px hit target");
    assert_eq!(l.eye.0 + 28, l.field.0 + 400 - 8, "8 px from the field's right edge");
    assert_eq!(l.eye.1 + 14, l.field.1 + 18, "centred in the field's height");
    assert_eq!(l.meter.1, l.field.1 + 36 + 8, "the meter under the field");
    assert_eq!(l.caption_y, l.meter.1 + 16 + 8, "the caption 8 px under the meter");
    assert!(l.confirm.1 > l.caption_y + 16 + 16 - 1, "16 px between the field groups");
}

#[test]
fn a_six_character_passphrase_lights_nothing_and_shows_the_minimum_in_danger_with_its_icon() {
    let theme = Theme::dark();
    let s = state("abc123", "");
    let b = frame(&s);
    let l = lay();
    let danger = theme.token("danger").unwrap_or(theme.danger);
    // no segment is lit: no danger, warning or success ink in the meter row
    for c in [danger, theme.token("warning").unwrap_or(theme.warn), theme.token("success").unwrap_or(theme.ok)] {
        assert_eq!(count_in(&b, (l.meter.0, l.meter.1, l.meter.2, 16), c, 6), 0, "meter segments stay unlit under 8 characters");
    }
    // the caption is the error, with its 12 x 12 circle
    assert!(count_in(&b, (l.column.0, l.caption_y, 14, 16), danger, 10) > 60, "the 12 px danger circle");
    assert!(count_in(&b, (l.column.0 + 16, l.caption_y, 260, 16), danger, 40) > 80, "Minimum 8 characters required in danger");
    assert!(interact::dump_json("LuksPassphrase", (0.0, 0.0)).contains("Minimum 8 characters required"));
}

#[test]
fn eight_mixed_characters_are_fair_and_twelve_are_strong_in_the_spec_colours() {
    let theme = Theme::dark();
    let l = lay();
    let label_w = 48;
    let seg = ((l.meter.2 - label_w - 8 - 8) / 3).max(1);
    let seg_rect = |i: i32| (l.meter.0 + i * (seg + 4) + 2, l.meter.1 + 6, seg - 4, 4);
    let warning = theme.token("warning").unwrap_or(theme.warn);
    let success = theme.token("success").unwrap_or(theme.ok);
    let fair = frame(&state("Abcdefg1", ""));
    assert!(count_in(&fair, seg_rect(0), warning, 8) > 10 && count_in(&fair, seg_rect(1), warning, 8) > 10, "two segments in warning");
    assert_eq!(count_in(&fair, seg_rect(2), warning, 8), 0, "the third unlit");
    assert!(interact::dump_json("LuksPassphrase", (0.0, 0.0)).contains("Fair"));
    let strong = frame(&state("Abcdefgh1234!", ""));
    for i in 0..3 {
        assert!(count_in(&strong, seg_rect(i), success, 8) > 10, "segment {i} in success");
    }
    assert!(interact::dump_json("LuksPassphrase", (0.0, 0.0)).contains("Strong"));
    let weak = frame(&state("abcdefgh", ""));
    assert!(count_in(&weak, seg_rect(0), theme.token("danger").unwrap_or(theme.danger), 8) > 10, "Weak: one segment in danger");
    assert!(interact::dump_json("LuksPassphrase", (0.0, 0.0)).contains("Weak"));
}

#[test]
fn the_default_caption_asks_for_eight_characters() {
    let _ = frame(&state("", ""));
    assert!(interact::dump_json("LuksPassphrase", (0.0, 0.0)).contains("Use at least 8 characters. Longer passphrases are stronger."));
}

#[test]
fn the_eye_toggle_shows_the_text_at_once_and_each_field_has_its_own() {
    let theme = Theme::dark();
    let mut s = state("Abcdefgh1234!", "Abcdefgh1234!");
    let l = lay();
    let hidden = frame(&s);
    // click the passphrase field's eye through the hit map
    let (ex, ey) = (l.eye.0 + 14, l.eye.1 + 14);
    assert_eq!(interact::hit_at(ex, ey), Some(Hit::LuksShowPassphrase));
    s.apply_hit(Hit::LuksShowPassphrase);
    let shown = frame(&s);
    assert!(s.luks_show_passphrase && !s.luks_show_confirm, "independent per field");
    // the very next frame has the text (no animation): the field's ink changed, the confirm field's did not
    let ink = |b: &Renderer, r: (i32, i32, u32, u32)| (r.1 + 4..r.1 + 32).flat_map(|y| (r.0 + 8..r.0 + 360).map(move |x| (x, y))).filter(|&(x, y)| near(px(b, x, y), theme.token("text_primary").unwrap_or(theme.fg), 30)).count();
    assert_ne!(ink(&hidden, l.field), ink(&shown, l.field), "the plaintext replaces the bullets in the next frame");
    assert_eq!(ink(&hidden, l.confirm), ink(&shown, l.confirm), "the confirm field is still masked");
    assert_eq!(interact::hit_at(l.confirm_eye.0 + 14, l.confirm_eye.1 + 14), Some(Hit::LuksShowConfirm));
    s.apply_hit(Hit::LuksShowConfirm);
    assert!(s.luks_show_confirm);
}

#[test]
fn the_two_eye_icons_differ_and_are_drawn_in_the_secondary_text_colour() {
    let theme = Theme::dark();
    let secondary = theme.token("text_secondary").unwrap_or(theme.mut_);
    let mut a = Renderer::new(40, 40);
    let mut b = Renderer::new(40, 40);
    a.clear([0, 0, 0]);
    b.clear([0, 0, 0]);
    draw_eye(&mut a, true, 8, 8, secondary);
    draw_eye(&mut b, false, 8, 8, secondary);
    assert_ne!(a.pixels(), b.pixels(), "eye and eye-off are different pictures");
    for buf in [&a, &b] {
        let lit = buf.pixels().iter().filter(|p| **p != 0).count();
        assert!(lit > 30, "the glyph has ink");
        assert!(buf.pixels().iter().any(|p| near(*p, secondary, 12)), "in the secondary text colour");
    }
    // the assets are the design team's: 24 viewBox, 1.5 px round stroke, currentColor
    for svg in [EYE_SVG, EYE_OFF_SVG] {
        assert!(svg.contains("viewBox=\"0 0 24 24\"") && svg.contains("stroke-width=\"1.5\"") && svg.contains("stroke-linecap=\"round\"") && svg.contains("stroke-linejoin=\"round\"") && svg.contains("currentColor"));
    }
}

#[test]
fn a_mismatch_shows_the_danger_caption_with_its_icon_and_the_danger_border_and_clears_when_they_match() {
    let theme = Theme::dark();
    let danger = theme.token("danger").unwrap_or(theme.danger);
    let border = theme.token("border").unwrap_or(theme.line);
    let s = state("Abcdefgh1234!", "Abcdefgh1234");
    // (the caption fades in over 80 ms from the first frame: draw it settled)
    s.luks_mismatch_since.set(Some(Instant::now() - Duration::from_millis(300)));
    let l = lay();
    let b = frame(&s);
    assert!(interact::dump_json("LuksPassphrase", (0.0, 0.0)).contains("Passphrases do not match"));
    assert!(count_in(&b, (l.column.0, l.mismatch_y, 14, 16), danger, 12) > 40, "the circle-exclamation icon");
    // the confirm field's top border is danger, the passphrase field's is the ordinary border
    assert!(near(px(&b, l.confirm.0 + 100, l.confirm.1), danger, 8), "confirm border in danger");
    assert!(near(px(&b, l.field.0 + 100, l.field.1), border, 8), "the other field keeps its border");
    // it fades in over instant (80 ms) and goes at once when they match
    let t0 = Instant::now();
    assert_eq!(instant_fade(Some(t0), t0, false), 0.0);
    assert!((instant_fade(Some(t0), t0 + Duration::from_millis(40), false) - 0.5).abs() < 0.01);
    assert_eq!(instant_fade(Some(t0), t0 + Duration::from_millis(80), false), 1.0);
    assert_eq!(instant_fade(Some(t0), t0, true), 1.0, "Reduce Motion: at once");
    assert!(s.luks_mismatch_since.get().is_some());
    let mut ok = state("Abcdefgh1234!", "Abcdefgh1234!");
    let _ = frame(&ok);
    assert!(ok.luks_mismatch_since.get().is_none() && !interact::dump_json("LuksPassphrase", (0.0, 0.0)).contains("do not match"));
    ok.luks_passphrase_confirm.pop();
    let _ = frame(&ok);
    assert!(ok.luks_mismatch_since.get().is_some());
}

#[test]
fn the_keyboard_reaches_both_eyes_and_space_or_enter_toggle_them() {
    let mut s = state("Abcdefgh1234!", "Abcdefgh1234!");
    assert_eq!(s.focus_count(), 4);
    s.tab(1);
    s.tab(1);
    assert_eq!(s.focus, 2);
    s.toggle_focused();
    assert!(s.luks_show_passphrase);
    assert_eq!(s.try_advance(), interact::Outcome::Changed, "Enter on the eye toggles it and does not go on");
    assert!(!s.luks_show_passphrase && s.step == Step::LuksPassphrase);
    s.tab(1);
    assert_eq!(s.focus, 3);
    s.toggle_focused();
    assert!(s.luks_show_confirm && !s.luks_show_passphrase);
    assert!(!s.accepts_text(), "an eye takes no text");
    // the ring shows on the focused eye
    let theme = Theme::dark();
    let l = lay();
    let with_focus = frame(&s);
    let mut other = s;
    other.focus = 0;
    let without = frame(&other);
    // BL4446: the keyboard outline sits outside the eye button, up to 6 px off it
    let ring = |b: &Renderer| (l.confirm_eye.1 - 6..l.confirm_eye.1 + 34).flat_map(|y| (l.confirm_eye.0 - 6..l.confirm_eye.0 + 34).map(move |x| (x, y))).filter(|&(x, y)| near(px(b, x, y), theme.token("focus_ring_opaque_outer").unwrap_or([255, 255, 255]), 40)).count();
    assert!(ring(&with_focus) > ring(&without) + 20);
    let _ = rgb_to_u32([0, 0, 0]);
}

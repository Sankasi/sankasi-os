//! BL9151 (owner P0 bright glass): the dark top bar's empty glass is lighter than its chrome tint, and the tint rises
//! back to `bar_text_alpha` only in a halo under the text and icons.
use super::*;

fn dark_theme() -> sankasi_ui::theme::Theme {
    let mut t = sankasi_ui::theme::Theme::dark();
    t.reduce_transparency = false;
    t
}

#[test]
fn dark_body_is_lighter_than_text_tint() {
    let body = bar_body_tint_alpha(true, false);
    let text = bar_text_tint_alpha(true);
    assert!((body - 0.10).abs() < 1e-6, "dark body tint {body}");
    assert!((text - 0.32).abs() < 1e-6, "dark under-text tint {text}");
    assert!(body < bar_tint_alpha(true, false), "the body is under the chrome tint");
    // light look and Reduce transparency keep one tint
    assert_eq!(bar_body_tint_alpha(false, false), bar_tint_alpha(false, false));
    assert_eq!(bar_body_tint_alpha(true, true), 1.0);
}

#[test]
fn pad_raises_tint_under_ink_only() {
    let theme = dark_theme();
    let (w, h) = (400u32, 32u32);
    let mut pm = Pixmap::new(w, h).unwrap();
    draw_bar_material_for_test(&theme, false, &mut pm, w as f32, h as f32, 1.0);
    let bare = pm.clone();
    // a 30 x 10 "label" of white ink at x 40..70, y 11..21
    fill_rect(&mut pm, 40.0, 11.0, 30.0, 10.0, [255, 255, 255], 1.0, 1.0);
    let ink_before: Vec<u8> = pm.data()[((15 * w + 50) * 4) as usize..][..4].to_vec();
    pad_under_bar_ink(&mut pm, &bare, &theme, h as f32, 1.0);
    let a = |x: u32, y: u32, p: &Pixmap| p.data()[((y * w + x) * 4 + 3) as usize];
    // next to the label (3 px left of it): the tint rose toward bar_text_alpha
    let near = a(37, 16, &pm) as f32 / 255.0;
    assert!(near > bar_body_tint_alpha(true, false) + 0.08, "under-text halo alpha {near}");
    assert!(near <= bar_text_tint_alpha(true) + 0.02, "halo not above the text tint: {near}");
    // far from any ink: the bright body glass is untouched
    assert_eq!(a(300, 16, &pm), a(300, 16, &bare), "empty glass keeps the body tint");
    // the ink itself is left as drawn
    assert_eq!(&pm.data()[((15 * w + 50) * 4) as usize..][..4], &ink_before[..]);
}

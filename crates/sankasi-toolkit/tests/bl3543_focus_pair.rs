//! BL3543 (docs/design/battery-saver-and-misc5.md section 3): secondary buttons draw the two-colour keyboard ring on the standard themes;
//! high contrast keeps its single ring, and (BL4446, design) gets the black and white keyboard outline outside the button as well.
use sankasi_toolkit::interaction::{draw_button, ButtonRole, State};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn ring_row(theme: &Theme, role: ButtonRole) -> Vec<[u8; 3]> {
    let mut buf = Renderer::new(200, 80);
    buf.clear(theme.panel);
    draw_button(&mut buf, theme, (20, 20, 120, 36), role, State { focus_visible: true, ..Default::default() });
    let (w, _) = buf.size_px();
    // a row through the button's vertical middle, across its left edge
    (14..34u32).map(|x| { let p = buf.pixels()[(38 * w + x) as usize]; [(p >> 16) as u8, (p >> 8) as u8, p as u8] }).collect()
}

#[test]
fn bl3543_a_focused_secondary_button_draws_both_strokes_on_the_standard_themes() {
    for theme in [Theme::dark(), Theme::light()] {
        let (outer, inner) = sankasi_toolkit::focus::focus_ring_pair(&theme).expect("the stock theme has the pair");
        let row = ring_row(&theme, ButtonRole::Secondary);
        assert!(row.contains(&outer), "the outer stroke {outer:?} is on the edge of a secondary button: {row:?}");
        assert!(row.contains(&inner), "the inner stroke {inner:?} is too: {row:?}");
    }
}

#[test]
fn bl3543_high_contrast_keeps_the_single_ring() {
    let theme = Theme::named("hc_dark");
    assert!(sankasi_toolkit::focus::focus_ring_pair(&theme).is_none());
    let row = ring_row(&theme, ButtonRole::Secondary);
    let single = sankasi_toolkit::controls::focus_ring_color(&theme);
    assert!(row.contains(&single), "the single ring colour is drawn");
    // BL4446: high contrast keeps the outline (the 2 px black and 2 px white strokes outside the button's left edge at x 20)
    use sankasi_toolkit::focus::{FOCUS_OUTLINE_INNER, FOCUS_OUTLINE_OUTER};
    assert_eq!(&row[0..6], &[FOCUS_OUTLINE_OUTER, FOCUS_OUTLINE_OUTER, FOCUS_OUTLINE_INNER, FOCUS_OUTLINE_INNER, theme.panel, theme.panel], "{row:?}");
}

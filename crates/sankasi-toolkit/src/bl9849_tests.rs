//! BL9849 (design-gap/scrollbar-focus-consistency, P1; owner rule 15 Dec: no glass on window bodies):
//! the overlay scrollbar of a window body is the SOLID thumb — a 4 px rounded pill of a solid theme
//! ink, never a vibrancy region — and it can never be mistaken for a 1 px separator rule.

use crate::controls::{draw_solid_scrollbar, scrollbar_thumb_ink};
use crate::render::{u32_to_rgb, Renderer};
use crate::Theme;

fn rgb(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    u32_to_rgb(b.pixels()[(y as u32 * b.size_px().0 + x as u32) as usize])
}

/// The thumb is a solid pill of the theme ink over the body fill: every pixel of its core equals
/// the ink exactly (alpha 1.0, no glass tint, no vibrancy), on both Light and Dark.
#[test]
fn bl9849_solid_scrollbar_thumb_is_a_solid_theme_pill_on_both_themes() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut b = Renderer::new(200, 400);
        let body = theme.token("panel").unwrap_or(theme.panel);
        b.clear(body);
        // the pane's right edge at x=199, thumb 3 px in, like the shipped call
        draw_solid_scrollbar(&mut b, &theme, 199, 8, 380, 120, 40, 3);
        let ink = scrollbar_thumb_ink(&theme);
        // thumb_x = 199 - 3 - 4 = 192; sample the middle of the pill away from its rounded ends
        for y in [60, 100, 140] {
            for x in 192..196 {
                assert_eq!(rgb(&b, x, y), ink,
                    "{:?}: thumb pixel ({x},{y}) is not the solid ink {ink:?} — a glass or tinted thumb would fail here",
                    theme.dark);
            }
        }
        // the ink is clearly not the body fill (a thumb that vanished into the body would fail the row)
        let dist = (0..3).map(|k| ink[k].abs_diff(body[k])).max().unwrap();
        assert!(dist >= 40, "{:?}: the thumb ink {:?} is too close to the body {:?}", theme.dark, ink, body);
    }
}

/// Separators vs scroll tracks: the thumb's ink and geometry differ from the one separator ink both
/// in colour (50 % toward the text colour vs the quiet 35 % border mix) and in shape (a 4 px pill vs
/// a 1 px rule), so a review can tell them apart at a glance.
#[test]
fn bl9849_scroll_thumb_and_separator_rule_are_visibly_different() {
    let theme = Theme::dark();
    let mut b = Renderer::new(200, 200);
    let body = theme.token("panel").unwrap_or(theme.panel);
    b.clear(body);
    draw_solid_scrollbar(&mut b, &theme, 199, 8, 180, 60, 20, 3);
    let ink = scrollbar_thumb_ink(&theme);
    // the settings card divider ink (apps/settings divider_ink): mix(panel, border, 0.35)
    let border = theme.token("border").unwrap_or(theme.line);
    let divider = crate::anim::mix(body, border, 0.35);
    let d = (0..3).map(|k| ink[k].abs_diff(divider[k])).max().unwrap();
    assert!(d >= 30, "thumb {:?} and divider {:?} must not read as one ink", ink, divider);
    // shape: the thumb is 4 px wide (scan the row across the thumb), a rule is 1 px tall
    let mut wide = 0;
    for x in 188..200 {
        if rgb(&b, x, 50) != body {
            wide += 1;
        }
    }
    assert_eq!(wide, 4, "the thumb is a 4 px pill, not a hairline rule");
    // and one pixel below the pill's end there is no ink (a rule would run the full height)
    assert_eq!(rgb(&b, 193, 20 + 60 + 3), body, "the thumb ends where it ends: no full-height track");
}

/// No layout change: the drawer takes the pane edge and insets, exactly like the glass drawer it
/// replaces on the body — same signature shape, same 4 px / 2 px radius geometry.
#[test]
fn bl9849_solid_scrollbar_geometry_matches_the_glass_drawer() {
    let theme = Theme::dark();
    let body = theme.token("panel").unwrap_or(theme.panel);
    let mut a = Renderer::new(200, 400);
    a.clear(body);
    draw_solid_scrollbar(&mut a, &theme, 199, 8, 380, 120, 40, 3);
    // first and last inked rows of the pill (the rounded cap narrows the first row)
    let mut first = None;
    let mut last = None;
    for y in 0..400 {
        let inked = (192..196).any(|x| rgb(&a, x, y) != body);
        if inked {
            first.get_or_insert(y);
            last = Some(y);
        }
    }
    assert_eq!((first.unwrap(), last.unwrap()), (40, 159), "the pill spans exactly thumb_y..thumb_y+thumb_h");
}
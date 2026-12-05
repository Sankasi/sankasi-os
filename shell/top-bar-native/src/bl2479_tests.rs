//! BL2479: while Sticky Keys holds a modifier latched, the top bar shows a keyboard glyph and its name ("Shift") in the right cluster,
//! left of the clock; when nothing is latched there is no indicator. It reads out as a status.
use crate::bar::{BarLayout, ClockFormat, Element};

fn layout(sticky: &str) -> BarLayout {
    let mut l = BarLayout::default();
    l.sticky = sticky.to_string();
    l.compute(1280.0, 28.0, &[], "Sankasi OS", &|s| s.len() as f32 * 7.0, 0, "", &[], ClockFormat::TwentyFour);
    l
}

fn indicator(l: &BarLayout) -> Option<(f32, f32, String)> {
    l.elements.iter().find_map(|(e, x, _, w)| if let Element::StickyKeys(names) = e { Some((*x, *w, names.clone())) } else { None })
}

#[test]
fn bl2479_a_latched_shift_shows_the_keyboard_indicator_with_its_name_between_its_release_and_the_next_key() {
    let none = layout("");
    assert!(indicator(&none).is_none(), "nothing latched: no indicator");
    let shift = layout("Shift");
    let (x, w, names) = indicator(&shift).expect("Shift latched: the indicator");
    assert_eq!(names, "Shift");
    assert!(w >= 22.0 + 5.0 * 7.0, "the glyph, its gap and the name fit: {w}");
    // it sits left of the clock and the other status items, never overlapping the clock
    let clock = shift.elements.iter().find_map(|(e, x, _, w)| matches!(e, Element::DateTime(_)).then_some((*x, *w))).unwrap();
    assert!(x + w <= clock.0 + 0.5, "left of the clock: indicator {x}+{w}, clock {}", clock.0);
    // used by the next key: gone again, and the clock has not moved
    let after = layout("");
    let clock_after = after.elements.iter().find_map(|(e, x, _, w)| matches!(e, Element::DateTime(_)).then_some((*x, *w))).unwrap();
    assert_eq!(clock, clock_after, "the clock is anchored: the indicator never moves it");
    // two latched modifiers are one indicator
    assert_eq!(indicator(&layout("Ctrl+Shift")).unwrap().2, "Ctrl+Shift");
}

#[test]
fn bl2479_the_indicator_is_named_for_assistive_technology_and_is_not_a_button() {
    let e = Element::StickyKeys("Shift".into());
    let (role, name) = crate::a11y::describe(&e).expect("it is announced");
    assert_eq!(name, "Sticky keys: Shift latched");
    assert_eq!(format!("{role:?}"), "Status");
    assert_eq!(e.tooltip_label(), "Sticky keys: Shift latched");
}

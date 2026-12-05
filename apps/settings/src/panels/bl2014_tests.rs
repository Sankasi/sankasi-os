//! BL2014: with no input selected the Sound pane's input group draws no slider, track or meter line (nothing is laid out for them)
//! and its one active control is "Choose input device"; with a Ready input the slider and the meter are drawn. Through the real
//! pane painter, at the layout the fake PipeWire's device sets give.
use super::*;
use crate::sound::{FakePipeWire, InputAvailability, SoundState};

fn fake_state(n: usize, default: bool) -> SoundState {
    let mut s = FakePipeWire::new().get_state();
    s.inputs.truncate(n);
    for (i, d) in s.inputs.iter_mut().enumerate() {
        d.is_default = default && i == 0;
    }
    s.default_input = if default { s.inputs.first().map(|d| d.id.clone()) } else { None };
    s
}

struct Frame {
    px: Renderer,
    items: Vec<SoundItem>,
}

fn render(state: &SoundState) -> Frame {
    SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut px = Renderer::new(900, 1500);
    px.clear(theme.bg);
    hits::clear();
    draw_sound_state(&mut px, &theme, &mut font, 272, 60, 596, state);
    let items = SOUND_LAYOUT.with(|l| l.borrow().clone());
    Frame { px, items }
}

fn pixel(f: &Frame, x: i32, y: i32) -> u32 {
    let (w, _) = f.px.size();
    f.px.pixels()[y as usize * w as usize + x as usize]
}

/// Pixels in the rectangle that differ from the card colour (sampled at the group's bottom padding, which holds nothing).
fn ink(f: &Frame, rect: (i32, i32, i32, i32)) -> usize {
    let card = f.items.iter().find_map(|i| match i { SoundItem::Card(n, x, y, w, h) if n == "input" => Some((*x, *y, *w, *h)), _ => None }).unwrap();
    let reference = pixel(f, card.0 + card.2 / 2, card.1 + card.3 - 4);
    let mut n = 0;
    for y in rect.1..rect.1 + rect.3 {
        for x in rect.0..rect.0 + rect.2 {
            n += usize::from(pixel(f, x, y) != reference);
        }
    }
    n
}

fn meter_rect_of(ready: &Frame) -> (i32, i32, i32, i32) {
    let (x, y, w) = ready.items.iter().find_map(|i| match i { SoundItem::MeterBar(x, y, w) => Some((*x, *y, *w)), _ => None }).expect("a Ready input lays the meter out");
    (x, y, w, 6)
}

#[test]
fn bl2014_no_input_selected_draws_no_meter_track_or_remnant_and_offers_choose_input_device() {
    let ready_state = fake_state(2, true);
    assert_eq!(ready_state.input_availability(), InputAvailability::Ready);
    let ready = render(&ready_state);
    let meter = meter_rect_of(&ready);
    assert!(ink(&ready, meter) > 100, "Ready draws the meter bar");

    let none_selected = fake_state(2, false);
    assert_eq!(none_selected.input_availability(), InputAvailability::NoneSelected);
    let f = render(&none_selected);
    // the meter is not laid out, and nothing is painted where it would be
    assert!(!f.items.iter().any(|i| matches!(i, SoundItem::MeterBar(..))), "no meter bar is laid out");
    assert_eq!(ink(&f, (meter.0, meter.1 - 1, meter.2, 8)), 0, "no meter line or remnant in the meter rectangle");
    // no slider track either: beside the recovery button, along the row where the track would be
    let (sx, sy, sw) = f.items.iter().find_map(|i| match i { SoundItem::Slider(n, x, y, w) if n == "input" => Some((*x, *y, *w)), _ => None }).unwrap();
    assert_eq!(ink(&f, (sx + 200, sy - 4, sw - 200, 8)), 0, "no slider track remnant");
    // the recovery action exists and is the only active control of the group
    assert!(f.items.iter().any(|i| matches!(i, SoundItem::Action(label, ..) if label == "Choose input device")));
    let first = none_selected.capture_sources()[0].id.clone();
    let hit_acts: Vec<Act> = hits::all().iter().map(|h| h.act.clone()).collect();
    assert!(hit_acts.contains(&Act::ChooseInputDevice(first)), "the action selects the first capture source");
    assert!(!hit_acts.iter().any(|a| matches!(a, Act::InputVolume { .. })), "no volume control is active");
    // helper text says why
    assert!(f.items.iter().any(|i| matches!(i, SoundItem::Helper(n, _, t) if n == "input" && t == "No input device selected")));

    // Ready has no recovery action
    assert!(!ready.items.iter().any(|i| matches!(i, SoundItem::Action(label, ..) if label == "Choose input device")), "a Ready input has no recovery action (the output rows' test-tone buttons are another control)");
}

#[test]
fn bl2014_with_no_input_device_at_all_nothing_is_drawn_for_the_meter_and_there_is_nothing_to_choose() {
    let none = fake_state(0, false);
    assert_eq!(none.input_availability(), InputAvailability::None);
    let f = render(&none);
    // where the meter bar would sit: the bottom of the group's card, SOUND_PAD above its edge
    let (cx, cy, cw, ch) = f.items.iter().find_map(|i| match i { SoundItem::Card(n, x, y, w, h) if n == "input" => Some((*x, *y, *w, *h)), _ => None }).unwrap();
    let bar_y = cy + ch - SOUND_PAD - 6;
    assert_eq!(ink(&f, (cx + SOUND_PAD, bar_y - 1, cw.min(400) - 2 * SOUND_PAD, 8)), 0);
    assert!(!f.items.iter().any(|i| matches!(i, SoundItem::Action(label, ..) if label == "Choose input device") || matches!(i, SoundItem::MeterBar(..))));
}

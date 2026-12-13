//! BL4889: the Sound pane draws a live output level meter beside the master
//! volume slider when a sink exists, and nothing where it would sit when none
//! does. Through the real pane painter, at the fake PipeWire's device set.
use super::*;
use crate::sound::{FakePipeWire, SoundState};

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

fn fake_state() -> (SoundState, SoundState) {
    let with = FakePipeWire::new().get_state();
    let mut without = with.clone();
    without.outputs.clear();
    without.default_output = None;
    (with, without)
}

#[test]
fn bl4889_output_meter_is_laid_out_beside_the_master_slider_when_a_sink_exists() {
    let (state, _) = fake_state();
    assert!(state.default_output.is_some());
    let f = render(&state);
    let (sx, sy, sw) = f.items.iter().find_map(|i| match i {
        SoundItem::Slider(n, x, y, w) if n == "volume" => Some((*x, *y, *w)),
        _ => None,
    }).expect("master slider");
    let (mx, my, mw) = f.items.iter().find_map(|i| match i {
        SoundItem::OutputMeterBar(x, y, w) => Some((*x, *y, *w)),
        _ => None,
    }).expect("the output meter is laid out");
    // beside the slider, not over it: it starts after the track ends
    // BL9005: BL5420 / BL5298 (newer than BL4889 / BL5081): the meter is on its own row BELOW the slider, in the card, under the thumb
    assert!(my >= sy + 8 && mx >= sx - 40 && mx < sx + sw, "meter sits on its own row under the master track: meter ({mx},{my}) track ({sx},{sy},{sw})");
    assert_eq!(mw, 80, "BL5081: a large readable live meter, not a 24 px sliver");
    // it is painted: the bar's background differs from the card behind it
    let (w, _) = f.px.size();
    let at = |x: i32, y: i32| f.px.pixels()[y as usize * w as usize + x as usize];
    let card = f.items.iter().find_map(|i| match i {
        SoundItem::Card(n, x, y, w2, h) if n == "volume" => Some((*x, *y, *w2, *h)),
        _ => None,
    }).unwrap();
    let reference = at(card.0 + card.2 / 2, card.1 + card.3 - 4);
    let drawn = at(mx + mw / 2, my + 4);
    assert_ne!(drawn, reference, "the meter bar is painted, not a gap");
}

#[test]
fn bl4889_no_output_device_draws_no_output_meter() {
    let (_, state) = fake_state();
    assert!(state.default_output.is_none());
    let f = render(&state);
    assert!(!f.items.iter().any(|i| matches!(i, SoundItem::OutputMeterBar(..))),
        "with no sink there is no output meter laid out or drawn");
}

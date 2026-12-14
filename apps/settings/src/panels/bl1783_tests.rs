//! BL1783: the Sound pane's input group never lists an output-only card as a capture source, says "no input" once, and
//! the selected output draws the shared accent marker beside its fill.
use super::*;
use crate::sound::{AppVolume, SoundDevice, SoundDirection, SoundState};

const CARD: &str = "Built-in Audio Analog Stereo";

fn output_only() -> SoundState {
    SoundState {
        volume_percent: 55,
        muted: false,
        default_output: Some("46".into()),
        default_input: None,
        outputs: vec![SoundDevice { id: "46".into(), name: CARD.into(), is_default: true, direction: SoundDirection::Output , latency_ms: 0, sample_rate: 0, port_type: crate::sound::PortType::Unknown}],
        inputs: vec![SoundDevice { id: "48".into(), name: CARD.into(), is_default: false, direction: SoundDirection::Input , latency_ms: 0, sample_rate: 0, port_type: crate::sound::PortType::Unknown}],
        input_level: 70,
        app_volumes: Vec::<AppVolume>::new(),
    discovering: false,
    }
}

fn draw() -> (Renderer, Vec<SoundItem>) {
    SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut frame = Renderer::new(900, 1500);
    frame.clear(theme.bg);
    hits::clear();
    draw_sound_state(&mut frame, &theme, &mut font, 272, 60, 596, &output_only());
    (frame, SOUND_LAYOUT.with(|l| l.borrow().clone()))
}

#[test]
fn bl1783_an_output_only_card_is_not_a_selectable_input_and_the_empty_state_shows_once() {
    crate::tenv::set_var("SANKASI_TEST_SERVICE_WPCTL", "false");
    let (_, items) = draw();
    // the input row exists as information only: no click target selects it
    assert!(!hits::all().iter().any(|h| h.act == Act::SoundDevice("48".into())), "no input row is selectable");
    // the output stays selectable
    assert!(hits::all().iter().any(|h| h.act == Act::SoundDevice("46".into())));
    // it is labelled for what it is, not named as a microphone
    let label = items.iter().find_map(|i| match i { SoundItem::Label(id, p, _) if id == "48" => Some(p.clone()), _ => None }).unwrap();
    assert_eq!(label, "Interface (no microphone connected)");
    // the empty-state text is shown exactly once
    let helpers: Vec<_> = items.iter().filter_map(|i| match i { SoundItem::Helper(_, _, t) => Some(t.as_str()), _ => None }).collect();
    assert_eq!(helpers.iter().filter(|t| **t == "No input device detected").count(), 1);
}

#[test]
fn bl1783_the_selected_output_row_draws_the_accent_marker() {
    crate::tenv::set_var("SANKASI_TEST_SERVICE_WPCTL", "false");
    let theme = Theme::dark();
    let (frame, _items) = draw();
    // the selected output row, as its click target places it
    let row = hits::all().into_iter().find(|h| h.act == Act::SoundDevice("46".into())).unwrap();
    let (cx, cy) = (row.x, row.y);
    let marker = sankasi_toolkit::controls::selection_indicator_color(&theme);
    let (pw, _) = frame.size_px();
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(x, y)| (*x as i32 - y as i32).abs() <= 24);
    // somewhere in the left 14 px of the row, mid-height, the marker colour is painted
    let y = cy + SOUND_ROW_HEIGHT as i32 / 2;
    let found = (cx + 4..cx + 18).any(|x| near(sankasi_toolkit::render::u32_to_rgb(frame.pixels()[(y as u32 * pw + x as u32) as usize]), marker));
    assert!(found, "the accent marker is drawn beside the fill");
}

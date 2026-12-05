//! BL1860: Settings > Sound decides "is there an input?" once (SoundState::input_availability), so the Input Devices list and
//! the "no input" helper line can never disagree. Device sets come from the fake PipeWire (0, 1 and 2 inputs).
use super::*;
use crate::sound::{FakePipeWire, InputAvailability, SoundDevice, SoundDirection, SoundState};

/// The fake PipeWire state with `n` capture sources (the first is the default when `default` is set).
fn fake_state(n: usize, default: bool) -> SoundState {
    let mut s = FakePipeWire::new().get_state();
    s.inputs.truncate(n);
    for (i, d) in s.inputs.iter_mut().enumerate() {
        d.is_default = default && i == 0;
    }
    s.default_input = if default { s.inputs.first().map(|d| d.id.clone()) } else { None };
    s
}

struct Seen {
    helper: String,
    input_rows: Vec<String>,
    slider_registered: bool,
}

fn draw(state: &SoundState) -> Seen {
    SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut frame = Renderer::new(900, 1500);
    frame.clear(theme.bg);
    hits::clear();
    draw_sound_state(&mut frame, &theme, &mut font, 272, 60, 596, state);
    let items = SOUND_LAYOUT.with(|l| l.borrow().clone());
    let helper = items.iter().find_map(|i| match i { SoundItem::Helper(n, _, t) if n == "input" => Some(t.clone()), _ => None }).unwrap();
    let input_rows = items.iter().filter_map(|i| match i {
        SoundItem::Device(id, _) if state.inputs.iter().any(|d| &d.id == id) => Some(id.clone()),
        _ => None,
    }).collect();
    Seen { helper, input_rows, slider_registered: hits::all().iter().any(|h| matches!(h.act, Act::InputVolume { .. })) }
}

#[test]
fn bl1860_no_inputs_lists_none_and_says_so() {
    let s = fake_state(0, false);
    assert_eq!(s.input_availability(), InputAvailability::None);
    let seen = draw(&s);
    assert!(seen.input_rows.is_empty(), "no microphone is listed");
    assert_eq!(seen.helper, "No input device detected");
    assert!(!seen.slider_registered);
}

#[test]
fn bl1860_one_input_is_listed_and_never_called_missing() {
    let s = fake_state(1, true);
    assert_eq!(s.input_availability(), InputAvailability::Ready);
    let seen = draw(&s);
    assert_eq!(seen.input_rows, ["50"]);
    assert!(!seen.helper.contains("No input"), "a listed microphone and 'no input' never appear together: {}", seen.helper);
}

#[test]
fn bl1860_two_inputs_without_a_default_say_none_selected_not_none_detected() {
    let s = fake_state(2, false);
    assert_eq!(s.input_availability(), InputAvailability::NoneSelected);
    let seen = draw(&s);
    assert_eq!(seen.input_rows, ["50", "51"], "both microphones are listed");
    assert_eq!(seen.helper, "No input device selected");
    assert!(!seen.slider_registered, "nothing to set until one is chosen");
}

#[test]
fn bl1860_two_inputs_with_a_default_are_ready() {
    let s = fake_state(2, true);
    assert_eq!(s.input_availability(), InputAvailability::Ready);
    let seen = draw(&s);
    assert_eq!(seen.input_rows.len(), 2);
    assert!(!seen.helper.contains("No input"));
}

#[test]
fn bl1860_an_output_only_interface_is_not_a_capture_source() {
    let mut s = fake_state(0, false);
    let out = s.outputs[0].clone();
    s.inputs.push(SoundDevice { id: "48".into(), name: out.name, is_default: false, direction: SoundDirection::Input , latency_ms: 0, sample_rate: 0, port_type: crate::sound::PortType::Unknown});
    assert!(s.capture_sources().is_empty());
    assert_eq!(s.input_availability(), InputAvailability::None);
}

#[test]
fn bl1860_whatever_the_device_set_the_list_and_the_helper_agree() {
    for n in 0..=2 {
        for default in [false, true] {
            let s = fake_state(n, default);
            let seen = draw(&s);
            let says_none = seen.helper.contains("No input device detected");
            assert_eq!(says_none, s.capture_sources().is_empty(), "n={n} default={default}: helper {:?}, rows {:?}", seen.helper, seen.input_rows);
        }
    }
}

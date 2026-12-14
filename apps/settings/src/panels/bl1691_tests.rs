//! BL1691: with no input source the Microphone card offers nothing to set and says so once; with one it is all live.
use super::*;
use super::SoundItem::{Helper, Slider};
use crate::sound::{AppVolume, SoundDevice, SoundDirection, SoundState};

const CARD: &str = "Built-in Audio Analog Stereo";

fn output(id: &str, name: &str) -> SoundDevice {
    SoundDevice { id: id.into(), name: name.into(), is_default: id == "46", direction: SoundDirection::Output , latency_ms: 0, sample_rate: 0, port_type: crate::sound::PortType::Unknown}
}

/// A PipeWire with an output-only card: a sink and the same interface's name in the source list, no default source.
fn output_only() -> SoundState {
    SoundState {
        volume_percent: 55,
        muted: false,
        default_output: Some("46".into()),
        default_input: None,
        outputs: vec![output("46", CARD)],
        inputs: vec![SoundDevice { id: "48".into(), name: CARD.into(), is_default: false, direction: SoundDirection::Input , latency_ms: 0, sample_rate: 0, port_type: crate::sound::PortType::Unknown}],
        input_level: 70,
        app_volumes: Vec::<AppVolume>::new(),
    discovering: false,
    }
}

fn with_microphone() -> SoundState {
    let mut s = output_only();
    s.default_input = Some("51".into());
    s.inputs.push(SoundDevice { id: "51".into(), name: "USB Microphone".into(), is_default: true, direction: SoundDirection::Input , latency_ms: 0, sample_rate: 0, port_type: crate::sound::PortType::Unknown});
    s
}

struct Drawn {
    frame: Renderer,
    items: Vec<SoundItem>,
}

fn draw(state: &SoundState) -> Drawn {
    SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut frame = Renderer::new(900, 1500);
    frame.clear(theme.bg);
    hits::clear();
    draw_sound_state(&mut frame, &theme, &mut font, 272, 60, 596, state);
    Drawn { items: SOUND_LAYOUT.with(|l| l.borrow().clone()), frame }
}

fn input_slider(d: &Drawn) -> (i32, i32, i32) {
    d.items.iter().find_map(|i| match i { Slider(n, l, cy, w) if n == "input" => Some((*l, *cy, *w)), _ => None }).unwrap()
}

fn pixel(d: &Drawn, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = d.frame.size_px();
    sankasi_toolkit::render::u32_to_rgb(d.frame.pixels()[(y as u32 * w + x as u32) as usize])
}

#[test]
fn bl1691_an_output_only_card_leaves_the_microphone_disabled_and_says_why() {
    let d = draw(&output_only());
    let theme = Theme::dark();
    // no click target, so nothing to focus with the keyboard either: the pane's focus order is built from these controls
    assert!(!hits::all().iter().any(|h| matches!(h.act, Act::InputVolume { .. })), "the input slider registers no control");
    let mut fm = sankasi_toolkit::focus::FocusManager::new();
    crate::focusnav::sync(&mut fm, &crate::state::SettingsState::new(), d.frame.size());
    assert!(!fm.accessible_nodes().iter().any(|n| fm.target_key(n.0).contains("InputVolume")), "and no focus target");
    // one explanatory line, in the helper's place
    let helpers: Vec<_> = d.items.iter().filter_map(|i| match i { Helper(_, _, t) => Some(t.as_str()), _ => None }).collect();
    assert_eq!(helpers, ["No input device detected"], "a single line says there is no input");
    // the slider is veiled: its filled part is not the accent
    let (left, cy, _) = input_slider(&d);
    let accent = theme.token("accent").unwrap();
    assert_ne!(pixel(&d, left + 40, cy), accent, "a disabled slider shows no accent fill");
    // the meter bar shows no activity: not one accent pixel in it
    let SoundItem::Card(_, cx, card_y, cw, ch) = d.items.iter().find(|i| matches!(i, SoundItem::Card(n, ..) if n == "input")).unwrap().clone() else { unreachable!() };
    let accent_pixels = (card_y..card_y + ch).flat_map(|y| (cx..cx + cw).map(move |x| (x, y))).filter(|&(x, y)| pixel(&d, x, y) == accent).count();
    assert_eq!(accent_pixels, 0, "no accent anywhere in the microphone card: neither slider fill nor meter");
}

#[test]
fn bl1691_the_listed_interface_is_labelled_as_output_only() {
    let note = |d: &Drawn, id: &str| d.items.iter().find_map(|i| match i { SoundItem::Device(i, v) if i == id => Some(v.clone()), _ => None }).unwrap();
    // an output-only card: its "input" row carries the output's name and nothing is selected as an input
    assert_eq!(note(&draw(&output_only()), "48"), "Output only");
    // the same interface when it really is the selected input: no such note
    let mut real = output_only();
    real.default_input = Some("48".into());
    real.inputs[0].is_default = true;
    assert_eq!(note(&draw(&real), "48"), "Selected");
    // a real microphone beside it is not mislabelled, and neither is the card once any input is selected
    let with_mic = draw(&with_microphone());
    assert_eq!(note(&with_mic, "51"), "Selected");
    assert_eq!(note(&with_mic, "48"), "Available");
}

#[test]
fn bl1691_with_a_microphone_everything_is_enabled() {
    let d = draw(&with_microphone());
    let theme = Theme::dark();
    assert!(hits::all().iter().any(|h| matches!(h.act, Act::InputVolume { .. })), "the input slider is a control again");
    let helpers: Vec<_> = d.items.iter().filter_map(|i| match i { Helper(_, _, t) => Some(t.as_str()), _ => None }).collect();
    // the helper line is the live meter's own caption here (its input follows the audio server once the pane polls it), not
    // the no-input message the pane writes itself when no source is selected
    assert_eq!(helpers.len(), 1);
    let (left, cy, _) = input_slider(&d);
    assert_eq!(pixel(&d, left + 40, cy), theme.token("accent").unwrap(), "the enabled slider fills with the accent up to its value");
}

//! BL2575 (docs/design/audio-usb-devices.md): the output-device rows of the volume popover on rendered frames (36 px rows, the 18 px kind
//! glyph, the name, latency and sample rate in the muted caption, the accent checkmark on the active device only), the numbers they show
//! from PipeWire's registry, the routing of a chosen device within 200 ms with the confirmation click, the auto-selection of a hotplugged
//! USB output with its toast, and the fall back to the built-in output when the selected one is unplugged.
use super::*;
use crate::audio_devices::{self, Kind, Plan};
use crate::dbus::AudioSink;
use crate::privacy::Run;

#[derive(Default)]
struct Fake {
    calls: Vec<(String, Vec<String>)>,
}
impl Run for Fake {
    fn run(&mut self, program: &str, args: &[&str]) -> Option<String> {
        self.calls.push((program.to_string(), args.iter().map(|a| a.to_string()).collect()));
        Some(String::new())
    }
}

fn sink(id: &str, name: &str, default: bool, kind: Kind, ms: f32, hz: u32) -> AudioSink {
    AudioSink { id: id.into(), name: name.into(), is_default: default, kind, latency_ms: Some(ms), rate_hz: Some(hz), usb: kind == Kind::Headphone, builtin: kind == Kind::Speaker }
}

const DUMP: &str = r#"[
  {"id": 42, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Audio/Sink", "node.name": "alsa_output.pci-0000_00_1f.3.analog-stereo", "device.bus": "pci", "node.latency": "576/48000", "audio.rate": 48000}}},
  {"id": 43, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Audio/Sink", "node.name": "bluez_output.AA", "device.bus": "bluetooth", "node.latency": "8192/44100", "audio.rate": 44100}}},
  {"id": 44, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Audio/Sink", "node.name": "alsa_output.pci-0000_01_00.1.hdmi-stereo", "device.bus": "pci", "node.latency": "384/48000", "audio.rate": 48000}}},
  {"id": 45, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Audio/Sink", "node.name": "alsa_output.usb-AudioQuest_DragonFly.analog-stereo", "device.bus": "usb", "node.latency": "384/96000", "audio.rate": 96000}}}
]"#;

#[test]
fn bl2575_the_registry_gives_each_output_its_kind_latency_and_rate() {
    let mut sinks: Vec<AudioSink> = ["42", "43", "44", "45"].iter().map(|i| AudioSink { id: (*i).into(), name: format!("Device {i}"), ..Default::default() }).collect();
    audio_devices::enrich(&mut sinks, DUMP);
    let got: Vec<(Kind, String, String, bool, bool)> = sinks.iter().map(|s| (s.kind, audio_devices::latency_text(s.latency_ms.unwrap()), audio_devices::rate_text(s.rate_hz.unwrap()), s.usb, s.builtin)).collect();
    assert_eq!(got[0], (Kind::Speaker, "12 ms".into(), "48.0 kHz".into(), false, true));
    assert_eq!(got[1], (Kind::Bluetooth, "186 ms".into(), "44.1 kHz".into(), false, false));
    assert_eq!(got[2], (Kind::Display, "8 ms".into(), "48.0 kHz".into(), false, false));
    assert_eq!(got[3], (Kind::Headphone, "4 ms".into(), "96.0 kHz".into(), true, false));
}

#[test]
fn bl2575_a_chosen_output_is_routed_with_its_click_well_within_200_ms() {
    let mut run = Fake::default();
    let mut clicks = 0;
    let took = audio_devices::route(&mut run, "45", &mut || clicks += 1).unwrap();
    assert_eq!(run.calls, vec![("wpctl".to_string(), vec!["set-default".to_string(), "45".to_string()])]);
    assert_eq!(clicks, 1, "the confirmation click plays once, after the switch");
    assert!(took < std::time::Duration::from_millis(200), "routing took {took:?}");
}

#[test]
fn bl2575_a_hotplugged_usb_output_is_selected_with_a_toast_and_its_loss_falls_back_to_the_built_in_one() {
    let builtin = sink("42", "Built-in Speakers", true, Kind::Speaker, 12.0, 48000);
    let dac = AudioSink { is_default: false, ..sink("45", "AudioQuest DragonFly", false, Kind::Headphone, 4.0, 96000) };
    // plugged in: selected, named in the toast
    let plan = audio_devices::plan(&[builtin.clone()], &[builtin.clone(), dac.clone()]).expect("a new USB output is selected");
    assert_eq!(plan, Plan { id: "45".into(), name: "AudioQuest DragonFly".into() });
    let mut run = Fake::default();
    audio_devices::apply(&mut run, &plan, &mut || {}).unwrap();
    assert_eq!(run.calls[0].1, ["set-default", "45"]);
    let toast = &run.calls[1];
    assert_eq!(toast.0, "busctl");
    assert!(toast.1.contains(&"Audio output changed to AudioQuest DragonFly".to_string()), "{:?}", toast.1);
    // unplugged while selected: back to the built-in output
    let selected = AudioSink { is_default: true, ..dac.clone() };
    let plan = audio_devices::plan(&[AudioSink { is_default: false, ..builtin.clone() }, selected], &[AudioSink { is_default: false, ..builtin.clone() }]).expect("falls back");
    assert_eq!(plan.id, "42");
    // nothing new, nothing lost: nothing to do; and a first look (no previous list) decides nothing
    assert_eq!(audio_devices::plan(&[builtin.clone()], &[builtin.clone()]), None);
    assert_eq!(audio_devices::plan(&[], &[builtin, dac]), None);
}

fn row_pixmap(sinks: &[AudioSink], scale: f32) -> (Pixmap, sankasi_ui::theme::Theme) {
    let theme = sankasi_ui::theme::Theme::dark();
    let w = 320.0;
    let mut pm = Pixmap::new((w * scale) as u32, (36.0 * sinks.len() as f32 * scale) as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    for (i, s) in sinks.iter().enumerate() {
        draw_output_device_row(&mut pm, &mut text, &theme, 0.0, 36.0 * i as f32, w, s, scale);
    }
    (pm, theme)
}

fn ink(pm: &Pixmap, scale: f32, x0: f32, y0: f32, x1: f32, y1: f32, colour: [u8; 3], tol: u8) -> usize {
    let mut n = 0;
    for y in (y0 * scale) as u32..((y1 * scale) as u32).min(pm.height()) {
        for x in (x0 * scale) as u32..((x1 * scale) as u32).min(pm.width()) {
            let p = pm.pixel(x, y).unwrap().demultiply();
            if p.alpha() > 200 && [p.red(), p.green(), p.blue()].iter().zip(colour).all(|(a, b)| a.abs_diff(b) <= tol) {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn bl2575_the_rows_draw_glyph_name_latency_rate_and_the_accent_checkmark_on_the_active_one_only() {
    let sinks = vec![
        sink("42", "Built-in Speakers", true, Kind::Speaker, 12.0, 48000),
        sink("43", "WH-1000XM5", false, Kind::Bluetooth, 186.0, 44100),
        sink("45", "AudioQuest DragonFly", false, Kind::Headphone, 4.0, 96000),
    ];
    for scale in [1.0f32, 2.0] {
        let (pm, theme) = row_pixmap(&sinks, scale);
        let blank = |x0: f32, x1: f32, row: usize| {
            let (y0, y1) = (36.0 * row as f32, 36.0 * (row + 1) as f32);
            let bg = if row == 0 { theme.token("selected").unwrap_or(theme.hover) } else { theme.panel };
            let mut n = 0;
            for y in (y0 * scale) as u32..(y1 * scale) as u32 {
                for x in (x0 * scale) as u32..(x1 * scale) as u32 {
                    let p = pm.pixel(x, y).unwrap().demultiply();
                    if [p.red(), p.green(), p.blue()].iter().zip(bg).any(|(a, b)| a.abs_diff(b) > 40) {
                        n += 1;
                    }
                }
            }
            n
        };
        for row in 0..3 {
            assert!(blank(12.0, 30.0, row) > (20.0 * scale * scale) as usize, "row {row} @{scale}x: the 18 px glyph");
            assert!(blank(38.0, 140.0, row) > (60.0 * scale * scale) as usize, "row {row}: the name");
            assert!(blank(170.0, 280.0, row) > (30.0 * scale * scale) as usize, "row {row}: latency and rate");
        }
        // the checkmark slot (x 290..308): accent on the active row only
        let accent = theme.accent;
        assert!(ink(&pm, scale, 290.0, 0.0, 308.0, 36.0, accent, 24) > (10.0 * scale * scale) as usize, "@{scale}x: accent check on the active row");
        assert_eq!(ink(&pm, scale, 290.0, 36.0, 308.0, 108.0, accent, 24), 0, "no check on the others");
        // the active row has the selected surface and the narrow accent marker, the others the panel
        assert!(ink(&pm, scale, 2.0, 10.0, 5.0, 26.0, accent, 8) > (20.0 * scale * scale) as usize, "the narrow accent marker");
        let sel = theme.token("selected").unwrap_or(theme.hover);
        assert!(ink(&pm, scale, 200.0, 2.0, 240.0, 6.0, sel, 2) > (100.0 * scale * scale) as usize, "the selected surface");
        assert_eq!(ink(&pm, scale, 200.0, 38.0, 240.0, 42.0, sel, 2), if sel == theme.panel { 160 * (scale * scale) as usize } else { 0 }, "an inactive row is the panel");
    }
}

#[test]
fn bl2575_each_kind_has_its_own_glyph_and_a_long_name_is_cut_before_the_numbers() {
    let kinds = [Kind::Speaker, Kind::Bluetooth, Kind::Display, Kind::Headphone];
    let mut shapes: Vec<Vec<u8>> = vec![];
    for k in kinds {
        let (pm, _) = row_pixmap(&[sink("1", "x", false, k, 5.0, 48000)], 1.0);
        let a: Vec<u8> = (0..36u32).flat_map(|y| (10..30u32).map(move |x| (x, y))).map(|(x, y)| pm.pixel(x, y).unwrap().red()).collect(); // the background is opaque: the glyph is the red channel's difference
        let before = a.clone();
        assert!(!shapes.contains(&before), "{k:?} must not share a glyph");
        shapes.push(before);
    }
    // a very long name is cut with an ellipsis and stays clear of the latency column
    let long = sink("1", "A Very Long Audio Interface Name That Cannot Fit In The Row At All", false, Kind::Headphone, 4.0, 96000);
    let (pm, theme) = row_pixmap(&[long], 1.0);
    let latency_left = {
        let mut t = crate::text::TextRenderer::new(12.0);
        let w: f32 = |s: &str, t: &mut crate::text::TextRenderer| -> f32 { t.shape_figures_weight(s, cosmic_text::Weight::NORMAL).iter().map(|g| g.w).sum() }("96.0 kHz", &mut t);
        let l: f32 = t.shape_figures_weight("4 ms", cosmic_text::Weight::NORMAL).iter().map(|g| g.w).sum();
        let (rate_right, _, _) = device_row_columns(320.0);
        rate_right - w - 8.0 - l
    };
    // nothing of the name is drawn in the 8 px before the latency
    assert_eq!(ink(&pm, 1.0, latency_left - 8.0, 0.0, latency_left - 1.0, 36.0, theme.fg, 30), 0, "the name stops before the numbers");
}

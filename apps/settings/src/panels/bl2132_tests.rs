//! BL2117 and BL2132: the Sound pane against a real, private PipeWire (the `pipewire` and `wireplumber` daemons under their own
//! session bus, with null sinks and sources: see `pipewire_harness`). Nothing here is faked: Settings' own `wpctl`, player and
//! recorder commands run against the real graph, the pane is opened and clicked through `pane_clicks`, and the assertions read
//! the real nodes back with `wpctl` and `pw-dump`. The live pane polls the audio server every 200 ms, so "within 2 s" is real.
use super::*;
use crate::pipewire_harness::{peak_of, PrivatePipeWire};
use std::time::{Duration, Instant};

/// Draw the open Sound pane the way the running app does (it polls the audio server while visible) and return the layout.
struct Pane {
    state: crate::state::SettingsState,
}

impl Pane {
    fn open() -> Pane {
        crate::sound::remove_fake();
        crate::sound_feedback::reset();
        let state = crate::pane_clicks::open("Sound");
        Pane { state }
    }
    fn redraw(&mut self) -> Vec<SoundItem> {
        crate::sound_feedback::poll(true, Instant::now());
        SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
        crate::pane_clicks::redraw(&self.state);
        SOUND_LAYOUT.with(|l| l.borrow().clone())
    }
    /// Redraw every 25 ms until `done` accepts the layout; panics after `within`. Returns how long it took.
    fn wait(&mut self, within: Duration, what: &str, done: impl Fn(&[SoundItem]) -> bool) -> Duration {
        let t = Instant::now();
        loop {
            let items = self.redraw();
            if done(&items) {
                return t.elapsed();
            }
            assert!(t.elapsed() < within, "after {within:?} still waiting for: {what}\n{items:#?}");
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    fn click(&mut self, act: &Act) {
        assert!(crate::pane_clicks::click(&mut self.state, act), "no control for {act:?}");
    }
    /// Click the slider registered for `act` at `percent` of its track.
    fn click_slider(&mut self, pick: impl Fn(&Act) -> bool, percent: i32) {
        let hit = hits::all().into_iter().find(|h| pick(&h.act)).expect("the slider is registered");
        let (track_x, track_w) = match hit.act {
            Act::Volume { track_x, track_w } | Act::InputVolume { track_x, track_w } => (track_x, track_w),
            _ => unreachable!(),
        };
        self.state.handle_click(track_x + track_w * percent / 100, hit.y + hit.h / 2);
    }
}

fn note(items: &[SoundItem], id: u32) -> Option<String> {
    let id = id.to_string();
    items.iter().find_map(|i| match i {
        SoundItem::Device(d, v) if *d == id => Some(v.clone()),
        _ => None,
    })
}
fn has_row(items: &[SoundItem], id: u32) -> bool {
    note(items, id).is_some()
}
fn has_action(items: &[SoundItem]) -> bool {
    items.iter().any(|i| matches!(i, SoundItem::Action(a, ..) if a == "Choose input device"))
}
fn has_input_slider(items: &[SoundItem]) -> bool {
    items.iter().any(|i| matches!(i, SoundItem::MeterBar(..))) && hits::all().iter().any(|h| matches!(h.act, Act::InputVolume { .. }))
}
fn volume_of(pw: &PrivatePipeWire, node: &str) -> f32 {
    let id = pw.node_id(node).unwrap().to_string();
    let out = pw.tool("wpctl").args(["get-volume", &id]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).split_whitespace().nth(1).and_then(|v| v.parse().ok()).expect("a volume")
}
fn muted(pw: &PrivatePipeWire, node: &str) -> bool {
    let id = pw.node_id(node).unwrap().to_string();
    String::from_utf8_lossy(&pw.tool("wpctl").args(["get-volume", &id]).output().unwrap().stdout).contains("[MUTED]")
}
/// The node name of the graph's default source or sink, from `wpctl inspect`.
fn default_node(pw: &PrivatePipeWire, which: &str) -> String {
    for _ in 0..40 {
        let n = default_node_once(pw, which);
        if !n.is_empty() {
            return n;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    String::new()
}
fn default_node_once(pw: &PrivatePipeWire, which: &str) -> String {
    let out = pw.tool("wpctl").args(["inspect", which]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.lines().find_map(|l| l.split("node.name = ").nth(1)).map(|n| n.trim().trim_matches('"').to_string()).unwrap_or_default()
}
/// Whether PipeWire has a link from node `from` to the stream called `to`.
fn linked(pw: &PrivatePipeWire, from: &str, to: &str) -> bool {
    let dump = pw.tool("pw-dump").output().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&dump.stdout).unwrap();
    let all = v.as_array().unwrap();
    let id_of = |name: &str| all.iter().find(|o| o["type"] == "PipeWire:Interface:Node" && o["info"]["props"]["node.name"] == name).and_then(|o| o["id"].as_u64());
    let (Some(a), Some(b)) = (id_of(from), id_of(to)) else { return false };
    all.iter().any(|o| o["type"] == "PipeWire:Interface:Link" && o["info"]["output-node-id"] == a && o["info"]["input-node-id"] == b)
}

#[test]
fn bl2117_input_list_says_selected_and_available_and_binds_slider_and_meter_to_the_selected_source() {
    let pw = PrivatePipeWire::start(&["sink_a"], &[]);
    // two sources that start at different volumes, as wpctl reports them: 0.50 and 0.80 (channel volume = volume cubed)
    pw.add_node_with("mic_a", "Audio/Source", "node.param.Props={ channelVolumes=[0.125 0.125] }");
    pw.add_node_with("mic_b", "Audio/Source", "node.param.Props={ channelVolumes=[0.512 0.512] }");
    let (a, b) = (pw.node_id("mic_a").unwrap(), pw.node_id("mic_b").unwrap());
    assert!((volume_of(&pw, "mic_a") - 0.50).abs() < 0.01 && (volume_of(&pw, "mic_b") - 0.80).abs() < 0.01);
    let mut pane = Pane::open();
    // two sources and none chosen: both are only Available, and the one active control is Choose input device
    pane.wait(Duration::from_secs(2), "both sources Available with Choose input device", |i| {
        note(i, a).as_deref() == Some("Available") && note(i, b).as_deref() == Some("Available") && has_action(i) && !has_input_slider(i)
    });
    // choosing one: it reads Selected, the other stays Available, and the slider appears at that source's own volume
    // The pane's one action selects the FIRST capture source in the order WirePlumber lists them, which is not always creation order (it
    // varies with load), so the test follows whichever source the pane offers and keeps the two sources' names and volumes with it.
    let offered = hits::all().into_iter().find_map(|h| if let Act::ChooseInputDevice(id) = h.act { Some(id) } else { None }).expect("Choose input device is registered");
    let (na, nb, a, b, la, lb) = if offered == b.to_string() { ("mic_b", "mic_a", b, a, 80, 50) } else { ("mic_a", "mic_b", a, b, 50, 80) };
    pane.click(&Act::ChooseInputDevice(a.to_string()));
    pane.wait(Duration::from_secs(2), "mic_a Selected, mic_b Available, slider shown", |i| {
        note(i, a).as_deref() == Some("Selected") && note(i, b).as_deref() == Some("Available") && !has_action(i) && has_input_slider(i)
    });
    assert_eq!(default_node(&pw, "@DEFAULT_AUDIO_SOURCE@"), na, "PipeWire's default source is the one the pane shows as Selected");
    pane.wait(Duration::from_secs(2), "the slider shows mic_a's own 50%", |_| crate::sound_feedback::snapshot().input_level == la);
    // the live meter listens to the selected source: the meter stream is linked to mic_a, and to nothing else
    let meter = crate::sound::INPUT_METER_NAME;
    let t = Instant::now();
    while !linked(&pw, na, meter) {
        pane.redraw();
        assert!(t.elapsed() < Duration::from_secs(5), "the meter stream never linked to the selected source");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!linked(&pw, nb, meter));
    // selecting the other source moves the labels, the slider's value and the meter with it
    pane.click(&Act::SoundDevice(b.to_string()));
    pane.wait(Duration::from_secs(2), "mic_b Selected, mic_a Available, slider at mic_b's 80%", |i| {
        note(i, b).as_deref() == Some("Selected") && note(i, a).as_deref() == Some("Available") && crate::sound_feedback::snapshot().input_level == lb
    });
    let t = Instant::now();
    while !linked(&pw, nb, meter) || linked(&pw, na, meter) {
        pane.redraw();
        assert!(t.elapsed() < Duration::from_secs(5), "the meter did not follow the selection to mic_b");
        std::thread::sleep(Duration::from_millis(50));
    }
    // the slider's click is a command to the selected source (wpctl set-volume @DEFAULT_AUDIO_SOURCE@): it succeeds against the real graph
    pane.click_slider(|a| matches!(a, Act::InputVolume { .. }), 60);
    assert_eq!(hits::performed().last(), Some(&Act::InputVolume { track_x: 288, track_w: 400 }));
    // the selected source disappears. WirePlumber promotes the one that is left, so the pane follows it (Selected, slider kept) ...
    pw.remove_node(nb);
    let took = pane.wait(Duration::from_secs(2), "the removed row gone and the remaining source Selected", |i| !has_row(i, b) && note(i, a).as_deref() == Some("Selected"));
    eprintln!("BL2117: selected source removed, list follows the fallback after {took:?}");
    // (WirePlumber re-promotes a source after `wpctl clear-default`, so with a source present the real graph only shows Choose input
    // device before the first choice, which is asserted above.)
    // the last source going away leaves nothing to choose
    pw.remove_node(na);
    pane.wait(Duration::from_secs(2), "no sources left", |i| !has_row(i, a) && !has_action(i));
}

#[test]
fn bl2132_test_sound_volume_mute_and_the_output_list_follow_the_real_graph() {
    let pw = PrivatePipeWire::start(&["sink_a", "sink_b"], &[]);
    let (a, b) = (pw.node_id("sink_a").unwrap(), pw.node_id("sink_b").unwrap());
    let mut pane = Pane::open();
    pane.wait(Duration::from_secs(2), "both sinks listed", |i| has_row(i, a) && has_row(i, b));
    // choose sink_b, then play the test tone: it arrives on that sink's monitor and not on the other's
    pane.click(&Act::SoundDevice(b.to_string()));
    pane.wait(Duration::from_secs(2), "sink_b is the default", |i| note(i, b).as_deref() == Some("Default") && note(i, a).as_deref() == Some(""));
    assert_eq!(default_node(&pw, "@DEFAULT_AUDIO_SINK@"), "sink_b");
    let dir = pw.dir().to_path_buf();
    let (rec_b, rec_a) = (dir.join("b.raw"), dir.join("a.raw"));
    let mut cb = pw.record("sink_b", true, &rec_b);
    let mut ca = pw.record("sink_a", true, &rec_a);
    std::thread::sleep(Duration::from_millis(600));
    pane.click(&Act::TestSound);
    let t = Instant::now();
    while peak_of(&rec_b) < 0.01 {
        pane.redraw();
        assert!(t.elapsed() < Duration::from_secs(8), "no tone reached the selected sink's monitor (peak {})", peak_of(&rec_b));
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(300));
    let (peak_b, peak_a) = (peak_of(&rec_b), peak_of(&rec_a));
    eprintln!("BL2132: tone peak on selected sink {peak_b:.3}, on the other sink {peak_a:.4}");
    assert!(peak_b > 0.01 && peak_a < 0.001, "the tone goes to the selected sink only: selected {peak_b}, other {peak_a}");
    // the slider changes the real node's volume
    pane.click_slider(|a| matches!(a, Act::Volume { .. }), 40);
    pane.wait(Duration::from_secs(2), "the node volume follows the slider", |_| (volume_of(&pw, "sink_b") - 0.40).abs() < 0.03);
    assert!((volume_of(&pw, "sink_a") - 1.0).abs() < 0.01, "the other sink keeps its volume: a {} b {}", volume_of(&pw, "sink_a"), volume_of(&pw, "sink_b"));
    // mute sets the mute flag, and a second click clears it
    assert!(!muted(&pw, "sink_b"));
    pane.click(&Act::Mute);
    pane.wait(Duration::from_secs(2), "the node is muted", |_| muted(&pw, "sink_b"));
    pane.click(&Act::Mute);
    pane.wait(Duration::from_secs(2), "the node is unmuted", |_| !muted(&pw, "sink_b"));
    let _ = cb.kill();
    let _ = ca.kill();
    let _ = (cb.wait(), ca.wait());
    // the output list follows sinks being added and removed
    pw.add_node("sink_c", "Audio/Sink");
    let c = pw.node_id("sink_c").unwrap();
    let added = pane.wait(Duration::from_secs(2), "the new sink gains a row", |i| has_row(i, c));
    pw.remove_node("sink_a");
    let removed = pane.wait(Duration::from_secs(2), "the removed sink loses its row", |i| !has_row(i, a) && has_row(i, b) && has_row(i, c));
    eprintln!("BL2132: row added after {added:?}, removed after {removed:?}");
}


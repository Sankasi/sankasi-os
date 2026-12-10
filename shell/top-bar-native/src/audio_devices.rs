//! BL2575 (docs/design/audio-usb-devices.md): the output devices the volume popover lists, with their latency and sample rate, the
//! routing of a chosen device (within 200 ms, with an audible click at the new device), the auto-selection of a hotplugged USB
//! device with its toast, and the fall back to the built-in output when the selected one goes. All commands go through [`Run`], so a
//! test puts a fake `wpctl`, `pw-dump` and `busctl` behind the real code.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::dbus::AudioSink;
use crate::privacy::Run;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The kind of an output, which picks its glyph (spec: speaker, bluetooth, display, headphone).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Speaker,
    Bluetooth,
    Display,
    Headphone,
}

impl Kind {
    /// The name in the bar's own vector set.
    pub fn glyph(self) -> &'static str {
        match self {
            Kind::Speaker => "speaker",
            Kind::Bluetooth => "bluetooth",
            Kind::Display => "display",
            Kind::Headphone => "headphones",
        }
    }
}

/// `256/48000` (PipeWire's `node.latency`: frames over rate) as milliseconds.
pub fn latency_ms(node_latency: &str) -> Option<f32> {
    let (frames, rate) = node_latency.split_once('/')?;
    let (frames, rate): (f32, f32) = (frames.trim().parse().ok()?, rate.trim().parse().ok()?);
    (rate > 0.0).then(|| frames / rate * 1000.0)
}

/// The latency as the row shows it: `12 ms` (whole milliseconds, at least 1).
pub fn latency_text(ms: f32) -> String {
    format!("{} ms", ms.round().max(1.0) as u32)
}

/// The sample rate as the row shows it: `48.0 kHz`, `44.1 kHz`, `96.0 kHz`.
pub fn rate_text(hz: u32) -> String {
    format!("{:.1} kHz", hz as f32 / 1000.0)
}

fn rate_of(props: &serde_json::Value) -> Option<u32> {
    let num = |k: &str| props[k].as_u64().or_else(|| props[k].as_str().and_then(|s| s.parse().ok())).map(|v| v as u32);
    num("audio.rate").or_else(|| num("clock.rate")).or_else(|| props["node.rate"].as_str().and_then(|s| s.split_once('/')).and_then(|(_, r)| r.parse().ok()))
        .or_else(|| props["node.latency"].as_str().and_then(|s| s.split_once('/')).and_then(|(_, r)| r.parse().ok()))
}

fn classify(props: &serde_json::Value) -> (Kind, bool, bool) {
    let s = |k: &str| props[k].as_str().unwrap_or("").to_lowercase();
    let (bus, form, name, path) = (s("device.bus"), s("device.form-factor"), s("node.name"), s("api.alsa.path"));
    let hdmi = name.contains("hdmi") || name.contains("displayport") || path.starts_with("hdmi") || form == "monitor" || form == "tv";
    let usb = bus == "usb";
    let kind = if bus == "bluetooth" {
        Kind::Bluetooth
    } else if hdmi {
        Kind::Display
    } else if usb || matches!(form.as_str(), "headphone" | "headset" | "hands-free" | "handsfree") {
        Kind::Headphone
    } else {
        Kind::Speaker
    };
    let builtin = !usb && bus != "bluetooth" && !hdmi;
    (kind, usb, builtin)
}

/// Fill in the latency, sample rate and kind of `sinks` (matched by PipeWire node id) from `pw-dump` output.
pub fn enrich(sinks: &mut [AudioSink], pw_dump: &str) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(pw_dump) else { return };
    for o in v.as_array().into_iter().flatten() {
        if o["type"] != "PipeWire:Interface:Node" {
            continue;
        }
        let Some(id) = o["id"].as_u64().map(|i| i.to_string()) else { continue };
        let Some(sink) = sinks.iter_mut().find(|s| s.id == id) else { continue };
        let props = &o["info"]["props"];
        sink.latency_ms = props["node.latency"].as_str().and_then(latency_ms);
        sink.rate_hz = rate_of(props);
        let (kind, usb, builtin) = classify(props);
        sink.kind = kind;
        sink.usb = usb;
        sink.builtin = builtin;
    }
}

/// What to do about a change in the outputs: select `id` and tell the person it is `name`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub id: String,
    pub name: String,
}

/// A USB output that was not there before is selected; when the output that was selected is gone and the default is not the
/// built-in, the built-in one is (the first listed when none says it is built in).
pub fn plan(prev: &[AudioSink], now: &[AudioSink]) -> Option<Plan> {
    if prev.is_empty() {
        return None;
    }
    if let Some(s) = now.iter().find(|s| s.usb && !prev.iter().any(|p| p.id == s.id)) {
        return Some(Plan { id: s.id.clone(), name: s.name.clone() });
    }
    let gone = prev.iter().find(|p| p.is_default).is_some_and(|p| !now.iter().any(|s| s.id == p.id));
    if gone {
        let target = now.iter().find(|s| s.builtin).or_else(|| now.first())?;
        if !target.is_default {
            return Some(Plan { id: target.id.clone(), name: target.name.clone() });
        }
    }
    None
}

/// Route the audio to `id`: make it the default (WirePlumber moves the playing streams), then `click` plays the confirmation sound,
/// which goes to the new default. Returns how long that took.
pub fn route(run: &mut dyn Run, id: &str, click: &mut dyn FnMut()) -> Result<Duration, String> {
    let t0 = Instant::now();
    run.run("wpctl", &["set-default", id]).ok_or_else(|| format!("wpctl set-default {id} failed"))?;
    click();
    Ok(t0.elapsed())
}

/// The toast: "Audio output changed to <name>" on the notification service (transient: it goes by itself in 4 s).
pub fn toast(run: &mut dyn Run, name: &str) {
    let summary = format!("Audio output changed to {name}");
    run.run(
        "busctl",
        &["--user", "call", "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "Notify", "susssasa{sv}i",
          "Sound", "0", "audio-card", &summary, "", "0", "0", "4000"],
    );
}

/// Carry out a plan: route, then the toast.
pub fn apply(run: &mut dyn Run, plan: &Plan, click: &mut dyn FnMut()) -> Result<Duration, String> {
    let took = route(run, &plan.id, click)?;
    toast(run, &plan.name);
    Ok(took)
}

static LAST: Mutex<Vec<AudioSink>> = Mutex::new(Vec::new());

/// The poller's hook: remember the outputs, and when they changed in a way that needs a decision, take it on a thread of its own
/// (the poll goes on). Returns the plan it started.
pub fn observe(now: &[AudioSink]) -> Option<Plan> {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let p = plan(&last, now);
    *last = now.to_vec();
    drop(last);
    if let Some(p) = p.clone() {
        std::thread::spawn(move || {
            let mut run = crate::privacy::Spawn;
            let _ = apply(&mut run, &p, &mut || {
                sankasi_sound::play_event("audio-volume-change");
            });
        });
    }
    p
}

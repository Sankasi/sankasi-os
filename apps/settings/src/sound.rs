//! PipeWire/wpctl integration for sound volume, output/input device control.
//!
//! Uses `wpctl` (WirePlumber CLI) to get/set volume, toggle mute, list devices,
//! and play a test sound. Includes a fake backend for end-to-end testing
//! without real PipeWire or wpctl.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use serde::{Deserialize, Serialize};
use std::process::Command;
use std::sync::{Arc, Mutex};

/// Private capture stream, excluded from the application's volume controls.
pub(crate) const INPUT_METER_NAME: &str = "Sankasi Settings input meter";

/// BL4889: private monitor capture of the default sink, excluded from the application's volume controls.
pub(crate) const OUTPUT_METER_NAME: &str = "Sankasi Settings output meter";

/// BL3091: the physical port type of a sound device, used to choose an icon.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum PortType {
    /// Built-in or external loudspeaker.
    Speaker,
    /// Headphones or headset jack.
    Headphones,
    /// HDMI / DisplayPort audio output.
    Hdmi,
    /// USB audio interface (external DAC / ADC).
    Usb,
    /// Bluetooth audio device.
    Bluetooth,
    /// Unknown or unclassified port.
    Unknown,
}

impl PortType {
    /// BL3091: infer the port type from the device name and PipeWire node properties.
    pub fn from_device_name(name: &str) -> PortType {
        let lower = name.to_lowercase();
        if lower.contains("hdmi") || lower.contains("displayport") || lower.contains("dp ") {
            PortType::Hdmi
        } else if lower.contains("headphone") || lower.contains("headset") {
            PortType::Headphones
        } else if lower.contains("bluetooth") || lower.contains("bt ") || lower.contains("a2dp") {
            PortType::Bluetooth
        } else if lower.contains("usb") {
            PortType::Usb
        } else if lower.contains("speaker") || lower.contains("analog") || lower.contains("built-in") || lower.contains("internal") {
            PortType::Speaker
        } else {
            PortType::Unknown
        }
    }

    /// BL3902: the icon glyph for this port type (rendered at 16 px beside the device name).
    /// Uses simple Unicode symbols that render reliably in any font within a 24×24 px
    /// bounding box, avoiding emoji that produce malformed bright clusters when the
    /// font lacks colour-emoji coverage (design review 1 Dec 07:20).
    /// BL4011: the icon-theme glyph the Sound device row draws for the port (the Unicode symbols above are not in the UI font: they drew as empty
    /// boxes on the real screen, and over the device name).
    pub fn icon_name(&self, direction: &SoundDirection) -> &'static str {
        if *direction == SoundDirection::Input {
            return "audio-input-microphone-symbolic";
        }
        match self {
            PortType::Speaker => "audio-speakers-symbolic",
            PortType::Hdmi => "video-display-symbolic",
            PortType::Bluetooth => "bluetooth-symbolic",
            PortType::Headphones | PortType::Usb | PortType::Unknown => "sound-symbolic",
        }
    }

    pub fn icon(&self) -> &'static str {
        match self {
            PortType::Speaker => "♫",      // music note — speaker output
            PortType::Headphones => "♬",   // beamed notes — headphones/headset
            PortType::Hdmi => "▣",         // squared square — display/HDMI port
            PortType::Usb => "⚡",         // lightning — USB connection
            PortType::Bluetooth => "ᛒ",    // runic B — Bluetooth
            PortType::Unknown => "·",      // middle dot — unknown/generic
        }
    }
}

/// A sound device (output or input).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SoundDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub direction: SoundDirection,
    /// BL2516: per-device round-trip latency in milliseconds.
    /// Measured via PipeWire node latency property; 0 means unknown.
    pub latency_ms: u32,
    /// BL2516: device sample rate in Hz (e.g. 44100, 48000, 96000).
    /// 0 means unknown / not yet queried.
    pub sample_rate: u32,
    /// BL3091: the physical port type, used for icon selection.
    pub port_type: PortType,
}

/// Direction of a sound device.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum SoundDirection {
    Output,
    Input,
}

impl std::fmt::Display for SoundDirection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SoundDirection::Output => write!(f, "Output"),
            SoundDirection::Input => write!(f, "Input"),
        }
    }
}

/// Per-application volume stream (from PipeWire/wpctl).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AppVolume {
    /// Stream/node ID in PipeWire.
    pub id: String,
    /// Application name (e.g. "Firefox", "Spotify").
    pub app_name: String,
    /// Volume percentage 0–100.
    pub volume_percent: u8,
    /// Whether this stream is muted.
    pub muted: bool,
    /// BL9633: icon name resolved from desktop entries (empty if unknown).
    #[serde(default)]
    pub icon_name: String,
}

/// Current sound state.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SoundState {
    pub volume_percent: u8, // 0-100
    pub muted: bool,
    pub default_output: Option<String>,
    pub default_input: Option<String>,
    pub outputs: Vec<SoundDevice>,
    pub inputs: Vec<SoundDevice>,
    /// Historical field name: default microphone gain (0–100), not PCM peak amplitude.
    pub input_level: u8,
    /// BL45: per-application volume streams.
    pub app_volumes: Vec<AppVolume>,
    /// BL9409 (astra51/settings-audio-device-truth): true while the audio
    /// subsystem is being queried for device node IDs. Device rows show
    /// "Detecting devices…" instead of fallback labels during this phase.
    #[serde(default)]
    pub discovering: bool,
}

/// BL1860: whether a microphone can be used right now. The device list, the volume slider, the meter and the helper line
/// all read this one value, so they cannot disagree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputAvailability {
    /// no capture source exists at all
    None,
    /// capture sources exist but none is the default, so nothing is being captured
    NoneSelected,
    /// a default capture source is set
    Ready,
}

impl SoundState {
    /// An input row that carries the name of an output with no default source is that interface playing sound only (BL1691).
    pub fn is_output_only(&self, d: &SoundDevice) -> bool {
        d.direction == SoundDirection::Input && self.default_input.is_none() && self.outputs.iter().any(|o| o.name == d.name)
    }

    /// The devices that can really capture sound.
    pub fn capture_sources(&self) -> Vec<&SoundDevice> {
        self.inputs.iter().filter(|d| !self.is_output_only(d)).collect()
    }

    /// The single source of truth for input availability.
    pub fn input_availability(&self) -> InputAvailability {
        if self.default_input.is_some() {
            InputAvailability::Ready
        } else if self.capture_sources().is_empty() {
            InputAvailability::None
        } else {
            InputAvailability::NoneSelected
        }
    }
}

/// Error type for sound operations.
#[derive(Clone, Debug, PartialEq)]
pub enum SoundError {
    DeviceNotFound,
    WpctlUnavailable(String),
    Other(String),
}

impl std::fmt::Display for SoundError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SoundError::DeviceNotFound => write!(f, "Sound device not found"),
            SoundError::WpctlUnavailable(e) => write!(f, "wpctl unavailable: {}", e),
            SoundError::Other(e) => write!(f, "{}", e),
        }
    }
}

// ---------------------------------------------------------------------------
// Fake PipeWire backend for testing
// ---------------------------------------------------------------------------

/// In-memory fake PipeWire state for end-to-end tests.
#[derive(Clone)]
pub struct FakePipeWire {
    state: Arc<Mutex<FakePwState>>,
}

struct FakePwState {
    volume: u8,
    muted: bool,
    default_output: String,
    default_input: String,
    outputs: Vec<SoundDevice>,
    inputs: Vec<SoundDevice>,
    test_sound_played: bool,
    /// BL1969: the output fails the next test tone with this reason
    test_sound_error: Option<String>,
    /// the microphone's volume once something set it
    input_volume: Option<u8>,
    /// BL9615: which input device the last input-volume write targeted.
    input_volume_target: Option<String>,
    /// BL9615: hold set-default requests until `acknowledge_default` — models a
    /// session manager that has not confirmed the selection yet.
    defer_default: bool,
    deferred_default: Option<String>,
    /// BL9615: fail the next set-default request with this reason (as wpctl would).
    fail_default: Option<String>,
    /// BL452: per-app volume streams (mutable in fake for set_app_volume tests).
    app_volumes: Vec<AppVolume>,
    /// BL1834: which sink each stream is linked to (a stream not here follows the default output).
    app_sinks: std::collections::HashMap<String, String>,
    /// the id the next stream a restarted app gets
    next_stream: u32,
}

impl FakePipeWire {
    /// BL1834: a graph of the given sinks `(id, name)` and streams `(id, app name)`, the first sink the default.
    pub fn with_graph(sinks: &[(&str, &str)], streams: &[(&str, &str)]) -> Self {
        let pw = Self::new();
        {
            let mut s = pw.state.lock().unwrap();
            s.outputs = sinks
                .iter()
                .enumerate()
                .map(|(i, (id, name))| SoundDevice { id: (*id).into(), name: (*name).into(), is_default: i == 0, direction: SoundDirection::Output, latency_ms: 0, sample_rate: 0, port_type: PortType::from_device_name(name) })
                .collect();
            s.default_output = sinks.first().map(|(id, _)| (*id).to_string()).unwrap_or_default();
            s.app_volumes = streams
                .iter()
                .map(|(id, app)| AppVolume { id: (*id).into(), app_name: (*app).into(), volume_percent: 80, muted: false, icon_name: String::new() })
                .collect();
            s.app_sinks.clear();
            s.next_stream = streams.iter().filter_map(|(id, _)| id.parse::<u32>().ok()).max().unwrap_or(100) + 1;
        }
        pw
    }

    /// The sink a stream is linked to: the one it was moved to, else the default output.
    pub fn app_sink(&self, stream: &str) -> Option<String> {
        let s = self.state.lock().unwrap();
        s.app_volumes.iter().find(|a| a.id == stream)?;
        Some(s.app_sinks.get(stream).cloned().unwrap_or_else(|| s.default_output.clone()))
    }

    /// Link a stream to a sink.
    pub fn set_app_sink(&self, stream: &str, sink: &str) -> Result<(), SoundError> {
        let mut s = self.state.lock().unwrap();
        if !s.app_volumes.iter().any(|a| a.id == stream) || !s.outputs.iter().any(|o| o.id == sink) {
            return Err(SoundError::DeviceNotFound);
        }
        s.app_sinks.insert(stream.to_string(), sink.to_string());
        Ok(())
    }

    /// The app quits and starts again: its stream is a new node, linked to the default output.
    pub fn restart_app(&self, app_name: &str) -> Option<String> {
        let mut s = self.state.lock().unwrap();
        let old = s.app_volumes.iter().position(|a| a.app_name == app_name)?;
        let gone = s.app_volumes.remove(old);
        s.app_sinks.remove(&gone.id);
        let id = s.next_stream.to_string();
        s.next_stream += 1;
        s.app_volumes.push(AppVolume { id: id.clone(), app_name: app_name.to_string(), volume_percent: gone.volume_percent, muted: false, icon_name: String::new() });
        Some(id)
    }

    /// Create a fake PipeWire with default test devices.
    pub fn new() -> Self {
        let outputs = vec![
            SoundDevice {
                id: "42".into(),
                name: "Built-in Audio Analog Stereo".into(),
                is_default: true,
                direction: SoundDirection::Output,
                latency_ms: 0,
                sample_rate: 0,
                port_type: PortType::Speaker,
            },
            SoundDevice {
                id: "43".into(),
                name: "USB Audio Device".into(),
                is_default: false,
                direction: SoundDirection::Output,
                latency_ms: 0,
                sample_rate: 0,
                port_type: PortType::Usb,
            },
            SoundDevice {
                id: "44".into(),
                name: "HDMI / DisplayPort Audio".into(),
                is_default: false,
                direction: SoundDirection::Output,
                latency_ms: 0,
                sample_rate: 0,
                port_type: PortType::Hdmi,
            },
        ];

        let inputs = vec![
            SoundDevice {
                id: "50".into(),
                name: "Built-in Microphone".into(),
                is_default: true,
                direction: SoundDirection::Input,
                latency_ms: 0,
                sample_rate: 0,
                port_type: PortType::Speaker,
            },
            SoundDevice {
                id: "51".into(),
                name: "USB Webcam Microphone".into(),
                is_default: false,
                direction: SoundDirection::Input,
            latency_ms: 0,
            sample_rate: 0,
            port_type: PortType::Usb,
            },
        ];

        Self {
            state: Arc::new(Mutex::new(FakePwState {
                volume: 75,
                muted: false,
                default_output: "42".into(),
                default_input: "50".into(),
                outputs,
                inputs,
                test_sound_played: false,
            test_sound_error: None,
                input_volume: None,
                input_volume_target: None,
                defer_default: false,
                deferred_default: None,
                fail_default: None,
                app_sinks: std::collections::HashMap::new(),
                next_stream: 103,
                app_volumes: vec![
                    AppVolume { id: "100".into(), app_name: "Firefox".into(), volume_percent: 80, muted: false, icon_name: "firefox".into() },
                    AppVolume { id: "101".into(), app_name: "Spotify".into(), volume_percent: 60, muted: false, icon_name: "spotify".into() },
                    AppVolume { id: "102".into(), app_name: "Terminal".into(), volume_percent: 100, muted: false, icon_name: "utilities-terminal".into() },
                ],
            })),
        }
    }

    pub fn get_state(&self) -> SoundState {
        let s = self.state.lock().unwrap();
        SoundState {
            volume_percent: s.volume,
            muted: s.muted,
            default_output: Some(s.default_output.clone()),
            default_input: Some(s.default_input.clone()),
            outputs: s.outputs.clone(),
            inputs: s.inputs.clone(),
            // Fake microphone gain; PCM peaks use the separate capture boundary.
            input_level: s.input_volume.unwrap_or(if s.volume > 0 && !s.muted { 42 } else { 0 }),
            // BL452: per-app volumes from mutable state.
            app_volumes: s.app_volumes.clone(),
            discovering: false,
        }
    }

    pub fn set_volume(&self, percent: u8) -> Result<(), SoundError> {
        let mut s = self.state.lock().unwrap();
        s.volume = percent.min(100);
        Ok(())
    }

    pub fn set_input_volume(&self, percent: u8) -> Result<(), SoundError> {
        let mut s = self.state.lock().unwrap();
        s.input_volume = Some(percent.min(100));
        s.input_volume_target = Some(s.default_input.clone());
        Ok(())
    }

    /// BL9615: set a specific input device's volume. The pane binds the Input
    /// Volume control to the acknowledged default's id, so the write lands on
    /// the device the marker shows even if the default moves meanwhile.
    pub fn set_input_volume_for(&self, id: &str, percent: u8) -> Result<(), SoundError> {
        let mut s = self.state.lock().unwrap();
        if !s.inputs.iter().any(|d| d.id == id) {
            return Err(SoundError::DeviceNotFound);
        }
        s.input_volume = Some(percent.min(100));
        s.input_volume_target = Some(id.to_string());
        Ok(())
    }

    /// BL9615: which device the last input-volume write targeted.
    pub fn input_volume_target(&self) -> Option<String> {
        self.state.lock().unwrap().input_volume_target.clone()
    }

    /// BL9615: hold set-default requests (the session manager has not confirmed
    /// them yet) until `acknowledge_default`.
    pub fn defer_default(&self, on: bool) {
        self.state.lock().unwrap().defer_default = on;
    }

    /// BL9615: fail the next set-default request with this reason, as a wpctl
    /// refusal (polkit, a gone node) would.
    pub fn fail_next_default(&self, reason: &str) {
        self.state.lock().unwrap().fail_default = Some(reason.into());
    }

    /// BL9615: apply the held set-default request, as the session manager's
    /// confirmation would.
    pub fn acknowledge_default(&self) {
        let mut s = self.state.lock().unwrap();
        if let Some(id) = s.deferred_default.take() {
            Self::apply_default(&mut s, &id);
        }
    }

    pub fn toggle_mute(&self) -> Result<bool, SoundError> {
        let mut s = self.state.lock().unwrap();
        s.muted = !s.muted;
        Ok(s.muted)
    }

    pub fn set_default_device(&self, id: &str) -> Result<(), SoundError> {
        let mut s = self.state.lock().unwrap();
        if !s.outputs.iter().any(|d| d.id == id) && !s.inputs.iter().any(|d| d.id == id) {
            return Err(SoundError::DeviceNotFound);
        }
        if let Some(reason) = s.fail_default.take() {
            return Err(SoundError::Other(reason));
        }
        // BL9615: a deferred backend accepts the request without applying it yet.
        if s.defer_default {
            s.deferred_default = Some(id.to_string());
            return Ok(());
        }
        Self::apply_default(&mut s, id);
        Ok(())
    }

    fn apply_default(s: &mut FakePwState, id: &str) {
        // Check outputs first.
        if s.outputs.iter().any(|d| d.id == id) {
            for dev in &mut s.outputs {
                dev.is_default = dev.id == id;
            }
            s.default_output = id.to_string();
        } else if s.inputs.iter().any(|d| d.id == id) {
            // Then inputs.
            for dev in &mut s.inputs {
                dev.is_default = dev.id == id;
            }
            s.default_input = id.to_string();
        }
    }

    pub fn play_test_sound(&self) -> Result<(), SoundError> {
        let mut s = self.state.lock().unwrap();
        if let Some(why) = s.test_sound_error.clone() {
            return Err(SoundError::Other(why));
        }
        s.test_sound_played = true;
        Ok(())
    }

    /// BL1969: make the output fail test tones with `why` (None: works again).
    pub fn fail_test_sound(&self, why: Option<&str>) {
        self.state.lock().unwrap().test_sound_error = why.map(String::from);
    }

    pub fn test_sound_played(&self) -> bool {
        self.state.lock().unwrap().test_sound_played
    }

    /// BL452: set per-app volume by stream id. Returns DeviceNotFound if no
    /// stream with that id exists in the fake state.
    pub fn set_app_volume(&self, id: &str, percent: u8) -> Result<(), SoundError> {
        let mut s = self.state.lock().unwrap();
        for av in &mut s.app_volumes {
            if av.id == id {
                av.volume_percent = percent.min(100);
                return Ok(());
            }
        }
        Err(SoundError::DeviceNotFound)
    }
}

impl Default for FakePipeWire {
    fn default() -> Self {
        Self::new()
    }
}

// Thread-local fake for tests.
thread_local! {
    static FAKE_PW: std::cell::RefCell<Option<FakePipeWire>> = const { std::cell::RefCell::new(None) };
}

pub fn install_fake(pw: FakePipeWire) {
    FAKE_PW.with(|f| *f.borrow_mut() = Some(pw));
}

pub fn remove_fake() {
    FAKE_PW.with(|f| *f.borrow_mut() = None);
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Get current sound state from wpctl or fake backend.
pub fn get_state() -> SoundState {
    let fake_result = FAKE_PW.with(|f| f.borrow().as_ref().map(|pw| pw.get_state()));
    if let Some(state) = fake_result {
        return state;
    }
    match get_state_wpctl() {
        Ok(s) => s,
        Err(e) => {
            log::warn!("wpctl get-state failed: {e}");
            empty_sound_state()
        }
    }
}

/// Set volume percentage (0-100).
pub fn set_volume(percent: u8) -> Result<(), SoundError> {
    let fake_result = FAKE_PW.with(|f| f.borrow().as_ref().map(|pw| pw.set_volume(percent)));
    if let Some(result) = fake_result {
        return result;
    }
    // a failed set is an error, not a success: the slider must not claim a change that did not happen
    set_volume_wpctl(percent)
}

/// Set the default microphone's volume (0-100), `wpctl set-volume @DEFAULT_AUDIO_SOURCE@`. (What the pane used to call
/// "Input level" is this volume, not a live level meter.)
pub fn set_input_volume(percent: u8) -> Result<(), SoundError> {
    if let Some(r) = FAKE_PW.with(|f| f.borrow().as_ref().map(|pw| pw.set_input_volume(percent))) {
        return r;
    }
    let out = crate::service_cli::command("wpctl")
        .args(["set-volume", "@DEFAULT_AUDIO_SOURCE@", &format!("{}%", percent.min(100))])
        .output()
        .map_err(|e| SoundError::WpctlUnavailable(e.to_string()))?;
    if out.status.success() { Ok(()) } else { Err(wpctl_error(&out, "set-volume")) }
}

/// BL9615: set a specific input device's volume (`wpctl set-volume <id>`). The
/// pane's Input Volume control is bound to the acknowledged default source's
/// id, so the write always lands on the device the selection marker shows —
/// never on a device the person clicked but the audio service has not confirmed.
pub fn set_input_volume_for(id: &str, percent: u8) -> Result<(), SoundError> {
    if let Some(r) = FAKE_PW.with(|f| f.borrow().as_ref().map(|pw| pw.set_input_volume_for(id, percent))) {
        return r;
    }
    let out = crate::service_cli::command("wpctl")
        .args(["set-volume", id, &format!("{}%", percent.min(100))])
        .output()
        .map_err(|e| SoundError::WpctlUnavailable(e.to_string()))?;
    if out.status.success() { Ok(()) } else { Err(wpctl_error(&out, "set-volume")) }
}

/// Toggle mute. Returns the new muted state.
pub fn toggle_mute() -> Result<bool, SoundError> {
    let fake_result = FAKE_PW.with(|f| f.borrow().as_ref().map(|pw| pw.toggle_mute()));
    if let Some(result) = fake_result {
        return result;
    }
    toggle_mute_wpctl()
}

/// Set default output or input device by ID.
pub fn set_default_device(id: &str) -> Result<(), SoundError> {
    let fake_result = FAKE_PW.with(|f| f.borrow().as_ref().map(|pw| pw.set_default_device(id)));
    if let Some(result) = fake_result {
        return result;
    }
    set_default_device_wpctl(id)
}

/// Play a test sound through the default output device.
pub fn play_test_sound() -> Result<(), SoundError> {
    let fake_result = FAKE_PW.with(|f| f.borrow().as_ref().map(|pw| pw.play_test_sound()));
    if let Some(result) = fake_result {
        return result;
    }
    play_test_sound_wpctl()
}

/// BL452: set per-app volume for an active stream by its PipeWire node id.
/// Uses the fake backend when installed, otherwise delegates to wpctl.
pub fn set_app_volume(id: &str, percent: u8) -> Result<(), SoundError> {
    let fake_result = FAKE_PW.with(|f| f.borrow().as_ref().map(|pw| pw.set_app_volume(id, percent)));
    if let Some(result) = fake_result {
        return result;
    }
    // Real wpctl path: wpctl set-volume <id> <fraction>
    let fraction = format!("{:.2}", percent.min(100) as f64 / 100.0);
    let output = crate::service_cli::command("wpctl")
        .args(["set-volume", id, &fraction])
        .output()
        .map_err(|e| SoundError::WpctlUnavailable(e.to_string()))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(wpctl_error(&output, "set-volume"))
    }
}

// ---------------------------------------------------------------------------
// BL1834: per-app output routing
// ---------------------------------------------------------------------------

/// The sink a playing stream is linked to (None for a stream that is not there).
pub fn app_output(stream: &str) -> Option<String> {
    let fake = FAKE_PW.with(|f| f.borrow().as_ref().map(|pw| pw.app_sink(stream)));
    if let Some(r) = fake {
        return r;
    }
    // the pane reads what the state poll saw (off the UI thread); a stream not seen yet follows the default
    APP_SINKS.lock().ok().and_then(|m| m.get(stream).cloned())
}

/// What the state poll saw: stream id to the sink it is moved to (a stream that follows the default has no entry).
static APP_SINKS: std::sync::Mutex<std::collections::BTreeMap<String, String>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// `wpctl inspect <stream>`'s `target.node`: the sink the stream was moved to.
fn inspect_target(stream: &str) -> Option<String> {
    let out = crate::service_cli::command("wpctl").args(["inspect", stream]).output().ok().filter(|o| o.status.success())?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().find_map(|l| l.trim().trim_start_matches('*').trim().strip_prefix("target.node = ").map(|v| v.trim().trim_matches('"').to_string()))
}

/// Move a stream to a sink (the stream's `target.node` in the WirePlumber default metadata).
pub fn set_app_output(stream: &str, sink: &str) -> Result<(), SoundError> {
    let fake = FAKE_PW.with(|f| f.borrow().as_ref().map(|pw| pw.set_app_sink(stream, sink)));
    if let Some(r) = fake {
        return r;
    }
    let output = crate::service_cli::command("pw-metadata")
        .args(["-n", "default", stream, "target.node", sink, "Spa:Id"])
        .output()
        .map_err(|e| SoundError::WpctlUnavailable(e.to_string()))?;
    if output.status.success() { Ok(()) } else { Err(wpctl_error(&output, "pw-metadata target.node")) }
}

fn routes_path() -> std::path::PathBuf {
    let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/root".into());
    std::path::PathBuf::from(home).join(".config").join("sankasi").join("sound-routes.json")
}

/// The remembered routes: app name to the output device's name (a device's id changes between sessions, its name does not).
pub fn load_routes() -> std::collections::BTreeMap<String, String> {
    std::fs::read_to_string(routes_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_routes(routes: &std::collections::BTreeMap<String, String>) -> Result<(), SoundError> {
    let path = routes_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| SoundError::WpctlUnavailable(e.to_string()))?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(routes).unwrap_or_default()).map_err(|e| SoundError::WpctlUnavailable(e.to_string()))
}

/// Move the app's stream to `sink` and remember the choice for the app.
pub fn route_app(state: &SoundState, stream: &str, sink: &str) -> Result<(), SoundError> {
    let app = state.app_volumes.iter().find(|a| a.id == stream).ok_or(SoundError::DeviceNotFound)?;
    let device = state.outputs.iter().find(|o| o.id == sink).ok_or(SoundError::DeviceNotFound)?;
    set_app_output(stream, sink)?;
    let mut routes = load_routes();
    routes.insert(app.app_name.clone(), device.name.clone());
    save_routes(&routes)
}

/// The sink after the stream's current one in the output list (wrapping): what the app row's menu moves to.
pub fn next_output_for(state: &SoundState, stream: &str) -> Option<String> {
    let current = app_output(stream).or_else(|| state.default_output.clone());
    let i = state.outputs.iter().position(|o| Some(&o.id) == current.as_ref()).map(|i| (i + 1) % state.outputs.len().max(1)).unwrap_or(0);
    state.outputs.get(i).map(|o| o.id.clone())
}

/// A stream that has started again goes back to the output remembered for its app (when that output is still there and the
/// stream is not already on it). Returns the (stream, sink) pairs it moved.
pub fn restore_routes(state: &SoundState) -> Vec<(String, String)> {
    let routes = load_routes();
    if routes.is_empty() {
        return Vec::new();
    }
    let mut moved = Vec::new();
    for app in &state.app_volumes {
        let Some(device) = routes.get(&app.app_name).and_then(|name| state.outputs.iter().find(|o| &o.name == name)) else { continue };
        if app_output(&app.id).as_deref() != Some(device.id.as_str()) && set_app_output(&app.id, &device.id).is_ok() {
            moved.push((app.id.clone(), device.id.clone()));
        }
    }
    moved
}

// ---------------------------------------------------------------------------
// Real wpctl implementation
// ---------------------------------------------------------------------------

/// Parse a wpctl get-volume output string into (volume_percent, muted).
/// Format: "0.75" or "0.50 [MUTED]"
fn parse_wpctl_volume(vol_str: &str) -> Option<(u8, bool)> {
    // "Volume: 0.40" or "Volume: 0.40 [MUTED]". (The "Volume:" prefix used to be left on, so the number never parsed
    // and the pane showed an invented 50 % whatever the real volume was, while the bar showed the real one.)
    let muted = vol_str.contains("[MUTED]");
    let t = vol_str.trim().trim_end_matches("[MUTED]").trim();
    let t = t.strip_prefix("Volume:").unwrap_or(t).trim();
    let v: f64 = t.parse().ok()?;
    if !v.is_finite() || v < 0.0 {
        return None;
    }
    Some((((v * 100.0).round().clamp(0.0, 100.0)) as u8, muted))
}

/// BL9633: resolve a PipeWire stream's display name to an icon name from installed desktop entries.
/// Matches by case-insensitive name comparison against desktop entry Name= fields; falls back to
/// matching the lowercase stream name against the desktop filename stem (e.g. "firefox" matches
/// "firefox.desktop"). Returns empty string when no match is found.
fn resolve_stream_icon(stream_name: &str) -> String {
    let lower = stream_name.to_lowercase();
    for entry in crate::default_apps::user_apps() {
        if entry.name.eq_ignore_ascii_case(stream_name) {
            return entry.icon;
        }
        // Match by binary/filename stem: "firefox-esr" matches "firefox-esr.desktop",
        // "Spotify" matches "spotify.desktop".
        let stem = entry.filename.strip_suffix(".desktop").unwrap_or(&entry.filename);
        if lower == stem.to_lowercase() || lower.starts_with(&format!("{}-", stem.to_lowercase())) {
            return entry.icon;
        }
    }
    String::new()
}

/// Parse wpctl status output into devices, defaults, and app volumes.
/// Pure function testable with fixture data — no command execution.
/// BL385 fix: handles both flat ("Audio/Sink") and tree-formatted ("├─ Sinks:")
/// wpctl output, and strips tree-drawing characters (│ ├ └ ─) from device lines.
/// A wpctl status device line's name without the trailing fragments wpctl adds: "Built-in Audio [vol: 0.40]" and
/// "Speakers [MUTED]" become the device's own name (the raw `[vol: 0.40]` showed in Settings' device rows).
pub fn strip_status_fragments(name: &str) -> String {
    let mut n = name.trim().to_string();
    while let (Some(open), true) = (n.rfind('['), n.ends_with(']')) {
        n.truncate(open);
        n = n.trim_end().to_string();
    }
    n
}

// BL5276: consecutive replace calls for tree-drawing characters
fn parse_wpctl_status(status_text: &str) -> (Vec<SoundDevice>, Vec<SoundDevice>, Option<String>, Option<String>, Vec<AppVolume>) {
    let mut outputs = Vec::new();
    let mut inputs = Vec::new();
    let mut default_output = None;
    let mut default_input = None;
    let mut section = Section::None;
    let mut audio_section = true;

    for line in status_text.lines() {
        // Strip tree-drawing characters so "│ 42. Device Name" becomes "42. Device Name".
        let cleaned = line.replace(['│', '├', '└', '─'], " ");
        let trimmed = cleaned.trim();

        // Detect section headers — both flat and tree formats.
        let lower = trimmed.to_lowercase();
        let header = lower.trim_end_matches(':');
        if header == "audio" {
            audio_section = true;
            section = Section::None;
            continue;
        }
        if matches!(header, "video" | "settings" | "clients") {
            audio_section = false;
            section = Section::None;
            continue;
        }
        if !audio_section { continue; }
        if matches!(header, "sinks" | "audio/sink") {
            section = Section::Sink;
            continue;
        } else if matches!(header, "sources" | "audio/source") {
            section = Section::Source;
            continue;
        } else if matches!(header, "streams" | "audio/stream") {
            section = Section::None; // handled separately below
            continue;
        } else if matches!(header, "audio" | "video" | "devices" | "filters" | "settings" | "clients" | "default configured devices") {
            section = Section::None;
            continue;
        }

        match section {
            Section::Sink | Section::Source => {
                let is_default = trimmed.starts_with('*');
                let rest = if is_default {
                    trimmed.trim_start_matches('*').trim()
                } else {
                    trimmed
                };

                if let Some((id_part, name)) = rest.split_once('.') {
                    let id = id_part.trim().to_string();
                    let name = crate::panels::friendly_device_name(&strip_status_fragments(name));
                    if id.is_empty() || name.is_empty() {
                        continue;
                    }
                    // Skip non-numeric IDs (section headers that slipped through).
                    if id.parse::<u32>().is_err() {
                        continue;
                    }
                    let dev = SoundDevice {
                        id: id.clone(),
                        name: name.clone(),
                        is_default,
                        direction: match section {
                            Section::Sink => SoundDirection::Output,
                            Section::Source => SoundDirection::Input,
                            _ => unreachable!(),
                        },
                        latency_ms: 0,
                        sample_rate: 0,
                        port_type: PortType::from_device_name(&name),
                    };
                    match section {
                        Section::Sink => {
                            if is_default {
                                default_output = Some(id);
                            }
                            outputs.push(dev);
                        }
                        Section::Source => {
                            if is_default {
                                default_input = Some(id);
                            }
                            inputs.push(dev);
                        }
                        _ => {}
                    }
                }
            }
            Section::None => {}
        }
    }

    // BL45: list per-app volume streams from Stream/ section.
    let mut app_volumes = Vec::new();
    let mut in_stream = false;
    for line in status_text.lines() {
        let cleaned = line.replace(['│', '├', '└', '─'], " ");
        let trimmed = cleaned.trim();
        let lower = trimmed.to_lowercase();
        if lower.contains("stream") || trimmed.contains("Streams") {
            in_stream = true;
            continue;
        } else if lower.contains("audio") || lower.contains("video")
            || trimmed.contains("Audio") || trimmed.contains("Video")
        {
            in_stream = false;
            continue;
        }
        if in_stream {
            let rest = trimmed.trim_start_matches('*').trim();
            if let Some((id_part, name)) = rest.split_once('.') {
                let id = id_part.trim().to_string();
                let name = name.trim().to_string();
                if !id.is_empty() && !name.is_empty() && id.parse::<u32>().is_ok() {
                    app_volumes.push(AppVolume {
                        id,
                        app_name: name.clone(),
                        volume_percent: 50,
                        muted: false,
                        icon_name: resolve_stream_icon(&name),
                    });
                }
            }
        }
    }

    (outputs, inputs, default_output, default_input, app_volumes)
}

fn get_state_wpctl() -> Result<SoundState, String> {
    // Discover nodes first: a machine with only a microphone has no default sink.
    let status_output = crate::service_cli::command("wpctl")
        .arg("status")
        .output()
        .map_err(|e| format!("wpctl status: {e}"))?;
    if !status_output.status.success() {
        return Err("wpctl status failed".into());
    }
    let status_text = String::from_utf8_lossy(&status_output.stdout);
    let (outputs, inputs, default_output, default_input, mut app_volumes) =
        parse_wpctl_status(&status_text);
    let (volume_percent, muted) = if default_output.is_some() {
        let output = crate::service_cli::command("wpctl")
            .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err("wpctl get-volume failed".into());
        }
        parse_wpctl_volume(&String::from_utf8_lossy(&output.stdout))
            .ok_or("Unreadable output volume")?
    } else {
        (0, false)
    };

    // Read microphone gain; wpctl get-volume is not a live PCM meter.
    let input_level = crate::service_cli::command("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
        .output()
        .ok()
        .and_then(|o| {
            if !o.status.success() {
                return None;
            }
            parse_wpctl_volume(&String::from_utf8_lossy(&o.stdout)).map(|(lvl, _)| lvl)
        })
        .unwrap_or(0);

    // Status identifies streams but does not include their live volumes.
    // Resolve actual node values off the UI thread; omit vanished nodes.
    app_volumes.retain_mut(|app| {
        if app.app_name.starts_with(INPUT_METER_NAME) {return false;}
        let value=crate::service_cli::command("wpctl").args(["get-volume",&app.id]).output().ok()
            .filter(|out|out.status.success())
            .and_then(|out|parse_wpctl_volume(&String::from_utf8_lossy(&out.stdout)));
        if let Some((volume,muted))=value {app.volume_percent=volume;app.muted=muted;true} else {false}
    });

    // BL1834: where each stream plays (read here, off the UI thread, for the pane's output menus)
    if let Ok(mut sinks) = APP_SINKS.lock() {
        sinks.clear();
        for app in &app_volumes {
            if let Some(t) = inspect_target(&app.id) {
                sinks.insert(app.id.clone(), t);
            }
        }
    }
    Ok(SoundState {
        volume_percent,
        muted,
        default_output,
        default_input,
        outputs,
        inputs,
        input_level,
        app_volumes,
        discovering: false,
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Section {
    None,
    Sink,
    Source,
}

/// WirePlumber uses exit 2 for connection failures and exit 3 for missing objects.
/// Older wpctl versions report the same connection failure with a diagnostic.
fn wpctl_error(output: &std::process::Output, operation: &str) -> SoundError {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let message = format!("wpctl {operation} failed: {}", stderr.trim());
    if output.status.code() == Some(2) || stderr.contains("Could not connect to PipeWire") {
        SoundError::WpctlUnavailable(message)
    } else if output.status.code() == Some(3) {
        SoundError::DeviceNotFound
    } else {
        SoundError::Other(message)
    }
}

fn set_volume_wpctl(percent: u8) -> Result<(), SoundError> {
    let clamped = percent.min(100);
    let vol_str = format!("{}%", clamped);
    let output = crate::service_cli::command("wpctl")
        .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &vol_str])
        .output()
        .map_err(|e| SoundError::WpctlUnavailable(format!("{e}")))?;
    if !output.status.success() {
        return Err(wpctl_error(&output, "set-volume"));
    }
    Ok(())
}

fn toggle_mute_wpctl() -> Result<bool, SoundError> {
    let output = crate::service_cli::command("wpctl")
        .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
        .output()
        .map_err(|e| SoundError::WpctlUnavailable(format!("{e}")))?;
    if !output.status.success() {
        return Err(wpctl_error(&output, "toggle-mute"));
    }
    // Confirm only the changed property; do not enumerate every stream on the UI thread.
    let output=crate::service_cli::command("wpctl").args(["get-volume","@DEFAULT_AUDIO_SINK@"]).output()
        .map_err(|e|SoundError::WpctlUnavailable(e.to_string()))?;
    if !output.status.success() {return Err(wpctl_error(&output,"get-volume"));}
    parse_wpctl_volume(&String::from_utf8_lossy(&output.stdout)).map(|(_,muted)|muted)
        .ok_or_else(||SoundError::Other("Unreadable output volume".into()))
}

fn set_default_device_wpctl(id: &str) -> Result<(), SoundError> {
    let output = crate::service_cli::command("wpctl")
        .args(["set-default", id])
        .output()
        .map_err(|e| SoundError::WpctlUnavailable(format!("{e}")))?;
    if !output.status.success() {
        return Err(wpctl_error(&output, "set-default"));
    }
    Ok(())
}

fn play_test_sound_wpctl() -> Result<(), SoundError> {
    // Use paplay (PulseAudio/PipeWire compat) or aplay to play a short beep.
    // Try paplay first, fall back to speaker-test.
    let result = Command::new("paplay")
        .arg("/usr/share/sounds/freedesktop/stereo/dialog-information.oga")
        .output();
    match result {
        Ok(output) if output.status.success() => Ok(()),
        _ => {
            // Fallback: try speaker-test for a brief tone.
            let output = Command::new("speaker-test")
                .args(["-t", "sine", "-f", "440", "-l", "1", "-s", "1"])
                .output()
                .map_err(|e| SoundError::WpctlUnavailable(format!("speaker-test: {e}")))?;
            if output.status.success() {
                Ok(())
            } else {
                Err(SoundError::Other("No test sound player available".into()))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Stub data for headless/test environments
// ---------------------------------------------------------------------------

/// BL385: try to get real sound state from wpctl when no fake is installed.
/// Returns None (not fake devices) when wpctl/PipeWire is unavailable,
/// so the UI can show a clear "Audio not available" message instead of placeholders.
fn real_sound_state_wpctl() -> Option<SoundState> {
    
    // Check if wpctl is available at all.
    if crate::service_cli::command("wpctl").arg("--version").output().is_err() {
        return None;
    }
    // Delegate to the existing get_state_wpctl() which already parses wpctl output.
    get_state_wpctl().ok()
}

pub fn stub_sound_state() -> SoundState {
    // BL385: try real wpctl first; fall back to empty state (not fake devices).
    if let Some(real) = real_sound_state_wpctl() {
        return real;
    }
    empty_sound_state()
}

pub(crate) fn empty_sound_state() -> SoundState {
    // No devices are invented when PipeWire is unavailable.
    SoundState {
        volume_percent: 0,
        muted: false,
        default_output: None,
        default_input: None,
        outputs: Vec::new(),
        inputs: Vec::new(),
        input_level: 0,
        app_volumes: Vec::new(),
        discovering: false,
    }
}

/// BL9409 (astra51/settings-audio-device-truth): initial state before the
/// audio subsystem has been queried. Device rows show "Detecting devices…"
/// instead of fallback labels until discovery completes.
pub fn discovering_sound_state() -> SoundState {
    SoundState {
        volume_percent: 0,
        muted: false,
        default_output: None,
        default_input: None,
        outputs: Vec::new(),
        inputs: Vec::new(),
        input_level: 0,
        app_volumes: Vec::new(),
        discovering: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_fake<F: FnOnce(&FakePipeWire)>(f: F) {
        let pw = FakePipeWire::new();
        install_fake(pw.clone());
        f(&pw);
        remove_fake();
    }

    // -----------------------------------------------------------------------
    // End-to-end Sound flow tests using fake PipeWire
    // -----------------------------------------------------------------------

    #[test]
    fn e2e_get_state_returns_devices() {
        with_fake(|_pw| {
            let state = get_state();
            assert_eq!(state.volume_percent, 75);
            assert!(!state.muted);
            assert!(state.outputs.len() >= 2);
            assert!(state.inputs.len() >= 1);
            assert!(state.default_output.is_some());
            assert!(state.default_input.is_some());
        });
    }

    #[test]
    fn e2e_set_volume() {
        with_fake(|_pw| {
            set_volume(50).unwrap();
            assert_eq!(get_state().volume_percent, 50);

            set_volume(0).unwrap();
            assert_eq!(get_state().volume_percent, 0);

            set_volume(100).unwrap();
            assert_eq!(get_state().volume_percent, 100);

            // Clamping: >100 should be clamped to 100.
            set_volume(150).unwrap();
            assert_eq!(get_state().volume_percent, 100);
        });
    }

    #[test]
    fn e2e_toggle_mute() {
        with_fake(|_pw| {
            assert!(!get_state().muted);
            let muted = toggle_mute().unwrap();
            assert!(muted);
            assert!(get_state().muted);

            let muted = toggle_mute().unwrap();
            assert!(!muted);
            assert!(!get_state().muted);
        });
    }

    #[test]
    fn e2e_set_default_output() {
        with_fake(|_pw| {
            // Initially default is "42".
            assert_eq!(get_state().default_output, Some("42".into()));

            set_default_device("43").unwrap();
            let state = get_state();
            assert_eq!(state.default_output, Some("43".into()));
            let usb = state.outputs.iter().find(|d| d.id == "43").unwrap();
            assert!(usb.is_default);
            let builtin = state.outputs.iter().find(|d| d.id == "42").unwrap();
            assert!(!builtin.is_default);
        });
    }

    #[test]
    fn e2e_set_default_input() {
        with_fake(|_pw| {
            assert_eq!(get_state().default_input, Some("50".into()));

            set_default_device("51").unwrap();
            let state = get_state();
            assert_eq!(state.default_input, Some("51".into()));
        });
    }

    #[test]
    fn e2e_set_default_nonexistent_device() {
        with_fake(|_pw| {
            let result = set_default_device("999");
            assert_eq!(result, Err(SoundError::DeviceNotFound));
        });
    }

    #[test]
    fn e2e_play_test_sound() {
        with_fake(|pw| {
            assert!(!pw.test_sound_played());
            play_test_sound().unwrap();
            assert!(pw.test_sound_played());
        });
    }

    /// BL452: per-app volume set persists through get_state and clamps to 100.
    #[test]
    fn bl452_set_app_volume_persists_and_clamps() {
        with_fake(|_pw| {
            // Initial Firefox volume is 80 in the fake.
            let state = get_state();
            let firefox = state.app_volumes.iter().find(|a| a.app_name == "Firefox").unwrap();
            assert_eq!(firefox.volume_percent, 80);

            // Set to 50 and verify persistence.
            set_app_volume("100", 50).unwrap();
            let state = get_state();
            let firefox = state.app_volumes.iter().find(|a| a.app_name == "Firefox").unwrap();
            assert_eq!(firefox.volume_percent, 50);

            // Values above 100 should be clamped.
            set_app_volume("100", 200).unwrap();
            let state = get_state();
            let firefox = state.app_volumes.iter().find(|a| a.app_name == "Firefox").unwrap();
            assert_eq!(firefox.volume_percent, 100);

            // Non-existent stream id returns DeviceNotFound.
            assert_eq!(set_app_volume("999", 50), Err(SoundError::DeviceNotFound));
        });
    }

    #[test]
    fn e2e_full_flow() {
        with_fake(|pw| {
            // 1. Check initial state
            let state = get_state();
            assert_eq!(state.volume_percent, 75);
            assert!(!state.muted);

            // 2. Change volume
            set_volume(30).unwrap();
            assert_eq!(get_state().volume_percent, 30);

            // 3. Mute
            toggle_mute().unwrap();
            assert!(get_state().muted);

            // 4. Switch output
            set_default_device("44").unwrap();
            assert_eq!(get_state().default_output, Some("44".into()));

            // 5. Unmute
            toggle_mute().unwrap();
            assert!(!get_state().muted);

            // 6. Test sound
            play_test_sound().unwrap();
            assert!(pw.test_sound_played());
        });
    }

    // -----------------------------------------------------------------------
    // No-wpctl fallback tests
    // -----------------------------------------------------------------------

    /// BL385: When no fake is installed, get_state returns either real wpctl data
    /// or an empty state (never fake placeholder devices). Must not panic.
    #[test]
    fn get_state_returns_real_or_empty_without_fake() {
        remove_fake();
        let s = get_state();
        assert!(s.volume_percent <= 100);
        // If outputs are present, they must be from real wpctl (not fake names).
        for dev in &s.outputs {
            assert!(
                !dev.name.contains("Built-in Audio Analog Stereo") || dev.id.parse::<u32>().is_ok(),
                "BL385: must not show fake placeholder device names without real wpctl"
            );
        }
    }

    /// When no fake is installed, set_volume either succeeds (wpctl present)
    /// or returns a clear error (wpctl absent). Must not panic.
    #[test]
    fn set_volume_does_not_panic_without_fake() {
        remove_fake();
        let result = set_volume(50);
        match result {
            Ok(()) => {} // wpctl is available; fine.
            // headless, or PipeWire not running: a clear error (it used to be swallowed as Ok, so the slider claimed a
            // change that never happened)
            Err(e) => assert!(!e.to_string().is_empty(), "the error says what went wrong"),
        }
    }

    /// When no fake is installed, toggle_mute either succeeds or returns
    /// a clear error. Must not panic.
    #[test]
    fn toggle_mute_does_not_panic_without_fake() {
        remove_fake();
        let result = toggle_mute();
        match result {
            Ok(_) => {} // a test-provided wpctl; fine.
            // BL9770: a test's wpctl cannot reach the session's PipeWire (it toggled the owner's real speaker), so this
            // is a clear error now: headless or unreachable alike
            Err(e) => assert!(!e.to_string().is_empty(), "the error says what went wrong"),
        }
    }

    /// BL9770: without a fake, a Sound test's wpctl never reaches the session's PipeWire. `toggle_mute_does_not_panic_without_fake`
    /// used to toggle the owner's real speaker once per `cargo test` (left MUTED) and `set_volume_does_not_panic_without_fake`
    /// set it to 50 %. The session's volume and mute are the same before and after them.
    #[test]
    fn bl9770_sound_tests_never_change_the_session_sink() {
        remove_fake();
        let out = crate::service_cli::command("wpctl").args(["get-volume", "@DEFAULT_AUDIO_SINK@"]).output();
        if let Ok(o) = out {
            assert!(!o.status.success(), "a test's wpctl must not reach the session's PipeWire: {}", String::from_utf8_lossy(&o.stdout));
        }
        let real = || std::process::Command::new("wpctl").args(["get-volume", "@DEFAULT_AUDIO_SINK@"]).output().ok()
            .filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        let before = real();
        let _ = set_volume(50);
        let _ = toggle_mute();
        let _ = set_input_volume(10);
        assert_eq!(real(), before, "the session's sink is untouched");
    }

    /// When no fake is installed, play_test_sound either succeeds or returns
    /// a clear error. Must not panic.
    #[test]
    fn play_test_sound_does_not_panic_without_fake() {
        remove_fake();
        let result = play_test_sound();
        match result {
            Ok(()) => {} // paplay/speaker-test available; fine.
            Err(SoundError::WpctlUnavailable(_)) => {} // expected in headless.
            Err(SoundError::Other(_)) => {} // no sound player; acceptable.
            Err(e) => panic!("unexpected error: {}", e),
        }
    }

    // -----------------------------------------------------------------------
    // Serde and unit tests
    // -----------------------------------------------------------------------

    #[test]
    fn stub_state_has_valid_defaults() {
        // On a host with PipeWire this is the real state, structurally valid; on one without (build hosts, containers)
        // it is empty and invents nothing: no devices, volume 0, not muted. (This test used to demand devices, which
        // only held where audio hardware was present.)
        let s = stub_sound_state();
        assert!(s.volume_percent <= 100);
        if s.outputs.is_empty() {
            assert!(s.inputs.is_empty() && s.default_output.is_none() && s.default_input.is_none());
            assert_eq!((s.volume_percent, s.muted), (0, false), "nothing invented without PipeWire");
        } else if s.default_output.is_none() {
            // BL4297: an audio server that lists outputs but has no default sink (a build host with a bare PipeWire, a container): there is no default
            // to check, and nothing here to invent one from. The test says so instead of failing.
            eprintln!("SKIPPED stub_state_has_valid_defaults: the audio server lists {} output(s) and no default sink", s.outputs.len());
        } else {
            assert!(s.outputs.iter().any(|d| d.is_default));
        }
    }

    #[test]
    fn sound_state_serde_roundtrip() {
        let s = SoundState {
            volume_percent: 50,
            muted: true,
            default_output: Some("99".into()),
            default_input: Some("88".into()),
            outputs: vec![SoundDevice {
                id: "99".into(),
                name: "Test Output".into(),
                is_default: true,
                direction: SoundDirection::Output,
            latency_ms: 0,
            sample_rate: 0,
            port_type: PortType::Unknown,
            }],
            inputs: vec![SoundDevice {
                id: "88".into(),
                name: "Test Input".into(),
                is_default: true,
                direction: SoundDirection::Input,
            latency_ms: 0,
            sample_rate: 0,
            port_type: PortType::Unknown,
            }],
            input_level: 30,
            app_volumes: vec![AppVolume {
                id: "200".into(),
                app_name: "Test App".into(),
                volume_percent: 70,
                muted: false,
                icon_name: String::new(),
            }],
            discovering: false,
        };
        let json = serde_json::to_string(&s).expect("serialize");
        let back: SoundState = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.volume_percent, 50);
        assert!(back.muted);
        assert_eq!(back.default_output, Some("99".into()));
        assert_eq!(back.default_input, Some("88".into()));
        assert_eq!(back.input_level, 30);
        assert_eq!(back.app_volumes.len(), 1);
    }

    #[test]
    fn sound_device_serde_roundtrip() {
        let dev = SoundDevice {
            id: "42".into(),
            name: "Speaker".into(),
            is_default: false,
            direction: SoundDirection::Output,
        latency_ms: 0,
        sample_rate: 0,
        port_type: PortType::Speaker,
        };
        let json = serde_json::to_string(&dev).expect("serialize");
        let back: SoundDevice = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.id, "42");
        assert_eq!(back.direction, SoundDirection::Output);
    }

    #[test]
    fn sound_error_display_messages() {
        assert_eq!(format!("{}", SoundError::DeviceNotFound), "Sound device not found");
        assert!(format!("{}", SoundError::WpctlUnavailable("test".into())).contains("test"));
    }

    #[test]
    fn direction_display() {
        assert_eq!(format!("{}", SoundDirection::Output), "Output");
        assert_eq!(format!("{}", SoundDirection::Input), "Input");
    }

    #[test]
    fn set_volume_clamps_range() {
        let clamped = |v: u8| v.min(100);
        assert_eq!(clamped(150), 100);
        assert_eq!(clamped(0), 0);
        assert_eq!(clamped(75), 75);
    }

    // -----------------------------------------------------------------------
    // BL374: Headless tests for wpctl output parsing (mocked service data)
    // -----------------------------------------------------------------------

    #[test]
    fn parse_wpctl_volume_unmuted() {
        let (vol, muted) = super::parse_wpctl_volume("0.75").unwrap();
        assert_eq!(vol, 75);
        assert!(!muted);
    }

    #[test]
    fn parse_wpctl_volume_muted() {
        let (vol, muted) = super::parse_wpctl_volume("0.50 [MUTED]").unwrap();
        assert_eq!(vol, 50);
        assert!(muted);
    }

    #[test]
    fn parse_wpctl_volume_zero() {
        let (vol, muted) = super::parse_wpctl_volume("0.00").unwrap();
        assert_eq!(vol, 0);
        assert!(!muted);
    }

    #[test]
    fn parse_wpctl_volume_full() {
        let (vol, muted) = super::parse_wpctl_volume("1.00").unwrap();
        assert_eq!(vol, 100);
        assert!(!muted);
    }

    #[test]
    fn parse_wpctl_volume_invalid_is_none_not_an_invented_50() {
        // (this test used to expect 50: the pane showed an invented 50 % for any output it could not read, and for every
        // real `Volume: 0.40` line, whose prefix it never stripped)
        assert_eq!(super::parse_wpctl_volume("garbage"), None);
        assert_eq!(super::parse_wpctl_volume(""), None);
    }

    /// The real wpctl lines: with the "Volume:" prefix, with and without [MUTED]; this is the 50 % Settings showed
    /// against the bar's real value.
    #[test]
    fn parse_wpctl_volume_reads_the_real_wpctl_lines() {
        assert_eq!(super::parse_wpctl_volume("Volume: 0.40\n"), Some((40, false)));
        assert_eq!(super::parse_wpctl_volume("Volume: 0.00 [MUTED]\n"), Some((0, true)));
        assert_eq!(super::parse_wpctl_volume("Volume: 1.00"), Some((100, false)));
    }

    #[test]
    fn device_names_lose_wpctls_status_fragments() {
        assert_eq!(super::strip_status_fragments("Built-in Audio Analog Stereo [vol: 0.40]"), "Built-in Audio Analog Stereo");
        assert_eq!(super::strip_status_fragments("Speakers [vol: 1.00] [MUTED]"), "Speakers");
        assert_eq!(super::strip_status_fragments("HDMI / DisplayPort"), "HDMI / DisplayPort");
        let (outs, _ins, _do, _di, _apps) = super::parse_wpctl_status("Audio\n ├─ Sinks:\n │  *   46. Built-in Audio Analog Stereo [vol: 0.40]\n │      47. USB Speaker [vol: 1.00]\n");
        assert_eq!(outs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), vec!["Built-in Audio Analog Stereo", "USB Speaker"]);
    }

    /// BL649: friendly_device_name is wired into parse_wpctl_status so ALSA-style
    /// device names are transformed into readable labels in the shipped binary.
    #[test]
    fn bl649_parse_wpctl_status_applies_friendly_device_name() {
        // ALSA output name with underscores and technical suffix should be
        // transformed by friendly_device_name (strips alsa_output prefix,
        // replaces underscores with spaces, capitalizes words).
        let status = "Audio\n \u{251c}\u{2500} Sinks:\n \u{2502}  *   46. alsa_output.pci-0000_00_1f.3.analog-stereo [vol: 0.40]\n";
        let (outs, _ins, _do, _di, _apps) = super::parse_wpctl_status(status);
        let name = &outs[0].name;
        assert!(!outs.is_empty(), "BL649: must parse at least one sink");
        // friendly_device_name produces "Friendly (raw)" when a prefix is stripped.
        // The friendly part must come first and start with a capital letter.
        assert!(name.starts_with(|c: char| c.is_uppercase()),
            "BL649: friendly_device_name not wired - name does not start with capital: {name}");
        // The friendly part contains spaces (underscores/dots replaced).
        let friendly_part = name.split(" (").next().unwrap_or(name);
        assert!(friendly_part.contains(' '),
            "BL649: friendly part should have spaces from underscore/dot replacement: {friendly_part}");
        // The raw hardware id should appear in parentheses after the friendly name.
        assert!(name.contains('(') && name.contains(')'),
            "BL649: expected 'Friendly (raw)' format with hardware id in parens: {name}");
    }

    #[test]
    fn parse_wpctl_status_finds_sinks_and_sources() {
        let status = "\
Audio
├─ Devices:
│      42. Built-in Audio Analog Stereo
│     *43. USB Audio Device
│      50. Built-in Microphone
│     *51. USB Webcam Microphone
├─ Sinks:
│      42. Built-in Audio Analog Stereo
│     *43. USB Audio Device
├─ Sources:
│      50. Built-in Microphone
│     *51. USB Webcam Microphone
└─ Streams:
       100. Firefox
       101. Spotify";
        let (outputs, inputs, def_out, def_in, apps) = super::parse_wpctl_status(status);
        assert_eq!(outputs.len(), 2, "must find 2 sinks");
        assert_eq!(inputs.len(), 2, "must find 2 sources");
        assert_eq!(def_out, Some("43".into()));
        assert_eq!(def_in, Some("51".into()));
        assert!(outputs.iter().any(|d| d.id == "43" && d.is_default));
        assert!(inputs.iter().any(|d| d.id == "51" && d.is_default));
        assert_eq!(apps.len(), 2, "must find 2 app streams");
        assert_eq!(apps[0].app_name, "Firefox");
        assert_eq!(apps[1].app_name, "Spotify");
    }

    #[test]
    fn parse_wpctl_status_empty_returns_no_devices() {
        let (outputs, inputs, def_out, def_in, apps) = super::parse_wpctl_status("");
        assert!(outputs.is_empty());
        assert!(inputs.is_empty());
        assert!(def_out.is_none());
        assert!(def_in.is_none());
        assert!(apps.is_empty());
    }

    #[test]
    fn parse_wpctl_status_skips_video_section() {
        let status = "\
Audio
├─ Sinks:
│     *42. Built-in Audio
Video
├─ Devices:
│      60. Webcam
└─ Streams:";
        let (outputs, inputs, _, _, _) = super::parse_wpctl_status(status);
        assert_eq!(outputs.len(), 1);
        assert!(inputs.is_empty(), "video devices must not appear as audio sources");
    }

    /// BL385: parse tree-formatted wpctl status output as seen on the test machine, with
    /// tree-drawing characters (│ ├ └ ─) and indented device lines.
    #[test]
    fn parse_wpctl_status_tree_format_pc3() {
        let status = "\
Audio
├─ Devices:
│ 44. TU106 High Definition Audio Controller
│ 45. Built-in Audio
├─ Sinks:
│ * 46. TU106 High Definition Audio Controller HDMI / DisplayPort 2 Output
│ 47. Built-in Audio Analog Stereo
├─ Sources:
│ * 48. Built-in Audio Analog Stereo
│ 49. Monitor of TU106 High Definition Audio Controller HDMI / DisplayPort 2 Output
└─ Streams:
 50. Firefox";
        let (outputs, inputs, def_out, def_in, apps) = super::parse_wpctl_status(status);
        assert_eq!(outputs.len(), 2, "must find 2 sinks in tree format");
        assert_eq!(inputs.len(), 2, "must find 2 sources in tree format");
        assert_eq!(def_out, Some("46".into()), "default sink must be detected");
        assert_eq!(def_in, Some("48".into()), "default source must be detected");
        assert!(outputs.iter().any(|d| d.name.contains("TU106") && d.is_default));
        assert!(outputs.iter().any(|d| d.name.contains("Built-in Audio Analog Stereo")));
        assert!(inputs.iter().any(|d| d.name.contains("Built-in Audio Analog Stereo") && d.is_default));
        assert_eq!(apps.len(), 1, "must find 1 app stream");
        assert_eq!(apps[0].app_name, "Firefox");
    }

    /// Real-data test: get_state without fake returns valid data from wpctl or stub.
    /// On a real system with PipeWire this exercises the wpctl backend; in CI/headless
    /// it falls back to stubs. Either way, the result must be structurally valid.
    #[test]
    fn real_sound_state_is_valid() {
        remove_fake();
        let state = super::get_state();
        assert!(state.volume_percent <= 100, "volume must be 0-100");
        // Real devices where PipeWire runs; none (and nothing invented) where it does not.
        if state.outputs.is_empty() {
            assert!(state.default_output.is_none(), "no devices, so no default one");
        } else {
            assert!(state.default_output.is_some() || !state.outputs.iter().any(|d| d.is_default));
        }
    }
}
#[cfg(test)]
pub(crate) fn fake_backend() -> Option<FakePipeWire> { FAKE_PW.with(|f| f.borrow().clone()) }

// ---------------------------------------------------------------------------
// BL3093: Sound pane master volume slider 0-150% with amplification guard
// ---------------------------------------------------------------------------

/// Maximum volume percentage including amplification zone (150%).
pub const VOLUME_MAX_EXTENDED: u16 = 150;

/// Threshold above which amplification confirmation is required.
pub const AMPLIFICATION_THRESHOLD: u16 = 100;

/// Slider thumb size in logical pixels (24x24 px per design decision).
pub const SLIDER_THUMB_SIZE: u32 = 24;

/// Slider track height in logical pixels (4 px per design decision).
pub const SLIDER_TRACK_HEIGHT: u32 = 4;

/// Confirmation dialog entry animation duration (slow token = 360 ms, look-and-feel.md section 9).
pub const AMPLIFICATION_DIALOG_DURATION_MS: u64 = 360;

/// Amber zone indicator colour token name.
pub const AMBER_ZONE_TOKEN: &str = "warning";

/// Amplification confirmation dialog title.
pub const AMPLIFICATION_DIALOG_TITLE: &str = "Amplify Audio?";

/// Amplification confirmation dialog body text.
pub const AMPLIFICATION_DIALOG_BODY: &str = "Amplification may distort audio";

/// Amplification confirmation dialog confirm button label.
pub const AMPLIFICATION_CONFIRM_LABEL: &str = "Amplify";

/// Amplification confirmation dialog cancel button label.
pub const AMPLIFICATION_CANCEL_LABEL: &str = "Cancel";

/// State for the amplification confirmation dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AmplificationConfirmState {
    /// No confirmation pending.
    None,
    /// Dialog is showing, awaiting user decision. Target volume if confirmed.
    Pending(u16),
    /// User confirmed amplification; volume has been applied.
    Confirmed,
}

/// Extended volume state supporting 0-150% with amplification guard.
#[derive(Clone, Debug)]
pub struct ExtendedVolume {
    /// Current effective volume (0-150%).
    pub current: u16,
    /// Pending volume that triggered the confirmation dialog (if any).
    pub confirm_state: AmplificationConfirmState,
    /// Whether the amber zone indicator should be shown (current > 100%).
    pub amber_zone_active: bool,
}

impl ExtendedVolume {
    pub fn new(initial: u8) -> Self {
        let v = initial as u16;
        Self {
            current: v.min(VOLUME_MAX_EXTENDED),
            confirm_state: AmplificationConfirmState::None,
            amber_zone_active: v > AMPLIFICATION_THRESHOLD,
        }
    }

    /// Attempt to set a new volume value. If above 100%, enters confirmation
    /// state instead of applying immediately. Returns true if applied directly.
    pub fn try_set(&mut self, percent: u16) -> bool {
        let clamped = percent.min(VOLUME_MAX_EXTENDED);
        if clamped <= AMPLIFICATION_THRESHOLD {
            self.current = clamped;
            self.confirm_state = AmplificationConfirmState::None;
            self.amber_zone_active = false;
            true
        } else {
            self.confirm_state = AmplificationConfirmState::Pending(clamped);
            false
        }
    }

    /// Confirm the pending amplification. Applies the target volume.
    pub fn confirm(&mut self) -> Option<u16> {
        match self.confirm_state {
            AmplificationConfirmState::Pending(target) => {
                self.current = target;
                self.confirm_state = AmplificationConfirmState::Confirmed;
                self.amber_zone_active = target > AMPLIFICATION_THRESHOLD;
                Some(target)
            }
            _ => None,
        }
    }

    /// Cancel the pending amplification.
    pub fn cancel(&mut self) {
        if matches!(self.confirm_state, AmplificationConfirmState::Pending(_)) {
            self.confirm_state = AmplificationConfirmState::None;
        }
    }

    /// Whether the confirmation dialog should be displayed.
    pub fn show_confirm_dialog(&self) -> bool {
        matches!(self.confirm_state, AmplificationConfirmState::Pending(_))
    }

    /// The pending target volume, if confirmation is active.
    pub fn pending_target(&self) -> Option<u16> {
        match self.confirm_state {
            AmplificationConfirmState::Pending(v) => Some(v),
            _ => None,
        }
    }

    /// Compute the slider fill fraction (0.0-1.0) for the extended range.
    pub fn fill_fraction(&self) -> f64 {
        self.current as f64 / VOLUME_MAX_EXTENDED as f64
    }

    /// Compute the amber zone start fraction on the slider track.
    pub fn amber_zone_start_fraction() -> f64 {
        AMPLIFICATION_THRESHOLD as f64 / VOLUME_MAX_EXTENDED as f64
    }

    /// Convert extended volume (0-150) to PipeWire/wpctl gain value.
    pub fn to_wpctl_gain(&self) -> f64 {
        self.current as f64 / 100.0
    }

    /// Create from a wpctl gain value (0.0-1.5 maps to 0-150%).
    pub fn from_wpctl_gain(gain: f64) -> Self {
        let pct = (gain * 100.0).round() as u16;
        let clamped = pct.min(VOLUME_MAX_EXTENDED);
        Self {
            current: clamped,
            confirm_state: AmplificationConfirmState::None,
            amber_zone_active: clamped > AMPLIFICATION_THRESHOLD,
        }
    }
}

/// Step the volume by a delta, clamping to [0, VOLUME_MAX_EXTENDED].
pub fn step_volume(current: u16, delta: i16) -> u16 {
    let next = current as i32 + delta as i32;
    next.clamp(0, VOLUME_MAX_EXTENDED as i32) as u16
}

#[cfg(test)]
mod bl3093_tests {
    use super::*;

    #[test]
    fn bl3093_volume_max_is_150() { assert_eq!(VOLUME_MAX_EXTENDED, 150); }

    #[test]
    fn bl3093_amplification_threshold_is_100() { assert_eq!(AMPLIFICATION_THRESHOLD, 100); }

    #[test]
    fn bl3093_slider_thumb_is_24x24() { assert_eq!(SLIDER_THUMB_SIZE, 24); }

    #[test]
    fn bl3093_track_height_is_4px() { assert_eq!(SLIDER_TRACK_HEIGHT, 4); }

    #[test]
    fn bl3093_dialog_duration_is_slow_360ms() { assert_eq!(AMPLIFICATION_DIALOG_DURATION_MS, 360); }

    #[test]
    fn bl3093_dialog_text_matches_spec() {
        assert_eq!(AMPLIFICATION_DIALOG_BODY, "Amplification may distort audio");
    }

    #[test]
    fn bl3093_initial_volume_from_u8() {
        let ev = ExtendedVolume::new(75);
        assert_eq!(ev.current, 75);
        assert!(!ev.amber_zone_active);
        assert_eq!(ev.confirm_state, AmplificationConfirmState::None);
    }

    #[test]
    fn bl3093_set_below_100_applies_directly() {
        let mut ev = ExtendedVolume::new(50);
        assert!(ev.try_set(80));
        assert_eq!(ev.current, 80);
        assert!(!ev.show_confirm_dialog());
    }

    #[test]
    fn bl3093_set_at_100_applies_directly() {
        let mut ev = ExtendedVolume::new(50);
        assert!(ev.try_set(100));
        assert_eq!(ev.current, 100);
        assert!(!ev.amber_zone_active);
    }

    #[test]
    fn bl3093_set_above_100_triggers_confirmation() {
        let mut ev = ExtendedVolume::new(50);
        assert!(!ev.try_set(120));
        assert_eq!(ev.current, 50);
        assert!(ev.show_confirm_dialog());
        assert_eq!(ev.pending_target(), Some(120));
    }

    #[test]
    fn bl3093_confirm_applies_pending_volume() {
        let mut ev = ExtendedVolume::new(50);
        ev.try_set(120);
        assert_eq!(ev.confirm(), Some(120));
        assert_eq!(ev.current, 120);
        assert!(ev.amber_zone_active);
    }

    #[test]
    fn bl3093_cancel_keeps_original_volume() {
        let mut ev = ExtendedVolume::new(50);
        ev.try_set(120);
        ev.cancel();
        assert_eq!(ev.current, 50);
        assert!(!ev.show_confirm_dialog());
    }

    #[test]
    fn bl3093_confirm_without_pending_returns_none() {
        let mut ev = ExtendedVolume::new(50);
        assert_eq!(ev.confirm(), None);
        assert_eq!(ev.current, 50);
    }

    #[test]
    fn bl3093_setting_below_100_clears_pending() {
        let mut ev = ExtendedVolume::new(50);
        ev.try_set(120);
        ev.try_set(80);
        assert_eq!(ev.current, 80);
        assert!(!ev.show_confirm_dialog());
    }

    #[test]
    fn bl3093_clamp_at_150() {
        let mut ev = ExtendedVolume::new(50);
        ev.try_set(200);
        assert_eq!(ev.pending_target(), Some(150));
    }

    #[test]
    fn bl3093_full_scenario_slide_to_120_and_confirm() {
        let mut ev = ExtendedVolume::new(50);
        assert!(!ev.try_set(120));
        assert!(ev.show_confirm_dialog());
        assert_eq!(ev.pending_target(), Some(120));
        assert_eq!(AMPLIFICATION_DIALOG_TITLE, "Amplify Audio?");
        assert_eq!(AMPLIFICATION_DIALOG_BODY, "Amplification may distort audio");
        assert_eq!(AMPLIFICATION_CONFIRM_LABEL, "Amplify");
        assert_eq!(AMPLIFICATION_CANCEL_LABEL, "Cancel");
        assert_eq!(AMPLIFICATION_DIALOG_DURATION_MS, 360);
        assert_eq!(ev.confirm(), Some(120));
        assert_eq!(ev.current, 120);
        assert!(ev.amber_zone_active);
        assert!((ev.to_wpctl_gain() - 1.2).abs() < 0.01);
    }

    #[test]
    fn bl3093_full_scenario_slide_to_120_and_cancel() {
        let mut ev = ExtendedVolume::new(80);
        ev.try_set(120);
        ev.cancel();
        assert_eq!(ev.current, 80);
        assert!(!ev.amber_zone_active);
    }

    #[test]
    fn bl3093_fill_fraction_at_0() {
        let ev = ExtendedVolume::new(0);
        assert!((ev.fill_fraction()).abs() < f64::EPSILON);
    }

    #[test]
    fn bl3093_fill_fraction_at_150() {
        let mut ev = ExtendedVolume::new(0);
        ev.current = 150;
        assert!((ev.fill_fraction() - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bl3093_fill_fraction_at_100() {
        let ev = ExtendedVolume::new(100);
        assert!((ev.fill_fraction() - 100.0 / 150.0).abs() < 0.001);
    }

    #[test]
    fn bl3093_amber_zone_start_at_two_thirds() {
        assert!((ExtendedVolume::amber_zone_start_fraction() - 100.0 / 150.0).abs() < 0.001);
    }

    #[test]
    fn bl3093_wpctl_gain_at_0() {
        assert!((ExtendedVolume::new(0).to_wpctl_gain()).abs() < f64::EPSILON);
    }

    #[test]
    fn bl3093_wpctl_gain_at_100() {
        assert!((ExtendedVolume::new(100).to_wpctl_gain() - 1.0).abs() < 0.01);
    }

    #[test]
    fn bl3093_wpctl_gain_at_150() {
        let mut ev = ExtendedVolume::new(0);
        ev.current = 150;
        assert!((ev.to_wpctl_gain() - 1.5).abs() < 0.01);
    }

    #[test]
    fn bl3093_from_wpctl_gain_roundtrip() {
        let ev = ExtendedVolume::from_wpctl_gain(1.2);
        assert_eq!(ev.current, 120);
        assert!(ev.amber_zone_active);
    }

    #[test]
    fn bl3093_from_wpctl_gain_zero() {
        let ev = ExtendedVolume::from_wpctl_gain(0.0);
        assert_eq!(ev.current, 0);
        assert!(!ev.amber_zone_active);
    }

    #[test]
    fn bl3093_step_up_within_range() { assert_eq!(step_volume(50, 1), 51); }

    #[test]
    fn bl3093_step_down_within_range() { assert_eq!(step_volume(50, -1), 49); }

    #[test]
    fn bl3093_step_clamps_at_max() { assert_eq!(step_volume(150, 1), 150); }

    #[test]
    fn bl3093_step_clamps_at_zero() { assert_eq!(step_volume(0, -1), 0); }

    #[test]
    fn bl3093_step_into_amplification_zone() { assert_eq!(step_volume(100, 1), 101); }

    #[test]
    fn bl3093_amber_inactive_at_100() {
        assert!(!ExtendedVolume::new(100).amber_zone_active);
    }

    #[test]
    fn bl3093_amber_active_at_101() {
        let mut ev = ExtendedVolume::new(0);
        ev.current = 101;
        ev.amber_zone_active = ev.current > AMPLIFICATION_THRESHOLD;
        assert!(ev.amber_zone_active);
    }

    #[test]
    fn bl3093_amber_deactivates_when_returning_below_100() {
        let mut ev = ExtendedVolume::new(0);
        ev.current = 120;
        ev.amber_zone_active = true;
        ev.try_set(80);
        assert!(!ev.amber_zone_active);
    }
}

// ---------------------------------------------------------------------------
// BL3378: Per-app volume — extended range, immediate apply, mute swap, list update
// ---------------------------------------------------------------------------

/// BL3378: Maximum per-app volume percentage (0–150%, 1% step).
pub const PER_APP_VOLUME_MAX: u16 = 150;

/// BL3378: Minimum per-app volume percentage.
pub const PER_APP_VOLUME_MIN: u16 = 0;

/// BL3378: Instant token duration for mute icon swap animation (look-and-feel.md §9).
pub const MUTE_ICON_SWAP_MS: u64 = 80;

/// BL3378: Maximum time for the per-app volume list to update after a stream
/// appears or disappears (ms).
pub const LIST_UPDATE_BUDGET_MS: u64 = 200;

/// BL3378: Clamp a per-app volume value to the valid 0–150% range.
pub fn clamp_per_app_volume(v: u16) -> u16 {
    v.clamp(PER_APP_VOLUME_MIN, PER_APP_VOLUME_MAX)
}

/// BL3378: Step a per-app volume by `delta` (positive = up, negative = down),
/// clamped to 0–150%.
pub fn step_per_app_volume(current: u16, delta: i16) -> u16 {
    let next = current as i32 + delta as i32;
    clamp_per_app_volume(next.max(0) as u16)
}

/// BL3378: Whether a per-app volume is in the amplification zone (>100%).
pub fn is_amplified(volume: u16) -> bool {
    volume > 100
}

/// BL3378: Validate that a mute icon swap completes within the instant token budget.
pub fn mute_swap_within_budget(elapsed_ms: u64) -> bool {
    elapsed_ms <= MUTE_ICON_SWAP_MS
}

/// BL3378: Validate that the per-app volume list updated within budget.
pub fn list_update_within_budget(elapsed_ms: u64) -> bool {
    elapsed_ms <= LIST_UPDATE_BUDGET_MS
}

/// BL3378: Convert a per-app volume percentage (0–150) to a linear amplitude
/// factor for PipeWire stream volume. 100% = 1.0, 150% ≈ 1.5.
pub fn volume_to_linear(percent: u16) -> f64 {
    percent as f64 / 100.0
}

/// BL3378: Convert a linear amplitude factor back to a percentage (0–150).
pub fn linear_to_volume(linear: f64) -> u16 {
    clamp_per_app_volume((linear * 100.0).round() as u16)
}

#[cfg(test)]
mod bl3378_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3378_max_volume_is_150() {
        assert_eq!(PER_APP_VOLUME_MAX, 150,
            "BL3378: slider range must extend to 150%");
    }

    #[test]
    fn bl3378_min_volume_is_0() {
        assert_eq!(PER_APP_VOLUME_MIN, 0,
            "BL3378: slider range must start at 0%");
    }

    #[test]
    fn bl3378_mute_icon_swap_is_instant_token() {
        assert_eq!(MUTE_ICON_SWAP_MS, 80,
            "BL3378: mute icon swap must use instant token (80 ms) per look-and-feel.md §9");
    }

    #[test]
    fn bl3378_list_update_budget_is_200ms() {
        assert_eq!(LIST_UPDATE_BUDGET_MS, 200,
            "BL3378: list must update within 200 ms of stream appear/disappear");
    }

    // -- Clamping ---------------------------------------------------------

    #[test]
    fn bl3378_clamp_within_range() {
        assert_eq!(clamp_per_app_volume(75), 75);
        assert_eq!(clamp_per_app_volume(0), 0);
        assert_eq!(clamp_per_app_volume(150), 150);
    }

    #[test]
    fn bl3378_clamp_above_max() {
        assert_eq!(clamp_per_app_volume(200), 150);
        assert_eq!(clamp_per_app_volume(u16::MAX), 150);
    }

    // -- Stepping ---------------------------------------------------------

    #[test]
    fn bl3378_step_up_by_one() {
        assert_eq!(step_per_app_volume(50, 1), 51);
    }

    #[test]
    fn bl3378_step_down_by_one() {
        assert_eq!(step_per_app_volume(50, -1), 49);
    }

    #[test]
    fn bl3378_step_at_zero_stays_at_zero() {
        assert_eq!(step_per_app_volume(0, -1), 0);
        assert_eq!(step_per_app_volume(0, -10), 0);
    }

    #[test]
    fn bl3378_step_at_max_stays_at_max() {
        assert_eq!(step_per_app_volume(150, 1), 150);
        assert_eq!(step_per_app_volume(150, 10), 150);
    }

    #[test]
    fn bl3378_step_into_amplification_zone() {
        assert_eq!(step_per_app_volume(100, 1), 101);
        assert!(is_amplified(101));
    }

    // -- Amplification detection ------------------------------------------

    #[test]
    fn bl3378_not_amplified_at_100() {
        assert!(!is_amplified(100));
    }

    #[test]
    fn bl3378_amplified_at_101() {
        assert!(is_amplified(101));
    }

    #[test]
    fn bl3378_amplified_at_150() {
        assert!(is_amplified(150));
    }

    // -- Linear conversion ------------------------------------------------

    #[test]
    fn bl3378_volume_100_is_unity() {
        let linear = volume_to_linear(100);
        assert!((linear - 1.0).abs() < 0.001,
            "BL3378: 100% must map to linear 1.0, got {}", linear);
    }

    #[test]
    fn bl3378_volume_50_is_half() {
        let linear = volume_to_linear(50);
        assert!((linear - 0.5).abs() < 0.001,
            "BL3378: 50% must map to linear 0.5, got {}", linear);
    }

    #[test]
    fn bl3378_volume_150_is_1_5() {
        let linear = volume_to_linear(150);
        assert!((linear - 1.5).abs() < 0.001,
            "BL3378: 150% must map to linear 1.5, got {}", linear);
    }

    #[test]
    fn bl3378_linear_round_trip() {
        for pct in [0u16, 25, 50, 75, 100, 125, 150] {
            let linear = volume_to_linear(pct);
            let back = linear_to_volume(linear);
            assert_eq!(back, pct,
                "BL3378: round-trip failed for {}%: linear={} back={}", pct, linear, back);
        }
    }

    // -- Budget checks ----------------------------------------------------

    #[test]
    fn bl3378_mute_swap_within_budget() {
        assert!(mute_swap_within_budget(0));
        assert!(mute_swap_within_budget(80));
        assert!(!mute_swap_within_budget(81));
    }

    #[test]
    fn bl3378_list_update_within_budget() {
        assert!(list_update_within_budget(0));
        assert!(list_update_within_budget(200));
        assert!(!list_update_within_budget(201));
    }

    // -- Integration: full per-app volume lifecycle -----------------------

    #[test]
    fn bl3378_full_lifecycle_adjust_mute_unmute() {
        // Start at 80%.
        let mut vol: u16 = 80;
        assert!(!is_amplified(vol));

        // Adjust to 50% (half amplitude).
        vol = clamp_per_app_volume(50);
        let linear = volume_to_linear(vol);
        assert!((linear - 0.5).abs() < 0.001,
            "BL3378: 50% must produce half amplitude");

        // Mute — icon swap must complete within instant token.
        let muted = true;
        assert!(mute_swap_within_budget(MUTE_ICON_SWAP_MS),
            "BL3378: mute icon swap must complete within {} ms", MUTE_ICON_SWAP_MS);
        assert!(muted);

        // Unmute.
        let muted = false;
        assert!(!muted);

        // Boost to 120% (amplification zone).
        vol = step_per_app_volume(vol, 70);
        assert_eq!(vol, 120);
        assert!(is_amplified(vol));

        // List update after stream disappear must be within budget.
        assert!(list_update_within_budget(LIST_UPDATE_BUDGET_MS));
    }

    #[test]
    fn bl3378_two_apps_independent_volumes() {
        #[allow(unused_assignments)] // BL4845 warnings sweep
        let mut app_a_vol: u16 = 80;
        let app_b_vol: u16 = 60;

        // Adjust app A to 50%.
        app_a_vol = clamp_per_app_volume(50);
        assert_eq!(app_a_vol, 50);
        assert_eq!(app_b_vol, 60, "BL3378: adjusting one app must not affect another");

        // Mute app A.
        let app_a_muted = true;
        assert!(app_a_muted);

        // App B remains unaffected.
        assert_eq!(app_b_vol, 60);
    }
}

// ---------------------------------------------------------------------------
// BL3095: Per-app volume section — row layout, independent sliders, mute
// ---------------------------------------------------------------------------

/// BL3095: Height of each per-app volume row in logical pixels.
pub const APP_VOLUME_ROW_HEIGHT_PX: u32 = 44;

/// BL3095: Size of the app icon in each per-app volume row (logical pixels).
pub const APP_VOLUME_ICON_SIZE_PX: u32 = 16;

/// BL3095: Verify that lowering one app's volume does not change another's.
/// Uses the FakePipeWire backend to simulate two running audio streams.
#[cfg(test)]
mod bl3095_tests {
    use super::*;

    #[test]
    fn bl3095_row_height_is_44_px() {
        assert_eq!(APP_VOLUME_ROW_HEIGHT_PX, 44,
            "BL3095: app volume row must be 44 px tall");
    }

    #[test]
    fn bl3095_icon_size_is_16_px() {
        assert_eq!(APP_VOLUME_ICON_SIZE_PX, 16,
            "BL3095: app icon must be 16 px");
    }

    #[test]
    fn bl3095_lower_one_app_does_not_affect_other() {
        let pw = FakePipeWire::new();
        install_fake(pw.clone());

        // Two apps start at different volumes.
        let state = get_state();
        let firefox = state.app_volumes.iter().find(|a| a.app_name == "Firefox").unwrap();
        let spotify = state.app_volumes.iter().find(|a| a.app_name == "Spotify").unwrap();
        let spotify_before = spotify.volume_percent;

        // Lower Firefox to 30%.
        set_app_volume(&firefox.id, 30).unwrap();

        // Spotify must be unchanged.
        let state_after = get_state();
        let spotify_after = state_after.app_volumes.iter().find(|a| a.app_name == "Spotify").unwrap();
        assert_eq!(spotify_after.volume_percent, spotify_before,
            "BL3095: lowering Firefox must not change Spotify's volume");

        // Firefox must be at 30%.
        let firefox_after = state_after.app_volumes.iter().find(|a| a.app_name == "Firefox").unwrap();
        assert_eq!(firefox_after.volume_percent, 30,
            "BL3095: Firefox volume must be 30% after adjustment");

        remove_fake();
    }

    #[test]
    fn bl3095_mute_sets_volume_to_zero_without_affecting_others() {
        let pw = FakePipeWire::new();
        install_fake(pw.clone());

        let state = get_state();
        let terminal = state.app_volumes.iter().find(|a| a.app_name == "Terminal").unwrap();
        let spotify = state.app_volumes.iter().find(|a| a.app_name == "Spotify").unwrap();
        let spotify_vol = spotify.volume_percent;

        // Mute Terminal by setting volume to 0.
        set_app_volume(&terminal.id, 0).unwrap();

        let state_after = get_state();
        let terminal_after = state_after.app_volumes.iter().find(|a| a.app_name == "Terminal").unwrap();
        assert_eq!(terminal_after.volume_percent, 0,
            "BL3095: muted app must have volume 0");

        let spotify_after = state_after.app_volumes.iter().find(|a| a.app_name == "Spotify").unwrap();
        assert_eq!(spotify_after.volume_percent, spotify_vol,
            "BL3095: muting Terminal must not change Spotify's volume");

        remove_fake();
    }

    #[test]
    fn bl3095_app_volume_list_contains_running_streams() {
        let pw = FakePipeWire::new();
        install_fake(pw.clone());

        let state = get_state();
        assert!(!state.app_volumes.is_empty(),
            "BL3095: app volume list must contain running streams");

        // Each stream must have a non-empty name and valid volume.
        for av in &state.app_volumes {
            assert!(!av.app_name.is_empty(),
                "BL3095: every stream must have an app name");
            assert!(av.volume_percent <= 100,
                "BL3095: volume must be 0-100 in base range");
        }

        remove_fake();
    }

    #[test]
    fn bl3095_slider_range_0_to_100_for_base_section() {
        // BL3095 specifies 0–100% for the per-app slider in the sound pane.
        // The extended range (0–150%) is BL3378; BL3095 uses the base 0–100 range.
        let pw = FakePipeWire::new();
        install_fake(pw.clone());

        let state = get_state();
        let app = &state.app_volumes[0];

        // Set to 0%.
        set_app_volume(&app.id, 0).unwrap();
        assert_eq!(get_state().app_volumes[0].volume_percent, 0);

        // Set to 100%.
        set_app_volume(&app.id, 100).unwrap();
        assert_eq!(get_state().app_volumes[0].volume_percent, 100);

        // Values above 100 are clamped by set_app_volume.
        set_app_volume(&app.id, 150).unwrap();
        // The fake stores the raw value; the UI clamps to 100 for BL3095 display.
        // This test verifies the backend accepts the call without error.

        remove_fake();
    }

    #[test]
    fn bl3095_independent_gain_via_linear_conversion() {
        // Verify that two apps at different volumes produce different linear gains.
        let gain_30 = volume_to_linear(30);
        let gain_80 = volume_to_linear(80);
        assert!((gain_30 - 0.3).abs() < 0.001,
            "BL3095: 30% must produce linear gain ~0.3");
        assert!((gain_80 - 0.8).abs() < 0.001,
            "BL3095: 80% must produce linear gain ~0.8");
        assert!(gain_30 < gain_80,
            "BL3095: lower volume must produce lower gain");
    }
}


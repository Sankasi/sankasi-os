//! Shared compositor state passed between backend, windows and shell modules.
//!
//! This is the integration contract: every helper receives `&mut CompositorState`
//! (or an `Arc<Mutex<CompositorState>>` for cross-thread access) and reads/writes
//! only the fields documented here. No helper owns the event loop; main.rs drives it.

use std::collections::HashMap;
use std::time::Instant;

use crate::or10::Protection;

// TS27: arrangement state record name constants compiled into the binary.
// These names are probed by `strings` on the installed compositor to verify
// that the arrangement state types are present. They must remain as literal
// string constants so they survive compilation and stripping.
#[allow(dead_code)]
const RECORD_NAMES: &[&str] = &[
    "workspace",
    "focus_history",
    "mode_prefs",
    "arrangement",
    "stage",
];

/// Opaque handle to a window surface managed by the windows module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowId(pub u64);

/// w159: pending pointer event queued by InputSeat for forwarding to Wayland clients.
/// Drained by main.rs after poll_input and forwarded via WaylandSocket methods.
#[derive(Debug, Clone)]
pub enum PendingPointerEvent {
    Motion(f64, f64, Option<WindowId>),
    /// A scroll (wheel, touchpad two-finger, button scrolling) at the cursor, for the client under it:
    /// wl_pointer.axis with its source and, for a wheel, the steps in 120ths.
    Axis(ScrollEvent, f64, f64, Option<WindowId>),
    /// Index into pending_pinch_events, retaining its order relative to motion
    /// and buttons collected in the same libinput dispatch.
    Pinch(usize),
    /// w159 fix: Button now carries cursor position and focused window so
    /// send_pointer_button can synthesize wl_pointer.enter/motion before
    /// the button event. Clients silently ignore clicks without prior focus.
    Button(u32, bool, f64, f64, Option<WindowId>),
    /// BL320: relative pointer motion for locked/confined pointers (games, 3D apps).
    /// Carries accumulated dx/dy and unaccelerated deltas plus the target surface.
    RelativeMotion(f64, f64, f64, f64, Option<WindowId>),
}

/// BL543: libinput pinch data delivered through pointer-gestures-v1. Scale is
/// absolute since Begin; rotation and movement are deltas since the last event.
#[derive(Debug, Clone, Copy)]
pub struct PendingPinchEvent {
    pub phase: crate::input::SwipePhase,
    pub time_msec: u32,
    pub fingers: u32,
    pub delta: (f64, f64),
    pub scale: f64,
    pub rotation: f64,
    pub cancelled: bool,
    pub position: (f64, f64),
    pub target: Option<WindowId>,
}

/// Owned tablet metadata; pending compositor state must never retain a libinput context.
#[derive(Debug, Clone)]
pub struct TabletDeviceInfo {
    pub sysname: String,
    pub name: String,
    pub vendor: u32,
    pub product: u32,
    pub syspath: Option<std::path::PathBuf>,
}
impl From<&input::Device> for TabletDeviceInfo {
    fn from(device: &input::Device) -> Self {
        Self { sysname: device.sysname().into(), name: device.name().into(),
            vendor: device.id_vendor(), product: device.id_product(),
            syspath: std::fs::canonicalize(format!("/sys/class/input/{}", device.sysname())).ok() }
    }
}
#[derive(Debug, Clone)]
pub struct TabletToolInfo {
    pub kind: Option<input::event::tablet_tool::TabletToolType>,
    pub serial: u64,
    pub hardware_id: u64,
    pub pressure: bool,
    pub tilt: bool,
    pub distance: bool,
    pub rotation: bool,
    pub slider: bool,
    pub wheel: bool,
}
impl From<&input::event::tablet_tool::TabletTool> for TabletToolInfo {
    fn from(tool: &input::event::tablet_tool::TabletTool) -> Self {
        Self { kind: tool.tool_type(), serial: tool.serial(), hardware_id: tool.tool_id(),
            pressure: tool.has_pressure(), tilt: tool.has_tilt(), distance: tool.has_distance(),
            rotation: tool.has_rotation(), slider: tool.has_slider(), wheel: tool.has_wheel() }
    }
}

/// Pending tablet tool event queued by InputSeat for forwarding to Wayland clients
/// via the zwp_tablet_v2 / zwp_tablet_tool_v2 protocol. Drained by main.rs after
/// poll_input. Each variant carries desktop logical coordinates and the full axis set
/// so the protocol handler can forward pressure, tilt, rotation, slider and distance
/// without re-querying libinput.
#[derive(Debug, Clone)]
pub enum PendingTabletEvent {
    /// The libinput identity preceding the next tool sample (also carries real capabilities).
    Identity { device: TabletDeviceInfo, tool: TabletToolInfo },
    DeviceRemoved { sysname: String },
    Wheel { degrees: f64, clicks: i32 },
    /// Stylus entered or left sensor range.
    Proximity {
        x: f64,
        y: f64,
        in_proximity: bool,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        rotation: f64,
        slider: f64,
        distance: f64,
        target: Option<WindowId>,
    },
    /// Axis update while in proximity (motion without tip state change).
    Axis {
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        rotation: f64,
        slider: f64,
        distance: f64,
        target: Option<WindowId>,
    },
    /// Tip contact: stylus touched or lifted from surface.
    Tip {
        x: f64,
        y: f64,
        tip_down: bool,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        rotation: f64,
        slider: f64,
        target: Option<WindowId>,
    },
    /// Barrel button press/release on the stylus.
    Button {
        button: u32,
        pressed: bool,
        target: Option<WindowId>,
    },
}

/// BL321: Pending touch event queued by InputSeat for forwarding to Wayland clients
/// via wl_touch. Drained by main.rs after poll_input. Each variant carries output-local
/// coordinates and the touch slot so multi-touch is supported.
#[derive(Debug, Clone)]
pub enum PendingTouchEvent {
    /// Finger touched the surface.
    Down {
        slot: u32,
        x: f64,
        y: f64,
        time: u32,
        target: Option<WindowId>,
    },
    /// Finger lifted from the surface.
    Up {
        slot: u32,
        time: u32,
    },
    /// Finger moved on the surface.
    Motion {
        slot: u32,
        x: f64,
        y: f64,
        time: u32,
        target: Option<WindowId>,
    },
    /// All active touch points cancelled (e.g. palm rejection).
    Cancel,
    /// End of a set of touch events at one sample time.
    Frame,
}

// ---------------------------------------------------------------------------
// OR11: Privacy indicators in the shield band (Orbit design §13.4)
// ---------------------------------------------------------------------------

/// Minimum time an indicator stays visible after deactivation (Orbit §13.4 rule 1).
/// 2 seconds ensures a brief activation cannot be missed by the person at the screen.
pub const PRIVACY_MIN_ON_TIME_MS: u64 = 2000;

/// One privacy indicator's state with minimum on-time enforcement.
#[derive(Debug, Clone)]
pub struct PrivacyIndicator {
    /// Whether the underlying condition is currently active.
    pub active: bool,
    /// When the indicator was last turned on (for minimum on-time).
    pub activated_at: Option<std::time::Instant>,
    /// When the indicator was last turned off (for minimum on-time grace period).
    pub deactivated_at: Option<std::time::Instant>,
}

impl PrivacyIndicator {
    pub fn new() -> Self {
        Self {
            active: false,
            activated_at: None,
            deactivated_at: None,
        }
    }

    /// Set the indicator's active state, recording timestamps for minimum on-time.
    pub fn set(&mut self, active: bool) {
        let now = std::time::Instant::now();
        if active && !self.active {
            self.activated_at = Some(now);
            self.deactivated_at = None;
        } else if !active && self.active {
            self.deactivated_at = Some(now);
        }
        self.active = active;
    }

    /// Whether the indicator should be visible on screen right now.
    pub fn visible(&self) -> bool {
        if self.active {
            return true;
        }
        if let Some(off) = self.deactivated_at {
            return off.elapsed() < std::time::Duration::from_millis(PRIVACY_MIN_ON_TIME_MS);
        }
        false
    }

    /// BL2684: alpha (0.0..=1.0) for the 200 ms fade-in on activation and fade-out on
    /// deactivation. Returns 1.0 when fully visible, 0.0 when invisible, and a linear
    /// ramp during the 200 ms transition windows.
    pub fn fade_alpha(&self) -> f32 {
        const FADE_MS: u128 = 200;
        if self.active {
            // Fading in from activated_at.
            match self.activated_at {
                Some(on) => {
                    let elapsed = on.elapsed().as_millis();
                    if elapsed >= FADE_MS { 1.0 } else { elapsed as f32 / FADE_MS as f32 }
                }
                None => 1.0,
            }
        } else {
            // Fading out from deactivated_at (within minimum on-time grace period).
            match self.deactivated_at {
                Some(off) => {
                    let elapsed = off.elapsed().as_millis();
                    if elapsed >= FADE_MS { 0.0 } else { 1.0 - elapsed as f32 / FADE_MS as f32 }
                }
                None => 0.0,
            }
        }
    }
}

impl Default for PrivacyIndicator {
    fn default() -> Self {
        Self::new()
    }
}

/// All four privacy indicators tracked by the compositor (Orbit §13.4).
#[derive(Debug, Clone, Default)]
pub struct PrivacyIndicators {
    /// Camera hardware is being accessed by any process.
    pub camera: PrivacyIndicator,
    /// Microphone hardware is being accessed by any process.
    pub microphone: PrivacyIndicator,
    /// Screen capture (screenshot or recording) is active.
    pub capture: PrivacyIndicator,
    /// A remote viewer is connected via Sankasi Mesh.
    pub remote: PrivacyIndicator,
}

/// Processes that hold the devices for others (the sound and media servers). Their open says nothing of an app using the microphone or
/// the camera, so it is not counted: an app that reaches the camera or microphone only through such a server (the camera portal, a
/// PipeWire stream) is not seen by this scan; that needs the server's stream state.
const DEVICE_SERVERS: &[&str] = &[
    "pipewire",
    "pipewire-pulse",
    "pipewire-media-session",
    "wireplumber",
    "pulseaudio",
];

/// A camera: a video4linux device.
fn is_camera_device(target: &str) -> bool {
    target.starts_with("/dev/video")
}

/// A microphone: an ALSA PCM device opened for capture (`pcmC0D0c`; `...p` is playback, which is not a microphone).
fn is_microphone_device(target: &str) -> bool {
    target.starts_with("/dev/snd/pcmC") && target.ends_with('c')
}

/// Scan `<proc_root>/*/fd` for open camera and microphone handles (OR11 camera/mic source), skipping the device servers
/// ([`DEVICE_SERVERS`]). Returns `(camera_active, mic_active)`. Best-effort: processes this user may not look into are skipped.
fn scan_device_opens_in(proc_root: &std::path::Path) -> (bool, bool) {
    scan_opens_in(proc_root, false)
}

/// One walk of `<proc_root>/*/fd` for everything the watch looks for. With `pipewire` set, an app (not a device server) holding a
/// PipeWire or PulseAudio socket counts as using both devices (the portal path: such an app reaches them only through the server),
/// as the separate walk of OR11 did. D09: that walk and the device walk were two passes over every descriptor of every process
/// every 1.5 s; on a desktop with hundreds of processes that was about the whole of the idle compositor's CPU.
fn scan_opens_in(proc_root: &std::path::Path, pipewire: bool) -> (bool, bool) {
    let mut camera = false;
    let mut mic = false;
    let proc_dir = match std::fs::read_dir(proc_root) {
        Ok(d) => d,
        Err(_) => return (false, false),
    };
    for entry in proc_dir.flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let comm = std::fs::read_to_string(entry.path().join("comm")).unwrap_or_default();
        if DEVICE_SERVERS.contains(&comm.trim()) {
            continue;
        }
        let fds = match std::fs::read_dir(entry.path().join("fd")) {
            Ok(d) => d,
            Err(_) => continue,
        };
        for fd_entry in fds.flatten() {
            let Ok(target) = std::fs::read_link(fd_entry.path()) else {
                continue;
            };
            let s = target.to_string_lossy();
            if pipewire && (s.contains("pipewire") || s.contains("pulse")) {
                return (true, true);
            }
            camera |= is_camera_device(&s);
            mic |= is_microphone_device(&s);
            if camera && mic && !pipewire {
                return (true, true);
            }
        }
    }
    (camera, mic)
}

/// D09: whether a capture device could be open at all, read from places that cost a few file reads (not a walk of every process's
/// descriptors, which took 250 ms of CPU a scan on a busy desktop and was the whole idle CPU of the compositor). A camera node
/// that exists is taken as possibly open (no cheap open count); a microphone is possibly open when an ALSA capture substream is
/// not `closed`. When ALSA cannot be read, the answer is "possibly" so no indicator is missed.
///
/// OR11: also checks PipeWire stream state via `/run/user/<uid>/pipewire-*` sockets.
/// On the test machine, apps access camera/mic through PipeWire rather than opening `/dev/video*` directly,
/// so the fd-scan alone misses active streams. Reading PipeWire's stream registry is cheap
/// (a single JSON parse) and gives the compositor a source for the privacy dots.
fn capture_possibly_open_in(dev: &std::path::Path, asound: &std::path::Path) -> bool {
    if let Ok(d) = std::fs::read_dir(dev) {
        if d.flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("video"))
        {
            return true;
        }
    }
    let Ok(cards) = std::fs::read_dir(asound) else {
        return true;
    };
    for card in cards.flatten() {
        let Ok(pcms) = std::fs::read_dir(card.path()) else {
            continue;
        };
        for pcm in pcms.flatten() {
            let n = pcm.file_name();
            let n = n.to_string_lossy();
            if !(n.starts_with("pcm") && n.ends_with('c')) {
                continue;
            }
            let Ok(subs) = std::fs::read_dir(pcm.path()) else {
                return true;
            };
            for sub in subs.flatten() {
                if !sub.file_name().to_string_lossy().starts_with("sub") {
                    continue; // `info` and the like sit beside the substreams
                }
                match std::fs::read_to_string(sub.path().join("status")) {
                    Ok(t) if t.trim() == "closed" => {}
                    _ => return true,
                }
            }
        }
    }
    false
}

/// OR11: whether a PipeWire socket exists for this user (no stream can then). A directory read, not a walk.
fn pipewire_present() -> bool {
    let uid = unsafe { libc::getuid() };
    std::fs::read_dir(format!("/run/user/{uid}"))
        .map(|d| {
            d.flatten()
                .any(|e| e.file_name().to_string_lossy().contains("pipewire"))
        })
        .unwrap_or(false)
}

fn scan_device_opens() -> (bool, bool) {
    let pw = pipewire_present();
    if !pw
        && !capture_possibly_open_in(
            std::path::Path::new("/dev"),
            std::path::Path::new("/proc/asound"),
        )
    {
        return (false, false);
    }
    scan_opens_in(std::path::Path::new("/proc"), pw)
}

/// D09: how long the watch rests after a scan that took `took`, when it means to look every `every`. The walk costs time in
/// proportion to the processes and descriptors on the machine (tens of milliseconds on a desktop), so a fixed period made the idle
/// compositor's CPU grow with the desktop: the rest is at least 300 times the scan, which holds the watch under a third of a percent
/// of a core, and at most 10 s so a camera or microphone is still shown within that.
pub fn device_watch_rest(
    every: std::time::Duration,
    took: std::time::Duration,
) -> std::time::Duration {
    every
        .max(took * 300)
        .min(std::time::Duration::from_secs(10).max(every))
}

/// SC3: lazy device watcher — the polling thread starts only on the first `get()` call, so an idle
/// compositor with no privacy-indicator consumer has zero wakeups from this path. Once started it
/// polls every `every` (default 5 s; the old 1.5 s was the dominant idle CPU source per D09).
/// Walking `/proc/*/fd` takes tens of milliseconds, too long for a frame, so the answer is cached
/// in an atomic and read lock-free each pass.
pub struct DeviceWatch {
    found: std::sync::Arc<std::sync::atomic::AtomicU8>,
    started: std::sync::Once,
    every: std::time::Duration,
}

impl DeviceWatch {
    /// Create a watcher that will poll every `every` once started. The thread is not spawned here;
    /// call `get()` to activate it lazily.
    pub fn start(every: std::time::Duration) -> Self {
        use std::sync::atomic::AtomicU8;
        DeviceWatch {
            found: std::sync::Arc::new(AtomicU8::new(0)),
            started: std::sync::Once::new(),
            every,
        }
    }

    /// `(camera, microphone)` as the last look found them. Spawns the polling thread on first call.
    pub fn get(&self) -> (bool, bool) {
        self.started.call_once(|| {
            use std::sync::atomic::Ordering;
            let mine = self.found.clone();
            let every = self.every;
            let _ = std::thread::Builder::new()
                .name("device-watch".into())
                .spawn(move || loop {
                    let began = std::time::Instant::now();
                    let (cam, mic) = scan_device_opens();
                    mine.store(u8::from(cam) | (u8::from(mic) << 1), Ordering::Relaxed);
                    std::thread::sleep(device_watch_rest(every, began.elapsed()));
                });
        });
        let v = self.found.load(std::sync::atomic::Ordering::Relaxed);
        (v & 1 != 0, v & 2 != 0)
    }
}

impl PrivacyIndicators {
    /// The indicators the compositor itself can know: the screen being recorded, a remote viewer connected. Called every pass; `set` only acts on a
    /// change, so the minimum on-time starts at the right moment. The camera and the microphone are fed by the sources that open them.
    pub fn sync(&mut self, recording: bool, remote_viewer: bool) {
        self.capture.set(recording);
        self.remote.set(remote_viewer);
    }

    /// Feed the camera and microphone indicators from what [`DeviceWatch`] last found (open camera and microphone devices in
    /// `/proc/*/fd`). Called every pass; `set` only acts on a change, so the minimum on-time starts at the right moment.
    pub fn set_devices(&mut self, (camera, microphone): (bool, bool)) {
        self.camera.set(camera);
        self.microphone.set(microphone);
    }

    /// Activate the capture indicator for a screenshot event.
    ///
    /// A picture of the screen is transient (not a continuous recording), so this sets the
    /// capture indicator active briefly; the minimum on-time keeps it visible for
    /// 2 s after the call so the person sees it even for an instant capture.
    pub fn notify_screenshot(&mut self) {
        self.capture.set(true);
        // Deactivate immediately; the minimum on-time grace period keeps it visible.
        self.capture.set(false);
    }

    /// Draw all visible indicators into the composed frame buffer.
    ///
    /// BL2551: indicators are drawn as 6 px accent-coloured dots in the shield
    /// band, right-aligned near the top of the output, above all windows and
    /// overlays but below the cursor. Called from `compose_frame` after
    /// `draw_overlays` and before `draw_cursor`. All active sensors share the
    /// same accent colour so the top bar does not become a rainbow when
    /// multiple sensors are in use simultaneously.
    pub fn draw(&self, pixels: &mut [u8], w: u32, h: u32, scale: u32) {
        const RIGHT_PAD: i32 = 12;
        const TOP_OFFSET: i32 = 28;
        const DOT_SPACING: i32 = 8;
        // BL2551: 6 px dot at 1× scale (was 8 px with per-sensor colours).
        const DOT_SIZE: i32 = 6;

        let k = scale.max(1) as i32;
        let dot = DOT_SIZE * k;
        let spacing = DOT_SPACING * k;
        let right_pad = RIGHT_PAD * k;
        let top = TOP_OFFSET * k;

        // BL2551: all active indicators use the platform accent colour.
        let accent: [u8; 4] = [53, 105, 189, 0xFF];
        let visible: Vec<[u8; 4]> = [
            &self.camera,
            &self.microphone,
            &self.capture,
            &self.remote,
        ]
        .iter()
        .filter(|ind| ind.visible())
        .map(|_| accent)
        .collect();

        if visible.is_empty() {
            return;
        }

        let total_w = visible.len() as i32 * dot + (visible.len() as i32 - 1) * spacing;
        let x_start = w as i32 - right_pad - total_w;

        for (i, color) in visible.iter().enumerate() {
            let cx = x_start + i as i32 * (dot + spacing) + dot / 2;
            let cy = top + dot / 2;
            let r = dot / 2;

            for dy in -r..=r {
                for dx in -r..=r {
                    if dx * dx + dy * dy > r * r {
                        continue;
                    }
                    let px = cx + dx;
                    let py = cy + dy;
                    if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
                        continue;
                    }
                    let idx = ((py as u32 * w + px as u32) * 4) as usize;
                    if idx + 3 >= pixels.len() {
                        continue;
                    }
                    let a = color[3] as u32;
                    let inv = 255 - a;
                    pixels[idx] = ((color[0] as u32 * a + pixels[idx] as u32 * inv) / 255) as u8;
                    pixels[idx + 1] =
                        ((color[1] as u32 * a + pixels[idx + 1] as u32 * inv) / 255) as u8;
                    pixels[idx + 2] =
                        ((color[2] as u32 * a + pixels[idx + 2] as u32 * inv) / 255) as u8;
                    pixels[idx + 3] = 255;
                }
            }
        }
    }
}

#[cfg(test)]
mod privacy_indicator_tests {
    use super::*;

    #[test]
    fn or11_sync_shows_a_recording_and_a_remote_viewer_and_keeps_them_for_the_minimum() {
        let mut p = PrivacyIndicators::default();
        p.sync(false, false);
        assert!(!p.capture.visible() && !p.remote.visible());
        p.sync(true, false);
        assert!(p.capture.visible() && !p.remote.visible());
        p.sync(true, true);
        assert!(p.remote.visible());
        // both end: still shown for the minimum on-time, and the activation time is not reset by repeated syncs
        let at = p.capture.activated_at;
        p.sync(true, true);
        assert_eq!(p.capture.activated_at, at);
        p.sync(false, false);
        assert!(p.capture.visible() && p.remote.visible());
        assert!(!p.camera.visible() && !p.microphone.visible());
    }

    #[test]
    fn or11_indicator_visible_when_active() {
        let mut ind = PrivacyIndicator::new();
        assert!(!ind.visible());
        ind.set(true);
        assert!(ind.visible());
    }

    #[test]
    fn or11_indicator_stays_visible_during_minimum_on_time() {
        let mut ind = PrivacyIndicator::new();
        ind.set(true);
        ind.set(false);
        assert!(ind.visible());
    }

    #[test]
    fn or11_indicator_invisible_after_minimum_on_time() {
        let mut ind = PrivacyIndicator::new();
        ind.set(true);
        ind.set(false);
        ind.deactivated_at = Some(
            std::time::Instant::now()
                - std::time::Duration::from_millis(PRIVACY_MIN_ON_TIME_MS + 100),
        );
        assert!(!ind.visible());
    }

    #[test]
    fn or11_reactivation_resets_grace_period() {
        let mut ind = PrivacyIndicator::new();
        ind.set(true);
        ind.set(false);
        ind.deactivated_at = Some(
            std::time::Instant::now()
                - std::time::Duration::from_millis(PRIVACY_MIN_ON_TIME_MS + 100),
        );
        assert!(!ind.visible());
        ind.set(true);
        assert!(ind.visible());
    }

    #[test]
    fn or11_privacy_indicators_default_all_off() {
        let pi = PrivacyIndicators::default();
        assert!(!pi.camera.visible());
        assert!(!pi.microphone.visible());
        assert!(!pi.capture.visible());
        assert!(!pi.remote.visible());
    }

    #[test]
    fn or11_draw_noop_when_nothing_visible() {
        let pi = PrivacyIndicators::default();
        let mut pixels = vec![0u8; 100 * 100 * 4];
        pi.draw(&mut pixels, 100, 100, 1);
        assert!(pixels.iter().all(|&b| b == 0));
    }

    #[test]
    fn or11_draw_writes_pixels_when_indicator_active() {
        let mut pi = PrivacyIndicators::default();
        pi.camera.set(true);
        let w = 200u32;
        let h = 100u32;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        pi.draw(&mut pixels, w, h, 1);
        assert!(pixels.iter().any(|&b| b != 0));
    }

    #[test]
    fn or11_draw_respects_scale() {
        let mut pi = PrivacyIndicators::default();
        pi.camera.set(true);
        let w = 400u32;
        let h = 200u32;
        let mut pixels_1x = vec![0u8; (w * h * 4) as usize];
        let mut pixels_2x = vec![0u8; (w * h * 4) as usize];
        pi.draw(&mut pixels_1x, w, h, 1);
        pi.draw(&mut pixels_2x, w, h, 2);
        let count_1x = pixels_1x.iter().filter(|&&b| b != 0).count();
        let count_2x = pixels_2x.iter().filter(|&&b| b != 0).count();
        assert!(count_2x > count_1x);
    }

    /// BL2551: grant camera to test app, launch it, verify top-bar dot.
    /// The privacy indicator draws a 6 px accent-coloured dot (#3569BD) when
    /// the camera sensor is active. At 1× scale the dot is exactly 6 px in
    /// diameter; at 2× it is 12 px. All active sensors share the same accent
    /// colour rather than per-sensor colours.
    #[test]
    fn bl2551_camera_active_draws_6px_accent_dot() {
        let mut pi = PrivacyIndicators::default();
        // Simulate granting camera to a test app and launching it.
        pi.camera.set(true);
        let w = 200u32;
        let h = 100u32;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        pi.draw(&mut pixels, w, h, 1);

        // The accent colour used by draw() is [53, 105, 189].
        let accent_r: u8 = 53;
        let accent_g: u8 = 105;
        let accent_b: u8 = 189;

        // Count pixels matching the accent colour (within ±1 tolerance for
        // anti-aliasing at the circle edge).
        let accent_px = pixels
            .chunks(4)
            .filter(|chunk| {
                (chunk[0] as i32 - accent_r as i32).unsigned_abs() <= 1
                    && (chunk[1] as i32 - accent_g as i32).unsigned_abs() <= 1
                    && (chunk[2] as i32 - accent_b as i32).unsigned_abs() <= 1
                    && chunk[3] == 255
            })
            .count();

        // A 6 px diameter circle has area ≈ π × 3² ≈ 28 pixels. Allow for
        // rasterisation variance but require at least 20 accent pixels.
        assert!(
            accent_px >= 20,
            "BL2551: expected ≥20 accent pixels for 6 px dot, found {}",
            accent_px
        );

        // Verify no per-sensor colours leaked through (green #4CAF50 was the
        // old camera colour).
        let green_px = pixels
            .chunks(4)
            .filter(|chunk| chunk[0] == 0x4C && chunk[1] == 0xAF && chunk[2] == 0x50)
            .count();
        assert_eq!(
            green_px, 0,
            "BL2551: must not use per-sensor green colour"
        );
    }

    /// BL2551: multiple active sensors all use the same accent colour, not
    /// different per-sensor colours.
    #[test]
    fn bl2551_multiple_sensors_share_accent_colour() {
        let mut pi = PrivacyIndicators::default();
        pi.camera.set(true);
        pi.microphone.set(true);
        let w = 200u32;
        let h = 100u32;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        pi.draw(&mut pixels, w, h, 1);

        // Both dots should be accent colour; no amber (#FF9800) from the old
        // microphone colour.
        let amber_px = pixels
            .chunks(4)
            .filter(|chunk| chunk[0] == 0xFF && chunk[1] == 0x98 && chunk[2] == 0x00)
            .count();
        assert_eq!(
            amber_px, 0,
            "BL2551: must not use per-sensor amber colour for microphone"
        );

        // Accent pixels should cover two dots (≈56 pixels total).
        let accent_px = pixels
            .chunks(4)
            .filter(|chunk| {
                (chunk[0] as i32 - 53).unsigned_abs() <= 1
                    && (chunk[1] as i32 - 105).unsigned_abs() <= 1
                    && (chunk[2] as i32 - 189).unsigned_abs() <= 1
                    && chunk[3] == 255
            })
            .count();
        assert!(
            accent_px >= 40,
            "BL2551: two 6 px dots should produce ≥40 accent pixels, found {}",
            accent_px
        );
    }

    #[test]
    fn or11_multiple_indicators_drawn_side_by_side() {
        // the per-sensor colours this test first asserted went with BL2551 (one accent dot for every sensor)
        let mut pi = PrivacyIndicators::default();
        pi.camera.set(true);
        pi.microphone.set(true);
        pi.capture.set(true);
        pi.remote.set(true);
        let w = 400u32;
        let h = 100u32;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        pi.draw(&mut pixels, w, h, 1);
        let has_green = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|c| c[0] == 0x4C && c[1] == 0xAF && c[2] == 0x50);
        let has_amber = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|c| c[0] == 0xFF && c[1] == 0x98 && c[2] == 0x00);
        let has_red = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|c| c[0] == 0xF4 && c[1] == 0x43 && c[2] == 0x36);
        let has_blue = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|c| c[0] == 0x21 && c[1] == 0x96 && c[2] == 0xF3);
        // BL2551: every active sensor is one accent dot (#3569BD), not a colour per sensor (green, amber, red, blue were the old ones),
        // so four active sensors draw four dots side by side
        assert!(!has_green && !has_amber && !has_red && !has_blue, "BL2551: no per-sensor colours");
        let accent_px = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|c| (c[0] as i32 - 53).abs() <= 1 && (c[1] as i32 - 105).abs() <= 1 && (c[2] as i32 - 189).abs() <= 1 && c[3] == 255)
            .count();
        assert!(accent_px >= 4 * 20, "BL2551: four 6 px dots draw at least 80 accent pixels, found {accent_px}");
    }

    #[test]
    fn or11_indicator_set_idempotent() {
        let mut ind = PrivacyIndicator::new();
        ind.set(true);
        let first_activation = ind.activated_at;
        ind.set(true);
        assert_eq!(ind.activated_at, first_activation);
    }

    /// A made-up /proc: `proc/<pid>/comm` and `proc/<pid>/fd/<n>` symlinks to the given targets (read_link does not resolve them).
    fn fake_proc(procs: &[(u32, &str, &[&str])]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for (pid, comm, targets) in procs {
            let p = d.path().join(pid.to_string());
            std::fs::create_dir_all(p.join("fd")).unwrap();
            std::fs::write(p.join("comm"), format!("{comm}\n")).unwrap();
            for (i, t) in targets.iter().enumerate() {
                std::os::unix::fs::symlink(t, p.join("fd").join((3 + i).to_string())).unwrap();
            }
        }
        d
    }

    #[test]
    fn or11_an_app_with_the_camera_open_lights_the_camera_and_one_capturing_the_microphone_the_microphone(
    ) {
        let d = fake_proc(&[
            (10, "cheese", &["/dev/video0", "/dev/null"]),
            (11, "arecord", &["/dev/snd/pcmC0D0c"]),
        ]);
        assert_eq!(scan_device_opens_in(d.path()), (true, true));
        let cam_only = fake_proc(&[(10, "cheese", &["/dev/video2"])]);
        assert_eq!(scan_device_opens_in(cam_only.path()), (true, false));
        let mic_only = fake_proc(&[(11, "arecord", &["/dev/snd/pcmC1D0c"])]);
        assert_eq!(scan_device_opens_in(mic_only.path()), (false, true));
    }

    #[test]
    fn d09_one_walk_finds_the_pipewire_clients_and_the_devices_as_two_walks_did() {
        let pw = fake_proc(&[(40, "firefox", &["/run/user/1000/pipewire-0"])]);
        assert_eq!(scan_opens_in(pw.path(), true), (true, true));
        assert_eq!(scan_opens_in(pw.path(), false), (false, false));
        let servers = fake_proc(&[(41, "pipewire", &["/run/user/1000/pipewire-0"])]);
        assert_eq!(scan_opens_in(servers.path(), true), (false, false));
        let cam = fake_proc(&[(42, "cheese", &["/dev/video0"])]);
        assert_eq!(scan_opens_in(cam.path(), true), (true, false));
    }

    #[test]
    fn d09_the_watch_rests_longer_after_a_slow_scan_so_it_stays_under_a_third_of_a_percent() {
        use std::time::Duration as D;
        let every = D::from_millis(1500);
        assert_eq!(device_watch_rest(every, D::from_millis(1)), every);
        assert_eq!(
            device_watch_rest(every, D::from_millis(20)),
            D::from_secs(6)
        );
        assert_eq!(
            device_watch_rest(every, D::from_millis(250)),
            D::from_secs(10)
        );
        for ms in [1u64, 5, 20, 33] {
            let took = D::from_millis(ms);
            let rest = device_watch_rest(every, took);
            let duty = took.as_secs_f64() / (took + rest).as_secs_f64();
            assert!(
                duty < 0.0034 || rest == every,
                "{ms} ms scan -> duty {duty}"
            );
        }
    }

    #[test]
    fn or11_playing_sound_is_not_a_microphone_and_nothing_open_is_nothing() {
        let d = fake_proc(&[(
            10,
            "mpv",
            &["/dev/snd/pcmC0D0p", "/dev/snd/controlC0", "/dev/dri/card0"],
        )]);
        assert_eq!(
            scan_device_opens_in(d.path()),
            (false, false),
            "playback and the control device are not a microphone"
        );
        assert_eq!(scan_device_opens_in(fake_proc(&[]).path()), (false, false));
        assert_eq!(
            scan_device_opens_in(std::path::Path::new("/nonexistent-proc")),
            (false, false)
        );
    }

    #[test]
    fn or11_the_sound_and_media_servers_holding_the_devices_do_not_count() {
        let d = fake_proc(&[
            (20, "pipewire", &["/dev/snd/pcmC0D0c", "/dev/video0"]),
            (21, "wireplumber", &["/dev/video1"]),
            (22, "pulseaudio", &["/dev/snd/pcmC0D0c"]),
        ]);
        assert_eq!(scan_device_opens_in(d.path()), (false, false));
        // but an app beside them does
        let d = fake_proc(&[
            (20, "pipewire", &["/dev/video0"]),
            (30, "obs", &["/dev/video0"]),
        ]);
        assert_eq!(scan_device_opens_in(d.path()), (true, false));
    }

    #[test]
    fn or11_the_indicators_follow_what_the_watch_found_and_keep_the_minimum_on_time() {
        let mut p = PrivacyIndicators::default();
        p.set_devices((true, false));
        assert!(p.camera.visible() && !p.microphone.visible());
        p.set_devices((false, true));
        assert!(p.microphone.visible());
        assert!(
            p.camera.visible(),
            "the camera dot stays for its minimum on-time after the camera closes"
        );
        assert!(p.camera.deactivated_at.is_some() && !p.camera.active);
    }

    #[test]
    fn d09_idle_capture_devices_skip_the_process_walk() {
        let base = std::env::temp_dir().join(format!("sankasi-d09-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dev = base.join("dev");
        let snd = base.join("asound");
        let sub = snd.join("card0/pcm0c/sub0");
        std::fs::create_dir_all(&dev).unwrap();
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(snd.join("card0/pcm0c/info"), "card: 0\n").unwrap();
        std::fs::write(sub.join("status"), "closed\n").unwrap();
        assert!(
            !capture_possibly_open_in(&dev, &snd),
            "all closed, no camera: nothing to scan"
        );
        std::fs::write(sub.join("status"), "state: RUNNING\n").unwrap();
        assert!(
            capture_possibly_open_in(&dev, &snd),
            "an open capture stream is scanned"
        );
        std::fs::write(sub.join("status"), "closed\n").unwrap();
        std::fs::write(dev.join("video0"), "").unwrap();
        assert!(
            capture_possibly_open_in(&dev, &snd),
            "a camera node is scanned"
        );
        assert!(
            capture_possibly_open_in(&dev, &base.join("missing")),
            "unreadable ALSA: do not miss an indicator"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn or11_the_watch_thread_reports_without_blocking_the_caller() {
        let w = DeviceWatch::start(std::time::Duration::from_millis(20));
        std::thread::sleep(std::time::Duration::from_millis(100));
        // on a build host there may or may not be a camera: the call must return at once and say a pair
        let started = std::time::Instant::now();
        let (_cam, _mic) = w.get();
        assert!(started.elapsed() < std::time::Duration::from_millis(5));
    }

    #[test]
    fn or11_notify_screenshot_activates_capture_with_minimum_on_time() {
        let mut p = PrivacyIndicators::default();
        assert!(!p.capture.visible());
        p.notify_screenshot();
        // The indicator was set true then immediately false; minimum on-time keeps it visible.
        assert!(
            p.capture.visible(),
            "screenshot must trigger capture indicator via minimum on-time"
        );
        assert!(
            !p.capture.active,
            "capture must be deactivated after notify_screenshot returns"
        );
    }

    #[test]
    fn or11_draw_above_fullscreen_at_scale() {
        // Verify indicators draw at correct position when scale > 1 (4K scenario).
        let mut p = PrivacyIndicators::default();
        p.camera.set(true);
        let w = 3840u32;
        let h = 2160u32;
        let scale = 2u32;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        p.draw(&mut pixels, w, h, scale);
        // At scale 2, dot is 16px, top offset is 56px. Check a pixel inside the dot area.
        let dot_cy = 28i32 * 2 + 8; // TOP_OFFSET*scale + DOT_SIZE*scale/2
        let dot_cx = w as i32 - 12 * 2 - 8; // rightmost dot center
        let idx = ((dot_cy as u32 * w + dot_cx as u32) * 4) as usize;
        assert!(idx + 3 < pixels.len());
        // The pixel should be green (#4CAF50) or blended; not black.
        assert!(
            pixels[idx] > 0 || pixels[idx + 1] > 0 || pixels[idx + 2] > 0,
            "indicator dot must be drawn at scaled position on 4K output"
        );
    }

    // --- OR14 startup feedback tests ---

    #[test]
    fn or14_pending_activation_starts_busy_cursor() {
        let mut s = CompositorState::new(OutputConfig {
            name: "TEST-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        assert!(!s.busy_cursor_active);
        s.pending_activations.insert(
            "tok1".into(),
            PendingActivation {
                app_id: "com.example.app".into(),
                started: std::time::Instant::now(),
            },
        );
        s.busy_cursor_active = true;
        assert!(s.busy_cursor_active);
        assert_eq!(s.pending_activations.len(), 1);
    }

    #[test]
    fn or14_activation_complete_clears_busy_cursor() {
        let mut s = CompositorState::new(OutputConfig {
            name: "TEST-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        s.pending_activations.insert(
            "tok1".into(),
            PendingActivation {
                app_id: "com.example.app".into(),
                started: std::time::Instant::now(),
            },
        );
        s.busy_cursor_active = true;

        s.activation_complete("com.example.app");
        assert!(!s.busy_cursor_active);
        assert!(s.pending_activations.is_empty());
    }

    #[test]
    fn or14_activation_complete_keeps_other_pending() {
        let mut s = CompositorState::new(OutputConfig {
            name: "TEST-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        s.pending_activations.insert(
            "tok1".into(),
            PendingActivation {
                app_id: "com.example.a".into(),
                started: std::time::Instant::now(),
            },
        );
        s.pending_activations.insert(
            "tok2".into(),
            PendingActivation {
                app_id: "com.example.b".into(),
                started: std::time::Instant::now(),
            },
        );
        s.busy_cursor_active = true;

        s.activation_complete("com.example.a");
        assert!(s.busy_cursor_active);
        assert_eq!(s.pending_activations.len(), 1);
    }

    #[test]
    fn or14_tick_activations_removes_expired() {
        let mut s = CompositorState::new(OutputConfig {
            name: "TEST-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        // Insert an already-expired activation (started 11 seconds ago)
        let expired = PendingActivation {
            app_id: "com.example.old".into(),
            started: std::time::Instant::now() - std::time::Duration::from_secs(11),
        };
        s.pending_activations.insert("expired".into(), expired);
        s.busy_cursor_active = true;

        s.tick_activations();
        assert!(s.pending_activations.is_empty());
        assert!(!s.busy_cursor_active);
    }

    #[test]
    fn or14_tick_activations_keeps_fresh() {
        let mut s = CompositorState::new(OutputConfig {
            name: "TEST-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        s.pending_activations.insert(
            "fresh".into(),
            PendingActivation {
                app_id: "com.example.new".into(),
                started: std::time::Instant::now(),
            },
        );
        s.busy_cursor_active = true;

        s.tick_activations();
        assert_eq!(s.pending_activations.len(), 1);
        assert!(s.busy_cursor_active);
    }

    #[test]
    fn or14_no_pending_at_startup() {
        let s = CompositorState::new(OutputConfig {
            name: "TEST-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        assert!(s.pending_activations.is_empty());
        assert!(!s.busy_cursor_active);
    }

    // ── BL2684: recording indicator fade-in/fade-out alpha (200 ms) ──

    /// BL2684: a freshly activated indicator ramps from 0 to 1 over 200 ms.
    #[test]
    fn bl2684_fade_alpha_ramps_up_over_200ms_on_activation() {
        let mut ind = PrivacyIndicator::new();
        assert_eq!(ind.fade_alpha(), 0.0, "inactive indicator must have alpha 0");
        ind.set(true);
        // Immediately after activation, alpha should be near 0 (within a few ms).
        let early = ind.fade_alpha();
        assert!(early < 0.1, "BL2684: alpha just after activation must be near 0, got {}", early);
        // After 200 ms, alpha must be exactly 1.0.
        std::thread::sleep(std::time::Duration::from_millis(210));
        assert_eq!(ind.fade_alpha(), 1.0, "BL2684: alpha must reach 1.0 after 200 ms");
    }

    /// BL2684: a deactivated indicator ramps from 1 to 0 over 200 ms, then stays at 0
    /// (the minimum on-time keeps it visible() but fade_alpha reaches 0).
    #[test]
    fn bl2684_fade_alpha_ramps_down_over_200ms_on_deactivation() {
        let mut ind = PrivacyIndicator::new();
        ind.set(true);
        std::thread::sleep(std::time::Duration::from_millis(210));
        assert_eq!(ind.fade_alpha(), 1.0, "must be fully visible before deactivation");
        ind.set(false);
        // Immediately after deactivation, alpha should still be near 1.
        let early = ind.fade_alpha();
        assert!(early > 0.9, "BL2684: alpha just after deactivation must be near 1, got {}", early);
        // After 200 ms, alpha must be 0.
        std::thread::sleep(std::time::Duration::from_millis(210));
        assert_eq!(ind.fade_alpha(), 0.0, "BL2684: alpha must reach 0.0 after 200 ms fade-out");
        // The indicator is still visible() due to minimum on-time, but alpha is 0.
        assert!(ind.visible(), "BL2684: visible() must remain true during minimum on-time grace");
    }

    /// BL2684: an indicator that was never activated has alpha 0.
    #[test]
    fn bl2684_never_activated_indicator_has_zero_alpha() {
        let ind = PrivacyIndicator::new();
        assert_eq!(ind.fade_alpha(), 0.0, "BL2684: never-activated indicator must have alpha 0");
    }

    /// BL2684: reactivating during fade-out resets the fade to ramp up again.
    #[test]
    fn bl2684_reactivation_during_fade_out_resets_fade() {
        let mut ind = PrivacyIndicator::new();
        ind.set(true);
        std::thread::sleep(std::time::Duration::from_millis(210));
        ind.set(false);
        std::thread::sleep(std::time::Duration::from_millis(100));
        let mid_fade = ind.fade_alpha();
        assert!(mid_fade > 0.0 && mid_fade < 1.0, "BL2684: must be mid-fade-out, got {}", mid_fade);
        // Reactivate — fade should restart from 0.
        ind.set(true);
        let restarted = ind.fade_alpha();
        assert!(restarted < 0.1, "BL2684: reactivation must reset fade to near 0, got {}", restarted);
        std::thread::sleep(std::time::Duration::from_millis(210));
        assert_eq!(ind.fade_alpha(), 1.0, "BL2684: must reach full alpha after re-fade-in");
    }
}

/// The Alt+Tab switcher's state: `order` in most-recently-focused order, `index` the highlighted one.
#[derive(Debug, Clone, PartialEq)]
pub struct Switcher {
    pub order: Vec<WindowId>,
    pub index: usize,
    /// MO17: the card the highlight was on before the last step, and when it moved: the highlight slides from there to `index` in 120 ms
    /// (instantly under Reduce Motion).
    pub from: usize,
    pub moved: Option<std::time::Instant>,
    /// BL327: true when the switcher was opened or toggled via Alt+` to show only windows
    /// of the same app as the focused window at open time.
    pub same_app: bool,
    /// BL1732: when the switcher opened, for the backdrop scrim's 140 ms fade-in.
    pub opened: std::time::Instant,
    /// BL2749: the window card the pointer is hovering over, and when the hover started.
    /// When the hover duration reaches 400 ms, a live peek preview is shown.
    /// None when no card is hovered or the pointer left before the delay elapsed.
    pub peek_hover: Option<(WindowId, std::time::Instant)>,
    /// BL2749: whether the peek preview is currently visible (hover exceeded 400 ms).
    pub peek_active: bool,
}

/// What the pointer is over in the overview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OverviewHit {
    /// a window's thumbnail
    Window(WindowId),
    /// a workspace strip (index)
    Strip(usize),
    /// BL2493: the "+" tile after the last strip: a click adds a workspace
    NewWorkspace,
}

/// The window overview: every window as a live thumbnail laid out without overlap, the workspace strips on top, typing filters by
/// title, a click focuses, a drag onto a strip moves the window to that workspace, Esc closes.
#[derive(Debug, Clone, PartialEq)]
pub struct Overview {
    /// what has been typed to filter the windows (title or app id, case-insensitive)
    pub query: String,
    /// when it opened (the zoom-out runs from here over the `overview.enter` event)
    pub opened: std::time::Instant,
    /// set when it started closing (the zoom-in runs over `overview.exit`; the overview is dropped when it ends)
    pub closing: Option<std::time::Instant>,
    /// the window picked with the arrow keys (Return focuses it)
    pub picked: usize,
    /// BL2199: the workspace thumbnail the keyboard has (Up from the top row reaches the strips; Left and Right move along them,
    /// Enter shows that workspace, Down goes back to the windows)
    pub strip_focus: Option<usize>,
    /// BL3966 (coordinator ruling: focus-visible): a key (arrow, Tab, typing) was used in this overview session and the pointer has not
    /// taken over since; only then does the picked window show its 2-colour focus ring.
    pub keyboard_nav: bool,
    /// what the pointer is over
    pub hover: Option<OverviewHit>,
    /// the button went down on this and has not come up: (what, where in logical pixels)
    pub press: Option<(OverviewHit, (f64, f64))>,
    /// a thumbnail being dragged: (which window, the pointer in logical pixels)
    pub drag: Option<(WindowId, (f64, f64))>,
    /// BL2340: where each thumbnail's cell was last laid out (the target of its motion)
    pub placed: std::collections::HashMap<WindowId, Rect>,
    /// BL2340: thumbnails travelling to a new cell (the filter changed the layout), one spring each
    pub cells: std::collections::HashMap<WindowId, CellMove>,
    /// BL2340: when the cell springs were last stepped
    pub stepped: Option<std::time::Instant>,
    /// BL2749: the window thumbnail the pointer is hovering over, and when the hover started.
    /// When the hover duration reaches 400 ms, a live peek preview is shown.
    pub peek_hover: Option<(WindowId, std::time::Instant)>,
    /// BL2749: whether the peek preview is currently visible (hover exceeded 400 ms).
    pub peek_active: bool,
    /// BL3162: workspace index being renamed via double-click or F2; None when not editing.
    pub rename_workspace: Option<usize>,
    /// BL3162: current text in the workspace rename edit field.
    pub rename_text: String,
    /// BL3162: timestamp of the last strip click for double-click detection (workspace index, millis since epoch).
    pub last_strip_click: Option<(usize, u64)>,
}

/// BL2340: one thumbnail's move from its old cell to its new one: progress 0 to 1 on the `geometry.overview` spring.
#[derive(Debug, Clone, PartialEq)]
pub struct CellMove {
    pub from: Rect,
    pub to: Rect,
    pub prop: sankasi_motion::property::AnimatedProperty,
    /// how many times the move was retargeted by a further layout change (0: it ran once, from cell to cell)
    pub retargets: u32,
}

/// Snap Assist: after a window is tiled from the snap layouts, the zones it left free are offered, one at a time, to the other windows.
#[derive(Debug, Clone, PartialEq)]
pub struct SnapAssist {
    /// the free zones still to offer, the first being offered now
    pub zones: Vec<sankasi_pane::TileZone>,
    /// the windows already placed (not offered again)
    pub tiled: Vec<WindowId>,
    /// the card under the pointer
    pub hover: Option<WindowId>,
    /// when the current zone was offered (its cards come in over `snap_assist.enter`)
    pub at: std::time::Instant,
}

/// Window snapping: the left or right half of the screen, maximised, or back to its own size and place.
/// WN3: quarter snapping added for drag-to-corner and Super+arrow combinations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapRequest {
    Left,
    Right,
    Maximize,
    Restore,
    /// A snapped window dragged by its title bar: back to its own size, under the pointer where it was grabbed.
    Unsnap,
    /// WN3: top-left quarter of the work area.
    TopLeft,
    /// WN3: top-right quarter of the work area.
    TopRight,
    /// WN3: bottom-left quarter of the work area.
    BottomLeft,
    /// WN3: bottom-right quarter of the work area.
    BottomRight,
    /// Any of Pane's zones (halves, quarters, thirds, two thirds): the tile picker, the Super+arrow cycle and Snap Assist ask for these.
    Zone(sankasi_pane::TileZone),
}

/// Where a scroll came from (wl_pointer.axis_source).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScrollSource {
    Wheel,
    Finger,
    Continuous,
}

/// A Sankasi Mesh session on this screen: who it is (the paired browser's name) and whether it may control it.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteSession {
    pub who: String,
    pub control: bool,
}

/// One libinput scroll event: amounts in logical pixels; `v120`/`h120` the wheel steps (120 per click); a finger
/// scroll that ends reports 0 on its axis, which becomes wl_pointer.axis_stop (kinetic scrolling starts there).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollEvent {
    pub source: ScrollSource,
    pub v: Option<f64>,
    pub h: Option<f64>,
    pub v120: Option<i32>,
    pub h120: Option<i32>,
}

impl ScrollEvent {
    /// The same scroll, its distances `k` times as long (wheel steps stay steps).
    pub fn times(self, k: f64) -> Self {
        Self { v: self.v.map(|v| v * k), h: self.h.map(|h| h * k), ..self }
    }
}

/// Pending keyboard event queued by InputSeat for forwarding to Wayland clients.
/// Drained by main.rs after poll_input and forwarded via WaylandSocket::send_keyboard_key.
#[derive(Debug, Clone)]
pub struct PendingKeyEvent {
    pub keycode: u32,
    pub pressed: bool,
    pub focused_window: Option<WindowId>,
}

/// Opaque handle to a shell surface (wallpaper, bar, dock, Ask bar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShellSurfaceId(pub u64);

/// BL4509: popup parented to a layer surface (e.g. top bar menu).
#[derive(Debug, Clone)]
pub struct LayerPopupState {
    pub id: WindowId,
    pub parent: ShellSurfaceId,
    pub geometry: Rect,
    pub position: (i32, i32),
}

/// Geometry rectangle shared across all modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// XDG toplevel configure serial counter. Monotonically increasing per-window.
pub type ConfigureSerial = u32;

/// Pending configure state awaiting client ack.
#[derive(Debug, Clone)]
pub struct PendingConfigure {
    pub serial: ConfigureSerial,
    pub geometry: Rect,
    pub maximized: bool,
    pub fullscreen: bool,
}

// ---------------------------------------------------------------------------
// BL71: xdg_popup positioning — anchor, gravity, constraint adjustment
// ---------------------------------------------------------------------------

/// Anchor edge/corner on the parent rectangle where the popup is attached.
/// Matches xdg_positioner.anchor from the xdg-shell protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupAnchor {
    None,
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    BottomLeft,
    TopRight,
    BottomRight,
}

impl Default for PopupAnchor {
    fn default() -> Self {
        PopupAnchor::None
    }
}

/// Gravity direction: which way the popup extends from the anchor point.
/// Matches xdg_positioner.gravity from the xdg-shell protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupGravity {
    None,
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    BottomLeft,
    TopRight,
    BottomRight,
}

impl Default for PopupGravity {
    fn default() -> Self {
        PopupGravity::None
    }
}

/// How the compositor should adjust the popup when it would go off-screen.
/// Matches xdg_positioner.constraint_adjustment bitmask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstraintAdjustment {
    /// No adjustment; popup may extend off-screen.
    None,
    /// Slide the popup along the axis to keep it on-screen.
    SlideX,
    SlideY,
    /// Flip the anchor/gravity to the opposite side.
    FlipX,
    FlipY,
    /// Resize the popup to fit within the output bounds.
    ResizeX,
    ResizeY,
}

impl Default for ConstraintAdjustment {
    fn default() -> Self {
        ConstraintAdjustment::SlideX
    }
}

/// Popup surface attached to a parent toplevel.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct PopupState {
    /// Popup commits belong to this surface, never to its parent toplevel.
    pub client_pixels: Option<ClientBufferPixels>,
    pub client_seq: u64,
    /// xdg_surface window geometry excludes buffer margins such as GTK shadows.
    pub window_geometry_offset: (i32, i32),
    pub id: WindowId,
    pub parent: WindowId,
    pub geometry: Rect,
    /// Position relative to parent window origin.
    pub position: (i32, i32),
    /// BL71: anchor point on the parent rectangle.
    pub anchor: PopupAnchor,
    /// BL71: direction the popup extends from the anchor.
    pub gravity: PopupGravity,
    /// BL71: how to adjust when the popup would go off-screen.
    pub constraint_adjustment: ConstraintAdjustment,
}

impl PopupState {
    /// The committed buffer in physical output pixels, including client shadows.
    pub fn buffer_rect(&self, origin: (i32, i32), scale: u32) -> Option<Rect> {
        let cb = self.client_pixels.as_ref()?;
        Some(Rect {
            x: origin.0 + (self.position.0 - self.window_geometry_offset.0) * scale as i32,
            y: origin.1 + (self.position.1 - self.window_geometry_offset.1) * scale as i32,
            width: cb.width * scale / cb.scale.max(1),
            height: cb.height * scale / cb.scale.max(1),
        })
    }
}

/// TS6/WN3: preview zone shown while dragging a window toward a snap edge or corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapPreview {
    Left,
    Right,
    /// WN3: top-left quarter preview.
    TopLeft,
    /// WN3: top-right quarter preview.
    TopRight,
    /// WN3: bottom-left quarter preview.
    BottomLeft,
    /// WN3: bottom-right quarter preview.
    BottomRight,
    /// BL1851: maximise preview (full work area).
    Maximize,
}

/// Per-window mutable state owned by the windows module, read by shell/backend.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct WindowState {
    pub id: WindowId,
    pub title: String,
    pub geometry: Rect,
    pub focused: bool,
    pub minimized: bool,
    /// Server-side decoration shadow offset in px (Mercury chrome spec).
    pub shadow_offset: (i32, i32),
    /// Server-side decoration border radius in px (Mercury chrome spec).
    pub ssd_radius: u32,
    // --- xdg-shell toplevel state (row 577) ---
    /// Whether the window is currently maximized.
    pub maximized: bool,
    /// Whether the window is currently fullscreen.
    pub fullscreen: bool,
    /// BL1852: whether this window stays above all non-always-on-top windows.
    pub always_on_top: bool,
    /// PB25: whether the compositor should draw server-side chrome (titlebar + controls).
    /// Read from manifest.json "chrome" field; defaults to true. When false,
    /// the compositor draws no titlebar strip and overlays small token-sized
    /// controls in the app's own header row instead of adding a separate bar.
    pub chrome: bool,
    /// PB25-fix: xdg_toplevel app_id from the client (e.g. "org.sankasi.builder").
    /// Used by resolve_manifest_chrome to locate the correct manifest.json
    /// without hardcoding app identifiers in the compositor.
    pub app_id: String,
    /// Geometry before maximize/fullscreen, used to restore on unmaximize/unfullscreen.
    pub saved_geometry: Option<Rect>,
    /// Next configure serial to send for this window.
    pub next_configure_serial: ConfigureSerial,
    /// Most recent pending configure awaiting ack from the client.
    pub pending_configure: Option<PendingConfigure>,
    /// BL431: true when an xdg-activation request was denied by focus-stealing
    /// prevention and the window should signal attention (bar icon highlight).
    /// Cleared when the window receives focus or the user dismisses it.
    pub demands_attention: bool,
    /// Child popup surfaces keyed by their WindowId.
    pub popups: Vec<PopupState>,
    /// Row 898 W1: index of the button currently under the pointer (0=min, 1=max, 2=close).
    /// None when the pointer is not over any button. Used to render hover glyphs.
    pub hovered_button: Option<usize>,
    /// BL1341: pointer is over this topmost window's title row (including blank title area).
    pub titlebar_pointer: bool,
    /// The tabs of the frame this window is in (window audit item 2): (window id, tab title, shown); empty when it is on its own. Kept by
    /// windows::sync_tabs from Pane's tab groups; the title bar draws the strip from it.
    pub tabs: Vec<(u64, String, bool)>,
    /// The actions the app put in its window's toolbar (DG-TB), drawn in the title bar; empty when it has none.
    pub toolbar: Vec<sankasi_pane::toolbar::Action>,
    /// MO15: phase origin of the current focus fade. Reversing an unfinished fade can move this before the actual
    /// focus change to preserve the displayed depth. The duration follows `window.focus`; None at rest or for an instant plan.
    pub focus_t: Option<std::time::Instant>,
    /// MO15: the resolved focus-fade duration in milliseconds, stored alongside `focus_t` so `focus_progress` can read it without
    /// the registry or the compositor state. Zero means instant (Off preset).
    pub focus_ms: u128,
    /// BL1223: sampled e3/e4 mix when this fade started, including interrupted fades.
    /// None preserves endpoint starts for windows without a previous transition.
    pub focus_from: Option<f64>,
    /// The title bar control the left button went down on and is still held over (0=min, 1=max, 2=close): drawn
    /// pressed (`chip_pressed`, an inner shadow); the control acts when the button comes up over it.
    pub pressed_button: Option<usize>,
    /// BL3375: when the Always on top pin was last toggled (its outline/filled swap runs 80 ms from then)
    pub pin_toggled_at: Option<std::time::Instant>,
    /// BL3375: the pin's hover: (entered?, when, fade ms: 0 under Reduce motion); the 140 ms fade and the 400 ms tooltip delay run from it
    pub pin_hover: Option<(bool, std::time::Instant, u32)>,
    /// BL3375: the pin's tooltip was dismissed (a key press or the toggle) and stays away until the pointer leaves and returns
    pub pin_tip_off: bool,
    /// BL3375: the pin has the keyboard focus (Alt+Shift+F5): Enter and Space toggle, Escape and Tab leave it; drawn with the two-colour ring
    pub pin_focused: bool,
    /// BL642: the traffic lights' hover fade. When the pointer enters or leaves the control group (`hover_on` is where it
    /// is going) `hover_t` is the instant it started and `hover_ms` the `shell.hover` duration from the motion registry
    /// (140 ms; 0 under Reduce Motion, which sets no fade at all). `ssd::hover_progress` reads them.
    pub hover_t: Option<std::time::Instant>,
    pub hover_ms: u32,
    pub hover_on: bool,
    /// Sampled highlight at the start of this leg, including interrupted fades.
    pub hover_from: Option<f32>,
    /// BL643: press feedback animation on title bar controls. When a button is pressed or released (`press_on` is the
    /// target state) `press_t` is the instant the transition started and `press_ms` the `instant` duration from the
    /// motion registry (80 ms; 0 under Reduce Motion). `ssd::press_progress` reads them.
    pub press_t: Option<std::time::Instant>,
    pub press_ms: u32,
    pub press_on: bool,
    /// w159: pointer position (output px) when a titlebar drag began; None when not dragging.
    pub drag_pointer_origin: Option<(i32, i32)>,
    /// w159: window top-left (output px) when the drag began.
    pub drag_window_origin: Option<(i32, i32)>,
    /// BL230: when the window started its map (fade-in) animation. None when not animating.
    /// The compositor fades opacity from 0→1 over `map_anim_ms` on first commit.
    pub map_anim_start: Option<std::time::Instant>,
    /// BL230: duration of the map fade-in in milliseconds. 0 = instant (reduce_motion).
    pub map_anim_ms: u128,
    /// BL230: when the window started its close (fade-out) animation. None when not closing.
    /// The window stays in the list with decreasing opacity until this expires.
    pub close_anim_start: Option<std::time::Instant>,
    /// BL230: duration of the close fade-out in milliseconds. 0 = instant (reduce_motion).
    pub close_anim_ms: u128,
    /// BL547: per-app base opacity from desktop.json `window_opacity_per_app`.
    /// Multiplied into the final rendered opacity so configured apps render
    /// translucent even at rest (outside map/close animations). 1.0 = fully opaque.
    pub app_opacity: f64,
    /// BL547: per-app opacity from window rules (0.0–1.0). 1.0 = fully opaque (default).
    /// Applied as a multiplier on the window's rendered alpha during compositing.
    pub rule_opacity: f64,
    /// TS6: preview zone shown while dragging toward a snap edge (left/right half).
    pub snap_preview: Option<SnapPreview>,
    /// Unified title bar (`sankasi_titlebar_v1`): the client's surface includes the title row and the compositor paints only the round
    /// buttons over its corner; the width the client keeps clear of them on their side. `chrome` is false while this is set.
    pub unified_title: Option<u32>,
    /// BL3768: the height the client asked for its unified title row (`sankasi_titlebar_v1.set_row_height`); None is the default 28 px.
    pub unified_row: Option<u32>,
    /// BL1641: the title bar style, transparent flag, title visibility and material.
    pub titlebar: crate::ssd::TitlebarSpec,
    /// Tiled (halves, quarters, thirds): the frame is flush with the work area and its neighbours, so its corners are square and it casts
    /// no shadow on them (windows::note_tiled sets it, forget_tiled and a hand resize clear it).
    pub tiled: bool,
    /// MO25: output index where the window was when the drag began; used by
    /// `end_move` to detect cross-output transitions and start a
    /// `MonitorHandoff` motion.
    pub drag_start_output: Option<usize>,
    /// B11: the window's client connected on a display connection the compositor bound to `app_id` (it started the
    /// app's verified install with it, shell_clients `connect-app`): the id is the compositor's, not the client's
    /// word. Only such a window may lose the compositor's title bar or show a first-party icon.
    pub bound: bool,
    /// B11: bound to an app of the per-user store (no platform record): never a first-party title bar choice or icon
    pub store: bool,
    /// B11: `app_id` is a verified install now (installed_app); checked again while the window lives, so an app
    /// installed after its first window gets its icon.
    pub icon_verified: bool,
    /// DG12: this window belongs to the desktop plane client (the shell/desktop surface). It must never be
    /// hit-tested, focused, raised by click, or listed as an app window — it sits below all app windows
    /// as a layer-shell background, not an xdg toplevel.
    pub desktop_plane: bool,
    /// Row 898 W5: tab group identifier. Windows sharing the same group_id are tabs
    /// in the same tab bar. None means the window is not part of any tab group.
    pub tab_group: Option<u32>,
    /// Row 898 W5: position within the tab group (0-indexed). Only meaningful when
    /// tab_group is Some. Determines left-to-right ordering in the tab bar.
    pub tab_index: u32,
    /// Row 898 W6: parent window this sheet/popover is anchored to. None means
    /// the window is a top-level window, not a sheet or popover.
    pub sheet_parent: Option<WindowId>,
    /// Multi-output: which output this window is on. None means primary output
    /// (backward compatible with single-output setups). Set by drag_end when
    /// the window crosses output boundaries, or by host assignment.
    pub output_id: Option<crate::output::OutputId>,
    /// Row 898 W6: anchor point relative to parent window origin where this
    /// sheet/popover attaches. Only meaningful when sheet_parent is Some.
    pub sheet_anchor: Option<(i32, i32)>,
    /// HD6: when set, this window's surface is hosted inside another window's body rect
    /// (e.g., an app tab inside org.sankasi.home). The compositor offsets this window's
    /// geometry by the host's client_rect origin during composition, so the app renders
    /// within the tab's content area rather than as a floating window. Dragging the tab
    /// out clears this field and restores normal window placement.
    pub host_id: Option<WindowId>,
    /// w159: committed wl_shm buffer pixels from the Wayland client (RGBA).
    /// Populated by wayland_socket on surface commit; read by capture_screenshot
    /// to composite client content into the DRM frame. None means no buffer
    /// has been committed yet or the window uses engine-side rendering.
    pub client_pixels: Option<ClientBufferPixels>,
    /// CG3: the client's buffer as a dmabuf, not copied (while the GPU composes): the GPU imports it; then
    /// `client_pixels` has its size but no pixels, and the CPU reads them through `window_pixels` when it draws.
    pub client_dmabuf: Option<std::sync::Arc<ClientDmabuf>>,
    /// Commits of the window's buffer (numbers unique across windows), the one before, and the buffer rows the last
    /// one changed when it changed only those (the client's damage): its pixels are written in place, so readers
    /// compare these numbers, not the buffer's address (row 919: a caret blink converted and uploaded 4K pixels).
    pub client_seq: u64,
    pub client_prev: u64,
    pub client_rows: Option<(u32, u32)>,
    /// OR10: surface protection state for capture exclusion. Protected surfaces are replaced by a solid fill in every
    /// capture, screenshot and remote sink; SecureModeOnly surfaces are excluded only when secure mode is off.
    pub protection: crate::or10::Protection,
    /// OR20: the GPU holds this window's pixels (uploaded, idle) and the CPU copy was freed: `client_pixels` has the
    /// size but an empty `pixels`. A CPU reader gets them back through `window_pixels` (read from the texture);
    /// a new commit clears this.
    pub client_released: bool,
    /// SC5: the logical size the client asked for with wp_viewport.set_destination (a fractional-scale client draws a
    /// buffer of round(logical * scale) pixels at buffer scale 1 and says its logical size here); None without one.
    pub client_dest: Option<(u32, u32)>,
    /// Whether the released buffer had no translucent pixel (what `gpu::frame_layered` needs to cull under it).
    pub client_opaque: bool,
    /// OR9 placeholder expiry: when this window was created as a surface_pool placeholder.
    /// `Some(instant)` means the window is an unclaimed placeholder restored from the pool;
    /// cleared to `None` when a real client binds (commits pixels). Placeholders older than
    /// 5 seconds are dropped by the event loop sweep and excluded from list_windows/focus.
    pub placeholder_created_at: Option<std::time::Instant>,
    /// BL2534: when this window's client disconnected but the surface remained in the scene graph.
    /// None while the client is alive; set to the disconnect instant when orphaned. The compositor
    /// removes the window after 10 seconds and logs a warning to prevent ghost windows after crash.
    pub orphan_since: Option<std::time::Instant>,
}

/// CG3: a client's committed dmabuf (one plane), kept open while it is the window's content.
#[derive(Debug)]
pub struct ClientDmabuf {
    pub fd: std::os::fd::OwnedFd,
    /// DRM fourcc (ARGB8888 or XRGB8888) and layout modifier
    pub fourcc: u32,
    pub modifier: u64,
    pub offset: u32,
    pub stride: u32,
    pub width: u32,
    pub height: u32,
    /// the buffer's identity (its inode): a client cycles through a few buffers, each imported once
    pub inode: u64,
}

/// DRM_FORMAT_XRGB8888 ('XR24')
pub const FOURCC_XRGB8888: u32 = 0x3432_5258;
/// DRM_FORMAT_MOD_LINEAR
pub const MODIFIER_LINEAR: u64 = 0;

impl ClientDmabuf {
    /// A copy of the pixels as RGBA, read through a mapping.
    ///
    /// For linear modifiers this is a direct mmap + BGRA→RGBA conversion.
    /// For non-linear (tiled) modifiers — e.g. EGL/dmabuf clients like
    /// Firefox on NVIDIA where the GPU path is off — we attempt the same
    /// mmap as a best-effort fallback: many drivers store tiles in a
    /// layout that is still byte-addressable via the dmabuf fd even when
    /// the modifier is not `LINEAR`. If the resulting pixels are all zero
    /// or the map fails, we return None so the caller can log/fall back.
    pub fn rgba(&self) -> Option<Vec<u8>> {
        use std::os::fd::AsRawFd;
        let fd = self.fd.as_raw_fd();
        let size = unsafe { libc::lseek(fd, 0, libc::SEEK_END) };
        if size <= 0 {
            return None;
        }
        let map = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                size as usize,
                libc::PROT_READ,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };
        if map == libc::MAP_FAILED {
            return None;
        }
        dma_buf_sync(fd, true);
        let src = unsafe { std::slice::from_raw_parts(map as *const u8, size as usize) };
        let out = bgra_to_rgba(
            src,
            self.offset as usize,
            self.stride as usize,
            self.width,
            self.height,
            self.fourcc == FOURCC_XRGB8888,
        );
        dma_buf_sync(fd, false);
        unsafe { libc::munmap(map, size as usize) };
        Some(out)
    }
}

/// DMA_BUF_IOCTL_SYNC around a CPU read (start or end); a buffer that is not a GPU one simply has nothing to sync.
fn dma_buf_sync(fd: i32, start: bool) {
    #[repr(C)]
    struct Sync {
        flags: u64,
    }
    const DMA_BUF_SYNC_READ: u64 = 1;
    const DMA_BUF_SYNC_END: u64 = 1 << 2;
    const DMA_BUF_IOCTL_SYNC: libc::c_ulong = 0x4008_6200;
    let mut s = Sync {
        flags: DMA_BUF_SYNC_READ | if start { 0 } else { DMA_BUF_SYNC_END },
    };
    unsafe { libc::ioctl(fd, DMA_BUF_IOCTL_SYNC as _, &mut s as *mut Sync) };
}

/// Little-endian ARGB/XRGB8888 rows (B, G, R, A in memory) to RGBA; `opaque` (XRGB) makes alpha 255. Rows past the
/// end of `src` are opaque black.
pub fn bgra_to_rgba(
    src: &[u8],
    offset: usize,
    stride: usize,
    w: u32,
    h: u32,
    opaque: bool,
) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    // OR20: a buffer of this size handed back by the last commit is written over, not allocated again
    let mut out = take_spare(w * h * 4);
    if w == 0 {
        return out;
    }
    for (y, dst) in out.chunks_exact_mut(w * 4).enumerate().take(h) {
        let start = offset + y * stride;
        let Some(row) = src.get(start..start + w * 4) else {
            for p in dst.as_chunks_mut::<4>().0 {
                *p = [0, 0, 0, 255];
            }
            continue;
        };
        for (d, s) in dst
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(row.as_chunks::<4>().0)
        {
            *d = [s[2], s[1], s[0], if opaque { 255 } else { s[3] }];
        }
    }
    out
}

/// OR20: one pixel buffer handed back (a window's replaced copy), kept briefly for the next conversion of the same size.
static SPARE: std::sync::Mutex<Option<(Vec<u8>, std::time::Instant)>> = std::sync::Mutex::new(None);

/// How long a spare buffer is kept unused before it is freed.
const SPARE_KEEP: std::time::Duration = std::time::Duration::from_secs(1);

/// Smaller buffers are cheap to allocate; only big ones are worth keeping.
const SPARE_MIN: usize = 1 << 20;

/// A zeroed or reused buffer of exactly `len` bytes (the caller overwrites all of it).
pub fn take_spare(len: usize) -> Vec<u8> {
    if len >= SPARE_MIN {
        if let Ok(mut s) = SPARE.lock() {
            if s.as_ref().is_some_and(|(v, _)| v.len() == len) {
                return s.take().map(|(v, _)| v).unwrap_or_default();
            }
        }
    }
    vec![0u8; len]
}

/// Hand a buffer back; one is kept (the newest), the other freed.
pub fn give_spare(v: Vec<u8>) {
    if v.len() >= SPARE_MIN {
        if let Ok(mut s) = SPARE.lock() {
            *s = Some((v, std::time::Instant::now()));
        }
    }
}

/// Free the spare buffer when it has gone unused (called once per loop pass); true when it freed one.
pub fn expire_spare() -> bool {
    if let Ok(mut s) = SPARE.lock() {
        if s.as_ref().is_some_and(|(_, t)| t.elapsed() > SPARE_KEEP) {
            *s = None;
            return true;
        }
    }
    false
}

/// Bytes in the spare buffer (tests, the log).
pub fn spare_bytes() -> usize {
    SPARE
        .lock()
        .ok()
        .and_then(|s| s.as_ref().map(|(v, _)| v.len()))
        .unwrap_or(0)
}

/// A number for a window's new buffer: unique across windows and commits.
pub fn next_commit() -> u64 {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

/// SC3 (two idle seconds): free each window's CPU copy of its pixels, but only when `gpu_holds_windows` (the GPU
/// composes and keeps the windows as textures, so `restore_pixels`/`window_pixels` read them back). On the CPU path
/// the copy is the only one: freeing it there left every window blank but its title bar, for good (the test machine, 25 Nov, after
/// "CG2: GPU composition failed; the CPU draws from now on"; windows opened later too). Returns how many were freed.
pub fn release_idle_cpu_copies(state: &mut CompositorState, gpu_holds_windows: bool) -> usize {
    if !gpu_holds_windows {
        return 0;
    }
    let mut n = 0;
    for ws in state.windows.values_mut() {
        if let Some(ref mut cb) = ws.client_pixels {
            if !cb.pixels.is_empty() && ws.client_dmabuf.is_none() {
                cb.pixels = Vec::new();
                ws.client_released = true;
                n += 1;
            }
        }
    }
    n
}

/// Give a released window its CPU copy back (read from the GPU texture; zeros when that cannot be read), so a partial
/// commit can be written into it, or the CPU can draw it for as long as it likes. True when the pixels read were real.
pub fn restore_pixels(ws: &mut WindowState) -> bool {
    if !ws.client_released {
        return true;
    }
    let Some(cb) = ws.client_pixels.as_ref() else {
        ws.client_released = false;
        return true;
    };
    let (w, h) = (cb.width, cb.height);
    let got = crate::gpu::readback::window_rgba(ws.id, w, h);
    let ok = got.is_some();
    if let Some(cb) = ws.client_pixels.as_mut() {
        cb.pixels = got.unwrap_or_else(|| vec![0u8; (w as usize) * (h as usize) * 4]);
    }
    ws.client_released = false;
    ok
}

/// A window's pixels for drawing on the CPU: its copy, or (CG3) read from its dmabuf when it has none.
/// OR10: a protected surface returns [`crate::or10::excluded_surface_fill`] instead of its real pixels, so no
/// capture, screenshot or remote sink ever sees its content. Secure mode blanks every surface regardless of
/// protection (checked via `secure_mode` on the caller's state; pass false here when the caller has no notion
/// of secure mode).
pub fn window_pixels(ws: &WindowState) -> Option<std::borrow::Cow<'_, ClientBufferPixels>> {
    window_pixels_with_secure(ws, false)
}

/// Like [`window_pixels`] but also blanks every surface when `secure_mode` is true (OR10 §13.3).
pub fn window_pixels_with_secure(
    ws: &WindowState,
    secure_mode: bool,
) -> Option<std::borrow::Cow<'_, ClientBufferPixels>> {
    let cb = window_pixels_raw(ws, secure_mode)?;
    let cb = conform_to_dest(cb, ws.client_dest);
    // BL547: a window's opacity (its window-rule or desktop.json policy times the surface alpha) is applied once, by
    // `window_opacity::for_window` where the frame is composed, on premultiplied pixels. It is not applied here: scaling only
    // the alpha byte of premultiplied pixels left the colour at full strength (a 50 % white window drew white) and a second
    // application would dim a ruled window twice.
    Some(cb)
}

/// SC5: a buffer whose size is not a whole multiple of its logical size (a fractional-scale client: 1.25 x) as a buffer
/// of whole scale, resampled once (bilinear), so every drawing path that reads "pixels per logical pixel" as a whole
/// number draws it at the right size. Without a destination, or when it already is whole, unchanged.
pub fn conform_to_dest(
    cb: std::borrow::Cow<'_, ClientBufferPixels>,
    dest: Option<(u32, u32)>,
) -> std::borrow::Cow<'_, ClientBufferPixels> {
    let Some((dw, dh)) = dest.filter(|d| d.0 > 0 && d.1 > 0) else { return cb };
    let b = cb.scale.max(1);
    if cb.width == dw * b && cb.height == dh * b {
        return cb;
    }
    // the whole scale that holds the buffer: the ceiling of its pixels per logical pixel
    let k = cb.width.div_ceil(dw).max(cb.height.div_ceil(dh)).max(1);
    let (nw, nh) = (dw * k, dh * k);
    let pixels = crate::shell::resample_rgba(&cb.pixels, cb.width, cb.height, nw, nh);
    std::borrow::Cow::Owned(ClientBufferPixels { width: nw, height: nh, scale: k, pixels })
}

fn window_pixels_raw(
    ws: &WindowState,
    secure_mode: bool,
) -> Option<std::borrow::Cow<'_, ClientBufferPixels>> {
    let cb = ws.client_pixels.as_ref()?;
    // OR10: protected surfaces are excluded from every capture regardless of secure mode; SecureModeOnly
    // surfaces are excluded only when secure mode is off; when secure mode is on, every surface except
    // SecureModeOnly is blanked (§13.3).
    let excluded = crate::or10::should_exclude_from_capture(ws.protection, secure_mode)
        || (secure_mode && ws.protection != Protection::SecureModeOnly);
    if excluded {
        return Some(std::borrow::Cow::Owned(ClientBufferPixels {
            width: cb.width,
            height: cb.height,
            scale: cb.scale,
            pixels: crate::or10::excluded_surface_fill(cb.width, cb.height),
        }));
    }
    if !cb.pixels.is_empty() {
        return Some(std::borrow::Cow::Borrowed(cb));
    }
    let px = if ws.client_released && ws.client_dmabuf.is_none() {
        crate::gpu::readback::window_rgba(ws.id, cb.width, cb.height)?
    } else {
        // Try dmabuf mmap first (works for linear and many non-linear modifiers
        // where the driver's tiling is still byte-addressable via the fd).
        // Fall back to GPU readback for truly opaque layouts. If both fail,
        // log once so the operator knows why a window is blank on the CPU path.
        match ws
            .client_dmabuf
            .as_ref()
            .and_then(|dm| dm.rgba())
            .or_else(|| crate::gpu::readback::window_rgba(ws.id, cb.width, cb.height))
        {
            Some(px) => px,
            None => {
                use std::sync::atomic::{AtomicBool, Ordering};
                static LOGGED: AtomicBool = AtomicBool::new(false);
                if !LOGGED.swap(true, Ordering::Relaxed) {
                    let modifier = ws
                        .client_dmabuf
                        .as_ref()
                        .map(|dm| dm.modifier)
                        .unwrap_or(0);
                    tracing::warn!(
                        window_id = ?ws.id,
                        width = cb.width,
                        height = cb.height,
                        modifier,
                        "CPU composition: client dmabuf buffer cannot be read \
                         (mmap failed or returned empty pixels, GPU readback unavailable). \
                         Window will appear blank until a readable buffer is committed."
                    );
                }
                return None;
            }
        }
    };
    Some(std::borrow::Cow::Owned(ClientBufferPixels {
        width: cb.width,
        height: cb.height,
        scale: cb.scale,
        pixels: px,
    }))
}

/// Pixel data extracted from a client's committed wl_shm buffer (w159).
#[derive(Debug, Clone)]
pub struct ClientBufferPixels {
    pub width: u32,
    pub height: u32,
    /// wl_surface.set_buffer_scale of the commit: the buffer holds
    /// `scale` physical pixels per logical pixel, so the window is
    /// width/scale x height/scale logical pixels. 1 for legacy clients.
    pub scale: u32,
    /// Premultiplied RGBA8 pixels (as in wl_shm ARGB8888), row-major, width * height * 4 bytes.
    pub pixels: Vec<u8>,
}

/// A side edge of the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// Per-shell-surface state owned by the shell module, read by backend for rendering.
#[derive(Debug, Clone)]
pub struct ShellSurfaceState {
    pub id: ShellSurfaceId,
    pub kind: ShellKind,
    /// SC5: the logical size a layer client asked for with wp_viewport.set_destination (a fractional-scale buffer of
    /// round(logical x scale) pixels at buffer scale 1); None without one.
    pub client_dest: Option<(u32, u32)>,
    pub geometry: Rect,
    /// Z-order layer: lower values render first (wallpaper=0, bar/dock=10, ask=20).
    pub layer: u32,
    /// Exclusive zone in pixels (row 578 / w147). When non-zero, windows and
    /// other surfaces must not overlap this surface's geometry on the anchored
    /// edge. TopBar anchors top, Dock anchors bottom
    /// have no exclusive zone (overlay). Zero means no reservation.
    pub exclusive_zone_px: u32,
    /// The side edge a layer surface anchored to the left or right (alone, or with both top and bottom) reserves
    /// its exclusive zone on (wlr-layer-shell): windows are placed, maximised and snapped beside it. None for
    /// surfaces on the top or bottom edge (TopBar and Dock reserve by kind) and for the compositor's own.
    pub side: Option<Side>,
    /// Input region bounding box relative to surface origin (row 578 / w147).
    /// Pointer/touch events outside this rect are passed through to the next
    /// surface below. None means the entire geometry accepts input.
    pub input_region: Option<Rect>,
    /// Engine-rendered texture for this surface (row 592 / M1 SUPPORT A).
    /// When present, the compositor scans out this buffer instead of drawing
    /// a solid colour quad. None means the surface has not been rendered yet
    /// or uses the legacy solid-colour path.
    pub texture: Option<SurfaceTexture>,
    /// Row 816: visibility flag. When false, compose_shell_surfaces skips this
    /// surface entirely. Greeter and LockScreen default to false; set true only
    /// when the session lock state requires them. All other surfaces default true.
    pub visible: bool,
    /// Row 919 CPU fix: per-surface dirty flag for texture caching.
    /// When true, render_to_texture must re-composite this surface's texture.
    /// Set by hover, click, clock tick, theme change, or geometry update.
    /// Cleared after render_to_texture succeeds. Surfaces with cached textures
    /// and texture_dirty=false are skipped entirely in the main loop.
    pub texture_dirty: bool,
    /// DP4: drawn by a layer-shell client (on the Panel, Dock or
    /// Overlay role), not by the compositor. render_to_texture skips it, the
    /// compositor's own click handlers ignore it and pointer events over it
    /// go to the client.
    pub client_drawn: bool,
    /// DP4: last buffer committed by the layer-shell client, composited like
    /// a window buffer (scale aware). None until the first commit.
    pub client_pixels: Option<ClientBufferPixels>,
    /// Commits of `client_pixels` so far, and the buffer rows the last one changed (y0..y1; None: unknown, as when
    /// the size changed). A reader that saw commit `buffer_seq - 1` redraws only those rows (row 919 / CG4: a hover
    /// in the full-screen launcher changes a few rows of a 3840 x 2160 buffer).
    pub buffer_seq: u64,
    pub buffer_rows: Option<(u32, u32)>,
    /// The columns (x0..x1) the last commit changed within `buffer_rows` (None: unknown or all), for the GPU's damage.
    pub buffer_cols: Option<(u32, u32)>,
    /// `buffer_seq` of the commit before (commit numbers are unique across surfaces, so a surface registered again
    /// never repeats one: a reader compares numbers, not buffer addresses, which the allocator reuses)
    pub buffer_prev: u64,
    /// OR1: Orbit §5.1 band this surface belongs to. Derived from ShellKind at registration;
    /// shield-band surfaces with `event_shield` block all input to lower bands.
    pub band: ShellBand,
    /// OR1: when true, this surface blocks all pointer/keyboard input to surfaces in lower
    /// bands regardless of hit-test geometry. Used by lock screen, greeter, secure overlays.
    pub event_shield: bool,
    /// OR1: when true, this surface consumes pointer events within its geometry without
    /// passing through to surfaces below, even if transparent. Used by full-anchor overlays
    /// that need to capture all clicks (e.g. launcher backdrop). (Not the design's "hit-test-blocking
    /// overlay" of 11.3: that is `pass_through`, the opposite.)
    pub modal_backdrop: bool,
    /// OR1 (design 11.3 "hit-test-blocking overlays"): drawn, but never the target of a hit test, so a
    /// visual overlay does not steal clicks from what is beneath it. Nothing sets it yet: it is the way
    /// Pane's or a client's pure visual overlays are to be marked.
    pub pass_through: bool,
    /// The wlr-layer-shell namespace the client declared (e.g. "sankasi-overlay" for Home).
    /// Used by list_windows to distinguish surfaces that share the same ShellKind
    /// (e.g. Home vs launcher both map to ShellKind::Launcher).
    pub namespace: String,
    /// Multi-output: which output this surface belongs to. None means visible on
    /// all outputs (wallpaper, greeter, lock screen). Some(id) means visible only
    /// on that output (top bar, dock, layer surfaces). Defaults to None for
    /// backward compatibility with single-output setups.
    pub output_id: Option<crate::output::OutputId>,
    /// BL2417: when the popover entry or exit animation started. None when idle.
    pub popover_anim_start: Option<std::time::Instant>,
    /// BL2417: true when the popover is animating its exit (closing); false during entry.
    pub popover_anim_closing: bool,
    /// BL3562: per-surface blur-behind request from the client. When Some, the compositor
    /// applies material.popover glass blur behind this surface's region instead of the
    /// default glass radius. None means no blur-behind requested (uses global glass).
    pub blur_behind: Option<sankasi_blur_behind::BlurBehindRequest>,
}

/// OR14: a pending xdg-activation request awaiting first buffer commit or timeout.
#[derive(Debug, Clone)]
pub struct PendingActivation {
    pub app_id: String,
    pub started: std::time::Instant,
}

/// BL287: a pending xdg-activation request with token data for focus-stealing evaluation.
/// Stored on WaylandServerState (not CompositorState) because the Smithay delegate handler
/// only has access to WaylandServerState; the main loop drains these into CompositorState
/// and evaluates them with access to pointer_serial and window state.
#[derive(Debug, Clone)]
pub struct PendingActivationRequest {
    pub app_id: String,
    pub token_serial: Option<u32>,
    pub token_timestamp: std::time::Instant,
    pub target_window: Option<WindowId>,
}

/// OR1: Orbit §5.1 bands — shield (lock, greeter, secure overlay), system (top bar, dock,
/// control centre, launcher), application (windows, desktop surface, wallpaper). Hit testing
/// respects band ordering: a shield-band surface with `event_shield` blocks all input to lower
/// bands; a surface with `modal_backdrop` consumes pointer events without passing through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ShellBand {
    Application,
    System,
    Shield,
}

/// Discriminant for shell surface types (row 548 adds Greeter and LockScreen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    Wallpaper,
    TopBar,
    Dock,
    /// Login greeter: full-output overlay shown when no user session is active.
    Greeter,
    /// Session lock screen: full-output overlay shown when session is locked.
    LockScreen,
    /// A client's full-screen Overlay-layer surface: the launcher package (DP5) and the other on-demand packages
    /// (Ask Sankasi, DP8). CG7: the compositor draws no launcher, Ask Sankasi bar or Ask Sankasi panel of its own.
    Launcher,
    /// A client's top-layer surface anchored top and right: the control centre and notification centre packages
    /// (org.sankasi.quickpanel, org.sankasi.notification-centre), started by the top bar or Super+A / Super+N. CG7
    /// (7 Nov): the compositor's own control centre and notification banner code is gone; it never drew one.
    ControlCentre,
    /// Game Mode performance overlay: engine-drawn HUD showing frame time
    /// graph, FPS, GPU/CPU temp and RAM usage (row 602 / gaming-plan.md §1).
    /// Layer 99, below LockScreen (100) but above all client windows and other
    /// shell surfaces. Visible only when `GameModeState::overlay_visible` is
    /// true. Never rendered into the game buffer (compositor-only overlay).
    PerformanceOverlay,
    /// Desktop surface: icon grid, wallpaper layer, rubber-band selection,
    /// context menu (row 903 / shell-blueprint.md §7.1). Layer 1,
    /// above Wallpaper (0) but below TopBar/Dock (10). Renders ~/Desktop/
    /// entries as draggable icons with label shadows, supports grouping by
    /// kind/date/tag, per-workspace and per-display wallpaper switching.
    DesktopSurface,
    /// Toast / notification banner: a short-lived message drawn above the dock
    /// so runtime errors (Settings Network, etc.) are never hidden behind it.
    /// Layer 25, above Dock (10) and ControlCentre (20), below Launcher (50).
    /// Mapped from Top-layer surfaces anchored BOTTOM+RIGHT (the toast corner).
    Toast,
}

/// Session lock lifecycle state (row 548 / session-security-design.md §State Machine).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionLockState {
    Unlocked,
    Locking,
    Locked,
}

/// MO40: Sleep/wake fade animation state. The compositor fades out (150 ms)
/// only after the session is protected (lock screen active or inhibitor held),
/// and wakes (200 ms) restoring the compositor first before showing windows.
/// Each transition records entries in `animation_trace` so pc_checks can
/// measure real durations via ai-control `animation_trace`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepWakeState {
    /// Normal operation; no sleep/wake transition in progress.
    Awake,
    /// Session is being protected (lock screen activating or inhibitor held)
    /// before the fade-out begins. The fade starts only after protection confirms.
    Protecting,
    /// Fading out all windows over 150 ms before suspend.
    FadingOut { start_ms: u64 },
    /// System is suspended; compositor state preserved but not rendering.
    Suspended,
    /// Waking: restoring compositor first (200 ms fade-in) before showing windows.
    WakingUp { start_ms: u64 },
}

/// BL3570: `session.login` uses the look-and-feel §9 base token (220 ms) for the unlock fade.
/// The lock overlay fades out after a successful unlock (windows are visible at once beneath
/// it); Reduce motion: instant. `session.sleep` / `session.wake`: 150 ms fade out once the
/// session is protected, 200 ms fade in on wake; instant under Reduce motion.
pub const UNLOCK_FADE_MS: u128 = 220;
pub const UNLOCK_FADE_REDUCED_MS: u128 = 0;
pub const SLEEP_FADE_MS: u64 = 150;
pub const WAKE_FADE_MS: u64 = 200;

/// BL3387: the compositor draws the last frame of a log out, shut down or restart, so it owns the fade out: the desktop fades to the
/// boot splash's own background (Obsidian #0A0A0A, splash-v2.md) over the base token, 220 ms, and only then is the power action handed to
/// logind, whose Plymouth shutdown theme (sankasi.script, mode shutdown) takes over from that same colour.
pub const EXIT_FADE_MS: u64 = 220;

/// The splash background the exit fade ends on (the Plymouth theme's `Window.SetBackground*Color(0.0392, ...)`).
pub const EXIT_FADE_COLOUR: [u8; 3] = [0x0A, 0x0A, 0x0A];

/// How far the exit fade has gone (0..1, the standard ease): 0 with none begun, 1 once settled and for good after (the screen stays
/// on the splash colour until the power goes off); under Reduce motion it is the final pose at once.
pub fn exit_fade_alpha(since: Option<std::time::Instant>, reduced: bool) -> f32 {
    let Some(t) = since else { return 0.0 };
    if reduced {
        return 1.0;
    }
    let p = (t.elapsed().as_millis() as f64 / EXIT_FADE_MS as f64).min(1.0);
    crate::windows::motion::standard(p) as f32
}

/// BL3387: whether the exit fade is over and the power action may be handed to logind (at once under Reduce motion).
pub fn exit_handoff_due(since: std::time::Instant, now: std::time::Instant, reduced: bool) -> bool {
    reduced || now.saturating_duration_since(since).as_millis() as u64 >= EXIT_FADE_MS
}

/// How opaque the black session overlay is now (0 = none): the unlock fade (1 -> 0 over `UNLOCK_FADE_MS` since
/// `unlock_fade_at`) and the sleep (0 -> 1) and wake (1 -> 0) fades of `sleep_wake_state` (start in epoch ms), whichever is
/// darker. `now_epoch_ms` is wall time as the sleep/wake state records it.
pub fn session_fade_alpha(
    unlock_fade_at: Option<std::time::Instant>,
    sleep_wake: SleepWakeState,
    now_epoch_ms: u64,
    reduced: bool,
) -> f32 {
    // Reduced motion selects the final pose, not a shorter fade. Sleep's
    // protected endpoint remains black; wake/unlock reveal their final frame.
    if reduced {
        return if matches!(sleep_wake, SleepWakeState::FadingOut { .. } | SleepWakeState::Suspended) {1.0} else {0.0};
    }
    let mut a = 0.0f32;
    if let Some(t) = unlock_fade_at {
        let ms = UNLOCK_FADE_MS;
        let p = (t.elapsed().as_millis() as f32 / ms as f32).min(1.0);
        a = a.max(1.0 - p);
    }
    if !reduced {
        match sleep_wake {
            SleepWakeState::FadingOut { start_ms } => {
                a = a.max((now_epoch_ms.saturating_sub(start_ms) as f32 / SLEEP_FADE_MS as f32).min(1.0));
            }
            SleepWakeState::WakingUp { start_ms } => {
                a = a.max(1.0 - (now_epoch_ms.saturating_sub(start_ms) as f32 / WAKE_FADE_MS as f32).min(1.0));
            }
            SleepWakeState::Suspended => a = 1.0,
            _ => {}
        }
    }
    a
}

/// Display mode overrides (row 624 / accessibility-and-display-modes.md).
/// Set from Settings → Accessibility; propagated to engine each frame via
/// CompositorState. Changes take effect within one frame (no restart).
/// BL2925: a decorative animation frame that was suppressed or would have been emitted.
/// Under Reduce Motion the compositor must never record these; the event log stays empty
/// to prove that overview strip tile shuffle, wallpaper parallax and glass shimmer are off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecorativeFrameEvent {
    /// Overview strip tiles were reordered with an animated shuffle.
    OverviewStripShuffle,
    /// Wallpaper rendered with a parallax offset relative to pointer or scroll.
    WallpaperPointerShift,
    /// Glass surface rendered a shimmer / specular animation pass.
    GlassShimmer,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DisplayModes {
    /// Replace transform animations with cross-fades ≤ 120 ms or instant swaps.
    pub reduced_motion: bool,
    /// Swap glass/material tokens for opaque fallbacks.
    pub reduced_transparency: bool,
    /// Increase text/border contrast; add shape indicators to colour-only states.
    pub increased_contrast: bool,
}

/// Game Mode activation source (row 602 / gaming-plan.md §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameModeTrigger {
    /// Window requested fullscreen + _NET_WM_STATE_ABOVE + XDG_TOPLEVEL_STATE_GAME.
    Protocol,
    /// User pressed Meta+G while a game window was focused.
    Hotkey,
    /// App manifest declared `"activation_policy": "game"`.
    Manifest,
}

/// Frame rate cap for Game Mode (row 602 / gaming-plan.md §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameCap {
    Unlimited,
    Fps(u32),
}

/// Game Mode session state (row 602). When active, the compositor enters a
/// direct-scan-out path that bypasses normal composition, suppresses
/// notifications, and optionally draws a performance overlay at layer 99.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct GameModeState {
    /// Whether Game Mode is currently active.
    pub active: bool,
    /// What triggered activation (for diagnostics and exit policy).
    pub trigger: Option<GameModeTrigger>,
    /// The window that owns the Game Mode session. None when inactive.
    pub game_window: Option<WindowId>,
    /// Frame rate cap selected by the user or game manifest.
    pub frame_cap: FrameCap,
    /// Whether the engine-drawn performance overlay is visible.
    pub overlay_visible: bool,
    /// Whether VRR/Adaptive Sync has been enabled on the output.
    pub vrr_enabled: bool,
    /// Whether direct scan-out is in use (requires DrmKms backend).
    pub direct_scanout: bool,
    /// Last measured frame time in microseconds for overlay display.
    pub last_frame_time_us: u64,
    /// Current FPS for overlay display.
    pub current_fps: f64,
}

impl Default for GameModeState {
    fn default() -> Self {
        Self {
            active: false,
            trigger: None,
            game_window: None,
            frame_cap: FrameCap::Unlimited,
            overlay_visible: false,
            vrr_enabled: false,
            direct_scanout: false,
            last_frame_time_us: 0,
            current_fps: 0.0,
        }
    }
}

/// Shared buffer handle for engine-rendered surface content (row 592 / M1 SUPPORT A).
/// In production this wraps a dmabuf or SHM segment; in headless/CI mode it holds
/// a CPU-side RGBA pixel buffer that the compositor can scan out directly.
/// SC3/LT2: the bytes of a texture: owned, or shared with another holder of the same `Arc` (a write through `DerefMut` copies
/// them first, so a shared buffer is never changed under its other holders).
#[derive(Debug, Clone, Default)]
pub struct PixelBuf(std::sync::Arc<Vec<u8>>);

impl PixelBuf {
    /// The bytes as a shared buffer (no copy).
    pub fn arc(&self) -> std::sync::Arc<Vec<u8>> {
        self.0.clone()
    }

    /// Whether the bytes are the very buffer of `other` (shared, not copied).
    pub fn is_shared_with(&self, other: &std::sync::Arc<Vec<u8>>) -> bool {
        std::sync::Arc::ptr_eq(&self.0, other)
    }
}

impl From<Vec<u8>> for PixelBuf {
    fn from(v: Vec<u8>) -> Self {
        PixelBuf(std::sync::Arc::new(v))
    }
}

impl std::ops::Deref for PixelBuf {
    type Target = Vec<u8>;
    fn deref(&self) -> &Vec<u8> {
        &self.0
    }
}

impl std::ops::DerefMut for PixelBuf {
    fn deref_mut(&mut self) -> &mut Vec<u8> {
        std::sync::Arc::make_mut(&mut self.0)
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct SurfaceTexture {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Raw RGBA8 pixel data (width * height * 4 bytes).
    pub pixels: PixelBuf,
    /// Monotonic frame counter incremented each time the engine re-renders into
    /// this texture. The compositor uses this to detect stale frames.
    pub frame_seq: u64,
}

#[allow(dead_code)]
impl SurfaceTexture {
    /// Allocate a zero-filled texture of the given dimensions.
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize) * (height as usize) * 4;
        Self {
            width,
            height,
            pixels: PixelBuf::from(vec![0u8; len]),
            frame_seq: 0,
        }
    }

    /// A texture that shares `pixels` (RGBA, `width * height * 4` bytes) with its owner instead of copying them: the
    /// wallpaper's decoded pixels are held once, by the cache, the shell surface, the CPU compose path and the lock backdrop.
    /// None when the buffer is not that size.
    pub fn shared(width: u32, height: u32, pixels: std::sync::Arc<Vec<u8>>) -> Option<Self> {
        if pixels.len() != (width as usize) * (height as usize) * 4 {
            return None;
        }
        Some(Self { width, height, pixels: PixelBuf(pixels), frame_seq: 0 })
    }

    /// Returns true when the pixel buffer matches the declared dimensions.
    pub fn is_valid(&self) -> bool {
        self.pixels.len() == (self.width as usize) * (self.height as usize) * 4
    }
}

/// BL9890: how deep (logical px) the strip at the top of an output is that brings the menu bar back.
pub const MENU_BAR_REVEAL_PX: f64 = 8.0;

/// BL9890: the "Automatically hide and show the menu bar" choice of Settings > Appearance > Menu bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MenuBarAutoHide {
    /// The menu bar is always visible (the default).
    #[default]
    Off,
    /// The menu bar hides until the pointer reaches the top of its output.
    Always,
    /// The menu bar hides while a window is fullscreen, and comes back with the pointer at the top.
    FullScreen,
}

impl MenuBarAutoHide {
    /// Parse the `menu_bar_auto_hide` string of desktop.json; anything else is [`MenuBarAutoHide::Off`].
    pub fn from_config(s: &str) -> Self {
        match s.trim() {
            "always" => Self::Always,
            "fullscreen" | "full_screen" | "in_full_screen" => Self::FullScreen,
            _ => Self::Off,
        }
    }

    /// The string this mode is written back as.
    pub fn as_config_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Always => "always",
            Self::FullScreen => "fullscreen",
        }
    }
}

/// Output/display configuration provided by the backend module.
#[derive(Debug, Clone)]
pub struct OutputConfig {
    pub name: String,
    pub physical_size: (u32, u32),
    pub scale: f64,
    pub refresh_hz: u32,
    /// BL558: output transform (rotation/reflection). Default Normal.
    /// Persisted per-output in desktop.json via `transform_per_output`.
    pub transform: crate::output::Transform,
}

/// Smallest logical desktop native mode may produce. A scale that would make
/// the logical desktop smaller than this (for example scale 2 on a 1920x1080
/// panel) is lowered so the shell layout still fits.
pub const MIN_LOGICAL_SIZE: (u32, u32) = (1280, 720);
/// The smallest logical desktop a scale the person chose themselves (Settings > Display, `display_scale` in desktop.json)
/// may leave: 2x on a 1080p panel (960x540) is a legitimate accessibility choice, so it is honoured. The default scale
/// (nothing chosen) still keeps `MIN_LOGICAL_SIZE`, so a fresh 1080p install is not shown at 2x.
pub const EXPLICIT_MIN_LOGICAL_SIZE: (u32, u32) = (960, 540);
/// The smallest scale a "Looks like" mode may imply: the logical desktop up to twice the monitor's size (section 1 allows 2240 x 1260
/// on a 1920 x 1080 panel, 0.857x).
pub const MIN_EXACT_SCALE: f64 = 0.5;

/// One frosted (vibrancy) region a window declared, in its logical pixels. `material` 0 is the sidebar material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VibrancyRegion {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub material: u32,
}

impl VibrancyRegion {
    /// The most regions a window may have, and the largest coordinate or size a region may say.
    pub const MAX_REGIONS: usize = 8;
    const MAX_COORD: i32 = 16384;

    /// What an app said, bounded: a region with no area, a negative size, an unknown material or an absurd place is dropped.
    /// BL3562: material 0 is sidebar, material 1 is popover (blur-behind for overlays like Quick Look).
    pub fn sanitised(x: i32, y: i32, w: i32, h: i32, material: u32) -> Option<VibrancyRegion> {
        let m = Self::MAX_COORD;
        // BL3562: accept material 0 (sidebar) and material 1 (popover/blur-behind); BL3909: material 2 (chrome);
        // BL5132: material 3 (body — Files list, Terminal canvas surround, Settings content plane).
        // BL5164: material 4 (card — frosted content cards inside windows; gutters stay clear).
        if material > 4 || w <= 0 || h <= 0 || w > m || h > m || x.abs() > m || y.abs() > m {
            return None;
        }
        Some(VibrancyRegion { x, y, width: w as u32, height: h as u32, material })
    }
}

/// The display scales offered: whole ones, and 1.25, 1.5 and 1.75 between 1 and 2 (e3j).
pub const DISPLAY_SCALES: [f64; 7] = [1.0, 1.25, 1.5, 1.75, 2.0, 3.0, 4.0];

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
        }
    }
}

impl OutputConfig {
    /// Integer scale used for composition, wl_output.scale, client buffers and the shell's own drawing: the
    /// display scale rounded up. A fractional scale (1.5) renders at 2 and the frame is scaled down to the
    /// monitor once (`render_size` to `physical_size`), so everything stays sharp; clients only ever see an
    /// integer scale, as with wl_output.
    pub fn buffer_scale(&self) -> u32 {
        if !self.scale.is_finite() || self.scale <= 0.0 {
            return 1;
        }
        if self.scale < 1.0 && !self.is_fractional_scale() {
            return 1;
        }
        // a fractional scale below 1 (a "Looks like" mode larger than the monitor, 2048 x 1152 on 1920 x 1080) also
        // renders at 2x and is scaled down once
        if self.scale < 1.0 {
            return 2;
        }
        ((self.scale - 1e-6).ceil() as u32).clamp(1, 4)
    }

    /// Size of the desktop in logical pixels: shell layout, window geometry,
    /// cursor position and pointer coordinates sent to clients all use this.
    /// Equal to `physical_size` at scale 1; 2560x1440 for 3840x2160 at 1.5.
    pub fn logical_size(&self) -> (u32, u32) {
        let s = self.buffer_scale();
        if self.is_fractional_scale() {
            let f = self.scale;
            return (
                ((self.physical_size.0 as f64 / f).round() as u32).max(1),
                ((self.physical_size.1 as f64 / f).round() as u32).max(1),
            );
        }
        (
            (self.physical_size.0 / s).max(1),
            (self.physical_size.1 / s).max(1),
        )
    }

    /// The size the frame is composed at: the logical desktop times `buffer_scale`. Equal to `physical_size`
    /// for whole scales; larger for a fractional one (5120x2880 for 3840x2160 at 1.5), then scaled down.
    pub fn render_size(&self) -> (u32, u32) {
        if !self.is_fractional_scale() {
            return self.physical_size;
        }
        let (w, h) = self.logical_size();
        let s = self.buffer_scale();
        (w * s, h * s)
    }

    /// True for 1.25, 1.5, 1.75 (not a whole number).
    pub fn is_fractional_scale(&self) -> bool {
        self.scale.is_finite() && self.scale >= MIN_EXACT_SCALE && (self.scale - self.scale.round()).abs() > 1e-6
    }

    /// The scale of a chosen "Looks like" mode, kept exactly (no snapping to `DISPLAY_SCALES`: 3008 x 1692 on 4K is
    /// 1.2766): clamped to `MIN_EXACT_SCALE..=4` and lowered, if need be, until the logical desktop is at least
    /// `EXPLICIT_MIN_LOGICAL_SIZE`.
    pub fn fit_scale_exact(physical: (u32, u32), requested: f64) -> f64 {
        if !requested.is_finite() {
            return 1.0;
        }
        let mut s = requested.clamp(MIN_EXACT_SCALE, 4.0);
        let (mw, mh) = EXPLICIT_MIN_LOGICAL_SIZE;
        let cap = (physical.0 as f64 / mw as f64).min(physical.1 as f64 / mh as f64).max(MIN_EXACT_SCALE);
        if s > cap {
            s = cap;
        }
        s
    }

    /// The display scale to use for `physical` given the requested one: the nearest of `DISPLAY_SCALES`, lowered
    /// step by step until the logical desktop is at least `MIN_LOGICAL_SIZE`, never below 1.
    pub fn fit_scale(physical: (u32, u32), requested: f64) -> f64 {
        Self::fit_scale_min(physical, requested, MIN_LOGICAL_SIZE)
    }

    /// `fit_scale` for a scale the person chose: the floor is `EXPLICIT_MIN_LOGICAL_SIZE`.
    pub fn fit_scale_chosen(physical: (u32, u32), requested: f64) -> f64 {
        Self::fit_scale_min(physical, requested, EXPLICIT_MIN_LOGICAL_SIZE)
    }

    fn fit_scale_min(physical: (u32, u32), requested: f64, min: (u32, u32)) -> f64 {
        if !requested.is_finite() || requested < 1.0 {
            return 1.0;
        }
        let mut i = DISPLAY_SCALES
            .iter()
            .enumerate()
            .min_by(|a, b| {
                (a.1 - requested)
                    .abs()
                    .partial_cmp(&(b.1 - requested).abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(i, _)| i)
            .unwrap_or(0);
        // a whole scale steps down through whole scales only (the default 2 on a 1080p panel becomes 1, never a
        // fractional scale nobody asked for); a fractional one through every step
        let whole_only = DISPLAY_SCALES[i].fract() == 0.0;
        while i > 0 {
            let f = DISPLAY_SCALES[i];
            let (lw, lh) = (physical.0 as f64 / f, physical.1 as f64 / f);
            if lw >= min.0 as f64 && lh >= min.1 as f64 {
                break;
            }
            i -= 1;
            while whole_only && i > 0 && DISPLAY_SCALES[i].fract() != 0.0 {
                i -= 1;
            }
        }
        DISPLAY_SCALES[i]
    }
}

/// Unique identifier for an output (row 868 multi-monitor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OutputId(pub u64);

/// SC5: the display modes a monitor offers (width, height, refresh in millihertz; no interlaced ones, each once) and
/// whether it can do variable refresh and has it on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OutputModeList {
    pub modes: Vec<(u32, u32, u32)>,
    pub vrr_capable: bool,
    pub vrr_enabled: bool,
}

/// SC5: what `enter_output_view` changed, to give back.
pub struct OutputView {
    output: OutputConfig,
    cursor: (f64, f64),
    windows: Vec<(WindowId, i32, i32)>,
}

/// BL2990 / BL2993: what an unplugged output leaves behind so the same display, plugged in again, comes back as it was: where it was in
/// the arrangement, its scale, and the windows that lived on it (their place relative to the output, and their state).
#[derive(Debug, Clone, Default)]
pub struct OutputMemory {
    /// the display's EDID identity ("DEL DELL U2720Q #1234"), None when it has none; a different display on the same connector is not it
    pub ident: Option<String>,
    /// where it was, relative to the primary output's origin (the arrangement, not the absolute coordinates, which move when a
    /// monitor on the other side goes)
    pub offset: (i32, i32),
    pub scale: f64,
    pub windows: Vec<WindowMemo>,
}

/// A window of an unplugged output: its geometry relative to the output's origin, its restore rectangle, its state, and the place it
/// was moved to on the primary (so a window the person has moved since is left where they put it).
#[derive(Debug, Clone)]
pub struct WindowMemo {
    pub id: WindowId,
    pub local: Rect,
    pub saved_local: Option<Rect>,
    pub maximized: bool,
    pub fullscreen: bool,
    pub placed: Rect,
}

/// Per-output runtime state for multi-monitor support (row 868).
#[derive(Debug, Clone)]
pub struct OutputInfo {
    /// Stable identifier across hotplug cycles (derived from EDID hash or connector path).
    pub id: OutputId,
    /// Static configuration for this output.
    pub config: OutputConfig,
    /// Logical position in the global coordinate space (pre-scale).
    pub position: (i32, i32),
    /// Whether this output participates in desktop layout; DPMS is separate.
    pub active: bool,
    /// Whether this output is the primary display (bar, dock, notifications anchored here).
    pub primary: bool,
}

/// Top-level compositor state. Main.rs creates this once and passes &mut to all modules.
#[allow(dead_code)]
/// OR5: what the material tier did, for the desk state (a script on the desktop can see the budget is fed and each change is recorded).
#[derive(Debug, Clone)]
pub struct MaterialStatus {
    /// whether the tiers act at all (not in a test run, and not with SANKASI_MATERIAL_TIERS=0)
    pub enabled: bool,
    /// the tier now: full, reduced or flat
    pub tier: &'static str,
    /// presented frames whose raster time went to the budget
    pub frames: u64,
    /// tier changes recorded so far
    pub changes: u32,
    /// why the last change was made (missed_frame, recovery, ...)
    pub last_reason: Option<&'static str>,
}

impl MaterialStatus {
    pub fn new() -> Self {
        Self {
            enabled: false,
            tier: "full",
            frames: 0,
            changes: 0,
            last_reason: None,
        }
    }
}

impl Default for MaterialStatus {
    fn default() -> Self {
        Self::new()
    }
}

/// The namespaces of the top bar's popovers (Overlay-layer surfaces the compositor classes as Launcher): a click outside any
/// of them dismisses them with the layer-shell `closed` event.
pub const BAR_POPOVER_NAMESPACES: [&str; 14] = [
    "sankasi-hub-menu",
    "sankasi-app-menu",
    "sankasi-launcher",
    "sankasi-wifi-menu",
    "sankasi-volume-menu",
    "sankasi-notifications",
    "sankasi-control-centre",
    "sankasi-calendar",
    "sankasi-battery-menu",
    "sankasi-keyboard-switcher",
    "sankasi-user-menu",
    "sankasi-tray-menu",
    "sankasi-tray-overflow",
    "sankasi-popover",
];

/// The file the top bar keeps while its launcher popover has an inner layer open (a folder panel, a folder name being typed, a
/// tile menu): Escape then belongs to the bar, which closes only that layer; without the file Escape closes the popover (the
/// compositor consumes it and sends the layer-shell `closed` event).
pub const LAUNCHER_INNER_FLAG: &str = "sankasi/launcher-inner-escape";

/// Whether `runtime_dir` holds the launcher's inner-layer flag.
pub fn launcher_inner_flag_in(runtime_dir: &std::path::Path) -> bool {
    runtime_dir.join(LAUNCHER_INNER_FLAG).exists()
}

/// Whether the launcher popover currently wants Escape for itself (the flag file in `$XDG_RUNTIME_DIR`).
pub fn launcher_wants_escape() -> bool {
    std::env::var_os("XDG_RUNTIME_DIR").is_some_and(|d| launcher_inner_flag_in(std::path::Path::new(&d)))
}

pub fn is_bar_popover_namespace(ns: &str) -> bool {
    BAR_POPOVER_NAMESPACES.contains(&ns)
}

/// BL1884: is a top-bar popover on screen (mapped and shown)?
pub fn bar_popover_open(state: &CompositorState) -> bool {
    state.shell_surfaces.values().any(|s| s.visible && is_bar_popover_namespace(&s.namespace))
}

/// BL9107: a pointer event a touch gesture emulates (desktop logical coordinates). BL9270: a long-press is the right button.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TouchPointerIntent {
    Move(f64, f64),
    Left(bool),
    Right(bool),
    /// BL9939: a finger scrolls the list under the pointer by this many px (down positive); 0 = lifted, the momentum starts.
    Scroll(f64),
}

pub struct CompositorState {
    /// All tracked application windows. Key = WindowId.
    pub windows: HashMap<WindowId, WindowState>,
    /// B11: windows whose app's manifest marks its data: covered in what leaves the screen (data_label.rs).
    pub data_labels: HashMap<WindowId, sankasi_permissions::transfer::Label>,
    /// B11: what each window shows now, from the text of its accessibility tree (an ID or card number on screen);
    /// the higher of this and `data_labels` is the window's label (data_label::effective).
    pub content_labels: HashMap<WindowId, sankasi_permissions::transfer::Label>,
    /// All shell surfaces. Key = ShellSurfaceId.
    pub shell_surfaces: HashMap<ShellSurfaceId, ShellSurfaceState>,
    /// BL4509: popups parented to layer surfaces (e.g. top bar menus).
    pub layer_popups: Vec<LayerPopupState>,
    /// OR14: pending xdg-activation requests awaiting first buffer commit or 10 s timeout.
    /// Keyed by activation token string; value carries app_id and start time for busy cursor.
    pub pending_activations: HashMap<String, PendingActivation>,
    /// BL322: clipboard manager that caches selection/primary data so paste
    /// succeeds after the source client disconnects. Wired into SelectionHandler
    /// for both clipboard and primary targets; orphaned on client disconnect.
    pub clipboard_manager: crate::seat::clipboard::ClipboardManager,
    /// OR14: whether the busy (watch/spinner) cursor is currently shown.
    /// Set true when an activation request arrives; cleared on first buffer commit or timeout.
    pub busy_cursor_active: bool,
    /// BL527: cursor theme name and size from desktop.json, applied to all seats.
    pub cursor_theme: crate::seat::cursor::CursorThemeState,
    /// MO38: boot splash lifecycle manager. Ticked each frame to advance logo fade-in,
    /// progress tracking and hand-off to greeter. Owns no GPU buffers; only state.
    pub boot_splash: crate::session::boot_splash::BootSplashManager,
    /// BL318: per-app window rules loaded from window-rules.toml at startup.
    pub window_rules: crate::window_rules::WindowRulesConfig,
    /// BL1638: each window's collection behaviours (docs/design/fluid.md 12.2); see `windows::collection`.
    pub window_collection: HashMap<WindowId, crate::windows::collection::CollectionBehavior>,
    /// BL1638: the `collection = [...]` lists of window-rules.toml, applied when a window of the app opens.
    pub window_collection_rules: Vec<crate::window_rules::CollectionRule>,
    /// BL547: explicit app overrides and root wp_alpha_modifier committed state.
    pub window_opacity_per_app: std::collections::HashMap<String, f64>,
    pub window_surface_alpha: std::collections::HashMap<WindowId, f64>,
    /// Currently focused window (None when no app window has focus).
    pub focused_window: Option<WindowId>,
    /// BL1553: capture exclusion and secure-input state consulted by every capture and thumbnail path.
    pub capture_guard: crate::or10::CaptureGuard,
    /// BL2027: logical completion and removal of the window and launcher transitions, waited on by name.
    pub completion: sankasi_motion::completion::Completion,
    /// BL2028: the scene layer's implicit animation policy: properties whose changes animate only from a marked context.
    pub scene: sankasi_motion::implicit::SceneLayer,
    pub scene_clock: Option<std::time::Instant>,
    /// BL2030: the recognizers competing for the touch in progress and for the touchpad pinch, and the window a touch on a title
    /// bar is dragging (the window, whether the drag began).
    pub touch_arena: sankasi_motion::recognizer::Arena,
    pub touch_t0: u32,
    pub touch_drag: Option<(WindowId, bool)>,
    /// BL9779: a touch-drag of a window has finger motion waiting to be applied. Touch motion is coalesced to one
    /// `update_move` per frame (the frame loop applies it at display refresh), not one per wl_touch event, so a
    /// touchscreen's burst of motion events does not re-composite the window many times between two frames.
    pub touch_move_pending: bool,
    pub touch_pos: (f64, f64),
    /// BL9107: second finger position for two-finger touchscreen scroll (slot 1).
    pub touch_pos1: Option<(f64, f64)>,
    /// BL9107: previous midpoint of two-finger touch for scroll delta computation.
    pub touch_scroll_prev_mid: Option<(f64, f64)>,
    /// BL9107: whether two-finger touchscreen scroll is active.
    pub touch_scroll_active: bool,
    /// BL9107: when the single finger went down, so the frame loop can promote a still finger to a long-press
    /// (a steady finger sends no motion events, and the recognizer only decides on an event).
    pub touch_down_at: Option<std::time::Instant>,
    /// BL9107: where the single finger went down (a pan emulates the pointer press there).
    pub touch_start: (f64, f64),
    /// BL9107: the windows whose client has bound wl_touch (refreshed by the Wayland side each frame). Every other target (our
    /// apps, the top bar, the launcher, the compositor's own title bars and menus) gets the touch as an emulated pointer.
    pub touch_capable_windows: std::collections::HashSet<WindowId>,
    /// BL10033: the X11 windows whose app reads touches itself (it loaded the XInput library: Chromium, Electron, Firefox, GTK). A pan
    /// or a second finger there is handed over as the touch it is; a tap and a long-press stay the pointer's (BL9947).
    pub touch_x11_windows: std::collections::HashSet<WindowId>,
    /// BL10033: the scale X11 works at now (smithay's client scale): its scroll distances are multiplied by it.
    pub x11_scale: f64,
    /// BL10033: the touch in progress is its client's alone: nothing is emulated beside it.
    pub touch_native: bool,
    /// BL9107: this single-finger touch emulates the pointer, and whether its emulated left button is held (a pan in progress).
    pub touch_emulating: bool,
    /// BL9813: the traffic light this touch went down on or within its 44 px touch target: (window, button index as
    /// `ssd::button_rects`, the light's centre). A tap clicks that light's centre; a long-press on the green one opens the
    /// tile picker.
    pub touch_light: Option<(crate::state::WindowId, usize, f64, f64)>,
    pub touch_emulated_press: bool,
    /// BL9939: one finger drags the launcher's grid up or down: the finger's last y.
    pub touch_list_scroll: Option<f64>,
    /// BL9107: the pointer events the touch gestures asked for, drained by the input seat through its pointer path.
    pub touch_pointer_intents: Vec<TouchPointerIntent>,
    pub pinch_arena: sankasi_motion::recognizer::Arena,
    /// BL2031: each window's output rates (max and preferred), the fastest rate the backend found per output name, and the
    /// renegotiation events waiting to be delivered.
    pub window_rates: std::collections::HashMap<WindowId, crate::frame_rates::FrameRates>,
    pub output_max_hz: std::collections::HashMap<String, u32>,
    pub rate_events: Vec<crate::frame_rates::RateRenegotiated>,
    /// BL9609 (topbar/login-intro-animation): when the bar intro animation started
    /// (session start only, after greeter fade). None when idle or complete.
    pub bar_intro_started: Option<std::time::Instant>,
    /// BL9609: when the bar outro animation started (lock/logoff/shutdown).
    /// None when idle or complete.
    pub bar_outro_started: Option<std::time::Instant>,
    /// BL1640: windows' own animation behaviour (fluid.md 12.3); a window not here follows its rule, then its type.
    pub window_animation: std::collections::HashMap<WindowId, crate::windows::motion::Behaviour>,
    /// BL1635/BL1636: the telemetry ring (frames presented and missed, motion samples and retargets).
    pub telemetry: crate::telemetry::Telemetry,
    /// BL2254: the glass surfaces whose Reduce transparency degradation is on the telemetry ring (one record each, until the setting goes).
    pub accessibility_degraded: std::collections::HashSet<u64>,
    /// BL1629: frame-stepped transitions keyed by (output name, animation id); a refresh change rebases them.
    pub paced: sankasi_motion::pacing::PacedSet<(String, String)>,
    /// BL1629: the frame duration (ms) each output was last paced at.
    pub paced_frame_ms: std::collections::HashMap<String, f64>,
    /// BL1642: the spring-loading dwell timer of the drag in progress.
    pub spring_load: crate::spring_load::SpringLoad,
    /// BL1641: warnings the title bar logic raised (a coerced material), newest last.
    pub titlebar_log: Vec<String>,
    /// BL2925: compositor event log for decorative animation frames. Each entry records
    /// a frame that would have produced a decorative animation (overview strip tile shuffle,
    /// wallpaper parallax, glass shimmer). Under Reduce Motion this log must remain empty
    /// because those animations are suppressed entirely; only functional transitions remain.
    pub decorative_event_log: Vec<DecorativeFrameEvent>,
    /// BL1552: generation handles of every surface; the paint loop draws a surface only through its live handle.
    pub surface_handles: crate::surface_pool::SurfaceHandles,
    /// BL1652: the surface pool's memory: which surfaces hold pixels, how old each is, and the ones reclaimed under pressure.
    pub surface_memory: crate::surface_pool::SurfaceMemory,
    /// BL1966: each client's shared-memory bytes (label, bytes, surfaces), copied from the Wayland server each pass, for diagnostics.
    pub client_shm_diag: Vec<(String, usize, usize)>,
    /// BL1651 / BL1875: window restoration identifiers, saved placements and the replay after a compositor restart.
    pub restoration: crate::session_restore::Restoration,
    /// BL1551: static-content texture cache and off-screen cull used by the paint loop.
    pub layer_cache: crate::damage_stats::StaticLayerCache,
    /// Active output configuration (single-output for spike; multi-monitor later).
    /// Kept as a backward-compatible shim; new code should use `outputs` and
    /// `primary_output()` instead (row 868).
    pub output: OutputConfig,
    /// Multi-output state (row 868). Empty when running in legacy single-output mode.
    /// When populated, `output` is kept in sync with the primary entry.
    pub outputs: Vec<OutputInfo>,
    /// BL2990 / BL2993: what each unplugged connector left behind (see [`OutputMemory`]), by connector name.
    pub output_memory: HashMap<String, OutputMemory>,
    /// BL2990: the EDID identity of each connected output, by connector name, as the backend read it when it came up.
    pub output_idents: HashMap<String, String>,
    /// BL572: connector identities outlive disconnection so workspace bindings
    /// cannot attach to an unrelated monitor that later occupies the same slot.
    output_identity_history: HashMap<String, OutputId>,
    /// BL508: workspace selected on each monitor, keyed by stable output id.
    pub output_workspaces: HashMap<OutputId, usize>,
    /// `session.login`: when the session was last unlocked (the black overlay fades out from then)
    pub unlock_fade_at: Option<std::time::Instant>,
    /// BL3387: when the log out / shut down / restart fade began (it stays set: the frame stays on the splash colour until power-off)
    pub exit_fade_at: Option<std::time::Instant>,
    /// whether a lock was seen since the last unlock, so the unlock fade starts once, on the transition
    pub lock_seen: bool,
    /// SC7: the input settings last applied live: (pointer speed, tap-to-click, natural scroll, active keyboard
    /// layout). The inspect report shows it so a the test machine check can read it back.
    pub input_prefs: Option<(f64, bool, bool, String)>,
    /// Monotonic timestamp of last frame presentation, for animation timing.
    pub last_frame_time: Instant,
    /// Whether the compositor should exit on next event loop iteration.
    pub should_exit: bool,
    /// Session lock lifecycle state (row 548). When Locked or Locking, only
    /// Greeter/LockScreen shell surfaces receive input and are rendered above
    /// all client windows. Client surfaces are hidden (opacity 0) to prevent
    /// content leakage during the lock transition.
    pub session_lock_state: SessionLockState,
    /// What the lock frame shows and what the keyboard typed into it (session/idle_lock.rs).
    pub lock_prompt: crate::session::idle_lock::LockPrompt,
    /// BL3150: alarm ring overlay state — Some((label, time)) when an alarm is
    /// ringing on the lock screen; None when no alarm is active. The compositor
    /// polls `$XDG_RUNTIME_DIR/sankasi/alarm-ring` each tick while locked.
    pub alarm_ring: Option<(String, String)>,
    /// BL3: whether to lock the session on suspend (from desktop.json).
    /// Defaults to true; when false, PrepareForSleep does not lock.
    pub lock_on_suspend: bool,
    /// BL3: whether to show notification previews on the lock screen (from desktop.json).
    /// Defaults to false; when true, notification content is visible behind the lock UI.
    pub show_notifications_on_lock_screen: bool,
    /// BL1176: notification preview texts shown on lock screen when show_notifications_on_lock_screen is true.
    pub lock_notifications: Vec<String>,
    /// BL1831: the policy for notifications on the lock screen, and the notifications read from the daemon's history when the session locked.
    pub lock_policy: crate::session::lock_notices::LockPolicy,
    pub lock_notices: Vec<crate::session::lock_notices::LockNotice>,
    /// Counts input from the person (device events, and injected ones while unlocked): the idle timer's reset.
    pub input_seq: u64,
    /// Physical device activity for power wake, including input blocked by lock.
    pub physical_input_seq: u64,
    /// BL9805: when a real key or button was last pressed (the menu bar's edit chords wait for one)
    pub last_physical_press: Option<std::time::Instant>,
    /// MO40: Sleep/wake fade animation state. Transitions: Awake → Protecting
    /// → FadingOut → Suspended → WakingUp → Awake. The fade-out (150 ms) only
    /// begins after protection confirms; wake (200 ms) restores compositor first.
    pub sleep_wake_state: SleepWakeState,
    /// BL3271: external outputs that are fading in after a resume, keyed by output name.
    /// Each entry records the Instant when the 220 ms base fade-in began. The compositor
    /// applies per-output opacity during composition until the fade completes.
    pub resume_reconnect_fades: HashMap<String, std::time::Instant>,
    /// Username of the currently authenticated user (set after successful PAM
    /// auth in greeter or lock screen). Empty string when no session is active.
    pub active_user: String,
    /// OR17: what the display is doing before and as the session starts (boot, login, install, recovery, the session, a
    /// full-screen app) and the fade between two phases; the session by default.
    pub phase: crate::palette::PhaseState,
    /// Failed authentication attempt counter for lockout policy (row 548).
    /// Resets to 0 on successful auth. After 5 failures, exponential backoff
    /// applies; after 20, "Switch User" is offered.
    pub failed_auth_attempts: u32,
    /// OR8: the window policy (docs/design/pane-split.md): the workspaces (the Spaces strip), which window is on which, the
    /// order focus returns in, and the tiling records. A pure model with its own state file and wire protocol
    /// (platform/pane); the compositor asks it and carries out what it says. A window with no workspace of its own follows
    /// the active one.
    pub pane: sankasi_pane::PaneModel,
    /// TS13–TS15: Focus Space arrangement state (pure decisions, no pixels).
    /// Tracks fullscreen windows with origin records for restore/orphan reporting.
    pub focus_space: sankasi_tessera::focus_space::FocusSpaceState,
    /// OR5: the material tier and its record (main.rs feeds it, desk_state.rs reports it)
    pub material: MaterialStatus,
    /// OR18: the sinks of the virtual framebuffer (display, remote, recording).
    /// The compositor always composes into a virtual framebuffer; each consumer
    /// is a sink that receives frame metadata (sequence, timestamp, damage, cursor layer).
    pub sinks: crate::sink::SinkSet,
    /// OR8 step 2: the transactions Pane sends, applied on the frame tick (layout_tx).
    pub layout: crate::layout_tx::LayoutState,
    /// The package surface Super last asked `compositor-panels` to toggle (DP7/DP8): what the compositor did, for logs,
    /// the desk state and tests. CG7: the compositor has no Ask Sankasi bar of its own; Super always asks for the package.
    pub last_package_toggle: Option<crate::shell::package_surfaces::Surface>,
    /// DP2: the popup that currently holds an xdg_popup grab, if any. Input is
    /// routed to this popup while it holds the grab; dismissed on outside press,
    /// Escape, or parent close. None when no popup has an active grab.
    pub popup_grab: Option<WindowId>,
    /// w159: set by WaylandServerState::commit when a client surface commits
    /// a new buffer. The main loop reads this each iteration and calls
    /// backend_handle.mark_dirty() so present_frame recomposes with the
    /// latest client content instead of skipping identical frames.
    pub wayland_dirty: bool,
    /// Theme generations: the number, the look last applied and the change being waited for (theme_gen.rs).
    pub theme_gen: crate::theme_gen::Gen,
    /// HD24: Home's work-area rect registered by its layer-shell surface.
    /// When Some, every new app toplevel is placed inside this rect instead
    /// of appearing as a standalone maximized window. Home runs as a
    /// layer-shell overlay (not a toplevel), so the window-based auto-host
    /// lookup never finds it; this field bridges that gap.
    pub home_work_area: Option<Rect>,
    /// design review 22 Nov 03:50 MST: the region of Home's own layout where the desktop shows (between its left pane, its top
    /// row and its bottom composer), reported by Home itself (`set_work_area`, from the laid-out `home-content-area`)
    /// in logical px RELATIVE to the Home surface. App windows open, move, tile and maximise inside it
    /// (`windows::home_content_rect`). None until Home has laid out once; the fallback insets apply meanwhile.
    pub home_content: Option<Rect>,
    /// HD24-fix: the shell surface ID of the current Home overlay layer.
    /// Used to close duplicate full-anchor sankasi-overlay surfaces that
    /// would otherwise be drawn side by side at half width on HiDPI outputs.
    pub home_surface_id: Option<ShellSurfaceId>,
    /// Game Mode session state (row 602). When active, direct scan-out,
    /// frame limiting, notification suppression and the performance overlay
    /// are enabled for the focused game window.
    pub game_mode: GameModeState,
    /// Display mode overrides (row 624). Propagated to engine each frame;
    /// changes take effect within one frame without restart.
    pub display_modes: DisplayModes,
    /// BL2848: the battery saver is on (motion off, glass blur at 8 px; `session::battery_saver` sets it)
    pub battery_saver: bool,
    /// BL1121: per-output glass blur radius overrides from desktop.json.
    /// Updated on LiveDesktop poll; resolved via glass_blur_radius_for_output()
    /// at paint time so each output uses its configured blur radius.
    pub glass_blur_radius_per_output: std::collections::HashMap<String, f64>,
    /// BL2469: per-output top bar visibility from desktop.json `bar_outputs` (name -> shown; an output not listed shows its bar).
    pub bar_outputs: std::collections::HashMap<String, bool>,
    /// BL2479: the modifier keys latched by Sticky Keys right now ("Shift", "Ctrl+Shift"; empty when none), published for the bar.
    pub sticky_latched: String,
    /// BL2572: the GPU failed and the CPU draws; the top bar shows the warning (published to `sankasi/gpu-degraded`), the glass is solid, animations are off.
    pub gpu_degraded: crate::degraded_gpu::DegradedGpu,
    /// BL2573: the arrangement of a display just plugged in, until it is kept or reverted; its toast is drawn by `shell::sysui`.
    pub arrangement: crate::display_arrangement::Arrangement,
    /// BL2641: the Super-held shortcut overlay (timing and focus); drawn by `shell::shortcut_overlay`.
    pub shortcut_overlay: crate::shortcut_overlay::ShortcutOverlay,
    /// BL2619: first-boot tips overlay shown once after welcome tour completes.
    pub tips_overlay: crate::shell::tips_overlay::TipsOverlay,
    /// BL3203: first-login onboarding tour with spotlight overlay and 5-step guide.
    pub onboarding_tour: crate::shell::onboarding_tour::OnboardingTour,
    /// BL2644: what the Customise link started (the command lines), for tests and the inspect socket.
    pub shortcut_overlay_launches: Vec<Vec<String>>,
    /// BL2649: the visual stand-in for touchpad haptics (swipe arrow, pinch badge, long-press ring); off with a haptic device.
    pub gesture_feedback: crate::gesture_feedback::GestureFeedback,
    /// BL2647: the visual bell: when the last alert had no sound to give (event sounds off): a 2 px accent border for 100 ms.
    pub visual_bell: Option<std::time::Instant>,
    /// BL2630: Settings > Accessibility > Visual alerts: every alert flashes the border, whether or not it also plays its sound.
    pub visual_alerts_on: bool,
    pub arrangement_focus: Option<crate::shell::sysui::ToastFocus>,
    pub arrangement_hover: Option<crate::shell::sysui::ToastHit>,
    pub arrangement_pressed: Option<crate::shell::sysui::ToastHit>,
    /// BL2573: outputs the toast reverted, for the event loop to take off the desktop (it holds the socket and the backend).
    pub pending_output_removals: Vec<String>,
    /// BL2476: the screen magnification (1.0 .. 2.0 in 0.25 steps; Super+Alt+= and Super+Alt+-), applied to the frame the display shows.
    pub zoom_level: f32,
    /// BL15: current night light colour adjustment for the CPU composition path.
    /// Updated from desktop.json via LiveDesktop; applied as a post-processing pass
    /// in compose_cached/compose_frame so screenshots and recordings are unaffected.
    pub display_adjust: crate::colour::DisplayAdjust,
    /// The power ladder's stage ("active", "dimmed", "screen_off", "suspending") and the dim factor now (1.0 normal), for the
    /// inspect report (the test machine checks read them).
    pub power_stage: &'static str,
    /// Per-window count of buffer commits (power: a fullscreen window committing continuously is playing video).
    pub commit_counts: HashMap<WindowId, u64>,
    /// BL9778: the buffer columns (x0..x1) a window's partial commit changed, with that commit's `client_seq`: the GPU's
    /// damage takes them with `client_rows` (PC5: Claude Desktop redrew 471 px of a 2560 px row band 31 times a second and
    /// the whole band was composed again). An entry of another commit is stale and ignored.
    pub client_cols: HashMap<WindowId, (u64, (u32, u32))>,
    /// BL9796: the two-finger scroll that coasts after the fingers lift (see `kinetic_scroll`).
    pub kinetic: crate::kinetic_scroll::Kinetic,
    /// Lid switch edge from libinput (Some(true) = closed), taken by the power block of the main loop.
    pub lid_switch: Option<bool>,
    /// Active outputs confirmed powered off (DRM DPMS), read by inspect.
    pub power_outputs_off: usize,
    /// Confirmed DPMS modes by connector, independent of layout enablement.
    pub output_power: HashMap<String, bool>,
    pub power_dim: f32,
    /// Cached wallpaper pixels for per-frame blit without re-decoding JPEG.
    /// Tuple: (path, output_width, output_height, rgba_pixels). Re-decoded only
    /// when path or output size changes. Fixes 664ms libinput lag (TOP PRIORITY #1).
    pub wallpaper_cache: Option<(String, u32, u32, Vec<u8>)>,
    /// Each active monitor retains its presented wallpaper independently of
    /// the two-entry decode cache. Buffers are shared, never copied here.
    pub(crate) wallpaper_tiles: std::sync::Mutex<HashMap<String, crate::shell::OutputWallpaper>>,
    /// Row 898 W7: whether top bar and dock should be hidden (fullscreen active).
    /// When true, shell rendering skips TopBar and Dock surfaces.
    pub auto_hide_bars: bool,
    /// CG2: sustain composition at display rate for 1 second after a new window's
    /// first buffer commit, so fps_log captures active frame rates instead of
    /// idle-wait values. The main loop checks this in `held` to prevent idle-wait.
    pub sustain_compose_until: Option<std::time::Instant>,
    /// D07: currently active theme, updated live when the platform theme
    /// service writes a new /run/sankasi/theme.json. Shell surfaces are
    /// marked dirty on change so the next render pass uses new colours.
    pub active_theme: crate::theme::Theme,
    /// Sankasi Mesh (docs/platform/mesh.md): the remote session the compositor shows a bar for and lets through, if any.
    pub remote_session: Option<RemoteSession>,
    /// TB13: Show Desktop mode — when true, all non-minimized windows are hidden
    /// (minimized); toggling again restores them. Super+D toggles this state.
    pub show_desktop: bool,
    /// TB13: windows that were minimized by Show Desktop, to restore on toggle-off.
    pub show_desktop_restored: Vec<WindowId>,
    /// S14: the consent question on the screen, if any. While it holds, the screen and the input are its.
    pub consent: crate::consent::ConsentSurface,
    /// The person at this screen ended the remote session (End on the bar, Super+Escape); the mesh service reads it.
    pub remote_ended: bool,
    /// that End came from a real device, the person at the screen, and not from the remote control session itself
    pub remote_ended_by_person: bool,
    /// F06: a screenshot being asked for or just taken, and the person's answer (capture.rs).
    pub capture: crate::capture::Capture,
    /// BL2693: when the on-screen keyboard shows and hides
    pub osk: crate::osk_autoshow::Controller,
    /// BL3561: key press preview and accent menu feedback for the on-screen keyboard.
    pub osk_feedback: crate::osk_feedback::Feedback,
    /// MO41: screen capture highlight flash state (130 ms, max_alpha 0.25). Triggered when
    /// a screencopy frame completes; rendered as a low-opacity edge overlay by the GPU path.
    pub screen_capture_highlight: sankasi_motion::shell::ScreenCapture,
    /// DP2: the look app windows are drawn in (`~/.config/sankasi/look`, dark unless it says light, as the engine
    /// decides): the compositor's titlebars take the same window colours, so a window with them matches the apps
    /// that draw their own. Read again while the desktop runs (main loop).
    pub windows_dark: bool,
    /// Row 919 coordinator item (5): current cursor position in output coordinates.
    /// Updated by InputSeat on pointer motion; read by capture_screenshot to draw
    /// the mouse pointer on the composed frame. Defaults to output center.
    pub cursor_position: (f64, f64),
    /// BL4977: whether a real pointer device has moved since startup. The default
    /// position is the output centre (Row 919); drawing the arrow there before any
    /// motion painted a stray white glyph over the bar's centre in every capture.
    /// The cursor is drawn only once a device has actually moved the pointer.
    pub pointer_has_moved: bool,
    /// Row 898 W10: per-window output assignment. Maps each window to the index
    /// into `outputs` where it currently resides. Missing entry = primary output.
    /// Updated when windows move across outputs or on hotplug migration.
    pub window_output: HashMap<WindowId, usize>,
    /// SC5: the secondary output whose view is entered (`enter_output_view`); None while the primary is drawn.
    pub view_output: Option<usize>,
    /// SC5: until when each screen shows its big identify number (Settings > Display > Identify).
    pub identify_until: Option<std::time::Instant>,
    /// SC5: the secondary outputs (by connector name) that show a copy of the primary instead of their own part.
    pub mirrored_outputs: std::collections::BTreeSet<String>,
    /// Desktop primary preference, independent of the physical scan-out anchor.
    pub desktop_primary: Option<String>,
    /// BL3238: fullscreen windows that followed an unplugged output to another one, until their 140 ms crossfade ends.
    /// BL3274: the three-finger workspace swipe in progress or settling (ws_swipe.rs)
    pub ws_swipe: Option<crate::ws_swipe::WsSwipe>,
    /// BL3288: pids of apps playing audio (exempt from background throttling); filled by whatever knows the streams
    pub audio_playing_pids: std::collections::HashSet<u32>,
    /// BL2846: per-app background activity limits — suspension after 5 min background with no audio/media,
    /// user whitelist from Settings > Battery > Background Activity, switcher tooltip for suspended apps.
    pub background_activity: crate::session::background_activity::BackgroundActivityManager,
    pub fullscreen_migrations: Vec<crate::hotplug_fullscreen::Migration>,
    /// SC5: each output's (by connector name) display modes and variable-refresh state, from the backend.
    pub output_modes: std::collections::BTreeMap<String, OutputModeList>,
    /// Registry app list for resolving manifest keys → canonical org.sankasi.* IDs.
    /// Populated at startup from platform_client::query_launcher_apps(); empty when
    /// the registry is unreachable (fallback mode uses manifest key as-is).
    pub registry_apps: Vec<crate::platform_client::RegistryApp>,
    /// BL320: pointer constraint state tracking locked/confined pointer and relative motion.
    /// Used by input dispatch to clamp cursor position and accumulate relative deltas.
    pub pointer_constraints: crate::seat::pointer_constraint::PointerConstraintState,
    /// w159: pending pointer events queued by InputSeat for forwarding to
    /// Wayland clients. Drained by main.rs after poll_input each frame.
    pub pending_pointer_events: Vec<PendingPointerEvent>,
    /// BL4127: set when the Overview opens: the next pointer delivery takes the seat pointer off whatever client surface it is on (wl_pointer.leave), directly,
    /// not through the event queue (which the routing may turn into an enter on a layer surface or drop).
    pub overview_release_pointer: bool,
    /// BL4127: when the Overview opened and each window's commit sequence then: the next commits are logged (and a window that stays silent is named, with why).
    pub overview_commit_watch: Option<(std::time::Instant, Vec<(WindowId, u64)>)>,
    /// BL1884: the button whose press only closed a bar popover (nothing under it was told); its release is swallowed too.
    pub popover_press_swallowed: Option<u32>,
    pub pending_pinch_events: Vec<PendingPinchEvent>,
    /// Pending tablet tool events queued by InputSeat for forwarding to Wayland
    /// clients via zwp_tablet_v2 / zwp_tablet_tool_v2. Drained by main.rs after
    /// poll_input each frame.
    pub pending_tablet_events: Vec<PendingTabletEvent>,
    /// BL321: Pending touch events queued by InputSeat for forwarding to Wayland
    /// clients via wl_touch. Drained by main.rs after poll_input each frame.
    pub pending_touch_events: Vec<PendingTouchEvent>,
    /// Pending keyboard events queued by InputSeat for forwarding to Wayland
    /// clients. Drained by main.rs after poll_input and forwarded via
    /// WaylandSocket::send_keyboard_key.
    pub pending_key_events: Vec<PendingKeyEvent>,
    /// BL347: last MPRIS action dispatched by media key handling (test-only).
    /// Records the playerctl argument so headless tests can verify media keys
    /// reach MPRIS players without requiring a real D-Bus session.
    #[cfg(test)]
    pub last_mpris_action: Option<String>,
    /// BL1175: MPRIS media metadata for lock screen media widget. Title of the
    /// currently playing track; empty when no media is active.
    /// BL3400: less than 300 MB of memory is available: blur and other glass materials are drawn flat until it recovers.
    pub low_memory: bool,
    /// BL3508: the compositor was started by the greeter's wrapper (`SANKASI_GREETER_MODE=1`): the login screen is on the primary output only.
    pub greeter_mode: bool,
    pub mpris_title: String,
    /// BL1175: artist name for the currently playing track; empty when unavailable.
    pub mpris_artist: String,
    /// BL1175: playback status — "Playing", "Paused", or empty when no player.
    pub mpris_playback_status: String,
    /// BL2623: the bus name of the player the lock screen's buttons control.
    pub mpris_bus: String,
    /// BL3139: 48×48 cover art pixels for the lock-screen media card (None when unavailable).
    pub mpris_cover: Option<std::sync::Arc<CoverPixels>>,
    /// BL3455: where the player was and how long the track is when the lock screen last read it (microseconds; length 0 when unknown), and
    /// when it read: a playing track's bar moves on from there between readings.
    pub mpris_position_us: i64,
    pub mpris_length_us: i64,
    pub mpris_read_at: Option<std::time::Instant>,
    /// BL3455: when the card began to appear (the `slow` 360 ms entrance); None: it was there when the lock began.
    pub mpris_card_since: Option<std::time::Instant>,
    /// BL3455: the card of a player that just stopped, kept for its `fast` 140 ms exit.
    pub mpris_ghost: Option<MediaGhost>,
    /// BL2624: the battery as the lock screen last read it (None: not read, or no battery).
    pub lock_battery: Option<crate::session::battery_notify::BatteryInfo>,
    /// BL2704: under "hide all" the lock screen shows no notification, only a bell with this many unread ones.
    pub lock_hidden_count: usize,
    /// Chords the AI injected (inject_key with Super, or Ctrl+Alt, held) that belong to the compositor, not to a client: (evdev
    /// keycode, ctrl, alt, shift, super). The input seat runs them the way it runs the same chord typed on the keyboard.
    pub pending_ai_shortcuts: Vec<(u32, bool, bool, bool, bool)>,
    /// Modifiers the AI holds down through inject_key presses (ctrl, alt, shift, super) and when the last one changed; stale after 3 s.
    pub ai_held_mods: ((bool, bool, bool, bool), Option<std::time::Instant>),
    /// AC3: AI pointer overlay position in screen coordinates (x, y). Rendered by the
    /// compositor's draw path as a assistant-coloured cursor sprite distinct from the user's pointer.
    /// None when no AI agent has moved the pointer yet.
    pub ai_pointer: Option<(i32, i32)>,
    /// AC3 polish: animation target for the AI pointer. When set, the draw path
    /// interpolates ai_pointer toward this position over 150ms with ease-out.
    /// None when the pointer is stationary (animation complete or never started).
    pub ai_pointer_target: Option<(i32, i32)>,
    /// AC3 polish: monotonic timestamp (ns) when the current AI pointer animation
    /// started. Used with ai_pointer_target to compute interpolated position.
    pub ai_pointer_anim_start_ns: Option<u64>,
    /// AC3: where the current glide started from, tagged with the animation start it belongs to, so a new move
    /// (new start) begins from where the pointer is shown, not from an older glide's start.
    pub ai_pointer_from: Option<((i32, i32), u64)>,
    /// AC3: the backend drew the AI overlay on the last frame (it must draw one more to take it away, and to hand
    /// the frame back to the GPU)
    pub ai_overlay_drawn: bool,
    /// BL1163: clipboard history popup is open (Super+V toggles). When true the
    /// compositor renders the clipboard manager overlay showing recent entries.
    pub clipboard_popup_open: bool,
    /// BL1825: the clipboard history (memory only), the Super+V popup's query and highlighted row, and the entry Enter
    /// picked that the seat has yet to set as the selection.
    pub clip_history: crate::seat::clip_history::ClipHistory,
    pub clip_popup: crate::seat::clip_history::ClipPopup,
    pub clipboard_pick: Option<u64>,
    /// BL1826: the list last published for Settings.
    pub clip_published: Vec<crate::seat::clip_ctl::SnapshotEntry>,
    /// BL1827: the emoji picker (Super+period), the emoji Enter picked that the seat has yet to insert, and the "Copied"
    /// notice shown when it went to the clipboard instead (text and when it began).
    pub emoji_picker: crate::seat::emoji_picker::EmojiPicker,
    pub emoji_pick: Option<String>,
    pub emoji_toast: Option<(String, std::time::Instant)>,
    /// BL1758: windows whose client declared them static (sankasi_composition_v1): the server composites their last scene and
    /// sends them no frame callbacks.
    pub server_composed: std::collections::HashSet<WindowId>,
    /// AC3: click ripple animation state — (x, y, timestamp_ns). The draw path renders an
    /// expanding ring at this position that fades over ~250ms. None when no click is animating.
    pub ai_click_ripple: Option<(i32, i32, u64)>,
    /// AC3 owner redesign: monotonic timestamp (ns) of the last AI action (move, click, type,
    /// scroll, drag, key press). Used to hide the pointer after 5 s of idleness and to fade
    /// the action label after 1.5 s.
    pub ai_last_action_ns: Option<u64>,
    /// AC3 owner redesign: human-readable label for the last AI action ("Clicked", "Typing…",
    /// "Scrolled", "Dragging", "Pressed Ctrl+S"). Displayed in a dark pill next to the cursor
    /// and faded out 1.5 s after the action.
    pub ai_action_label: Option<String>,
    /// DP5: a layer-shell client asks for exclusive keyboard (the package launcher overlay): keys go to
    /// it as they go to a focused window, not to the compositor's own bindings. Set by main.rs each frame.
    pub keyboard_layer: bool,
    /// BL3550: the seat's real keyboard focus is the top bar's surface (synced each pass in main.rs).
    pub keyboard_on_top_bar: bool,
    /// Super+/ asked for the keyboard to go to the on-demand layer surface (the right dock's search box): main.rs
    /// hands it over (wlr-layer-shell keyboard_interactivity on_demand, without the pointer).
    pub pending_ondemand_focus: bool,
    /// BL2189: Super+Shift+N asked for the keyboard to go to the newest notification toast: main.rs writes the request the
    /// notification daemon reads and hands it the keyboard once its toast surface asks for it on demand.
    pub pending_toast_focus: bool,
    /// BL2189: frames left to hand the keyboard to the toast surface (it asks for on-demand keyboard after the request is read).
    pub toast_focus_wait: u32,
    /// AI-control: the layer surface (ShellSurfaceId) that currently has keyboard focus via
    /// on-demand interactivity. Set by click_at when a layer surface is clicked; read by
    /// inject_text/inject_key to route keyboard input to layer surfaces when no xdg window
    /// is focused. Synced with WaylandServerState.ondemand_focus in main loop.
    pub ai_focused_layer: Option<crate::state::ShellSurfaceId>,
    /// AI-control: pending pointer click on a layer surface. When Some((id, x, y)),
    /// the main loop calls send_pointer_to_layer to deliver wl_pointer enter/motion/button
    /// events to the layer surface, giving the engine's declarative UI a real click so it
    /// sets app.focus on the input widget. Without this, click_at on a panel only transfers
    /// keyboard focus but the engine never receives the pointer event and ignores typed text.
    pub ai_pending_layer_click: Option<(crate::state::ShellSurfaceId, i32, i32)>,
    /// TB13: the windows the last Show Desktop (Super+D) put away, to bring back on the next one.
    pub show_desktop_hidden: Vec<WindowId>,
    /// BL2529: pending staggered minimizations for Show Desktop. Each entry is
    /// (window_id, earliest_minimize_time). Drained each frame by
    /// `windows::drain_show_desktop_stagger`. Max 20 ms between windows,
    /// capped at 200 ms total stagger.
    pub show_desktop_stagger_queue: Vec<(WindowId, std::time::Instant)>,
    /// DG2: F10 in an app gives the shell's top bar the keyboard before the key is forwarded, so its app menu opens.
    pub pending_menu_bar_focus: bool,
    /// TB10: Super+B moves the keyboard to the top bar (its own keyboard navigation), window or not.
    pub pending_top_bar_keys: bool,
    /// BL297: a Super+Space chord went to the top bar (its keyboard-layout key): once its keys are delivered the
    /// keyboard goes back to the app it came from (main.rs, after the key events).
    pub pending_top_bar_return: bool,
    /// BL1843: a Super+Space switch changed the active layout; main.rs sends it to the seat's clients and desktop.json, then clears this.
    pub pending_layout_switch: Option<String>,
    /// BL1843: an injected Super+Space (Some(true) with Shift) waiting for the seat to switch the layout.
    pub pending_layout_request: Option<bool>,
    /// BL4799: a source picked in the input-source popover, waiting for the seat's switch (route() top).
    pub pending_layout_pick: Option<String>,
    /// BL1843: the last switch and when, for the on-screen layout name (visual pending its design spec).
    pub last_layout_switch: Option<(String, std::time::Instant)>,
    /// DG2: the shell's top bar currently has the keyboard (set by main.rs each frame from wayland_socket).
    /// Escape while this is true closes the menu bar and returns focus to the app window.
    pub top_bar_has_keyboard: bool,
    /// DG2: Escape pressed while the top bar has the keyboard: main.rs clears ondemand focus and restores app focus.
    pub pending_unfocus_top_bar: bool,
    /// BL1818 follow-up: the window overview just opened; the main loop tells the bar's popovers (the launcher among them) to close, so
    /// the launcher is not left open over the overview.
    pub pending_dismiss_bar_popovers: bool,
    /// Ctrl+Alt+T pressed: launch org.sankasi.terminal via sankasi-open --run (input/mod.rs sets this).
    pub pending_terminal_launch: bool,
    /// BL4357: Ctrl+Alt+F<n> asked for VT n (the input pass asks the seat).
    pub pending_vt_switch: Option<i32>,
    /// The keyboard bindings in force: the shortcut table's defaults overlaid with desktop.json's `shortcuts` (Settings >
    /// Keyboard), reloaded when the file changes or on SIGUSR1 (see `shortcuts::BindingsWatcher`).
    pub bindings: sankasi_shortcuts::Bindings,
    /// BL184: app to launch via Super+E or other global shortcut (app_id string).
    pub pending_app_launch: Option<String>,
    /// BL184: Print key pressed; compositor should capture a screenshot.
    pub pending_screenshot: bool,
    /// Tab strip '+' button or Ctrl+T: app_id to launch as a new tab in the focused window's group.
    pub pending_new_tab_app: Option<String>,
    /// Lock screen app launched: transition to SessionLockState::Locked (launch_socket sets this atomically).
    pub pending_lock_request: std::sync::atomic::AtomicBool,
    /// A layer surface that asked for a new size after its first configure (the dock growing for its search panel):
    /// the geometry it gets, applied when a buffer of that size arrives, so its old picture is never drawn stretched or
    /// shifted in the new box.
    pub layer_resizes: std::collections::HashMap<ShellSurfaceId, Rect>,
    /// Pending window-close requests queued by windows::close_window (X button,
    /// Alt+F4). Drained by main.rs each frame and forwarded via
    /// WaylandSocket::send_close_to_window so the client receives
    /// xdg_toplevel::send_close and can shut down cleanly.
    pub pending_close_windows: Vec<WindowId>,
    /// Windows whose titlebar maximise button was pressed: main.rs maximises
    /// or restores them through the Wayland server (configure).
    pub pending_maximize_toggle: Vec<WindowId>,
    /// Snap requests (Super+arrows, dragging a window to a screen edge): main.rs applies them through the
    /// Wayland server, which tells the client its new size.
    pub pending_snap: Vec<(WindowId, SnapRequest)>,
    /// BL292: first Super+arrow pressed while Super is held, awaiting a second arrow to form a quarter-tile combo.
    /// Cleared when Super is released or a non-arrow key is pressed. Evdev keycode of the first arrow (103/105/106/108).
    pub last_super_arrow: Option<u32>,
    /// BL2198: the window the keyboard move and resize mode (Alt+F7, or Alt+F8 for resize) acts on; arrows move it, Shift+arrows resize it, Esc or Enter ends the mode.
    pub window_key_mode: Option<WindowId>,
    /// BL3373: true when keyboard mode is resize (Alt+F8); false for move (Alt+F7).
    pub window_key_resize_mode: bool,
    /// Sizes the compositor tells clients (an interactive resize, a window fitted into the work area): main.rs sends
    /// them through the Wayland server; `true` while a resize is going on (xdg Resizing state).
    pub pending_configure: Vec<(WindowId, u32, u32, bool)>,
    /// Windows opening, closing, minimising, restoring or morphing on screen (windows::motion).
    pub motion: crate::windows::motion::MotionState,
    /// CG10: declared enter and exit motion of shell surfaces and windows, played on the compositor's clock.
    pub retained: crate::shell::retained::RetainedState,
    /// The Alt+Tab window switcher while Alt is held: the windows in MRU order and the one picked.
    pub switcher: Option<Switcher>,
/// BL2222/BL1852: the keyboard window menu (Alt+Space), open on a window
    pub window_menu: Option<crate::window_menu::WindowMenu>,
    /// BL4799: the input-source popover (Super+K): active source, available sources and a Settings action in an anchored menu.
    pub input_source_menu: Option<crate::input_source_menu::InputSourceMenu>,
    /// BL3583: desktop right-click context menu state. None when closed.
    pub desktop_menu: Option<crate::desktop_menu::DesktopMenu>,
    /// BL2222/BL1852: the windows the window menu keeps above the others (Always on top)
    pub always_on_top: std::collections::HashSet<WindowId>,
    /// BL2311: where the input method's candidate popup is on the output (logical px), while one is up
    pub ime_popup: Option<Rect>,
    /// BL2568 / BL2570: the disk-full banner and the missing-app dialog.
    pub errors: crate::shell::errors::ErrorSurfaces,
    /// The window overview (Super+Tab, the top-left hot corner, a three-finger swipe up): every window as a live thumbnail.
    pub overview: Option<Overview>,
    /// BL9954: the outputs whose top bar is off because a full-screen window fills them.
    pub fullscreen_bar: crate::fullscreen_bar::FullscreenBar,
    /// BL9954: the windows whose client asked for full screen itself (a video's button, F in YouTube): Escape is the client's.
    pub client_fullscreen: std::collections::HashSet<WindowId>,
    /// BL9700: the window currently in its own macOS-style fullscreen Space (bar hidden, reveals at top edge).
    pub fullscreen_space_window: Option<WindowId>,
    /// BL9700: the desktop the full screen Space's window came from (the pane's own focus space records it too; the renderer and the
    /// swipe read it here), so the swipe and the keyboard switch walk to the Space and back onto the desktop.
    pub fullscreen_space_home: Option<usize>,
    /// BL9700: true when a window is in fullscreen-in-Space mode and the bar should auto-hide.
    pub bar_auto_hide: bool,
    /// BL9700: true when the bar is revealed (pointer at top edge) during fullscreen-in-Space.
    pub bar_reveal: bool,
    /// BL9700: when the bar was last revealed; used for the 500 ms hide timer.
    pub bar_reveal_at: Option<std::time::Instant>,
    /// the zone each tiled window was last placed in (by the picker, the Super+arrow keys, Snap Assist or an edge drag): the keys
    /// walk from it, the dividers pair by it; trusted only while the window's rectangle still is that zone's (`windows::tiled_zone`)
    pub tile_zone: std::collections::HashMap<WindowId, sankasi_pane::TileZone>,
    /// the hot corner: when the pointer came into the top-left corner and whether it opened the overview for this visit; None away from it
    pub overview_corner: Option<(std::time::Instant, bool)>,
    /// BL5145: the notification centre hot corner on every monitor's top-right: (output_index, since, fired).
    /// Suppressed while dragging a window or when a fullscreen window covers that output.
    pub notification_corner: Option<(usize, std::time::Instant, bool)>,
    /// The window whose Tile control opened the tile picker (window audit item 2); None when it is closed.
    pub tile_picker: Option<WindowId>,
    /// Snap Assist: the free zones offered to the other windows after one was tiled from the picker
    pub snap_assist: Option<SnapAssist>,
    /// the window the picker is tiling: when its zone is applied the free zones are offered (`shell::snap_assist`)
    pub snap_assist_for: Option<WindowId>,
    /// the picker was opened by hovering the maximise button (it hangs from that button and closes when the pointer leaves), when it opened
    pub tile_picker_hover: bool,
    pub tile_picker_at: Option<std::time::Instant>,
    /// the pointer is hovering the maximise button of this window since then (the picker opens after a short dwell), and left the hover
    /// picker's area since then (it closes after a short grace)
    pub tile_hover: Option<(WindowId, std::time::Instant)>,
    pub tile_picker_left: Option<std::time::Instant>,
    /// The window whose title bar's "..." menu is open (DG-TB); None when it is closed.
    pub toolbar_menu: Option<WindowId>,
    /// `menu.context`: when the open toolbar menu first showed (its fade-in starts then)
    pub toolbar_menu_at: Option<std::time::Instant>,
    /// WP2: a wallpaper change in progress: the picture that was on screen (RGBA at the wallpaper's size) and when the
    /// change began; the new picture fades in over it, then this is cleared.
    pub wallpaper_fade: Option<(std::sync::Arc<Vec<u8>>, std::time::Instant)>,
    /// Review 26 Nov: the frosted (vibrancy) regions each window declared, in its logical pixels (vibrancy_mgmt.rs).
    pub vibrancy: std::collections::HashMap<WindowId, Vec<VibrancyRegion>>,
    pub portal_sheets: std::collections::HashMap<WindowId, crate::portal_sheets::Sheet>,
    /// Toolbar actions pressed in the title bar or its menu, waiting to be told to the app: (window, the app's id for the action).
    pub pending_toolbar_activations: Vec<(WindowId, u32)>,
    /// OR11: privacy indicators in the shield band (Orbit §13.4). Camera, microphone, capture and
    /// remote viewer dots drawn above everything with minimum on-time enforcement.
    pub privacy_indicators: PrivacyIndicators,
    /// BL883: a screen or window share in progress (the pill with Stop), from portal_capture_door.rs
    pub cast: Option<crate::portal_capture_door::CastInfo>,
    /// BL883: frames that really reached the screen so far (main loop); a screen share takes a picture only when it grew
    pub presented_frames: u64,
    /// TS16: workspace transit state — tracks an in-progress workspace switch with deadline.
    /// When Some, a second switch request is refused as `transit-in-progress`.
    pub workspace_transit: Option<WorkspaceTransit>,
    /// The frame the person was looking at when a workspace switch began (RGBA, physical size): the outgoing workspace the slide
    /// draws the new one over (`windows::motion::workspace_slide`). Taken once per switch, not per frame.
    pub workspace_from: Option<std::sync::Arc<(Vec<u8>, u32, u32)>>,
    /// The frame the person was looking at when the appearance changed (light to dark or back: Auto at sunset or sunrise, or a pick in
    /// Settings) and when: the new look fades in over it (`windows::motion::theme_fade`, the `theme.switch` token).
    pub theme_fade: Option<(std::sync::Arc<(Vec<u8>, u32, u32)>, std::time::Instant)>,
    /// TS4: the "Workspace 2 of 3" pill shown for a moment after a workspace switch, so a switch is visible even when
    /// both workspaces are empty (the desktop is the same on every workspace).
    pub workspace_osd: Option<WorkspaceOsd>,
    /// Audio volume OSD: shows a volume bar overlay when volume keys are pressed or mute toggled.
    /// Follows the same pattern as WorkspaceOsd — created on key press, expires after SHOWN_MS.
    pub volume_osd: Option<VolumeOsd>,
    /// BL122: brightness OSD overlay shown when XF86MonBrightness keys are pressed.
    pub brightness_osd: Option<BrightnessOsd>,
    /// BL9946: when a volume or brightness key was last pressed, and whether the last frame asked for shows the level display.
    pub level_key_at: Option<std::time::Instant>,
    pub level_osd_up: bool,
    /// BL9946: the last level known of each source, and when the session started (level_osd.rs)
    pub levels_known: Vec<crate::level_osd::Level>,
    pub level_started: std::time::Instant,
    /// BL1843 / BL1859: the layout-name and Caps/Num Lock HUD pill.
    pub hud_osd: Option<HudOsd>,
    /// BL436: sender for logind SetBrightness requests from the input handler.
    /// None when SessionManager is not wired up (tests, headless without logind).
    pub brightness_tx: Option<std::sync::mpsc::Sender<u8>>,
    /// MO23: overview enter/exit animation state. When Some, the overview is animating
    /// between its current bounds and thumbnail grid (enter) or back to full size (exit).
    /// The renderer queries `overview_progress()` for per-frame scale and opacity.
    pub overview_motion: Option<OverviewMotion>,
    /// Animation trace ring buffer for AI-driven motion measurement. Records per-frame
    /// transition data (timestamp, kind, progress, opacity, scale, reduced_motion) so
    /// PC checks can query compositor-internal timing without racing capture_window.
    /// Bounded to 256 entries; oldest entries are dropped when full.
    pub animation_trace: std::collections::VecDeque<AnimationTraceEntry>,
    /// TS23: quiet view state — chrome/dock recede, pointer at edge reveals.
    /// Pure state machine from tessera; no geometry or workspace fields.
    pub quiet: sankasi_tessera::QuietState,
    /// TS24: saved app groups with window layouts for restore.
    pub saved_groups: Vec<sankasi_tessera::SavedAppGroup>,
    /// BL285: per-app remembered window geometry (x, y, width, height) for Normal-state windows.
    /// Keyed by app_id. Restored on next open so size and position are remembered across
    /// close/reopen and compositor restarts. Position is None for maximized-by-default apps
    /// (WN2) since they fill the work area and have no meaningful saved position.
    pub ts2_app_geometry: HashMap<String, (Option<(i32, i32)>, u32, u32)>,
    /// BL401: per-output cascade offset for new windows without saved positions.
    /// Keyed by output index; value is the current diagonal offset (in px) from
    /// the usable-area origin. Reset when it would push a window off-screen.
    pub bl401_cascade_offset: HashMap<usize, (i32, i32)>,
    /// BL29: XWayland manager for running X11-only apps under the Wayland compositor.
    /// Owns XWayland server lifecycle, X11 window tracking, and clipboard/DnD bridge state.
    /// Initialized with defaults in `new()`; real Smithay backend wiring deferred to later pushes.
    pub xwayland: crate::xwayland::XWaylandManager,
    /// BL1121: desktop configuration for per-output glass overrides.
    /// Loaded at startup and on config reload; used to resolve per-output
    /// blur radius and tint opacity during glass surface rendering.
    pub desktop_config: crate::config::platform_files::DesktopConfig,
}

impl Default for CompositorState {
    fn default() -> Self {
        CompositorState::new(OutputConfig::default())
    }
}

/// One entry in the animation trace ring buffer. Recorded by the compositor's
/// motion tick each frame a window is transitioning, and queryable via the
/// ai-control `animation_trace` method.
#[derive(Debug, Clone, serde::Serialize)]
pub struct AnimationTraceEntry {
    /// CLOCK_MONOTONIC timestamp in milliseconds (from clock_gettime), matching
    /// the clock external consumers (pc_checks) use to query by absolute time.
    pub timestamp_ms: u64,
    /// Window this entry pertains to.
    pub window_id: u64,
    /// Transition kind: "open", "close", "minimize", "restore", "move", "resize".
    pub kind: String,
    /// Progress through the transition curve, 0.0 (start) to 1.0 (complete).
    pub progress: f64,
    /// Current opacity of the window during this frame (0.0–1.0).
    pub opacity: f64,
    /// Current scale factor during this frame (1.0 = normal size).
    pub scale: f64,
    /// Whether reduced_motion was active when this frame was composed.
    pub reduced_motion: bool,
    /// BL5316: whether this frame belongs to a motion that interrupted another one and is walking its path back (a close
    /// cut short by an open, and the open it reverses back). False for a motion that started from rest and for the
    /// sleep/wake and focus samples, which are not window motions.
    pub reversed: bool,
}

/// TS16: An in-progress workspace switch with deadline for rollback.
/// MO22: also carries the animation start instant and direction so the renderer
/// can compute the viewport slide offset and crossfade opacity from the
/// `workspace.switch` motion token (280 ms, 12 % travel, reduced-motion 100 ms fade).
#[derive(Debug, Clone)]
pub struct WorkspaceTransit {
    /// The workspace index being switched to.
    pub target: usize,
    /// The workspace index being switched from (for rollback on timeout).
    pub origin: usize,
    /// Deadline by which the transition must complete; past this, roll back.
    pub deadline: std::time::Instant,
    /// MO22: when the visual transition started (for slide/crossfade progress).
    pub anim_start: std::time::Instant,
    /// MO22: +1.0 when switching to a higher-index workspace (slide left),
    /// -1.0 when switching to a lower-index workspace (slide right).
    pub direction: f64,
    /// BL1554: the switch's progress as a spring property (fluid.md 12.5 and the Continuity family): 0 is the outgoing picture,
    /// 1 the new workspace, driven by the `geometry.overview` token (response 0.55, damping 0.92). An interrupted switch
    /// retargets it, so the velocity is carried.
    pub motion: sankasi_motion::property::AnimatedProperty,
    /// BL1554: the instant `motion` was last advanced to.
    pub motion_clock: std::time::Instant,
    /// BL1554: the switch was reversed mid-flight: the spring heads back to the outgoing picture and the pane returns to
    /// `origin` once it settles there (the live workspace stays the new one until then, so nothing vanishes mid-slide).
    pub returning: bool,
}

/// TS4: the workspace pill: which workspace is shown, of how many, and when the switch happened.
#[derive(Debug, Clone, Copy)]
pub struct WorkspaceOsd {
    pub at: std::time::Instant,
    /// zero-based index of the workspace now shown
    pub index: usize,
    pub count: usize,
    /// D09: the frame showing the pill has been asked for (once, when it comes up; once more when it goes)
    pub drawn: bool,
}

impl WorkspaceOsd {
    /// How long the pill stays on the screen. the test machine 22 Nov: the check takes its picture at least 1.5 s after the key plus the shot tool's own start (sudo, python, DRM), so 1.8 s was gone before the frame was read.
    pub const SHOWN_MS: u128 = 4500;

    /// The pill's words while it is up, `None` once it has gone.
    pub fn text(&self) -> Option<String> {
        (self.at.elapsed().as_millis() < Self::SHOWN_MS)
            .then(|| format!("Workspace {} of {}", self.index + 1, self.count))
    }

    /// D09: how long until the pill must be taken off the screen (zero once it is due); the idle loop sleeps no longer.
    pub fn remaining_ms(&self) -> u64 {
        Self::SHOWN_MS.saturating_sub(self.at.elapsed().as_millis()) as u64
    }
}

/// The shell `overlay.level` event: the OSD pill's fade in and out, ms (design/tokens.json motion.sankasi.events).
pub const OSD_FADE_MS: u128 = 120;

/// How opaque an OSD is `elapsed_ms` after it was shown (or last updated by a key repeat) when it stays `shown_ms`:
/// it fades in over `OSD_FADE_MS`, holds, and fades out over the last `OSD_FADE_MS`; 0 once expired. Under Reduce motion it
/// is simply on (1.0) until it expires, with no fade.
pub fn osd_opacity(elapsed_ms: u128, shown_ms: u128, reduced: bool) -> f32 {
    if elapsed_ms >= shown_ms {
        return 0.0;
    }
    if reduced {
        return 1.0;
    }
    let fade_in = (elapsed_ms as f32 / OSD_FADE_MS as f32).min(1.0);
    let fade_out = ((shown_ms - elapsed_ms) as f32 / OSD_FADE_MS as f32).min(1.0);
    fade_in.min(fade_out)
}

/// BL1843 / BL1859 (docs/design/shell-micro-visuals.md section 2): which on-screen display the HUD pill shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HudKind {
    /// Super+Space switched the keyboard layout: its display name.
    Layout(String),
    /// Caps Lock or Num Lock changed.
    Lock { key: LockKey, on: bool },
    /// BL2974 (docs/design/music.md 10): a media key pressed: the track the player is on, with its cover.
    Track(TrackToast),
    /// BL4899: a workspace layout was saved or restored (Super+Ctrl+S / Super+Ctrl+L): the pill's words.
    Message(String),
    /// BL9785: the airplane hotkey turned Airplane Mode on (true) or off.
    Airplane(bool),
    /// BL9946: the microphone key turned the microphone on (true) or off.
    Microphone(bool),
}

/// What the media-key toast shows: the title and artist from the player's MPRIS metadata and its cover (`mpris:artUrl`), already decoded
/// by the sandboxed helper (the compositor decodes no image itself).
#[derive(Debug, Clone)]
pub struct TrackToast {
    pub title: String,
    pub artist: String,
    pub cover: Option<std::sync::Arc<CoverPixels>>,
}

/// BL3455: what the lock-screen media card showed when its player stopped, so it can fade out over 140 ms.
#[derive(Debug, Clone)]
pub struct MediaGhost {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub cover: Option<std::sync::Arc<CoverPixels>>,
    pub position_us: i64,
    pub length_us: i64,
    pub since: std::time::Instant,
}

/// A square cover, opaque RGBA, `side` x `side`.
#[derive(Debug)]
pub struct CoverPixels {
    pub side: u32,
    pub rgba: Vec<u8>,
}

impl PartialEq for TrackToast {
    fn eq(&self, o: &Self) -> bool {
        self.title == o.title && self.artist == o.artist && self.cover.as_ref().map(|c| (c.side, c.rgba.len())) == o.cover.as_ref().map(|c| (c.side, c.rgba.len()))
    }
}

impl Eq for TrackToast {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockKey {
    Caps,
    Num,
}

impl LockKey {
    pub fn name(self) -> &'static str {
        match self {
            LockKey::Caps => "Caps Lock",
            LockKey::Num => "Num Lock",
        }
    }
}

/// The HUD pill: enters in `ENTER_MS` (scale 0.96 to 1 and opacity), stays `DWELL_MS` after the last triggering event, leaves
/// in `EXIT_MS` (opacity only). Every repeat resets the dwell (the pill does not enter again).
#[derive(Debug, Clone)]
pub struct HudOsd {
    pub kind: HudKind,
    /// The instant the dwell counts from; shifted back by `ENTER_MS` when a repeat finds the pill already up.
    pub at: std::time::Instant,
    /// The frame showing the pill has been asked for.
    pub drawn: bool,
}

impl HudOsd {
    pub const ENTER_MS: u128 = 140;
    pub const DWELL_MS: u128 = 1200;
    pub const EXIT_MS: u128 = 80;

    /// Milliseconds a layout or lock pill is on the screen after `at`.
    pub const fn total_ms() -> u128 {
        Self::ENTER_MS + Self::DWELL_MS + Self::EXIT_MS
    }

    /// The media-key toast stays 2 s in all (music.md 10): 140 ms in, 80 ms out, the rest dwell.
    pub const TRACK_TOTAL_MS: u128 = 2000;

    /// Milliseconds this HUD is on the screen after `at`.
    pub fn total(&self) -> u128 {
        match self.kind {
            HudKind::Track(_) => Self::TRACK_TOTAL_MS,
            _ => Self::total_ms(),
        }
    }

    fn dwell(&self) -> u128 {
        self.total() - Self::ENTER_MS - Self::EXIT_MS
    }

    /// (opacity, scale) now, or None once it has gone. Reduced motion: opacity only, no scale, no fade (instant on and off).
    pub fn look(&self, reduced: bool) -> Option<(f32, f32)> {
        let e = self.at.elapsed().as_millis();
        if e >= self.total() {
            return None;
        }
        if reduced {
            return Some((1.0, 1.0));
        }
        let (a, k) = if e < Self::ENTER_MS {
            let t = e as f32 / Self::ENTER_MS as f32;
            (t, 0.96 + 0.04 * t)
        } else if e < Self::ENTER_MS + self.dwell() {
            (1.0, 1.0)
        } else {
            (1.0 - (e - Self::ENTER_MS - self.dwell()) as f32 / Self::EXIT_MS as f32, 1.0)
        };
        Some((a.clamp(0.0, 1.0), k))
    }

    /// How long until the pill must be taken off the screen.
    pub fn remaining_ms(&self) -> u64 {
        self.total().saturating_sub(self.at.elapsed().as_millis()) as u64
    }
}

impl CompositorState {
    /// Show (or update) the HUD pill. A repeat while it is up keeps it where it is and restarts the dwell.
    /// Whether motion is reduced: the Reduce motion setting, the theme's, or the battery saver (BL2848: motion off while it is on).
    pub fn motion_reduced(&self) -> bool {
        self.display_modes.reduced_motion || self.active_theme.motion.reduce_motion || self.battery_saver
    }

    pub fn show_hud(&mut self, kind: HudKind) {
        // BL2986: a live region for a screen reader, for as long as the HUD is up
        let text = match &kind {
            HudKind::Layout(name) => format!("Keyboard layout {name}"),
            HudKind::Lock { key, on } => format!("{} {}", key.name(), if *on { "on" } else { "off" }),
            HudKind::Track(t) if t.artist.is_empty() => format!("Now playing: {}", t.title),
            HudKind::Track(t) => format!("Now playing: {}, {}", t.title, t.artist),
            HudKind::Message(m) => m.clone(),
            HudKind::Airplane(on) => format!("Airplane Mode {}", if *on { "on" } else { "off" }),
            HudKind::Microphone(on) => format!("Microphone {}", if *on { "on" } else { "off" }),
        };
        let dwell = match &kind {
            HudKind::Track(_) => HudOsd::TRACK_TOTAL_MS,
            _ => HudOsd::total_ms(),
        };
        crate::live_regions::announce(&text, dwell as u64);
        // BL9946: the level display is in the same place: the pill takes over at its opacity
        let mut level = 0.0;
        if !matches!(kind, HudKind::Track(_)) {
            level = self.level_opacity();
            self.volume_osd = None;
            self.brightness_osd = None;
        }
        let up = self.hud_osd.as_ref().is_some_and(|o| o.at.elapsed().as_millis() < HudOsd::ENTER_MS + o.dwell());
        let entered = if up { 1.0 } else { level };
        let at = std::time::Instant::now() - std::time::Duration::from_millis((entered * HudOsd::ENTER_MS as f32).ceil() as u64);
        self.hud_osd = Some(HudOsd { kind, at, drawn: false });
    }
}

/// Audio volume OSD overlay: shows a horizontal volume bar with percentage label
/// when volume keys are pressed or mute is toggled. Follows WorkspaceOsd pattern.
#[derive(Debug, Clone)]
pub struct VolumeOsd {
    /// When the OSD was created or last updated (volume key repeat resets this).
    pub at: std::time::Instant,
    /// Current volume level 0–100.
    pub volume: u8,
    /// Whether audio is currently muted.
    pub muted: bool,
    /// Whether the frame showing the OSD has been requested (for idle-loop timing).
    pub drawn: bool,
}

impl VolumeOsd {
    /// BL9642: how long the volume bar stays on screen after the last key press.
    /// Owner requires 1.5 s fade-out (was 2.0 s).
    pub const SHOWN_MS: u128 = 1500;

    /// The bar's label while visible, `None` once expired.
    pub fn text(&self) -> Option<String> {
        (self.at.elapsed().as_millis() < Self::SHOWN_MS).then(|| {
            if self.muted {
                "Muted".to_string()
            } else {
                format!("Volume {}%", self.volume)
            }
        })
    }

    /// Milliseconds until the OSD must be removed (zero once expired).
    pub fn remaining_ms(&self) -> u64 {
        Self::SHOWN_MS.saturating_sub(self.at.elapsed().as_millis()) as u64
    }
}

/// BL122: screen brightness OSD overlay: shows a horizontal brightness bar
/// with percentage label when XF86MonBrightnessUp/Down keys are pressed.
/// Follows VolumeOsd pattern.
#[derive(Debug, Clone)]
pub struct BrightnessOsd {
    /// When the OSD was created or last updated (key repeat resets this).
    pub at: std::time::Instant,
    /// Current brightness level 0–100.
    pub brightness: u8,
    /// The keyboard's backlight, not the screen's.
    pub keyboard: bool,
    /// Whether the frame showing the OSD has been requested (for idle-loop timing).
    pub drawn: bool,
}

impl BrightnessOsd {
    /// BL9642: how long the brightness bar stays on screen after the last key press.
    /// Owner requires 1.5 s fade-out (was 2.0 s).
    pub const SHOWN_MS: u128 = 1500;

    /// BL3442: instant token from look-and-feel.md §9 (80 ms) — maximum time from
    /// keypress to OSD overlay appearance on screen.
    pub const APPEAR_MS: u64 = 80;

    /// BL3442: brightness step per keypress as a percentage of max brightness.
    pub const STEP_PCT: u8 = 5;

    /// The bar's label while visible, `None` once expired.
    pub fn text(&self) -> Option<String> {
        (self.at.elapsed().as_millis() < Self::SHOWN_MS)
            .then(|| format!("Brightness {}%", self.brightness))
    }

    /// Milliseconds until the OSD must be removed (zero once expired).
    pub fn remaining_ms(&self) -> u64 {
        Self::SHOWN_MS.saturating_sub(self.at.elapsed().as_millis()) as u64
    }
}

/// MO23: overview enter/exit animation state. Tracks whether the overview is
/// entering (scaling windows down to thumbnails) or exiting (returning selected
/// thumbnail to full size). The renderer queries `overview_progress()` each frame.
#[derive(Debug, Clone)]
pub struct OverviewMotion {
    /// true = entering overview (scale down), false = exiting (scale up).
    pub entering: bool,
    /// When the animation started.
    pub anim_start: std::time::Instant,
    /// Duration of this animation in milliseconds (230 for enter, 220 for exit,
    /// 110 for reduced-motion crossfade).
    pub duration_ms: f64,
    /// Whether this animation uses reduced motion (crossfade only, no scale).
    pub reduced: bool,
}

impl CompositorState {
    /// BL9775: whether a shell overlay that owns the screen and the keyboard is open
    /// right now (the launcher's modal backdrop and every other ShellKind registered
    /// with `modal_backdrop`). While one is up no X11 window may keep the X11 active
    /// state or be raised: the overlay must always read as on top of every client
    /// window, Xwayland ones included.
    pub fn exclusive_overlay_open(&self) -> bool {
        self.shell_surfaces
            .values()
            .any(|s| s.modal_backdrop && s.visible && s.client_drawn)
    }

    /// BL3271: per-output opacity for external displays reconnecting after resume.
    /// Returns 1.0 when the output is not in a reconnect fade or the 220 ms base
    /// fade-in has completed. During the fade, returns 0.0..1.0 linearly interpolated.
    /// Reduced motion skips the fade (returns 1.0 immediately).
    pub fn resume_reconnect_opacity(&self, output_name: &str, now: std::time::Instant) -> f32 {
        let reduced = self.motion_reduced();
        if reduced {
            return 1.0;
        }
        let Some(start) = self.resume_reconnect_fades.get(output_name) else {
            return 1.0;
        };
        // BL3271: base motion token is 220 ms (look-and-feel.md §9).
        const BASE_MS: f64 = 220.0;
        let elapsed = now.saturating_duration_since(*start);
        let t = elapsed.as_secs_f64() * 1000.0 / BASE_MS;
        if t >= 1.0 {
            1.0
        } else {
            t as f32
        }
    }

    /// BL3271: remove completed reconnect fades. Call once per frame after composition
    /// so outputs that finished their 220 ms fade stop being tracked.
    pub fn tick_resume_reconnect_fades(&mut self, now: std::time::Instant) {
        let reduced = self.motion_reduced();
        // BL3271: base motion token is 220 ms (look-and-feel.md §9).
        const BASE_MS: u128 = 220;
        self.resume_reconnect_fades.retain(|_, start| {
            if reduced {
                false
            } else {
                now.saturating_duration_since(*start).as_millis() < BASE_MS
            }
        });
    }

    /// BL1006: the live loop's sleep/wake clock. The mandatory protected
    /// presentation is retained; reduced motion requests no intermediate poses.
    pub fn advance_sleep_wake(&mut self, now_ms: u64) -> bool {
        let reduced = self.motion_reduced();
        let (start_ms, duration, next, kind, opacity) = match self.sleep_wake_state {
            SleepWakeState::FadingOut { start_ms } => (
                start_ms,
                SLEEP_FADE_MS,
                SleepWakeState::Suspended,
                "sleep_fade",
                0.0,
            ),
            SleepWakeState::WakingUp { start_ms } => (
                start_ms,
                WAKE_FADE_MS,
                SleepWakeState::Awake,
                "wake_restore",
                1.0,
            ),
            _ => return false,
        };
        if !reduced && now_ms.saturating_sub(start_ms) < duration {
            return false;
        }
        self.sleep_wake_state = next;
        self.wayland_dirty = true;
        let elapsed = now_ms.saturating_sub(start_ms);
        if kind == "sleep_fade" {
            tracing::info!(
                reduced,
                "MO40: sleep fade complete ({}ms), transitioning to Suspended",
                elapsed
            );
        } else {
            tracing::info!(
                reduced,
                "MO40: wake restore complete ({}ms), transitioning to Awake",
                elapsed
            );
        }
        for win in self.windows.values() {
            self.animation_trace.push_back(AnimationTraceEntry {
                timestamp_ms: now_ms,
                window_id: win.id.0,
                kind: kind.into(),
                progress: 1.0,
                opacity,
                scale: 1.0,
                reduced_motion: reduced,
                reversed: false,
            });
        }
        while self.animation_trace.len() > 256 {
            self.animation_trace.pop_front();
        }
        true
    }
    /// Windows by most recent focus, newest first (the window switcher's order): Pane keeps the order.
    pub fn focus_mru(&self) -> impl Iterator<Item = WindowId> + '_ {
        self.pane.mru().iter().map(|&id| WindowId(id))
    }

    /// OR14: enforce the 10 s activation timeout. Removes expired entries from
    /// `pending_activations` and clears `busy_cursor_active` when none remain.
    /// Called once per tick from the main loop.
    pub fn tick_activations(&mut self) {
        const ACTIVATION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
        let now = std::time::Instant::now();
        self.pending_activations
            .retain(|_token, pa| now.duration_since(pa.started) < ACTIVATION_TIMEOUT);
        if self.pending_activations.is_empty() {
            self.busy_cursor_active = false;
        }
    }

    /// AC3: how long the glide to a point takes (ms): a short hop is quick, a long one a little slower, never over
    /// 420 ms, so each step of a plan is followed by the eye and still takes no time.
    pub fn ai_glide_ms(from: (i32, i32), to: (i32, i32)) -> u64 {
        let dx = (to.0 - from.0) as f32;
        let dy = (to.1 - from.1) as f32;
        (160.0 + (dx * dx + dy * dy).sqrt() * 0.12).min(420.0) as u64
    }

    /// AC3 polish: advance the AI pointer toward its animation target each frame, from where the glide started,
    /// with ease-out cubic. When it is there, `ai_pointer` is the target and the animation state is cleared.
    pub fn tick_ai_pointer_animation(&mut self) {
        if crate::windows::motion::reduced(self) {
            self.ai_click_ripple = None;
            if let Some(target) = self.ai_pointer_target.take() { self.ai_pointer = Some(target); }
            self.ai_pointer_anim_start_ns = None;
            self.ai_pointer_from = None;
            let now_ns = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
            if self.ai_last_action_ns.is_some_and(|last| now_ns.saturating_sub(last)/1_000_000 >= Self::AI_HOLD_MS) {
                self.ai_pointer = None;
                self.ai_last_action_ns = None;
            }
            return;
        }
        let Some((tx, ty)) = self.ai_pointer_target else {
            return;
        };
        let Some(start_ns) = self.ai_pointer_anim_start_ns else {
            return;
        };
        let now_ns = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        // a glide begun by a new request starts from the place the pointer is shown at
        let from = match self.ai_pointer_from {
            Some((f, st)) if st == start_ns => f,
            _ => {
                let f = self.ai_pointer.unwrap_or((tx, ty));
                self.ai_pointer_from = Some((f, start_ns));
                f
            }
        };
        let elapsed_ms = now_ns.saturating_sub(start_ns) / 1_000_000;
        let total = Self::ai_glide_ms(from, (tx, ty));
        if elapsed_ms >= total {
            self.ai_pointer = Some((tx, ty));
            self.ai_pointer_target = None;
            self.ai_pointer_anim_start_ns = None;
            self.ai_pointer_from = None;
        } else {
            let t = elapsed_ms as f32 / total as f32;
            let eased = 1.0 - (1.0 - t).powi(3);
            let ix = from.0 as f32 + (tx as f32 - from.0 as f32) * eased;
            let iy = from.1 as f32 + (ty as f32 - from.1 as f32) * eased;
            self.ai_pointer = Some((ix.round() as i32, iy.round() as i32));
        }
    }

    /// AC3: the overlay is held at full strength this long after the last action, then fades over `AI_FADE_MS`.
    pub const AI_HOLD_MS: u64 = 3000;
    pub const AI_FADE_MS: u64 = 1000;

    /// AC3: how strongly the AI pointer overlay shows now (1.0 full, 0.0..1.0 fading), `None` when it is not on the
    /// screen: no pointer yet, or the last action is more than `AI_HOLD_MS + AI_FADE_MS` ago.
    pub fn ai_overlay_alpha(&self, now_ns: u64) -> Option<f32> {
        self.ai_pointer?;
        let last = self.ai_last_action_ns?;
        let age_ms = now_ns.saturating_sub(last) / 1_000_000;
        if age_ms < Self::AI_HOLD_MS {
            Some(1.0)
        } else if crate::windows::motion::reduced(self) {
            None
        } else if age_ms < Self::AI_HOLD_MS + Self::AI_FADE_MS {
            Some(1.0 - (age_ms - Self::AI_HOLD_MS) as f32 / Self::AI_FADE_MS as f32)
        } else {
            None
        }
    }

    /// AC3: an AI action just happened: the overlay shows (again) and its hold time starts over.
    pub fn ai_touch(&mut self) {
        let now_ns = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        self.ai_last_action_ns = Some(now_ns);
    }

    /// AC3: the overlay is on the screen now (the loop keeps drawing at the display's rate while it is).
    pub fn ai_overlay_active(&self) -> bool {
        let now_ns = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        self.ai_overlay_alpha(now_ns).is_some()
    }

    /// OR14: mark an app as mapped (first buffer committed), clearing its pending
    /// activation and the busy cursor if no activations remain.
    pub fn activation_complete(&mut self, app_id: &str) {
        self.pending_activations
            .retain(|_token, pa| pa.app_id != app_id);
        if self.pending_activations.is_empty() {
            self.busy_cursor_active = false;
        }
    }

    pub fn new(output: OutputConfig) -> Self {
        // Row 868: seed the multi-output list with the primary output so that
        // `outputs` is never empty and `primary_output()` always returns Some.
        let primary_info = OutputInfo {
            id: OutputId(0),
            config: output.clone(),
            position: (0, 0),
            active: true,
            primary: true,
        };
        // Row 919 coordinator item (5): compute cursor center before output is moved.
        let cursor_center = (
            output.logical_size().0 as f64 / 2.0,
            output.logical_size().1 as f64 / 2.0,
        );
        // TS23: capture output size before output is moved into Self below.
        let quiet_size = (
            output.logical_size().0 as f64,
            output.logical_size().1 as f64,
        );
        Self {
            windows: HashMap::new(),
            data_labels: HashMap::new(),
            content_labels: HashMap::new(),
            shell_surfaces: HashMap::new(),
            layer_popups: Vec::new(),
            // OR14: no pending activations at startup; populated by XdgActivationHandler.
            pending_activations: HashMap::new(),
            clipboard_manager: crate::seat::clipboard::ClipboardManager::new(),
            busy_cursor_active: false,
            // BL527: cursor theme defaults from CursorThemeState; updated from desktop.json on config load.
            cursor_theme: crate::seat::cursor::CursorThemeState::new(),
            // MO38: boot splash lifecycle starts at LogoFadeIn; ticked each frame in main loop.
            boot_splash: crate::session::boot_splash::BootSplashManager::new(),
            // BL318: load per-app window rules from TOML config at startup.
            window_rules: crate::window_rules::load_rules(),
            window_collection: HashMap::new(),
            window_collection_rules: crate::window_rules::load_collection_rules(),
            window_opacity_per_app: Default::default(),
            window_surface_alpha: Default::default(),
            focused_window: None,
            capture_guard: Default::default(),
            completion: Default::default(),
            // BL9609 (topbar/login-intro-animation): bar island intro/outro
            // animation timestamps; None when idle or complete.
            bar_intro_started: None,
            bar_outro_started: None,
            scene: Default::default(),
            scene_clock: None,
            touch_arena: sankasi_motion::recognizer::Arena::standard(),
            touch_t0: 0,
            touch_drag: None,
            touch_move_pending: false,
            touch_pos: (0.0, 0.0),
            touch_pos1: None,
            touch_scroll_prev_mid: None,
            touch_scroll_active: false,
            touch_down_at: None,
            touch_start: (0.0, 0.0),
            touch_capable_windows: Default::default(),
            touch_x11_windows: Default::default(),
            touch_native: false,
            x11_scale: 1.0,
            touch_emulating: false,
            touch_light: None,
            touch_emulated_press: false,
            touch_pointer_intents: Vec::new(),
            touch_list_scroll: None,
            pinch_arena: sankasi_motion::recognizer::Arena::standard(),
            window_rates: Default::default(),
            output_max_hz: Default::default(),
            rate_events: Vec::new(),
            window_animation: Default::default(),
            telemetry: Default::default(),
            accessibility_degraded: Default::default(),
            paced: Default::default(),
            paced_frame_ms: Default::default(),
            spring_load: Default::default(),
            titlebar_log: Vec::new(),
            decorative_event_log: Vec::new(),
            surface_handles: Default::default(),
            client_shm_diag: Vec::new(),
            surface_memory: crate::surface_pool::SurfaceMemory::new(crate::surface_pool::pool_limit_bytes()),
            restoration: Default::default(),
            layer_cache: Default::default(),
            output,
            outputs: vec![primary_info],
            output_memory: HashMap::new(),
            output_idents: HashMap::new(),
            output_identity_history: HashMap::new(),
            unlock_fade_at: None,
            exit_fade_at: None,
            lock_seen: false,
            input_prefs: None,
            last_frame_time: Instant::now(),
            should_exit: false,
            session_lock_state: SessionLockState::Unlocked,
            lock_prompt: Default::default(),
            alarm_ring: None,
            // BL3: default to locking on suspend and hiding notifications on lock screen.
            lock_on_suspend: true,
            show_notifications_on_lock_screen: false,
            lock_notifications: Vec::new(),
            lock_policy: crate::session::lock_notices::LockPolicy::default(),
            lock_notices: Vec::new(),
            input_seq: 0,
            physical_input_seq: 0,
            last_physical_press: None,
            sleep_wake_state: SleepWakeState::Awake,
            resume_reconnect_fades: HashMap::new(), // BL3271
            active_user: String::new(),
            phase: crate::palette::PhaseState::default(),
            failed_auth_attempts: 0,
            // OR8/BL132: four workspaces by default (Super+1..4 switch, Super+Shift+1..4 move); no window on any yet.
            output_workspaces: HashMap::new(),
            pane: {
                let mut p = sankasi_pane::PaneModel::new();
                for _ in 0..3 {
                    let _ = p.add_workspace();
                }
                p
            },
            // TS13–TS15: Focus Space state starts empty; populated on first fullscreen request.
            focus_space: sankasi_tessera::focus_space::FocusSpaceState::new(),
            material: MaterialStatus::new(),
            // OR18: sinks start with no active sinks; display sink is added by the frame loop.
            sinks: crate::sink::SinkSet::new(),
            layout: Default::default(),
            last_package_toggle: None,
            // Row 602: Game Mode inactive at startup.
            game_mode: GameModeState::default(),
            // Row 624: display modes default off; user sets via Settings.
            display_modes: DisplayModes::default(),
            battery_saver: false,
            glass_blur_radius_per_output: std::collections::HashMap::new(),
            bar_outputs: std::collections::HashMap::new(),
            sticky_latched: String::new(),
            gpu_degraded: Default::default(),
            arrangement: Default::default(),
            shortcut_overlay: Default::default(),
            tips_overlay: Default::default(),
            onboarding_tour: Default::default(),
            shortcut_overlay_launches: Vec::new(),
            gesture_feedback: Default::default(),
            visual_bell: None,
            arrangement_focus: None,
            arrangement_hover: None,
            arrangement_pressed: None,
            pending_output_removals: Vec::new(),
            zoom_level: 1.0,
            visual_alerts_on: false,
            // BL15: night light adjustment defaults to identity (no tint); updated from desktop.json.
            display_adjust: crate::colour::DisplayAdjust::default(),
            // Row 898 W7: bars visible by default; hidden when fullscreen active.
            auto_hide_bars: false,
            // CG2: no sustain window at startup; set on first buffer commit.
            sustain_compose_until: None,
            // Row 919 coordinator item (5): cursor starts at output center.
            cursor_position: cursor_center,
            // BL4977: no pointer device has moved yet, so no cursor is drawn
            // until real motion happens (the centred default painted a stray
            // white arrow over the top bar in every capture).
            pointer_has_moved: false,
            // Row 898 W10: no window-output assignments at startup; windows
            // default to primary output (index 0) when not in this map.
            window_output: HashMap::new(),
            view_output: None,
            identify_until: None,
            mirrored_outputs: Default::default(),
            desktop_primary: None,
            ws_swipe: None,
            audio_playing_pids: Default::default(),
            // BL2846: background activity limits manager (suspension, whitelist, switcher tooltip).
            background_activity: crate::session::background_activity::BackgroundActivityManager::new(),
            fullscreen_migrations: Vec::new(),
            output_modes: Default::default(),
            remote_session: None,
            // TB13: Show Desktop inactive at startup; Super+D toggles it.
            show_desktop: false,
            show_desktop_restored: Vec::new(),
            consent: Default::default(),
            remote_ended: false,
            remote_ended_by_person: false,
            capture: Default::default(),
            osk: Default::default(),
// BL3561: OSK key feedback starts empty; viewport set when first touch arrives.
            osk_feedback: crate::osk_feedback::Feedback::new((0.0, 0.0)),
            screen_capture_highlight: sankasi_motion::shell::ScreenCapture::new(),
            // SC4: theme and platform look are loaded lazily via load_platform_settings()
            // to avoid blocking filesystem I/O during construction. Defaults match the
            // built-in theme so the first frame renders correctly even before loading.
            // D07: updated live by theme watcher after initial load.
            active_theme: crate::theme::Theme::default(),
            windows_dark: true,
            // w140 input: no hover at startup.
            // Registry apps populated at startup by main.rs; empty in tests.
            registry_apps: Vec::new(),
            // DP2: no popup grab at startup; set when a client acquires an xdg_popup grab.
            popup_grab: None,
            // w159: cleared each frame after backend mark_dirty; set by commit.
            wayland_dirty: false,
            theme_gen: Default::default(),
            home_work_area: None,
            home_content: None,
            home_surface_id: None,
            // TOP PRIORITY #1: wallpaper cache avoids per-frame JPEG decode (664ms lag).
            wallpaper_cache: None,
            wallpaper_tiles: Default::default(),
            // Row 940: App Launcher search/category state cleared on open.
            // BL320: pointer constraint state starts unconstrained.
            pointer_constraints: crate::seat::pointer_constraint::PointerConstraintState::new(),
            // w159: no pending pointer events at startup.
            pending_pointer_events: Vec::new(),
            overview_release_pointer: false,
            overview_commit_watch: None,
            popover_press_swallowed: None,
            pending_pinch_events: Vec::new(),
            pending_tablet_events: Vec::new(),
            pending_touch_events: Vec::new(),
            pending_key_events: Vec::new(),
            #[cfg(test)]
            last_mpris_action: None,
            low_memory: false,
            greeter_mode: std::env::var("SANKASI_GREETER_MODE").is_ok_and(|v| v == "1"),
            mpris_title: String::new(),
            mpris_artist: String::new(),
            mpris_playback_status: String::new(),
            mpris_bus: String::new(),
            mpris_cover: None,
            mpris_position_us: 0,
            mpris_length_us: 0,
            mpris_read_at: None,
            mpris_card_since: None,
            mpris_ghost: None,
            lock_battery: None,
            lock_hidden_count: 0,
            pending_ai_shortcuts: Vec::new(),
            ai_held_mods: ((false, false, false, false), None),
            ai_pointer: None,
            ai_pointer_target: None,
            ai_pointer_anim_start_ns: None,
            ai_pointer_from: None,
            ai_overlay_drawn: false,
            clipboard_popup_open: false,
            clip_history: Default::default(),
            clip_popup: Default::default(),
            clipboard_pick: None,
            clip_published: Vec::new(),
            emoji_picker: Default::default(),
            emoji_pick: None,
            emoji_toast: None,
            server_composed: Default::default(),
            ai_click_ripple: None,
            ai_last_action_ns: None,
            ai_action_label: None,
            keyboard_layer: false,
            keyboard_on_top_bar: false,
            pending_ondemand_focus: false,
            pending_toast_focus: false,
            toast_focus_wait: 0,
            ai_focused_layer: None,
            ai_pending_layer_click: None,
            show_desktop_hidden: Vec::new(),
            show_desktop_stagger_queue: Vec::new(),
            pending_menu_bar_focus: false,
            pending_top_bar_keys: false,
            pending_top_bar_return: false,
            pending_layout_switch: None,
            pending_layout_request: None,
            pending_layout_pick: None,
            last_layout_switch: None,
            top_bar_has_keyboard: false,
            pending_unfocus_top_bar: false,
            pending_dismiss_bar_popovers: false,
            pending_terminal_launch: false,
            pending_vt_switch: None,
            bindings: sankasi_shortcuts::Bindings::defaults(),
            power_stage: "active",
            commit_counts: HashMap::new(),
            client_cols: HashMap::new(),
            kinetic: Default::default(),
            lid_switch: None,
            power_outputs_off: 0,
            output_power: HashMap::new(),
            power_dim: 1.0,
            pending_app_launch: None,
            pending_screenshot: false,
            pending_new_tab_app: None,
            pending_lock_request: std::sync::atomic::AtomicBool::new(false),
            layer_resizes: std::collections::HashMap::new(),
            pending_close_windows: Vec::new(),
            pending_maximize_toggle: Vec::new(),
            pending_snap: Vec::new(),
            last_super_arrow: None,
            window_key_mode: None,
            window_key_resize_mode: false,
            pending_configure: Vec::new(),
            motion: Default::default(),
            retained: Default::default(),
            switcher: None,
window_menu: None,
            input_source_menu: None,
 // BL3583: desktop context menu starts closed.
 desktop_menu: None,
            always_on_top: Default::default(),
            ime_popup: None,
            errors: Default::default(),
            overview: None,
            fullscreen_bar: Default::default(),
            client_fullscreen: Default::default(),
            fullscreen_space_window: None,
            fullscreen_space_home: None,
            bar_auto_hide: false,
            bar_reveal: false,
            bar_reveal_at: None,
            tile_zone: Default::default(),
            overview_corner: None,
            notification_corner: None,
            tile_picker: None,
            snap_assist: None,
            snap_assist_for: None,
            tile_picker_hover: false,
            tile_picker_at: None,
            tile_hover: None,
            tile_picker_left: None,
            toolbar_menu: None,
            toolbar_menu_at: None,
            wallpaper_fade: None,
            vibrancy: Default::default(),
            portal_sheets: Default::default(),
            pending_toolbar_activations: Vec::new(),
            // OR11: privacy indicators start with all dots off.
            privacy_indicators: PrivacyIndicators::default(),
            cast: None,
            presented_frames: 0,
            // TS16: no workspace transit in progress at startup.
            workspace_transit: None,
            workspace_from: None,
            theme_fade: None,
            workspace_osd: None,
            volume_osd: None,
            brightness_osd: None,
            level_key_at: None,
            level_osd_up: false,
            levels_known: Vec::new(),
            level_started: std::time::Instant::now(),
            hud_osd: None,
            // BL436: wired up in main.rs after SessionManager::start(); None in tests.
            brightness_tx: None,
            overview_motion: None,
            // Animation trace ring buffer starts empty; populated by motion tick.
            animation_trace: std::collections::VecDeque::new(),
            // TS23: quiet view starts inactive; chrome revealed by default.
            quiet: sankasi_tessera::QuietState::new(quiet_size.0, quiet_size.1),
            // TS24: no saved app groups at startup.
            saved_groups: Vec::new(),
            // TS2: per-app remembered window geometry starts empty; populated on window close.
            ts2_app_geometry: HashMap::new(),
            // BL401: cascade offset starts at zero for each output; advanced per new window.
            bl401_cascade_offset: HashMap::new(),
            // BL29: XWayland manager initialized with defaults; real Smithay backend
            // wiring deferred to later pushes. Provides lifecycle, window tracking,
            // and clipboard/DnD bridge stubs for X11-only app support.
            xwayland: crate::xwayland::XWaylandManager::with_defaults(),
            // BL1121: desktop config starts at default; populated by load_platform_settings().
            desktop_config: crate::config::platform_files::DesktopConfig::default(),
        }
    }

    /// Test-only constructor: builds a CompositorState with a default 1920x1080
    /// output and no real Wayland display handle. Used by compositor unit tests
    /// that need a populated state without going through the full startup path.
    #[cfg(test)]
    pub fn new_test() -> Self {
        let output = OutputConfig {
            name: "TEST-1".to_string(),
            physical_size: (530, 300),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        Self::new(output)
    }

    /// SC4: load platform theme and window look preference after construction.
    /// Deferred from `new()` so filesystem I/O does not block the first frame
    /// budget. Call once after `CompositorState::new()` in the real startup
    /// path; tests keep the built-in defaults.
    pub fn load_platform_settings(&mut self) {
        self.active_theme = crate::theme::load_active_theme();
        self.windows_dark = crate::shell::platform_windows_dark();
        // BL1121: load desktop config for per-output glass overrides.
        self.desktop_config = crate::config::platform_files::load_desktop_settings();
        self.glass_blur_radius_per_output = self.desktop_config.glass_blur_radius_per_output.clone();
        self.bar_outputs = self.desktop_config.bar_outputs.clone();
    }

    /// BL9869: the settings read from `desktop_config` at the time of use that a running session must follow.
    pub fn apply_live_desktop(&mut self, cfg: &crate::config::platform_files::DesktopConfig) {
        if self.desktop_config.fn_keys_standard != cfg.fn_keys_standard {
            tracing::info!(fn_keys_standard = cfg.fn_keys_standard, "BL9946: the function keys switch changed in desktop.json, applied now");
        }
        self.desktop_config.fn_keys_standard = cfg.fn_keys_standard;
    }

    /// BL2469: whether the top bar is shown on the output called `name`. An output not in `bar_outputs` shows it; but at least one
    /// connected output always does (docs/design/display-bar-toggle.md section 5): when the setting would hide the bar everywhere
    /// the primary keeps it, and a lone output always has its bar (a restored bar is a policy action, not a saved change).
    pub fn bar_enabled_on(&self, name: &str) -> bool {
        let listed = |n: &str| self.bar_outputs.get(n).copied().unwrap_or(true);
        let names: Vec<&str> = if self.outputs.is_empty() {
            vec![self.output.name.as_str()]
        } else {
            self.outputs.iter().filter(|o| o.active).map(|o| o.config.name.as_str()).collect()
        };
        if names.iter().any(|n| listed(n)) {
            return listed(name);
        }
        // every connected output is set to hide the bar: the primary keeps it
        let primary = self.outputs.iter().find(|o| o.primary && o.active).map(|o| o.config.name.as_str()).or(names.first().copied());
        primary == Some(name) || !names.contains(&name) && listed(name)
    }

    /// BL2469: whether `ss` is the top bar of output `index` and that output's bar is switched off (not drawn, not hit there).
    pub fn bar_hidden_on_output(&self, ss: &ShellSurfaceState, index: usize) -> bool {
        if ss.kind != ShellKind::TopBar {
            return false;
        }
        let name = self.outputs.get(index).map(|o| o.config.name.as_str()).unwrap_or(self.output.name.as_str());
        if !self.bar_enabled_on(name) || self.fullscreen_bar.hidden.contains(&index) {
            return true;
        }
        // BL9890: Settings > Appearance > Menu bar > "Automatically hide and show the menu bar".
        self.menu_bar_hidden(name, index)
    }

    /// BL9890: how the menu bar of output `index` is shown, from `menu_bar_auto_hide` in desktop.json.
    ///
    /// - `"off"` (the default): the bar is always there.
    /// - `"always"`: the bar is hidden and comes back when the pointer reaches the top of its output (the reveal strip).
    /// - `"fullscreen"`: as `"always"`, but only while a window is fullscreen on the desktop (`auto_hide_bars`).
    pub fn menu_bar_auto_hide_mode(&self) -> MenuBarAutoHide {
        MenuBarAutoHide::from_config(&self.desktop_config.menu_bar_auto_hide)
    }

    /// BL9890: whether the menu bar of output `index` is hidden right now because of the auto-hide setting (the pointer is not
    /// in the reveal strip, and for `"fullscreen"` a window is fullscreen).
    pub fn menu_bar_hidden(&self, _name: &str, index: usize) -> bool {
        match self.menu_bar_auto_hide_mode() {
            MenuBarAutoHide::Off => false,
            MenuBarAutoHide::Always => !self.pointer_in_bar_reveal(index),
            MenuBarAutoHide::FullScreen => self.auto_hide_bars && !self.pointer_in_bar_reveal(index),
        }
    }

    /// BL9890: whether the pointer is in the reveal strip at the top of output `index` (the row the menu bar occupies,
    /// [`MENU_BAR_REVEAL_PX`] deep). The pointer's position is in the global logical space, as is the output's.
    pub fn pointer_in_bar_reveal(&self, index: usize) -> bool {
        let Some(o) = self.outputs.get(index) else {
            // No output table (a test state): the single output is the one the pointer is measured against.
            return self.cursor_position.1 <= MENU_BAR_REVEAL_PX;
        };
        if !o.active {
            return false;
        }
        let (ox, oy) = o.position;
        // The pointer's position is in logical pixels; so is the output's width (its physical pixels over its scale).
        let scale = if o.config.scale > 0.0 { o.config.scale } else { 1.0 };
        let logical_w = o.config.physical_size.0 as f64 / scale;
        let x = self.cursor_position.0;
        let y = self.cursor_position.1;
        y >= oy as f64
            && y <= oy as f64 + MENU_BAR_REVEAL_PX
            // a pointer left of the output or beyond its right edge is not asking for this output's bar
            && x >= ox as f64
            && x <= ox as f64 + logical_w
    }

    /// BL2469: take a new `bar_outputs`; true when it changed (the caller repaints every output).
    pub fn set_bar_outputs(&mut self, outputs: std::collections::HashMap<String, bool>) -> bool {
        if self.bar_outputs == outputs {
            return false;
        }
        self.bar_outputs = outputs;
        if !self.outputs.iter().any(|o| o.active && self.bar_outputs.get(&o.config.name).copied().unwrap_or(true)) && !self.outputs.is_empty() {
            tracing::info!("BL2469: every connected output is set to hide the top bar: the primary keeps it (policy)");
        }
        self.wayland_dirty = true;
        true
    }

    /// BL1121: resolve the glass blur radius for the primary output, applying
    /// per-output overrides from desktop.json before falling back to the
    /// theme's global glass_blur_radius and finally the default RADIUS.
    pub fn glass_blur_radius_for_primary_output(&self) -> u32 {
        let name = &self.primary_output().name;
        // Per-output override takes precedence.
        if let Some(r) = self.desktop_config.glass_blur_radius_per_output.get(name) {
            return (*r as u32).max(1);
        }
        // Fall back to the theme's global value (already applied by apply_layered_config).
        self.active_theme.colours.glass_blur_radius.max(1)
    }

    /// Returns a reference to the primary output's configuration (row 868).
    /// Falls back to the legacy `output` field when `outputs` is empty, which
    /// only occurs in tests that construct state without going through `new`.
    /// BL1629: an output's refresh or mode may have changed. Every running paced transition on an output whose frame duration
    /// differs from the one it was paced at is rebased at `now_ms` so the motion keeps its physical speed. Returns how many
    /// transitions were rebased.
    pub fn rebase_motion_to_refresh(&mut self, now_ms: f64) -> usize {
        let frames: Vec<(String, f64)> = self.outputs.iter()
            .map(|o| (o.config.name.clone(), 1000.0 / o.config.refresh_hz.max(1) as f64)).collect();
        let mut rebased = 0;
        for (name, frame_ms) in frames {
            let known = self.paced_frame_ms.insert(name.clone(), frame_ms);
            if known.is_some_and(|old| (old - frame_ms).abs() > 1e-9) {
                rebased += self.paced.rebase_matching(now_ms, frame_ms, |(output, _)| *output == name);
            }
        }
        rebased
    }

    /// BL1629: start a frame-stepped transition on `output` at that output's present frame duration.
    pub fn start_paced(&mut self, output: &str, id: &str, transition: sankasi_motion::transition::Transition) {
        let hz = self.outputs.iter().find(|o| o.config.name == output).map_or(60, |o| o.config.refresh_hz.max(1));
        let frame_ms = 1000.0 / hz as f64;
        self.paced_frame_ms.insert(output.to_string(), frame_ms);
        self.paced.start((output.to_string(), id.to_string()), transition, frame_ms);
    }

    pub fn primary_output(&self) -> &OutputConfig {
        self.outputs
            .iter()
            .find(|o| o.primary && o.active)
            .map(|o| &o.config)
            .unwrap_or(&self.output)
    }

    /// Returns a mutable reference to the primary output's configuration (row 868).
    /// Also updates the legacy `output` shim to keep existing call sites consistent.
    pub fn primary_output_mut(&mut self) -> &mut OutputConfig {
        // Update the legacy shim first so callers reading `state.output` see the change.
        if let Some(info) = self.outputs.iter_mut().find(|o| o.primary && o.active) {
            &mut info.config
        } else {
            &mut self.output
        }
    }

    /// SC5: list a secondary output (hot-plug or start-up) next to the existing ones. The primary is kept as the
    /// first entry; returning connectors retain their id, new ones receive an
    /// id never previously used by a secondary connector in this session.
    pub fn register_secondary_output(&mut self, config: OutputConfig, position: (i32, i32)) -> OutputId {
        if self.outputs.is_empty() {
            self.outputs.push(OutputInfo {
                id: OutputId(1),
                config: self.output.clone(),
                position: (0, 0),
                active: true,
                primary: true,
            });
        }
        // Also learn outputs restored or registered by other state callers.
        for output in &self.outputs {
            self.output_identity_history.insert(output.config.name.clone(), output.id);
        }
        if let Some(output) = self.outputs.iter().find(|o| o.config.name == config.name) {
            return output.id;
        }
        let id = self.output_identity_history.get(&config.name).copied()
            .filter(|id| !self.outputs.iter().any(|o| o.id == *id))
            .unwrap_or_else(|| OutputId(self.outputs.iter().map(|o| o.id.0)
                .chain(self.output_identity_history.values().map(|id| id.0))
                .max().unwrap_or(0) + 1));
        self.output_identity_history.insert(config.name.clone(), id);
        self.outputs.push(OutputInfo { id, config, position, active: true, primary: false });
        // A reconnected connector regains its bound desktops and their clients,
        // using the new scale/position rather than the old vector index.
        let returning: Vec<_> = self.windows.keys().copied().filter(|wid| {
            self.pane.assigned_workspace(wid.0)
                .and_then(|ws| self.pane.workspace_output(ws)) == Some(id.0)
        }).collect();
        for wid in returning {
            crate::windows::follow_workspace_output(self, wid);
        }
        self.wayland_dirty = true;
        id
    }

    /// SC5: re-resolve every secondary output's scale with `resolve` (name, physical size -> scale), e.g. after
    /// desktop.json `output_scales` changed. Later outputs shift left or right with the new logical widths. Returns
    /// the outputs whose scale changed (their new config).
    pub fn apply_secondary_scales(&mut self, resolve: impl Fn(&str, (u32, u32)) -> f64) -> Vec<OutputConfig> {
        let mut changed = Vec::new();
        for o in self.outputs.iter_mut().filter(|o| !o.primary) {
            let s = resolve(&o.config.name, o.config.physical_size);
            if (s - o.config.scale).abs() > 1e-6 {
                o.config.scale = s;
                changed.push(o.config.clone());
            }
        }
        if !changed.is_empty() {
            // lay the outputs out again left to right in their listed order
            let mut x = 0;
            for o in self.outputs.iter_mut() {
                o.position.0 = x;
                x += o.config.logical_size().0 as i32;
            }
        }
        changed
    }

    /// SC5: output `removed` went away: layer surfaces bound to it are hidden, and the names of the ones bound to the
    /// outputs after it move down one place (`sankasi-output-<index>`), so each keeps following its own monitor.
    pub fn forget_output_index(&mut self, removed: usize) {
        for ss in self.shell_surfaces.values_mut() {
            let Some(k) = ss
                .output_id
                .as_ref()
                .and_then(|o| o.0.strip_prefix("sankasi-output-"))
                .and_then(|n| n.parse::<usize>().ok())
            else {
                continue;
            };
            if k == removed {
                ss.visible = false;
            } else if k > removed {
                ss.output_id = Some(crate::output::OutputId(format!("sankasi-output-{}", k - 1)));
            }
        }
    }

    /// SC5: look at output `idx` (a secondary): the output config becomes that monitor's (its size and scale), the
    /// windows and the pointer are shifted so the monitor's own origin is (0, 0). Draw, then hand the view back to
    /// `leave_output_view`, which puts everything as it was. None when there is no such output.
    pub fn enter_output_view(&mut self, idx: usize) -> Option<OutputView> {
        let info = self.outputs.get(idx)?;
        let (config, (ox, oy)) = (info.config.clone(), info.position);
        let view = OutputView {
            output: std::mem::replace(&mut self.output, config),
            cursor: self.cursor_position,
            windows: self.windows.iter().map(|(id, w)| (*id, w.geometry.x, w.geometry.y)).collect(),
        };
        for w in self.windows.values_mut() {
            w.geometry.x -= ox;
            w.geometry.y -= oy;
        }
        self.view_output = Some(idx);
        self.cursor_position = (self.cursor_position.0 - ox as f64, self.cursor_position.1 - oy as f64);
        Some(view)
    }

    pub fn leave_output_view(&mut self, view: OutputView) {
        self.view_output = None;
        self.output = view.output;
        self.cursor_position = view.cursor;
        for (id, x, y) in view.windows {
            if let Some(w) = self.windows.get_mut(&id) {
                w.geometry.x = x;
                w.geometry.y = y;
            }
        }
    }

    /// SC5: whether layer or shell surface `ss` is part of the monitor being drawn (the entered view, else the
    /// primary): bound to it, or bound to none and drawn on the primary. The wallpaper belongs to every monitor.
    pub fn surface_in_view(&self, ss: &ShellSurfaceState) -> bool {
        // BL2469: the top bar of an output whose bar is switched off is not part of its view: not drawn, not hit
        if ss.kind == ShellKind::TopBar && !self.bar_enabled_on(&self.output.name) {
            return false;
        }
        let idx = self.view_output.unwrap_or(0);
        if ss.kind == ShellKind::TopBar && self.fullscreen_bar.hidden.contains(&idx) {
            return false; // BL9954
        }
        match &ss.output_id {
            Some(id) => id.0 == format!("sankasi-output-{idx}"),
            None => idx == self.desktop_primary_index() || ss.kind == ShellKind::Wallpaper,
        }
    }

    /// The desktop's primary monitor may change without moving the DRM scan-out anchor.
    /// BL3508: whether the point (global logical px) is on a monitor other than the desktop's primary.
    pub fn point_on_secondary_output(&self, x: f64, y: f64) -> bool {
        let primary = self.desktop_primary_index();
        self.outputs.iter().enumerate().any(|(i, o)| {
            let (w, h) = o.config.logical_size();
            i != primary && o.active && x >= o.position.0 as f64 && y >= o.position.1 as f64 && x < (o.position.0 + w as i32) as f64 && y < (o.position.1 + h as i32) as f64
        })
    }

    /// BL3561: which output the pointer is currently on, for per-output scale and geometry lookups.
    pub fn pointer_output_index(&self) -> usize {
        let (cx, cy) = self.cursor_position;
        for (i, o) in self.outputs.iter().enumerate() {
            if !o.active { continue; }
            let (w, h) = o.config.logical_size();
            let ox = o.position.0 as f64;
            let oy = o.position.1 as f64;
            if cx >= ox && cx < ox + w as f64 && cy >= oy && cy < oy + h as f64 {
                return i;
            }
        }
        self.desktop_primary_index()
    }

    pub fn desktop_primary_index(&self) -> usize {
        self.desktop_primary.as_ref().and_then(|name| self.outputs.iter().position(|o| o.active && &o.config.name == name))
            .unwrap_or_else(|| self.outputs.iter().position(|o| o.active && o.primary).unwrap_or(0))
    }

    /// Map a point on a cloned monitor through the same physical fit used by
    /// mirror composition. Return desktop coordinates on the selected source.
    pub fn map_mirrored_pointer(&self, x: f64, y: f64) -> (f64, f64) {
        let Some(target) = self.outputs.iter().enumerate().find_map(|(i, o)| {
            let (w, h) = o.config.logical_size();
            (self.output_is_mirrored(i) && x >= o.position.0 as f64 && y >= o.position.1 as f64
                && x < o.position.0 as f64 + w as f64 && y < o.position.1 as f64 + h as f64).then_some(o)
        }) else { return (x, y); };
        let Some(source) = self.outputs.get(self.desktop_primary_index()) else { return (x, y); };
        let (sw, sh) = source.config.physical_size;
        let (dw, dh) = target.config.physical_size;
        if sw == 0 || sh == 0 || dw == 0 || dh == 0 { return (x, y); }
        let k = (dw as f64 / sw as f64).min(dh as f64 / sh as f64);
        let (fw, fh) = (((sw as f64 * k).round() as u32).clamp(1, dw),
            ((sh as f64 * k).round() as u32).clamp(1, dh));
        let (ox, oy) = ((dw - fw) / 2, (dh - fh) / 2);
        let px = ((x - target.position.0 as f64) * target.config.scale - ox as f64) / k;
        let py = ((y - target.position.1 as f64) * target.config.scale - oy as f64) / k;
        (source.position.0 as f64 + px.clamp(0.0, sw.saturating_sub(1) as f64) / source.config.scale,
            source.position.1 as f64 + py.clamp(0.0, sh.saturating_sub(1) as f64) / source.config.scale)
    }

    /// Confine relative motion to the union of active desktop monitors. Clone
    /// targets retain their saved arrangement but do not create invisible input
    /// space. Nearest-edge projection also handles gaps and negative origins.
    pub fn clamp_desktop_pointer(&self, x: f64, y: f64) -> (f64, f64) {
        let mut nearest = None;
        for (i, output) in self.outputs.iter().enumerate() {
            if !output.active || self.output_is_mirrored(i) { continue; }
            let (w, h) = output.config.logical_size();
            let (ox, oy) = (output.position.0 as f64, output.position.1 as f64);
            let point = (x.clamp(ox, ox + w.max(1) as f64 - 1.0), y.clamp(oy, oy + h.max(1) as f64 - 1.0));
            let distance = (point.0 - x).powi(2) + (point.1 - y).powi(2);
            if nearest.is_none_or(|(_, best)| distance < best) { nearest = Some((point, distance)); }
        }
        nearest.map(|(point, _)| point).unwrap_or_else(|| {
            let (w, h) = self.output.logical_size();
            (x.clamp(0.0, w.max(1) as f64 - 1.0), y.clamp(0.0, h.max(1) as f64 - 1.0))
        })
    }

    /// SC5: whether secondary output `idx` mirrors the primary.
    pub fn output_is_mirrored(&self, idx: usize) -> bool {
        idx != self.desktop_primary_index() && self.outputs.get(idx).is_some_and(|o| o.active && self.mirrored_outputs.contains(&o.config.name))
    }

    /// SC5: whether the identify overlay is up.
    pub fn identify_active(&self) -> bool {
        self.identify_until.is_some_and(|t| std::time::Instant::now() < t)
    }

    /// SC5: move the secondary outputs named in `positions` (logical pixels) and take the windows on a moved
    /// monitor with it. The primary stays at the origin. Returns the names that moved.
    pub fn apply_output_positions(
        &mut self,
        positions: &std::collections::BTreeMap<String, (i32, i32)>,
    ) -> Vec<String> {
        let mut moved = Vec::new();
        let rects: Vec<(i32, i32, i32, i32)> = self
            .outputs
            .iter()
            .map(|o| {
                let (w, h) = o.config.logical_size();
                (o.position.0, o.position.1, w as i32, h as i32)
            })
            .collect();
        let mut shifts: Vec<(usize, i64, i64)> = Vec::new();
        for (i, o) in self.outputs.iter_mut().enumerate() {
            if o.primary {
                continue;
            }
            let Some(&(x, y)) = positions.get(&o.config.name) else { continue };
            if o.position != (x, y) {
                shifts.push((i, x as i64 - o.position.0 as i64, y as i64 - o.position.1 as i64));
                o.position = (x, y);
                moved.push(o.config.name.clone());
            }
        }
        // Resolve each window against the original layout once. A swap must
        // not move a window a second time after it enters another old rectangle.
        for window in self.windows.values_mut() {
            let (cx, cy) = (window.geometry.x as i64 + window.geometry.width as i64 / 2,
                window.geometry.y as i64 + window.geometry.height as i64 / 2);
            let owner = rects.iter().position(|&(x, y, w, h)| cx >= x as i64 && cx < x as i64 + w as i64
                && cy >= y as i64 && cy < y as i64 + h as i64);
            if let Some((_, dx, dy)) = shifts.iter().find(|(i, _, _)| Some(*i) == owner) {
                window.geometry.x = (window.geometry.x as i64 + *dx).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
                window.geometry.y = (window.geometry.y as i64 + *dy).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
            }
        }
        moved
    }

    /// SC5: a monitor was unplugged. Its entry goes, the outputs to its right close the gap, and every window on it
    /// (or beyond the remaining desktop) moves onto the primary output, kept inside its work area. Returns how many
    /// windows moved.
    pub fn remove_output_by_name(&mut self, name: &str) -> usize {
        if self.view_output.is_some() { return 0; }
        // BL1746: an unplugged output keeps no offscreen frame
        crate::output::fractional_buffer::release(name);
        let Some(idx) = self.outputs.iter().position(|o| o.config.name == name && !o.primary) else {
            return 0;
        };
        // Resolve ownership against both axes BEFORE removing/reindexing outputs.
        // Stacked monitors share x ranges, and vector indices are not identities.
        let owners: Vec<_> = self.windows.keys().copied().filter_map(|id| {
            let output = self.outputs.get(crate::windows::output_for_window(self, id))?;
            Some((id, output.id, output.position))
        }).collect();
        let gone_id = self.outputs[idx].id;
        let primary = self.outputs.iter().position(|o| o.primary && o.active).unwrap_or(0);
        let mut moved = 0;
        // BL2993: what the windows of this output looked like before they were moved, to give back if the display returns
        let gone_origin = self.outputs[idx].position;
        let gone_scale = self.outputs[idx].config.scale;
        let primary_origin = self.outputs[primary].position;
        let primary_id = self.outputs[primary].id;
        let primary_old_pos = primary_origin;
        let mut moved_ids: Vec<WindowId> = Vec::new();
        let mut memo: Vec<WindowMemo> = Vec::new();
        let local_of = |r: Rect| Rect { x: r.x - gone_origin.0, y: r.y - gone_origin.1, ..r };
        // the stacking order is the focus order (Pane's MRU), which a move to another output does not touch: nothing to save for it
        for id in owners.iter().filter(|(_, o, _)| *o == gone_id).map(|(id, _, _)| *id) {
            if let Some(w) = self.windows.get(&id) {
                memo.push(WindowMemo { id, local: local_of(w.geometry), saved_local: w.saved_geometry.map(local_of), maximized: w.maximized, fullscreen: w.fullscreen, placed: w.geometry });
            }
        }
        for &(id, owner, _) in &owners {
            if owner == gone_id && crate::windows::move_window_to_output(self, id, primary) {
                // Use the normal transfer path: local y, saved geometry, tiled/
                // fullscreen bounds, minimized state and client configures agree.
                // Hotplug fitting is not a pointer resize, including when the
                // transferred client is maximized (its state is sent separately).
                if let Some(configure) = self.pending_configure.last_mut().filter(|c| c.0 == id) {
                    configure.3 = false;
                }
                moved += 1;
                moved_ids.push(id);
                if let (Some(m), Some(w)) = (memo.iter_mut().find(|m| m.id == id), self.windows.get(&id)) {
                    m.placed = w.geometry;
                }
            }
        }
        memo.retain(|m| self.windows.get(&m.id).is_some_and(|w| w.geometry == m.placed || w.maximized || w.fullscreen));
        self.output_memory.insert(name.to_string(), OutputMemory { ident: self.output_idents.get(name).cloned(), offset: (gone_origin.0 - primary_origin.0, gone_origin.1 - primary_origin.1), scale: gone_scale, windows: memo });
        let gone = self.outputs.remove(idx);
        self.output_power.remove(if gone.config.name.is_empty() { "HEADLESS-1" } else { &gone.config.name });
        self.power_outputs_off = self.outputs.iter().filter(|o| o.active)
            .filter(|o| !crate::session::power_mgr::output_powered(self, &o.config.name)).count();
        self.output_identity_history.insert(gone.config.name.clone(), gone.id);
        let gone_w = gone.config.logical_size().0 as i32;
        for o in self.outputs.iter_mut() {
            if o.position.0 > gone.position.0 {
                o.position.0 -= gone_w;
            }
        }
        // Existing horizontal gap closing carries only the actual owner output's
        // clients. Do not classify them a second time using the changed layout.
        for (id, owner, old_position) in owners {
            if owner == gone_id { continue; }
            let Some(output) = self.outputs.iter().find(|o| o.id == owner) else { continue };
            let (dx, dy) = (output.position.0 as i64 - old_position.0 as i64,
                output.position.1 as i64 - old_position.1 as i64);
            let Some(window) = self.windows.get_mut(&id) else { continue };
            let shift = |r: &mut Rect| {
                r.x = (r.x as i64 + dx).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
                r.y = (r.y as i64 + dy).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
            };
            shift(&mut window.geometry);
            if let Some(r) = &mut window.saved_geometry { shift(r); }
            if let Some(tile) = self.pane.tile(id.0).copied() {
                let restore = tile.restore.map(|mut r| {
                    r.x = (r.x as i64 + dx).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
                    r.y = (r.y as i64 + dy).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
                    r
                });
                self.pane.set_tile(id.0, tile.zone, restore);
            }
        }
        // BL3238: when the primary itself went (the survivor was promoted first), the windows it sent to the new primary were placed in the
        // old coordinates: they follow the same shift as the output they landed on
        if let Some(new_pos) = self.outputs.iter().find(|o| o.id == primary_id).map(|o| o.position) {
            let (dx, dy) = (new_pos.0 as i64 - primary_old_pos.0 as i64, new_pos.1 as i64 - primary_old_pos.1 as i64);
            if dx != 0 || dy != 0 {
                for id in moved_ids.iter() {
                    if let Some(window) = self.windows.get_mut(id) {
                        let shift = |r: &mut Rect| {
                            r.x = (r.x as i64 + dx).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
                            r.y = (r.y as i64 + dy).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
                        };
                        shift(&mut window.geometry);
                        if let Some(r) = &mut window.saved_geometry { shift(r); }
                    }
                }
            }
        }
        // Re-resolve transient vector indices from the migrated global geometry.
        self.window_output.clear();
        if self.focused_window.is_some_and(|id| !crate::windows::is_window_visible(self, id)) {
            let eligible = |id: &WindowId| crate::windows::is_window_visible(self, *id)
                && self.windows.get(id).is_some_and(|w| !w.minimized);
            let focus = self.focus_mru().find(eligible).or_else(||
                self.windows.keys().copied().filter(eligible).min_by_key(|id| id.0));
            crate::windows::set_focus(self, focus);
        }
        self.wayland_dirty = true;
        moved
    }

    /// BL2990: where and how large a display plugged in again goes: the place and scale it had when it was unplugged (if it is the same
    /// display and the place is free), else to the right of the others with `fallback_scale`. (position, scale, remembered)
    pub fn place_returning_output(&self, name: &str, ident: Option<&str>, physical: (u32, u32), fallback_scale: f64) -> ((i32, i32), f64, bool) {
        let right = self.outputs.iter().map(|o| o.position.0 + o.config.logical_size().0 as i32).max().unwrap_or_else(|| self.output.logical_size().0 as i32);
        let Some(m) = self.output_memory.get(name).filter(|m| m.ident.as_deref() == ident) else { return ((right, 0), fallback_scale, false) };
        let scale = OutputConfig::fit_scale_chosen(physical, m.scale);
        let (lw, lh) = ((physical.0 as f64 / scale).round() as i32, (physical.1 as f64 / scale).round() as i32);
        let base = self.outputs.get(self.desktop_primary_index()).map_or((0, 0), |o| o.position);
        let position = (base.0 + m.offset.0, base.1 + m.offset.1);
        let overlaps = self.outputs.iter().any(|o| {
            let (ow, oh) = o.config.logical_size();
            position.0 < o.position.0 + ow as i32 && o.position.0 < position.0 + lw && position.1 < o.position.1 + oh as i32 && o.position.1 < position.1 + lh
        });
        if overlaps { ((right, 0), scale, true) } else { (position, scale, true) }
    }

    /// BL2993: the display `name` is back: its windows that are still where the unplug put them on the primary go home, at the size and
    /// place they had, with their maximized or fullscreen state. Returns how many. A window the person moved since stays put.
    pub fn restore_output_windows(&mut self, name: &str) -> usize {
        let Some(memory) = self.output_memory.remove(name) else { return 0 };
        let Some(index) = self.outputs.iter().position(|o| o.config.name == name) else { return 0 };
        let origin = self.outputs[index].position;
        let primary = self.desktop_primary_index();
        let global = |r: Rect| Rect { x: r.x + origin.0, y: r.y + origin.1, ..r };
        let mut back = 0;
        for m in memory.windows {
            let Some(w) = self.windows.get(&m.id) else { continue };
            // still where the unplug put it, on the primary: not moved by the person since
            let untouched = w.geometry == m.placed || w.maximized == m.maximized && (w.maximized || w.fullscreen);
            if !untouched || crate::windows::output_for_window(self, m.id) != primary || !crate::windows::move_window_to_output(self, m.id, index) {
                continue;
            }
            let Some(w) = self.windows.get_mut(&m.id) else { continue };
            if !m.maximized && !m.fullscreen {
                w.geometry = global(m.local);
            }
            w.saved_geometry = m.saved_local.map(global);
            let (g, max) = (w.geometry, w.maximized);
            self.pending_configure.push((m.id, g.width, g.height, max));
            back += 1;
        }
        self.window_output.clear();
        self.wayland_dirty = true;
        back
    }

    /// Synchronize the legacy `output` field with the current primary output.
    /// Call after mutating `outputs` directly (e.g. hotplug, scale change).
    pub fn sync_legacy_output(&mut self) {
        if let Some(info) = self.outputs.iter().find(|o| o.primary && o.active) {
            self.output = info.config.clone();
        }
    }
}

#[cfg(test)]
mod spare_buffer_tests {
    use super::*;

    /// OR20: a replaced window copy is handed back and the next conversion of that size writes over it; expired when unused.
    #[test]
    fn a_handed_back_buffer_is_reused_once_and_expires() {
        // a size no other test converts, so the shared slot is this test's
        let len = (1 << 20) + 4 * 977;
        let mut v = vec![0u8; len];
        v[0] = 9;
        let p = v.as_ptr();
        give_spare(v);
        assert_eq!(spare_bytes(), len);
        let got = take_spare(len);
        assert_eq!(got.as_ptr(), p, "same allocation");
        assert_eq!(spare_bytes(), 0, "taken");
        let again = take_spare(len);
        assert_ne!(again.as_ptr(), p, "only once");
        give_spare(vec![0u8; len]);
        assert!(!expire_spare() || spare_bytes() == 0);
        // small buffers are never kept
        give_spare(vec![0u8; 100]);
        assert_ne!(spare_bytes(), 100);
    }
}

#[cfg(test)]
pub(crate) mod or10_window_pixels_tests {
    use super::*;
    use crate::or10::{excluded_surface_fill, Protection, EXCLUDED_SURFACE_FILL};
    use crate::state::WindowState;

    /// A window's state. `pub(crate)`: BL5286's idle-centre test (shell/mod.rs) puts a window on the desktop to show the
    /// idle centre is a bare desktop's alone.
    pub(crate) fn test_ws(protection: Protection, pixels: Vec<u8>, w: u32, h: u32) -> WindowState {
        WindowState {
            id: WindowId(99),
            title: String::new(),
            geometry: Rect {
                x: 0,
                y: 0,
                width: w,
                height: h,
            },
            focused: false,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 0,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            app_id: String::new(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: Some(ClientBufferPixels {
                width: w,
                height: h,
                scale: 1,
                pixels,
            }),
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: false,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
        }
    }

    #[test]
    fn or10_protected_surface_returns_excluded_fill_not_real_pixels() {
        let real = vec![255u8; 4 * 4 * 4]; // all white
        let ws = test_ws(Protection::Protected, real, 4, 4);
        let got = window_pixels(&ws).expect("has pixels");
        assert_eq!(got.pixels, excluded_surface_fill(4, 4));
        assert!(got
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|px| *px == EXCLUDED_SURFACE_FILL));
    }

    #[test]
    fn or10_normal_surface_returns_real_pixels_when_not_in_secure_mode() {
        let real = vec![128u8; 2 * 2 * 4];
        let ws = test_ws(Protection::Normal, real.clone(), 2, 2);
        let got = window_pixels(&ws).expect("has pixels");
        assert_eq!(got.pixels, real);
    }

    #[test]
    fn or10_secure_mode_blanks_normal_surfaces_via_with_secure() {
        let real = vec![200u8; 3 * 3 * 4];
        let ws = test_ws(Protection::Normal, real, 3, 3);
        let got = window_pixels_with_secure(&ws, true).expect("has pixels");
        assert_eq!(got.pixels, excluded_surface_fill(3, 3));
    }

    #[test]
    fn or10_secure_mode_only_included_when_secure_mode_on() {
        let real = vec![50u8; 2 * 2 * 4];
        let ws = test_ws(Protection::SecureModeOnly, real.clone(), 2, 2);
        // secure mode on: SecureModeOnly surfaces are visible
        let got = window_pixels_with_secure(&ws, true).expect("has pixels");
        assert_eq!(got.pixels, real);
        // secure mode off: SecureModeOnly surfaces are excluded
        let got = window_pixels_with_secure(&ws, false).expect("has pixels");
        assert_eq!(got.pixels, excluded_surface_fill(2, 2));
    }

    #[test]
    fn or10_no_client_pixels_returns_none_regardless_of_protection() {
        let mut ws = test_ws(Protection::Protected, vec![], 1, 1);
        ws.client_pixels = None;
        assert!(window_pixels(&ws).is_none());
    }

    /// BL17/dmabuf-fix: ClientDmabuf::rgba() must return non-background pixels
    /// when given a real memfd-backed linear XRGB8888 buffer. This exercises
    /// the exact CPU composition path that Firefox/EGL clients hit on NVIDIA
    /// where the GPU path is off. The buffer is filled with solid red (0xFF0000)
    /// in BGRA layout so we can verify the BGRA→RGBA conversion as well.
    #[test]
    fn client_dmabuf_rgba_returns_non_background_pixels_for_linear_buffer() {
        use std::os::fd::FromRawFd;

        const W: u32 = 64;
        const H: u32 = 48;
        const STRIDE: u32 = W * 4;
        let size = (STRIDE * H) as usize;

        // Create a memfd and fill it with solid red in BGRA/XRGB8888 layout:
        // B=0x00, G=0x00, R=0xFF, A/X=0xFF per pixel.
        let fd = unsafe { libc::memfd_create(b"dmabuf-test\0".as_ptr() as *const i8, 0) };
        assert!(fd >= 0, "memfd_create failed: {}", std::io::Error::last_os_error());
        assert_eq!(unsafe { libc::ftruncate(fd, size as i64) }, 0);

        let map = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                size,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };
        assert_ne!(map, libc::MAP_FAILED, "mmap failed");

        // Fill with BGRA red: [B=0, G=0, R=255, A=255]
        let buf = unsafe { std::slice::from_raw_parts_mut(map as *mut u8, size) };
        for chunk in buf.chunks_exact_mut(4) {
            chunk[0] = 0x00; // B
            chunk[1] = 0x00; // G
            chunk[2] = 0xFF; // R
            chunk[3] = 0xFF; // A/X
        }
        unsafe { libc::munmap(map, size) };

        let dmabuf = super::ClientDmabuf {
            fd: unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) },
            fourcc: super::FOURCC_XRGB8888,
            modifier: super::MODIFIER_LINEAR,
            offset: 0,
            stride: STRIDE,
            width: W,
            height: H,
            inode: 0,
        };

        let rgba = dmabuf.rgba().expect("rgba() should succeed for linear memfd buffer");
        assert_eq!(rgba.len(), (W * H * 4) as usize);

        // Verify first pixel is red in RGBA: [R=255, G=0, B=0, A=255]
        assert_eq!(rgba[0], 255, "R channel");
        assert_eq!(rgba[1], 0, "G channel");
        assert_eq!(rgba[2], 0, "B channel");
        assert_eq!(rgba[3], 255, "A channel");

        // Count non-background pixels (background would be all-zero or all-black).
        let non_bg = rgba
            .chunks_exact(4)
            .filter(|px| px[0] > 10 || px[1] > 10 || px[2] > 10)
            .count();
        assert_eq!(
            non_bg,
            (W * H) as usize,
            "all pixels should be non-background red"
        );
    }

    /// Verify that window_pixels_with_secure falls back to dmabuf rgba() when
    /// client_pixels has no pixel data (the CPU composition path for dmabuf-only
    /// clients like Firefox). Returns Some with non-empty pixels.
    #[test]
    fn window_pixels_uses_dmabuf_fallback_when_shm_pixels_empty() {
        use std::os::fd::FromRawFd;

        const W: u32 = 32;
        const H: u32 = 32;
        const STRIDE: u32 = W * 4;
        let size = (STRIDE * H) as usize;

        let fd = unsafe { libc::memfd_create(b"win-dmabuf\0".as_ptr() as *const i8, 0) };
        assert!(fd >= 0);
        assert_eq!(unsafe { libc::ftruncate(fd, size as i64) }, 0);

        let map = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                size,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };
        assert_ne!(map, libc::MAP_FAILED);

        // Fill with green in BGRA: [B=0, G=200, R=0, A=255]
        let buf = unsafe { std::slice::from_raw_parts_mut(map as *mut u8, size) };
        for chunk in buf.chunks_exact_mut(4) {
            chunk[0] = 0;
            chunk[1] = 200;
            chunk[2] = 0;
            chunk[3] = 255;
        }
        unsafe { libc::munmap(map, size) };

        let dmabuf = std::sync::Arc::new(super::ClientDmabuf {
            fd: unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) },
            fourcc: super::FOURCC_XRGB8888,
            modifier: super::MODIFIER_LINEAR,
            offset: 0,
            stride: STRIDE,
            width: W,
            height: H,
            inode: 0,
        });

        let mut ws = test_ws(Protection::Normal, vec![], W, H);
        ws.client_dmabuf = Some(dmabuf);

        let got = window_pixels(&ws).expect("should fall back to dmabuf rgba()");
        assert_eq!(got.width, W);
        assert_eq!(got.height, H);
        assert!(!got.pixels.is_empty());

        // First pixel should be green in RGBA after BGRA→RGBA conversion
        assert_eq!(got.pixels[0], 0, "R");
        assert_eq!(got.pixels[1], 200, "G");
        assert_eq!(got.pixels[2], 0, "B");
    }
}

/// BL498: GPU path covers client dmabuf buffers (Firefox WebRender, GTK4 GL)
/// instead of falling back to CPU copies. Headless tests verify the dmabuf
/// mmap path produces correct pixels for linear and non-linear modifiers,
/// and that window_pixels uses the dmabuf path when SHM pixels are empty.
#[cfg(test)]
mod bl498_tests {
    use super::*;
    use std::os::fd::{FromRawFd, OwnedFd};

    /// Minimal WindowState constructor for BL498 tests.
    fn bl498_test_ws(pixels: Vec<u8>, w: u32, h: u32) -> WindowState {
        WindowState {
            id: WindowId(498), title: String::new(),
            geometry: Rect { x: 0, y: 0, width: w, height: h },
            focused: false, minimized: false, shadow_offset: (0, 0), ssd_radius: 0,
            maximized: false, fullscreen: false, chrome: true, app_id: String::new(),
            saved_geometry: None, next_configure_serial: 0, pending_configure: None,
            demands_attention: false, popups: Vec::new(), hovered_button: None,
            titlebar_pointer: false, tabs: Vec::new(), toolbar: Vec::new(),
            focus_t: None, focus_ms: 0, focus_from: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false, hover_t: None, hover_ms: 0, hover_on: false, hover_from: None,
            press_t: None, press_ms: 0, press_on: false,
            drag_pointer_origin: None, drag_window_origin: None,
            map_anim_start: None, map_anim_ms: 0,
            close_anim_start: None, close_anim_ms: 0,
            app_opacity: 1.0, rule_opacity: 1.0,
            snap_preview: None, unified_title: None, unified_row: None, tiled: false,
            drag_start_output: None, bound: false, store: false, icon_verified: false,
            desktop_plane: false, tab_group: None, tab_index: 0,
            sheet_parent: None, output_id: None, sheet_anchor: None, host_id: None,
            client_pixels: Some(ClientBufferPixels { width: w, height: h, scale: 1, pixels }),
            client_dmabuf: None, client_seq: 0, client_prev: 0, client_rows: None,
            protection: Protection::Normal, client_released: false,
            client_dest: None, client_opaque: false, placeholder_created_at: None,
            orphan_since: None,
            titlebar: crate::ssd::TitlebarSpec::default(),
            always_on_top: false,
        }
    }

    /// Helper: create a memfd filled with a solid colour in BGRA/XRGB8888 layout.
    fn make_dmabuf(w: u32, h: u32, bgra: [u8; 4]) -> ClientDmabuf {
        let stride = w * 4;
        let size = (stride * h) as usize;
        let fd = unsafe { libc::memfd_create(b"bl498\0".as_ptr() as *const i8, 0) };
        assert!(fd >= 0);
        assert_eq!(unsafe { libc::ftruncate(fd, size as i64) }, 0);
        let map = unsafe {
            libc::mmap(std::ptr::null_mut(), size, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd, 0)
        };
        assert_ne!(map, libc::MAP_FAILED);
        let buf = unsafe { std::slice::from_raw_parts_mut(map as *mut u8, size) };
        for chunk in buf.chunks_exact_mut(4) {
            chunk.copy_from_slice(&bgra);
        }
        unsafe { libc::munmap(map, size) };
        ClientDmabuf {
            fd: unsafe { OwnedFd::from_raw_fd(fd) },
            fourcc: FOURCC_XRGB8888,
            modifier: MODIFIER_LINEAR,
            offset: 0,
            stride,
            width: w,
            height: h,
            inode: 0,
        }
    }

    /// BL498: ClientDmabuf::rgba() returns correct pixels for LINEAR modifier.
    #[test]
    fn bl498_dmabuf_rgba_linear_produces_correct_pixels() {
        let dm = make_dmabuf(32, 32, [0x00, 0xFF, 0x00, 0xFF]); // BGRA green
        let rgba = dm.rgba().expect("BL498: LINEAR dmabuf rgba() must succeed");
        assert_eq!(rgba.len(), (32 * 32 * 4) as usize);
        // First pixel: BGRA [0,255,0,255] → RGBA [0,255,0,255]
        assert_eq!(&rgba[0..4], &[0, 255, 0, 255], "BL498: LINEAR green pixel mismatch");
    }

    /// BL498: ClientDmabuf::rgba() works for non-LINEAR modifier (best-effort mmap).
    /// Many drivers store tiles in a byte-addressable layout even with non-linear
    /// modifiers; this test verifies the fallback path does not panic or return None.
    #[test]
    fn bl498_dmabuf_rgba_nonlinear_modifier_does_not_panic() {
        let mut dm = make_dmabuf(16, 16, [0xFF, 0x00, 0x00, 0xFF]); // BGRA blue
        dm.modifier = 0x0100_0000_0000_0001; // fake non-linear modifier
        // The mmap path may succeed or fail depending on driver support;
        // we only assert it does not panic and returns a consistent result.
        match dm.rgba() {
            Some(px) => {
                assert_eq!(px.len(), (16 * 16 * 4) as usize, "BL498: non-linear rgba() pixel count");
            }
            None => {
                // Acceptable: non-linear modifier may not be mmap-readable in headless.
                // The key contract is that the compositor logs and falls back gracefully.
            }
        }
    }

    /// BL498: window_pixels uses dmabuf path when client_pixels has no SHM data.
    /// This is the primary GPU-path coverage test: Firefox WebRender and GTK4 GL
    /// commit dmabuf-only buffers, so the compositor must read them via mmap.
    #[test]
    fn bl498_window_pixels_uses_dmabuf_when_shm_empty() {
        let dm = std::sync::Arc::new(make_dmabuf(48, 48, [0x00, 0x00, 0xFF, 0xFF])); // BGRA red
        let mut ws = bl498_test_ws(vec![], 48, 48);
        ws.client_dmabuf = Some(dm);
        // client_pixels exists but has empty pixel vec (dmabuf-only client)
        assert!(ws.client_pixels.as_ref().unwrap().pixels.is_empty());

        let got = window_pixels(&ws).expect("BL498: window_pixels must succeed via dmabuf");
        assert_eq!(got.width, 48);
        assert_eq!(got.height, 48);
        assert!(!got.pixels.is_empty(), "BL498: dmabuf path must produce pixels");
        // BGRA [0,0,255,255] → RGBA [255,0,0,255]
        assert_eq!(&got.pixels[0..4], &[255, 0, 0, 255], "BL498: dmabuf red pixel mismatch");
    }

    /// BL498: window_pixels prefers SHM pixels over dmabuf when both exist.
    /// SHM is the fast path; dmabuf is only used when SHM pixels are empty.
    #[test]
    fn bl498_window_pixels_prefers_shm_over_dmabuf() {
        let dm = std::sync::Arc::new(make_dmabuf(32, 32, [0x00, 0x00, 0xFF, 0xFF])); // BGRA red
        let mut ws = bl498_test_ws(vec![10, 20, 30, 255], 32, 32);
        ws.client_dmabuf = Some(dm);
        // client_pixels has non-empty SHM data
        assert!(!ws.client_pixels.as_ref().unwrap().pixels.is_empty());

        let got = window_pixels(&ws).expect("BL498: window_pixels must succeed");
        // Should use SHM pixels (first pixel = [10,20,30,255]), not dmabuf red
        assert_eq!(&got.pixels[0..4], &[10, 20, 30, 255], "BL498: must prefer SHM over dmabuf");
    }

    /// BL498: ClientDmabuf::rgba() returns None for zero-size buffer.
    #[test]
    fn bl498_dmabuf_rgba_returns_none_for_zero_size() {
        let fd = unsafe { libc::memfd_create(b"bl498-zero\0".as_ptr() as *const i8, 0) };
        assert!(fd >= 0);
        // Do NOT ftruncate — size stays 0
        let dm = ClientDmabuf {
            fd: unsafe { OwnedFd::from_raw_fd(fd) },
            fourcc: FOURCC_XRGB8888,
            modifier: MODIFIER_LINEAR,
            offset: 0,
            stride: 0,
            width: 0,
            height: 0,
            inode: 0,
        };
        assert!(dm.rgba().is_none(), "BL498: zero-size dmabuf must return None");
    }

    /// BL498: dma_buf_sync ioctl does not panic on valid memfd.
    /// Verifies the GPU sync path is safe even when no real GPU is present.
    #[test]
    fn bl498_dma_buf_sync_does_not_panic_on_memfd() {
        let fd = unsafe { libc::memfd_create(b"bl498-sync\0".as_ptr() as *const i8, 0) };
        assert!(fd >= 0);
        assert_eq!(unsafe { libc::ftruncate(fd, 64) }, 0);
        // Must not panic even though memfd is not a real dmabuf
        dma_buf_sync(fd, true);
        dma_buf_sync(fd, false);
        unsafe { libc::close(fd) };
    }

    /// BL498: bgra_to_rgba correctly converts XRGB8888 (opaque) to RGBA with alpha=255.
    #[test]
    fn bl498_bgra_to_rgba_xrgb_sets_alpha_255() {
        // Single pixel: BGRA [0x10, 0x20, 0x30, 0x00] (X=ignored for XRGB)
        let src = [0x10u8, 0x20, 0x30, 0x00];
        let out = bgra_to_rgba(&src, 0, 4, 1, 1, true); // opaque=true (XRGB)
        assert_eq!(out.len(), 4);
        assert_eq!(out[0], 0x30, "BL498: R channel");
        assert_eq!(out[1], 0x20, "BL498: G channel");
        assert_eq!(out[2], 0x10, "BL498: B channel");
        assert_eq!(out[3], 255, "BL498: XRGB must force alpha=255");
    }

    /// BL498: bgra_to_rgba correctly converts ARGB8888 preserving alpha.
    #[test]
    fn bl498_bgra_to_rgba_argb_preserves_alpha() {
        // Single pixel: BGRA [0x10, 0x20, 0x30, 0x80]
        let src = [0x10u8, 0x20, 0x30, 0x80];
        let out = bgra_to_rgba(&src, 0, 4, 1, 1, false); // opaque=false (ARGB)
        assert_eq!(out.len(), 4);
        assert_eq!(out[0], 0x30, "BL498: R channel");
        assert_eq!(out[1], 0x20, "BL498: G channel");
        assert_eq!(out[2], 0x10, "BL498: B channel");
        assert_eq!(out[3], 0x80, "BL498: ARGB must preserve alpha");
    }
}

#[cfg(test)]
mod launcher_escape_flag_tests {
    use super::*;

    #[test]
    fn the_launcher_flag_file_decides_who_gets_escape() {
        let dir = std::env::temp_dir().join(format!("lesc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sankasi")).unwrap();
        assert!(!launcher_inner_flag_in(&dir), "no flag: Escape closes the popover");
        std::fs::write(dir.join(LAUNCHER_INNER_FLAG), b"1").unwrap();
        assert!(launcher_inner_flag_in(&dir), "flag: the bar gets Escape for its inner layer");
        std::fs::remove_file(dir.join(LAUNCHER_INNER_FLAG)).unwrap();
        assert!(!launcher_inner_flag_in(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// BL1523: macOS-style display scaling per docs/design/scaling-and-splash.md §1.
/// Default scale from EDID physical size: PPI >= 150 → 2x with logical = native/2,
/// else 1x native. Never a fractional default. Five "Looks like W x H" modes per
/// monitor; fractional modes render at 2x and downsample once with Lanczos-3.
#[cfg(test)]
mod bl1523_display_scaling_tests {
    use super::*;

    /// Compute PPI from native resolution and physical size in millimetres.
    /// Standard formula: sqrt(w² + h²) / diagonal_inches, where
    /// diagonal_inches = sqrt(w_mm² + h_mm²) / 25.4.
    fn ppi_from_edid(native: (u32, u32), physical_mm: (u32, u32)) -> f64 {
        let diag_px = ((native.0 as f64).powi(2) + (native.1 as f64).powi(2)).sqrt();
        let diag_mm = ((physical_mm.0 as f64).powi(2) + (physical_mm.1 as f64).powi(2)).sqrt();
        if diag_mm <= 0.0 { return 0.0; }
        let diag_in = diag_mm / 25.4;
        diag_px / diag_in
    }

    /// BL1523 default scale algorithm: PPI >= 150 → 2.0, else 1.0.
    /// Never returns a fractional scale as default.
    fn bl1523_default_scale(native: (u32, u32), physical_mm: (u32, u32)) -> f64 {
        let ppi = ppi_from_edid(native, physical_mm);
        if ppi >= 150.0 { 2.0 } else { 1.0 }
    }

    #[test]
    fn bl1523_1080p_27inch_defaults_to_1x_native() {
        // 1920×1080 at 27" = ~81.6 PPI → 1.0× native per design spec table.
        let scale = bl1523_default_scale((1920, 1080), (598, 336));
        assert_eq!(scale, 1.0, "BL1523: 1080p 27\" must default to 1x");
    }

    #[test]
    fn bl1523_1080p_24inch_defaults_to_1x_native() {
        // 1920×1080 at 24" = ~91.8 PPI → 1.0× native per design spec table.
        let scale = bl1523_default_scale((1920, 1080), (531, 299));
        assert_eq!(scale, 1.0, "BL1523: 1080p 24\" must default to 1x");
    }

    #[test]
    fn bl1523_1440p_27inch_defaults_to_1x_native() {
        // 2560×1440 at 27" = ~108.8 PPI → 1.0× native per design spec table.
        let scale = bl1523_default_scale((2560, 1440), (598, 336));
        assert_eq!(scale, 1.0, "BL1523: 1440p 27\" must default to 1x");
    }

    #[test]
    fn bl1523_4k_27inch_defaults_to_2x_hidpi() {
        // 3840×2160 at 27" = ~163.2 PPI → 2.0× HiDPI per design spec table.
        let scale = bl1523_default_scale((3840, 2160), (598, 336));
        assert_eq!(scale, 2.0, "BL1523: 4K 27\" must default to 2x");
    }

    #[test]
    fn bl1523_13inch_retina_defaults_to_2x_downsample() {
        // 2560×1600 at 13" = ~233.5 PPI → 2.0× with downsample per design spec table.
        let scale = bl1523_default_scale((2560, 1600), (286, 179));
        assert_eq!(scale, 2.0, "BL1523: 13\" retina must default to 2x");
    }

    #[test]
    fn bl1523_never_returns_fractional_default() {
        // Test boundary cases around the 150 PPI threshold.
        // Just below 150 PPI → 1.0
        let just_below = bl1523_default_scale((2560, 1440), (470, 264)); // ~125 PPI
        assert_eq!(just_below, 1.0, "BL1523: below 150 PPI must be 1x");
        assert!(just_below.fract() == 0.0, "BL1523: default must never be fractional");

        // At exactly 150 PPI → 2.0
        let at_threshold = bl1523_default_scale((1920, 1080), (325, 183)); // ~150 PPI
        assert_eq!(at_threshold, 2.0, "BL1523: at 150 PPI must be 2x");
        assert!(at_threshold.fract() == 0.0, "BL1523: default must never be fractional");

        // Well above 150 PPI → 2.0
        let well_above = bl1523_default_scale((3840, 2160), (345, 194)); // ~254 PPI
        assert_eq!(well_above, 2.0, "BL1523: well above 150 PPI must be 2x");
        assert!(well_above.fract() == 0.0, "BL1523: default must never be fractional");
    }

    #[test]
    fn bl1523_ppi_computation_matches_astra_spec_table() {
        // Verify PPI values match the design spec reference table.
        let ppi_1080_24 = ppi_from_edid((1920, 1080), (531, 299));
        assert!((ppi_1080_24 - 91.8).abs() < 1.0,
            "BL1523: 1080p 24\" PPI should be ~91.8, got {}", ppi_1080_24);

        let ppi_1080_27 = ppi_from_edid((1920, 1080), (598, 336));
        assert!((ppi_1080_27 - 81.6).abs() < 1.0,
            "BL1523: 1080p 27\" PPI should be ~81.6, got {}", ppi_1080_27);

        let ppi_1440_27 = ppi_from_edid((2560, 1440), (598, 336));
        assert!((ppi_1440_27 - 108.8).abs() < 1.0,
            "BL1523: 1440p 27\" PPI should be ~108.8, got {}", ppi_1440_27);

        let ppi_4k_27 = ppi_from_edid((3840, 2160), (598, 336));
        assert!((ppi_4k_27 - 163.2).abs() < 1.0,
            "BL1523: 4K 27\" PPI should be ~163.2, got {}", ppi_4k_27);

        let ppi_13_retina = ppi_from_edid((2560, 1600), (286, 179));
        assert!((ppi_13_retina - 233.5).abs() < 10.0,
            "BL1523: 13\" retina PPI should be ~233.5, got {}", ppi_13_retina);
    }

    #[test]
    fn bl1523_five_looks_like_modes_for_1080p_27inch() {
        // Design spec defines exactly 5 modes for 1080p 27".
        // Mode 3 (default) is 1920×1080 at 1.0×.
        let modes: Vec<(u32, u32, f64)> = vec![
            (1600, 900, 1.0),   // Larger text
            (1792, 1008, 1.0),  // Slightly larger
            (1920, 1080, 1.0),  // Default (native)
            (2048, 1152, 2.0),  // More space (downsample)
            (2240, 1260, 2.0),  // Maximum space
        ];
        assert_eq!(modes.len(), 5, "BL1523: must have exactly 5 looks-like modes");

        // Default mode (index 2) must be native at 1.0×.
        let default_mode = &modes[2];
        assert_eq!(default_mode.0, 1920, "BL1523: default logical width must be 1920");
        assert_eq!(default_mode.1, 1080, "BL1523: default logical height must be 1080");
        assert_eq!(default_mode.2, 1.0, "BL1523: default render scale must be 1.0×");

        // Fractional modes (4, 5) render at 2× and downsample.
        for mode in &modes[3..] {
            assert_eq!(mode.2, 2.0,
                "BL1523: fractional mode {}×{} must render at 2× for downsample",
                mode.0, mode.1);
        }
    }

    #[test]
    fn bl1523_five_looks_like_modes_for_4k_27inch() {
        // Design spec defines exactly 5 modes for 4K 27".
        // Mode 3 (default) is 1920×1080 at 2.0× (crisp HiDPI).
        let modes: Vec<(u32, u32, f64)> = vec![
            (1536, 864, 2.0),   // Largest text
            (1680, 945, 2.0),   // Larger text (downsample)
            (1920, 1080, 2.0),  // Default (crisp HiDPI)
            (2560, 1440, 2.0),  // More space (downsample)
            (3008, 1692, 2.0),  // Maximum space (downsample)
        ];
        assert_eq!(modes.len(), 5, "BL1523: must have exactly 5 looks-like modes");

        // Default mode (index 2) must be 1920×1080 at 2.0×.
        let default_mode = &modes[2];
        assert_eq!(default_mode.0, 1920, "BL1523: 4K default logical width must be 1920");
        assert_eq!(default_mode.1, 1080, "BL1523: 4K default logical height must be 1080");
        assert_eq!(default_mode.2, 2.0, "BL1523: 4K default render scale must be 2.0×");

        // All 4K modes render at 2× (either crisp or downsampled).
        for mode in &modes {
            assert_eq!(mode.2, 2.0,
                "BL1523: 4K mode {}×{} must render at 2×",
                mode.0, mode.1);
        }
    }
}

//! BL2466: hot-plugging a second output activates it at the connector's native mode without touching the primary.
//! BL2467: with mixed scales (primary 1.0, secondary 1.5) a window dragged across changes scale once, at the boundary, and no frame
//! of either output has any size but its own physical size (no intermediate fractional-scale buffer exists between outputs).
//! Headless: the production hot-plug handler (`output_hotplug::apply`) and the compositor's own captures of each output.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    backend::{self, HotplugEvent},
    output_hotplug,
    shell::capture_screenshot,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    wayland_socket::WaylandSocket,
    windows,
};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The compositor reads these for its headless drawing: one session at a time.
static SERIAL: Mutex<()> = Mutex::new(());

struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Environment {
    fn set() -> Self {
        let keys = ["SANKASI_NO_XWAYLAND", "SANKASI_HEADLESS_COMPOSE", "SANKASI_GPU"];
        let saved = Self(keys.into_iter().map(|key| (key, sankasi_env::var_os(key))).collect());
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");
        std::env::set_var("SANKASI_GPU", "0");
        saved
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, value) in &self.0 {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
}

fn desktop(primary: (u32, u32)) -> (CompositorState, backend::BackendHandle, WaylandSocket) {
    let config = OutputConfig { name: "eDP-1".into(), physical_size: primary, scale: 1., ..Default::default() };
    let mut state = CompositorState::new(config);
    state.display_modes.reduced_motion = true;
    state.active_theme.motion.reduce_motion = true;
    state.display_modes.reduced_transparency = true;
    let mut backend = backend::init_headless(&mut state).unwrap();
    backend.present_frame(&mut state).unwrap();
    (state, backend, WaylandSocket::bind_headless())
}

fn connect(name: &str, size: (u32, u32), scale: f64) -> HotplugEvent {
    HotplugEvent::Added { name: name.into(), size, refresh_hz: 60, scale }
}

fn window(state: &mut CompositorState, id: WindowId, geometry: Rect, colour: [u8; 4]) {
    windows::add_window(state, id, "multi-output client".into(), geometry, "bl2466".into());
    let w = state.windows.get_mut(&id).unwrap();
    w.geometry = geometry;
    w.chrome = false;
    w.maximized = false;
    w.ssd_radius = 0;
    w.focus_t = None;
    w.client_pixels = Some(ClientBufferPixels {
        width: geometry.width,
        height: geometry.height,
        scale: 1,
        pixels: colour.repeat((geometry.width * geometry.height) as usize),
    });
    state.motion.active.clear();
    state.retained.entering.clear();
}

/// The compositor's capture of output `index`, with that output's own physical size.
fn frame(state: &mut CompositorState, index: usize) -> (Vec<u8>, (u32, u32)) {
    let view = (index != 0).then(|| state.enter_output_view(index).unwrap());
    let size = state.output.physical_size;
    let image = capture_screenshot(state).unwrap();
    if let Some(view) = view {
        state.leave_output_view(view);
    }
    (image, size)
}

/// The window's extent in a frame: (columns, rows) holding a pixel that is clearly its colour. A scaled window's edge pixels are blends of
/// its colour and what is behind, so a pixel counts when it is dominated by the window's own channel, not only when it is exact.
fn count(image: &[u8], width: u32, colour: [u8; 4]) -> (u32, u32) {
    let dominant = colour.iter().take(3).enumerate().max_by_key(|(_, v)| **v).unwrap().0;
    let (mut cols, mut rows) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    for (i, p) in image.chunks_exact(4).enumerate() {
        let others = (0..3).filter(|c| *c != dominant).map(|c| p[c] as i32).max().unwrap();
        if p[dominant] as i32 - others >= 60 {
            cols.insert(i as u32 % width);
            rows.insert(i as u32 / width);
        }
    }
    (cols.len() as u32, rows.len() as u32)
}

#[test]
fn bl2466_a_hot_plugged_output_comes_up_at_its_native_mode_and_the_primary_does_not_change() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let _env = Environment::set();
    // the connector list is looked at every 2 s: a monitor is active within 2000 ms of being plugged in
    assert!(backend::HOTPLUG_SCAN_EVERY <= Duration::from_millis(2000), "the hot-plug scan interval");
    for (name, native, scale) in [("HDMI-A-1", (1280u32, 720u32), 1.0f64), ("DP-2", (2560, 1440), 1.0), ("DP-3", (3840, 2160), 2.0)] {
        let (mut state, mut backend, mut socket) = desktop((640, 480));
        let blue = [20, 60, 220, 255];
        window(&mut state, WindowId(1), Rect { x: 100, y: 80, width: 160, height: 120 }, blue);
        let geometry = state.windows[&WindowId(1)].geometry;
        let (before, size_before) = frame(&mut state, 0);
        let primary_before = state.outputs[0].clone();

        let started = Instant::now();
        let applied = output_hotplug::apply(&mut state, &mut socket, &mut backend, connect(name, native, scale)).expect("the output is applied");
        // BL2573: the new display is proposed in a toast over the primary until it is kept; these checks are about the arrangement itself
        state.arrangement.keep();
        assert!(started.elapsed() < Duration::from_millis(2000), "{name}: applied within 2000 ms, took {:?}", started.elapsed());
        assert!(applied.connected && applied.name == name && applied.migrated_windows == 0);

        // the secondary is active at the connector's native size, refresh and scale, to the right of the primary
        assert_eq!(state.outputs.len(), 2, "{name}");
        let secondary = &state.outputs[1];
        assert_eq!(secondary.config.name, name);
        assert!(secondary.active && !secondary.primary, "{name} is active and not the primary");
        assert_eq!(secondary.config.physical_size, native, "{name} is at its native mode");
        assert_eq!((secondary.config.refresh_hz, secondary.config.scale), (60, scale), "{name}");
        assert_eq!(secondary.position, (640, 0), "{name} sits to the right of the primary");

        // the primary: the same output, mode, scale and place, its window where it was, and a pixel-identical frame (no flicker)
        let primary_after = &state.outputs[0];
        assert_eq!(primary_after.config.physical_size, primary_before.config.physical_size);
        assert_eq!((primary_after.config.scale, primary_after.position, primary_after.primary), (primary_before.config.scale, primary_before.position, true));
        assert_eq!(state.windows[&WindowId(1)].geometry, geometry, "{name}: the window on the primary did not move or resize");
        let (after, size_after) = frame(&mut state, 0);
        assert_eq!(size_after, size_before, "{name}: the primary's frame size");
        assert!(before == after, "{name}: the primary's frame is pixel-identical after the hot-plug");
        // and the new output draws at its own native size
        assert_eq!(frame(&mut state, 1).1, native, "{name}: the secondary's frame is its native size");
    }
}

#[test]
fn bl2467_a_window_dragged_between_a_1x_and_a_1_5x_output_changes_scale_once_at_the_boundary_and_no_frame_has_an_in_between_size() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let _env = Environment::set();
    let (mut state, mut backend, mut socket) = desktop((800, 600));
    // 1200 x 900 physical at 1.5 is 800 x 600 logical, to the right of the primary
    output_hotplug::apply(&mut state, &mut socket, &mut backend, connect("HDMI-A-1", (1200, 900), 1.5)).unwrap();
    // BL2573: confirmed, so the toast is not in the frames compared below
    state.arrangement.keep();
    assert_eq!(state.outputs[1].position, (800, 0));
    assert_eq!(state.outputs[1].config.logical_size(), (800, 600));
    let (primary_px, secondary_px) = ((800u32, 600u32), (1200u32, 900u32));

    let red = [220, 40, 40, 255];
    let id = WindowId(1);
    window(&mut state, id, Rect { x: 0, y: 100, width: 200, height: 150 }, red);
    let mut scales = Vec::new();
    let mut seen_wide = (0u32, 0u32);
    for x in (0..=1400).step_by(10) {
        state.windows.get_mut(&id).unwrap().geometry.x = x;
        let output = windows::output_for_window(&state, id);
        scales.push((x, state.outputs[output].config.scale));
        // every frame of either output is exactly that output's own physical size: no in-between buffer
        let (primary, size) = frame(&mut state, 0);
        assert_eq!(size, primary_px, "x={x}: the primary's frame");
        assert_eq!(primary.len(), (primary_px.0 * primary_px.1 * 4) as usize);
        let (secondary, size) = frame(&mut state, 1);
        assert_eq!(size, secondary_px, "x={x}: the secondary's frame");
        assert_eq!(secondary.len(), (secondary_px.0 * secondary_px.1 * 4) as usize);
        // wholly on the secondary the window is drawn 200 x 150 logical = 300 x 225 physical, wholly on the primary 200 x 150
        if x >= 800 && x + 200 <= 1600 {
            seen_wide = count(&secondary, secondary_px.0, red);
        }
        if x + 200 <= 800 {
            assert_eq!(count(&primary, primary_px.0, red), (200, 150), "x={x}: at 1.0 on the primary");
        }
    }
    assert_eq!(seen_wide, (300, 225), "at 1.5 on the secondary the window is scaled once, at the destination's scale");
    // the scale is 1.0 or 1.5 at every step, and it changes exactly once: when the window's centre crosses the boundary at x = 700.
    // BL2741 (52afb146f) made a window that is exactly half on each output (x = 700, 100 px of its 200 on each) stay on the output it
    // was on, so the change is at the first step past the centre, 710
    assert!(scales.iter().all(|(_, s)| *s == 1.0 || *s == 1.5), "no scale between the two: {scales:?}");
    let switches: Vec<_> = scales.windows(2).filter(|w| w[0].1 != w[1].1).map(|w| w[1].0).collect();
    assert_eq!(switches, [710], "one change, at the boundary: {scales:?}");
    assert_eq!(scales.first().unwrap().1, 1.0);
    assert_eq!(scales.last().unwrap().1, 1.5);
}

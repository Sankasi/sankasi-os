//! BL2572 and BL2573 in the compositor (docs/design/sysui-gpu-hotplug-storage.md): the GPU fallback is published for the top bar and turns the glass solid and the
//! animations off; a display plugged in is placed to the right at its native size and scale, named from its EDID, proposed in a 400 x 200 toast whose frame is
//! drawn, answered by keys, and reverted when nothing confirms it within 15 s.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    backend::{self, HotplugEvent},
    output_hotplug,
    shell::{capture_screenshot, sysui},
    state::{CompositorState, OutputConfig},
    wayland_socket::WaylandSocket,
};
use std::time::{Duration, Instant};

static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn state_with_runtime(runtime: &std::path::Path) -> (CompositorState, WaylandSocket, backend::BackendHandle) {
    std::env::set_var("XDG_RUNTIME_DIR", runtime);
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");
    std::env::set_var("SANKASI_GPU", "0");
    let config = OutputConfig { name: "eDP-1".into(), physical_size: (1280, 720), scale: 1., ..Default::default() };
    let mut state = CompositorState::new(config.clone());
    state.display_modes.reduced_motion = true;
    state.active_theme.motion.reduce_motion = true;
    state.display_modes.reduced_transparency = true;
    let mut backend = backend::init_headless(&mut state).unwrap();
    backend.present_frame(&mut state).unwrap();
    let socket = WaylandSocket::bind_with_output(&config).unwrap();
    (state, socket, backend)
}

fn connect(name: &str) -> HotplugEvent {
    HotplugEvent::Added { name: name.into(), size: (2560, 1440), refresh_hz: 60, scale: 1.5 }
}

fn px(frame: &[u8], width: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * width + x) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2]]
}

fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= tol)
}

#[test]
fn bl2572_the_gpu_fallback_reaches_the_file_the_bar_reads_and_makes_the_glass_solid_and_animations_off() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    let mut state = CompositorState::new(OutputConfig { name: "BL2572".into(), physical_size: (640, 360), scale: 1.0, ..Default::default() });
    let mut socket = WaylandSocket::bind_headless();
    let file = runtime.path().join("sankasi/gpu-degraded");
    let read = || std::fs::read_to_string(&file).unwrap_or_else(|e| format!("<{e}>"));
    socket.poll_clients(&mut state).unwrap();
    assert_eq!(read(), "", "a working GPU: the file is empty");
    state.display_modes.reduced_transparency = false;
    state.display_modes.reduced_motion = false;
    let t0 = Instant::now();
    state.gpu_degraded.fall_back("GPU composition failed: eglMakeCurrent", t0);
    state.gpu_degraded.apply(&mut state.display_modes);
    socket.poll_clients(&mut state).unwrap();
    assert_eq!(read(), "GPU composition failed: eglMakeCurrent", "the reason, for the bar's warning");
    assert!(state.display_modes.reduced_transparency && state.display_modes.reduced_motion, "solid glass, no animations");
    assert!(state.gpu_degraded.switch_latency().unwrap() <= sankasi_compositor::degraded_gpu::SWITCH_BUDGET, "on the CPU within 3 s");
    // persistent: it stays for the session
    for _ in 0..3 {
        socket.poll_clients(&mut state).unwrap();
    }
    assert!(state.gpu_degraded.banner().is_some() && !read().is_empty());
    std::env::remove_var("XDG_RUNTIME_DIR");
}

#[test]
fn bl2573_a_new_display_goes_right_of_the_primary_at_native_size_and_scale_and_the_toast_is_drawn_to_the_spec() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let runtime = tempfile::tempdir().unwrap();
    let (mut state, mut socket, mut backend) = state_with_runtime(runtime.path());
    let before = capture_screenshot(&state).unwrap();
    output_hotplug::apply(&mut state, &mut socket, &mut backend, connect("HDMI-A-1")).unwrap();
    // placed right of the primary at its native size and matching scale
    let new = state.outputs.iter().find(|o| o.config.name == "HDMI-A-1").expect("the new output");
    assert_eq!((new.position, new.config.physical_size, new.config.scale), ((1280, 0), (2560, 1440), 1.5));
    assert_eq!(state.arrangement.pending_output(), Some("HDMI-A-1"));
    // the toast: 400 x 200 centred, 80 px from the top; the frame differs from the one before only there
    let l = sysui::toast_layout(1280, 1);
    assert_eq!(l.toast, (440, 80, 400, 200));
    let after = capture_screenshot(&state).unwrap();
    let w = 1280;
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (u32::MAX, 0, u32::MAX, 0);
    for y in 0..720u32 {
        for x in 0..w {
            if px(&before, w, x, y) != px(&after, w, x, y) {
                (min_x, max_x, min_y, max_y) = (min_x.min(x), max_x.max(x), min_y.min(y), max_y.max(y));
            }
        }
    }
    assert!(min_x >= 440 - 16 && max_x <= 840 + 16 && min_y >= 80 - 16 && max_y <= 280 + 16, "only the toast changed: {min_x}..{max_x} x {min_y}..{max_y}");
    assert!(max_x - min_x >= 399 && max_y - min_y >= 199, "all of the 400 x 200 toast is drawn: {min_x}..{max_x} x {min_y}..{max_y}");
    // Keep Changes is the filled primary button in the accent colour, Revert the ghost with a border and no fill
    let accent = sankasi_ui::theme::Theme::dark().accent;
    let keep_c = (l.keep.0 + 6, l.keep.1 + 6);
    assert!(near(px(&after, w, keep_c.0, keep_c.1), accent, 8), "Keep Changes is filled with accent: {:?} vs {accent:?}", px(&after, w, keep_c.0, keep_c.1));
    assert!(!near(px(&after, w, l.revert.0 + 6, l.revert.1 + 6), accent, 30), "Revert is a ghost, not filled");
    assert!(l.keep.0 > l.revert.0 && l.keep.0 + l.keep.2 == 440 + 400 - 16 && l.keep.1 + l.keep.3 == 80 + 200 - 12, "the buttons are right-aligned, 16 px from the edge and 12 from the bottom: {l:?}");
    assert_eq!((l.keep.3, l.revert.3), (36, 36));
    assert_eq!(l.revert.0 + l.revert.2 + 8, l.keep.0, "8 px between the buttons");
    // the countdown counts: 15 s now; 3 s later it reads 12 and the frame differs where the number is
    let countdown = (l.countdown.0, l.countdown.1, 140u32, 16u32);
    let region = |f: &[u8]| -> Vec<[u8; 3]> { (countdown.1..countdown.1 + countdown.3).flat_map(|y| (countdown.0..countdown.0 + countdown.2).map(move |x| (x, y))).map(|(x, y)| px(f, w, x, y)).collect() };
    let at15 = region(&after);
    state.arrangement.propose("HDMI-A-1", None, Instant::now() - Duration::from_secs(3));
    let at12 = region(&capture_screenshot(&state).unwrap());
    assert_ne!(at15, at12, "the countdown text changed from 15 to 12");
    assert!(at15.iter().zip(&at12).filter(|(a, b)| a != b).count() > 10);
    // the diagram: both display rectangles are drawn (stroke pixels in the diagram area, left and right of the 12 px gap)
    let d = l.diagram;
    let stroke = sankasi_ui::theme::tokens()["text_roles"]["dark"]["text_secondary"].as_str().and_then(sankasi_ui::theme::hex).unwrap();
    let hits: Vec<u32> = (d.0..d.0 + d.2).filter(|x| (d.1..d.1 + d.3).any(|y| near(px(&after, w, *x, y), stroke, 12))).collect();
    assert!(hits.len() >= 4 && *hits.first().unwrap() <= d.0 + 3, "the primary rectangle starts at the diagram's left: {hits:?}");
    assert!(hits.iter().any(|x| *x > d.0 + 120), "the secondary rectangle is to the right of the primary: {hits:?}");
}

#[test]
fn bl2573_keys_drive_the_toast_escape_reverts_keep_confirms_and_nothing_is_left_after() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let runtime = tempfile::tempdir().unwrap();
    let (mut state, mut socket, mut backend) = state_with_runtime(runtime.path());
    let before = capture_screenshot(&state).unwrap();
    output_hotplug::apply(&mut state, &mut socket, &mut backend, connect("HDMI-A-1")).unwrap();
    let w = 1280;
    let l = sysui::toast_layout(1280, 1);
    let now = Instant::now();
    // no keyboard focus ring until a key is pressed; Tab goes Keep, Revert, Keep (a focus trap); the key is the toast's own
    let ring = |state: &CompositorState, r: (u32, u32, u32, u32)| {
        let f = capture_screenshot(state).unwrap();
        near(px(&f, w, r.0 - 2, r.1 + r.3 / 2), sankasi_ui::theme::tokens()["text_roles"]["dark"]["focus_ring_outer"].as_str().and_then(sankasi_ui::theme::hex).unwrap(), 12)
    };
    assert!(!ring(&state, l.keep) && !ring(&state, l.revert), "pointer-only: no focus ring");
    assert_eq!(sysui::toast_key(&mut state, sysui::ToastKey::Tab, now), (true, sysui::ToastAction::None));
    assert_eq!(state.arrangement_focus, Some(sysui::ToastFocus::Keep));
    assert!(ring(&state, l.keep), "the focus ring is on Keep Changes");
    sysui::toast_key(&mut state, sysui::ToastKey::Tab, now);
    assert_eq!(state.arrangement_focus, Some(sysui::ToastFocus::Revert));
    assert!(ring(&state, l.revert) && !ring(&state, l.keep));
    sysui::toast_key(&mut state, sysui::ToastKey::Tab, now);
    assert_eq!(state.arrangement_focus, Some(sysui::ToastFocus::Keep), "the focus wraps inside the toast");
    // Escape reverts at once: the output to take away comes back; the loop removes it and the frame is the one from before the hotplug
    let (taken, action) = sysui::toast_key(&mut state, sysui::ToastKey::Escape, now);
    assert!(taken);
    let sysui::ToastAction::Revert(name) = action else { panic!("Escape reverts") };
    assert_eq!(name, "HDMI-A-1");
    output_hotplug::apply(&mut state, &mut socket, &mut backend, HotplugEvent::Removed { name }).unwrap();
    assert_eq!(state.outputs.len(), 1, "single output again");
    assert_eq!(state.arrangement.pending_output(), None);
    assert!(capture_screenshot(&state).unwrap() == before, "the toast is gone from the frame");
    assert_eq!(sysui::toast_key(&mut state, sysui::ToastKey::Tab, now), (false, sysui::ToastAction::None), "no toast: keys are not taken");
    // Keep Changes (Enter on the default focus) confirms: the output stays, the toast is dismissed
    output_hotplug::apply(&mut state, &mut socket, &mut backend, connect("HDMI-A-2")).unwrap();
    assert_eq!(sysui::toast_key(&mut state, sysui::ToastKey::Activate, now), (true, sysui::ToastAction::Keep));
    assert_eq!(state.outputs.len(), 2);
    assert_eq!(state.arrangement.pending_output(), None);
    assert!(sysui::toast_expired(&mut state, now + Duration::from_secs(60)).is_none(), "confirmed: nothing to revert");
}

#[test]
fn bl2573_an_unconfirmed_arrangement_reverts_after_15_seconds_and_the_toast_is_dismissed() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let runtime = tempfile::tempdir().unwrap();
    let (mut state, mut socket, mut backend) = state_with_runtime(runtime.path());
    let before = capture_screenshot(&state).unwrap();
    output_hotplug::apply(&mut state, &mut socket, &mut backend, connect("HDMI-A-1")).unwrap();
    assert_eq!(state.outputs.len(), 2);
    // 14 s without an answer: still there; 16 s: reverted
    let t0 = Instant::now();
    state.arrangement.propose("HDMI-A-1", None, t0);
    assert!(sysui::toast_expired(&mut state, t0 + Duration::from_secs(14)).is_none());
    let name = sysui::toast_expired(&mut state, t0 + Duration::from_secs(16)).expect("16 s: revert");
    output_hotplug::apply(&mut state, &mut socket, &mut backend, HotplugEvent::Removed { name }).unwrap();
    assert_eq!(state.outputs.len(), 1, "back to a single output");
    assert!(capture_screenshot(&state).unwrap() == before, "the toast is dismissed");
    // a pointer interaction with a button restarts the countdown
    output_hotplug::apply(&mut state, &mut socket, &mut backend, connect("HDMI-A-2")).unwrap();
    let t1 = Instant::now();
    state.arrangement.propose("HDMI-A-2", None, t1);
    let l = sysui::toast_layout(1280, 1);
    sysui::toast_hover(&mut state, 1280, 1, l.keep.0 as f64 + 4.0, l.keep.1 as f64 + 4.0, t1 + Duration::from_secs(10));
    assert!(sysui::toast_expired(&mut state, t1 + Duration::from_secs(20)).is_none(), "10 s after the interaction, not 20 after the start");
    assert!(sysui::toast_expired(&mut state, t1 + Duration::from_secs(25)).is_some());
}

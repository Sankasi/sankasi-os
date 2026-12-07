//! A real wl_pointer.leave must end the native bar's hover, rather than leaving
//! a permanent highlighted launcher on screen.
use sankasi_compositor::{
    state::{CompositorState, OutputConfig, ShellKind},
    wayland_socket::WaylandSocket,
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, value) in &self.0 {
            if let Some(v) = value {
                std::env::set_var(key, v);
            } else {
                std::env::remove_var(key);
            }
        }
    }
}
fn tick(socket: &mut WaylandSocket, state: &mut CompositorState) {
    socket.poll_clients(state).unwrap();
    socket.send_configures(state);
    socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
    std::thread::sleep(Duration::from_millis(10));
}
fn probe_at(state: &CompositorState, x: u32, y: u32) -> Option<[u8; 4]> {
    let pixels = state
        .shell_surfaces
        .values()
        .find(|s| s.kind == ShellKind::TopBar)?
        .client_pixels
        .as_ref()?;
    // Inside the launcher hover fill, outside all nine glyph dots and the ring.
    pixels.pixels[((y * pixels.width + x) * 4) as usize..][..4]
        .try_into()
        .ok()
}
fn probe(state: &CompositorState) -> Option<[u8; 4]> {
    // BL4395 scaled bar from 28→36 px; probe inside the launcher hover fill region.
    probe_at(state, 15, 5)
}
#[test]
fn bl642_real_pointer_leave_fades_the_launcher_back_to_its_idle_pixels() {
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("runtime");
    std::fs::create_dir(&runtime).unwrap();
    let _env = Environment(
        [
            "XDG_RUNTIME_DIR",
            "HOME",
            "XDG_CONFIG_HOME",
            "SANKASI_NO_XWAYLAND",
        ]
        .into_iter()
        .map(|k| (k, sankasi_env::var_os(k)))
        .collect(),
    );
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    std::env::set_var("HOME", root.path());
    std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let output = OutputConfig {
        physical_size: (1280, 720),
        ..Default::default()
    };
    let mut state = CompositorState::new(output.clone());
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    socket.shell_filter_off_for_tests();
    let log = root.path().join("bar.log");
    let mut child = Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    while probe(&state).is_none() {
        tick(&mut socket, &mut state);
        assert!(
            Instant::now() < deadline && child.0.try_wait().unwrap().is_none(),
            "bar must commit: {}",
            std::fs::read_to_string(&log).unwrap()
        );
    }
    for _ in 0..60 {
        tick(&mut socket, &mut state);
    }
    let idle = probe(&state).unwrap();
    let bar = state
        .shell_surfaces
        .values()
        .find(|s| s.kind == ShellKind::TopBar)
        .unwrap()
        .id;
    // BL4395 scaled bar from 28→36 px; pointer enters the launcher icon region.
    socket.send_pointer_to_layer(bar, (0, 0), 28.0, 18.0, None);
    for _ in 0..25 {
        tick(&mut socket, &mut state);
    }
    let highlighted = probe(&state).unwrap();
    assert_ne!(
        highlighted, idle,
        "real pointer enter must paint hover without a second motion"
    );
    socket.send_pointer_motion(500.0, 200.0, None, &state);
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut intermediate = false;
    loop {
        tick(&mut socket, &mut state);
        let p = probe(&state).unwrap();
        intermediate |= p != idle && p != highlighted;
        if p == idle {
            break;
        }
        assert!(Instant::now()<deadline,"wl_pointer.leave must finish the fade, not retain a sticky hover: idle={idle:?} hovered={highlighted:?} current={p:?}");
    }
    assert!(
        intermediate,
        "leave must fade through intermediate rendered pixels"
    );
    for _ in 0..20 {
        tick(&mut socket, &mut state);
        assert_eq!(probe(&state), Some(idle), "completed hover stays idle");
    }
    // Real keyboard focus uses the same clock, and must visibly fade in/out.
    let idle_ring = probe_at(&state, 22, 2).unwrap();
    socket.focus_top_bar();
    assert!(socket.has_top_bar_keyboard());
    for (key, down) in [(125, true), (48, true), (48, false), (125, false)] {
        socket.send_keyboard_key(key, down, None, &mut state);
    }
    let mut focus_frames = std::collections::HashSet::from([idle_ring]);
    for _ in 0..30 {
        tick(&mut socket, &mut state);
        focus_frames.insert(probe_at(&state, 22, 2).unwrap());
    }
    let full_ring = probe_at(&state, 22, 2).unwrap();
    assert_ne!(
        full_ring, idle_ring,
        "Super+B must focus the actual launcher button"
    );
    // BL1279 (later): the keyboard ring is painted instantly (2 px inset, row 2 is its first row), so only the idle and the
    // full-ring pixel may ever appear; hover keeps its fade
    assert_eq!(
        focus_frames,
        std::collections::HashSet::from([idle_ring, full_ring]),
        "keyboard focus paints the ring instantly: {focus_frames:?}"
    );
    socket.send_keyboard_key(1, true, None, &mut state);
    socket.send_keyboard_key(1, false, None, &mut state);
    let mut exit_frames = std::collections::HashSet::from([full_ring]);
    for _ in 0..30 {
        tick(&mut socket, &mut state);
        exit_frames.insert(probe_at(&state, 22, 2).unwrap());
    }
    assert_eq!(
        probe_at(&state, 22, 2),
        Some(idle_ring),
        "Escape/blur clears keyboard emphasis"
    );
    assert_eq!(
        exit_frames,
        std::collections::HashSet::from([full_ring, idle_ring]),
        "BL1307: blur must not paint lingering intermediate keyboard-ring shades"
    );
}

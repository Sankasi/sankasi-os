//! Actual bar process, Wayland keys and committed SHM pixels; no paint mocks.
use sankasi_compositor::{
    state::{ClientBufferPixels, CompositorState, OutputConfig, ShellKind, ShellSurfaceId},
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
struct Runtime(Option<std::ffi::OsString>);
impl Drop for Runtime {
    fn drop(&mut self) {
        match &self.0 {
            Some(v) => std::env::set_var("XDG_RUNTIME_DIR", v),
            None => std::env::remove_var("XDG_RUNTIME_DIR"),
        }
    }
}
fn pump(socket: &mut WaylandSocket, state: &mut CompositorState) {
    socket.poll_clients(state).unwrap();
    socket.sync_window_list(state);
    socket.send_configures(state);
    socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
}
fn key(socket: &mut WaylandSocket, state: &mut CompositorState, code: u32) {
    socket.send_keyboard_key(code, true, None, state);
    socket.send_keyboard_key(code, false, None, state);
}
fn next_frame(
    socket: &mut WaylandSocket,
    state: &mut CompositorState,
    id: ShellSurfaceId,
    old: &[u8],
    watch: (u32, u32),
) -> ClientBufferPixels {
    let start = Instant::now();
    loop {
        pump(socket, state);
        if let Some(p) = state
            .shell_surfaces
            .get(&id)
            .and_then(|s| s.client_pixels.as_ref())
        {
            // Clock/system polls can commit unrelated bar pixels between keys.
            // Read the first change at the focus target, including partial alpha.
            let n = ((watch.1 * p.width + watch.0) * 4) as usize;
            if p.pixels[n..n + 4] != old[n..n + 4] {
                return p.clone();
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "bar did not commit changed pixels"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn rgb(p: &ClientBufferPixels, x: u32, y: u32) -> [u8; 3] {
    let n = ((y * p.width + x) * 4) as usize;
    p.pixels[n..n + 3].try_into().unwrap()
}
fn save(p: &ClientBufferPixels, name: &str, scale: u32) {
    if let Some(dir) = std::env::var_os("SANKASI_BL1279_EVIDENCE") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut pm = tiny_skia::Pixmap::new(p.width, p.height).unwrap();
        pm.data_mut().copy_from_slice(&p.pixels);
        pm.save_png(dir.join(format!("real-bar-{name}-{scale}x.png")))
            .unwrap();
    }
}
#[test]
fn bl1279_real_keyboard_first_frame_has_inset_focus_and_escape_clears_it() {
    for scale in [1u32, 2] {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        let config = root.path().join("config/sankasi");
        let data = root.path().join("data");
        for p in [&runtime, &config, &data] {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(config.join("desktop.json"),r#"{"theme_mode":"dark","reduce_motion":false,"reduce_transparency":true,"pinned_apps":[]}"#).unwrap();
        let _runtime = Runtime(std::env::var_os("XDG_RUNTIME_DIR"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        let output = OutputConfig {
            physical_size: (1280 * scale, 720 * scale),
            scale: scale as f64,
            ..Default::default()
        };
        let mut state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let log = root.path().join("bar.log");
        let mut child = Process(
            Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
                .env("WAYLAND_DISPLAY", socket.socket_path())
                .env("HOME", root.path())
                .env("XDG_RUNTIME_DIR", &runtime)
                .env("XDG_CONFIG_HOME", root.path().join("config"))
                .env("XDG_DATA_HOME", &data)
                .env("XDG_DATA_DIRS", &data)
                .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
                .env("RUST_LOG", "sankasi_top_bar=debug")
                .env("SANKASI_NO_XWAYLAND", "1")
                .stdout(Stdio::null())
                .stderr(std::fs::File::create(&log).unwrap())
                .spawn()
                .unwrap(),
        );
        let layout_path = runtime.join("sankasi/top-bar-layout-sankasi-output-0.json");
        let start = Instant::now();
        let id = loop {
            pump(&mut socket, &mut state);
            if layout_path.exists() {
                if let Some((id, _)) = state.shell_surfaces.iter().find(|(_, s)| {
                    s.kind == ShellKind::TopBar
                        && s.client_pixels
                            .as_ref()
                            .is_some_and(|p| p.width == 1280 * scale && p.height == 28 * scale)
                }) {
                    break *id;
                }
            }
            assert!(
                start.elapsed() < Duration::from_secs(25) && child.0.try_wait().unwrap().is_none(),
                "{}",
                std::fs::read_to_string(&log).unwrap()
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        // Drain registry/seat binding and the initial settings/application scan
        // before attributing a changed SHM frame to the keyboard event.
        let settle = Instant::now();
        while settle.elapsed() < Duration::from_millis(1500) {
            pump(&mut socket, &mut state);
            std::thread::sleep(Duration::from_millis(2));
        }
        let layout: serde_json::Value =
            serde_json::from_slice(&std::fs::read(layout_path).unwrap()).unwrap();
        let grid = layout
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["kind"] == "appgrid")
            .unwrap();
        let x = grid["x"].as_f64().unwrap() as u32;
        let w = grid["w"].as_f64().unwrap() as u32;
        let cx = (x + w / 2) * scale;
        let rest = state.shell_surfaces[&id]
            .client_pixels
            .as_ref()
            .unwrap()
            .clone();
        state.ai_focused_layer = Some(id);
        socket.send_keyboard_key(125, true, None, &mut state);
        key(&mut socket, &mut state, 48);
        socket.send_keyboard_key(125, false, None, &mut state);
        let focused = next_frame(&mut socket, &mut state, id, &rest.pixels, (cx, 3 * scale));
        save(&rest, "rest", scale);
        save(&focused, "focused", scale);
        println!("BL1279 target x={x} w={w} scale={scale}");
        let theme = sankasi_ui::theme::Theme::dark();
        let ring = sankasi_toolkit::controls::focus_ring_outer(&theme);
        let ring_inner = sankasi_toolkit::focus::focus_ring_pair(&theme).map_or(ring, |p| p.1);
        for y in 0..2 * scale {
            assert_eq!(
                rgb(&focused, cx, y),
                rgb(&rest, cx, y),
                "2px empty inset scale={scale}"
            );
        }
        for y in 2 * scale..4 * scale {
            // the outer stroke is the first logical pixel of the ring band, the inner one the second
            let want = if y < 3 * scale { ring } else { ring_inner };
            assert_eq!(
                rgb(&focused, cx, y),
                want,
                "first focus frame must be full-opacity focus_ring scale={scale} y={y}: {}",
                std::fs::read_to_string(&log).unwrap()
            );
        }
        for y in 4 * scale..6 * scale {
            assert_eq!(
                rgb(&focused, cx, y),
                rgb(&rest, cx, y),
                "ring must be exactly 2px thick"
            );
        }
        assert_eq!(
            rgb(&focused, (x + 2) * scale, 2 * scale),
            rgb(&rest, (x + 2) * scale, 2 * scale),
            "rounded corner"
        );
        // Left wraps from the launcher to the far-right Show Desktop button.
        let desktop = layout
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["kind"] == "showdesktop")
            .unwrap();
        let dx = desktop["x"].as_f64().unwrap() as u32;
        let dw = desktop["w"].as_f64().unwrap() as u32;
        let dcx = (dx + dw / 2) * scale;
        key(&mut socket, &mut state, 105);
        let moved = next_frame(
            &mut socket,
            &mut state,
            id,
            &focused.pixels,
            (cx, 3 * scale),
        );
        for y in 2 * scale..4 * scale {
            let want = if y < 3 * scale { ring } else { ring_inner };
            assert_eq!(rgb(&moved, dcx, y), want, "arrow focus paints immediately");
            assert_eq!(
                rgb(&moved, cx, y),
                rgb(&rest, cx, y),
                "previous ring clears immediately"
            );
        }
        save(&moved, "arrow", scale);
        key(&mut socket, &mut state, 1);
        let cleared = next_frame(&mut socket, &mut state, id, &moved.pixels, (dcx, 3 * scale));
        // Keyboard navigation also retargets the tooltip's hover wash. That
        // independent face may remain after Escape; the ring band must equal
        // the same frame's uncovered face rather than the pre-hover baseline.
        let face = rgb(&cleared, dcx, scale);
        for y in 2 * scale..4 * scale {
            assert_eq!(
                rgb(&cleared, dcx, y),
                face,
                "Escape removes the ring above the hover wash"
            );
        }
        for y in 0..6 * scale {
            assert_eq!(
                rgb(&cleared, cx, y),
                rgb(&rest, cx, y),
                "Escape clears ring on first frame"
            );
        }
        println!("BL1279 real SHM scale={scale}: 2px empty inset, 2px full-token band, rounded corner, immediate Escape clear");
        save(&cleared, "cleared", scale);
        socket.send_keyboard_key(125, true, None, &mut state);
        key(&mut socket, &mut state, 48);
        socket.send_keyboard_key(125, false, None, &mut state);
        let refocused = next_frame(
            &mut socket,
            &mut state,
            id,
            &cleared.pixels,
            (cx, 3 * scale),
        );
        // (row 3 is the ring's inner stroke)
        assert_eq!(rgb(&refocused, cx, 3 * scale), ring_inner);
        socket.send_pointer_to_layer(id, (0, 0), 640.0, 14.0, None);
        let pointer = next_frame(
            &mut socket,
            &mut state,
            id,
            &refocused.pixels,
            (cx, 3 * scale),
        );
        for y in 0..6 * scale {
            assert_eq!(
                rgb(&pointer, cx, y),
                rgb(&rest, cx, y),
                "pointer input hides keyboard ring immediately"
            );
        }
        save(&pointer, "pointer", scale);
    }
}

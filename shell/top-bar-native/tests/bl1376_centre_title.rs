//! Real native bar process -> live settings poll -> Wayland SHM pixels.
use sankasi_compositor::{
    backend::Presented,
    state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId},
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
        for (key, old) in &self.0 {
            if let Some(value) = old {
                std::env::set_var(key, value);
            } else {
                std::env::remove_var(key);
            }
        }
    }
}
struct Live {
    child: Process,
    socket: WaylandSocket,
    state: CompositorState,
    root: tempfile::TempDir,
    _env: Environment,
    frames: bool,
}
impl Live {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(
            [
                "HOME",
                "XDG_DATA_HOME",
                "XDG_CONFIG_HOME",
                "XDG_RUNTIME_DIR",
                "SANKASI_NO_XWAYLAND",
            ]
            .into_iter()
            .map(|key| (key, sankasi_env::var_os(key)))
            .collect(),
        );
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
        let apps = root.path().join("data/applications");
        std::fs::create_dir_all(&apps).unwrap();
        for (id, name) in [
            ("alpha", "Alpha".to_string()),
            ("beta", format!("{} Beta", "W".repeat(90))),
        ] {
            std::fs::write(apps.join(format!("org.sankasi.bl1376-{id}.desktop")), format!("[Desktop Entry]\nType=Application\nName={name}\nExec=/bin/true\nIcon=application-x-executable\n")).unwrap();
        }
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(
            root.path().join(".config/sankasi/desktop.json"),
            r#"{"theme_mode":"dark","reduce_motion":false,"theme":{"reduce_motion":false}}"#,
        )
        .unwrap();
        let output = OutputConfig {
            name: "BL1376".into(),
            physical_size: (1920, 720),
            scale: 1.0,
            ..Default::default()
        };
        let mut state = CompositorState::new(output.clone());
        for (id, app) in [(1, "alpha"), (2, "beta")] {
            sankasi_compositor::windows::add_window(
                &mut state,
                sankasi_compositor::state::WindowId(id),
                format!("PRIVATE DOCUMENT {id}"),
                sankasi_compositor::state::Rect {
                    x: 80 + id as i32 * 100,
                    y: 100,
                    width: 400,
                    height: 300,
                },
                format!("sankasi-bl1376-{app}"),
            );
        }
        sankasi_compositor::windows::set_focus(&mut state, None);
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("RUST_LOG", "info")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
        Self {
            child: Process(child),
            socket,
            state,
            root,
            _env: env,
            frames: true,
        }
    }
    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        if self.frames {
            self.socket
                .send_frame_callbacks(Some(Presented::now(0)), &[]);
        }
        assert!(
            self.child.0.try_wait().unwrap().is_none(),
            "bar exited: {}",
            self.log()
        );
    }
    fn log(&self) -> String {
        std::fs::read_to_string(self.root.path().join("bar.log")).unwrap()
    }
    fn wait(&mut self, mut predicate: impl FnMut(&mut Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            self.pump();
            if predicate(self) {
                return;
            }
            assert!(
                Instant::now() < end,
                "native result not observed: {}",
                self.log()
            );
            std::thread::sleep(Duration::from_millis(3));
        }
    }
}

fn title(live: &Live) -> serde_json::Value {
    let value: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(live.root.path().join("run/sankasi/top-bar-layout.json")).unwrap(),
    )
    .unwrap();
    value
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["kind"] == "title")
        .unwrap()
        .clone()
}
fn verify_pixels(live: &Live, bar: ShellSurfaceId, expected: &str, focused: bool) {
    let layout = title(live);
    assert_eq!(
        layout["text"], expected,
        "the committed layout names the actual application, not its private document"
    );
    let (x, w) = (
        layout["x"].as_f64().unwrap() as f32,
        layout["w"].as_f64().unwrap() as f32,
    );
    assert!(w <= 480.0);
    let pixels = live.state.shell_surfaces[&bar]
        .client_pixels
        .as_ref()
        .unwrap();
    let (width, height) = (pixels.width, pixels.height);
    let mut reference = tiny_skia::Pixmap::new(width, height).unwrap();
    let left = x.floor() as u32 - 8;
    let right = (x + w).ceil() as u32 + 8;
    for y in 0..height {
        let offset = ((y * width + left) * 4) as usize;
        let background: [u8; 4] = pixels.pixels[offset..offset + 4].try_into().unwrap();
        for px in left..right {
            let i = ((y * width + px) * 4) as usize;
            reference.data_mut()[i..i + 4].copy_from_slice(&background);
        }
    }
    let theme = sankasi_ui::theme::current_theme();
    let color = theme
        .token(if focused {
            "text_primary"
        } else {
            "text_muted"
        })
        .unwrap();
    let mut text = sankasi_top_bar_native::text::TextRenderer::new(13.0);
    text.metrics = cosmic_text::Metrics::new(13.0, 20.0);
    let shaped = text.shape_line_weight(expected, cosmic_text::Weight::SEMIBOLD);
    text.draw_buffer_scaled(&mut reference, &shaped, x.round() as i32, 18, color, 1.0);
    let mut ink = 0;
    for y in 0..height {
        let (a, b) = (
            ((y * width + left) * 4) as usize,
            ((y * width + right) * 4) as usize,
        );
        assert!(
            &pixels.pixels[a..b] == &reference.data()[a..b],
            "first committed title mismatch: text={expected:?} row={y} x={x} w={w} height={height}"
        );
        ink += shaped.layout_runs().map(|r| r.glyphs.len()).sum::<usize>();
    }
    assert!(ink > 0);
    let directory = std::env::temp_dir().join("sankasi-bl1376-centre-title");
    std::fs::create_dir_all(&directory).unwrap();
    let mut image = tiny_skia::Pixmap::new(width, height).unwrap();
    image.data_mut().copy_from_slice(&pixels.pixels);
    image
        .save_png(directory.join(if !focused {
            "idle.png"
        } else if expected.starts_with("Alpha") {
            "alpha.png"
        } else {
            "ellipsis.png"
        }))
        .unwrap();
}
#[test]
fn bl1376_real_focus_changes_publish_the_new_title_in_the_first_bar_buffer() {
    let mut live = Live::new();
    let mut bar = None;
    live.wait(|live| {
        bar = live
            .state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            .map(|s| s.id);
        bar.is_some()
    });
    let bar = bar.unwrap();
    let ready = Instant::now() + Duration::from_millis(500);
    while Instant::now() < ready {
        live.pump();
        std::thread::sleep(Duration::from_millis(3));
    }
    verify_pixels(&live, bar, "Sankasi OS", false);
    // No presentation callbacks are supplied during focus changes. The event's
    // committed Done must request its own next frame, without waiting for a timer.
    live.frames = false;
    let name = format!("{} Beta — Sankasi OS", "W".repeat(90));
    let mut shaper = sankasi_top_bar_native::text::TextRenderer::new(13.0);
    let beta = name
        .char_indices()
        .map(|(i, _)| format!("{}…", &name[..i]))
        .filter(|s| shaper.measure_headline(s) <= 480.0)
        .last()
        .unwrap();
    for (focused, expected) in [
        (Some(1), "Alpha — Sankasi OS".to_string()),
        (Some(2), beta),
        (None, "Sankasi OS".to_string()),
    ] {
        // Drain commits queued before this focus notification. No presentation
        // callbacks are released, and the next actual buffer must be current.
        let mut previous = live.state.shell_surfaces[&bar].buffer_seq;
        let mut quiet = Instant::now();
        live.wait(|live| {
            let current = live.state.shell_surfaces[&bar].buffer_seq;
            if current != previous {
                previous = current;
                quiet = Instant::now();
            }
            quiet.elapsed() >= Duration::from_millis(200)
        });
        let before = live.state.shell_surfaces[&bar].buffer_seq;
        sankasi_compositor::windows::set_focus(
            &mut live.state,
            focused.map(sankasi_compositor::state::WindowId),
        );
        live.socket.sync_window_list(&live.state);
        live.wait(|live| live.state.shell_surfaces[&bar].buffer_seq > before);
        verify_pixels(&live, bar, &expected, focused.is_some());
    }
}

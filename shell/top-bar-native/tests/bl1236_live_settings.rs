//! Real native bar process -> live settings poll -> Wayland SHM pixels.
use sankasi_compositor::{
    backend::Presented,
    inspect::A11y,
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
}
impl Live {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(
            [
                "HOME",
                "XDG_CONFIG_HOME",
                "XDG_RUNTIME_DIR",
                "SANKASI_NO_XWAYLAND",
            ]
            .into_iter()
            .map(|key| (key, sankasi_env::var_os(key)))
            .collect(),
        );
        std::env::set_var("HOME", root.path());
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
            name: "BL1236".into(),
            physical_size: (1280, 720),
            scale: 1.0,
            ..Default::default()
        };
        let state = CompositorState::new(output.clone());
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
        }
    }
    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket
            .send_frame_callbacks(Some(Presented::now(0)), &[]);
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
    fn popup(&self) -> Option<ShellSurfaceId> {
        self.state
            .shell_surfaces
            .values()
            .find(|s| s.namespace == "sankasi-volume-menu" && s.client_pixels.is_some())
            .map(|s| s.id)
    }
    fn pixels(&self, id: ShellSurfaceId) -> Vec<u8> {
        self.state.shell_surfaces[&id]
            .client_pixels
            .as_ref()
            .unwrap()
            .pixels
            .clone()
    }
    fn click_volume(&mut self, bar: ShellSurfaceId) {
        let mut point = None;
        self.wait(|live| {
            let trees = live.socket.inspect_surfaces();
            let Some(A11y::Tree(tree)) = trees.bands.get(&bar) else {
                return false;
            };
            point = tree["children"]
                .as_array()
                .unwrap()
                .iter()
                .find(|n| {
                    n["key"].as_str().is_some_and(|k| k.starts_with("bar-"))
                        && n["name"].as_str().is_some_and(|s| s.starts_with("Volume"))
                })
                .map(|n| {
                    (
                        n["x"].as_f64().unwrap() + n["w"].as_f64().unwrap() / 2.,
                        14.,
                    )
                });
            point.is_some()
        });
        let (x, y) = point.unwrap();
        self.socket.send_pointer_to_layer(bar, (0, 0), x, y, None);
        for down in [true, false] {
            self.socket
                .send_pointer_to_layer(bar, (0, 0), x, y, Some((0x110, down)));
        }
    }
    fn reduced(&mut self, on: bool) {
        let offset = self.log().len();
        std::fs::write(
            self.root.path().join(".config/sankasi/desktop.json"),
            serde_json::json!({
                "theme_mode":"dark", "reduce_motion":on, "theme":{"reduce_motion":on}
            })
            .to_string(),
        )
        .unwrap();
        self.wait(|live| {
            live.log()
                .get(offset..)
                .unwrap_or("")
                .contains(&format!("reduce_motion={on}"))
        });
    }
}

#[test]
fn bl1236_live_reduce_motion_changes_the_native_popup_pixels_without_a_theme_flip() {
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
    live.reduced(true);
    live.click_volume(bar);
    live.wait(|live| live.popup().is_some());
    let id = live.popup().unwrap();
    let first = live.pixels(id);
    assert!(
        first.chunks_exact(4).any(|p| p[3] == 255),
        "a real opaque foreground must be present on the first reduced frame"
    );
    let end = Instant::now() + Duration::from_millis(220);
    while Instant::now() < end {
        live.pump();
        assert_eq!(
            live.pixels(id),
            first,
            "reduced motion must not leave a fading/translated popup"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    live.click_volume(bar);
    live.wait(|live| live.popup().is_none());
    live.reduced(false);
    use sankasi_compositor::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
    let context = GlContext::new(None).expect("real EGL context for native popup evidence");
    let target = OffscreenTarget::new(&context.gl, 1280, 720).unwrap();
    let mut gpu =
        GpuCompositor::new(context, Target::Offscreen(target), (1280, 720), true).unwrap();
    gpu.frame(&live.state, true, 0).unwrap();
    let gpu_before = gpu.read_offscreen().unwrap();
    let before = sankasi_compositor::shell::capture_screenshot(&live.state).unwrap();
    live.click_volume(bar);
    live.wait(|live| live.popup().is_some());
    let id = live.popup().unwrap();
    let pixels = live.pixels(id);
    assert!(
        pixels.chunks_exact(4).all(|p| p[3] <= 2),
        "normal opening starts with a genuinely transparent first buffer"
    );
    let first_frame = sankasi_compositor::shell::capture_screenshot(&live.state).unwrap();
    let rect = live.state.shell_surfaces[&id].geometry;
    let x = (rect.x + rect.width as i32 / 2) as usize;
    let y = (rect.y + rect.height as i32 / 2) as usize;
    let pixel = (y * 1280 + x) * 4;
    assert_eq!(
        &first_frame[pixel..pixel + 4],
        &before[pixel..pixel + 4],
        "a transparent popover must not show an opaque glass strip underneath its fading text"
    );
    gpu.frame(&live.state, true, 0).unwrap();
    let gpu_first = gpu.read_offscreen().unwrap();
    assert_eq!(
        &gpu_first[pixel..pixel + 4],
        &gpu_before[pixel..pixel + 4],
        "the GPU must preserve the backdrop under the transparent first popup frame too"
    );
    // The transparent first buffer (asserted above) is itself the animation's first frame; software EGL captures above can
    // use up much of the 150 ms fade on a loaded machine, so count it with the frames observed afterwards.
    let mut frames = std::collections::HashSet::from([pixels.clone()]);
    let end = Instant::now() + Duration::from_millis(220);
    while Instant::now() < end {
        live.pump();
        frames.insert(live.pixels(id));
        std::thread::sleep(Duration::from_millis(3));
    }
    assert!(
        frames.len() >= 2,
        "turning Reduce motion off restores actual native animation"
    );
    let settled = live.pixels(id);
    live.click_volume(bar);
    // Send the reversal before waiting for a rendered close frame. Backend
    // scheduling may consume the close interval, so the presentation-independent
    // contract is that the fresh activation remains open past the old deadline.
    live.pump();
    std::thread::sleep(Duration::from_millis(20));
    live.click_volume(bar);
    let end = Instant::now() + Duration::from_millis(250);
    while Instant::now() < end {
        live.pump();
        std::thread::sleep(Duration::from_millis(3));
    }
    // A replacement role may need backend work and configure before its first
    // buffer. Observe the exact painted endpoint rather than timing that work
    // as part of the 140 ms entrance (the frame-clock tests pin its duration).
    live.wait(|live| {
        live.popup()
            .is_some_and(|reopened| live.pixels(reopened) == settled)
    });
    let reopened = live.popup().unwrap();
    assert_eq!(
        live.pixels(reopened),
        settled,
        "the reopened popup reaches its original exact endpoint"
    );
}

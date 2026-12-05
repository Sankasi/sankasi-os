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
            name: "BL1307".into(),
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
    #[track_caller]
    fn wait(&mut self, mut predicate: impl FnMut(&mut Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            self.pump();
            if predicate(self) {
                return;
            }
            assert!(
                Instant::now() < end,
                "native result not observed at {}: {}",
                std::panic::Location::caller(),
                self.log()
            );
            std::thread::sleep(Duration::from_millis(3));
        }
    }
}

fn sample(live: &Live, bar: ShellSurfaceId) -> [u8; 4] {
    let pixels = live.state.shell_surfaces[&bar]
        .client_pixels
        .as_ref()
        .unwrap();
    // BL1279/BL1283: the 2 px focus ring starts 2 px inside the button, so sample row 2 (row 1 is never ring)
        pixels.pixels[((2 * pixels.width + 22) * 4) as usize..][..4]
        .try_into()
        .unwrap()
}
fn settle(live: &mut Live) {
    let end = Instant::now() + Duration::from_millis(220);
    while Instant::now() < end {
        live.pump();
        std::thread::sleep(Duration::from_millis(3));
    }
}
fn key(live: &mut Live, code: u32, down: bool) {
    live.socket
        .send_keyboard_key(code, down, None, &mut live.state);
}
fn focus(live: &mut Live, bar: ShellSurfaceId, idle: [u8; 4]) {
    live.socket.focus_top_bar();
    for (code, down) in [(125, true), (48, true), (48, false), (125, false)] {
        key(live, code, down);
    }
    // BL1279: the bar paints its keyboard ring with the focus_ring token itself (not the contrast-adjusted shared colour)
    let color = sankasi_toolkit::controls::focus_ring_outer(&sankasi_ui::theme::Theme::dark());
    let ring = [color[0], color[1], color[2], 255];
    let end = Instant::now() + Duration::from_secs(5);
    while sample(live, bar) != ring {
        live.pump();
        if Instant::now() > end {
            let px = live.state.shell_surfaces[&bar].client_pixels.as_ref().unwrap();
            let col: Vec<_> = (0..8).map(|y| { let i = ((y * px.width + 22) * 4) as usize; [px.pixels[i], px.pixels[i+1], px.pixels[i+2], px.pixels[i+3]] }).collect();
            panic!("focus ring not painted: want {ring:?}, column x=22 rows 0..8 = {col:?}");
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    assert_ne!(ring, idle);
    settle(live);
    assert_eq!(
        sample(live, bar),
        ring,
        "keyboard focus persists through idle redraws"
    );
}
#[test]
fn bl1307_real_bar_ring_ends_on_pointer_motion_and_blur_without_a_lingering_fade() {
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
    let initial = sample(&live, bar);
    live.socket
        .send_pointer_to_layer(bar, (0, 0), 22.0, 14.0, None);
    live.wait(|live| sample(live, bar) != initial);
    let mut idle = sample(&live, bar);
    let mut unchanged_since = Instant::now();
    live.wait(|live| {
        let current = sample(live, bar);
        if current != idle {
            idle = current;
            unchanged_since = Instant::now();
        }
        unchanged_since.elapsed() >= Duration::from_millis(250)
    });
    focus(&mut live, bar, idle);
    let before = live.state.shell_surfaces[&bar].buffer_seq;
    // Even motion at the same position ends keyboard-only emphasis.
    live.socket
        .send_pointer_to_layer(bar, (0, 0), 22.0, 14.0, None);
    let color = sankasi_toolkit::controls::focus_ring_outer(&sankasi_ui::theme::Theme::dark());
    let ring = [color[0], color[1], color[2], 255];
    live.wait(|live| {
        live.state.shell_surfaces[&bar].buffer_seq > before && sample(live, bar) != ring
    });
    assert_eq!(
        sample(&live, bar),
        idle,
        "the first changed ring pixels after pointer input must be the exact pointer-only state"
    );
    settle(&mut live);
    assert_eq!(
        sample(&live, bar),
        idle,
        "pointer input cannot recreate the ring"
    );
    focus(&mut live, bar, idle);
    let before = live.state.shell_surfaces[&bar].buffer_seq;
    live.socket.unfocus_top_bar(&mut live.state);
    live.wait(|live| {
        live.state.shell_surfaces[&bar].buffer_seq > before && sample(live, bar) != ring
    });
    assert_eq!(
        sample(&live, bar),
        idle,
        "blur must clear the ring without an intermediate fade"
    );
    settle(&mut live);
    assert_eq!(sample(&live, bar), idle);
    popup_pointer_modality(&mut live, bar);
}

fn popup_pointer_modality(live: &mut Live, bar: ShellSurfaceId) {
    // The popup's ring is a static control state; reduced motion removes entry
    // animation from the image comparison while the normal-motion bar case above
    // independently rejects lingering ring fades.
    let offset = live.log().len();
    std::fs::write(
        live.root.path().join(".config/sankasi/desktop.json"),
        r#"{"theme_mode":"dark","reduce_motion":true,"theme":{"reduce_motion":true}}"#,
    )
    .unwrap();
    live.wait(|live| live.log()[offset..].contains("reduce_motion=true"));
    let mut point = None;
    live.wait(|live| {
        let surfaces = live.socket.inspect_surfaces();
        let Some(A11y::Tree(tree)) = surfaces.bands.get(&bar) else {
            return false;
        };
        point = tree["children"]
            .as_array()
            .unwrap()
            .iter()
            .find(|node| node["name"] == "Control Center")
            .map(|node| {
                (
                    node["x"].as_f64().unwrap() + node["w"].as_f64().unwrap() / 2.0,
                    14.0,
                )
            });
        point.is_some()
    });
    let (x, y) = point.unwrap();
    for button in [None, Some((0x110, true)), Some((0x110, false))] {
        live.socket.send_pointer_to_layer(bar, (0, 0), x, y, button);
    }
    let mut popup = None;
    live.wait(|live| {
        popup = live
            .state
            .shell_surfaces
            .values()
            .find(|surface| {
                surface.namespace == "sankasi-control-centre" && surface.client_pixels.is_some()
            })
            .map(|surface| surface.id);
        popup.is_some()
    });
    let popup = popup.unwrap();
    let pixels = |live: &Live| {
        live.state.shell_surfaces[&popup]
            .client_pixels
            .as_ref()
            .unwrap()
            .pixels
            .clone()
    };
    let pointer_only = pixels(live);
    for _ in 0..4 {
        key(live, 108, true);
        key(live, 108, false);
    }
    live.wait(|live| pixels(live) != pointer_only);
    settle(live);
    let keyboard = pixels(live);
    assert_ne!(
        keyboard, pointer_only,
        "actual popup keyboard navigation paints a ring"
    );
    let before = live.state.shell_surfaces[&popup].buffer_seq;
    let bounds = live.state.shell_surfaces[&popup].geometry;
    live.socket.send_pointer_to_layer(
        popup,
        (bounds.x, bounds.y),
        bounds.x as f64 + 100.0,
        bounds.y as f64 + 300.0,
        None,
    );
    live.wait(|live| {
        live.state.shell_surfaces[&popup].buffer_seq > before && pixels(live) != keyboard
    });
    assert_eq!(
        pixels(live),
        pointer_only,
        "popup motion removes keyboard styling without changing its selected value"
    );
    key(live, 108, true);
    key(live, 108, false);
    live.wait(|live| pixels(live) != pointer_only);
    assert_ne!(
        pixels(live),
        pointer_only,
        "fresh keyboard navigation restores the popup ring"
    );
}

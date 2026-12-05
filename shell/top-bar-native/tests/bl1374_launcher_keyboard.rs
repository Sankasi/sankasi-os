//! BL1374: real keyboard events through a native launcher process to SHM pixels.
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
                "XDG_DATA_HOME",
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
            r#"{"theme_mode":"dark","reduce_motion":true,"theme":{"reduce_motion":true}}"#,
        )
        .unwrap();
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
        let apps = root.path().join("data/applications");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(apps.join("bl1374.desktop"),"[Desktop Entry]\nType=Application\nName=BL1374 Fixture\nExec=true\nCategories=System;\n").unwrap();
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

fn key(live: &mut Live, code: u32, pressed: bool) {
    live.socket
        .send_keyboard_key(code, pressed, None, &mut live.state);
}
fn press(live: &mut Live, code: u32) {
    key(live, code, true);
    key(live, code, false);
}
fn header(live: &Live, id: ShellSurfaceId) -> Vec<u8> {
    let p = live.state.shell_surfaces[&id]
        .client_pixels
        .as_ref()
        .unwrap();
    (20..44)
        .flat_map(|y| {
            p.pixels[((y * p.width + p.width - 190) * 4) as usize
                ..((y * p.width + p.width - 20) * 4) as usize]
                .iter()
                .copied()
        })
        .collect()
}
fn settle(live: &mut Live) {
    let end = Instant::now() + Duration::from_millis(180);
    while Instant::now() < end {
        live.pump();
        std::thread::sleep(Duration::from_millis(3));
    }
}
#[test]
fn bl1374_launcher_real_tab_cycle_reverses_and_keyboard_opens_tile_actions() {
    let mut live = Live::new();
    live.wait(|live| {
        live.state
            .shell_surfaces
            .values()
            .any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
    });
    let bar = live
        .state
        .shell_surfaces
        .values()
        .find(|s| s.kind == ShellKind::TopBar)
        .unwrap()
        .id;
    // Use the real launcher trigger's accessible rectangle.
    let mut point = None;
    live.wait(|live| {
        if let Some(A11y::Tree(tree)) = live.socket.inspect_surfaces().bands.get(&bar) {
            point = tree["children"]
                .as_array()
                .unwrap()
                .iter()
                .find(|n| n["name"] == "Apps")
                .map(|n| {
                    (
                        n["x"].as_f64().unwrap() + n["w"].as_f64().unwrap() / 2.0,
                        14.0,
                    )
                });
        }
        point.is_some()
    });
    let (x, y) = point.unwrap();
    for b in [None, Some((0x110, true)), Some((0x110, false))] {
        live.socket.send_pointer_to_layer(bar, (0, 0), x, y, b);
    }
    let mut popup = None;
    live.wait(|live| {
        popup = live
            .state
            .shell_surfaces
            .values()
            .find(|s| s.namespace == "sankasi-launcher" && s.client_pixels.is_some())
            .map(|s| s.id);
        popup.is_some()
    });
    let popup = popup.unwrap();
    settle(&mut live);
    let mut frames = vec![header(&live, popup)];
    save(&live, popup, "all");
    for _ in 1..8 {
        let before = header(&live, popup);
        press(&mut live, 15);
        live.wait(|live| header(live, popup) != before);
        settle(&mut live);
        frames.push(header(&live, popup));
    }
    assert!(
        frames
            .iter()
            .enumerate()
            .all(|(i, p)| !frames[..i].contains(p)),
        "each real tab label is distinct"
    );
    save(&live, popup, "last-tab");
    key(&mut live, 42, true);
    for expected in frames.iter().rev().skip(1) {
        press(&mut live, 15);
        live.wait(|live| header(live, popup) == *expected);
    }
    key(&mut live, 42, false);
    // Wait for actual commits, rather than a fixed delay while SVG/font work is pending.
    let all_pixels = live.state.shell_surfaces[&popup]
        .client_pixels
        .as_ref()
        .unwrap()
        .pixels
        .clone();
    key(&mut live, 42, true);
    press(&mut live, 68);
    key(&mut live, 42, false);
    live.wait(|live| {
        live.state.shell_surfaces[&popup]
            .client_pixels
            .as_ref()
            .unwrap()
            .pixels
            != all_pixels
    });
    let before = live.state.shell_surfaces[&popup]
        .client_pixels
        .as_ref()
        .unwrap()
        .pixels
        .clone();
    press(&mut live, 108);
    live.wait(|live| {
        live.state.shell_surfaces[&popup]
            .client_pixels
            .as_ref()
            .unwrap()
            .pixels
            != before
    });
    press(&mut live, 103);
    live.wait(|live| {
        live.state.shell_surfaces[&popup]
            .client_pixels
            .as_ref()
            .unwrap()
            .pixels
            == before
    });
    save(&live, popup, "keyboard-menu");
    for _ in 0..2 {
        let old = live.state.shell_surfaces[&popup]
            .client_pixels
            .as_ref()
            .unwrap()
            .pixels
            .clone();
        press(&mut live, 108);
        live.wait(|live| {
            live.state.shell_surfaces[&popup]
                .client_pixels
                .as_ref()
                .unwrap()
                .pixels
                != old
        });
    }
    let menu = live.state.shell_surfaces[&popup]
        .client_pixels
        .as_ref()
        .unwrap()
        .pixels
        .clone();
    press(&mut live, 28);
    live.wait(|live| {
        live.state.shell_surfaces[&popup]
            .client_pixels
            .as_ref()
            .unwrap()
            .pixels
            != menu
    });
    save(&live, popup, "keyboard-app-info");
}

fn save(live: &Live, id: ShellSurfaceId, name: &str) {
    let p = live.state.shell_surfaces[&id]
        .client_pixels
        .as_ref()
        .unwrap();
    let root = std::env::temp_dir().join("bl1374-launcher");
    std::fs::create_dir_all(&root).unwrap();
    tiny_skia::Pixmap::from_vec(
        p.pixels.clone(),
        tiny_skia::IntSize::from_wh(p.width, p.height).unwrap(),
    )
    .unwrap()
    .save_png(root.join(format!("{name}.png")))
    .unwrap();
}

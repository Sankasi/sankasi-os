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
            r#"{"theme_mode":"dark","reduce_motion":true,"theme":{"reduce_motion":true}}"#,
        )
        .unwrap();
        let bin = root.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let wpctl = bin.join("wpctl");
        std::fs::write(
            &wpctl,
            r#"#!/bin/sh
case "$1" in
  get-volume) echo 'Volume: 0.50';;
  status)
    current=42
    [ ! -f "$BL1291_CURRENT" ] || current=$(cat "$BL1291_CURRENT")
    echo 'Audio'
    echo '├─ Sinks:'
    if [ "$current" = 42 ]; then
      echo '* 42. Built-in speakers [vol: 0.50]'
      echo '  85. USB headphones [vol: 0.50]'
    else
      echo '  42. Built-in speakers [vol: 0.50]'
      echo '* 85. USB headphones [vol: 0.50]'
    fi
    echo '├─ Sources:';;
  set-default) echo "$2" > "$BL1291_CURRENT"; echo "$2" >> "$BL1291_CALLS";;
  *) exit 0;;
esac
"#,
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&wpctl, std::fs::Permissions::from_mode(0o755)).unwrap();
        let child_path = format!(
            "{}:{}",
            bin.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let output = OutputConfig {
            name: "BL1291".into(),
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
            .env("PATH", child_path)
            .env("BL1291_CURRENT", root.path().join("current"))
            .env("BL1291_CALLS", root.path().join("calls"))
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
    fn click_cc(&mut self, bar: ShellSurfaceId) {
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
                        && n["name"].as_str().is_some_and(|s| s == "Control Center")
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
}

#[test]
fn bl1291_real_quick_settings_selects_pipewire_outputs_by_keyboard_and_chooser() {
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
    live.click_cc(bar.unwrap());
    live.wait(|live| {
        live.state
            .shell_surfaces
            .values()
            .any(|s| s.namespace == "sankasi-control-centre" && s.client_pixels.is_some())
    });
    let quick = live
        .state
        .shell_surfaces
        .values()
        .find(|s| s.namespace == "sankasi-control-centre")
        .unwrap()
        .id;
    let image = live.pixels(quick);
    assert!(
        image.len() >= 340 * 460 * 4,
        "the added sections must have real painted space"
    );
    // Actual native key dispatch: down through the tile grid, brightness and volume to output.
    let key = |live: &mut Live, code| {
        for down in [true, false] {
            live.socket
                .send_keyboard_key(code, down, None, &mut live.state);
        }
        live.pump();
    };
    // focus starts on tile 0 and walks 0,1,2,3,5 (grid), brightness, volume, then the output selector: seven presses
    for _ in 0..7 {
        key(&mut live, 108);
    }
    key(&mut live, 106);
    live.wait(|live| {
        std::fs::read_to_string(live.root.path().join("calls")).unwrap_or_default() == "85\n"
    });
    key(&mut live, 105);
    live.wait(|live| {
        std::fs::read_to_string(live.root.path().join("calls")).unwrap_or_default() == "85\n42\n"
    });
    key(&mut live, 28);
    live.wait(|live| live.popup().is_some());
    let picker = live.popup().unwrap();
    let rect = live.state.shell_surfaces[&picker].geometry;
    // Real VolumeMenu output rows: title, slider, value, Output Device heading, then two sinks.
    let (x, y) = (rect.x as f64 + 50.0, rect.y as f64 + 170.0);
    for button in [None, Some((0x110, true)), Some((0x110, false))] {
        live.socket
            .send_pointer_to_layer(picker, (rect.x, rect.y), x, y, button);
    }
    live.wait(|live| {
        std::fs::read_to_string(live.root.path().join("calls")).unwrap_or_default()
            == "85\n42\n85\n"
    });
    assert_eq!(
        std::fs::read_to_string(live.root.path().join("current")).unwrap(),
        "85\n"
    );
    // The selector's actual pointer hit region opens the same device chooser.
    key(&mut live, 1);
    live.wait(|live| live.popup().is_none());
    live.click_cc(bar.unwrap());
    live.wait(|live| {
        live.state
            .shell_surfaces
            .values()
            .any(|s| s.namespace == "sankasi-control-centre" && s.client_pixels.is_some())
    });
    let quick = live
        .state
        .shell_surfaces
        .values()
        .find(|s| s.namespace == "sankasi-control-centre")
        .unwrap();
    let (id, rect) = (quick.id, quick.geometry);
    // Output row (control_center::layout_with, BL1385): three 36px toggle rows and two 60px tile rows on a 12px pad and 8px gap,
    // two 52px slider groups, then the 52px selector at y=400..452: its centre is 426.
    for button in [None, Some((0x110, true)), Some((0x110, false))] {
        live.socket.send_pointer_to_layer(
            id,
            (rect.x, rect.y),
            rect.x as f64 + 100.0,
            rect.y as f64 + 426.0,
            button,
        );
    }
    live.wait(|live| live.popup().is_some());
}

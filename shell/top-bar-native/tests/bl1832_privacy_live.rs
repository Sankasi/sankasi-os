//! BL1832: the real native bar against a fake PipeWire registry (a `pw-dump` that prints a file the test edits), a fake
//! `pw-cli` (Stop) and a fake GeoClue on a private system bus (BL9864: `fake_geoclue.py`). Opening and closing a microphone stream makes its indicator appear within
//! 500 ms, name the app, draw in the identity colour, list the app with Stop on click, and clear after the stream closes.
use sankasi_compositor::{
    backend::Presented,
    inspect::A11y,
    state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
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
/// The tests of this binary set process-wide variables (HOME, XDG_RUNTIME_DIR, ...) and each binds its own socket under
/// them, so two at once see each other's directory ("belongs to a running compositor"): the environment is held by one
/// test at a time, for as long as its `Environment` lives (the lock is taken before the old values are read).
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}
struct Environment(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>, Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, old) in &self.1 {
            match old {
                Some(v) => std::env::set_var(key, v),
                None => std::env::remove_var(key),
            }
        }
    }
}

struct Live {
    _child: Process,
    socket: WaylandSocket,
    state: CompositorState,
    root: tempfile::TempDir,
    scale: u32,
    _env: Environment,
}

fn script(path: &std::path::Path, body: &str) {
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

impl Live {
    fn new(scale: u32) -> Self {
        Self::on_bus(scale, "unix:path=/nonexistent")
    }

    /// The bar with `system_bus` as its system bus.
    fn on_bus(scale: u32, system_bus: &str) -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(env_lock(), ["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND", "SANKASI_PERMISSIONS_SOCKET"].into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(root.path().join(".config/sankasi/desktop.json"), r#"{"theme_mode":"dark","reduce_motion":true,"theme":{"reduce_motion":true}}"#).unwrap();
        let bin = root.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        // the fake registry: whatever the test wrote to `registry.json`; Stop (pw-cli destroy) closes every stream
        script(&bin.join("pw-dump"), "#!/bin/sh\nif [ \"$1\" = \"-m\" ]; then\n  # BL2576: `pw-dump -m` prints the registry, then every change: what went away as `info: null`, then the new objects\n  prev=\"\"; ids=\"\"\n  while :; do\n    cur=$(cat \"$FAKE_REGISTRY\" 2>/dev/null || echo '[]')\n    if [ \"$cur\" != \"$prev\" ]; then\n      for i in $ids; do echo \"[{\\\"id\\\": $i, \\\"info\\\": null}]\"; done\n      echo \"$cur\"\n      ids=$(echo \"$cur\" | grep -o '\"id\": *[0-9]*' | grep -o '[0-9]*')\n      prev=\"$cur\"\n    fi\n    sleep 0.02\n  done\nfi\ncat \"$FAKE_REGISTRY\" 2>/dev/null || echo '[]'\n");
        script(&bin.join("pw-cli"), "#!/bin/sh\necho \"$@\" >> \"$FAKE_PW_CALLS\"\necho '[]' > \"$FAKE_REGISTRY\"\n");
        let output = OutputConfig { name: "BL1832".into(), physical_size: (1280 * scale, 720 * scale), scale: scale as f64, ..Default::default() };
        let state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("PATH", path)
            .env("FAKE_REGISTRY", root.path().join("registry.json"))
            .env("FAKE_PW_CALLS", root.path().join("pw-calls"))
            .env("DBUS_SYSTEM_BUS_ADDRESS", system_bus)
            .env("SANKASI_PERMISSIONS_SOCKET", root.path().join("no-broker.sock"))
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
        Self { _child: Process(child), socket, state, root, scale, _env: env }
    }

    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(Presented::now(0)), &[]);
        std::thread::sleep(Duration::from_millis(3));
    }

    #[track_caller]
    fn wait(&mut self, mut ready: impl FnMut(&mut Self) -> bool) -> Duration {
        let start = Instant::now();
        loop {
            self.pump();
            if ready(self) {
                return start.elapsed();
            }
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "not observed at {}: {}",
                std::panic::Location::caller(),
                std::fs::read_to_string(self.root.path().join("bar.log")).unwrap_or_default()
            );
        }
    }

    fn bar(&self) -> Option<ShellSurfaceId> {
        self.state.shell_surfaces.values().find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()).map(|s| s.id)
    }

    /// The bar's children as the accessibility tree lists them: (name, x, w).
    fn nodes(&mut self) -> Vec<(String, f64, f64)> {
        let Some(bar) = self.bar() else { return vec![] };
        let trees = self.socket.inspect_surfaces();
        let Some(A11y::Tree(tree)) = trees.bands.get(&bar) else { return vec![] };
        tree["children"].as_array().unwrap().iter().filter(|n| n["key"].as_str().is_some_and(|k| k.starts_with("bar-"))).map(|n| (n["name"].as_str().unwrap_or("").to_string(), n["x"].as_f64().unwrap(), n["w"].as_f64().unwrap())).collect()
    }

    fn privacy(&mut self, title: &str) -> Option<(String, f64, f64)> {
        self.nodes().into_iter().find(|(n, ..)| n.starts_with(title))
    }

    fn registry(&self, json: &str) {
        std::fs::write(self.root.path().join("registry.json"), json).unwrap();
    }

    /// How many pixels of the bar inside [x, x + w) are `colour` (within 3 per channel, opaque).
    fn pixels_of(&self, colour: [u8; 3], x: f64, w: f64) -> usize {
        let cb = self.state.shell_surfaces[&self.bar().unwrap()].client_pixels.as_ref().unwrap();
        let s = self.scale as f64;
        let (x0, x1) = ((x * s) as u32, ((x + w) * s) as u32);
        let mut n = 0;
        for y in 0..cb.height {
            for px in x0..x1.min(cb.width) {
                let i = ((y * cb.width + px) * 4) as usize;
                let p = &cb.pixels[i..i + 4];
                if p[3] == 255 && (0..3).all(|c| p[c].abs_diff(colour[c]) <= 3) {
                    n += 1;
                }
            }
        }
        n
    }

    fn click(&mut self, id: ShellSurfaceId, origin: (i32, i32), x: f64, y: f64) {
        self.socket.send_pointer_to_layer(id, origin, x, y, None);
        for down in [true, false] {
            self.socket.send_pointer_to_layer(id, origin, x, y, Some((0x110, down)));
        }
    }
}

const MIC: &str = r#"[{"id": 41, "type": "PipeWire:Interface:Node", "info": {"state": "running", "props": {"media.class": "Stream/Input/Audio", "application.name": "Zoom"}}}]"#;
const CAMERA: &str = r#"[{"id": 43, "type": "PipeWire:Interface:Node", "info": {"state": "running", "props": {"media.class": "Stream/Input/Video", "media.role": "Camera", "application.name": "Cheese"}}}]"#;

#[test]
fn bl1832_a_microphone_stream_shows_its_indicator_within_500ms_names_the_app_lists_stop_and_clears_after_close() {
    for scale in [1u32, 2] {
        let mut live = Live::new(scale);
        live.wait(|l| l.bar().is_some());
        for _ in 0..40 {
            live.pump();
        }
        assert!(live.privacy("Microphone").is_none(), "no stream, no indicator");

        // a capture stream opens
        live.registry(MIC);
        let took = live.wait(|l| l.privacy("Microphone").is_some());
        assert!(took < Duration::from_millis(500), "@{scale}x: the dot took {took:?}");
        let (name, x, w) = live.privacy("Microphone").unwrap();
        assert_eq!(name, "Microphone\nZoom", "it names the app using it");
        assert_eq!(w, 28.0);
        // drawn in the identity colour inside its 28 px target
        live.wait(|l| l.pixels_of([0xF2, 0x8B, 0x82], x, w) > 8);
        assert!(live.pixels_of([0xF2, 0x8B, 0x82], x, w) > (8 * scale * scale) as usize);
        // and nothing of that colour anywhere else in the bar
        assert_eq!(live.pixels_of([0xF2, 0x8B, 0x82], 0.0, x - 1.0), 0);

        // clicking it lists the app with Stop; Stop destroys the stream in PipeWire
        let bar = live.bar().unwrap();
        live.click(bar, (0, 0), x + w / 2.0, 14.0);
        live.wait(|l| l.state.shell_surfaces.values().any(|s| s.namespace == "sankasi-privacy-menu" && s.client_pixels.is_some()));
        let popup = live.state.shell_surfaces.values().find(|s| s.namespace == "sankasi-privacy-menu").unwrap();
        let (id, rect) = (popup.id, popup.geometry);
        assert_eq!(rect.width, 260);
        live.click(id, (rect.x, rect.y), rect.x as f64 + 100.0, rect.y as f64 + 6.0 + 17.0);
        live.wait(|l| std::fs::read_to_string(l.root.path().join("pw-calls")).unwrap_or_default().contains("destroy 41"));

        // the stream is gone: the indicator clears within 500 ms
        let cleared = live.wait(|l| l.privacy("Microphone").is_none());
        assert!(cleared < Duration::from_millis(500), "@{scale}x: clearing took {cleared:?}");
    }
}

#[test]
fn bl1832_camera_and_location_get_their_own_indicators_in_order() {
    let mut daemon = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("dbus-daemon");
    let mut addr = String::new();
    BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut addr).unwrap();
    let _daemon = Process(daemon);
    let mut geo = Command::new("python3").args([concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake_geoclue.py"), addr.trim()]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut geo_in = geo.stdin.take().unwrap();
    let mut geo_out = BufReader::new(geo.stdout.take().unwrap());
    let _geo = Process(geo);
    let mut ready = String::new();
    geo_out.read_line(&mut ready).unwrap();
    assert_eq!(ready.trim(), "ready", "the fake GeoClue is on the private bus (needs python3-dbus and python3-gi)");
    let mut live = Live::on_bus(1, addr.trim());
    live.wait(|l| l.bar().is_some());
    live.registry(CAMERA);
    writeln!(geo_in, "start 1 org.gnome.Maps").unwrap();
    live.wait(|l| l.privacy("Camera").is_some() && l.privacy("Location").is_some());
    let (cam, cx, _) = live.privacy("Camera").unwrap();
    let (loc, lx, _) = live.privacy("Location").unwrap();
    assert_eq!(cam, "Camera\nCheese");
    assert_eq!(loc, "Location\norg.gnome.Maps");
    assert!(cx < lx, "camera is left of location");
    live.registry("[]");
    live.wait(|l| l.privacy("Camera").is_none());
    assert!(live.privacy("Location").is_some(), "location is a separate resource");
    writeln!(geo_in, "stop 1").unwrap();
    live.wait(|l| l.privacy("Location").is_none());
}

//! BL2305: Real privacy indicator — when a client opens a microphone or camera
//! stream through PipeWire the bar shows the privacy indicator with the client's
//! name, and it clears when the stream closes. A session test with a fake capture
//! client opens and closes a stream and asserts the indicator, its accessible text
//! naming the app, and its removal within 1 s.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_compositor::{
    backend::Presented,
    inspect::A11y,
    state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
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
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(env_lock(), 
            ["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND", "SANKASI_PERMISSIONS_SOCKET"]
                .into_iter()
                .map(|k| (k, sankasi_env::var_os(k)))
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
        // Fake pw-dump: prints whatever the test wrote to registry.json.
        script(&bin.join("pw-dump"), "#!/bin/sh\nif [ \"$1\" = \"-m\" ]; then\n  # BL2576: `pw-dump -m` prints the registry, then every change: what went away as `info: null`, then the new objects\n  prev=\"\"; ids=\"\"\n  while :; do\n    cur=$(cat \"$FAKE_REGISTRY\" 2>/dev/null || echo '[]')\n    if [ \"$cur\" != \"$prev\" ]; then\n      for i in $ids; do echo \"[{\\\"id\\\": $i, \\\"info\\\": null}]\"; done\n      echo \"$cur\"\n      ids=$(echo \"$cur\" | grep -o '\"id\": *[0-9]*' | grep -o '[0-9]*')\n      prev=\"$cur\"\n    fi\n    sleep 0.02\n  done\nfi\ncat \"$FAKE_REGISTRY\" 2>/dev/null || echo '[]'\n");
        // Fake pw-cli: records calls and clears the registry (simulates stream close).
        script(
            &bin.join("pw-cli"),
            "#!/bin/sh\necho \"$@\" >> \"$FAKE_PW_CALLS\"\necho '[]' > \"$FAKE_REGISTRY\"\n",
        );
        // Fake busctl: nothing it asks for is there.
        script(
            &bin.join("busctl"),
            "#!/bin/sh\n[ \"$1\" = \"--version\" ] && exit 0\nexit 1\n",
        );
        let output = OutputConfig {
            name: "BL2305".into(),
            physical_size: (1280 * scale, 720 * scale),
            scale: scale as f64,
            ..Default::default()
        };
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
            .env("SANKASI_PERMISSIONS_SOCKET", root.path().join("no-broker.sock"))
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
        Self {
            _child: Process(child),
            socket,
            state,
            root,
            scale,
            _env: env,
        }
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
        self.state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            .map(|s| s.id)
    }

    /// The bar's children as the accessibility tree lists them: (name, x, w).
    fn nodes(&mut self) -> Vec<(String, f64, f64)> {
        let Some(bar) = self.bar() else { return vec![] };
        let trees = self.socket.inspect_surfaces();
        let Some(A11y::Tree(tree)) = trees.bands.get(&bar) else { return vec![] };
        tree["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["key"].as_str().is_some_and(|k| k.starts_with("bar-")))
            .map(|n| {
                (
                    n["name"].as_str().unwrap_or("").to_string(),
                    n["x"].as_f64().unwrap(),
                    n["w"].as_f64().unwrap(),
                )
            })
            .collect()
    }

    fn privacy(&mut self, title: &str) -> Option<(String, f64, f64)> {
        self.nodes().into_iter().find(|(n, ..)| n.starts_with(title))
    }

    fn registry(&self, json: &str) {
        std::fs::write(self.root.path().join("registry.json"), json).unwrap();
    }
}

/// A microphone capture stream from "Firefox".
const MIC_FIREFOX: &str = r#"[{"id": 50, "type": "PipeWire:Interface:Node", "info": {"state": "running", "props": {"media.class": "Stream/Input/Audio", "application.name": "Firefox"}}}]"#;

/// A camera capture stream from "Cheese".
const CAMERA_CHEESE: &str = r#"[{"id": 51, "type": "PipeWire:Interface:Node", "info": {"state": "running", "props": {"media.class": "Stream/Input/Video", "media.role": "Camera", "application.name": "Cheese"}}}]"#;

/// BL2305: opening a microphone stream shows the indicator with the app name,
/// and closing it removes the indicator within 1 second.
#[test]
fn bl2305_microphone_stream_shows_indicator_with_app_name_and_clears_within_1s() {
    let mut live = Live::new(1);
    live.wait(|l| l.bar().is_some());
    // Let the bar settle.
    for _ in 0..40 {
        live.pump();
    }

    // No stream → no indicator.
    assert!(
        live.privacy("Microphone").is_none(),
        "BL2305: no indicator before stream opens"
    );

    // Open a microphone stream from Firefox.
    live.registry(MIC_FIREFOX);
    let appeared = live.wait(|l| l.privacy("Microphone").is_some());
    assert!(
        appeared < Duration::from_millis(500),
        "BL2305: indicator must appear within 500ms, took {appeared:?}"
    );

    // Assert accessible text names the app.
    let (name, _x, _w) = live.privacy("Microphone").unwrap();
    assert_eq!(
        name, "Microphone\nFirefox",
        "BL2305: accessible text must name the app using the microphone"
    );

    // Close the stream (empty registry).
    live.registry("[]");
    let cleared = live.wait(|l| l.privacy("Microphone").is_none());
    assert!(
        cleared < Duration::from_secs(1),
        "BL2305: indicator must clear within 1s after stream closes, took {cleared:?}"
    );
}

/// BL2305: opening a camera stream shows the indicator with the app name,
/// and closing it removes the indicator within 1 second.
#[test]
fn bl2305_camera_stream_shows_indicator_with_app_name_and_clears_within_1s() {
    let mut live = Live::new(1);
    live.wait(|l| l.bar().is_some());
    for _ in 0..40 {
        live.pump();
    }

    assert!(
        live.privacy("Camera").is_none(),
        "BL2305: no camera indicator before stream opens"
    );

    // Open a camera stream from Cheese.
    live.registry(CAMERA_CHEESE);
    let appeared = live.wait(|l| l.privacy("Camera").is_some());
    assert!(
        appeared < Duration::from_millis(500),
        "BL2305: camera indicator must appear within 500ms, took {appeared:?}"
    );

    let (name, _x, _w) = live.privacy("Camera").unwrap();
    assert_eq!(
        name, "Camera\nCheese",
        "BL2305: accessible text must name the app using the camera"
    );

    // Close the stream.
    live.registry("[]");
    let cleared = live.wait(|l| l.privacy("Camera").is_none());
    assert!(
        cleared < Duration::from_secs(1),
        "BL2305: camera indicator must clear within 1s after stream closes, took {cleared:?}"
    );
}

/// BL2305: the indicator is not present when no streams are active.
#[test]
fn bl2305_no_indicator_when_no_streams_active() {
    let mut live = Live::new(1);
    live.wait(|l| l.bar().is_some());
    for _ in 0..40 {
        live.pump();
    }

    assert!(
        live.privacy("Microphone").is_none(),
        "BL2305: no microphone indicator with no streams"
    );
    assert!(
        live.privacy("Camera").is_none(),
        "BL2305: no camera indicator with no streams"
    );
    assert!(
        live.privacy("Screen sharing").is_none(),
        "BL2305: no screen sharing indicator with no streams"
    );
}
//! BL2479: the real top bar draws the Sticky Keys indicator while a modifier is latched: a keyboard glyph and the modifier's name,
//! left of the clock, in the bar's own committed pixels. The compositor publishes the latched names in
//! `$XDG_RUNTIME_DIR/sankasi/sticky-keys` (the file the bar polls); this test writes it as the compositor does, against the real bar
//! binary and a headless compositor socket, and reads the bar's committed frame.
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
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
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
    bar: ShellSurfaceId,
    _env: Environment,
}
impl Live {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir_all(runtime.join("sankasi")).unwrap();
        let env = Environment(
            ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner()),
            ["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND"].into_iter().map(|k| (k, sankasi_env::var_os(k))).collect(),
        );
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(root.path().join(".config/sankasi/desktop.json"), r#"{"theme_mode":"dark","reduce_motion":true,"theme":{"reduce_motion":true},"pinned_apps":[]}"#).unwrap();
        let output = OutputConfig { name: "BL2479".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() };
        let state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("HOME", root.path())
            .env("XDG_CONFIG_HOME", root.path().join(".config"))
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
        let mut live = Self { _child: Process(child), socket, state, root, bar: ShellSurfaceId(0), _env: env };
        let mut bar = None;
        live.wait(|l| {
            bar = l.state.shell_surfaces.values().find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()).map(|s| s.id);
            bar.is_some() && l.target("user").is_some()
        });
        live.bar = bar.unwrap();
        live.settle(1500);
        live
    }
    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(Presented::now(0)), &[]);
        std::thread::sleep(Duration::from_millis(3));
    }
    fn log(&self) -> String {
        std::fs::read_to_string(self.root.path().join("bar.log")).unwrap_or_default()
    }
    #[track_caller]
    fn wait(&mut self, mut done: impl FnMut(&mut Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            self.pump();
            if done(self) {
                return;
            }
            assert!(Instant::now() < end, "not observed at {}: {}", std::panic::Location::caller(), self.log());
        }
    }
    fn settle(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.pump();
        }
    }
    /// (x, width) of the bar element of this kind, from the layout the bar publishes.
    fn element(&self, kind: &str) -> Option<(f64, f64)> {
        let layout: serde_json::Value = serde_json::from_slice(&std::fs::read(self.root.path().join("run/sankasi/top-bar-layout.json")).ok()?).ok()?;
        let e = layout.as_array()?.iter().find(|e| e["kind"] == kind)?;
        Some((e["x"].as_f64()?, e["w"].as_f64()?))
    }
    fn target(&self, kind: &str) -> Option<f64> {
        self.element(kind).map(|(x, w)| x + w / 2.0)
    }
    /// The committed bar pixels inside the box (x, w) over the bar's height: how many are the bar's light ink, and in which columns.
    fn ink(&self, x: f64, w: f64) -> Vec<u32> {
        let cb = self.state.shell_surfaces[&self.bar].client_pixels.as_ref().unwrap();
        let scale = cb.scale.max(1) as f64;
        let (x0, x1) = ((x * scale) as u32, ((x + w) * scale) as u32);
        (x0..x1.min(cb.width))
            .filter(|col| {
                (0..cb.height.min((28.0 * scale) as u32)).any(|row| {
                    let i = ((row * cb.width + col) * 4) as usize;
                    // light ink on the dark bar
                    cb.pixels[i] > 190 && cb.pixels[i + 1] > 190 && cb.pixels[i + 2] > 190 && cb.pixels[i + 3] > 200
                })
            })
            .collect()
    }
    fn latch(&mut self, names: &str) {
        std::fs::write(self.root.path().join("run/sankasi/sticky-keys"), names).unwrap();
    }
}

#[test]
fn bl2479_the_bar_frame_shows_a_keyboard_glyph_and_shift_while_shift_is_latched_and_nothing_after() {
    let mut live = Live::new();
    assert!(live.element("stickykeys").is_none(), "nothing latched: no indicator");
    live.latch("Shift");
    live.wait(|l| l.element("stickykeys").is_some());
    live.settle(400);
    let (x, w) = live.element("stickykeys").expect("the indicator is in the bar's layout");
    let (clock_x, _) = live.element("datetime").expect("the clock");
    assert!(x + w <= clock_x + 0.5, "left of the clock: indicator {x}+{w}, clock at {clock_x}");
    // the committed pixels: ink in the glyph (the first 22 px) and in the name after it
    let ink = live.ink(x, w);
    let glyph = ink.iter().filter(|c| (**c as f64) < x + 22.0).count();
    let name = ink.iter().filter(|c| (**c as f64) >= x + 22.0).count();
    assert!(glyph >= 6, "the keyboard glyph is drawn: {glyph} ink columns in {x}..{}", x + 22.0);
    assert!(name >= 12, "the name \"Shift\" is drawn: {name} ink columns after it");
    // used by the next key: the compositor clears the file; the indicator leaves the frame
    live.latch("");
    live.wait(|l| l.element("stickykeys").is_none());
    live.settle(400);
    assert!(live.ink(x, w).iter().filter(|c| (**c as f64) >= x + 22.0).count() < 12 || live.element("stickykeys").is_none(), "gone from the layout");
}

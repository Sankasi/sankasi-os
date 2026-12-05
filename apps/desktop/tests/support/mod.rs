//! A shared harness for the real-session sheaf tests (BL2064 and the rows after it): the real `sankasi-desktop` binary against
//! a headless compositor, in a temporary home with a desktop folder, driven by pointer and key events only. A test may prepare
//! the home (state files, folders) before the desktop starts, restart the desktop process, and read what it logs, its layout
//! dump (tiles, open cards, menu), its pixels and the files it opens. One test at a time per process (`serial`).
#![allow(dead_code)]
use sankasi_compositor::{
    backend::Presented,
    state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// The tests set process-wide environment variables and each binds a compositor: one at a time.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Hold this for the whole test.
pub fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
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

/// What a test chooses about the session it starts.
pub struct Options {
    /// the desktop id: the name the compositor advertises for its output (`desktop:<name>` in the view config, `desktop-layout-<name>.json`)
    pub output: String,
    /// the output size, logical px
    pub size: (u32, u32),
    /// how many files each folder under the desktop holds: (folder name, file count); default one folder, Projects, with 5
    pub folders: Vec<(String, usize)>,
    /// run on the home before the desktop first starts: `setup(home)`; the config directory is `home/.config/sankasi`
    pub setup: Option<Box<dyn FnOnce(&Path)>>,
}

impl Default for Options {
    fn default() -> Self {
        Options { output: "sankasi-output-0".into(), size: (1280, 720), folders: vec![("Projects".into(), 5)], setup: None }
    }
}

pub struct Live {
    pub child: Option<Process>,
    pub socket: WaylandSocket,
    pub state: CompositorState,
    pub root: tempfile::TempDir,
    pub output: String,
    _env: Environment,
}

impl Live {
    pub fn new() -> Self {
        Self::with(Options::default())
    }

    pub fn with(opts: Options) -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir(&runtime).unwrap();
        let keys = ["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "XDG_DATA_HOME", "XDG_DESKTOP_DIR", "SANKASI_NO_XWAYLAND"];
        let env = Environment(keys.into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        let desktop = root.path().join("Desktop");
        std::env::set_var("XDG_DESKTOP_DIR", &desktop);
        std::fs::create_dir_all(&desktop).unwrap();
        std::fs::write(desktop.join("note.txt"), "a note").unwrap();
        for (name, count) in &opts.folders {
            let dir = desktop.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            for i in 1..=*count {
                std::fs::write(dir.join(format!("f{i}.txt")), format!("file {i}")).unwrap();
            }
        }
        if let Some(setup) = opts.setup {
            setup(root.path());
        }
        let output = OutputConfig { name: opts.output.clone(), physical_size: opts.size, scale: 1.0, ..Default::default() };
        let state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let mut live = Live { child: None, socket, state, root, output: opts.output, _env: env };
        live.spawn();
        live
    }

    /// The config directory the desktop reads: `home/.config/sankasi`.
    pub fn config_dir(&self) -> PathBuf {
        self.root.path().join(".config/sankasi")
    }

    /// The desktop's context id in the Files view config.
    pub fn context(&self) -> String {
        format!("desktop:{}", self.output)
    }

    pub fn view_config_file(&self) -> PathBuf {
        self.config_dir().join("files/view-config.json")
    }

    pub fn spawn(&mut self) {
        let log = std::fs::OpenOptions::new().create(true).append(true).open(self.root.path().join("desktop.log")).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-desktop"))
            .env("WAYLAND_DISPLAY", self.socket.socket_path())
            .env("RUST_LOG", "info")
            .env("SANKASI_DESKTOP_OPEN_LOG", self.root.path().join("open.log"))
            .env("SANKASI_DESKTOP_LAYOUT_DUMP", self.root.path().join("layout.json"))
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .unwrap();
        self.child = Some(Process(child));
    }

    /// Stop the desktop process (as a logout does) and wait until the compositor has dropped its surface.
    pub fn kill(&mut self) {
        self.child = None;
        if let Some(f) = self.layout_file() {
            let _ = std::fs::remove_file(f);
        }
        let end = Instant::now() + Duration::from_secs(10);
        while self.desktop_surface().is_some() && Instant::now() < end {
            self.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Stop and start the desktop process again: a logout and a login.
    pub fn restart(&mut self) {
        self.kill();
        self.spawn();
        self.wait("the restarted desktop", |l| l.desktop_surface().is_some());
    }

    pub fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(Presented::now(0)), &[]);
        if let Some(c) = self.child.as_mut() {
            assert!(c.0.try_wait().unwrap().is_none(), "desktop exited: {}", self.log());
        }
    }

    /// Everything the desktop process has logged to stderr, across restarts.
    pub fn log(&self) -> String {
        std::fs::read_to_string(self.root.path().join("desktop.log")).unwrap_or_default()
    }

    pub fn wait(&mut self, what: &str, mut ok: impl FnMut(&mut Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            self.pump();
            if ok(self) {
                return;
            }
            assert!(Instant::now() < end, "not observed: {what}\n{}", self.log());
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    pub fn settle(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.pump();
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    pub fn desktop_surface(&self) -> Option<ShellSurfaceId> {
        self.state.shell_surfaces.values().find(|s| s.kind == ShellKind::DesktopSurface && s.client_pixels.is_some()).map(|s| s.id)
    }

    pub fn layout_file(&self) -> Option<PathBuf> {
        std::fs::read_dir(self.root.path()).ok()?.filter_map(|e| e.ok()).map(|e| e.path()).find(|p| {
            let n = p.file_name().unwrap().to_string_lossy().to_string();
            n.starts_with("layout-") && n.ends_with(".json")
        })
    }

    /// The desktop's layout dump (tiles, the open arc's cards, the menu).
    pub fn layout(&self) -> Option<Value> {
        serde_json::from_str(&std::fs::read_to_string(self.layout_file()?).ok()?).ok()
    }

    pub fn tile(&self, name: &str) -> Option<Value> {
        self.layout()?["tiles"].as_array()?.iter().find(|t| t["name"] == name).cloned()
    }

    pub fn pixels(&self, id: ShellSurfaceId) -> (u32, u32, Vec<u8>) {
        let p = self.state.shell_surfaces[&id].client_pixels.as_ref().unwrap();
        (p.width, p.height, p.pixels.clone())
    }

    pub fn pointer(&mut self, id: ShellSurfaceId, x: f64, y: f64, button: Option<(u32, bool)>) {
        let g = self.state.shell_surfaces[&id].geometry;
        self.socket.send_pointer_to_layer(id, (g.x, g.y), g.x as f64 + x, g.y as f64 + y, button);
        self.pump();
    }

    pub fn click(&mut self, id: ShellSurfaceId, x: f64, y: f64, button: u32) {
        self.pointer(id, x, y, None);
        self.settle(30);
        self.pointer(id, x, y, Some((button, true)));
        self.pointer(id, x, y, Some((button, false)));
        self.settle(60);
    }

    pub fn press(&mut self, code: u32) {
        self.socket.send_keyboard_key(code, true, None, &mut self.state);
        self.socket.send_keyboard_key(code, false, None, &mut self.state);
    }

    pub fn open_log(&self) -> Vec<String> {
        std::fs::read_to_string(self.root.path().join("open.log")).unwrap_or_default().lines().map(String::from).collect()
    }

    /// Present `folder` as a Sheaf through the context menu (right-click, Present As, Sheaf), as a person does.
    pub fn make_sheaf(&mut self, folder: &str) {
        // the layout dump can exist before the compositor holds the surface's pixels: wait for both
        let name = folder.to_string();
        self.wait("the desktop surface and the folder tile", move |l| l.desktop_surface().is_some() && l.tile(&name).is_some());
        let id = self.desktop_surface().expect("the desktop surface");
        let (tx, ty) = centre(&self.tile(folder).expect("the folder tile"));
        self.click(id, tx, ty, 0x111);
        self.wait("the context menu", |l| l.layout().map_or(false, |v| v["menu"].is_object()));
        let rows = self.layout().unwrap()["menu"]["rows"].as_array().unwrap().clone();
        let (rx, ry) = centre(&rows[1]);
        self.click(id, rx, ry, 0x110);
        self.wait("the Present As choices", |l| l.layout().map_or(false, |v| !v["menu"]["rows"][1]["choices"].as_array().map_or(true, |c| c.is_empty())));
        let choices = self.layout().unwrap()["menu"]["rows"][1]["choices"].as_array().unwrap().clone();
        let (cx, cy) = centre(&choices[1]);
        self.click(id, cx, cy, 0x110);
        let name = folder.to_string();
        self.wait("the folder becomes a gathered sheaf", move |l| l.tile(&name).map_or(false, |t| t["sheaf"] == true && t["state"] == "Gathered"));
        self.settle(200);
    }
}

/// The centre of a tile or card of the layout dump.
pub fn centre(v: &Value) -> (f64, f64) {
    (v["x"].as_f64().unwrap() + v["w"].as_f64().unwrap() / 2.0, v["y"].as_f64().unwrap() + v["h"].as_f64().unwrap() / 2.0)
}

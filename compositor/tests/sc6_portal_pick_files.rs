//! BL883 chunk 2: the real `sankasi-files --pick` window under the headless compositor, driven by keys, answers the way the
//! portal backend expects (apps/portal): a result file with file:// uris and exit 0, or exit 1 for Cancel. Skipped when the
//! binary is not built (`cargo build -p sankasi-files`): it is looked for in $CARGO_TARGET_DIR/debug and target/debug.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn files_binary() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = vec![];
    if let Some(t) = std::env::var_os("CARGO_TARGET_DIR") {
        dirs.push(PathBuf::from(t).join("debug"));
    }
    dirs.push(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("target/debug"));
    dirs.into_iter().map(|d| d.join("sankasi-files")).find(|p| p.exists())
}

struct Desk {
    sock: WaylandSocket,
    state: CompositorState,
    dir: PathBuf,
}

impl Desk {
    fn new(tag: &str) -> Desk {
        let dir = std::env::temp_dir().join(format!("sc6-pick-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &dir);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        let out = OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: sankasi_compositor::output::Transform::Normal,
        };
        let state = CompositorState::new(out.clone());
        let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
        sock.shell_filter_off_for_tests();
        Desk { sock, state, dir }
    }

    fn pump(&mut self, ms: u64) {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_millis(ms) {
            self.sock.poll_clients(&mut self.state).unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn spawn(&self, bin: &Path, request: &str, result: &Path, home: &Path) -> Child {
        let display = self.sock.socket_path().file_name().unwrap().to_string_lossy().to_string();
        Command::new(bin)
            .args(["--pick", "--request", request, "--result"])
            .arg(result)
            .env("WAYLAND_DISPLAY", display)
            .env("XDG_RUNTIME_DIR", &self.dir)
            .env("HOME", home)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    /// The pick window's id once it is mapped and drawn.
    fn window(&mut self) -> sankasi_compositor::state::WindowId {
        let t0 = Instant::now();
        loop {
            self.pump(50);
            if let Some(w) = self.state.windows.values().find(|w| w.client_pixels.is_some()) {
                return w.id;
            }
            assert!(t0.elapsed() < Duration::from_secs(20), "the pick window did not open");
        }
    }

    fn key(&mut self, code: u32, win: sankasi_compositor::state::WindowId) {
        self.sock.send_keyboard_key(code, true, Some(win), &mut self.state);
        self.sock.send_keyboard_key(code, false, Some(win), &mut self.state);
        self.pump(250);
    }

    fn wait_exit(&mut self, child: &mut Child) -> Option<i32> {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(15) {
            self.pump(50);
            if let Ok(Some(s)) = child.try_wait() {
                return s.code();
            }
        }
        let _ = child.kill();
        None
    }
}

fn fixture() -> (tempfile::TempDir, PathBuf) {
    let home = tempfile::tempdir().unwrap();
    let docs = home.path().join("Docs");
    std::fs::create_dir_all(&docs).unwrap();
    std::fs::write(docs.join("a.txt"), "a").unwrap();
    std::fs::write(docs.join("b.png"), "b").unwrap();
    (home, docs)
}

#[test]
fn open_returns_the_selected_file_and_escape_cancels() {
    let Some(bin) = files_binary() else {
        eprintln!("sankasi-files is not built: skipping");
        return;
    };
    let (home, docs) = fixture();
    let mut d = Desk::new("open");
    let result = d.dir.join("result.json");
    let req = format!(r#"{{"mode":"open","title":"Upload","app_id":"org.mozilla.firefox","current_folder":"{}"}}"#, docs.display());
    let mut child = d.spawn(&bin, &req, &result, home.path());
    let win = d.window();
    d.pump(800);
    d.key(42, win); // Shift: the window has the keyboard
    d.key(108, win); // Down: the first file
    d.key(28, win); // Enter: accept
    assert_eq!(d.wait_exit(&mut child), Some(0), "an accepted pick exits 0");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&result).expect("the result file")).unwrap();
    assert_eq!(v["uris"][0], format!("file://{}/a.txt", docs.display()));
    assert_eq!(v["uris"].as_array().unwrap().len(), 1);

    // Cancel: Escape, exit 1, no result
    let _ = std::fs::remove_file(&result);
    let mut d2 = Desk::new("cancel");
    let mut child = d2.spawn(&bin, &req, &result, home.path());
    let win = d2.window();
    d2.pump(800);
    d2.key(42, win);
    d2.key(1, win);
    assert_eq!(d2.wait_exit(&mut child), Some(1), "Escape is Cancel");
    assert!(!result.exists());
}

#[test]
fn save_answers_with_the_typed_name_in_the_folder() {
    let Some(bin) = files_binary() else {
        eprintln!("sankasi-files is not built: skipping");
        return;
    };
    let (home, docs) = fixture();
    let mut d = Desk::new("save");
    let result = d.dir.join("result.json");
    let req = format!(r#"{{"mode":"save","title":"Save as","current_name":"report.txt","current_folder":"{}"}}"#, docs.display());
    let mut child = d.spawn(&bin, &req, &result, home.path());
    let win = d.window();
    d.pump(800);
    d.key(42, win);
    d.key(28, win); // Enter with the prefilled name
    assert_eq!(d.wait_exit(&mut child), Some(0));
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&result).unwrap()).unwrap();
    assert_eq!(v["uris"][0], format!("file://{}/report.txt", docs.display()));
}

#[test]
fn a_bad_request_exits_2_without_a_window() {
    let Some(bin) = files_binary() else { return };
    let dir = tempfile::tempdir().unwrap();
    let st = Command::new(&bin)
        .args(["--pick", "--request", r#"{"mode":"launch"}"#, "--result"])
        .arg(dir.path().join("r.json"))
        .env_remove("WAYLAND_DISPLAY")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert_eq!(st.code(), Some(2));
}

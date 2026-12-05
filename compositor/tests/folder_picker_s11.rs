//! S11, end to end and headless: the compositor's real folder picker door and screen, the real runtime in a Python
//! child (an app on its own socket), and a person's pointer from a device. The child asks for a folder; the picker is
//! drawn by the compositor; the test presses a row and then Open as a person would; the app gets exactly that folder.
//! Cancel gives nothing. The app's own requests for a grant without the press are refused.
#![cfg(feature = "wayland")]
use sankasi_compositor::backend::{self, BackendHandle};
use sankasi_compositor::consent::BTN_LEFT;
use sankasi_compositor::input::CollectedEvent as E;
use sankasi_compositor::picker_door::{PickerDoor, ARM};
use sankasi_compositor::shell::folder_picker::Hit;
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::{consent, wayland_socket::WaylandSocket};
use serde_json::Value;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const W: u32 = 1280;
const H: u32 = 800;

struct Rig {
    sock: WaylandSocket,
    state: CompositorState,
    backend: BackendHandle,
    door: PickerDoor,
    dir: PathBuf,
    home: PathBuf,
    held: consent::Held,
}

impl Rig {
    fn new(tag: &str) -> Rig {
        Rig::sized(tag, W, H, 1.0)
    }

    fn sized(tag: &str, w: u32, h: u32, scale: f64) -> Rig {
        let dir = std::env::temp_dir().join(format!("sankasi-fps11-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let home = dir.join("home");
        for d in [
            "Chosen/inner",
            "Sibling",
            ".hidden",
            "Documents",
            "Downloads",
            "layouts",
            "thunderbird",
            "wallpapers",
        ] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        std::fs::write(home.join("Chosen/in.txt"), "x").unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &dir);
        std::env::set_var("XDG_STATE_HOME", &dir);
        std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");
        std::env::remove_var("SANKASI_GPU");
        let out = OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (w, h),
            scale,
            refresh_hz: 60,
            transform: sankasi_compositor::output::Transform::Normal,
        };
        let mut state = CompositorState::new(out.clone());
        let sock = WaylandSocket::bind_with_output(&out).unwrap();
        let backend = backend::init_headless(&mut state).unwrap();
        let door = PickerDoor::at(
            dir.join("sankasi/picker-surface.sock"),
            home.clone(),
            dir.join("sankasi/picker-tokens"),
        )
        .unwrap();
        Rig {
            sock,
            state,
            backend,
            door,
            dir,
            home,
            held: Default::default(),
        }
    }

    fn pass(&mut self) {
        self.sock.poll_clients(&mut self.state).unwrap();
        consent::picker_step(&mut self.state, Some(&mut self.door), Instant::now());
        if self.state.consent.take_redraw() {
            self.backend.mark_dirty();
        }
        consent::keep_focus(&mut self.state, &mut self.sock, &mut self.held);
        self.backend.present_frame(&mut self.state).unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }

    fn until(&mut self, why: &str, f: impl Fn(&Rig) -> bool) {
        let t0 = Instant::now();
        while !f(self) {
            assert!(t0.elapsed() < Duration::from_secs(40), "timed out: {why}");
            self.pass();
        }
    }

    fn click_on(&mut self, hit: Hit) {
        let l = self
            .state
            .consent
            .picker
            .as_ref()
            .unwrap()
            .layout
            .clone()
            .unwrap();
        let r = match hit {
            Hit::Row(i) => l.rows.iter().find(|(n, _)| *n == i).unwrap().1,
            h => l.buttons.iter().find(|(b, _)| *b == h).unwrap().1,
        };
        let (pw, _) = self.state.output.physical_size;
        let (lw, _) = self.state.output.logical_size();
        let k = pw as f64 / lw as f64; // the device speaks logical pixels, the picker's layout is physical
        let (x, y) = (((r.0 + r.2 / 2) as f64) / k, ((r.1 + r.3 / 2) as f64) / k);
        self.backend
            .device_events(vec![E::PointerMotionAbsolute { x, y }], &mut self.state);
        self.pass();
        self.backend.device_events(
            vec![
                E::PointerButton {
                    button: BTN_LEFT,
                    pressed: true,
                },
                E::PointerButton {
                    button: BTN_LEFT,
                    pressed: false,
                },
            ],
            &mut self.state,
        );
        self.pass();
    }

    fn picker_up(&mut self) {
        self.until("the picker is up and laid out", |r| {
            r.state
                .consent
                .picker
                .as_ref()
                .is_some_and(|p| p.layout.is_some())
        });
        let t0 = Instant::now();
        while t0.elapsed() < ARM + Duration::from_millis(80) {
            self.pass();
        }
    }

    fn child(&self, sock_dir: &str) -> Child {
        self.child_mode(sock_dir, "folder")
    }

    fn child_mode(&self, sock_dir: &str, mode: &str) -> Child {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_path_buf();
        Command::new("python3")
            .current_dir(&root)
            .env("HOME", &self.home)
            // a HOME of its own must not take away this user's Python packages: the runtime needs `cryptography` to
            // check the signatures of what it installs (S3)
            .env("PYTHONUSERBASE", python_user_base())
            .env(
                "SANKASI_PICKER_SURFACE",
                self.dir.join(sock_dir).join("picker-surface.sock"),
            )
            .env(
                "SANKASI_PICKER_TOKENS_DIR",
                self.dir.join("sankasi/picker-tokens"),
            )
            .env("PYTHONPATH", &root)
            .arg(root.join("compositor/tests/picker_e2e_client.py"))
            .arg(&self.home)
            .arg(mode)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("python3")
    }

    fn finish(&mut self, mut child: Child) -> Value {
        let t0 = Instant::now();
        loop {
            if let Some(st) = child.try_wait().unwrap() {
                let (mut o, mut e) = (String::new(), String::new());
                child.stdout.take().unwrap().read_to_string(&mut o).unwrap();
                child.stderr.take().unwrap().read_to_string(&mut e).unwrap();
                assert!(st.success(), "the app side failed: {e}");
                return serde_json::from_str(o.lines().last().unwrap()).unwrap();
            }
            assert!(t0.elapsed() < Duration::from_secs(40), "the app side hung");
            self.pass();
        }
    }
}

/// Where this user's Python packages are (not under the test's own HOME).
fn python_user_base() -> String {
    if let Some(v) = std::env::var_os("PYTHONUSERBASE") {
        return v.to_string_lossy().into_owned();
    }
    Command::new("python3")
        .args(["-c", "import site; print(site.getuserbase())"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn have_python() -> bool {
    Command::new("python3")
        .arg("-c")
        .arg("import runtime")
        .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap())
        .env(
            "PYTHONPATH",
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap(),
        )
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn a_press_on_open_in_the_compositors_picker_gives_the_app_exactly_that_folder() {
    if !have_python() {
        return;
    }
    let mut rig = Rig::new("open");
    let child = rig.child("robin");
    rig.picker_up();
    assert!(
        rig.state.consent.holds(rig.state.session_lock_state),
        "the picker holds the screen"
    );
    {
        let p = rig.state.consent.picker.as_ref().unwrap();
        assert_eq!(p.fp.app_id, "org.sankasi.files", "the host named the app");
        assert_eq!(
            p.fp.dirs(),
            [
                "Chosen",
                "Documents",
                "Downloads",
                "layouts",
                "Sibling",
                "thunderbird",
                "wallpapers"
            ]
        );
    }
    // pixels: the panel is drawn in Graphite Dark, 10 px radius
    let (px, (w, _)) = rig.backend.displayed();
    let panel = rig.state.consent.panel_rect().unwrap();
    let i = (((panel.1 + 40) as u32 * w + (panel.0 + panel.2 - 30) as u32) * 4) as usize;
    assert_eq!([px[i], px[i + 1], px[i + 2]], [0x30, 0x31, 0x33]);
    let tokens = rig.dir.join("sankasi/picker-tokens");
    rig.click_on(Hit::Row(0)); // look inside Chosen: nothing is granted by looking
    assert!(!tokens.exists() || std::fs::read_dir(&tokens).unwrap().count() == 0);
    rig.click_on(Hit::Open);
    let out = rig.finish(child);
    let chosen = rig.home.join("Chosen").canonicalize().unwrap();
    assert_eq!(
        out["before"]["ok"], false,
        "a grant with no press is refused: {out}"
    );
    assert_eq!(
        out["choose"]["result"]["path"],
        chosen.to_string_lossy().as_ref()
    );
    assert_eq!(out["grant"]["ok"], true, "{out}");
    assert_eq!(
        out["roots"],
        serde_json::json!([chosen.to_string_lossy()]),
        "exactly that folder"
    );
    assert!(rig.state.consent.picker.is_none(), "the picker is gone");
    assert!(!rig.state.consent.holds(rig.state.session_lock_state));
}

fn cancel_and_escape_give_the_app_nothing() {
    if !have_python() {
        return;
    }
    let mut rig = Rig::new("cancel");
    let child = rig.child("robin");
    rig.picker_up();
    rig.click_on(Hit::Cancel);
    let out = rig.finish(child);
    assert_eq!(out["choose"]["result"], serde_json::json!({}));
    assert_eq!(out["roots"], serde_json::json!([]));
    assert!(out.get("grant").is_none());

    let child = rig.child("robin");
    rig.picker_up();
    rig.backend.device_events(
        vec![E::KeyboardKey {
            keycode: 1,
            pressed: true,
        }],
        &mut rig.state,
    );
    let out = rig.finish(child);
    assert_eq!(out["roots"], serde_json::json!([]));
}

fn a_press_before_the_picker_is_armed_chooses_nothing() {
    if !have_python() {
        return;
    }
    let mut rig = Rig::new("armed");
    let child = rig.child("robin");
    rig.until("laid out", |r| {
        r.state
            .consent
            .picker
            .as_ref()
            .is_some_and(|p| p.layout.is_some())
    });
    rig.click_on(Hit::Open); // at once: a click meant for the window under it
    assert!(
        rig.state.consent.picker.is_some(),
        "still up, nothing chosen"
    );
    rig.picker_up();
    rig.click_on(Hit::Cancel);
    let out = rig.finish(child);
    assert_eq!(out["roots"], serde_json::json!([]));
}

/// Open with: the app asks to open one file; the picker is a yes or no about that file, and Open grants the file only.
fn open_with_is_a_yes_or_no_about_one_file() {
    if !have_python() {
        return;
    }
    let mut rig = Rig::new("file");
    let child = rig.child_mode("robin", "file");
    rig.picker_up();
    {
        let p = rig.state.consent.picker.as_ref().unwrap();
        assert!(
            p.fp.file().is_some(),
            "a file to confirm, not a folder to browse"
        );
        assert!(p.layout.as_ref().unwrap().rows.is_empty());
    }
    rig.click_on(Hit::Open);
    let out = rig.finish(child);
    let file = rig.home.join("Chosen/in.txt").canonicalize().unwrap();
    assert_eq!(out["before"]["ok"], false, "{out}");
    assert_eq!(out["grant"]["ok"], true, "{out}");
    assert_eq!(
        out["roots"],
        serde_json::json!([file.to_string_lossy()]),
        "that file only"
    );
}

/// The window the person was in has the focus again once the picker closes, even if it was lost while the picker
/// held the screen (the owner PC: the bar lost the app's name and menus after the picker).
fn the_window_has_the_focus_again_when_the_picker_closes() {
    if !have_python() {
        return;
    }
    use sankasi_compositor::state::{Rect, WindowId};
    let mut rig = Rig::new("focus");
    let wid = WindowId(5);
    sankasi_compositor::windows::add_window(
        &mut rig.state,
        wid,
        "Files".into(),
        Rect {
            x: 100,
            y: 100,
            width: 600,
            height: 400,
        },
        "org.sankasi.files".into(),
    );
    rig.state.focused_window = Some(wid);
    rig.pass();
    let child = rig.child("robin");
    rig.picker_up();
    assert!(
        rig.held.up,
        "the keyboard was taken while the picker was up"
    );
    assert_eq!(rig.held.window, Some(wid));
    rig.state.focused_window = None; // lost while the picker held the screen
    rig.click_on(Hit::Cancel);
    let _ = rig.finish(child);
    rig.pass();
    assert_eq!(
        rig.state.focused_window,
        Some(wid),
        "the window is focused again, so the bar shows its app"
    );
    assert!(!rig.held.up);
}

/// D09 (idle CPU): with the door open and nobody asking, the picker adds nothing to a pass of the main loop that a
/// timer or a busy poll would: its thread sleeps in accept(2) (no CPU time at all in half a second), a pass costs a
/// channel check and marks no redraw, so the frame loop is not woken to draw.
fn the_open_door_costs_nothing_while_idle() {
    fn thread_cpu_ticks(name: &str) -> Option<u64> {
        for e in std::fs::read_dir("/proc/self/task").ok()?.flatten() {
            let comm = std::fs::read_to_string(e.path().join("comm")).unwrap_or_default();
            if comm.trim() == name {
                let stat = std::fs::read_to_string(e.path().join("stat")).ok()?;
                let after = stat.rsplit(')').next()?;
                let f: Vec<&str> = after.split_whitespace().collect();
                return Some(f[11].parse::<u64>().ok()? + f[12].parse::<u64>().ok()?);
                // utime + stime
            }
        }
        None
    }
    let mut rig = Rig::new("idle");
    rig.pass();
    let before = thread_cpu_ticks("picker-door").expect("the door has a thread");
    let rev = rig.state.consent.rev;
    let t0 = Instant::now();
    let n = 20_000u32;
    for _ in 0..n {
        consent::picker_step(&mut rig.state, Some(&mut rig.door), Instant::now());
    }
    let per_pass = t0.elapsed() / n;
    std::thread::sleep(Duration::from_millis(500));
    let after = thread_cpu_ticks("picker-door").unwrap();
    assert_eq!(after, before, "the door's thread used CPU while idle");
    assert_eq!(
        rig.state.consent.rev, rev,
        "an idle pass marked the picture changed"
    );
    assert!(
        !rig.state.consent.take_redraw(),
        "an idle pass asked for a frame"
    );
    assert!(
        per_pass < Duration::from_micros(5),
        "an idle pass costs {per_pass:?}"
    );
}

/// A client of the door that is not the runtime: the request line, then the answer when there is one.
fn ask_door(
    dir: &std::path::Path,
    app: &str,
) -> (
    std::os::unix::net::UnixStream,
    std::thread::JoinHandle<Value>,
) {
    use std::io::Write;
    let mut c =
        std::os::unix::net::UnixStream::connect(dir.join("sankasi/picker-surface.sock")).unwrap();
    writeln!(c, "{}", serde_json::json!({"op": "pick", "app": app})).unwrap();
    let r = c.try_clone().unwrap();
    let h = std::thread::spawn(move || {
        let mut line = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(r), &mut line).ok();
        serde_json::from_str(&line).unwrap_or(Value::Null)
    });
    (c, h)
}

/// The owner PC's layout (4K at 2x, a home with Documents, Downloads, layouts, thunderbird, wallpapers): a press on the
/// Downloads row goes into Downloads, and Open then gives Downloads. A press on Open at once gives the folder shown.
fn on_a_4k_screen_the_downloads_row_then_open_gives_downloads() {
    let mut rig = Rig::sized("4k", 3840, 2160, 2.0);
    let (_keep, answer) = ask_door(&rig.dir, "org.sankasi.files");
    rig.picker_up();
    let l = rig
        .state
        .consent
        .picker
        .as_ref()
        .unwrap()
        .layout
        .clone()
        .unwrap();
    assert_eq!(l.size, (3840, 2160));
    assert!(
        l.rows.len() >= 7,
        "every folder of the home is a row at 4K: {}",
        l.rows.len()
    );
    let downloads = rig
        .state
        .consent
        .picker
        .as_ref()
        .unwrap()
        .fp
        .dirs()
        .iter()
        .position(|d| d == "Downloads")
        .unwrap();
    rig.click_on(Hit::Row(downloads));
    assert_eq!(
        rig.state.consent.picker.as_ref().unwrap().fp.dir(),
        rig.home.join("Downloads").canonicalize().unwrap(),
        "the press went into Downloads"
    );
    rig.click_on(Hit::Open);
    let t0 = Instant::now();
    while rig.state.consent.picker.is_some() {
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "the picker did not close"
        );
        rig.pass();
    }
    let v = answer.join().unwrap();
    assert_eq!(
        v["path"],
        rig.home
            .join("Downloads")
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .as_ref(),
        "{v}"
    );
    assert_eq!(v["token"].as_str().unwrap().len(), 96);
}

/// One request at a time, and a finished or abandoned request frees the door: after an answer, after the runtime
/// hangs up while the picker is up, and after it hangs up while queued, the next request gets its picker.
fn a_finished_or_abandoned_request_frees_the_door() {
    let mut rig = Rig::new("wedge");
    // 1. answered (Open on the folder shown)
    let (_c1, a1) = ask_door(&rig.dir, "org.sankasi.files");
    rig.picker_up();
    rig.click_on(Hit::Open);
    let t0 = Instant::now();
    while !a1.is_finished() {
        assert!(t0.elapsed() < Duration::from_secs(10));
        rig.pass();
    }
    assert!(a1.join().unwrap()["token"].is_string());
    // 2. abandoned while the picker is up: the runtime goes away
    let (c2, _a2) = ask_door(&rig.dir, "org.sankasi.files");
    rig.picker_up();
    // 3. a second request queues behind it, and is abandoned too
    let (c3, _a3) = ask_door(&rig.dir, "org.sankasi.settings");
    rig.pass();
    // the runtime goes away (its reader's copy of the socket closes with it)
    c2.shutdown(std::net::Shutdown::Both).unwrap();
    c3.shutdown(std::net::Shutdown::Both).unwrap();
    rig.until("the abandoned picker is closed", |r| {
        r.state.consent.picker.is_none()
    });
    for _ in 0..40 {
        rig.pass();
    }
    assert!(
        rig.state.consent.picker.is_none(),
        "the abandoned queued request did not get a picker"
    );
    // 4. and the door still serves
    let (_c4, a4) = ask_door(&rig.dir, "org.sankasi.files");
    rig.picker_up();
    assert_eq!(
        rig.state.consent.picker.as_ref().unwrap().fp.app_id,
        "org.sankasi.files"
    );
    rig.click_on(Hit::Cancel);
    let t0 = Instant::now();
    while !a4.is_finished() {
        assert!(t0.elapsed() < Duration::from_secs(10));
        rig.pass();
    }
    assert_eq!(a4.join().unwrap(), serde_json::json!({}));
}

/// One test: the rigs share the process's environment (the runtime directory), so they run one after the other.
#[test]
fn the_compositor_picker_end_to_end() {
    a_press_on_open_in_the_compositors_picker_gives_the_app_exactly_that_folder();
    cancel_and_escape_give_the_app_nothing();
    a_press_before_the_picker_is_armed_chooses_nothing();
    open_with_is_a_yes_or_no_about_one_file();
    the_window_has_the_focus_again_when_the_picker_closes();
    the_open_door_costs_nothing_while_idle();
    on_a_4k_screen_the_downloads_row_then_open_gives_downloads();
    a_finished_or_abandoned_request_frees_the_door();
}

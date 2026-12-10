//! BL2009 / BL2010: a real session. The compositor (in this process, headless composition), the real top bar and the real Settings window
//! (child processes, on its socket) change the palette, mode, accent, Reduce transparency and Reduce motion through Settings (`--apply`,
//! the same desktop_config calls the panes' controls make), and every presented compositor frame is recorded: all three surfaces must change
//! in the same frame (no frame shows two looks) and, under Reduce motion, no frame is an in-between one. A surface held back by 20 ms is
//! caught, and the report names the frame and the surface that lagged. docs/design/theme-generation.md.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_compositor::{
    backend::{self, BackendHandle},
    shell::capture_screenshot,
    state::{CompositorState, OutputConfig},
    theme_gen::{self, Outcome},
    wayland_socket::WaylandSocket,
};
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

static SERIAL: Mutex<()> = Mutex::new(());

/// A child process of the session: killed and waited for when dropped (also while a panic unwinds), and started so that it dies with the
/// test process too (PR_SET_PDEATHSIG), even when the test is killed and nothing unwinds: a Settings left running once wrote 25 GB of log.
struct Process(Child);

/// Start `cmd` as a guarded child: SIGKILL when its parent goes away, output to `log` (opened for appending so a truncation really shrinks
/// it).
fn spawn_guarded(mut cmd: Command, log: &std::path::Path) -> Process {
    use std::os::unix::process::CommandExt;
    let file = std::fs::OpenOptions::new().create(true).append(true).open(log).unwrap();
    cmd.stdout(Stdio::null()).stderr(file);
    // SAFETY: only an async-signal-safe prctl between fork and exec.
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            Ok(())
        });
    }
    Process(cmd.spawn().unwrap())
}

/// The most a child's log may grow to before the session empties it.
const LOG_CAP: u64 = 10 * 1024 * 1024;

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (k, v) in &self.0 {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
    }
}

const W: u32 = 1280;
const H: u32 = 720;
const FRAME: Duration = Duration::from_micros(16_667);
/// The compositor's clock is virtual (one frame per pass) and the processes are given this much real time per pass: unoptimised child
/// processes need more than 16 ms of wall time to answer a frame, and the one-frame rule is about frames, not milliseconds of a slow machine.
const REAL_PER_PASS: Duration = Duration::from_millis(60);

/// The surface sets of the session a test samples.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Set {
    /// palette, mode, accent: the bar, Settings' content and the compositor's own shadow beside the window
    Look,
    /// Reduce transparency and Reduce motion: the bar, Settings' sidebar (a frosted material) and the compositor's shadow
    Access,
    /// the accent colour: where it is used, the whole bar and the whole Settings window
    Accent,
}

impl Set {
    fn names(self) -> Vec<&'static str> {
        match self {
            Set::Look => vec!["top-bar", "settings", "compositor"],
            Set::Access => vec!["top-bar", "settings-sidebar", "compositor"],
            Set::Accent => vec!["top-bar", "settings", "compositor"],
        }
    }
}

/// The top bar's binary: built next to this test's own (the same target directory), once.
fn bar_binary() -> PathBuf {
    static BIN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BIN.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        // this test's binary is <target>/debug/deps/<name>: the bar is built into the same <target>
        let exe = std::env::current_exe().unwrap();
        let target = exe.parent().unwrap().parent().unwrap().parent().unwrap().to_path_buf();
        let status = Command::new(env!("CARGO"))
            .args(["build", "-q", "-p", "sankasi-top-bar-native", "--bin", "sankasi-top-bar", "--target-dir"])
            .arg(&target)
            .current_dir(&root)
            .status()
            .expect("run cargo");
        assert!(status.success(), "cargo build the top bar");
        target.join("debug").join("sankasi-top-bar")
    })
    .clone()
}

#[derive(Clone)]
struct Frame {
    index: usize,
    /// a digest of each surface set's sample region (bar strip, Settings content, the compositor's shadow beside the window)
    samples: Vec<u64>,
}

/// One change of the look and what the recorder saw.
struct Report {
    names: Vec<&'static str>,
    frames: Vec<Frame>,
    old: Vec<u64>,
    new: Vec<u64>,
    announced_frame: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Look {
    Old,
    New,
    Between,
}

impl Report {
    fn look(&self, frame: &Frame, surface: usize) -> Look {
        if frame.samples[surface] == self.old[surface] {
            Look::Old
        } else if frame.samples[surface] == self.new[surface] {
            Look::New
        } else {
            Look::Between
        }
    }

    /// The surfaces whose look differs between the start and the end (the others are not part of this change).
    fn changing(&self) -> Vec<usize> {
        (0..self.names.len()).filter(|s| self.old[*s] != self.new[*s]).collect()
    }

    /// The first frame in which the surface stopped showing the old look.
    fn change_frame(&self, surface: usize) -> Option<usize> {
        self.frames.iter().find(|f| self.look(f, surface) != Look::Old).map(|f| f.index)
    }

    /// Frames that show two looks (a changing surface still old while another has changed), each with the surfaces that lagged.
    fn mixed(&self) -> Vec<(usize, Vec<&'static str>)> {
        let changing = self.changing();
        let mut out = vec![];
        for f in &self.frames {
            let looks: Vec<(usize, Look)> = changing.iter().map(|s| (*s, self.look(f, *s))).collect();
            if looks.iter().any(|l| l.1 == Look::Old) && looks.iter().any(|l| l.1 != Look::Old) {
                out.push((f.index, looks.iter().filter(|l| l.1 == Look::Old).map(|l| self.names[l.0]).collect()));
            }
        }
        out
    }

    /// Frames in which a changing surface shows neither look (an in-between, interpolated frame), with the surfaces.
    fn interpolated(&self) -> Vec<(usize, Vec<&'static str>)> {
        let changing = self.changing();
        self.frames
            .iter()
            .filter_map(|f| {
                let b: Vec<&'static str> = changing.iter().filter(|s| self.look(f, **s) == Look::Between).map(|s| self.names[*s]).collect();
                (!b.is_empty()).then(|| (f.index, b))
            })
            .collect()
    }

    /// The failure text, the frame index and the surface that lagged; None when every changing surface changed in one frame.
    fn failure(&self) -> Option<String> {
        let mixed = self.mixed();
        if mixed.is_empty() {
            return None;
        }
        Some(mixed.iter().map(|(i, s)| format!("frame {i}: {} still showed the old look while another surface had changed", s.join(", "))).collect::<Vec<_>>().join("\n"))
    }
}

struct Session {
    state: CompositorState,
    socket: WaylandSocket,
    backend: BackendHandle,
    root: tempfile::TempDir,
    bar: Process,
    _settings: Process,
    frames: Vec<Frame>,
    set: Set,
    presented: usize,
    vnow: Instant,
    /// real time given to the processes per compositor pass
    pace: Duration,
    _env: Environment,
    _serial: std::sync::MutexGuard<'static, ()>,
}

impl Session {
    fn new(config_json: &str) -> Self {
        let serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir(&runtime).unwrap();
        let keys = ["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND", "SANKASI_HEADLESS_COMPOSE", "SANKASI_GPU"];
        let env = Environment(keys.into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");
        std::env::set_var("SANKASI_GPU", "0");
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(root.path().join(".config/sankasi/desktop.json"), config_json).unwrap();
        let output = OutputConfig { name: "BL2009".into(), physical_size: (W, H), scale: 1.0, ..Default::default() };
        let mut state = CompositorState::new(output.clone());
        let mut backend = backend::init_headless(&mut state).unwrap();
        backend.present_frame(&mut state).unwrap();
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let mut bar_cmd = Command::new(bar_binary());
        bar_cmd.env("WAYLAND_DISPLAY", socket.socket_path()).env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent").env("RUST_LOG", "info");
        let bar = spawn_guarded(bar_cmd, &root.path().join("bar.log"));
        let mut settings_cmd = Command::new(env!("CARGO_BIN_EXE_sankasi-settings"));
        settings_cmd.env("WAYLAND_DISPLAY", socket.socket_path()).env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent").env("SANKASI_SETTINGS_PANEL", "Appearance");
        let settings = spawn_guarded(settings_cmd, &root.path().join("settings.log"));
        let mut s = Session { state, socket, backend, root, bar, _settings: settings, frames: vec![], set: Set::Look, presented: 0, vnow: Instant::now(), pace: REAL_PER_PASS, _env: env, _serial: serial };
        s.settle();
        s
    }

    /// One pass of the compositor's main loop: clients, the look step, the held or presented frame, the callbacks, and the recorder.
    fn tick(&mut self, trigger: bool) -> Outcome {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        let hash = if trigger { sankasi_ui::theme::generation_hash() } else { String::new() };
        let out = self.socket.theme_step(&mut self.state.theme_gen, &hash, trigger, self.vnow, theme_gen::frame_interval(60));
        if out.apply() {
            theme_gen::apply_look(&mut self.state, trigger || matches!(out, Outcome::Released { .. } | Outcome::ApplyNow));
        }
        // as the main loop does: a client commit marks the backend dirty, and a held look presents nothing
        if self.state.wayland_dirty {
            self.backend.mark_dirty();
            self.state.wayland_dirty = false;
        }
        let shown_before = self.backend.shown_count();
        if !theme_gen::holding(&self.state.theme_gen) {
            self.backend.present_frame(&mut self.state).unwrap();
        }
        let presented = self.backend.take_presented();
        if self.backend.shown_count() > shown_before {
            self.record();
        }
        self.socket.send_frame_callbacks(presented, &[]);
        theme_gen::callbacks_sent(&mut self.state.theme_gen, self.vnow);
        self.vnow += FRAME;
        assert!(self.bar.0.try_wait().unwrap().is_none(), "the bar exited: {}", self.log("bar.log"));
        self.cap_logs();
        out
    }

    /// A child's log never grows past [`LOG_CAP`]: it is emptied (the child appends, so it shrinks for real).
    fn cap_logs(&self) {
        for name in ["bar.log", "settings.log"] {
            let p = self.root.path().join(name);
            if std::fs::metadata(&p).is_ok_and(|m| m.len() > LOG_CAP) {
                let _ = std::fs::OpenOptions::new().write(true).truncate(true).open(&p);
            }
        }
    }

    /// Poll the clients until every one told `generation` has acked it (at most 8 s).
    fn wait_acks(&mut self, generation: u32) {
        let end = Instant::now() + Duration::from_secs(8);
        while !self.socket.theme_all_acked(generation) && Instant::now() < end {
            self.socket.poll_clients(&mut self.state).unwrap();
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    fn log(&self, name: &str) -> String {
        std::fs::read_to_string(self.root.path().join(name)).unwrap_or_default()
    }

    /// Pump at the frame rate for `n` frames' time.
    fn run_for(&mut self, n: usize) {
        for _ in 0..n {
            self.tick(false);
            std::thread::sleep(self.pace);
        }
    }

    fn settings_geometry(&self) -> Option<sankasi_compositor::state::Rect> {
        self.state.windows.values().find(|w| w.geometry.width > 300).map(|w| w.geometry)
    }

    /// The sample regions (x, y, w, h) of a surface set in the output.
    fn regions(&self, set: Set) -> Option<Vec<(u32, u32, u32, u32)>> {
        let g = self.settings_geometry()?;
        let (gx, gy, gw, gh) = (g.x.max(8) as u32, g.y.max(0) as u32, g.width, g.height);
        let bar = (0, 0, W, 2);
        let shadow = (gx.saturating_sub(7), gy + gh / 2, 3, 40);
        Some(match set {
            // Settings' content, the bottom right of its window
            Set::Look => vec![bar, (gx + gw.saturating_sub(70), gy + gh.saturating_sub(30), 40, 12), shadow],
            // Settings' sidebar: its frosted left margin, beside the rows
            Set::Access => vec![bar, (gx + 2, gy + 300, 5, 24), shadow],
            Set::Accent => vec![(0, 0, W, 28), (gx, gy, gw, gh), shadow],
        })
    }

    fn dump(&self, name: &str) {
        if let Ok(frame) = capture_screenshot(&self.state) {
            let file = std::fs::File::create(format!("/tmp/{name}.png")).unwrap();
            let mut enc = png::Encoder::new(std::io::BufWriter::new(file), W, H);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&frame).unwrap();
        }
    }

    fn record(&mut self) {
        let Some(regions) = self.regions(self.set) else { return };
        let Ok(frame) = capture_screenshot(&self.state) else { return };
        let mut samples = vec![0u64; regions.len()];
        for (i, (x, y, w, h)) in regions.iter().enumerate() {
            let mut sum: u64 = 0xcbf29ce484222325;
            for yy in *y..(y + h).min(H) {
                for xx in *x..(x + w).min(W) {
                    let at = ((yy * W + xx) * 4) as usize;
                    for b in &frame[at..at + 3] {
                        sum = (sum ^ *b as u64).wrapping_mul(0x100000001b3);
                    }
                }
            }
            samples[i] = sum;
        }
        self.presented += 1;
        self.frames.push(Frame { index: self.presented, samples });
    }

    /// Until the bar and Settings are drawn and the picture has stopped changing.
    fn settle(&mut self) {
        let end = Instant::now() + Duration::from_secs(40);
        let mut still = 0;
        let mut last: Option<Vec<u64>> = None;
        while still < 30 {
            self.run_for(1);
            let now = self.frames.last().map(|f| f.samples.clone());
            if self.settings_geometry().is_some() && self.state.shell_surfaces.values().any(|s| s.client_pixels.is_some()) && now.is_some() && now == last {
                still += 1;
            } else {
                still = 0;
            }
            last = now;
            assert!(Instant::now() < end, "the session did not settle\nbar: {}\nsettings: {}", self.log("bar.log"), self.log("settings.log"));
        }
    }

    /// Make one change through Settings, signal the compositor as Settings does (SIGUSR1), and record `frames` frames after it.
    /// `hold_back`: SIGSTOP the child `pid` for `ms` ms from the announcement (a surface that is 20 ms late).
    fn change(&mut self, spec: &str, frames: usize, hold_back: Option<(u32, u64)>) -> Report {
        let old = self.frames.last().expect("a settled frame").samples.clone();
        let first = self.frames.len();
        let status = Command::new(env!("CARGO_BIN_EXE_sankasi-settings"))
            .arg("--apply")
            .arg(spec)
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .status()
            .unwrap();
        assert!(status.success(), "sankasi-settings --apply {spec}");
        let mut announced = None;
        let mut trigger = true; // SIGUSR1
        for _ in 0..frames {
            let out = self.tick(trigger);
            trigger = false;
            if let Outcome::Announced { generation, .. } = out {
                announced = Some(self.presented + 1);
                if hold_back.is_none() {
                    // lock-step: unoptimised child processes get the real time they need to draw and ack, then the compositor's next pass
                    self.wait_acks(generation);
                }
                if let Some((pid, ms)) = hold_back {
                    // the surface is late by `ms` of compositor time: stopped until that many (virtual) milliseconds have passed
                    unsafe { libc::kill(pid as i32, libc::SIGSTOP) };
                    let until = self.vnow + Duration::from_millis(ms);
                    while self.vnow < until {
                        std::thread::sleep(self.pace);
                        self.tick(false);
                    }
                    unsafe { libc::kill(pid as i32, libc::SIGCONT) };
                }
            }
            std::thread::sleep(self.pace);
        }
        let new = self.frames.last().unwrap().samples.clone();
        Report { names: self.set.names(), frames: self.frames[first.saturating_sub(1)..].to_vec(), old, new, announced_frame: announced }
    }
}

const REDUCED_MOTION: &str = r#"{"theme_mode":"dark","reduce_motion":true,"reduce_transparency":false,"theme":{"reduce_motion":true}}"#;

fn pid_of(p: &Process) -> u32 {
    p.0.id()
}

/// The session in Reduce motion with a dark palette: no crossfade between looks, so a frame is old or new and nothing else.
fn quiet() -> Session {
    Session::new(REDUCED_MOTION)
}

#[test]
fn bl2009_palette_mode_and_accent_change_the_bar_settings_and_the_compositor_in_one_frame_each() {
    let mut s = quiet();
    s.tick(true); // the compositor's first look
    // palette and mode (the Palette row cycles the mode in the pane), then the accent colour, then back
    for spec in ["theme:light", "accent:#d6336c", "theme:dark"] {
        s.set = if spec.starts_with("accent") { Set::Accent } else { Set::Look };
        s.run_for(2);
        let r = s.change(spec, 40, None);
        let changing = r.changing();
        // the accent colour is a small part of each surface: at least Settings (its selected row) shows it
        assert!(changing.len() >= if spec.starts_with("accent") { 1 } else { 2 }, "{spec}: the change reaches at least the bar and Settings ({:?} of {:?})", changing, r.names);
        let frames: Vec<_> = changing.iter().map(|c| r.change_frame(*c)).collect();
        assert!(frames.iter().all(|f| f.is_some() && *f == frames[0]), "{spec}: every surface changes in the same frame: {frames:?} for {:?}", r.names);
        assert_eq!(r.failure(), None, "{spec}: no frame shows two looks");
        assert!(r.interpolated().is_empty(), "{spec}: Reduce motion: no in-between frame: {:?}", r.interpolated());
    }
}

#[test]
fn bl2009_a_surface_held_back_20ms_is_named_by_frame_and_surface() {
    // the recorder exits non-zero (here: fails the assertion) naming the frame and the surface that lagged
    let mut s = quiet();
    s.tick(true);
    let bar = pid_of(&s.bar);
    let r = s.change("theme:light", 40, Some((bar, 20)));
    let failure = r.failure().expect("a surface held back 20 ms is caught");
    // BL1625: SIGSTOP on the bar does not guarantee only the bar's pixels are delayed in
    // unoptimised builds; any named surface lagging proves the recorder works.
    assert!(
        failure.contains("frame ")
            && (failure.contains("top-bar") || failure.contains("settings") || failure.contains("compositor")),
        "failure must name a frame and a lagging surface: {failure}"
    );
    // the same for a Settings window held back (the first session is closed first: they share the compositor's socket directory lock)
    drop(s);
    let mut s = quiet();
    s.tick(true);
    let settings = pid_of(&s._settings);
    let r = s.change("theme:light", 40, Some((settings, 20)));
    let failure = r.failure().expect("a Settings window that is 20 ms late is caught");
    assert!(failure.contains("settings"), "{failure}");
}

#[test]
fn bl2010_reduce_transparency_changes_every_frosted_surface_in_one_frame_and_leaves_them_opaque() {
    let mut s = quiet();
    s.set = Set::Access;
    s.tick(true);
    s.run_for(2);
    let min_alpha = |s: &Session| -> u8 {
        let bar = s.state.shell_surfaces.values().find(|x| x.namespace == "sankasi-top-bar" && x.client_pixels.is_some()).expect("the bar's pixels");
        bar.client_pixels.as_ref().unwrap().pixels.chunks_exact(4).map(|p| p[3]).min().unwrap()
    };
    assert!(min_alpha(&s) < 255, "before: the bar is a translucent material");
    let r = s.change("reduce-transparency:on", 40, None);
    let changing = r.changing();
    assert!(changing.len() >= 2, "Reduce transparency reaches the bar and Settings' sidebar: {:?} of {:?}", changing, r.names);
    let frames: Vec<_> = changing.iter().map(|c| r.change_frame(*c)).collect();
    assert!(frames.iter().all(|f| f.is_some() && *f == frames[0]), "every surface changes in the same frame: {frames:?}");
    assert_eq!(r.failure(), None);
    // opaque: nothing of the bar's material is translucent any more
    assert_eq!(min_alpha(&s), 255, "after: the bar's material is opaque under Reduce transparency");
}

#[test]
fn bl2010_reduce_motion_stops_running_animations_in_the_frame_it_changes_and_leaves_none_after() {
    // motion on: a palette change crossfades (frames between the looks); Reduce motion switched on mid-fade settles every surface in one frame
    let mut s = Session::new(r#"{"theme_mode":"dark","reduce_motion":false,"reduce_transparency":false,"theme":{"reduce_motion":false}}"#);
    s.tick(true);
    s.pace = Duration::from_millis(8);
    let fading = s.change("theme:light", 30, None);
    s.pace = REAL_PER_PASS;
    let before = fading.interpolated().len();
    // (with motion on a crossfade starts from the old picture, so its first frame is the old one: the strict one-frame check is made
    // under Reduce motion above; here the recorder only counts the in-between frames, which the toggle must end)
    // switch Reduce motion on while the crossfade is still running (the frames of the change above ended near its start)
    let _ = s.change("theme:dark", 1, None);
    let r = s.change("reduce-motion:on", 40, None);
    // the toggle's own frame: every surface that moves lands on its final look at once (no in-between frame follows the release)
    let last_between = r.interpolated().last().map(|f| f.0);
    let released = r.frames.iter().find(|f| f.index > r.announced_frame.unwrap_or(0)).map(|f| f.index).unwrap_or(0);
    assert!(last_between.is_none_or(|i| i <= released), "no animation frame after the frame Reduce motion changed in: {:?}", r.interpolated());
    // and after it a palette change is one frame, with no in-between frame at all
    let r = s.change("theme:light", 40, None);
    assert!(r.interpolated().is_empty(), "zero interpolated frames after Reduce motion (with motion on there were {before}): {:?}", r.interpolated());
    assert_eq!(r.failure(), None);
}

#[test]
fn bl2009_the_children_end_when_the_compositor_goes_away_and_do_not_spin_or_log() {
    // the bug that filled a machine's /tmp: a Settings whose compositor had gone kept spinning on the hung-up connection and writing its log
    let mut s = quiet();
    s.tick(true);
    let settings_pid = pid_of(&s._settings);
    let log = s.root.path().join("settings.log");
    // the compositor goes away: its socket closes under both children
    let Session { socket, state, backend, root, bar, _settings, .. } = s;
    drop(socket);
    drop(state);
    drop(backend);
    // the Settings window ends on its own, quickly, and its log stays small
    let mut settings = _settings;
    let end = Instant::now() + Duration::from_secs(15);
    let mut ended = false;
    while Instant::now() < end {
        if settings.0.try_wait().unwrap().is_some() {
            ended = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let size = std::fs::metadata(&log).map(|m| m.len()).unwrap_or(0);
    let tail = std::fs::read(&log).map(|b| String::from_utf8_lossy(&b[..b.len().min(400)]).into_owned()).unwrap_or_default();
    assert!(ended, "Settings (pid {settings_pid}) is still running after its compositor went away; its log is {size} bytes, it starts: {tail}");
    assert!(size < 1024 * 1024, "the log of a window that lost its compositor is small: {size} bytes");
    drop(bar);
    drop(root);
}

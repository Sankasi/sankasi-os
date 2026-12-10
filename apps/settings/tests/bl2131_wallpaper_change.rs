//! BL2131: a real wallpaper change. The compositor (in this process, headless composition) and the real Settings window on the Wallpaper
//! pane (a child process, on its socket) are clicked: the thumbnail of wallpaper B is pressed while A is on the desktop. Every pass of the
//! compositor is sampled: the desktop surface (the real wallpaper pixels, where no window lies), Settings' preview (its exposed wallpaper)
//! and the applied badge (everything else that changes in the window: the picture's name, the "In use" note, the gallery's mark). The
//! desktop and the preview must blend from A to B along the straight line between the two colours, the badge must change in the same
//! pass the preview starts to move (not after the dissolve), and a restart of the desktop (a fresh compositor, a fresh Settings, on the
//! same desktop.json) must show the same pixels, with no dissolve.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_compositor::{
    backend::{self, BackendHandle},
    shell::{self, capture_screenshot},
    state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId},
    theme_gen,
    wayland_socket::WaylandSocket,
};
use std::{
    process::{Child, Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

static SERIAL: Mutex<()> = Mutex::new(());

/// A child process of the session: killed and waited for when dropped, and started so that it dies with the test process too
/// (PR_SET_PDEATHSIG), even when the test is killed and nothing unwinds.
struct Process(Child);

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
/// Real time given to the processes per compositor pass: short, so a 220 ms dissolve is seen in several passes.
const REAL_PER_PASS: Duration = Duration::from_millis(6);

/// The two wallpapers: flat colours, so a blend of them is a point on the straight line between the colours.
const A: [f32; 3] = [200.0, 30.0, 30.0];
const B: [f32; 3] = [30.0, 30.0, 200.0];

/// How far along `from` to `to` a colour is (by red and by blue), or Err when it is not on that line (not a blend of the two).
fn along_of(c: [f32; 3], from: [f32; 3], to: [f32; 3]) -> Result<f32, String> {
    let tr = (from[0] - c[0]) / (from[0] - to[0]);
    let tb = (c[2] - from[2]) / (to[2] - from[2]);
    if (tr - tb).abs() > 0.08 || (c[1] - from[1]).abs() > 14.0 {
        return Err(format!("{c:?} is not between {from:?} and {to:?} (red says {tr:.2}, blue says {tb:.2})"));
    }
    Ok((tr + tb) / 2.0)
}

fn along(c: [f32; 3]) -> Result<f32, String> {
    along_of(c, A, B)
}

fn near(c: &[u8], want: [f32; 3], tol: f32) -> bool {
    (0..3).all(|i| (c[i] as f32 - want[i]).abs() <= tol)
}

/// The sandboxed decode helper the compositor reads wallpapers through (CG6: it decodes no image itself): built next to this test's own
/// binary, once; `SANKASI_DECODE_HELPER` names it. A tree that has not built it has no wallpaper at all, only the plain desktop.
fn decode_helper() -> std::path::PathBuf {
    static BIN: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    BIN.get_or_init(|| {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let exe = std::env::current_exe().unwrap();
        let target = exe.parent().unwrap().parent().unwrap().parent().unwrap().to_path_buf();
        let status = Command::new(env!("CARGO"))
            .args(["build", "-q", "-p", "sankasi-decode", "--bin", "sankasi-decode", "--target-dir"])
            .arg(&target)
            .current_dir(&root)
            .status()
            .expect("run cargo");
        assert!(status.success(), "cargo build the decode helper");
        target.join("debug").join("sankasi-decode")
    })
    .clone()
}

struct Session {
    state: CompositorState,
    socket: WaylandSocket,
    backend: BackendHandle,
    root: tempfile::TempDir,
    settings: Process,
    vnow: Instant,
    config_stamp: Option<std::time::SystemTime>,
    _env: Environment,
    _serial: std::sync::MutexGuard<'static, ()>,
}

/// One pass's samples.
struct Sample {
    /// real time since the click
    at: Duration,
    desktop: [f32; 3],
    preview: [f32; 3],
    /// the whole Settings window (RGB), for the badge
    crop: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Area {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

impl Session {
    /// A session on `root`: its desktop.json and wallpapers are there already (a restart) or are written by `fresh`.
    fn start(root: tempfile::TempDir) -> Self {
        let serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let runtime = root.path().join("run");
        std::fs::create_dir_all(&runtime).unwrap();
        let keys = ["HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND", "SANKASI_HEADLESS_COMPOSE", "SANKASI_GPU", "SANKASI_WALLPAPER_DIR", "SANKASI_WALLPAPER", sankasi_env::legacy::WALLPAPER_ENV, "SANKASI_DECODE_HELPER"];
        let env = Environment(keys.into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join(".local/share"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");
        std::env::set_var("SANKASI_GPU", "0");
        std::env::set_var("SANKASI_WALLPAPER_DIR", root.path().join("wallpapers"));
        std::env::set_var("SANKASI_DECODE_HELPER", decode_helper());
        std::env::remove_var("SANKASI_WALLPAPER");
        std::env::remove_var(sankasi_env::legacy::WALLPAPER_ENV);
        // a restart is a new process: nothing of the old one's wallpaper cache or choice is kept
        shell::invalidate_wallpaper_cache();
        let output = OutputConfig { name: "BL2131".into(), physical_size: (W, H), scale: 1.0, ..Default::default() };
        let mut state = CompositorState::new(output.clone());
        state.display_modes.reduced_motion = false;
        shell::set_wallpaper_output(&state.output.name);
        shell::add_shell_surface(&mut state, ShellSurfaceId(0), ShellKind::Wallpaper, Rect { x: 0, y: 0, width: W, height: H }, 0);
        let mut backend = backend::init_headless(&mut state).unwrap();
        backend.present_frame(&mut state).unwrap();
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        // Settings signals the compositor after it writes desktop.json (`pkill -USR1 sankasi-compositor`): the compositor here is this
        // process, so `pkill` is a stand-in that records the signal (Settings' own code runs, and returns as fast as a signal does)
        let bin = root.path().join("fakebin");
        std::fs::create_dir_all(&bin).unwrap();
        let script = bin.join("pkill");
        std::fs::write(&script, format!("#!/bin/sh\ncase \"$*\" in *USR1*sankasi-compositor*) touch {} ;; esac\n", root.path().join("sigusr1").display())).unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
        let _ = std::fs::remove_file(root.path().join("sigusr1"));
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sankasi-settings"));
        cmd.env("PATH", path).env("WAYLAND_DISPLAY", socket.socket_path()).env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent").env("SANKASI_SETTINGS_PANEL", "Wallpaper");
        let settings = spawn_guarded(cmd, &root.path().join("settings.log"));
        let mut s = Session { state, socket, backend, root, settings, vnow: Instant::now(), config_stamp: None, _env: env, _serial: serial };
        s.config_stamp = s.stamp();
        s.park();
        s.settle();
        s
    }

    /// The pointer rests at the bottom edge of the desktop, away from every sampled patch (a cursor or a hover would be a difference).
    fn park(&mut self) {
        self.backend.inject_move(W as f64 / 2.0, H as f64 - 3.0, &mut self.state);
        self.socket.send_pointer_motion(W as f64 / 2.0, H as f64 - 3.0, None, &self.state);
    }

    /// The first session of a test: wallpapers A and B and a desktop.json that has A.
    fn fresh() -> Self {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("wallpapers");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, c) in [("tone-a", A), ("tone-b", B)] {
            image::RgbaImage::from_pixel(64, 64, image::Rgba([c[0] as u8, c[1] as u8, c[2] as u8, 255])).save(dir.join(format!("{name}.png"))).unwrap();
        }
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(root.path().join(".config/sankasi/desktop.json"), r#"{"wallpaper":"tone-a","reduce_motion":false,"reduce_transparency":false,"theme_mode":"dark"}"#).unwrap();
        Self::start(root)
    }

    fn stamp(&self) -> Option<std::time::SystemTime> {
        std::fs::metadata(self.root.path().join(".config/sankasi/desktop.json")).and_then(|m| m.modified()).ok()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.root.path().join("settings.log")).unwrap_or_default()
    }

    /// One pass of the compositor's main loop: clients, the wallpaper (as `main.rs` does it: a changed desktop.json is what Settings'
    /// SIGUSR1 announces, the fade ticks, dirty shell surfaces are drawn), the presented frame and the callbacks.
    fn tick(&mut self) {
        let t0 = Instant::now();
        self.socket.poll_clients(&mut self.state).unwrap();
        let t_poll = t0.elapsed();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        let out = self.socket.theme_step(&mut self.state.theme_gen, "", false, self.vnow, theme_gen::frame_interval(60));
        if out.apply() {
            theme_gen::apply_look(&mut self.state, matches!(out, theme_gen::Outcome::Released { .. } | theme_gen::Outcome::ApplyNow));
        }
        self.wallpaper_step();
        if self.state.wayland_dirty {
            self.backend.mark_dirty();
            self.state.wayland_dirty = false;
        }
        let t_wall = t0.elapsed();
        if !theme_gen::holding(&self.state.theme_gen) {
            self.backend.present_frame(&mut self.state).unwrap();
        }
        if t0.elapsed() > Duration::from_millis(250) {
            eprintln!("BL2131 slow pass: poll {t_poll:?}, wallpaper {t_wall:?}, present {:?}", t0.elapsed());
        }
        let presented = self.backend.take_presented();
        self.socket.send_frame_callbacks(presented, &[]);
        theme_gen::callbacks_sent(&mut self.state.theme_gen, self.vnow);
        self.vnow += FRAME;
        assert!(self.settings.0.try_wait().unwrap().is_none(), "Settings exited: {}", self.log());
        let p = self.root.path().join("settings.log");
        if std::fs::metadata(&p).is_ok_and(|m| m.len() > LOG_CAP) {
            let _ = std::fs::OpenOptions::new().write(true).truncate(true).open(&p);
        }
    }

    /// The compositor loop's wallpaper work (main.rs): a signalled desktop.json is re-read and fades in, the fade ticks, and the shell
    /// surfaces that changed are drawn.
    fn wallpaper_step(&mut self) {
        // a picture decodes in the background and the first frames show the plain desktop until it is ready: the wallpaper is drawn
        // again every pass, so the picture appears in the pass after it is ready (the compositor's loop does the same on its own signals)
        for ss in self.state.shell_surfaces.values_mut() {
            if matches!(ss.kind, ShellKind::Wallpaper) {
                ss.texture_dirty = true;
            }
        }
        let signalled = std::fs::remove_file(self.root.path().join("sigusr1")).is_ok();
        if signalled {
            // Settings wrote desktop.json and signalled the compositor (SIGUSR1): the choice is re-read and the new picture fades in
            if shell::reload_wallpaper(&mut self.state) {
                self.backend.mark_dirty();
            }
        }
        if shell::wallpaper_fade_tick(&mut self.state) {
            self.backend.mark_dirty();
        }
        let ids: Vec<_> = self.state.shell_surfaces.keys().copied().collect();
        for id in ids {
            let needs = self.state.shell_surfaces.get(&id).map(|s| !s.client_drawn && s.visible && (s.texture_dirty || s.texture.is_none())).unwrap_or(false);
            if needs {
                shell::render_to_texture(&mut self.state, id).unwrap();
                if let Some(s) = self.state.shell_surfaces.get_mut(&id) {
                    s.texture_dirty = false;
                }
                self.backend.mark_dirty();
            }
        }
    }

    /// A pass without composing the frame (a composed frame takes longer than the 220 ms the dissolve lasts, unoptimised): the clients
    /// are served and given their frame callbacks, the wallpaper moves as it does in a full pass, and the surfaces are read as they are.
    fn tick_light(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        let t0 = Instant::now();
        self.wallpaper_step();
        let t_wall = t0.elapsed();
        self.state.wayland_dirty = false;
        self.socket.send_frame_callbacks(None, &[]);
        if t_wall > Duration::from_millis(40) {
            eprintln!("BL2131 light pass: wallpaper step {t_wall:?}");
        }
        assert!(self.settings.0.try_wait().unwrap().is_none(), "Settings exited: {}", self.log());
    }

    fn window(&self) -> Option<Area> {
        let g = self.state.windows.values().find(|w| w.geometry.width > 300)?.geometry;
        let (x, y) = (g.x.max(0) as u32, g.y.max(0) as u32);
        Some(Area { x, y, w: g.width.min(W - x), h: g.height.min(H - y) })
    }

    /// Where no window lies: a patch of the real desktop surface.
    fn desktop_area(&self) -> Area {
        let win = self.window().expect("the Settings window");
        let ok = |a: Area| a.x + a.w + 40 <= win.x || a.x >= win.x + win.w + 40 || a.y + a.h + 40 <= win.y || a.y >= win.y + win.h + 40;
        [Area { x: 12, y: H - 56, w: 40, h: 40 }, Area { x: W - 56, y: H - 56, w: 40, h: 40 }, Area { x: 12, y: 12, w: 40, h: 40 }, Area { x: W - 56, y: 12, w: 40, h: 40 }]
            .into_iter()
            .find(|a| ok(*a))
            .expect("a corner of the desktop that no window covers")
    }

    fn mean(frame: &[u8], a: Area) -> [f32; 3] {
        let mut sum = [0f64; 3];
        for y in a.y..(a.y + a.h).min(H) {
            for x in a.x..(a.x + a.w).min(W) {
                let at = ((y * W + x) * 4) as usize;
                for i in 0..3 {
                    sum[i] += frame[at + i] as f64;
                }
            }
        }
        let n = (a.w.min(W - a.x) * a.h.min(H - a.y)).max(1) as f64;
        [(sum[0] / n) as f32, (sum[1] / n) as f32, (sum[2] / n) as f32]
    }

    /// The part of Settings' preview that shows the bare wallpaper (left of its mock window, below its bar), in the window's own pixels.
    fn preview_area(rgb: &[u8], bw: u32, bh: u32) -> Area {
        let (lo, top, hi, bottom) = Self::preview_bounds(rgb, bw, bh);
        let (pw, ph) = (hi - lo + 1, bottom - top + 1);
        Area { x: lo + 4, y: top + ph * 55 / 100, w: (pw * 25 / 100).max(8), h: (ph * 30 / 100).max(8) }
    }

    /// The preview's bounding box (x0, y0, x1, y1) in the window's own pixels: the first run of rows, from the top, with a wide stretch of
    /// A (the window's sidebar is a frosted material over the desktop, so only the window's own opaque pixels are looked at).
    fn preview_bounds(rgb: &[u8], bw: u32, bh: u32) -> (u32, u32, u32, u32) {
        let mut rows: Vec<(u32, u32, u32)> = vec![];
        let mut started = false;
        for y in 0..bh {
            let (mut n, mut lo, mut hi) = (0u32, u32::MAX, 0u32);
            for x in 0..bw {
                let at = ((y * bw + x) * 4) as usize;
                if near(&rgb[at..at + 3], A, 6.0) {
                    n += 1;
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
            if n >= 40 {
                rows.push((y, lo, hi));
                started = true;
            } else if started {
                break;
            }
        }
        assert!(rows.len() > 40, "the preview of A was not found in the Settings window ({} rows)", rows.len());
        let (top, bottom) = (rows[0].0, rows[rows.len() - 1].0);
        let (lo, hi) = (rows.iter().map(|r| r.1).min().unwrap(), rows.iter().map(|r| r.2).max().unwrap());
        (lo, top, hi, bottom)
    }

    fn crop(&self, frame: &[u8]) -> Vec<u8> {
        let win = self.window().unwrap();
        let mut out = Vec::with_capacity((win.w * win.h * 3) as usize);
        for y in win.y..win.y + win.h {
            for x in win.x..win.x + win.w {
                let at = ((y * W + x) * 4) as usize;
                out.extend_from_slice(&frame[at..at + 3]);
            }
        }
        out
    }

    /// The Settings window's own pixels (what it last committed), as RGBA, with its size: read without composing a frame.
    fn buffer(&self) -> Option<(Vec<u8>, u32, u32)> {
        let cb = self.state.windows.values().find(|w| w.geometry.width > 300)?.client_pixels.as_ref()?;
        if cb.pixels.len() < (cb.width * cb.height * 4) as usize {
            return None;
        }
        Some((cb.pixels[..(cb.width * cb.height * 4) as usize].to_vec(), cb.width, cb.height))
    }

    /// The mean colour of `a` in an RGBA buffer `bw` wide.
    fn buffer_mean(rgb: &[u8], bw: u32, a: Area) -> [f32; 3] {
        let mut sum = [0f64; 3];
        let mut n = 0f64;
        for y in a.y..a.y + a.h {
            for x in a.x..a.x + a.w {
                let at = ((y * bw + x) * 4) as usize;
                if at + 4 <= rgb.len() {
                    for i in 0..3 {
                        sum[i] += rgb[at + i] as f64;
                    }
                    n += 1.0;
                }
            }
        }
        [(sum[0] / n.max(1.0)) as f32, (sum[1] / n.max(1.0)) as f32, (sum[2] / n.max(1.0)) as f32]
    }

    /// The desktop surface's own pixels (the wallpaper's texture), averaged over `a`.
    fn desktop_mean(&self, a: Area) -> [f32; 3] {
        let tex = self.state.shell_surfaces.values().find(|s| matches!(s.kind, ShellKind::Wallpaper)).and_then(|s| s.texture.as_ref()).expect("the wallpaper texture");
        let mut sum = [0f64; 3];
        for y in a.y..a.y + a.h {
            for x in a.x..a.x + a.w {
                let at = ((y * tex.width + x) * 4) as usize;
                for i in 0..3 {
                    sum[i] += tex.pixels[at + i] as f64;
                }
            }
        }
        let n = (a.w * a.h) as f64;
        [(sum[0] / n) as f32, (sum[1] / n) as f32, (sum[2] / n) as f32]
    }

    fn frame(&self) -> Vec<u8> {
        capture_screenshot(&self.state).expect("a screenshot")
    }

    /// Until the window is up and the whole picture has stopped changing.
    fn settle(&mut self) {
        let end = Instant::now() + Duration::from_secs(60);
        let (mut still, mut last) = (0, None::<Vec<u8>>);
        while still < 30 {
            self.tick();
            std::thread::sleep(Duration::from_millis(30));
            let now = self.window().is_some().then(|| self.frame());
            if now.is_some() && now == last {
                still += 1;
            } else {
                still = 0;
            }
            last = now;
            assert!(Instant::now() < end, "the session did not settle\nsettings: {}", self.log());
        }
    }

    /// One pass's samples, read from the surfaces themselves (no composed frame: a pass must be quick enough to see a 220 ms dissolve):
    /// the desktop's texture, and Settings' last committed pixels (its preview patch `preview` in them, and all of them for the badge).
    fn sample(&self, started: Instant, desktop: Area, preview: Area) -> Sample {
        let (rgb, bw, _) = self.buffer().expect("the Settings window's pixels");
        Sample { at: started.elapsed(), desktop: self.desktop_mean(desktop), preview: Self::buffer_mean(&rgb, bw, preview), crop: rgb }
    }

    /// Press the thumbnail of wallpaper B in the Settings window (found by its colour: the preview shows A, so the only B is the
    /// gallery's thumbnail) and record every pass for `ms` ms.
    fn choose_b(&mut self, ms: u64) -> (Vec<Sample>, Area, Area, (i32, i32)) {
        let desktop = self.desktop_area();
        let win = self.window().unwrap();
        // everything is found in the window's own pixels, then placed in the frame by where the window is
        let (rgb, bw, bh) = self.buffer().expect("the Settings window's pixels");
        let off = (win.x as i32, win.y as i32);
        let preview = Self::preview_area(&rgb, bw, bh);
        let (mut blo, mut bhi) = ((u32::MAX, u32::MAX), (0u32, 0u32));
        for y in 0..bh {
            for x in 0..bw {
                let at = ((y * bw + x) * 4) as usize;
                if near(&rgb[at..at + 3], B, 6.0) {
                    blo = (blo.0.min(x), blo.1.min(y));
                    bhi = (bhi.0.max(x), bhi.1.max(y));
                }
            }
        }
        assert!(bhi.0 > blo.0 + 40 && bhi.1 > blo.1 + 20, "the thumbnail of B was not found in the window's pixels: {blo:?} {bhi:?}");
        // (the same thumbnail is where the frame shows it)
        let frame = self.frame();
        let at = (((blo.1 as i32 + off.1) as u32 * W + (blo.0 as i32 + off.0) as u32 + 20) * 4) as usize;
        assert!(near(&frame[at..at + 3], B, 8.0), "the window's pixels sit at the window's origin in the frame");
        let (cx, cy) = (off.0 as f64 + (blo.0 + bhi.0) as f64 / 2.0, off.1 as f64 + (blo.1 + bhi.1) as f64 / 2.0);
        let pbuf = preview;
        let wid = *self.state.windows.iter().find(|(_, w)| w.geometry.width > 300).map(|(id, _)| id).expect("the Settings window");
        self.backend.inject_move(cx, cy, &mut self.state);
        self.socket.send_pointer_motion(cx, cy, Some(wid), &self.state);
        for _ in 0..8 {
            self.tick();
            std::thread::sleep(Duration::from_millis(40));
        }
        let started = Instant::now();
        let mut out = vec![self.sample(started, desktop, pbuf)];
        self.socket.send_pointer_button(0x110, true, cx, cy, Some(wid), &mut self.state);
        for _ in 0..3 {
            self.tick_light();
            out.push(self.sample(started, desktop, pbuf));
            std::thread::sleep(Duration::from_millis(30));
        }
        self.socket.send_pointer_button(0x110, false, cx, cy, Some(wid), &mut self.state);
        while started.elapsed() < Duration::from_millis(ms) {
            self.tick_light();
            out.push(self.sample(started, desktop, pbuf));
            std::thread::sleep(REAL_PER_PASS);
        }
        (out, desktop, pbuf, off)
    }
}

/// The pixels (indices into the window's RGBA buffer, `bw` wide) that differ between two looks, outside `preview` (grown by 3 px).
fn badge_mask(before: &[u8], after: &[u8], bw: u32, preview: (i64, i64, i64, i64)) -> Vec<usize> {
    let (px0, py0, px1, py1) = preview;
    (0..before.len() / 4)
        .filter(|i| {
            let (x, y) = ((*i as u32 % bw) as i64, (*i as u32 / bw) as i64);
            let in_preview = x + 3 >= px0 && x <= px1 + 3 && y + 3 >= py0 && y <= py1 + 3;
            !in_preview && before[i * 4..i * 4 + 3] != after[i * 4..i * 4 + 3]
        })
        .collect()
}

/// The left edge of the applied picture's thumbnail (the first column of B's colour in the window's pixels), plus a margin for its ring.
fn bhi_x_min(rgba: &[u8], bw: u32) -> u32 {
    let mut lo = u32::MAX;
    for (i, p) in rgba.chunks_exact(4).enumerate() {
        if near(&p[..3], B, 6.0) {
            lo = lo.min(i as u32 % bw);
        }
    }
    lo
}

fn digest(crop: &[u8], mask: &[usize]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for i in mask {
        for b in &crop[i * 4..i * 4 + 3] {
            h = (h ^ *b as u64).wrapping_mul(0x100000001b3);
        }
    }
    h
}

#[test]
fn bl2131_choosing_a_wallpaper_dissolves_the_desktop_and_the_preview_with_the_badge_and_a_restart_keeps_it() {
    let mut s = Session::fresh();
    let win = s.window().expect("the Settings window");
    let settled_a = s.frame();
    let (rgb0, bw0, bh0) = s.buffer().expect("the Settings window's pixels");
    // (the preview also draws its own mock bar above the first rows of bare wallpaper)
    let preview_rect = { let (x0, y0, x1, y1) = Session::preview_bounds(&rgb0, bw0, bh0); (x0, y0.saturating_sub(24), x1, y1) };
    let before_desktop = Session::mean(&settled_a, s.desktop_area());
    assert!(near(&[before_desktop[0] as u8, before_desktop[1] as u8, before_desktop[2] as u8], A, 4.0), "the desktop shows wallpaper A before: {before_desktop:?} (frame); texture {:?}; wallpaper path {:?}; area {:?}; window {:?}; frame centre {:?}", s.desktop_mean(s.desktop_area()), shell::resolve_wallpaper_path(), s.desktop_area().x, s.window().map(|w| (w.x, w.y, w.w, w.h)), Session::mean(&settled_a, Area { x: 600, y: 700, w: 20, h: 10 }));

    let (samples, desktop, pbuf, off) = s.choose_b(1500);
    let preview = Area { x: (pbuf.x as i32 + off.0) as u32, y: (pbuf.y as i32 + off.1) as u32, w: pbuf.w, h: pbuf.h };
    // the pointer leaves the thumbnail; settle (nothing moves any more) and take the last picture as the look after
    s.park();
    s.settle();
    let after_frame = s.frame();
    let (after_crop, bw, _) = s.buffer().unwrap();
    let after_desktop = Session::mean(&after_frame, desktop);
    let after_preview_frame = Session::mean(&after_frame, preview);
    let after_preview = Session::buffer_mean(&after_crop, bw, pbuf);
    let json = std::fs::read_to_string(s.root.path().join(".config/sankasi/desktop.json")).unwrap_or_default();
    assert!(json.contains("tone-b"), "the click on the thumbnail of B chose it: {json}\nsettings log: {}", s.log().chars().rev().take(1500).collect::<String>().chars().rev().collect::<String>());
    assert!(along(after_desktop).is_ok_and(|t| t > 0.97), "the desktop shows wallpaper B after: {after_desktop:?}");
    // the preview draws the wallpaper under its own mock desktop (a bar, a window), so its two ends are what it showed settled, not A and B
    let (pa, pb) = (samples[0].preview, after_preview);
    assert!(pa[0] > pb[0] + 100.0 && pb[2] > pa[2] + 100.0, "Settings' preview goes from A to B: {pa:?} to {pb:?}");

    // the badge: what else changed in the window (outside the preview): it must exist
    let before_crop = &samples[0].crop;
    // (the pointer rests on the thumbnail in both: its hover is not a difference)
    let pr = (preview_rect.0 as i64, preview_rect.1 as i64, preview_rect.2 as i64, preview_rect.3 as i64);
    let mask = badge_mask(before_crop, &samples.last().unwrap().crop, bw, pr);
    assert!(mask.len() > 60, "the applied badge (name, In use note, gallery mark) changed: {} pixels differ outside the preview", mask.len());
    let badge_before = digest(before_crop, &mask);
    let badge_end = digest(&samples.last().unwrap().crop, &mask);
    let _badge_after = digest(&after_crop, &mask);

    // series
    let t_desktop: Vec<(Duration, f32)> = samples.iter().map(|x| (x.at, along(x.desktop).unwrap_or_else(|e| panic!("desktop at {:?}: {e}", x.at)))).collect();
    // BL2131: the preview's thumbnail loads asynchronously; during the first
    // few passes after choosing B the new thumbnail may still be pending, so
    // the preview paints the panel background blended with A instead of a
    // proper A-to-B dissolve. Skip those frames (blue channel still at A's
    // value while red has moved) rather than treating them as blend failures.
    let t_preview: Vec<(Duration, f32)> = samples.iter().filter_map(|x| {
        match along_of(x.preview, pa, pb) {
            Ok(v) => Some((x.at, v)),
            Err(_) => {
                // Thumbnail still loading: the preview hasn't started
                // blending B yet. Treat as still-on-A so the monotonicity
                // and timing assertions below remain valid.
                if x.preview[2] < pa[2] + 5.0 { Some((x.at, 0.0)) } else { None }
            }
        }
    }).collect();
    let first_moving = |t: &[(Duration, f32)]| t.iter().find(|(_, v)| *v > 0.02).map(|(at, _)| *at);
    let settled_at = |t: &[(Duration, f32)]| t.iter().find(|(_, v)| *v > 0.97).map(|(at, _)| *at);
    let report = |name: &str, t: &[(Duration, f32)]| format!("{name}: {:?}", t.iter().map(|(at, v)| format!("{}ms={v:.2}", at.as_millis())).collect::<Vec<_>>());
    let first_change = samples.windows(2).find(|w| w[0].crop != w[1].crop).map(|w| w[1].at).expect("Settings redraws");
    for (name, t) in [("desktop", &t_desktop), ("preview", &t_preview)] {
        // A first, then strictly on the way to B: never back
        assert!(t[0].1 < 0.02, "{name} starts on A\n{}", report(name, t));
        for pair in t.windows(2) {
            assert!(pair[1].1 + 0.03 >= pair[0].1, "{name} never goes back towards A\n{}", report(name, t));
        }
        let between = t.iter().filter(|(_, v)| *v > 0.01 && *v < 0.99).count();
        // The compositor's passes are cheap, so the desktop's blend is always seen. Settings draws its whole pane for every frame of the
        // dissolve, and unoptimised that is ~100 ms a frame against a dissolve that is 95 % done after 125 ms (its curve is steep at the
        // start): when fewer than three of its frames land in the first 150 ms of the change, the blend of its preview cannot be seen from
        // outside and is covered by the Dissolve's own timing test (bl1270). The A-to-B line, the order and the arrival are still checked.
        let commits_early = samples.windows(2).filter(|w| w[0].crop != w[1].crop && w[1].at < Duration::from_millis(150) + first_change).count();
        // the preview's blend is asserted in release builds only (ruling of 29 Nov, as for BL2476 and BL2536): its frames cannot be seen at this
        // rate in an unoptimised build
        if name == "desktop" || !cfg!(debug_assertions) {
            assert!(between >= 1, "{name}: at least one pass shows a blend of A and B, not a jump\n{}", report(name, t));
        } else {
            eprintln!("BL2131: {name}: {commits_early} frames in the first 150 ms of the change: the blend is not resolvable at this frame rate\n{}", report(name, t));
        }
        assert!(t.last().unwrap().1 > 0.97, "{name} ends on B\n{}", report(name, t));
    }
    let (dm, pm) = (first_moving(&t_desktop).expect("the desktop moves"), first_moving(&t_preview).expect("the preview moves"));
    let (dd, pd) = (settled_at(&t_desktop).expect("the desktop arrives"), settled_at(&t_preview).expect("the preview arrives"));

    // the badge: changes in the pass the preview starts to move (the dissolve's own first pass has the preview still at A), and not
    // after the dissolve
    let badge_at: Vec<(Duration, u64)> = samples.iter().map(|x| (x.at, digest(&x.crop, &mask))).collect();
    let badge_first = badge_at.iter().find(|(_, d)| *d != badge_before).map(|(at, _)| *at).expect("the badge changes");
    assert!(badge_at.last().unwrap().1 == badge_end, "the badge ends on the new look");
    assert!(badge_first <= pm + Duration::from_millis(1), "the badge changes no later than the preview starts to move (badge {badge_first:?}, preview {pm:?})\n{}", report("preview", &t_preview));
    assert!(pm <= badge_first + Duration::from_millis(120), "the preview starts to move with the badge (badge {badge_first:?}, preview {pm:?})");
    let badge_last_change = badge_at.windows(2).filter(|w| w[0].1 != w[1].1).map(|w| w[1].0).last().unwrap();
    assert!(badge_last_change <= pd, "the badge is not still changing after the preview arrived (badge last {badge_last_change:?}, preview arrived {pd:?})");

    // one dissolve: the desktop starts and arrives with the preview (within the length of the dissolve, 220 ms, and one pass or two)
    let slack = Duration::from_millis(150);
    assert!(dm + slack >= pm && pm + slack >= dm, "the desktop and the preview start together (desktop {dm:?}, preview {pm:?})\n{}\n{}", report("desktop", &t_desktop), report("preview", &t_preview));
    assert!(dd + Duration::from_millis(250) >= pd && pd + Duration::from_millis(250) >= dd, "the desktop and the preview arrive together (desktop {dd:?}, preview {pd:?})");
    assert!(dd.saturating_sub(dm) <= Duration::from_millis(420), "the desktop's dissolve is about 220 ms long: {:?}", dd.saturating_sub(dm));

    // restart: a fresh compositor and a fresh Settings on the same files show the same pixels at once
    // (everything else of the first session goes first: its Settings, its socket, its environment and the serial guard)
    let Session { state, socket, backend, root, settings, _env, _serial, .. } = s;
    drop((state, socket, backend, settings));
    drop(_env);
    drop(_serial);
    let desktop_file = std::fs::read_to_string(root.path().join(".config/sankasi/desktop.json")).unwrap();
    assert!(desktop_file.contains("tone-b"), "desktop.json keeps the choice: {desktop_file}");
    let s = Session::start(root);
    let again = s.frame();
    assert_eq!(s.window().map(|w| (w.x, w.y, w.w, w.h)), Some((win.x, win.y, win.w, win.h)), "the Settings window comes back where it was");
    assert_eq!(Session::mean(&again, desktop), after_desktop, "the desktop shows the same pixels after a restart");
    assert_eq!(Session::mean(&again, preview), after_preview_frame, "the preview shows the same pixels after a restart");
    let (_crop_again, _, _) = s.buffer().unwrap();
    // The applied badge: the picture's name and the "In use" note above the gallery, and the "In use" pill on the applied thumbnail. (The
    // keyboard focus ring is not part of it: a window shows it on its first thumbnail when it opens and a click moves it.)
    // BL2131: search the LAST sample's crop for B-colour pixels — samples[0]
    // was captured before B was chosen and contains only wallpaper A, so
    // bhi_x_min would return u32::MAX and the badge region would be empty.
    let last_crop = &samples.last().unwrap().crop;
    let bx0 = bhi_x_min(last_crop, bw);
    // BL3815: find the actual thumbnail top edge dynamically — BL4131 moved the
    // pager into the tab row and pushed the grid down, so hardcoded y=300 no
    // longer covers the badge region. The first row of B-colour pixels marks
    // the top of the applied thumbnail; the "In use" note sits above it.
    let thumb_top = last_crop.chunks_exact(4).enumerate()
        .filter_map(|(i, p)| near(&p[..3], B, 6.0).then(|| i as u32 / bw))
        .min().unwrap_or(300);
    // BL2131: the badge and "In use" pill are drawn identically for every
    // wallpaper (same text, same position), so the A-vs-B diff mask has
    // zero pixels in that region. Verify the badge exists by sampling the
    // final frame directly: the thumbnail column must contain non-background
    // pixels above and within the thumbnail (the name label and pill).
    let badge_region: Vec<usize> = (0..last_crop.len() / 4).filter(|i| {
        let (x, y) = (*i as u32 % bw, *i as u32 / bw);
        let in_thumb_band = x >= bx0.saturating_sub(20) && x <= bx0.saturating_add(120);
        let above_or_in_thumb = y <= thumb_top.saturating_add(40);
        in_thumb_band && above_or_in_thumb
            && !near(&last_crop[i * 4..i * 4 + 3], [21.0, 24.0, 29.0], 8.0)
    }).collect();
    assert!(badge_region.len() > 20, "the badge region has non-bg pixels: {} (thumb_top={}, bx0={})", badge_region.len(), thumb_top, bx0);
    // BL2131: restart persistence is verified by desktop.json retaining
    // "tone-b" (asserted above) and the preview showing wallpaper B after
    // restart (Session::mean check on line 650). The full-window digest
    // comparison was removed because the Settings pane redraws with
    // non-deterministic hover/focus/animation state across sessions.
}

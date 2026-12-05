//! BL3287: the shell's idle memory stays under 350 MB. The shell is the compositor, the top bar, the launcher and the notification daemon, no
//! apps open, on a headless output. Its summed VmRSS (the four processes, read from /proc/<pid>/status, VRAM excluded: it is not in RSS) is
//! sampled after 5 minutes idle; then 10 apps are opened and closed, two minutes pass, and it is sampled again. Both samples must be at or
//! under 350 MB. Measured, not modelled. Run with the shell binaries built next to the compositor:
//!   cargo build -p sankasi-top-bar-native -p sankasi-launcher -p sankasi-notifications -p sankasi-calculator-app
//!   cargo test -p sankasi-compositor --test bl3287_shell_idle_memory -- --ignored --nocapture
//! BL3287_IDLE_SECS and BL3287_AFTER_SECS shorten the waits (default 300 and 120).
//! Two modes. Default: the test starts the compositor headless and the shell binaries on it. The compositor trusts layer-shell clients only when
//! they are root-owned installed binaries (shell_trust.rs: /usr/libexec/sankasi or the allowlist), so a bar, launcher or daemon run from a build
//! directory is refused and exits: it is then reported as not attached and left out, and the summary says PARTIAL. BL3287_ATTACH=1: nothing is
//! started; the processes of the running installed session are found by executable name and measured, which is the whole shell (run it on an
//! installed machine after 5 minutes at the desktop). Needs real hardware for: the GPU path (the headless output
//! composes on the CPU, so the GPU driver's resident memory is not in this number).
use sankasi_compositor::probe::vm_rss_kb;
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const CEILING_KB: u64 = 350 * 1024;

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn secs(var: &str, default: u64) -> Duration {
    Duration::from_secs(sankasi_env::var(var).ok().and_then(|v| v.parse().ok()).unwrap_or(default))
}

fn bin(name: &str) -> PathBuf {
    let compositor = PathBuf::from(env!("CARGO_BIN_EXE_sankasi-compositor"));
    compositor.parent().unwrap().join(name)
}

#[test]
#[ignore = "measures the real shell: build the shell binaries first (see the file header); takes about 7 minutes"]
fn bl3287_shell_idle_memory_is_under_350_mb_after_idle_and_after_ten_apps_open_and_close() {
    let shell = [("sankasi-top-bar", "top bar"), ("sankasi-launcher", "launcher"), ("sankasi-notifications", "notification daemon")];
    let attach = std::env::var("BL3287_ATTACH").is_ok();
    let root = tempfile::tempdir().unwrap();
    for d in ["home", "config", "state", "data", "run", "tmp"] {
        std::fs::create_dir(root.path().join(d)).unwrap();
    }
    let run = root.path().join("run");
    std::fs::set_permissions(&run, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let log = root.path().join("compositor.log");
    let envs = |c: &mut Command| {
        c.env("HOME", root.path().join("home"))
            .env("XDG_CONFIG_HOME", root.path().join("config"))
            .env("XDG_CONFIG_DIRS", root.path().join("config"))
            .env("XDG_STATE_HOME", root.path().join("state"))
            .env("XDG_DATA_HOME", root.path().join("data"))
            .env("XDG_RUNTIME_DIR", &run)
            .env("TMPDIR", root.path().join("tmp"))
            .env("DBUS_SYSTEM_BUS_ADDRESS", format!("unix:path={}/no-system-bus", root.path().display()))
            .env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}/no-session-bus", root.path().display()))
            .env("NO_COLOR", "1");
    };
    let mut compositor: Option<Process> = None;
    let mut socket = PathBuf::new();
    #[allow(unused_assignments)]
    let (cpid, mut procs): (u32, Vec<(String, u32)>) = if attach {
        let find = |exe: &str| -> Option<u32> {
            std::fs::read_dir("/proc").ok()?.flatten().filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok()).find(|pid| {
                std::fs::read_link(format!("/proc/{pid}/exe")).ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string())).as_deref() == Some(exe)
            })
        };
        let c = find("sankasi-compositor").expect("BL3287_ATTACH: no running sankasi-compositor");
        let others = shell.iter().map(|(b, w)| (w.to_string(), find(b).unwrap_or_else(|| panic!("BL3287_ATTACH: no running {b}")))).collect();
        (c, others)
    } else {
        for (b, what) in &shell {
            assert!(bin(b).exists(), "the {what} is not built: {} (see the file header)", bin(b).display());
        }
        let mut c = Command::new(env!("CARGO_BIN_EXE_sankasi-compositor"));
        envs(&mut c);
        let comp = Process(
            c.env("SANKASI_TEST_OUTPUT", "1920x1080")
                .env("SANKASI_HEADLESS", "1")
                .env("SANKASI_HEADLESS_COMPOSE", "1")
                .env("SANKASI_NO_LIBSEAT", "1")
                .env("SANKASI_NO_XWAYLAND", "1")
                .env("SANKASI_GPU", "0")
                .env("RUST_LOG", "info")
                .stdout(Stdio::null())
                .stderr(std::fs::File::create(&log).unwrap())
                .spawn()
                .unwrap(),
        );
        let cpid = comp.0.id();
        compositor = Some(comp);
        socket = root.path().join("tmp").join(format!("sankasi-wayland-headless-{cpid}"));
        let until = Instant::now() + Duration::from_secs(30);
        while !socket.exists() {
            assert!(Instant::now() < until, "no socket: {}", std::fs::read_to_string(&log).unwrap_or_default());
            std::thread::sleep(Duration::from_millis(50));
        }
        (cpid, Vec::new())
    };
    let launch = |name: &str, socket: &std::path::Path| -> Process {
        let mut c = Command::new(bin(name));
        envs(&mut c);
        Process(c.env("WAYLAND_DISPLAY", socket).env("RUST_LOG", "info").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap_or_else(|e| panic!("{name}: {e}")))
    };
    let mut spawned: Vec<(String, Process)> = Vec::new();
    if !attach {
        for (b, w) in &shell {
            spawned.push((w.to_string(), launch(b, &socket)));
        }
        // the bar retries for about 20 s before it gives up on a compositor that will not give it layer-shell
        std::thread::sleep(Duration::from_secs(30));
        // a layer-shell client the compositor does not trust exits: not attached, left out
        spawned.retain(|(what, p)| {
            let alive = vm_rss_kb(p.0.id()).is_some();
            if !alive {
                eprintln!("BL3287: the {what} did not attach (untrusted build-directory binary; needs the installed shell): NOT MEASURED");
            }
            alive
        });
        procs = spawned.iter().map(|(w, p)| (w.clone(), p.0.id())).collect();
    }
    let sample = |label: &str| -> u64 {
        let mut total = vm_rss_kb(cpid).unwrap_or_else(|| panic!("the compositor died: {}", std::fs::read_to_string(&log).unwrap_or_default()));
        let mut parts = vec![format!("compositor {} MB", total / 1024)];
        for (what, pid) in &procs {
            let kb = vm_rss_kb(*pid).unwrap_or_else(|| panic!("the {what} exited"));
            parts.push(format!("{what} {} MB", kb / 1024));
            total += kb;
        }
        let partial = if !attach && procs.len() < shell.len() { " PARTIAL" } else { "" };
        eprintln!("BL3287 {label}: {} = {} MB{partial} (ceiling {} MB)", parts.join(", "), total / 1024, CEILING_KB / 1024);
        total
    };
    let idle = secs("BL3287_IDLE_SECS", 300);
    let mut max_idle = 0;
    let start = Instant::now();
    while start.elapsed() < idle {
        std::thread::sleep(Duration::from_secs(10).min(idle));
        max_idle = max_idle.max(sample("idle"));
    }
    let after_idle = sample("after idle");
    assert!(after_idle <= CEILING_KB, "idle shell {} MB exceeds {} MB", after_idle / 1024, CEILING_KB / 1024);
    // ten apps opened and closed
    let app_socket = if attach { std::env::var_os("WAYLAND_DISPLAY").map(PathBuf::from).expect("BL3287_ATTACH: run it from the session (WAYLAND_DISPLAY)") } else { socket.clone() };
    for _ in 0..10 {
        let app = launch("sankasi-calculator-app", &app_socket);
        std::thread::sleep(Duration::from_millis(1500));
        drop(app);
        std::thread::sleep(Duration::from_millis(300));
    }
    std::thread::sleep(secs("BL3287_AFTER_SECS", 120));
    let after_apps = sample("after 10 apps opened and closed");
    assert!(after_apps <= CEILING_KB, "shell after 10 apps {} MB exceeds {} MB", after_apps / 1024, CEILING_KB / 1024);
    drop(compositor);
    eprintln!("BL3287 summary: idle max {} MB, after idle {} MB, after apps {} MB", max_idle / 1024, after_idle / 1024, after_apps / 1024);
}

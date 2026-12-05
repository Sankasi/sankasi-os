//! BL2536 (performance/idle-cpu): the production headless compositor, left idle on a static desktop (no damage, no pointer motion, no
//! timer-driven repaint) for 60 s after it has settled, uses at most 0.5 % of one CPU. Measured from the process's own CPU time in
//! /proc/<pid>/stat (utime + stime of every thread, in clock ticks), because perf is not on the build hosts. The budget is a release-build
//! budget: an unoptimised binary is 20 to 40 times slower per pass, so this test is compiled in release builds only
//! (`cargo test --release -p sankasi-compositor --test bl2536_idle_cpu`).
#![cfg(not(debug_assertions))]
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The budget: percent of one CPU averaged over the window.
const MAX_CPU_PERCENT: f64 = 0.5;
const SETTLE_SECS: u64 = 10;
const WINDOW_SECS: u64 = 60;

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// utime + stime of the process, in clock ticks, from /proc/<pid>/stat (fields 14 and 15, counted after the ")" that closes the command name).
fn cpu_ticks(pid: u32) -> u64 {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).expect("the compositor is still running");
    let after = &stat[stat.rfind(')').expect("stat has a command name") + 2..];
    let f: Vec<&str> = after.split_ascii_whitespace().collect();
    // after the name the fields start at 3 (state), so utime is index 11 and stime index 12
    f[11].parse::<u64>().unwrap() + f[12].parse::<u64>().unwrap()
}

#[test]
fn bl2536_an_idle_static_desktop_uses_at_most_half_a_percent_cpu_over_60_seconds() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = dir.path().join("run");
    let home = dir.path().join("home");
    let xdg = dir.path().join("xdg");
    for path in [&runtime, &home, &xdg] {
        std::fs::create_dir_all(path).unwrap();
    }
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
    let log = std::fs::File::create(dir.path().join("stderr.log")).unwrap();
    let process = Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-compositor"))
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("SANKASI_HEADLESS", "1")
            .env("SANKASI_TEST_OUTPUT", "1920x1080")
            .env("SANKASI_HEADLESS_COMPOSE", "1")
            .env("SANKASI_GPU", "0")
            .env("SANKASI_NO_XWAYLAND", "1")
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_CACHE_HOME", home.join(".cache"))
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("XDG_CONFIG_DIRS", &xdg)
            .env("XDG_DATA_DIRS", &xdg)
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("RUST_LOG", "warn")
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .expect("start the production headless compositor"),
    );
    let pid = process.0.id();
    std::thread::sleep(Duration::from_secs(SETTLE_SECS));
    let (t0, c0) = (Instant::now(), cpu_ticks(pid));
    std::thread::sleep(Duration::from_secs(WINDOW_SECS));
    let (elapsed, c1) = (t0.elapsed().as_secs_f64(), cpu_ticks(pid));
    // SAFETY: sysconf has no preconditions
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
    let percent = (c1 - c0) as f64 / hz / elapsed * 100.0;
    println!("BL2536: {} ticks over {elapsed:.1} s at {hz} Hz = {percent:.3} % of one CPU (budget {MAX_CPU_PERCENT} %)", c1 - c0);
    assert!(percent <= MAX_CPU_PERCENT, "idle compositor CPU {percent:.3} % is over the {MAX_CPU_PERCENT} % budget ({} ticks in {elapsed:.1} s); see stderr.log in {:?}", c1 - c0, dir.path());
}

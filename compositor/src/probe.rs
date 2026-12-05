//! BL2535 and BL2537: launching a real app against a private headless server and measuring it (time to the first painted content, resident
//! memory from `/proc/<pid>/status`). The runs are serialised because the server finds its socket through the process environment, which
//! is restored when a run ends. Used by the release tests of Files, Terminal and Settings.
use crate::{
    state::{CompositorState, OutputConfig},
    wayland_socket::WaylandSocket,
};
use std::{
    collections::HashSet,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

static RUN_LOCK: Mutex<()> = Mutex::new(());

/// The p-th percentile (0..=100) by nearest rank, in the unit of the samples.
pub fn percentile(samples: &[f64], p: f64) -> f64 {
    assert!(!samples.is_empty(), "no samples");
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let rank = ((p / 100.0) * sorted.len() as f64).ceil().max(1.0) as usize;
    sorted[rank.min(sorted.len()) - 1]
}

/// The `VmRSS` line of a `/proc/<pid>/status` text, in KiB.
pub fn parse_vm_rss_kb(status: &str) -> Option<u64> {
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse().ok())
}

/// The resident set of a live process in KiB, from `/proc/<pid>/status`.
pub fn vm_rss_kb(pid: u32) -> Option<u64> {
    parse_vm_rss_kb(&std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?)
}

fn content_colours(pixels: &[u8]) -> usize {
    let mut colours = HashSet::new();
    for p in pixels.chunks_exact(4) {
        colours.insert([p[0], p[1], p[2]]);
        if colours.len() >= 32 {
            break;
        }
    }
    colours.len()
}

/// A launched app on a private headless server, after its first painted content.
pub struct AppRun {
    pub state: CompositorState,
    pub socket: WaylandSocket,
    child: Child,
    runtime: PathBuf,
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
    _lock: MutexGuard<'static, ()>,
    /// Launch to the first content that is not a flat background (at least 300x200 and 16 colours), in milliseconds.
    pub first_content_ms: f64,
}

impl AppRun {
    /// Runs `command` (the app, with its own arguments) with `root` as its home and XDG directories and waits for painted content of `app_id`.
    pub fn launch(mut command: Command, app_id: &str, root: &Path, deadline: Duration) -> Result<AppRun, String> {
        let lock = RUN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
        for name in ["config", "cache", "data", "state", "Documents"] {
            let _ = std::fs::create_dir(root.join(name));
        }
        let runtime = std::env::temp_dir().join(format!(
            "sk-probe-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_nanos()
        ));
        std::fs::create_dir(&runtime).map_err(|e| e.to_string())?;
        std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
        let keys = ["XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND"];
        let saved: Vec<_> = keys.iter().map(|k| (*k, sankasi_env::var_os(k))).collect();
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        let config = OutputConfig { name: "PROBE-1".into(), physical_size: (1920, 1080), ..Default::default() };
        let mut state = CompositorState::new(config.clone());
        let mut socket = WaylandSocket::bind_with_output(&config).map_err(|e| e.to_string())?;
        socket.shell_filter_off_for_tests();
        socket.sync_output_management(&state);
        command
            .env("HOME", root)
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("XDG_CACHE_HOME", root.join("cache"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("XDG_STATE_HOME", root.join("state"))
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env_remove("WAYLAND_SOCKET")
            .env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}/no-session-bus", root.display()))
            .env("SHELL", "/bin/sh")
            .env("RUST_LOG", "error")
            .env("TERM", "xterm-256color")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.join("app.log")).map_err(|e| e.to_string())?)
            .process_group(0);
        let started = Instant::now();
        let child = command.spawn().map_err(|e| format!("launch {app_id}: {e}"))?;
        let mut run = AppRun { state, socket, child, runtime, saved, _lock: lock, first_content_ms: 0.0 };
        loop {
            run.pump();
            let ready = run.state.windows.values().filter(|w| w.app_id == app_id).any(|w| {
                w.client_pixels
                    .as_ref()
                    .is_some_and(|b| b.width >= 300 && b.height >= 200 && content_colours(&b.pixels) >= 16)
            });
            if ready {
                run.first_content_ms = started.elapsed().as_secs_f64() * 1000.0;
                return Ok(run);
            }
            if let Ok(Some(status)) = run.child.try_wait() {
                return Err(format!("{app_id} exited {status} before painted content; see {}", root.join("app.log").display()));
            }
            if started.elapsed() >= deadline {
                return Err(format!("{app_id} painted no content within {} ms; see {}", deadline.as_millis(), root.join("app.log").display()));
            }
            std::thread::sleep(Duration::from_micros(250));
        }
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Serves the app's requests once.
    pub fn pump(&mut self) {
        let _ = self.socket.poll_clients(&mut self.state);
        self.socket.send_configures(&mut self.state);
    }

    /// Keeps serving the app for `total`, reading its resident set (KiB) every `every`; the first sample is taken at once.
    pub fn sample_rss(&mut self, total: Duration, every: Duration) -> Vec<u64> {
        let (start, mut next) = (Instant::now(), Instant::now());
        let mut samples = Vec::new();
        loop {
            if Instant::now() >= next {
                samples.push(vm_rss_kb(self.pid()).expect("the app must stay alive while it is measured"));
                next += every;
            }
            if start.elapsed() >= total {
                return samples;
            }
            self.pump();
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for AppRun {
    fn drop(&mut self) {
        // The group was created for this run alone.
        unsafe {
            libc::kill(-(self.child.id() as i32), libc::SIGTERM);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.runtime);
        for (k, v) in &self.saved {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bl2535_percentile_is_nearest_rank() {
        let v: Vec<f64> = (1..=10).map(f64::from).collect();
        assert_eq!(percentile(&v, 95.0), 10.0);
        assert_eq!(percentile(&v, 50.0), 5.0);
        assert_eq!(percentile(&[7.0], 95.0), 7.0);
    }
    #[test]
    fn bl2537_vm_rss_is_read_in_kib_from_the_status_text() {
        assert_eq!(parse_vm_rss_kb("Name:\tx\nVmRSS:\t  12345 kB\nThreads:\t1\n"), Some(12345));
        assert_eq!(parse_vm_rss_kb("Name:\tx\n"), None);
        assert!(vm_rss_kb(std::process::id()).unwrap() > 0);
    }
}

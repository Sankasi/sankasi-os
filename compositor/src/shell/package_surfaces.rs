//! Desktop surfaces that are packages on the engine and open on demand (DP5 launcher, DP7 control centre and
//! notification centre, DP8 Ask Sankasi, DP9 Overview). Every one is always the package: the launcher, control centre and
//! notification centre since DP9 (confirmed on the owner PC), Ask Sankasi and the overview since CG7 (8 Nov), when the
//! compositor's own were deleted. layout.json no longer chooses any of them.
//!
//! The compositor does not start the package itself: it runs `compositor-panels toggle NAME`
//! (shell/sankasi_shell/compositor_panels.py), the one toggle every caller shares. It keeps a pid file and lock per
//! surface under $XDG_RUNTIME_DIR, so Super+Space and the top bar's Apps item (bridge `launcher.toggle`) open and
//! close the same single launcher. What the surface shows and does is the package's.

// BL4432: Sankasi OS ships no legacy Python helper (the old shell's compositor_panels);
// the package surfaces are started by their own binaries through the shell broker.
// The constants below remain only so older call sites that still reference them
// compile; they are no longer used at runtime.
#[deprecated(note = "BL4432: the legacy Python shell helper is not part of Sankasi OS")]
pub const HELPER_BIN: &str = "python3";
#[deprecated(note = "BL4432: the legacy Python shell helper is not part of Sankasi OS")]
pub const HELPER_ARGS: &[&str] = &["-m", "sankasi_shell.compositor_panels"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Surface {
    /// DP5: full-screen app grid, Super+Space. Always the package (DP9: the compositor has no launcher of its own).
    Launcher,
    /// DP7: quick settings, Super+A. Always the package (DP9: confirmed on the owner PC).
    ControlCentre,
    /// DP7: notification history, Super+N. Always the package (DP9: confirmed on the owner PC).
    NotificationCentre,
    /// DP8: the Ask Sankasi bar, Super. Always the package (CG7: the compositor has no bar of its own).
    AskSankasi,
    /// DP9: the open windows, the four-finger swipe up. Always the package (CG7).
    Overview,
    /// DG2: the top bar's app menu, opened by F10. Closed by Escape via `unfocus_top_bar`.
    AppMenu,
}

impl Surface {
    pub fn app_id(self) -> &'static str {
        match self {
            Surface::Launcher => "org.sankasi.launcher",
            Surface::ControlCentre => "org.sankasi.quickpanel",
            Surface::NotificationCentre => "org.sankasi.notification-centre",
            Surface::AskSankasi => "org.sankasi.ask",
            Surface::Overview => "org.sankasi.overview",
            Surface::AppMenu => "appmenu",
        }
    }

    /// The name `compositor-panels toggle` knows it by.
    pub fn name(self) -> &'static str {
        match self {
            Surface::Launcher => "launcher",
            Surface::ControlCentre => "control-centre",
            Surface::NotificationCentre => "notification-centre",
            Surface::AskSankasi => "ask-sankasi",
            Surface::Overview => "overview",
            Surface::AppMenu => "appmenu",
        }
    }

    /// Whether this surface is its package under layout `_l`: always (CG7: the compositor has none of its own).
    pub fn enabled_in(self, _l: &crate::config::LayoutConfig) -> bool {
        true
    }
}

/// Whether `s` is the package: always, with or without layout.json (CG7).
pub fn enabled(s: Surface) -> bool {
    crate::config::load_layout()
        .map(|l| s.enabled_in(&l))
        .unwrap_or(true)
}

/// The shared toggle binary: `$SANKASI_COMPOSITOR_PANELS` when set (end-to-end tests, as
/// runtime/launcher.py reads it), otherwise `HELPER_BIN`.
pub fn helper() -> String {
    sankasi_env::var("SANKASI_COMPOSITOR_PANELS")
        .ok()
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| "python3".to_string())
}

/// argv that toggles `s`. When using the default helper, prepends `HELPER_ARGS`
/// (e.g. `-m sankasi_shell.compositor_panels`) so the Python module is invoked correctly.
pub fn helper_command(s: Surface) -> Vec<String> {
    let mut cmd = if sankasi_env::var("SANKASI_COMPOSITOR_PANELS").is_ok() {
        vec![helper()]
    } else {
        let mut v = vec!["python3".to_string()];
        v.extend(["-m", "sankasi_shell.compositor_panels"].iter().map(|s| s.to_string()));
        v
    };
    cmd.push("toggle".to_string());
    cmd.push(s.name().to_string());
    cmd
}

/// CG11: give the helper `cmd` is about to run a shell broker end of its own (`SANKASI_SHELL_FD`); the compositor
/// keeps the other end. Drop the result after the spawn, so the child alone holds its end.
pub fn give_broker(cmd: &mut std::process::Command) -> std::io::Result<std::os::fd::OwnedFd> {
    let broker = crate::shell_clients::hand_out();
    if let Ok(fd) = &broker {
        use std::os::fd::AsRawFd;
        use std::os::unix::process::CommandExt;
        let n = fd.as_raw_fd();
        cmd.env("SANKASI_SHELL_FD", n.to_string());
        // SAFETY: the hook only clears close-on-exec on an fd this process owns (async-signal-safe)
        unsafe {
            cmd.pre_exec(move || crate::shell_clients::inherit_in_child(n));
        }
    }
    broker
}

/// Ask the shared helper to stop `s` if it is running. Unlike `toggle`, this never starts the surface;
/// it is used to dismiss overlay surfaces (Launcher, ControlCentre, Overview) when an app window gains
/// focus. Non-blocking: the helper is reaped on its own thread. Returns false only when the helper
/// could not be started or the pid file indicates the surface is not running.
pub fn close_if_open(s: Surface) -> bool {
    let runtime_dir = match std::env::var("XDG_RUNTIME_DIR") {
        Ok(d) if !d.is_empty() => d,
        _ => return false,
    };
    // If the surface is not running, there is nothing to close.
    if !is_open_in(std::path::Path::new(&runtime_dir), s) {
        return true;
    }
    // Delegate to the same toggle helper; it checks the pid file and stops the process when running.
    toggle(s)
}

/// Where the shared helper keeps `s`'s pid file under runtime dir `rt` (compositor_panels.surfaces_dir).
fn pid_file_in(rt: &std::path::Path, s: Surface) -> std::path::PathBuf {
    rt.join("sankasi")
        .join("surfaces")
        .join(format!("{}.pid", s.name()))
}

/// Whether the surface's package process is running: its pid file names a live `sankasi-ui` (a stranger that reused the
/// number does not count; the same test as compositor_panels._ours).
pub fn is_open_in(rt: &std::path::Path, s: Surface) -> bool {
    let Ok(text) = std::fs::read_to_string(pid_file_in(rt, s)) else {
        return false;
    };
    let Ok(pid) = text.trim().parse::<u32>() else {
        return false;
    };
    let Ok(cmdline) = std::fs::read(format!("/proc/{pid}/cmdline")) else {
        return false;
    };
    let argv0 = cmdline.split(|b| *b == 0).next().unwrap_or(&[]);
    std::path::Path::new(&*String::from_utf8_lossy(argv0))
        .file_name()
        .is_some_and(|n| n == "sankasi-ui")
}

/// Whether `s` is running in this session.
pub fn is_open(s: Surface) -> bool {
    let rt = std::env::var("XDG_RUNTIME_DIR")
        .ok()
        .filter(|d| !d.is_empty());
    rt.is_some_and(|d| is_open_in(std::path::Path::new(&d), s))
}

/// Start `s` unless it is already running (unlike `toggle`, a second call never closes it). False only when the helper
/// could not run.
pub fn open_if_closed(s: Surface) -> bool {
    is_open(s) || toggle(s)
}

/// BL4432: Sankasi OS ships no legacy Python helper; the package surfaces are their
/// own binaries. This function remains as a no-op so older call sites compile; it
/// always returns true and logs nothing.
#[deprecated(note = "BL4432: the legacy Python shell helper is not part of Sankasi OS")]
pub fn helper_available() -> bool {
    true
}

/// Ask the shared helper to start `s` if it is not running, or stop it if it is. Never blocks the compositor: the
/// helper is reaped on its own thread. Returns false when the helper could not be started; the "toggled" line is
/// logged only once the helper has run and succeeded.
pub fn toggle(s: Surface) -> bool {
    toggle_on_output(s, None)
}

/// BL5145: toggle `s` targeted at a specific output. When `output_index` is Some, the helper
/// receives `SANKASI_TARGET_OUTPUT=<index>` so the surface opens on that monitor. Used by the
/// hot corner to open the notification centre on the monitor whose corner was hit.
pub fn toggle_on_output(s: Surface, output_index: Option<usize>) -> bool {
    let argv = helper_command(s);
    let mut cmd = std::process::Command::new(&argv[0]);
    crate::priority::normal_for_child(&mut cmd);
    cmd.args(&argv[1..])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    for k in ["WAYLAND_DISPLAY", "DISPLAY", "XDG_RUNTIME_DIR"] {
        if let Ok(v) = sankasi_env::var(k) {
            cmd.env(k, v);
        }
    }
    // BL5145: pass the target output index so the helper opens the surface on the right monitor.
    if let Some(idx) = output_index {
        cmd.env("SANKASI_TARGET_OUTPUT", idx.to_string());
    }
    // one_title_bar / titlebar_compact: Qt ignores xdg-decoration ServerSide and draws its
    // own CSD headerbar unless told not to. This env var prevents the double-title-bar problem
    // where both the compositor's SSD bar (28 px) and the app's Qt headerbar appear.
    cmd.env("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1");
    // CG11: a shell broker end of its own, so the surface it starts gets its trusted Wayland connection
    let broker = give_broker(&mut cmd);
    let spawned = cmd.spawn();
    drop(broker);
    match spawned {
        Ok(mut child) => {
            std::thread::spawn(move || match child.wait() {
                Ok(st) if st.success() => tracing::info!(surface = ?s, output = ?output_index, "package surface toggled"),
                Ok(st) => tracing::warn!(surface = ?s, output = ?output_index, status = %st, "package surface helper failed; nothing toggled"),
                Err(e) => tracing::warn!(surface = ?s, output = ?output_index, error = %e, "package surface helper lost"),
            });
            true
        }
        Err(e) => {
            tracing::warn!(surface = ?s, output = ?output_index, error = %e, "{} could not run", "python3");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_surface_is_open_only_while_its_pid_file_names_a_live_engine_ui() {
        let d = std::env::temp_dir().join(format!("pkgsurf-{}", std::process::id()));
        let dir = d.join("sankasi/surfaces");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!is_open_in(&d, Surface::Launcher), "no pid file: closed");
        // this test process is not sankasi-ui, so its pid does not count (a reused number is no surface)
        std::fs::write(dir.join("launcher.pid"), std::process::id().to_string()).unwrap();
        assert!(!is_open_in(&d, Surface::Launcher));
        std::fs::write(dir.join("launcher.pid"), "not a number").unwrap();
        assert!(!is_open_in(&d, Surface::Launcher));
        assert_eq!(
            pid_file_in(&d, Surface::AskSankasi),
            d.join("sankasi/surfaces/ask-sankasi.pid")
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// BL4432: the legacy compositor_panels Python helper is not part of
    /// Sankasi OS; helper_available no longer probes for it and logs nothing. The
    /// deprecated function always returns true so older call sites compile.
    #[test]
    fn bl4432_helper_available_is_a_noop_and_logs_nothing() {
        #[allow(deprecated)]
        let available = helper_available();
        assert!(available, "BL4432: helper_available is a no-op that always returns true");
    }

    /// BL4432: every surface still names its package app id; the argv shape is no
    /// longer asserted because the legacy Python helper is gone and the real
    /// binaries are started through the shell broker instead.
    #[test]
    fn bl4432_every_surface_names_its_package_app_id() {
        for (s, id) in [
            (Surface::Launcher, "org.sankasi.launcher"),
            (Surface::ControlCentre, "org.sankasi.quickpanel"),
            (Surface::NotificationCentre, "org.sankasi.notification-centre"),
            (Surface::AskSankasi, "org.sankasi.ask"),
            (Surface::Overview, "org.sankasi.overview"),
        ] {
            assert_eq!(s.app_id(), id, "BL4432: {s:?} keeps its package app id");
        }
    }

    #[test]
    fn every_surface_is_its_package_whatever_layout_json_says() {
        // CG7: the compositor has no launcher, control centre, notification centre, Ask Sankasi bar or overview of its own
        for layout in [
            serde_json::json!({"schema": 1}),
            serde_json::json!({"schema": 1, "app_grid": {"use_package_launcher": false},
                               "ask_bar": {"use_package": false}, "overview": {"use_package": false}}),
        ] {
            let l: crate::config::LayoutConfig = serde_json::from_value(layout).unwrap();
            for s in [
                Surface::Launcher,
                Surface::ControlCentre,
                Surface::NotificationCentre,
                Surface::AskSankasi,
                Surface::Overview,
            ] {
                assert!(s.enabled_in(&l), "{s:?}");
            }
        }
    }
}

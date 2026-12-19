//! BL10090: the command that runs a host app as a window on the client.
//!
//! The coordinator's proof of 18 Dec was
//! `waypipe --no-gpu --compress lz4 ssh host env GSK_RENDERER=cairo GDK_BACKEND=wayland dbus-run-session gnome-text-editor --standalone`,
//! which showed the build host's Text Editor as a window on the test machine. This module turns that one command line into a plan so
//! the pieces the row calls out are each a decision that can be read and tested, rather than a string:
//!
//! - the remote app gets its own D-Bus session (`dbus-run-session`), so it cannot attach to the host's bus and
//!   exit (row problem 2);
//! - the GTK4 renderer is pinned per attempt, and a first attempt on the dmabuf/GPU path is retried on the
//!   cairo path when the app dies with a signal (row problem 1);
//! - the ssh options are the ones that make a dropped home-network link recoverable rather than a hung window
//!   (auto-reconnect); and
//! - the app's real icon and the "on <host>" badge come from [`crate::desktop`] and [`crate::registry`], which
//!   is what stops the remote window from carrying a blank icon (row problem 3) and tells the owner where the
//!   app runs (row problem 4).
//!
//! What this module deliberately does not do is decide how the window is decorated. The double traffic-light
//! row is a compositor-side change and is left to the loop that owns remote windows.

use crate::desktop::RemoteApp;
use crate::registry::PairedHost;

/// Which renderer a launch attempt asks the remote app to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuMode {
    /// Let the app use the GPU through dmabuf. What the maintainers wants: hardware acceleration over the link.
    Dmabuf,
    /// Force the software renderer. The fallback the proof used, because the GPU path segfaulted.
    Cairo,
}

/// How to reach a host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshTarget {
    pub user: String,
    pub host: String,
    pub port: u16,
    /// The client's pairing key. Always set: a paired launch never falls back to the agent or to a password.
    pub identity: String,
}

impl SshTarget {
    /// From a paired host and the client's key path.
    pub fn from_host(host: &PairedHost, identity: &str) -> Self {
        Self {
            user: host.user.clone(),
            host: host.host.clone(),
            port: host.port,
            identity: identity.to_string(),
        }
    }

    /// The `ssh` arguments, including the pairing key and the keepalive that makes a dropped link recoverable.
    ///
    /// `BatchMode=yes` matters as much as the key: without it a launch that cannot authenticate would sit
    /// waiting for a password nobody is there to type, and the window would simply never appear.
    pub fn ssh_args(&self) -> Vec<String> {
        let mut args = vec!["-i".to_string(), self.identity.clone()];
        if self.port != 22 {
            args.push("-p".to_string());
            args.push(self.port.to_string());
        }
        args.extend([
            "-o".to_string(),
            "BatchMode=yes".to_string(),
            "-o".to_string(),
            "ConnectTimeout=10".to_string(),
            // Auto-reconnect: give up on a dead link after four missed replies rather than hanging.
            "-o".to_string(),
            "ServerAliveInterval=15".to_string(),
            "-o".to_string(),
            "ServerAliveCountMax=4".to_string(),
        ]);
        args
    }

    /// `user@host`, or `host` when no user was recorded.
    pub fn destination(&self) -> String {
        if self.user.is_empty() {
            self.host.clone()
        } else {
            format!("{}@{}", self.user, self.host)
        }
    }
}

/// One way to try launching an app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    /// The full local argv. `argv[0]` is `waypipe`.
    pub argv: Vec<String>,
    pub gpu: GpuMode,
}

impl LaunchPlan {
    /// The command as a single string, for the log and for the owner to reproduce by hand.
    pub fn command_line(&self) -> String {
        self.argv.join(" ")
    }
}

/// Build the attempts for an app, best first.
///
/// The dmabuf attempt goes first because that is the path the owner actually wants; the cairo attempt is what
/// the proof needed. [`needs_fallback`] decides when to move to the second.
pub fn attempts(app: &RemoteApp, target: &SshTarget) -> Vec<LaunchPlan> {
    vec![plan(app, target, GpuMode::Dmabuf), plan(app, target, GpuMode::Cairo)]
}

/// Build one launch plan.
pub fn plan(app: &RemoteApp, target: &SshTarget, gpu: GpuMode) -> LaunchPlan {
    let mut argv = vec!["waypipe".to_string()];
    if gpu == GpuMode::Cairo {
        // --no-gpu keeps waypipe off the dmabuf path that took the remote GTK4 app down.
        argv.push("--no-gpu".to_string());
    }
    argv.push("--compress".to_string());
    argv.push("lz4".to_string());
    argv.push("ssh".to_string());
    argv.extend(target.ssh_args());
    argv.push(target.destination());

    // The remote command. `env` sets the two variables the app reads, then `dbus-run-session` gives the app a
    // session bus of its own so it cannot attach to the host's and exit (row problem 2).
    argv.push("env".to_string());
    if gpu == GpuMode::Cairo {
        argv.push("GSK_RENDERER=cairo".to_string());
    }
    argv.push("GDK_BACKEND=wayland".to_string());
    argv.push("XDG_SESSION_TYPE=wayland".to_string());
    argv.push("dbus-run-session".to_string());
    argv.push("--".to_string());

    let mut exec = app.exec.split_whitespace().map(str::to_string);
    if let Some(first) = exec.next() {
        argv.push(first);
    }
    argv.extend(exec);
    // An app that is single-instance would otherwise find the host's running copy and exit; the .desktop
    // Exec already carries --standalone where the app needs it (Text Editor's does), so nothing is added here.
    LaunchPlan { argv, gpu }
}

/// Append a document argument to a plan.
///
/// Only done when the app's `Exec` asked for field codes. The path has to exist on the host, not the client;
/// getting a shared folder to the host is BL10091, and silently passing a client-only path would make the app
/// fail with a confusing "file not found".
pub fn with_document(plan: LaunchPlan, app: &RemoteApp, path: &str) -> LaunchPlan {
    let mut out = plan;
    if app.takes_fields && !path.is_empty() {
        out.argv.push(path.to_string());
    }
    out
}

/// Whether a failed launch should be retried on the software renderer.
///
/// 139 is 128+SIGSEGV and 134 is 128+SIGABRT: the two signals the dmabuf/GPU path produced in the proof. A
/// clean exit (the app ran and was closed) or a ssh-level failure (255) is not a renderer problem, and retrying
/// it on cairo would only delay the error the owner needs to see.
pub fn needs_fallback(exit_code: Option<i32>) -> bool {
    matches!(exit_code, Some(139) | Some(134))
}

/// The next attempt after a failure, or `None` when there is nothing left to try.
pub fn next_attempt(attempts: &[LaunchPlan], exit_code: Option<i32>) -> Option<LaunchPlan> {
    if !needs_fallback(exit_code) {
        return None;
    }
    attempts
        .iter()
        .find(|a| a.gpu == GpuMode::Cairo)
        .cloned()
        .or_else(|| attempts.last().cloned())
}

/// Seconds to wait before reconnecting, for attempt `n` (0-based), capped.
///
/// A home link that drops comes back; a host that is off does not. Backing off keeps a dead host from being
/// retried hundreds of times a minute while still recovering quickly when the link returns.
pub fn reconnect_delay_secs(attempt: u32) -> u64 {
    const BASE: u64 = 2;
    const CAP: u64 = 60;
    BASE.saturating_mul(1u64 << attempt.min(6)).min(CAP)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> RemoteApp {
        RemoteApp {
            id: "org.gnome.TextEditor".to_string(),
            name: "Text Editor".to_string(),
            exec: "gnome-text-editor --standalone".to_string(),
            takes_fields: true,
            icon: "org.gnome.TextEditor".to_string(),
        }
    }

    fn target() -> SshTarget {
        SshTarget {
            user: "ciyora".to_string(),
            host: "10.10.0.85".to_string(),
            port: 22,
            identity: "/home/u/.config/sankasi/pair/pc3-id".to_string(),
        }
    }

    #[test]
    fn the_cairo_plan_is_the_proven_command() {
        let plan = plan(&app(), &target(), GpuMode::Cairo);
        let line = plan.command_line();
        // The pieces of the coordinator's proof, in the order they have to appear.
        assert!(line.starts_with("waypipe --no-gpu --compress lz4 ssh "), "got {line}");
        assert!(line.contains(" ciyora@10.10.0.85 "), "got {line}");
        assert!(
            line.contains("env GSK_RENDERER=cairo GDK_BACKEND=wayland XDG_SESSION_TYPE=wayland dbus-run-session -- gnome-text-editor --standalone"),
            "got {line}"
        );
    }

    #[test]
    fn the_dmabuf_plan_has_no_no_gpu_and_no_renderer_pin() {
        let plan = plan(&app(), &target(), GpuMode::Dmabuf);
        let line = plan.command_line();
        assert!(!line.contains("--no-gpu"), "got {line}");
        assert!(!line.contains("GSK_RENDERER"), "got {line}");
        assert!(line.starts_with("waypipe --compress lz4 ssh "), "got {line}");
    }

    #[test]
    fn every_plan_gives_the_app_its_own_dbus_session() {
        for gpu in [GpuMode::Dmabuf, GpuMode::Cairo] {
            let line = plan(&app(), &target(), gpu).command_line();
            assert!(
                line.contains("dbus-run-session -- "),
                "plan for {gpu:?} lacked dbus-run-session: {line}"
            );
        }
    }

    #[test]
    fn the_pairing_key_is_always_passed_and_batch_mode_is_on() {
        let line = plan(&app(), &target(), GpuMode::Dmabuf).command_line();
        assert!(line.contains("-i /home/u/.config/sankasi/pair/pc3-id"), "got {line}");
        assert!(line.contains("BatchMode=yes"), "got {line}");
        assert!(line.contains("ServerAliveInterval=15"), "got {line}");
    }

    #[test]
    fn a_non_default_port_is_passed_to_ssh() {
        let mut t = target();
        t.port = 2222;
        let args = t.ssh_args();
        let pos = args.iter().position(|a| a == "-p").expect("-p present");
        assert_eq!(args[pos + 1], "2222");

        let mut t22 = target();
        t22.port = 22;
        assert!(!t22.ssh_args().iter().any(|a| a == "-p"), "port 22 need not be passed");
    }

    #[test]
    fn attempts_try_the_gpu_path_first_and_cairo_second() {
        let attempts = attempts(&app(), &target());
        assert_eq!(attempts.len(), 2);
        assert_eq!(attempts[0].gpu, GpuMode::Dmabuf);
        assert_eq!(attempts[1].gpu, GpuMode::Cairo);
    }

    #[test]
    fn a_segfault_moves_to_cairo_and_anything_else_does_not() {
        let attempts = attempts(&app(), &target());
        assert_eq!(next_attempt(&attempts, Some(139)).unwrap().gpu, GpuMode::Cairo);
        assert_eq!(next_attempt(&attempts, Some(134)).unwrap().gpu, GpuMode::Cairo);
        // The app ran and the owner closed it.
        assert!(next_attempt(&attempts, Some(0)).is_none());
        // ssh could not reach the host: a renderer retry would hide the real error.
        assert!(next_attempt(&attempts, Some(255)).is_none());
        assert!(next_attempt(&attempts, None).is_none());
    }

    #[test]
    fn a_document_is_only_appended_when_the_app_asked_for_one() {
        let plan = plan(&app(), &target(), GpuMode::Dmabuf);
        let with = with_document(plan.clone(), &app(), "/home/u/notes.txt");
        assert_eq!(with.argv.last().map(String::as_str), Some("/home/u/notes.txt"));

        let mut no_fields = app();
        no_fields.takes_fields = false;
        let without = with_document(plan.clone(), &no_fields, "/home/u/notes.txt");
        assert_eq!(without, plan);
    }

    #[test]
    fn an_empty_document_path_is_not_appended() {
        let plan = plan(&app(), &target(), GpuMode::Dmabuf);
        let with = with_document(plan.clone(), &app(), "");
        assert_eq!(with, plan);
    }

    #[test]
    fn the_reconnect_delay_grows_then_caps() {
        assert_eq!(reconnect_delay_secs(0), 2);
        assert_eq!(reconnect_delay_secs(1), 4);
        assert_eq!(reconnect_delay_secs(2), 8);
        assert_eq!(reconnect_delay_secs(5), 60);
        assert_eq!(reconnect_delay_secs(6), 60);
        // A huge attempt number must not overflow.
        assert_eq!(reconnect_delay_secs(u32::MAX), 60);
    }

    #[test]
    fn a_target_without_a_user_is_just_a_host() {
        let mut t = target();
        t.user = String::new();
        assert_eq!(t.destination(), "10.10.0.85");
        assert!(!t.ssh_args().contains(&"ciyora".to_string()));
    }

    #[test]
    fn a_target_built_from_a_paired_host_carries_its_address() {
        let host = PairedHost {
            name: "the build host".to_string(),
            user: "ciyora".to_string(),
            host: "10.10.0.85".to_string(),
            port: 22,
            key_path: "/k".to_string(),
            paired_at: 0,
            last_used: None,
        };
        let t = SshTarget::from_host(&host, "/k");
        assert_eq!(t.destination(), "ciyora@10.10.0.85");
        assert_eq!(t.identity, "/k");
    }

    #[test]
    fn a_command_line_with_spaces_is_still_readable() {
        // The log line the owner reproduces by hand must not collapse the remote command into the ssh options.
        let line = plan(&app(), &target(), GpuMode::Cairo).command_line();
        assert!(line.contains("-- gnome-text-editor --standalone"), "got {line}");
    }
}
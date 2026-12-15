//! BL9931: no agent is left behind by a session whose script was killed. The real program, with a stand-in compositor and no system bus.
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Not a test of its own: the process that owns the socket, started by the tests below.
#[test]
fn stand_in_compositor() {
    let Ok(path) = std::env::var("BL9931_SOCKET") else { return };
    let _listener = UnixListener::bind(path).unwrap();
    std::thread::sleep(Duration::from_secs(60));
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn compositor(socket: &Path) -> Kill {
    let c = Command::new(std::env::current_exe().unwrap()).args(["--exact", "stand_in_compositor"]).env("BL9931_SOCKET", socket).stdout(Stdio::null()).spawn().unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    while !socket.exists() {
        assert!(Instant::now() < end, "no socket");
        std::thread::sleep(Duration::from_millis(10));
    }
    Kill(c)
}

/// Never the machine's polkitd: the bus address leads nowhere.
fn isolated(cmd: &mut Command, dir: &Path) -> Kill {
    Kill(cmd.env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent/bus").env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/bus").env("XDG_RUNTIME_DIR", dir).stderr(Stdio::null()).spawn().unwrap())
}

fn ends_within(c: &mut Kill, d: Duration) -> Option<std::process::ExitStatus> {
    let end = Instant::now() + d;
    while Instant::now() < end {
        if let Some(s) = c.0.try_wait().unwrap() {
            return Some(s);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}

#[test]
fn bl9931_the_agent_ends_when_the_compositor_is_killed() {
    let d = tempfile::tempdir().unwrap();
    let comp = compositor(&d.path().join("wayland-0"));
    let mut agent = isolated(Command::new(env!("CARGO_BIN_EXE_sankasi-polkit-agent")).env("WAYLAND_DISPLAY", "wayland-0"), d.path());
    assert!(ends_within(&mut agent, Duration::from_millis(1500)).is_none(), "it stays while the compositor lives");
    drop(comp);
    assert!(ends_within(&mut agent, Duration::from_secs(2)).expect("the agent outlived its compositor").success());
}

/// The restart loop of image/start-session.sh, whose own script is gone, ends with it.
#[test]
fn bl9931_the_restart_loop_is_not_left_behind() {
    let script = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../image/start-session.sh")).unwrap();
    let from = script.find("while kill -0 \"$COMPOSITOR_PID\" 2>/dev/null; do\n echo \"$(date -Iseconds) starting sankasi-polkit-agent\"").expect("the agent's loop");
    let body = &script[from..from + script[from..].find("\n done\n").unwrap() + 6];
    let body = body.replace("/usr/bin/sankasi-polkit-agent", env!("CARGO_BIN_EXE_sankasi-polkit-agent"));
    let d = tempfile::tempdir().unwrap();
    let comp = compositor(&d.path().join("wayland-0"));
    let mut sup = isolated(Command::new("sh").arg("-c").arg(body).env("WAYLAND_DISPLAY", "wayland-0").env("COMPOSITOR_PID", comp.0.id().to_string()).env("LOG_DIR", d.path()), d.path());
    assert!(ends_within(&mut sup, Duration::from_millis(1500)).is_none());
    drop(comp);
    assert!(ends_within(&mut sup, Duration::from_secs(6)).is_some(), "the loop outlived the compositor");
    let log = std::fs::read_to_string(d.path().join("polkit-agent.log")).unwrap();
    assert_eq!(log.matches(" starting sankasi-polkit-agent\n").count(), 1, "{log}");
    assert!(log.contains("exited with status 0"), "{log}");
}

#[test]
fn bl9931_outside_a_wayland_session_the_agent_stays() {
    let d = tempfile::tempdir().unwrap();
    let mut agent = isolated(Command::new(env!("CARGO_BIN_EXE_sankasi-polkit-agent")).env_remove("WAYLAND_DISPLAY"), d.path());
    assert!(ends_within(&mut agent, Duration::from_millis(1500)).is_none());
}

#[test]
fn bl9931_the_socket_is_the_sessions() {
    use sankasi_polkit_agent::session_end::socket;
    assert_eq!(socket(Some("wayland-0"), Some("/run/user/1000")).unwrap(), Path::new("/run/user/1000/wayland-0"));
    assert_eq!(socket(Some("/tmp/w"), None).unwrap(), Path::new("/tmp/w"));
    assert_eq!(socket(None, Some("/run/user/1000")), None);
    assert_eq!(socket(Some(""), Some("/run/user/1000")), None);
    assert_eq!(socket(Some("wayland-0"), None), None);
}

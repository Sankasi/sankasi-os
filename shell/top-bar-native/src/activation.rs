//! BL431: transferable launch tokens on the bar's existing trusted connection.
use wayland_client::{
    delegate_noop, globals::GlobalList, Connection, Dispatch, EventQueue, QueueHandle,
};
use wayland_protocols::xdg::activation::v1::client::{xdg_activation_token_v1, xdg_activation_v1};

#[derive(Default)]
struct Issuer {
    token: Option<String>,
}
impl Dispatch<xdg_activation_token_v1::XdgActivationTokenV1, ()> for Issuer {
    fn event(
        s: &mut Self,
        _: &xdg_activation_token_v1::XdgActivationTokenV1,
        e: xdg_activation_token_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_activation_token_v1::Event::Done { token } = e {
            s.token = Some(token);
        }
    }
}
delegate_noop!(Issuer: ignore xdg_activation_v1::XdgActivationV1);

pub struct Launcher {
    manager: Option<xdg_activation_v1::XdgActivationV1>,
    queue: EventQueue<Issuer>,
}
impl Launcher {
    pub fn new(conn: &Connection, globals: &GlobalList) -> Self {
        let queue = conn.new_event_queue();
        let manager = globals.bind(&queue.handle(), 1..=1, ()).ok();
        Self { manager, queue }
    }
    /// This queue shares the broker-granted connection. The compositor serves
    /// the roundtrip independently; other bar events stay on the main queue.
    pub fn token(&mut self) -> Result<Option<String>, wayland_client::DispatchError> {
        let Some(manager) = self.manager.as_ref() else {
            return Ok(None);
        };
        let token = manager.get_activation_token(&self.queue.handle(), ());
        token.commit();
        let mut issuer = Issuer::default();
        self.queue.roundtrip(&mut issuer)?;
        token.destroy();
        Ok(issuer.token)
    }
    pub fn spawn_shell(&mut self, cmd: &str) -> std::io::Result<()> {
        let token = self.token().map_err(std::io::Error::other)?;
        spawn(cmd, token.as_deref()).map(|_| ())
    }
}
fn spawn(cmd: &str, token: Option<&str>) -> std::io::Result<std::process::Child> {
    let mut child = std::process::Command::new("sh");
    child.args(["-c", cmd]).env_remove("XDG_ACTIVATION_TOKEN");
    if let Some(token) = token {
        child.env("XDG_ACTIVATION_TOKEN", token);
    }
    child
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
}
#[cfg(test)]
mod tests {
    /// BL1823: clicking the recording chip leaves the one file the compositor polls to stop the recording.
    #[test]
    fn bl1823_stop_request_leaves_capture_stop_in_the_runtime_dir() {
        let dir = tempfile::tempdir().unwrap();
        let run = dir.path().join("sankasi");
        assert!(!run.join("capture-stop").exists());
        super::request_stop_recording_in(&run);
        assert!(run.join("capture-stop").is_file(), "the compositor looks for this file");
    }

    #[test]
    fn bl431_launcher_child_receives_its_token() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("token");
        let cmd = format!(
            "printf '%s' \"$XDG_ACTIVATION_TOKEN\" > '{}'",
            path.display()
        );
        assert!(super::spawn(&cmd, Some("issued-one-use-token"))
            .unwrap()
            .wait()
            .unwrap()
            .success());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "issued-one-use-token"
        );
        assert!(super::spawn(&cmd, None).unwrap().wait().unwrap().success());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
    }
}

#[cfg(test)]
mod wire_tests {
    use super::*;
    use wayland_client::{
        globals::{registry_queue_init, GlobalListContents},
        protocol::wl_registry,
    };
    struct Registry;
    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Registry {
        fn event(
            _: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }
    #[test]
    fn bl431_real_bar_launcher_issues_token_on_its_trusted_connection() {
        use sankasi_compositor::{
            startup_feedback,
            state::{CompositorState, OutputConfig},
            wayland_socket::WaylandSocket,
        };
        use std::{
            os::unix::net::UnixStream,
            sync::{
                atomic::{AtomicBool, Ordering},
                Arc,
            },
            time::{Duration, Instant},
        };
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", dir.path());
        let (a, b) = UnixStream::pair().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let server = std::thread::spawn(move || {
            let cfg = OutputConfig::default();
            let mut state = CompositorState::new(cfg.clone());
            let mut sock = WaylandSocket::bind_with_output(&cfg).unwrap();
            sock.insert_client_as_for_tests(a, true, false).unwrap();
            let deadline = Instant::now() + Duration::from_secs(10);
            while !stopped.load(Ordering::Relaxed) && Instant::now() < deadline {
                sock.poll_clients(&mut state).unwrap();
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        let conn = Connection::from_socket(b).unwrap();
        let (globals, _queue) = registry_queue_init::<Registry>(&conn).unwrap();
        let mut launcher = Launcher::new(&conn, &globals);
        let token = launcher
            .token()
            .unwrap()
            .expect("advertised activation manager");
        assert!(!token.is_empty());
        assert!(startup_feedback::is_busy());
        startup_feedback::note_mapped("first-window");
        assert!(!startup_feedback::is_busy());
        stop.store(true, Ordering::Relaxed);
        server.join().unwrap();
    }
}

/// BL1823: the recording indicator was clicked: leave `capture-stop` in `$XDG_RUNTIME_DIR/sankasi` for the compositor, which stops the
/// recording when it next looks (it looks several times a second and removes the file).
pub fn request_stop_recording() {
    let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) else { return };
    request_stop_recording_in(&std::path::PathBuf::from(rt).join("sankasi"));
}

pub fn request_stop_recording_in(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
    if let Err(e) = std::fs::write(dir.join("capture-stop"), b"stop\n") {
        log::warn!("stop recording: {e}");
    }
}

/// BL2572: the page the warning's link opens, from the package.
pub const TROUBLESHOOTING_PAGE: &str = "/usr/share/doc/sankasi-os/troubleshooting-graphics.md";

/// BL2572: open the troubleshooting page with the default handler (no confirmation).
pub fn open_troubleshooting() {
    open_with_default_handler(TROUBLESHOOTING_PAGE);
}

fn open_with_default_handler(path: &str) {
    if let Err(e) = std::process::Command::new("xdg-open").arg(path).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() {
        log::warn!("open {path}: {e}");
    }
}

/// BL1377: the Show Desktop click and keyboard bar activation share this command.
pub fn request_show_desktop() -> std::io::Result<()> {
    use std::io::Write;
    let rt = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no runtime directory"))?;
    let path = std::path::PathBuf::from(rt).join("sankasi/launch.sock");
    let mut stream = std::os::unix::net::UnixStream::connect(path)?;
    stream.set_write_timeout(Some(std::time::Duration::from_millis(500)))?;
    stream.write_all(b"show-desktop\n")
}

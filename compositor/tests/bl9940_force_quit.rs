//! BL9940: Force Quit ends the process that owns the app's windows and no other: a real Wayland client, and one of two real X11 apps
//! that share the Xwayland connection.
//! Requires the same X11 clients as the packaged desktop; never silently skips.
#![cfg(feature = "wayland")]
#[path = "../examples/many_windows.rs"]
#[allow(dead_code)]
mod many_windows;

use sankasi_compositor::{
    state::{CompositorState, OutputConfig},
    wayland_socket::{xwayland_display_file, WaylandSocket},
};
use std::{
    os::unix::process::ExitStatusExt,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Owned(Child);
impl Drop for Owned {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait(socket: &mut WaylandSocket, state: &mut CompositorState, what: &str, mut done: impl FnMut(&CompositorState) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(state) {
        assert!(Instant::now() < end, "not observed: {what}");
        socket.poll_clients(state).unwrap();
        socket.send_configures(state);
        let occluded = sankasi_compositor::occlusion::compute_occluded(state);
        socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &occluded);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Not a test: the Wayland client, in a process of its own.
#[test]
#[ignore = "the client process of the test below"]
fn client() {
    if std::env::var_os("BL9940_CLIENT").is_some() {
        many_windows::imp::run(1);
    }
}

#[test]
fn bl9940_force_quit_ends_the_apps_own_process_and_no_other() {
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("XDG_CONFIG_HOME", runtime.path().join("config"));
    std::env::remove_var("SANKASI_NO_XWAYLAND");
    std::env::remove_var("DISPLAY");
    let output = OutputConfig { physical_size: (1280, 800), scale: 1.0, ..Default::default() };
    let mut state = CompositorState::new(output.clone());
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    let display_file = xwayland_display_file(runtime.path());
    let display = || std::fs::read_to_string(&display_file).ok().and_then(|t| t.lines().next().map(str::to_string)).filter(|l| l.starts_with(':'));
    wait(&mut socket, &mut state, "Xwayland", |_| display().is_some());

    let x11 = |program: &str, args: &[&str]| {
        Owned(Command::new(program).args(args).env("DISPLAY", display().unwrap()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap())
    };
    let mut eyes = x11("/usr/bin/xeyes", &["-title", "BL9940 eyes"]);
    let mut term = x11("/usr/bin/xterm", &["-title", "BL9940 term", "-e", "sleep", "60"]);
    let mut native = Owned(
        Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "client"])
            .env("BL9940_CLIENT", "1")
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let app = |s: &CompositorState, title: &str| s.windows.values().find(|w| w.title == title).map(|w| w.app_id.clone());
    wait(&mut socket, &mut state, "the three windows", |s| ["BL9940 eyes", "BL9940 term", "Folder 0"].iter().all(|t| app(s, t).is_some_and(|a| !a.is_empty())));
    let (eyes_app, term_app) = (app(&state, "BL9940 eyes").unwrap(), app(&state, "BL9940 term").unwrap());
    assert_ne!(eyes_app, term_app);

    assert!(socket.force_quit_app(&state, "org.example.absent").is_empty());
    assert!(socket.force_quit_app(&state, "").is_empty());

    assert_eq!(socket.force_quit_app(&state, &eyes_app), [eyes.0.id()]);
    assert_eq!(eyes.0.wait().unwrap().signal(), Some(libc::SIGKILL));
    wait(&mut socket, &mut state, "the eyes' window left", |s| app(s, "BL9940 eyes").is_none());

    assert_eq!(socket.force_quit_app(&state, "org.sankasi.files"), [native.0.id()]);
    assert_eq!(native.0.wait().unwrap().signal(), Some(libc::SIGKILL));
    wait(&mut socket, &mut state, "the Wayland window left", |s| app(s, "Folder 0").is_none());

    assert!(term.0.try_wait().unwrap().is_none() && app(&state, "BL9940 term").is_some(), "the other X11 app and Xwayland live on");
}

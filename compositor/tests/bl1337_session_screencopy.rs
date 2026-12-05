//! BL1337: the packaged desktop session must carry the same explicit test-
//! machine opt-in as the greeter. BL473 restricts that opt-in to trusted
//! platform clients and installed diagnostic grim; ordinary apps use the portal.
#![cfg(feature = "wayland")]

use sankasi_compositor::{
    config::platform_files::DesktopConfig,
    screencopy_protocol,
    state::{CompositorState, OutputConfig},
    wayland_socket::WaylandSocket,
};
use std::{
    os::unix::net::UnixStream,
    process::Command,
    sync::mpsc,
    time::{Duration, Instant},
};
use wayland_client::{protocol::wl_registry, Connection, Dispatch, QueueHandle};

#[derive(Default)]
struct Globals(Vec<String>);
impl Dispatch<wl_registry::WlRegistry, ()> for Globals {
    fn event(
        globals: &mut Self,
        _: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { interface, .. } = event {
            globals.0.push(interface);
        }
    }
}

fn globals(
    socket: &mut WaylandSocket,
    state: &mut CompositorState,
    stream: UnixStream,
) -> Vec<String> {
    let (tx, rx) = mpsc::channel();
    let client = std::thread::spawn(move || {
        let connection = Connection::from_socket(stream).unwrap();
        let mut queue = connection.new_event_queue();
        connection.display().get_registry(&queue.handle(), ());
        let mut globals = Globals::default();
        queue.roundtrip(&mut globals).unwrap();
        tx.send(globals.0).unwrap();
    });
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        socket.poll_clients(state).unwrap();
        if let Ok(globals) = rx.try_recv() {
            client.join().unwrap();
            return globals;
        }
        assert!(
            Instant::now() < until,
            "client received no Wayland registry"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

struct Process(Option<std::process::Child>);
impl Drop for Process {
    fn drop(&mut self) {
        if let Some(child) = &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Exercise the actual installed grim via the public socket, with no inherited
/// trusted fd. Registry visibility alone did not catch the BL473 regression.
fn capture_with_grim(
    socket: &mut WaylandSocket,
    state: &mut CompositorState,
    executable: &std::path::Path,
    path: &std::path::Path,
) -> std::process::Output {
    let mut process = Process(Some(
        Command::new(executable)
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env_remove("WAYLAND_SOCKET")
            .args(["-c", "-o", "sankasi-output-0"])
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("installed grim is required for BL1337"),
    ));
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        socket.poll_clients(state).unwrap();
        if process.0.as_mut().unwrap().try_wait().unwrap().is_some() {
            return process.0.take().unwrap().wait_with_output().unwrap();
        }
        assert!(
            Instant::now() < deadline,
            "real public-socket grim timed out"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

struct Environment {
    variables: Vec<(&'static str, Option<std::ffi::OsString>)>,
    capture: bool,
}
impl Environment {
    fn hold() -> Self {
        Self {
            variables: [
                "XDG_RUNTIME_DIR",
                "SANKASI_NO_XWAYLAND",
                "SANKASI_ALLOW_USER_SCREENCOPY",
            ]
            .into_iter()
            .map(|key| (key, sankasi_env::var_os(key)))
            .collect(),
            capture: screencopy_protocol::user_screencopy(),
        }
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        screencopy_protocol::set_user_screencopy(self.capture);
        for (key, value) in &self.variables {
            if let Some(value) = value {
                std::env::set_var(key, value);
            } else {
                std::env::remove_var(key);
            }
        }
    }
}

/// Run the real launcher's environment setup, stopping before it starts any
/// process or writes session logs. Only the root marker's filesystem location
/// is redirected into the fixture; no compositor, PAM, input or the test machine is used.
fn session_switch(greeter: bool, marker: &std::path::Path, explicit: Option<&str>) -> String {
    let prefix = if greeter {
        include_str!("../../image/greetd/sankasi-greeter-session.sh")
            .split("export SANKASI_GREETER_MODE=1")
            .nth(1)
            .unwrap()
            .split("# Start the compositor")
            .next()
            .unwrap()
    } else {
        include_str!("../../image/start-session.sh")
            .split("# Session logging")
            .next()
            .unwrap()
    };
    let script = format!(
        "{}\nprintf '%s' \"${{SANKASI_ALLOW_USER_SCREENCOPY-unset}}\"\n",
        prefix.replace("/etc/sankasi/test-input", marker.to_str().unwrap())
    );
    let mut command = Command::new("/bin/sh");
    command
        .arg("-c")
        .arg(script)
        .env_remove("SANKASI_ALLOW_USER_SCREENCOPY");
    if let Some(value) = explicit {
        command.env("SANKASI_ALLOW_USER_SCREENCOPY", value);
    }
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "launcher setup failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn bl1337_test_machine_and_saved_opt_in_allow_public_grim_but_normal_apps_stay_private() {
    let _environment = Environment::hold();
    let runtime = tempfile::tempdir().unwrap();
    let marker = runtime.path().join("root-test-input-marker");
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");

    for greeter in [false, true] {
        for (test_machine, explicit, expected, saved_opt_in) in [
            (false, None, "unset", false),
            (true, None, "1", false),
            (false, Some("true"), "true", false),
            (false, Some("0"), "0", false),
            (true, Some("0"), "1", false),
            (false, None, "unset", true),
        ] {
            if test_machine {
                std::fs::write(&marker, []).unwrap();
            } else {
                let _ = std::fs::remove_file(&marker);
            }
            let value = session_switch(greeter, &marker, explicit);
            assert_eq!(
                value, expected,
                "greeter={greeter}, marker={test_machine}, explicit={explicit:?}"
            );

            if value == "unset" {
                std::env::remove_var("SANKASI_ALLOW_USER_SCREENCOPY");
            } else {
                std::env::set_var("SANKASI_ALLOW_USER_SCREENCOPY", &value);
            }
            // Same initialization as main, with no saved opt-in (the the test machine case).
            let config: DesktopConfig =
                serde_json::from_value(serde_json::json!({"allow_user_screencopy":saved_opt_in}))
                    .unwrap();
            screencopy_protocol::set_user_screencopy(
                config.allow_user_screencopy || screencopy_protocol::user_screencopy_from_env(),
            );
            let enabled = saved_opt_in || expected == "1" || expected == "true";
            let output = OutputConfig {
                physical_size: (320, 200),
                ..Default::default()
            };
            let mut state = CompositorState::new(output.clone());
            state.display_modes.reduced_motion = true;
            state.active_theme.motion.reduce_motion = true;
            state.cursor_position = (1000., 1000.);
            let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
            socket.shell_filter_from_start();
            // Ordinary apps remain private even when the diagnostic opt-in is on.
            let stream = UnixStream::connect(socket.socket_path()).unwrap();
            let plain = globals(&mut socket, &mut state, stream);
            let (ours, theirs) = UnixStream::pair().unwrap();
            socket.insert_trusted(ours).unwrap();
            let trusted = globals(&mut socket, &mut state, theirs);
            for (registry, expected_capture) in [(&plain, false), (&trusted, enabled)] {
                assert_eq!(
                    registry
                        .iter()
                        .any(|name| name == "zwlr_screencopy_manager_v1"),
                    expected_capture,
                    "greeter={greeter}, marker={test_machine}, explicit={explicit:?}: {registry:?}"
                );
            }
            assert!(
                !plain.iter().any(|name| name == "zwlr_layer_shell_v1"),
                "capture opt-in must not grant an ordinary client shell privileges"
            );
            assert!(trusted.iter().any(|name| name == "zwlr_layer_shell_v1"));
            let path = runtime.path().join("grim.png");
            let _ = std::fs::remove_file(&path);
            let capture = capture_with_grim(
                &mut socket,
                &mut state,
                std::path::Path::new("/usr/bin/grim"),
                &path,
            );
            assert_eq!(capture.status.success(), enabled,
                "greeter={greeter}, marker={test_machine}, explicit={explicit:?}, saved={saved_opt_in}: real grim: {}",
                String::from_utf8_lossy(&capture.stderr));
            if enabled {
                let image = image::open(&path)
                    .expect("grim must write a real PNG")
                    .to_rgba8();
                assert_eq!(image.dimensions(), (320, 200));
                let expected_pixels = sankasi_compositor::shell::capture_screenshot(&state).unwrap();
                let different = image
                    .as_raw()
                    .iter()
                    .zip(&expected_pixels)
                    .filter(|(a, b)| a != b)
                    .count();
                assert!(image.as_raw() == &expected_pixels, "public grim must receive the composed desktop pixels ({different} differing channels)");
                // A copied program named grim is still an ordinary untrusted
                // client; basename/argv alone cannot bypass portal consent.
                let copy = runtime.path().join("grim");
                std::fs::copy("/usr/bin/grim", &copy).unwrap();
                let forbidden = runtime.path().join("forbidden.png");
                let denied = capture_with_grim(&mut socket, &mut state, &copy, &forbidden);
                assert!(
                    !denied.status.success(),
                    "untrusted copied grim must not inherit diagnostic trust"
                );
                assert!(!forbidden.exists());
            } else {
                assert!(
                    !path.exists(),
                    "grim cannot capture without compositor opt-in"
                );
            }
        }
    }
}

//! BL448: real toolkit apps + private Wayland compositor + independent libatspi client.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    backend::Presented,
    state::{CompositorState, OutputConfig},
    wayland_socket::WaylandSocket,
};
use std::os::unix::fs::PermissionsExt;
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn binary(env: &str, name: &str) -> PathBuf {
    if let Some(path) = sankasi_env::var_os(env) {
        return path.into();
    }
    let executable = std::env::current_exe().unwrap();
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .chain(executable.ancestors().map(Path::to_path_buf))
        .map(|p| p.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("build/install real {name}, or set {env}"))
}
fn logged(command: &mut Command, log: &Path) -> Process {
    command
        .stdout(std::fs::File::create(log).unwrap())
        .stderr(Stdio::from(
            std::fs::OpenOptions::new().append(true).open(log).unwrap(),
        ));
    Process(
        command
            .spawn()
            .unwrap_or_else(|e| panic!("launch {command:?}: {e}")),
    )
}

#[test]
#[ignore = "requires built Settings/Files, dbus-run-session, at-spi2-core and Python GI Atspi; missing prerequisites fail"]
fn bl448_headless_atspi_client_reads_real_settings_and_files() {
    // Re-exec only this test inside a private session bus. No user's desktop or
    // accessibility registry is contacted, and no synthetic provider is used.
    if std::env::var_os("BL448_PRIVATE_SESSION").is_none() {
        let output = Command::new("dbus-run-session")
            .arg("--")
            .arg(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "bl448_headless_atspi_client_reads_real_settings_and_files",
                "--nocapture",
            ])
            .env("BL448_PRIVATE_SESSION", "1")
            .env_remove("AT_SPI_BUS_ADDRESS")
            .output()
            .expect("dbus-run-session is required");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            output.status.success(),
            "private AT-SPI session failed:\n{text}"
        );
        assert!(
            text.contains("BL448_OK"),
            "the independent AT-SPI client did not finish:\n{text}"
        );
        eprintln!("{text}");
        return;
    }
    let evidence = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bl448-atspi");
    std::fs::create_dir_all(&evidence).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let runtime = temp.path().join("runtime");
    let config = temp.path().join("config");
    let directory = temp.path().join("directory");
    for dir in [&runtime, &config, &directory] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::create_dir(directory.join("A readable folder")).unwrap();
    std::fs::write(directory.join("Notes café.txt"), "BL448 fixture\n").unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    std::env::set_var("XDG_CONFIG_HOME", &config);
    std::env::set_var("XDG_CACHE_HOME", temp.path().join("cache"));
    std::env::set_var("XDG_DATA_HOME", temp.path().join("data"));
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    std::env::set_var("SANKASI_A11Y", "1");
    let output = OutputConfig {
        name: "BL448".into(),
        physical_size: (1600, 1000),
        scale: 1.0,
        ..Default::default()
    };
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    socket.shell_filter_off_for_tests();
    let mut state = CompositorState::new(output);
    let _launcher = logged(
        Command::new("/usr/libexec/at-spi-bus-launcher").arg("--launch-immediately"),
        &evidence.join("bus.log"),
    );
    let ready_deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let ready = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.a11y.Bus",
                "--object-path",
                "/org/a11y/bus",
                "--method",
                "org.a11y.Bus.GetAddress",
            ])
            .output()
            .expect("gdbus is required");
        if ready.status.success() {
            break;
        }
        assert!(
            Instant::now() < ready_deadline,
            "private accessibility bus did not start"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut settings = logged(
        Command::new(binary("SANKASI_SETTINGS_BIN", "sankasi-settings"))
            .env("SANKASI_SETTINGS_PANEL", "Appearance")
            .env("WAYLAND_DISPLAY", socket.socket_path()),
        &evidence.join("settings.log"),
    );
    let mut files = logged(
        Command::new(binary("SANKASI_FILES_BIN", "sankasi-files"))
            .arg(&directory)
            .env("WAYLAND_DISPLAY", socket.socket_path()),
        &evidence.join("files.log"),
    );
    let mut client = logged(
        Command::new("/usr/bin/python3")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/bl448_atspi_query.py")),
        &evidence.join("client.log"),
    );
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        socket.poll_clients(&mut state).unwrap();
        socket.apply_maximize_toggles(&mut state);
        socket.send_frame_callbacks(Some(Presented::now(0)), &[]);
        if let Some(status) = client.0.try_wait().unwrap() {
            let text = std::fs::read_to_string(evidence.join("client.log")).unwrap();
            assert!(
                status.success(),
                "libatspi client failed: {text}; app logs {}",
                evidence.display()
            );
            assert!(text.contains("BL448_OK"), "no client proof: {text}");
            for app in ["sankasi-settings", "sankasi-files"] {
                assert!(
                    state.windows.values().any(|w| w.app_id == app
                        && w.client_pixels
                            .as_ref()
                            .is_some_and(|p| !p.pixels.is_empty())),
                    "real {app} must map and paint"
                );
            }
            eprintln!("{text}Evidence: {}", evidence.display());
            break;
        }
        for (name, process) in [("Settings", &mut settings), ("Files", &mut files)] {
            assert!(
                process.0.try_wait().unwrap().is_none(),
                "real {name} exited; logs {}",
                evidence.display()
            );
        }
        assert!(
            Instant::now() < deadline,
            "AT-SPI client timed out; logs {}",
            evidence.display()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

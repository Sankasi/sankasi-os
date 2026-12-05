//! BL191: the complete standalone check observes real native bar, Terminal and Files processes.
//! Build all three native binaries through the builder Cargo wrapper first.
#![cfg(feature = "wayland")]
use sankasi_compositor::{inspect, state::{CompositorState, OutputConfig}, wayland_socket::WaylandSocket};
use std::{io::{Read, Write}, os::unix::{fs::PermissionsExt, net::UnixListener}, path::PathBuf, process::{Child, Command, Stdio}, time::{Duration, Instant}};

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); }
}

fn binary(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("CARGO_TARGET_DIR").expect("use builder Cargo wrapper"))
        .join("debug").join(name)
}

#[test]
fn standalone_check_proves_terminal_and_files_titles_from_real_native_processes() {
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let out = OutputConfig {
        name: "BL191-headless".into(), physical_size: (1280, 800), scale: 1.0,
        refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    sock.shell_filter_off_for_tests();
    std::fs::create_dir_all(runtime.path().join("sankasi")).unwrap();
    let listener = UnixListener::bind(runtime.path().join("sankasi/compositor.sock")).unwrap();
    listener.set_nonblocking(true).unwrap();
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let scripts = runtime.path().join("scripts");
    std::fs::create_dir(&scripts).unwrap();
    for file in ["check-tb6-title.sh", "tb6-title-observe.py", "bar-layout.sh"] {
        std::fs::copy(repo.join("tools/pc3").join(file), scripts.join(file)).unwrap();
    }
    // The private harness owns its input stream. Translate the check's exact
    // shortcut requests into real native process launches in the loop below.
    // No system seat or the test machine input lock is involved in this headless session.
    std::fs::write(scripts.join("pc3-input-lock.sh"), "printf 'acquired\\n' >> \"$XDG_RUNTIME_DIR/lock-count\"\n").unwrap();
    let press = runtime.path().join("press");
    std::fs::write(&press, "#!/bin/sh\ncase \"$*\" in\n'Super t') printf Terminal > \"$XDG_RUNTIME_DIR/request\";;\n'Super e') printf Files > \"$XDG_RUNTIME_DIR/request\";;\n*) exit 2;;\nesac\n").unwrap();
    std::fs::set_permissions(&press, std::fs::Permissions::from_mode(0o755)).unwrap();
    let display_path = sock.socket_path().to_path_buf();
    let spawn = |name: &str| Process(Command::new(binary(name))
        .env("WAYLAND_DISPLAY", &display_path)
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent-bl191-session-bus")
        .env("XDG_CONFIG_HOME", runtime.path().join("config"))
        .env("XDG_DATA_HOME", runtime.path().join("data"))
        .env("XDG_STATE_HOME", runtime.path().join("state"))
        .current_dir(runtime.path())
        .stdout(Stdio::null()).stderr(std::fs::File::create(runtime.path().join(format!("{name}.log"))).unwrap())
        .spawn().unwrap_or_else(|e| panic!("build {name} through Cargo wrapper first: {e}")));
    let _bar = spawn("sankasi-top-bar");
    let mut apps = Vec::new();
    let mut launched = std::collections::HashSet::new();
    let mut check = Process(Command::new("bash").arg(scripts.join("check-tb6-title.sh"))
        .env("SK_PRESS_COMMAND", &press)
        .env("SANKASI_EVIDENCE_DIR", runtime.path().join("evidence"))
        .env("TESSERACT", "/nonexistent-bl191-ocr")
        .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap());
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut last = None;
    let status = loop {
        if let Ok(request) = std::fs::read_to_string(runtime.path().join("request")) {
            let name = match request.as_str() { "Terminal" => Some("sankasi-terminal"), "Files" => Some("sankasi-files"), _ => None };
            if let Some(name) = name {
                if launched.insert(name) { apps.push(spawn(name)); }
            }
        }
        sock.poll_clients(&mut state).unwrap();
        sock.apply_toplevel_requests(&mut state);
        sock.sync_window_list(&state);
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        while let Ok((mut connection, _)) = listener.accept() {
            let surfaces = sock.inspect_surfaces();
            let report = inspect::report(&state, &surfaces, inspect::Bounds { max_depth: 16, max_breadth: 64 }, &mut last);
            connection.set_write_timeout(Some(Duration::from_secs(1))).unwrap();
            let _ = connection.write_all(report.to_string().as_bytes());
            let _ = connection.shutdown(std::net::Shutdown::Write);
        }
        if let Some(status) = check.0.try_wait().unwrap() { break status; }
        assert!(Instant::now() < deadline, "standalone check hung");
        std::thread::sleep(Duration::from_millis(5));
    };
    let mut stdout = String::new();
    let mut stderr = String::new();
    check.0.stdout.as_mut().unwrap().read_to_string(&mut stdout).unwrap();
    check.0.stderr.as_mut().unwrap().read_to_string(&mut stderr).unwrap();
    let bar_log = std::fs::read_to_string(runtime.path().join("sankasi-top-bar.log")).unwrap();
    assert!(status.success(), "check failed: {stdout}; {stderr}; bar: {bar_log}");
    assert!(stdout.starts_with("PASS tb6-title "), "{stdout}");
    assert_eq!(launched.len(), 2, "both real native apps must launch");
    assert_eq!(std::fs::read_to_string(runtime.path().join("lock-count")).unwrap(), "acquired\n");
    let manifest = PathBuf::from(stdout.trim().strip_prefix("PASS tb6-title ").unwrap());
    let observed: serde_json::Value = serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
    for (i, app, executable) in [(0, "Terminal", "sankasi-terminal"), (1, "Files", "sankasi-files")] {
        assert_eq!(observed[i]["title"], format!("{app} — Sankasi OS"));
        assert_eq!(observed[i]["source"], "inspect", "no OCR fixture may satisfy this integration");
        let evidence: serde_json::Value = serde_json::from_slice(&std::fs::read(manifest.parent().unwrap().join(format!("{}-title.json", app.to_lowercase()))).unwrap()).unwrap();
        assert_eq!(evidence["app_id"], executable);
    }
    let band = state.shell_surfaces.values().find(|s| s.namespace == "sankasi-top-bar" && s.client_pixels.is_some()).expect("native bar committed a real buffer");
    let colors: std::collections::HashSet<_> = band.client_pixels.as_ref().unwrap().pixels.chunks_exact(4).map(|p| [p[0],p[1],p[2],p[3]]).collect();
    assert!(colors.len() > 10, "native bar frame must contain rendered glyphs");
}

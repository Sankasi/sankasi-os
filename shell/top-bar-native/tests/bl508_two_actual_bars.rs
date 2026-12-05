//! Run the actual bar against two synthetic Wayland outputs; count committed surfaces.
use sankasi_compositor::{state::{CompositorState, OutputConfig, OutputId, OutputInfo, ShellKind}, wayland_socket::WaylandSocket};
use std::{process::{Child, Command, Stdio}, time::{Duration, Instant}};
struct Process(Child);
impl Drop for Process { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment { fn drop(&mut self) { for (name, old) in &self.0 {
    if let Some(value) = old { std::env::set_var(name, value); } else { std::env::remove_var(name); }
} } }
struct WorkspaceServer {
    running: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for WorkspaceServer { fn drop(&mut self) {
    self.running.store(false, std::sync::atomic::Ordering::SeqCst);
    if let Some(thread) = self.thread.take() { thread.join().unwrap(); }
} }
fn workspace_server(runtime: &std::path::Path) -> (WorkspaceServer, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{BufRead, Write};
    std::fs::create_dir_all(runtime.join("sankasi")).unwrap();
    let listener = std::os::unix::net::UnixListener::bind(runtime.join("sankasi/launch.sock")).unwrap();
    listener.set_nonblocking(true).unwrap();
    let requests = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded = requests.clone();
    let running = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let active = running.clone();
    let thread = std::thread::spawn(move || {
        while active.load(std::sync::atomic::Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                    let mut line = String::new();
                    std::io::BufReader::new(&stream).read_line(&mut line).unwrap();
                    recorded.lock().unwrap().push(line.trim().to_string());
                    let reply = if line.starts_with("workspace-view ") { "ok {\"ids\":[0,2],\"active\":null}\n" } else { "ok\n" };
                    if line.starts_with("workspace-view ") { stream.write_all(reply.as_bytes()).unwrap(); }
                    else { let _ = stream.write_all(reply.as_bytes()); } // action clients need not read a reply

                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(5)),
                Err(error) => panic!("workspace fixture: {error}"),
            }
        }
    });
    (WorkspaceServer { running, thread: Some(thread) }, requests)
}
#[test]
fn bl508_two_outputs_have_two_distinct_committed_bar_layer_surfaces() {
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("runtime"); std::fs::create_dir(&runtime).unwrap();
    let _environment = Environment(["XDG_RUNTIME_DIR", "HOME", "XDG_CONFIG_HOME", "SANKASI_NO_XWAYLAND"]
        .into_iter().map(|name| (name, sankasi_env::var_os(name))).collect());
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    std::env::set_var("HOME", root.path());
    std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let first = OutputConfig { name: "BL508-left".into(), physical_size: (1280, 720), scale: 1.0,
        refresh_hz: 60, ..Default::default() };
    let second = OutputConfig { name: "BL508-right".into(), physical_size: (1920, 1080), scale: 1.5,
        refresh_hz: 60, ..Default::default() };
    let mut state = CompositorState::new(first.clone());
    state.outputs.push(OutputInfo { id: OutputId(2), config: second.clone(), position: (1280, 0), active: true, primary: false });
    let window = sankasi_compositor::state::WindowId(508);
    sankasi_compositor::windows::add_window(&mut state, window, "Right monitor fixture".into(),
        sankasi_compositor::state::Rect { x: 1400, y: 100, width: 200, height: 200 }, "bl508.right".into());
    state.window_output.insert(window, 1);
    sankasi_compositor::windows::set_focus(&mut state, Some(window));
    let mut socket = WaylandSocket::bind_with_output(&first).unwrap();
    socket.shell_filter_off_for_tests(); socket.add_output(&second, (1280, 0));
    let (_workspace_server, requests) = workspace_server(&runtime);
    let log = root.path().join("bar.log");
    let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
        .env("WAYLAND_DISPLAY", socket.socket_path()).env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .env("SANKASI_TOPBAR_DEBUG", "1").env("RUST_LOG", "info")
        .stdout(Stdio::null()).stderr(std::fs::File::create(&log).unwrap()).spawn().unwrap();
    let mut child = Process(child);
    let deadline = Instant::now() + Duration::from_secs(30);
    let bars = loop {
        socket.poll_clients(&mut state).unwrap(); socket.sync_window_list(&state); socket.send_configures(&mut state);
        socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        let bars: Vec<_> = state.shell_surfaces.values().filter(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()).collect();
        let native_buffers = bars.iter().all(|bar| {
            let expected = if bar.output_id.as_ref().is_some_and(|id| id.0 == "sankasi-output-1") { (1920, 42) } else { (1280, 28) };
            bar.client_pixels.as_ref().is_some_and(|pixels| (pixels.width, pixels.height) == expected)
        });
        if bars.len() == 2 && native_buffers { break bars; }
        assert!(Instant::now() < deadline && child.0.try_wait().unwrap().is_none(),
            "actual bar did not commit two surfaces: {:?}\n{}", state.shell_surfaces,
            std::fs::read_to_string(&log).unwrap_or_default());
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_ne!(bars[0].id, bars[1].id);
    // Layer geometry is output-local; affinity determines which monitor draws it.
    let mut outputs: Vec<_> = bars.iter().map(|s| s.output_id.as_ref()
        .map(|id| id.0.as_str()).unwrap_or("sankasi-output-0")).collect(); outputs.sort_unstable();
    assert_eq!(outputs, vec!["sankasi-output-0", "sankasi-output-1"], "one bar per output affinity");
    for bar in &bars {
        assert_eq!(bar.geometry.x, 0, "bar geometry is local to its monitor");
        assert_eq!(bar.geometry.width, 1280);
        assert_eq!(bar.geometry.height, 28);
        let buffer = bar.client_pixels.as_ref().unwrap();
        let expected = if bar.output_id.as_ref().is_some_and(|id| id.0 == "sankasi-output-1") { (1920, 42) } else { (1280, 28) };
        assert_eq!((buffer.width, buffer.height), expected, "each bar uses its output's native pixel scale");
        assert!(buffer.pixels.chunks_exact(4).any(|p| p[3] > 0), "bar must actually draw its pixels");
    }
    let secondary = bars.iter().find(|bar| bar.output_id.as_ref().is_some_and(|id| id.0 == "sankasi-output-1")).unwrap().id;
    drop(bars);
    for index in 0..2 {
        state.view_output = Some(index);
        let visible = state.shell_surfaces.values().filter(|s| s.kind == ShellKind::TopBar && state.surface_in_view(s)).count();
        assert_eq!(visible, 1, "output {index} must render exactly one bar");
    }
    state.view_output = None;
    // Derive the trigger from the public native layout rather than desktop coordinates.
    let mut layout = sankasi_top_bar_native::bar::BarLayout::new();
    layout.compute(1280.0, 28.0, &[], "Sankasi OS", &|text| text.len() as f32 * 7.0,
        0, "us", &["us".into()], sankasi_top_bar_native::bar::ClockFormat::TwentyFour);
    let (_, x, _, width) = layout.elements.iter().find(|(element, ..)| matches!(element, sankasi_top_bar_native::bar::Element::AppGrid)).unwrap();
    let x = (x + width / 2.0) as f64;
    socket.send_pointer_to_layer(secondary, (0, 0), x, 14.0, None);
    socket.send_pointer_to_layer(secondary, (0, 0), x, 14.0, Some((0x111, true)));
    socket.send_pointer_to_layer(secondary, (0, 0), x, 14.0, Some((0x111, false)));
    let deadline = Instant::now() + Duration::from_secs(10);
    let popup = loop {
        socket.poll_clients(&mut state).unwrap(); socket.sync_window_list(&state); socket.send_configures(&mut state);
        socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        if let Some(popup) = state.shell_surfaces.values().find(|s| s.namespace == "sankasi-hub-menu" && s.client_pixels.is_some()) { break (popup.id, popup.geometry); }
        assert!(Instant::now() < deadline, "secondary workspace chooser did not draw: {}", std::fs::read_to_string(&log).unwrap_or_default());
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(popup.1.height < 160, "workspace chooser must contain only workspace tiles");
    assert!(requests.lock().unwrap().iter().any(|line| line == "workspace-view 1"), "chooser queries the clicked output");
    // Spec: 64x40 workspace tiles, 12 px inset and 6 px gap. The second
    // visible tile represents global workspace 2 in the non-contiguous snapshot.
    let (x, y) = (popup.1.x as f64 + 114.0, popup.1.y as f64 + 54.0);
    socket.send_pointer_to_layer(popup.0, (popup.1.x, popup.1.y), x, y, None);
    socket.send_pointer_to_layer(popup.0, (popup.1.x, popup.1.y), x, y, Some((0x110, true)));
    socket.send_pointer_to_layer(popup.0, (popup.1.x, popup.1.y), x, y, Some((0x110, false)));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        socket.poll_clients(&mut state).unwrap(); socket.sync_window_list(&state); socket.send_configures(&mut state);
        if requests.lock().unwrap().iter().any(|line| line == "switch-workspace-output 1 2") { break; }
        assert!(Instant::now() < deadline, "chooser did not send monitor-scoped global workspace index: {:?}", requests.lock().unwrap());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(socket.remove_output("BL508-right"), Some(1));
    state.outputs.pop();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        socket.poll_clients(&mut state).unwrap(); socket.sync_window_list(&state); socket.send_configures(&mut state);
        assert!(child.0.try_wait().unwrap().is_none(), "bar exited when the secondary output was unplugged: {}", std::fs::read_to_string(&log).unwrap_or_default());
        let bars = state.shell_surfaces.values().filter(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()).count();
        if bars == 1 { break; }
        assert!(Instant::now() < deadline, "unplug left a ghost secondary bar");
        std::thread::sleep(Duration::from_millis(10));
    }
}

//! The actual bar executable keeps an already-open chooser live after client damage.
use sankasi_compositor::{
    output_workspaces,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, WindowId},
    wayland_socket::WaylandSocket,
    windows, workspace_thumbnails,
};
use std::{
    io::{BufRead, Write},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
struct Process(std::process::Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (name, value) in &self.0 {
            if let Some(value) = value {
                std::env::set_var(name, value);
            } else {
                std::env::remove_var(name);
            }
        }
    }
}
struct Server {
    running: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}
fn server(runtime: &std::path::Path) -> (Server, Arc<Mutex<Vec<String>>>) {
    std::fs::create_dir_all(runtime.join("sankasi")).unwrap();
    let listener =
        std::os::unix::net::UnixListener::bind(runtime.join("sankasi/launch.sock")).unwrap();
    listener.set_nonblocking(true).unwrap();
    let running = Arc::new(AtomicBool::new(true));
    let active = running.clone();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let recorded = requests.clone();
    let thread = std::thread::spawn(move || {
        while active.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut socket, _)) => {
                    socket
                        .set_read_timeout(Some(Duration::from_secs(1)))
                        .unwrap();
                    let mut line = String::new();
                    if std::io::BufReader::new(&socket)
                        .read_line(&mut line)
                        .is_err()
                    {
                        continue;
                    }
                    recorded.lock().unwrap().push(line.trim().to_string());
                    let answer = if line.starts_with("workspace-view ") {
                        output_workspaces::command(&line)
                    } else if line.starts_with("ws-thumbs") {
                        // The fixture grants the same shell identity as its headless Wayland socket.
                        // The real launch handler tests its peer-credential gate separately.
                        workspace_thumbnails::request(&line, true)
                    } else {
                        "ok".into()
                    };
                    let _ = writeln!(socket, "{answer}");
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(5))
                }
                Err(e) => panic!("launch fixture: {e}"),
            }
        }
    });
    (
        Server {
            running,
            thread: Some(thread),
        },
        requests,
    )
}
fn pump(socket: &mut WaylandSocket, state: &mut CompositorState) {
    socket.poll_clients(state).unwrap();
    socket.sync_window_list(state);
    socket.send_configures(state);
    output_workspaces::tick_with_slots(state, &[0]);
    workspace_thumbnails::tick(state);
    socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
}
fn save_popup(state: &CompositorState, id: sankasi_compositor::state::ShellSurfaceId, label: &str) {
    let pixels = state.shell_surfaces[&id].client_pixels.as_ref().unwrap();
    let file = std::fs::File::create(format!("/tmp/pc1-cx13-bl548-{label}.png")).unwrap();
    let mut encoder = png::Encoder::new(file, pixels.width, pixels.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&pixels.pixels)
        .unwrap();
}

#[test]
fn bl548_actual_open_workspace_chooser_repaints_on_client_buffer_damage() {
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("runtime");
    std::fs::create_dir(&runtime).unwrap();
    let _environment = Environment(
        [
            "XDG_RUNTIME_DIR",
            "HOME",
            "XDG_CONFIG_HOME",
            "SANKASI_NO_XWAYLAND",
        ]
        .into_iter()
        .map(|name| (name, sankasi_env::var_os(name)))
        .collect(),
    );
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    std::env::set_var("HOME", root.path());
    std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let output = OutputConfig {
        physical_size: (1280, 720),
        scale: 1.0,
        ..Default::default()
    };
    let mut state = CompositorState::new(output.clone());
    windows::add_window(
        &mut state,
        WindowId(548),
        "Preview source".into(),
        Rect {
            x: 0,
            y: 0,
            width: 1280,
            height: 720,
        },
        "bl548".into(),
    );
    windows::set_window_workspace(&mut state, WindowId(548), Some(0));
    let w = state.windows.get_mut(&WindowId(548)).unwrap();
    w.chrome = false;
    w.fullscreen = true;
    w.geometry = Rect {
        x: 0,
        y: 0,
        width: 1280,
        height: 720,
    };
    w.client_seq = 1;
    w.client_pixels = Some(ClientBufferPixels {
        width: 64,
        height: 40,
        scale: 1,
        pixels: [40u8, 160, 60, 255].repeat(64 * 40),
    });
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    socket.shell_filter_off_for_tests();
    output_workspaces::tick_with_slots(&mut state, &[0]);
    let (_server, requests) = server(&runtime);
    let log = root.path().join("bar.log");
    let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
        .env("WAYLAND_DISPLAY", socket.socket_path())
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .env("RUST_LOG", "info")
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&log).unwrap())
        .spawn()
        .unwrap();
    let mut child = Process(child);
    let deadline = Instant::now() + Duration::from_secs(30);
    let bar = loop {
        pump(&mut socket, &mut state);
        if let Some(bar) = state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
        {
            break bar.id;
        }
        assert!(
            Instant::now() < deadline && child.0.try_wait().unwrap().is_none(),
            "bar failed: {}",
            std::fs::read_to_string(&log).unwrap_or_default()
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    let mut layout = sankasi_top_bar_native::bar::BarLayout::new();
    layout.compute(
        1280.0,
        28.0,
        &[],
        "Sankasi OS",
        &|s| s.len() as f32 * 7.0,
        0,
        "us",
        &["us".into()],
        sankasi_top_bar_native::bar::ClockFormat::TwentyFour,
    );
    let (_, x, _, width) = layout
        .elements
        .iter()
        .find(|(e, ..)| matches!(e, sankasi_top_bar_native::bar::Element::AppGrid))
        .unwrap();
    let x = (x + width / 2.0) as f64;
    socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, None);
    socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, Some((0x111, true)));
    socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, Some((0x111, false)));
    let pixel = |state: &CompositorState| {
        state
            .shell_surfaces
            .values()
            .find(|s| s.namespace == "sankasi-hub-menu")
            .and_then(|s| {
                s.client_pixels.as_ref().map(|p| {
                    let i = ((54 * p.scale.max(1) * p.width + 44 * p.scale.max(1)) * 4) as usize;
                    (
                        s.id,
                        p.pixels.get(i..i + 4).unwrap_or(&[]).to_vec(),
                        s.buffer_seq,
                    )
                })
            })
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    let (popup, _, seq) = loop {
        pump(&mut socket, &mut state);
        if let Some(value) = pixel(&state).filter(|(_, p, _)| p.as_slice() == &[40, 160, 60, 255]) {
            break value;
        }
        assert!(
            Instant::now() < deadline,
            "chooser did not show client pixels: {:?}\n{}",
            pixel(&state),
            std::fs::read_to_string(&log).unwrap_or_default()
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    save_popup(&state, popup, "before-damage");
    let w = state.windows.get_mut(&WindowId(548)).unwrap();
    w.client_pixels.as_mut().unwrap().pixels = [20, 60, 220, 255].repeat(64 * 40);
    w.client_prev = w.client_seq;
    w.client_seq += 1;
    w.client_rows = Some((0, 40));
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        pump(&mut socket, &mut state);
        if let Some((id, _, after)) =
            pixel(&state).filter(|(_, p, _)| p.as_slice() == &[20, 60, 220, 255])
        {
            assert_eq!(id, popup, "the chooser stayed open");
            assert_ne!(after, seq);
            break;
        }
        assert!(
            Instant::now() < deadline,
            "open chooser kept stale pixels: {:?}",
            pixel(&state)
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    save_popup(&state, popup, "after-damage");
    assert!(
        requests
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.as_str() == "ws-thumbs 0")
            .count()
            >= 2
    );
}

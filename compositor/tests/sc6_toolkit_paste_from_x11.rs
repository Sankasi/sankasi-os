//! SC6 (the test machine check-sc6-x11-apps, "clipboard X11->Wayland pasted a newline"): a real toolkit window (what sankasi-terminal's
//! Ctrl+Shift+V reads through) is offered the clipboard that an X11 client (xclip) owns, and `read_clipboard_text` returns it.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::{xwayland_display_file, WaylandSocket};
use std::io::Write;
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[test]
fn a_toolkit_window_pastes_what_an_x11_client_copied() {
    if !std::path::Path::new("/usr/bin/xclip").exists() || !std::path::Path::new("/usr/bin/Xwayland").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("sankasi-sc6paste-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    std::env::set_var("WAYLAND_DISPLAY", sock.socket_path());
    let pump = |state: &mut CompositorState, sock: &mut WaylandSocket, ms: u64| {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_millis(ms) {
            sock.poll_clients(state).unwrap();
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let file = xwayland_display_file(&dir);
    let t0 = Instant::now();
    let display = loop {
        pump(&mut state, &mut sock, 20);
        if let Some(l) = std::fs::read_to_string(&file).ok().and_then(|s| s.lines().next().map(String::from)).filter(|l| !l.is_empty()) {
            break l;
        }
        assert!(t0.elapsed() < Duration::from_secs(20), "no Xwayland display file");
    };
    pump(&mut state, &mut sock, 3000);
    let mut xclip = std::process::Command::new("/usr/bin/xclip")
        .args(["-display", &display, "-selection", "clipboard", "-i", "-loops", "6"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    xclip.stdin.take().unwrap().write_all(b"X2W-toolkit").unwrap();
    pump(&mut state, &mut sock, 2000);

    // the terminal opens only now, and pastes when told
    let (cmd_tx, cmd_rx) = mpsc::channel::<&'static str>();
    let (res_tx, res_rx) = mpsc::channel::<Option<String>>();
    let app = std::thread::spawn(move || {
        let mut win = sankasi_toolkit::window::Window::new(sankasi_toolkit::window::WindowConfig {
            title: "Paste".into(),
            width: 600,
            height: 400,
            app_id: "com.example.paste".into(),
        })
        .unwrap();
        let _ = win.poll_events();
        let (w, h) = win.size();
        win.present(&vec![0x0020_2020; (w * h) as usize]);
        loop {
            // (like the Terminal: it reads the socket in wait_events; a key from the compositor wakes it)
            let _ = win.wait_events();
            match cmd_rx.try_recv() {
                Ok("paste") => {
                    let r = win.read_clipboard_text();
                    res_tx.send(r).unwrap();
                }
                Ok(_) | Err(mpsc::TryRecvError::Disconnected) => break,
                Err(mpsc::TryRecvError::Empty) => {}
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let t0 = Instant::now();
    let id = loop {
        pump(&mut state, &mut sock, 20);
        if let Some(w) = state.windows.values().find(|w| w.app_id == "com.example.paste") {
            break w.id;
        }
        assert!(t0.elapsed() < Duration::from_secs(15), "the app window did not open");
    };
    // the person presses a key in it: it has the keyboard focus (and the clipboard offer)
    sock.send_keyboard_key(30, true, Some(id), &mut state);
    sock.send_keyboard_key(30, false, Some(id), &mut state);
    pump(&mut state, &mut sock, 2500);
    cmd_tx.send("paste").unwrap();
    // a key wakes the app's wait_events
    sock.send_keyboard_key(31, true, Some(id), &mut state);
    sock.send_keyboard_key(31, false, Some(id), &mut state);
    let t0 = Instant::now();
    let got = loop {
        pump(&mut state, &mut sock, 20);
        if let Ok(r) = res_rx.try_recv() {
            break r;
        }
        assert!(t0.elapsed() < Duration::from_secs(10), "the paste never returned");
    };
    cmd_tx.send("quit").unwrap();
    sock.send_keyboard_key(31, true, Some(id), &mut state);
    sock.send_keyboard_key(31, false, Some(id), &mut state);
    pump(&mut state, &mut sock, 300);
    let _ = app.join();
    let _ = xclip.kill();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(got.as_deref(), Some("X2W-toolkit"), "the toolkit's read_clipboard_text");
}

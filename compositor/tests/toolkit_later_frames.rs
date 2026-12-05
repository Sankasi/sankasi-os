//! the test machine, 25 Nov (CPU path after the CG2 fallback): Terminal kept showing its first prompt while keys arrived; its own grid
//! changed, the screen never did. The toolkit's `Window::present` attached its wl_shm buffer once, when it made it, and
//! later frames were only written into it and committed with damage, no attach. A commit without an attach brings no
//! new buffer, so the compositor (which copies a wl_shm buffer at the commit that attaches it, then releases it) never
//! read them. A real toolkit window on the compositor's socket and the real headless backend: its second frame, and a
//! third, reach the screen.
#![cfg(feature = "wayland")]
use sankasi_compositor::backend;
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[test]
fn a_toolkit_windows_later_frames_reach_the_screen() {
    let dir = std::env::temp_dir().join(format!("sankasi-later-frames-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // the backend headless (never a real display), composing every changed frame on the CPU as the display does
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    std::env::set_var("SANKASI_TEST_OUTPUT", "1280x800");
    std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");
    std::env::remove_var("SANKASI_GPU");
    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut back = backend::init(&mut state).unwrap();
    assert_eq!(back.kind(), backend::BackendKind::Headless);
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    let path = sock.socket_path().to_path_buf();
    std::env::set_var("WAYLAND_DISPLAY", &path);

    let pump = |state: &mut CompositorState, back: &mut backend::BackendHandle, sock: &mut WaylandSocket, ms: u64| {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_millis(ms) {
            sock.poll_clients(state).unwrap();
            if state.wayland_dirty {
                back.mark_dirty();
                state.wayland_dirty = false;
            }
            if sankasi_compositor::windows::motion::tick(state) {
                back.mark_dirty();
            }
            back.present_frame(state).unwrap();
            sock.send_frame_callbacks(Some(backend::Presented::now(0)), &[]);
            std::thread::sleep(Duration::from_millis(5));
        }
    };

    // the app: one colour per frame, each drawn when the test says (as Terminal draws when a key comes)
    let colours: [u32; 3] = [0x00FF_0000, 0x0000_00FF, 0x0000_FF00];
    let (drawn_tx, drawn_rx) = mpsc::channel::<usize>();
    let (go_tx, go_rx) = mpsc::channel::<usize>();
    let app = std::thread::spawn(move || {
        let mut win = sankasi_toolkit::window::Window::new(sankasi_toolkit::window::WindowConfig {
            title: "Later frames".into(),
            width: 600,
            height: 400,
            app_id: "com.example.later-frames".into(),
        })
        .unwrap();
        loop {
            let _ = win.poll_events();
            match go_rx.try_recv() {
                Ok(n) if n < colours.len() => {
                    let (w, h) = win.size();
                    win.present(&vec![colours[n]; (w * h) as usize]);
                    let _ = win.poll_events();
                    drawn_tx.send(n).unwrap();
                }
                Ok(_) => break,
                Err(mpsc::TryRecvError::Disconnected) => break,
                Err(mpsc::TryRecvError::Empty) => {}
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });

    let centre = |state: &CompositorState| {
        let w = state
            .windows
            .values()
            .find(|w| w.app_id == "com.example.later-frames")
            .expect("the window is open");
        let g = w.geometry;
        ((g.x + g.width as i32 / 2) as u32, (g.y + g.height as i32 / 2) as u32 + 20)
    };
    let at = |back: &backend::BackendHandle, (x, y): (u32, u32)| {
        let f = back.frame_rgba();
        let i = ((y * 1280 + x) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    };
    let shot_at = |state: &CompositorState, (x, y): (u32, u32)| {
        let f = sankasi_compositor::shell::capture_screenshot(state).unwrap();
        let i = ((y * 1280 + x) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    };
    let want = [[255u8, 0, 0], [0, 0, 255], [0, 255, 0]];
    for n in 0..colours.len() {
        go_tx.send(n).unwrap();
        let t0 = Instant::now();
        let mut done = false;
        while t0.elapsed() < Duration::from_secs(10) {
            pump(&mut state, &mut back, &mut sock, 20);
            if drawn_rx.try_recv().is_ok() {
                done = true;
                break;
            }
        }
        assert!(done, "the app drew frame {n}");
        // the open motion over, the commit composed, and the idle seconds' release (SC3) past
        pump(&mut state, &mut back, &mut sock, if n == 0 { 800 } else { 300 });
        let c = centre(&state);
        assert_eq!(shot_at(&state, c), want[n], "a screenshot shows frame {n}");
        assert_eq!(at(&back, c), want[n], "the screen shows frame {n}");
    }
    go_tx.send(usize::MAX).unwrap();
    pump(&mut state, &mut back, &mut sock, 100);
    app.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

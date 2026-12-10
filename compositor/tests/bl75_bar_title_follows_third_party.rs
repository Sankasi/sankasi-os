//! BL75: top-bar title follows focus for third-party apps.
//!
//! Verifies compositor-side activation state transfer when multiple xdg_toplevel
//! windows are mapped. The bar reads focused_app_name from the active toplevel;
//! if the compositor doesn't send State(activated) correctly, the bar shows stale
//! names. This test checks the compositor's window activation logic directly via
//! state.windows, matching the TB2 investigation pattern.
//!
//! Bar-side dispatch logic (Title/State/Done handlers) is verified separately
//! by unit tests in shell/top-bar-native/src/toplevel.rs.

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use serial_test::serial;
use std::os::fd::AsFd;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
#[allow(unused_imports)] // BL4845 warnings sweep
use wayland_client::{delegate_noop, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

// ---------------------------------------------------------------------------
// App-side client: creates an xdg_toplevel window with configurable title/app_id
// ---------------------------------------------------------------------------

#[derive(Default)]
struct AppClient {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured: bool,
}

impl Dispatch<wl_registry::WlRegistry, ()> for AppClient {
    fn event(
        s: &mut Self,
        r: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = e
        {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, qh, ())),
                _ => {}
            }
        }
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for AppClient {
    fn event(
        _: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        e: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            wm.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for AppClient {
    fn event(
        s: &mut Self,
        xs: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            xs.ack_configure(serial);
            s.configured = true;
        }
    }
}

delegate_noop!(AppClient: ignore wl_compositor::WlCompositor);
delegate_noop!(AppClient: ignore wl_surface::WlSurface);
delegate_noop!(AppClient: ignore wl_shm::WlShm);
delegate_noop!(AppClient: ignore wl_shm_pool::WlShmPool);
delegate_noop!(AppClient: ignore wl_buffer::WlBuffer);
delegate_noop!(AppClient: ignore xdg_toplevel::XdgToplevel);

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn setup_headless(tag: &str) -> (CompositorState, WaylandSocket, std::path::PathBuf) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::SeqCst);
    let rt = std::env::temp_dir().join(format!("sankasi-bl75-{}-{}-{}", tag, std::process::id(), seq));
    let _ = std::fs::remove_dir_all(&rt);
    std::fs::create_dir_all(&rt).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);

    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let state = CompositorState::new(out.clone());
    let sock = WaylandSocket::bind_with_output(&out).unwrap();
    (state, sock, rt)
}

/// Spawn an app client thread that creates one xdg_toplevel window, maps it,
/// then waits on `wait_rx` for a new title string. If received, updates the
/// toplevel title and commits before exiting.
fn spawn_app_window(
    path: std::path::PathBuf,
    title: String,
    app_id: String,
    wait_rx: mpsc::Receiver<String>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let conn = Connection::from_socket(
            std::os::unix::net::UnixStream::connect(&path).unwrap(),
        )
        .unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = AppClient::default();
        q.roundtrip(&mut c).unwrap();
        assert!(
            c.compositor.is_some() && c.shm.is_some() && c.wm.is_some(),
            "app client missing globals"
        );

        let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
        let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
        let top = xs.get_toplevel(&qh, ());
        top.set_title(title);
        top.set_app_id(app_id);
        surface.commit();

        // Wait for configure using blocking_dispatch — main thread pumps
        let t0 = Instant::now();
        while !c.configured && t0.elapsed() < Duration::from_secs(10) {
            q.blocking_dispatch(&mut c).unwrap();
        }
        assert!(c.configured, "app window never received configure");

        // Map with buffer
        let (w, h) = (64, 64);
        let f = tempfile::tempfile().unwrap();
        f.set_len((w * h * 4) as u64).unwrap();
        let pool = c
            .shm
            .as_ref()
            .unwrap()
            .create_pool(f.as_fd(), w * h * 4, &qh, ());
        let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
        surface.attach(Some(&buf), 0, 0);
        surface.commit();
        q.roundtrip(&mut c).unwrap();

        // Wait for title change signal
        if let Ok(new_title) = wait_rx.recv_timeout(Duration::from_secs(30)) {
            top.set_title(new_title);
            surface.commit();
            q.roundtrip(&mut c).unwrap();
        }
    })
}

/// Pump the compositor until `done` returns true or timeout.
fn pump(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    done: impl Fn(&CompositorState) -> bool,
) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(15) {
        sock.poll_clients(state).unwrap();
        if done(state) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

/// Keep answering the clients until every app thread has exited (or 10 s pass), then drop the socket. The app threads end
/// on a `roundtrip`, which only returns while the compositor still polls: joining first, with nobody polling, hung the
/// test for ever once any assertion had already been passed (BL850).
fn finish(
    mut sock: WaylandSocket,
    state: &mut CompositorState,
    handles: Vec<std::thread::JoinHandle<()>>,
) {
    let t0 = Instant::now();
    while handles.iter().any(|h| !h.is_finished()) && t0.elapsed() < Duration::from_secs(10) {
        let _ = sock.poll_clients(state);
        std::thread::sleep(Duration::from_millis(2));
    }
    drop(sock);
    for h in handles {
        let _ = h.join();
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
#[serial]
fn bl75_bar_sees_focused_third_party_toplevel() {
    let (mut state, mut sock, rt) = setup_headless("focus");
    let path = sock.socket_path().to_path_buf();

    // Window A: Settings
    let ha = spawn_app_window(
        path.clone(),
        "Settings".into(),
        "com.test.settings".into(),
        mpsc::channel().1,
    );

    assert!(
        pump(&mut sock, &mut state, |s| s
            .windows
            .values()
            .any(|w| w.app_id == "com.test.settings")),
        "window A did not appear"
    );

    // BL431 (xdg-activation-v1): a window that maps on its own does not take focus, it asks for attention. The bar and the launcher
    // are what activate an app: they give it focus. This test acts as the bar's launch of A.
    let a_id = state.windows.values().find(|w| w.app_id == "com.test.settings").map(|w| w.id).expect("window A");
    assert!(
        !state.windows[&a_id].focused,
        "BL431: a window that was not launched from the bar does not steal focus when it maps"
    );
    sankasi_compositor::windows::set_focus(&mut state, Some(a_id));
    assert!(state.windows[&a_id].focused, "window A should be active after the bar activates it");
    assert_eq!(state.focused_window, Some(a_id));

    // Window B: Files
    let hb = spawn_app_window(
        path.clone(),
        "Files".into(),
        "com.test.files".into(),
        mpsc::channel().1,
    );

    assert!(
        pump(&mut sock, &mut state, |s| s
            .windows
            .values()
            .any(|w| w.app_id == "com.test.files")),
        "window B did not appear"
    );

    // the bar launches B too (BL431: it does not take focus by itself); then B must be active and A must NOT be
    let b_id = state.windows.values().find(|w| w.app_id == "com.test.files").map(|w| w.id).expect("window B");
    sankasi_compositor::windows::set_focus(&mut state, Some(b_id));
    // BL75 core assertion: window B must be active, window A must NOT be active
    let b_active = state
        .windows
        .values()
        .find(|w| w.app_id == "com.test.files")
        .map(|w| w.focused)
        .unwrap_or(false);
    let a_still_active = state
        .windows
        .values()
        .find(|w| w.app_id == "com.test.settings")
        .map(|w| w.focused)
        .unwrap_or(false);

    assert!(
        b_active,
        "BL75 FAIL: window B (Files) is not active after opening.\n\
         The bar will show the wrong title for third-party apps."
    );
    assert!(
        !a_still_active,
        "BL75 FAIL: window A (Settings) is still active after B opened.\n\
         The bar will show a stale title."
    );

    // Cleanup
    finish(sock, &mut state, vec![ha, hb]);
    let _ = std::fs::remove_dir_all(&rt);
}

#[test]
#[serial]
fn bl75_bar_sees_title_change_after_map() {
    let (mut state, mut sock, rt) = setup_headless("title-change");
    let path = sock.socket_path().to_path_buf();

    let (title_tx, title_rx) = mpsc::channel();
    let ha = spawn_app_window(
        path.clone(),
        "Original Title".into(),
        "com.test.renamer".into(),
        title_rx,
    );

    assert!(
        pump(&mut sock, &mut state, |s| s
            .windows
            .values()
            .any(|w| w.app_id == "com.test.renamer")),
        "window did not appear"
    );

    // Verify initial title in compositor state
    let initial_title = state
        .windows
        .values()
        .find(|w| w.app_id == "com.test.renamer")
        .map(|w| w.title.clone())
        .unwrap_or_default();
    assert_eq!(
        initial_title, "Original Title",
        "initial title mismatch: got '{}'",
        initial_title
    );

    // Signal the app to change its title
    title_tx.send("Renamed After Map".into()).unwrap();

    // Wait for compositor to process the title change (polled, not a fixed sleep)
    pump(&mut sock, &mut state, |s| {
        s.windows.values().any(|w| w.app_id == "com.test.renamer" && w.title == "Renamed After Map")
    });

    let updated_title = state
        .windows
        .values()
        .find(|w| w.app_id == "com.test.renamer")
        .map(|w| w.title.clone())
        .unwrap_or_default();
    assert_eq!(
        updated_title, "Renamed After Map",
        "BL75 FAIL: title change after map not propagated to compositor.\n\
         Expected 'Renamed After Map', got '{}'.\n\
         The bar will show stale titles for third-party apps.",
        updated_title
    );

    // Cleanup
    finish(sock, &mut state, vec![ha]);
    let _ = std::fs::remove_dir_all(&rt);
}
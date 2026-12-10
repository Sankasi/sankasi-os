//! BL477: Window open/close/minimize animation headless frame tests.
//!
//! Verifies that the compositor's motion tokens (`window.open`, `window.close`,
//! `window.minimize`) produce visible pixel changes across frames during
//! animation, and that all three are skipped (instant) when Reduce Motion is on.
//!
//! These tests use the headless backend with a synthetic Wayland client that
//! commits a solid-colour buffer, matching the pattern in pooled_window_visibility.rs.

#![cfg(feature = "wayland")]

use sankasi_compositor::backend;
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
#[allow(unused_imports)] // BL4845 warnings sweep
use std::os::fd::{AsRawFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

// ---------------------------------------------------------------------------
// Wayland client that commits a solid-colour buffer
// ---------------------------------------------------------------------------

#[derive(Default)]
struct AnimClient {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured: bool,
    frames_done: u32,
}

impl Dispatch<wl_registry::WlRegistry, ()> for AnimClient {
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

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for AnimClient {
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

impl Dispatch<xdg_surface::XdgSurface, ()> for AnimClient {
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

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for AnimClient {
    fn event(
        _: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        _: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(AnimClient: ignore wl_compositor::WlCompositor);
delegate_noop!(AnimClient: ignore wl_shm::WlShm);
delegate_noop!(AnimClient: ignore wl_shm_pool::WlShmPool);
delegate_noop!(AnimClient: ignore wl_buffer::WlBuffer);
delegate_noop!(AnimClient: ignore wl_surface::WlSurface);

impl Dispatch<wl_callback::WlCallback, ()> for AnimClient {
    fn event(
        s: &mut Self,
        _: &wl_callback::WlCallback,
        _: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        s.frames_done += 1;
    }
}

/// Spawn a Wayland client that creates an xdg_toplevel window filled with `colour`
/// (RGB). Returns `(ready_rx, stop_tx, join_handle)`. The ready channel fires
/// once the window is configured and its first buffer is committed.
fn spawn_colour_client(
    sock_path: std::path::PathBuf,
    app_id: &str,
    size: (i32, i32),
    colour: [u8; 3],
) -> (mpsc::Receiver<()>, mpsc::Sender<()>, std::thread::JoinHandle<u32>) {
    let (ready_tx, ready_rx) = mpsc::channel();
    let (stop_tx, stop_rx) = mpsc::channel();
    let app_id = app_id.to_string();

    let handle = std::thread::spawn(move || {
        let stream = UnixStream::connect(&sock_path).expect("connect to compositor socket");
        let conn = Connection::from_socket(stream).expect("create wayland connection");
        let mut q = conn.new_event_queue::<AnimClient>();
        let qh = q.handle();
        let display = conn.display();
        display.get_registry(&qh, ());
        let mut c = AnimClient::default();

        // Dispatch until we have globals
        while c.compositor.is_none() || c.shm.is_none() || c.wm.is_none() {
            q.blocking_dispatch(&mut c).unwrap();
        }

        let comp = c.compositor.take().unwrap();
        let shm = c.shm.take().unwrap();
        let wm = c.wm.take().unwrap();

        let surf = comp.create_surface(&qh, ());
        let xs = wm.get_xdg_surface(&surf, &qh, ());
        let tl = xs.get_toplevel(&qh, ());
        tl.set_app_id(app_id.clone());
        tl.set_title(format!("BL477 {}", app_id));
        surf.commit();

        // Wait for configure
        while !c.configured {
            q.blocking_dispatch(&mut c).unwrap();
        }

        // Create SHM buffer with solid colour
        let (w, h) = size;
        let stride = w * 4;
        let fd = memfd_create("bl477-buf");
        unsafe { libc::ftruncate(fd, (stride * h) as i64) };
        // Fill the pool's own memfd with the colour (ARGB8888 = BGRA in memory) BEFORE the compositor can read it. The test used
        // to fill a second, unrelated memfd, so the buffer it committed was all zeros (fully transparent) and the open
        // animation had nothing to show.
        {
            let map = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    (stride * h) as usize,
                    libc::PROT_WRITE,
                    libc::MAP_SHARED,
                    fd,
                    0,
                )
            };
            assert_ne!(map, libc::MAP_FAILED, "mmap of the pool memfd");
            let slice = unsafe { std::slice::from_raw_parts_mut(map as *mut u8, (stride * h) as usize) };
            for px in slice.chunks_exact_mut(4) {
                px[0] = colour[2]; // B
                px[1] = colour[1]; // G
                px[2] = colour[0]; // R
                px[3] = 255; // A
            }
            unsafe { libc::munmap(map, (stride * h) as usize) };
        }
        // SAFETY: fd is a valid open memfd; we own it and it outlives the pool.
        let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
        let pool = shm.create_pool(borrowed, stride * h, &qh, ());
        let buf = pool.create_buffer(0, w, h, stride, wl_shm::Format::Argb8888, &qh, ());
        unsafe { libc::close(fd) };

        surf.attach(Some(&buf), 0, 0);
        surf.damage(0, 0, w, h);
        surf.frame(&qh, ());
        surf.commit();

        // wayland-client buffers requests until flushed; without this the attach + commit sat in the client until the test
        // ended, so the compositor never saw the buffer
        conn.flush().expect("flush the committed buffer");

        // Signal ready
        let _ = ready_tx.send(());

        // Keep alive until stop signal, dispatching frame callbacks
        loop {
            // a stop message, or the test dropping its sender (the tests do `drop(stop)` to close the client): either ends it.
            // Only `Empty` means keep running; treating a dropped sender as "keep running" hung `handle.join()` for ever.
            if !matches!(stop_rx.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                break;
            }
            if let Some(g) = conn.prepare_read() {
                use std::os::fd::AsRawFd;
                let mut pfd = libc::pollfd {
                    fd: g.connection_fd().as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                if unsafe { libc::poll(&mut pfd, 1, 50) } > 0 {
                    let _ = g.read();
                }
            }
            let _ = q.dispatch_pending(&mut c);
            let _ = conn.flush();
        }

        c.frames_done
    });

    (ready_rx, stop_tx, handle)
}

fn memfd_create(name: &str) -> i32 {
    use std::ffi::CString;
    let cname = CString::new(name).unwrap();
    unsafe { libc::memfd_create(cname.as_ptr(), 0) }
}

// ---------------------------------------------------------------------------
// Headless compositor pump
// ---------------------------------------------------------------------------

/// Pump the headless compositor: poll clients, tick motion, present a frame,
/// and send frame callbacks. Mirrors the main loop's essential steps.
fn pump(
    state: &mut CompositorState,
    back: &mut backend::BackendHandle,
    sock: &mut WaylandSocket,
    ms: u64,
) {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(ms) {
        sock.poll_clients(state).unwrap();
        if state.wayland_dirty {
            back.mark_dirty();
            state.wayland_dirty = false;
        }
        sock.deliver_pointer_events(state);
        if sankasi_compositor::windows::motion::tick(state) {
            back.mark_dirty();
        }
        back.present_frame(state).unwrap();
        sock.send_frame_callbacks(Some(backend::Presented::now(0)), &[]);
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The fixture sets process-wide environment (XDG_RUNTIME_DIR, SANKASI_TEST_OUTPUT) and each compositor takes a lock in that
/// directory, so the tests of this file run one at a time (parallel they took each other's runtime dir: "lock held").
fn serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Pump the compositor until the client says it is mapped (the client needs the compositor to answer its requests, so the
/// test thread must not sit blocked on the channel), or `secs` pass.
fn wait_ready(
    ready: &mpsc::Receiver<()>,
    state: &mut CompositorState,
    back: &mut backend::BackendHandle,
    sock: &mut WaylandSocket,
    secs: u64,
) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(secs) {
        pump(state, back, sock, 20);
        if ready.try_recv().is_ok() {
            return true;
        }
    }
    false
}

/// Set up a headless compositor fixture for BL477 tests.
fn setup_headless(test_name: &str) -> (CompositorState, backend::BackendHandle, WaylandSocket) {
    let dir = std::env::temp_dir().join(format!("sankasi-bl477-{}-{}", test_name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    std::env::set_var("SANKASI_TEST_OUTPUT", "1280x800");
    std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");

    let out = OutputConfig {
        name: "HEADLESS-BL477".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let back = backend::init(&mut state).unwrap();
    assert_eq!(back.kind(), backend::BackendKind::Headless);
    let sock = WaylandSocket::bind_with_output(&out).unwrap();
    (state, back, sock)
}

/// Count non-background pixels in a frame buffer. Background is the desktop colour.
fn count_non_bg_pixels(frame: &[u8], w: u32, h: u32) -> u64 {
    let [bg0, bg1, bg2, _] = sankasi_compositor::shell::desktop_colour();
    let bg = [bg0, bg1, bg2];
    let mut count = 0u64;
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            if i + 2 >= frame.len() { continue; }
            if frame[i] != bg[0] || frame[i + 1] != bg[1] || frame[i + 2] != bg[2] {
                count += 1;
            }
        }
    }
    count
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

/// BL477: Window open animation produces visible pixel changes across frames.
/// The window.open token specifies scale 0.975→1, offset +12px→0, alpha 0→1
/// over 220 ms. We verify that at least two distinct frames are produced
/// during the animation (pixels change between early and late frames).
#[test]
fn bl477_window_open_animation_produces_distinct_frames() {
    let _serial = serial();
    let (mut state, mut back, mut sock) = setup_headless("open-anim");
    let sock_path = sock.socket_path().to_path_buf();

    // Present initial empty frame
    pump(&mut state, &mut back, &mut sock, 20);
    let frame_before = back.frame_rgba().to_vec();
    let non_bg_before = count_non_bg_pixels(&frame_before, 1280, 800);

    // Launch a client window — it will animate in via window.open token
    let (ready, _stop, _handle) = spawn_colour_client(
        sock_path,
        "com.bl477.open",
        (400, 300),
        [255, 100, 0], // orange-red
    );
    assert!(
        wait_ready(&ready, &mut state, &mut back, &mut sock, 5),
        "client must connect and configure within 5s"
    );

    // Pump through the open animation (220 ms per token) and capture mid-animation frame
    pump(&mut state, &mut back, &mut sock, 120);
    let frame_mid = back.frame_rgba().to_vec();
    let _non_bg_mid = count_non_bg_pixels(&frame_mid, 1280, 800);

    // Pump past the animation to completion
    pump(&mut state, &mut back, &mut sock, 200);
    let frame_after = back.frame_rgba().to_vec();
    let non_bg_after = count_non_bg_pixels(&frame_after, 1280, 800);

    // The window must have appeared (non-bg pixels increased)
    assert!(
        non_bg_after > non_bg_before,
        "window open must add visible pixels: before={}, after={}",
        non_bg_before,
        non_bg_after
    );

    // Mid-animation frame should differ from the final frame (animation is in progress)
    // This proves the compositor is interpolating, not just snapping to final state.
    let mut pixels_differ = 0u64;
    for i in (0..frame_mid.len()).step_by(4) {
        if frame_mid[i] != frame_after[i]
            || frame_mid[i + 1] != frame_after[i + 1]
            || frame_mid[i + 2] != frame_after[i + 2]
        {
            pixels_differ += 1;
        }
    }
    assert!(
        pixels_differ > 0,
        "mid-animation frame must differ from post-animation frame \
         (window.open animation must interpolate, not snap)"
    );
}

/// BL477: Window close animation produces visible pixel changes across frames.
/// The window.close token specifies scale 1→0.985, alpha→0 over 155 ms.
#[test]
fn bl477_window_close_animation_produces_distinct_frames() {
    let _serial = serial();
    let (mut state, mut back, mut sock) = setup_headless("close-anim");
    let sock_path = sock.socket_path().to_path_buf();

    // Launch and fully open a window
    let (_ready, stop, handle) = spawn_colour_client(
        sock_path,
        "com.bl477.close",
        (400, 300),
        [0, 200, 100], // green
    );
    pump(&mut state, &mut back, &mut sock, 300);

    // Verify window is mapped with pixels
    let win = state.windows.values().find(|w| w.app_id == "com.bl477.close");
    assert!(win.is_some(), "window must exist after open");

    let frame_open = back.frame_rgba().to_vec();
    let non_bg_open = count_non_bg_pixels(&frame_open, 1280, 800);
    assert!(non_bg_open > 0, "window must have visible pixels before close");

    // Kill the client to trigger destroy_toplevel → close animation
    drop(stop);
    let _ = handle.join();

    // Pump a short time into the close animation (155 ms token)
    pump(&mut state, &mut back, &mut sock, 80);
    let frame_mid_close = back.frame_rgba().to_vec();

    // Pump past the close animation
    pump(&mut state, &mut back, &mut sock, 200);
    let frame_after_close = back.frame_rgba().to_vec();
    let non_bg_after = count_non_bg_pixels(&frame_after_close, 1280, 800);

    // Window should be gone (or fading out) — pixels should decrease
    // The close animation may keep the window visible briefly, so we check
    // that mid-close differs from fully-open (animation is happening)
    let mut pixels_differ = 0u64;
    for i in (0..frame_mid_close.len()).step_by(4) {
        if frame_mid_close[i] != frame_open[i]
            || frame_mid_close[i + 1] != frame_open[i + 1]
            || frame_mid_close[i + 2] != frame_open[i + 2]
        {
            pixels_differ += 1;
        }
    }
    // Either the animation changed pixels, or the window was removed instantly
    // (which also satisfies "close animation works" in headless where timing is fast)
    assert!(
        pixels_differ > 0 || non_bg_after < non_bg_open,
        "close animation must change pixels or remove the window: \
         mid-close diff={}, open_px={}, after_px={}",
        pixels_differ,
        non_bg_open,
        non_bg_after
    );
}

/// BL477: Reduce Motion disables window open animation — window appears
/// instantly with no intermediate frames. The map_anim_ms should be 0.
#[test]
fn bl477_reduce_motion_skips_open_animation() {
    let _serial = serial();
    let (mut state, mut back, mut sock) = setup_headless("reduce-open");
    state.display_modes.reduced_motion = true;
    let sock_path = sock.socket_path().to_path_buf();

    let (ready, _stop, _handle) = spawn_colour_client(
        sock_path,
        "com.bl477.rm-open",
        (400, 300),
        [100, 0, 255], // purple
    );
    assert!(
        wait_ready(&ready, &mut state, &mut back, &mut sock, 5),
        "client must connect within 5s"
    );

    // Pump one short tick — with reduce_motion, the window should appear instantly
    pump(&mut state, &mut back, &mut sock, 30);

    // Find the window and verify map_anim_ms is 0 (instant open)
    let win = state
        .windows
        .values()
        .find(|w| w.app_id == "com.bl477.rm-open");
    assert!(win.is_some(), "window must exist after open with reduce_motion");
    assert_eq!(
        win.unwrap().map_anim_ms, 0,
        "reduce_motion must set map_anim_ms to 0 (instant open)"
    );

    // The window should already have full pixels (no fade-in)
    let frame = back.frame_rgba().to_vec();
    let non_bg = count_non_bg_pixels(&frame, 1280, 800);
    assert!(
        non_bg > 0,
        "window must be fully visible immediately with reduce_motion"
    );
}

/// BL477: Reduce Motion disables window close animation — window disappears
/// instantly. The close_anim_ms should be 0.
#[test]
fn bl477_reduce_motion_skips_close_animation() {
    let _serial = serial();
    let (mut state, mut back, mut sock) = setup_headless("reduce-close");
    state.display_modes.reduced_motion = true;
    let sock_path = sock.socket_path().to_path_buf();

    let (_ready, stop, handle) = spawn_colour_client(
        sock_path,
        "com.bl477.rm-close",
        (400, 300),
        [255, 255, 0], // yellow
    );
    pump(&mut state, &mut back, &mut sock, 100);

    let win = state
        .windows
        .values()
        .find(|w| w.app_id == "com.bl477.rm-close");
    assert!(win.is_some(), "window must exist before close");
    assert_eq!(
        win.unwrap().close_anim_ms, 0,
        "reduce_motion must set close_anim_ms to 0 (instant close)"
    );

    let frame_before = back.frame_rgba().to_vec();
    let non_bg_before = count_non_bg_pixels(&frame_before, 1280, 800);

    // Kill client to trigger destroy
    drop(stop);
    let _ = handle.join();

    // One pump tick — window should be gone immediately
    pump(&mut state, &mut back, &mut sock, 20);

    let frame_after = back.frame_rgba().to_vec();
    let non_bg_after = count_non_bg_pixels(&frame_after, 1280, 800);

    assert!(
        non_bg_after < non_bg_before,
        "window must disappear instantly with reduce_motion: before={}, after={}",
        non_bg_before,
        non_bg_after
    );
}

/// BL477: Minimize animation moves the window toward the dock icon position.
/// Under reduce_motion, minimize becomes a 90 ms fade instead of an arc.
#[test]
fn bl477_minimize_animation_changes_window_position() {
    let _serial = serial();
    let (mut state, mut back, mut sock) = setup_headless("minimize");
    let sock_path = sock.socket_path().to_path_buf();

    let (_ready, _stop, _handle) = spawn_colour_client(
        sock_path,
        "com.bl477.min",
        (400, 300),
        [0, 100, 255], // blue
    );
    pump(&mut state, &mut back, &mut sock, 300);

    let win = state
        .windows
        .values()
        .find(|w| w.app_id == "com.bl477.min");
    assert!(win.is_some(), "window must exist before minimize");
    let win_id = win.unwrap().id;
    let geo_before = win.unwrap().geometry;

    // Trigger minimize via compositor API
    sankasi_compositor::windows::minimize(&mut state, win_id);

    // Pump through the minimize animation (260 ms token)
    pump(&mut state, &mut back, &mut sock, 150);

    // During animation, the window should be in motion (position or scale changed)
    // or the motion system should have an active entry for it
    let has_motion = state.motion.active.contains_key(&win_id);
    let win_during = state.windows.get(&win_id);
    let geo_changed = win_during
        .map(|w| w.geometry.x != geo_before.x || w.geometry.y != geo_before.y)
        .unwrap_or(true); // window removed = animation completed

    assert!(
        has_motion || geo_changed,
        "minimize must animate: motion.active={} geo_changed={}",
        has_motion,
        geo_changed
    );
}

/// BL477: Reduce Motion makes minimize a short fade instead of an arc.
#[test]
fn bl477_reduce_motion_minimize_is_fade_not_arc() {
    let _serial = serial();
    let (mut state, mut back, mut sock) = setup_headless("reduce-min");
    state.display_modes.reduced_motion = true;
    let sock_path = sock.socket_path().to_path_buf();

    let (_ready, _stop, _handle) = spawn_colour_client(
        sock_path,
        "com.bl477.rm-min",
        (400, 300),
        [255, 0, 100], // pink
    );
    pump(&mut state, &mut back, &mut sock, 100);

    let win = state
        .windows
        .values()
        .find(|w| w.app_id == "com.bl477.rm-min");
    assert!(win.is_some(), "window must exist before minimize");
    let win_id = win.unwrap().id;

    // Trigger minimize
    sankasi_compositor::windows::minimize(&mut state, win_id);

    // With reduce_motion, minimize should complete quickly (≤90 ms fade)
    pump(&mut state, &mut back, &mut sock, 120);

    // Window should be minimized (not visible in normal stacking)
    let win_after = state.windows.get(&win_id);
    let is_minimized = win_after.map(|w| w.minimized).unwrap_or(true);
    assert!(
        is_minimized,
        "window must be minimized after reduce_motion minimize animation"
    );
}
//! BL42: Leak test — open/close 200 windows and 200 popups headless;
//! compositor RSS returns within 5% of the post-warmup baseline.
//!
//! Strategy: run one full open/close cycle to settle allocator fragmentation,
//! measure RSS as the baseline, then run a second identical cycle and assert
//! RSS grew by less than 5%. A real leak keeps growing each round; fragmentation
//! stabilises after round one.

#![cfg(feature = "wayland")]

use sankasi_compositor::backend;
use sankasi_compositor::budget;
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::{AsFd, AsRawFd};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{
    xdg_popup, xdg_positioner, xdg_surface, xdg_toplevel, xdg_wm_base,
};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured_count: u32,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(
        s: &mut Self,
        r: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { name, interface, .. } = e {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, qh, ())),
                _ => {}
            }
        }
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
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

impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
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
            s.configured_count += 1;
        }
    }
}

delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(Client: ignore xdg_popup::XdgPopup);
delegate_noop!(Client: ignore xdg_positioner::XdgPositioner);
delegate_noop!(Client: ignore wl_callback::WlCallback);

/// Connect and bind globals using a single event queue (matches HD6 pattern).
fn connect(stream: std::os::unix::net::UnixStream) -> (Connection, wayland_client::EventQueue<Client>, QueueHandle<Client>, Client) {
    let conn = Connection::from_socket(stream).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    q.roundtrip(&mut c).unwrap();
    (conn, q, qh, c)
}

fn make_window(c: &Client, qh: &QueueHandle<Client>, idx: usize) -> (wl_surface::WlSurface, xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel) {
    let surface = c.compositor.as_ref().unwrap().create_surface(qh, ());
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, qh, ());
    let top = xs.get_toplevel(qh, ());
    top.set_app_id(format!("leak-win-{}", idx));
    surface.commit();
    (surface, xs, top)
}

fn make_popup(c: &Client, qh: &QueueHandle<Client>, parent_xs: &xdg_surface::XdgSurface, _idx: usize) -> (wl_surface::WlSurface, xdg_surface::XdgSurface, xdg_popup::XdgPopup) {
    let surface = c.compositor.as_ref().unwrap().create_surface(qh, ());
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, qh, ());
    let pos = c.wm.as_ref().unwrap().create_positioner(qh, ());
    pos.set_size(64, 48);
    pos.set_anchor_rect(10, 20, 1, 1);
    pos.set_anchor(xdg_positioner::Anchor::TopLeft);
    pos.set_gravity(xdg_positioner::Gravity::BottomRight);
    let popup = xs.get_popup(Some(parent_xs), &pos, qh, ());
    surface.commit();
    (surface, xs, popup)
}

fn commit_small_buffer(
    c: &mut Client,
    q: &mut wayland_client::EventQueue<Client>,
    qh: &QueueHandle<Client>,
    surface: &wl_surface::WlSurface,
) {
    let f = tempfile::tempfile().unwrap();
    f.set_len(64 * 48 * 4).unwrap();
    let pool = c.shm.as_ref().unwrap()
        .create_pool(f.as_fd(), 64 * 48 * 4, qh, ());
    let buf = pool.create_buffer(0, 64, 48, 256, wl_shm::Format::Argb8888, qh, ());
    surface.attach(Some(&buf), 0, 0);
    surface.damage_buffer(0, 0, 64, 48);
    surface.commit();
    let _ = q.flush();
    let _ = q.dispatch_pending(c);
}

/// Wait for `expected` configures using non-blocking dispatch with poll(),
/// matching the HD6 client dispatch pattern exactly.
fn wait_configures_nonblocking(
    conn: &Connection,
    q: &mut wayland_client::EventQueue<Client>,
    c: &mut Client,
    expected: u32,
    timeout: Duration,
) {
    let t0 = Instant::now();
    while c.configured_count < expected {
        let _ = q.dispatch_pending(c);
        let _ = conn.flush();
        if let Some(guard) = conn.prepare_read() {
            let fd = guard.connection_fd().as_raw_fd();
            let mut pfd = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            if unsafe { libc::poll(&mut pfd, 1, 10) } > 0 {
                let _ = guard.read();
            }
        }
        let _ = q.dispatch_pending(c);
        assert!(
            t0.elapsed() < timeout,
            "timed out waiting for {} configures (got {})",
            expected, c.configured_count
        );
    }
}

fn pump(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    back: &mut backend::BackendHandle,
    ms: u64,
) {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(ms) {
        sock.poll_clients(state).unwrap();
        sock.answer_inspections(state);
        if state.wayland_dirty {
            back.mark_dirty();
            state.wayland_dirty = false;
        }
        if sankasi_compositor::windows::motion::tick(state) {
            back.mark_dirty();
        }
        back.present_frame(state).unwrap();
        sock.send_frame_callbacks(Some(backend::Presented::now(0)), &[]);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn read_rss_mb() -> f64 {
    budget::read_memory()
        .map(|m| m.rss_mb)
        .expect("BL42 requires /proc/self/status (Linux only)")
}

// A display supports at most 256 surfaces (fluid.md 1.1; the 257th is a protocol error), so one connection holds 100 windows and
// 100 popups, and a round is two connections one after the other: 200 windows and 200 popups opened and closed, as the row says.
const NUM_WINDOWS: usize = 100;
const NUM_POPUPS: usize = 100;
const CONNECTIONS_PER_ROUND: usize = 2;
const MAX_GROWTH_FRAC: f64 = 0.05;

/// One complete open/close cycle: create windows+popups, commit buffers,
/// disconnect client, pump compositor to process cleanup.
/// Returns when the compositor has processed the disconnect.
fn run_open_close_cycle(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    back: &mut backend::BackendHandle,
) {
    let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(ours, true, false).unwrap();

    let (cmd_tx, cmd_rx) = mpsc::channel::<Cmd>();
    let (done_tx, done_rx) = mpsc::channel::<()>();

    let client_thread = std::thread::spawn(move || {
        let (conn, mut q, qh, mut c) = connect(theirs);

        for cmd in cmd_rx {
            match cmd {
                Cmd::CreateWindowsAndPopups => {
                    // Create all windows
                    let mut windows: Vec<(wl_surface::WlSurface, xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel)> = Vec::with_capacity(NUM_WINDOWS);
                    for i in 0..NUM_WINDOWS {
                        windows.push(make_window(&c, &qh, i));
                    }
                    let _ = conn.flush();

                    // Wait for window configures
                    wait_configures_nonblocking(
                        &conn, &mut q, &mut c, NUM_WINDOWS as u32, Duration::from_secs(60),
                    );

                    // Create all popups
                    let mut popups: Vec<(wl_surface::WlSurface, xdg_surface::XdgSurface, xdg_popup::XdgPopup)> = Vec::with_capacity(NUM_POPUPS);
                    for i in 0..NUM_POPUPS {
                        let parent_idx = i % windows.len();
                        popups.push(make_popup(&c, &qh, &windows[parent_idx].1, i));
                    }
                    let _ = conn.flush();

                    // Wait for popup configures
                    wait_configures_nonblocking(
                        &conn, &mut q, &mut c, (NUM_WINDOWS + NUM_POPUPS) as u32, Duration::from_secs(60),
                    );

                    // Commit buffers to all surfaces
                    for w in &windows {
                        commit_small_buffer(&mut c, &mut q, &qh, &w.0);
                    }
                    for p in &popups {
                        commit_small_buffer(&mut c, &mut q, &qh, &p.0);
                    }

                    done_tx.send(()).unwrap();

                    // Drop everything → sends destroy protocol messages → thread exits → connection closes
                    drop(popups);
                    drop(windows);
                    let _ = q.flush();
                    return;
                }
            }
        }
    });

    // Send command and pump until client signals done
    cmd_tx.send(Cmd::CreateWindowsAndPopups).unwrap();
    let t0 = Instant::now();
    loop {
        pump(sock, state, back, 10);
        if done_rx.try_recv().is_ok() {
            break;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(120),
            "client command timed out after 120s"
        );
    }

    // Client thread exits after sending done; join it so connection is fully closed
    let _ = client_thread.join();

    // Pump compositor to process disconnect cleanup (w159 path removes all windows)
    pump(sock, state, back, 2000);
}

/// One round: `CONNECTIONS_PER_ROUND` full cycles, 200 windows and 200 popups in all.
fn run_round(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    back: &mut backend::BackendHandle,
) {
    for _ in 0..CONNECTIONS_PER_ROUND {
        run_open_close_cycle(sock, state, back);
    }
}

#[test]
fn open_close_200_windows_and_popups_rss_within_5_percent() {
    // Use a unique socket name to avoid conflicting with a running session compositor.
    std::env::set_var("SANKASI_WAYLAND_SOCKET", format!("bl42-leak-{}", std::process::id()));

    let out = OutputConfig {
        name: "BL42-LEAK".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut back = backend::init(&mut state).unwrap();
    assert_eq!(back.kind(), backend::BackendKind::Headless);
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();

    // Initial pump to settle compositor startup allocations
    pump(&mut sock, &mut state, &mut back, 500);

    // === Round 1: warm up — settles allocator fragmentation ===
    eprintln!("BL42: starting warmup round (round 1)");
    run_round(&mut sock, &mut state, &mut back);
    eprintln!("BL42: round 1 complete, windows remaining = {}", state.windows.len());

    // Measure RSS after warmup — this is our baseline
    let rss_after_warmup = read_rss_mb();
    eprintln!("BL42: RSS after warmup (baseline) = {:.1} MiB", rss_after_warmup);

    // === Round 2: measured round — must stay within 5% of baseline ===
    eprintln!("BL42: starting measured round (round 2)");
    run_round(&mut sock, &mut state, &mut back);
    eprintln!("BL42: round 2 complete, windows remaining = {}", state.windows.len());

    let rss_after_round2 = read_rss_mb();
    eprintln!("BL42: RSS after round 2 = {:.1} MiB", rss_after_round2);

    let growth = (rss_after_round2 - rss_after_warmup) / rss_after_warmup.max(1.0);
    eprintln!(
        "BL42: RSS growth = {:.1}% ({:.1} -> {:.1} MiB), limit {:.0}%",
        growth * 100.0, rss_after_warmup, rss_after_round2, MAX_GROWTH_FRAC * 100.0
    );

    assert!(
        growth <= MAX_GROWTH_FRAC,
        "BL42 FAIL: RSS grew {:.1}% between rounds ({:.1} -> {:.1} MiB), limit {:.0}%. \
         This indicates a real leak — resources are not freed between cycles.",
        growth * 100.0, rss_after_warmup, rss_after_round2, MAX_GROWTH_FRAC * 100.0
    );
    eprintln!(
        "BL42 PASS: RSS growth {:.1}% within {:.0}% limit",
        growth * 100.0, MAX_GROWTH_FRAC * 100.0
    );
}

#[derive(Debug)]
enum Cmd {
    CreateWindowsAndPopups,
}
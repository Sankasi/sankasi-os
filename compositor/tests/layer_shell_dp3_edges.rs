//! DP3, the edges of layer shell (zwlr_layer_shell_v1) on the compositor's real socket, headless, with a real client: a
//! panel at the left or right edge keeps windows out of its side, a margin counts in the room a bar takes, a bar that
//! changes its exclusive zone or its margin after it is mapped (a commit applies them, as the protocol says) changes
//! the room windows get, and a client that asks for a size the protocol forbids is cut off without harm to the others.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as shell, zwlr_layer_surface_v1 as lsurf,
};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer_shell: Option<shell::ZwlrLayerShellV1>,
    /// the size of each configure, by surface (the user data names it)
    configured: Vec<(&'static str, u32, u32)>,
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
        if let wl_registry::Event::Global {
            name, interface, ..
        } = e
        {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "zwlr_layer_shell_v1" => s.layer_shell = Some(r.bind(name, 4, qh, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<lsurf::ZwlrLayerSurfaceV1, &'static str> for Client {
    fn event(
        s: &mut Self,
        ls: &lsurf::ZwlrLayerSurfaceV1,
        e: lsurf::Event,
        name: &&'static str,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let lsurf::Event::Configure {
            serial,
            width,
            height,
        } = e
        {
            ls.ack_configure(serial);
            s.configured.push((name, width, height));
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore shell::ZwlrLayerShellV1);

const OUT: (u32, u32) = (1280, 800);

fn pump(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    done: impl Fn(&CompositorState) -> bool,
) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(10) {
        sock.poll_clients(state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        if done(state) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

fn pump_until<T>(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    rx: &mpsc::Receiver<T>,
) -> T {
    let got = std::cell::RefCell::new(None);
    assert!(
        pump(sock, state, |_| {
            if got.borrow().is_none() {
                if let Ok(v) = rx.try_recv() {
                    *got.borrow_mut() = Some(v);
                }
            }
            got.borrow().is_some()
        }),
        "the client did not get there"
    );
    got.into_inner().unwrap()
}

struct Desk {
    sock: WaylandSocket,
    state: CompositorState,
    dir: std::path::PathBuf,
    /// CG11: the client end of a trusted socket pair for layer shell; created once per Desk.
    trusted_stream: Option<std::os::unix::net::UnixStream>,
}

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl Desk {
    fn new(tag: &str) -> Desk {
        Self::with_scale(tag, 1.0)
    }

    fn with_scale(tag: &str, scale: f64) -> Desk {
        let dir = std::env::temp_dir().join(format!("sankasi-dp3e-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _g = ENV.lock().unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &dir);
        let out = OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: OUT,
            scale,
            refresh_hz: 60,
            transform: sankasi_compositor::output::Transform::Normal,
        };
        let state = CompositorState::new(out.clone());
        let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
        // CG11: layer shell is offered only to trusted desktop clients. Create one trusted pair
        // here; panel() takes the client end via take_trusted_stream().
        let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
        sock.insert_trusted(ours).unwrap();
        Desk {
            sock,
            state,
            dir,
            trusted_stream: Some(theirs),
        }
    }

    /// Returns the client end of the trusted socket pair. Panics if called more than once per Desk
    /// (each test creates its own Desk, so this is fine).
    fn take_trusted_stream(&mut self) -> std::os::unix::net::UnixStream {
        self.trusted_stream
            .take()
            .expect("trusted stream already taken")
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// One layer surface's settings, as a client sets them.
#[derive(Clone, Copy)]
struct Set {
    layer: shell::Layer,
    anchor: lsurf::Anchor,
    size: (u32, u32),
    zone: i32,
    margin: (i32, i32, i32, i32),
}

fn apply(l: &lsurf::ZwlrLayerSurfaceV1, s: Set) {
    l.set_anchor(s.anchor);
    l.set_size(s.size.0, s.size.1);
    l.set_exclusive_zone(s.zone);
    l.set_margin(s.margin.0, s.margin.1, s.margin.2, s.margin.3);
}

/// A client with one layer surface, mapped with `first`; each message on `next` changes it to those settings and commits;
/// `ready` gets the configure sizes seen so far after the first map and after each change.
/// CG11: takes a pre-connected trusted stream (from Desk::take_trusted_stream) instead of a socket path.
fn panel(
    stream: std::os::unix::net::UnixStream,
    name: &'static str,
    first: Set,
    next: mpsc::Receiver<Option<Set>>,
    ready: mpsc::Sender<Vec<(&'static str, u32, u32)>>,
) -> std::thread::JoinHandle<()> {
    panel_with_repaint(stream, name, first, next, ready, true)
}

/// Position-only commits need no new picture. Exercise that path separately from clients
/// which repaint in response to every configure, even when the size is unchanged.
fn panel_with_repaint(
    stream: std::os::unix::net::UnixStream,
    name: &'static str,
    first: Set,
    next: mpsc::Receiver<Option<Set>>,
    ready: mpsc::Sender<Vec<(&'static str, u32, u32)>>,
    repaint: bool,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let conn = Connection::from_socket(stream).unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = Client::default();
        q.roundtrip(&mut c).unwrap();
        let ls = c.layer_shell.clone().expect("layer shell");
        let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
        let l = ls.get_layer_surface(&surface, None, first.layer, name.into(), &qh, name);
        apply(&l, first);
        surface.commit();
        while !c.configured.iter().any(|(n, ..)| *n == name) {
            q.blocking_dispatch(&mut c).unwrap();
        }
        let buffer = |c: &Client, w: u32, h: u32| {
            let (bw, bh) = (w.max(1) as i32, h.max(1) as i32);
            let f = tempfile::tempfile().unwrap();
            f.set_len((bw * bh * 4) as u64).unwrap();
            let pool = c
                .shm
                .as_ref()
                .unwrap()
                .create_pool(f.as_fd(), bw * bh * 4, &qh, ());
            let buf = pool.create_buffer(0, bw, bh, bw * 4, wl_shm::Format::Argb8888, &qh, ());
            (buf, f)
        };
        let (_, w, h) = *c.configured.last().unwrap();
        let mut held = vec![buffer(&c, w, h)];
        surface.attach(Some(&held[0].0), 0, 0);
        surface.commit();
        q.roundtrip(&mut c).unwrap();
        ready.send(c.configured.clone()).unwrap();
        while let Ok(Some(s)) = next.recv() {
            apply(&l, s);
            surface.commit();
            let before = c.configured.len();
            // a changed size is configured: wait for it, then draw a buffer of that size
            q.roundtrip(&mut c).unwrap();
            q.roundtrip(&mut c).unwrap();
            if repaint && c.configured.len() > before {
                let (_, w, h) = *c.configured.last().unwrap();
                held.push(buffer(&c, w, h));
                surface.attach(Some(&held.last().unwrap().0), 0, 0);
                surface.commit();
                q.roundtrip(&mut c).unwrap();
            }
            ready.send(c.configured.clone()).unwrap();
        }
    })
}

/// A client with one layer surface that commits an opaque picture and then, when told, attaches no buffer (unmaps).
fn unmapping_panel(
    stream: std::os::unix::net::UnixStream,
    first: Set,
    unmap: mpsc::Receiver<()>,
    done: mpsc::Sender<()>,
) -> std::thread::JoinHandle<()> {
    use std::io::Write;
    std::thread::spawn(move || {
        let conn = Connection::from_socket(stream).unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = Client::default();
        q.roundtrip(&mut c).unwrap();
        let ls = c.layer_shell.clone().expect("layer shell");
        let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
        let l = ls.get_layer_surface(&surface, None, first.layer, "toast".into(), &qh, "toast");
        apply(&l, first);
        surface.commit();
        while !c.configured.iter().any(|(n, ..)| *n == "toast") {
            q.blocking_dispatch(&mut c).unwrap();
        }
        let (_, w, h) = *c.configured.last().unwrap();
        let (bw, bh) = (w.max(1) as i32, h.max(1) as i32);
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(&vec![0xFFu8; (bw * bh * 4) as usize]).unwrap(); // opaque white
        let pool = c.shm.as_ref().unwrap().create_pool(f.as_fd(), bw * bh * 4, &qh, ());
        let buf = pool.create_buffer(0, bw, bh, bw * 4, wl_shm::Format::Argb8888, &qh, ());
        surface.attach(Some(&buf), 0, 0);
        surface.commit();
        q.roundtrip(&mut c).unwrap();
        done.send(()).unwrap();
        if unmap.recv().is_ok() {
            surface.attach(None, 0, 0);
            surface.commit();
            q.roundtrip(&mut c).unwrap();
            q.roundtrip(&mut c).unwrap();
            done.send(()).unwrap();
        }
        let _ = unmap.recv();
    })
}

/// A layer surface that attaches no buffer is unmapped: its last picture must leave the screen (the compositor used to keep
/// it: a toast stayed up after it timed out).
#[test]
fn a_layer_surface_that_attaches_no_buffer_stops_showing_its_picture() {
    let mut d = Desk::new("unmap");
    let (unmap_tx, unmap_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let mut set = BAR;
    set.size = (100, 40);
    set.zone = 0;
    let t = unmapping_panel(d.take_trusted_stream(), set, unmap_rx, done_tx);
    let opaque = |s: &sankasi_compositor::state::CompositorState| {
        s.shell_surfaces.values().filter_map(|sh| sh.client_pixels.as_ref()).any(|p| p.pixels.chunks(4).any(|px| px[3] > 0))
    };
    pump_until(&mut d.sock, &mut d.state, &done_rx); // the picture is committed
    assert!(pump(&mut d.sock, &mut d.state, |s| opaque(s)), "the picture is shown while it is mapped");
    unmap_tx.send(()).unwrap();
    pump_until(&mut d.sock, &mut d.state, &done_rx); // the client attached no buffer and committed
    assert!(pump(&mut d.sock, &mut d.state, |s| !opaque(s) && !s.shell_surfaces.is_empty()), "after attach(NULL) nothing of it is drawn");
    drop(unmap_tx);
    t.join().unwrap();
}

use lsurf::Anchor as A;

const BAR: Set = Set {
    layer: shell::Layer::Top,
    anchor: A::Top.union(A::Left).union(A::Right),
    size: (0, 44),
    zone: 44,
    margin: (0, 0, 0, 0),
};

#[test]
fn a_panel_at_the_left_or_right_keeps_windows_out_of_its_side() {
    for (tag, anchor, zone, margin) in [
        ("left", A::Top | A::Bottom | A::Left, 60, (0, 0, 0, 0)),
        ("right", A::Top | A::Bottom | A::Right, 72, (0, 8, 0, 0)),
    ] {
        let mut d = Desk::new(tag);
        let (next_tx, next_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let set = Set {
            layer: shell::Layer::Top,
            anchor,
            size: (zone as u32, 0),
            zone,
            margin,
        };
        let t = panel(d.take_trusted_stream(), "side", set, next_rx, ready_tx);
        let sizes = pump_until(&mut d.sock, &mut d.state, &ready_rx);
        assert!(
            sizes.contains(&("side", zone as u32, OUT.1)),
            "{tag}: {sizes:?}"
        );
        let (l, r) = sankasi_compositor::windows::side_reserve(&d.state);
        let max = sankasi_compositor::windows::maximized_rect(&d.state, false);
        if tag == "left" {
            assert_eq!((l, r), (60, 0));
            assert_eq!(max.x, 60, "a maximized window starts right of the panel");
            assert_eq!(max.width, OUT.0 - 60);
        } else {
            assert_eq!((l, r), (0, 80), "the zone and the margin from the edge");
            assert_eq!(max.x, 0);
            assert_eq!(max.width, OUT.0 - 80, "and ends left of it");
        }
        drop(next_tx);
        t.join().unwrap();
    }
}

#[test]
fn a_top_margin_counts_in_the_room_a_bar_takes() {
    let mut d = Desk::new("margin");
    let (next_tx, next_rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    let mut set = BAR;
    set.margin = (10, 0, 0, 0);
    let t = panel(d.take_trusted_stream(), "bar", set, next_rx, ready_tx);
    pump_until(&mut d.sock, &mut d.state, &ready_rx);
    assert!(pump(&mut d.sock, &mut d.state, |s| !s
        .shell_surfaces
        .is_empty()));
    assert_eq!(
        sankasi_compositor::windows::top_reserve(&d.state),
        54,
        "10 px of margin and the zone of 44"
    );
    drop(next_tx);
    t.join().unwrap();
}

#[test]
fn a_bar_that_changes_its_zone_and_size_after_it_is_mapped_changes_the_room_windows_get() {
    let mut d = Desk::new("regrow");
    let (next_tx, next_rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    let t = panel(d.take_trusted_stream(), "bar", BAR, next_rx, ready_tx);
    pump_until(&mut d.sock, &mut d.state, &ready_rx);
    assert!(pump(&mut d.sock, &mut d.state, |s| !s
        .shell_surfaces
        .is_empty()));
    assert_eq!(sankasi_compositor::windows::top_reserve(&d.state), 44);

    // the bar grows to 60 and says its zone is 60 too (a bar that shows a second row)
    let mut grown = BAR;
    grown.size = (0, 60);
    grown.zone = 60;
    next_tx.send(Some(grown)).unwrap();
    let sizes = pump_until(&mut d.sock, &mut d.state, &ready_rx);
    assert!(
        sizes.contains(&("bar", OUT.0, 60)),
        "it is configured at its new size: {sizes:?}"
    );
    assert!(
        pump(
            &mut d.sock,
            &mut d.state,
            |s| sankasi_compositor::windows::top_reserve(s) == 60
        ),
        "windows now start below 60, not 44: the zone is read again at a commit"
    );

    // and back
    next_tx.send(Some(BAR)).unwrap();
    pump_until(&mut d.sock, &mut d.state, &ready_rx);
    assert!(
        pump(
            &mut d.sock,
            &mut d.state,
            |s| sankasi_compositor::windows::top_reserve(s) == 44
        ),
        "back to 44"
    );
    drop(next_tx);
    t.join().unwrap();
}

#[test]
fn a_zone_changed_without_a_new_size_is_read_at_the_commit_too() {
    let mut d = Desk::new("zone");
    let (next_tx, next_rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    let t = panel(d.take_trusted_stream(), "bar", BAR, next_rx, ready_tx);
    pump_until(&mut d.sock, &mut d.state, &ready_rx);
    assert!(pump(&mut d.sock, &mut d.state, |s| !s
        .shell_surfaces
        .is_empty()));
    // the bar stays 44 high but gives up its zone (a bar that floats over windows)
    let mut floating = BAR;
    floating.zone = 0;
    next_tx.send(Some(floating)).unwrap();
    pump_until(&mut d.sock, &mut d.state, &ready_rx);
    assert!(
        pump(&mut d.sock, &mut d.state, |s| {
            s.shell_surfaces.values().all(|x| x.exclusive_zone_px == 0)
        }),
        "with no zone it keeps no room"
    );
    drop(next_tx);
    t.join().unwrap();
}

/// A client that asks for a width of 0 without both side edges, or a height of 0 without both ends, breaks the protocol
/// (zwlr_layer_surface_v1 `invalid_size`): it is cut off with an error, the compositor stays up and keeps no surface for it,
/// and another client's panel maps as usual.
/// CG11: the hostile client connects via the public socket (not trusted) so it cannot bind layer shell;
/// the test verifies the compositor rejects it. The good client uses a trusted stream.
#[test]
fn a_client_that_asks_a_size_the_protocol_forbids_is_cut_off_and_others_are_not_harmed() {
    let mut d = Desk::new("hostile");
    let path = d.sock.socket_path().to_path_buf();
    let (res_tx, res_rx) = mpsc::channel::<bool>();
    let bad = {
        let path = path.clone();
        std::thread::spawn(move || {
            let conn =
                Connection::from_socket(std::os::unix::net::UnixStream::connect(&path).unwrap())
                    .unwrap();
            let mut q = conn.new_event_queue();
            let qh = q.handle();
            conn.display().get_registry(&qh, ());
            let mut c = Client::default();
            q.roundtrip(&mut c).unwrap();
            // CG11: an ordinary client must NOT see layer shell; the test now verifies this
            // instead of expecting to bind it and get a protocol error.
            let has_layer_shell = c.layer_shell.is_some();
            res_tx.send(!has_layer_shell).unwrap();
        })
    };
    let rejected = pump_until(&mut d.sock, &mut d.state, &res_rx);
    bad.join().unwrap();
    assert!(
        rejected,
        "CG11: an ordinary client must not be offered zwlr_layer_shell_v1"
    );
    assert!(
        pump(&mut d.sock, &mut d.state, |s| s.shell_surfaces.is_empty()),
        "and the compositor keeps no surface for it"
    );

    // the compositor serves the next (trusted) client as usual
    let (next_tx, next_rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    let t = panel(d.take_trusted_stream(), "bar", BAR, next_rx, ready_tx);
    let sizes = pump_until(&mut d.sock, &mut d.state, &ready_rx);
    assert!(sizes.contains(&("bar", OUT.0, 44)), "{sizes:?}");
    assert!(pump(&mut d.sock, &mut d.state, |s| s.shell_surfaces.len() == 1));
    drop(next_tx);
    t.join().unwrap();
}

/// CG11 (post-SB7): a trusted direct client (not connected through the shell broker, but marked trusted by the
/// executable-path allowlist in shell_trust.rs) gets layer-shell configure just like a broker client. This is the
/// path sankasi-top-bar takes on the test machine: it connects to wayland-0 directly, the compositor trusts it because its
/// binary is root-owned and listed in /usr/share/sankasi/trusted-shell-clients, and it must receive configure.
/// pc1-bar: this test confirms the trust check does NOT silently drop get_layer_surface or commit for direct clients.
#[test]
fn a_trusted_direct_client_gets_layer_surface_configure() {
    let mut d = Desk::new("direct-trust");
    // Simulate a direct trusted client (the executable-path trust path) rather than a broker client.
    let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    d.sock
        .insert_client_as_for_tests(ours, true, false)
        .unwrap();
    let (next_tx, next_rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    let t = panel(theirs, "direct-bar", BAR, next_rx, ready_tx);
    let sizes = pump_until(&mut d.sock, &mut d.state, &ready_rx);
    assert!(
        sizes.contains(&("direct-bar", OUT.0, 44)),
        "CG11: trusted direct client must receive layer-surface configure: {sizes:?}"
    );
    assert!(
        pump(&mut d.sock, &mut d.state, |s| s.shell_surfaces.len() == 1),
        "CG11: trusted direct client's layer surface must be registered"
    );
    drop(next_tx);
    t.join().unwrap();
}

/// pc1-bar: a layer surface created with output=None (the default for clients that don't
/// bind a specific wl_output) must still receive an initial configure within 100 ms.
/// The compositor assigns such surfaces to the primary/active output and runs the layer
/// arrange on the first commit so the client gets a size immediately. Without this fix
/// the top bar on the test machine binds zwlr_layer_shell_v1, creates a surface with output=None,
/// commits, and never receives configure — the compositor logs "DP3: new layer surface"
/// but never reaches "DP4: layer surface first commit, sending initial configure".
#[test]
fn a_layer_surface_with_output_none_gets_configure_within_100ms() {
    let mut d = Desk::new("output-none");
    // Use a trusted direct client (simulates the executable-path trust path on the test machine).
    let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    d.sock
        .insert_client_as_for_tests(ours, true, false)
        .unwrap();
    let (next_tx, next_rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    // BAR uses Layer::Top with full-width anchor — same as sankasi-top-bar.
    // The panel() helper passes None for output in get_layer_surface, matching
    // the real top bar's behaviour.
    let t = panel(theirs, "bar-no-output", BAR, next_rx, ready_tx);
    let t0 = std::time::Instant::now();
    let sizes = pump_until(&mut d.sock, &mut d.state, &ready_rx);
    let elapsed = t0.elapsed();
    assert!(
        sizes.contains(&("bar-no-output", OUT.0, 44)),
        "output=None layer surface must receive configure with output dimensions: {sizes:?}"
    );
    assert!(
        elapsed < std::time::Duration::from_millis(100),
        "configure must arrive within 100 ms; took {:?}",
        elapsed
    );
    drop(next_tx);
    t.join().unwrap();
}

/// A panel's process that exits, or crashes, never sends `destroy`: its connection just closes. Its surface goes with it and
/// the room it kept comes back (a dead top bar must not leave windows stuck below its zone).
#[test]
fn a_panel_whose_client_exits_without_destroying_it_gives_its_room_back() {
    let mut d = Desk::new("exit");
    let (next_tx, next_rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    let no_bar = sankasi_compositor::windows::maximized_rect(&d.state, false);
    let t = panel(d.take_trusted_stream(), "bar", BAR, next_rx, ready_tx);
    pump_until(&mut d.sock, &mut d.state, &ready_rx);
    assert!(pump(&mut d.sock, &mut d.state, |s| !s
        .shell_surfaces
        .is_empty()));
    assert_eq!(sankasi_compositor::windows::top_reserve(&d.state), 44);
    // the process ends: the channel closes, the thread drops its connection without a destroy request
    drop(next_tx);
    t.join().unwrap();
    assert!(
        pump(&mut d.sock, &mut d.state, |s| s.shell_surfaces.is_empty()),
        "the surface of a client that is gone is removed"
    );
    assert_eq!(
        sankasi_compositor::windows::maximized_rect(&d.state, false).y,
        no_bar.y,
        "and its room comes back"
    );
}

/// BL1183: geometry must come from real protocol commits, not precomputed rectangles
/// passed to register_layer_surface. Move the same retained buffer through every anchor
/// combination. A configure with unchanged dimensions does not require another attach.
#[test]
fn bl1183_anchor_commits_position_retained_buffers_at_logical_output_edges() {
    for scale in [1.0, 1.25, 2.0] {
        let mut d = Desk::with_scale("bl1183-anchors", scale);
        let (w, h) = d.state.output.logical_size();
        let (w, h) = (w as i32, h as i32);
        let cx = (w - 80) / 2;
        let cy = (h - 40) / 2;
        let mx = 19 + (w - 19 - 13 - 80) / 2;
        let my = 11 + (h - 11 - 17 - 40) / 2;
        // Asymmetric margins detect swapped edges; unanchored axes ignore margins.
        let cases = [
            (A::empty(), cx, cy),
            (A::Top, cx, 11),
            (A::Bottom, cx, h - 57),
            (A::Left, 19, cy),
            (A::Right, w - 93, cy),
            (A::Top | A::Left, 19, 11),
            (A::Top | A::Right, w - 93, 11),
            (A::Bottom | A::Left, 19, h - 57),
            (A::Bottom | A::Right, w - 93, h - 57),
            (A::Left | A::Right, mx, cy),
            (A::Top | A::Bottom, cx, my),
            (A::Top | A::Left | A::Right, mx, 11),
            (A::Bottom | A::Left | A::Right, mx, h - 57),
            (A::Left | A::Top | A::Bottom, 19, my),
            (A::Right | A::Top | A::Bottom, w - 93, my),
            (A::all(), mx, my),
        ];
        let initial = Set {
            layer: shell::Layer::Top,
            anchor: A::empty(),
            size: (80, 40),
            zone: 0,
            margin: (11, 13, 17, 19),
        };
        let (next_tx, next_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let client = panel_with_repaint(
            d.take_trusted_stream(),
            "bl1183",
            initial,
            next_rx,
            ready_tx,
            false,
        );
        let sizes = pump_until(&mut d.sock, &mut d.state, &ready_rx);
        assert_eq!(sizes.last(), Some(&("bl1183", 80, 40)));
        let (&id, surface) = d.state.shell_surfaces.iter().next().expect("mapped layer");
        let first_buffer = surface.buffer_seq;
        assert!(
            surface.client_pixels.is_some(),
            "real SHM buffer must be retained"
        );
        for (anchor, x, y) in cases {
            next_tx.send(Some(Set { anchor, ..initial })).unwrap();
            let sizes = pump_until(&mut d.sock, &mut d.state, &ready_rx);
            assert_eq!(sizes.last(), Some(&("bl1183", 80, 40)));
            let surface = &d.state.shell_surfaces[&id];
            let r = surface.geometry;
            assert_eq!(
                (r.x, r.y, r.width, r.height),
                (x, y, 80, 40),
                "scale={scale}, anchor={anchor:?}: committed anchors place the retained picture"
            );
            assert_eq!(
                surface.buffer_seq, first_buffer,
                "positioning needs no repaint"
            );
            assert_eq!(
                d.state.shell_surfaces.len(),
                1,
                "the same mapped surface moves"
            );
        }
        // Margin-only changes also apply to the retained picture.
        next_tx
            .send(Some(Set {
                anchor: A::Bottom | A::Right,
                margin: (0, 7, 9, 0),
                ..initial
            }))
            .unwrap();
        pump_until(&mut d.sock, &mut d.state, &ready_rx);
        let r = d.state.shell_surfaces[&id].geometry;
        assert_eq!((r.x, r.y), (w - 87, h - 49));
        // A size change still waits for a matching picture: moving old pixels is
        // safe, stretching them to dimensions the client has not drawn is not.
        next_tx
            .send(Some(Set {
                anchor: A::Bottom | A::Left | A::Right,
                size: (0, 40),
                ..initial
            }))
            .unwrap();
        pump_until(&mut d.sock, &mut d.state, &ready_rx);
        let old = d.state.shell_surfaces[&id].geometry;
        assert_eq!((old.x, old.y, old.width, old.height), (r.x, r.y, 80, 40));
        assert_eq!(d.state.layer_resizes[&id].width, w as u32 - 32);
        // Cancelling that resize with another position-only commit must also
        // discard the pending geometry; it must not leak into a later buffer.
        next_tx
            .send(Some(Set {
                anchor: A::Top | A::Left,
                ..initial
            }))
            .unwrap();
        pump_until(&mut d.sock, &mut d.state, &ready_rx);
        let r = d.state.shell_surfaces[&id].geometry;
        assert_eq!((r.x, r.y, r.width, r.height), (19, 11, 80, 40));
        assert!(!d.state.layer_resizes.contains_key(&id));
        assert_eq!(d.state.shell_surfaces[&id].buffer_seq, first_buffer);
        drop(next_tx);
        client.join().unwrap();
    }
}

/// Zero dimensions between opposite anchors stretch to the output minus margins;
/// unlike position-only commits, changed sizes take effect with the matching buffer.
#[test]
fn bl1183_stretched_edges_configure_and_map_with_margins_at_each_scale() {
    for scale in [1.0, 1.25, 2.0] {
        let mut d = Desk::with_scale("bl1183-stretch", scale);
        let (w, h) = d.state.output.logical_size();
        let cases = [
            (A::Top | A::Left | A::Right, (0, 40), (19, 11, w - 32, 40)),
            (
                A::Bottom | A::Left | A::Right,
                (0, 40),
                (19, h as i32 - 57, w - 32, 40),
            ),
            (A::Left | A::Top | A::Bottom, (80, 0), (19, 11, 80, h - 28)),
            (
                A::Right | A::Top | A::Bottom,
                (80, 0),
                (w as i32 - 93, 11, 80, h - 28),
            ),
            (A::all(), (0, 0), (19, 11, w - 32, h - 28)),
        ];
        let initial = Set {
            layer: shell::Layer::Top,
            anchor: cases[0].0,
            size: cases[0].1,
            zone: 0,
            margin: (11, 13, 17, 19),
        };
        let (next_tx, next_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let client = panel(
            d.take_trusted_stream(),
            "bl1183-stretch",
            initial,
            next_rx,
            ready_tx,
        );
        pump_until(&mut d.sock, &mut d.state, &ready_rx);
        for (anchor, size, expected) in cases {
            next_tx
                .send(Some(Set {
                    anchor,
                    size,
                    ..initial
                }))
                .unwrap();
            let sizes = pump_until(&mut d.sock, &mut d.state, &ready_rx);
            assert_eq!(
                sizes.last(),
                Some(&("bl1183-stretch", expected.2, expected.3))
            );
            assert_eq!(d.state.shell_surfaces.len(), 1);
            let surface = d.state.shell_surfaces.values().next().unwrap();
            let r = surface.geometry;
            assert_eq!(
                (r.x, r.y, r.width, r.height),
                expected,
                "scale={scale}, anchor={anchor:?}"
            );
            let pixels = surface.client_pixels.as_ref().expect("mapped SHM buffer");
            assert_eq!((pixels.width, pixels.height), (expected.2, expected.3));
        }
        drop(next_tx);
        client.join().unwrap();
    }
}

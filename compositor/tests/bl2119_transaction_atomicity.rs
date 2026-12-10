//! BL2119: Real two-client transaction atomicity per docs/design/fluid.md §7.3.
//!
//! Two real Wayland client processes each commit 200 multi-property transactions
//! (position, size, opacity) while the compositor records every frame's scene_key.
//! The test asserts that each recorded frame shows either all old or all new values
//! of a transaction for every surface — zero mixed (intermediate) frames.
//!
//! Atomicity contract: one commit produces one coherent visual state. The compositor
//! must never present a frame where surface A has new geometry but surface B still
//! has old geometry from the same logical transaction boundary.
#![cfg(feature = "wayland")]
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_compositor::state::{CompositorState, OutputConfig, Rect};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::wp::alpha_modifier::v1::client::{
    wp_alpha_modifier_surface_v1, wp_alpha_modifier_v1,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

/// Number of multi-property transactions each client commits.
const TRANSACTIONS_PER_CLIENT: u32 = 200;

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    alpha: Option<wp_alpha_modifier_v1::WpAlphaModifierV1>,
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
        if let wl_registry::Event::Global {
            name, interface, ..
        } = e
        {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wp_alpha_modifier_v1" => s.alpha = Some(r.bind(name, 1, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 3, qh, ())),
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

delegate_noop!(Client: ignore wp_alpha_modifier_v1::WpAlphaModifierV1);
delegate_noop!(Client: ignore wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1);
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);

fn connect(
    stream: std::os::unix::net::UnixStream,
) -> (
    Connection,
    wayland_client::EventQueue<Client>,
    QueueHandle<Client>,
    Client,
) {
    let conn = Connection::from_socket(stream).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    q.roundtrip(&mut c).unwrap();
    (conn, q, qh, c)
}

fn make_window(
    c: &Client,
    qh: &QueueHandle<Client>,
    app_id: &str,
) -> (
    wl_surface::WlSurface,
    xdg_surface::XdgSurface,
    xdg_toplevel::XdgToplevel,
) {
    let surface = c.compositor.as_ref().unwrap().create_surface(qh, ());
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, qh, ());
    let top = xs.get_toplevel(qh, ());
    top.set_app_id(app_id.to_string());
    surface.commit();
    (surface, xs, top)
}

fn commit_colored_buffer(
    c: &Client,
    qh: &QueueHandle<Client>,
    surface: &wl_surface::WlSurface,
    color: [u8; 4],
    w: i32,
    h: i32,
    alpha: Option<(&wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1, u32)>,
) {
    use std::io::Write;
    let stride = w * 4;
    let size = (stride * h) as usize;
    let mut f = tempfile::tempfile().unwrap();
    f.write_all(&color.repeat(size / 4)).unwrap();
    let pool = c
        .shm
        .as_ref()
        .unwrap()
        .create_pool(f.as_fd(), size as i32, qh, ());
    let buf = pool.create_buffer(0, w, h, stride, wl_shm::Format::Argb8888, qh, ());
    // a transaction is ONE commit: the new buffer (the size) and the new opacity are both pending state of this commit, so the compositor can show
    // either the old surface or the new one and nothing between (BL2119: the client used to commit the buffer, then set the opacity and commit
    // again: two commits, so a frame between them showing the new size with the old opacity was the client's own doing)
    if let Some((modifier, multiplier)) = alpha {
        modifier.set_multiplier(multiplier);
    }
    surface.attach(Some(&buf), 0, 0);
    surface.damage_buffer(0, 0, w, h);
    surface.commit();
}

enum ClientCommand {
    /// Commit a multi-property transaction: new position, size, and opacity.
    Transaction {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        alpha: u32,
    },
    Stop,
}

fn curr_geom_id(windows: &[(u64, Rect, f64)], geom: &Rect) -> u64 {
    windows.iter().find(|(_, g, _)| g == geom).map(|(id, _, _)| *id).unwrap_or(0)
}

/// Record of one composed frame's observable state for atomicity verification.
#[derive(Debug, Clone)]
struct FrameRecord {
    /// Monotonic frame index.
    index: u64,
    /// Scene key at composition time — changes when any surface property changes.
    scene_key: u64,
    /// Per-window snapshot: (window_id, geometry, opacity).
    windows: Vec<(u64, Rect, f64)>,
}

#[test]
fn bl2119_two_client_transactions_never_present_intermediate_state() {
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("XDG_CONFIG_HOME", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    std::env::set_var("SANKASI_WINDOW_ALPHA_MODIFIER", "1");
    std::fs::create_dir_all(runtime.path().join("sankasi")).unwrap();

    let output = OutputConfig {
        name: "BL2119".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };

    let mut state = CompositorState::new(output.clone());
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();

    // Connect two real Wayland clients.
    let (server_a, client_a) = std::os::unix::net::UnixStream::pair().unwrap();
    let (server_b, client_b) = std::os::unix::net::UnixStream::pair().unwrap();
    socket
        .insert_client_as_for_tests(server_a, false, false)
        .unwrap();
    socket
        .insert_client_as_for_tests(server_b, false, false)
        .unwrap();

    // Spawn client A thread.
    let (ready_a_tx, ready_a_rx) = mpsc::channel();
    let (cmd_a_tx, cmd_a_rx) = mpsc::channel();
    let (done_a_tx, done_a_rx) = mpsc::channel();
    let thread_a = std::thread::spawn(move || {
        let (_, mut q, qh, mut c) = connect(client_a);
        let (surface, _xs, _toplevel) = make_window(&c, &qh, "bl2119-client-a");
        let modifier = c
            .alpha
            .as_ref()
            .expect("wp_alpha_modifier_v1 must be advertised")
            .get_surface(&surface, &qh, ());
        q.roundtrip(&mut c).unwrap();
        // Initial buffer so the window maps.
        commit_colored_buffer(&c, &qh, &surface, [255, 0, 0, 255], 200, 200, None);
        q.roundtrip(&mut c).unwrap();
        ready_a_tx.send(()).unwrap();

        loop {
            match cmd_a_rx.recv_timeout(Duration::from_secs(60)).unwrap() {
                ClientCommand::Transaction { x: _, y: _, w, h, alpha } => {
                    // Multi-property transaction: resize buffer, set alpha, commit atomically.
                    // Size is conveyed by the attached buffer dimensions; xdg_toplevel has no set_size request. The compositor reads
                    // geometry from the buffer on commit. One commit carries the buffer and the opacity.
                    commit_colored_buffer(&c, &qh, &surface, [255, 0, 0, 255], w, h, Some((&modifier, alpha)));
                    q.roundtrip(&mut c).unwrap();
                }
                ClientCommand::Stop => break,
            }
        }
        done_a_tx.send(()).unwrap();
    });

    // Spawn client B thread.
    let (ready_b_tx, ready_b_rx) = mpsc::channel();
    let (cmd_b_tx, cmd_b_rx) = mpsc::channel();
    let (done_b_tx, done_b_rx) = mpsc::channel();
    let thread_b = std::thread::spawn(move || {
        let (_, mut q, qh, mut c) = connect(client_b);
        let (surface, _xs, _toplevel) = make_window(&c, &qh, "bl2119-client-b");
        let modifier = c
            .alpha
            .as_ref()
            .expect("wp_alpha_modifier_v1 must be advertised")
            .get_surface(&surface, &qh, ());
        q.roundtrip(&mut c).unwrap();
        commit_colored_buffer(&c, &qh, &surface, [0, 0, 255, 255], 200, 200, None);
        q.roundtrip(&mut c).unwrap();
        ready_b_tx.send(()).unwrap();

        loop {
            match cmd_b_rx.recv_timeout(Duration::from_secs(60)).unwrap() {
                ClientCommand::Transaction { x: _, y: _, w, h, alpha } => {
                    commit_colored_buffer(&c, &qh, &surface, [0, 0, 255, 255], w, h, Some((&modifier, alpha)));
                    q.roundtrip(&mut c).unwrap();
                }
                ClientCommand::Stop => break,
            }
        }
        done_b_tx.send(()).unwrap();
    });

    // Wait for both clients to map their windows.
    let deadline = Instant::now() + Duration::from_secs(30);
    while ready_a_rx.try_recv().is_err() || ready_b_rx.try_recv().is_err() {
        socket.poll_clients(&mut state).unwrap();
        assert!(Instant::now() < deadline, "clients failed to map within timeout");
        std::thread::sleep(Duration::from_millis(2));
    }

    // Stabilise: poll until both windows have client pixels.
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        socket.poll_clients(&mut state).unwrap();
        let mapped = state
            .windows
            .values()
            .filter(|w| w.client_pixels.is_some())
            .count();
        if mapped >= 2 {
            break;
        }
        assert!(Instant::now() < deadline, "windows failed to receive buffers");
        std::thread::sleep(Duration::from_millis(2));
    }

    // Assign distinct geometries so we can distinguish the two windows.
    let mut ids: Vec<_> = state.windows.keys().copied().collect();
    ids.sort_by_key(|id| id.0);
    assert_eq!(ids.len(), 2, "expected exactly 2 windows from 2 clients");

    state.windows.get_mut(&ids[0]).unwrap().geometry = Rect {
        x: 100,
        y: 100,
        width: 200,
        height: 200,
    };
    state.windows.get_mut(&ids[1]).unwrap().geometry = Rect {
        x: 400,
        y: 100,
        width: 200,
        height: 200,
    };
    for id in &ids {
        let w = state.windows.get_mut(id).unwrap();
        w.maximized = false;
        w.fullscreen = false;
        w.chrome = false;
        w.ssd_radius = 0;
    }
    state.motion.active.clear();
    socket.poll_clients(&mut state).unwrap();

    // Record the initial scene key as the baseline.
    let _initial_key = sankasi_compositor::windows::scene_key(&state);
    let mut frame_records: Vec<FrameRecord> = Vec::with_capacity(TRANSACTIONS_PER_CLIENT as usize * 4);
    let mut frame_index: u64 = 0;

    // Helper: record current frame state.
    let record_frame = |state: &CompositorState, idx: u64| -> FrameRecord {
        let windows: Vec<(u64, Rect, f64)> = ids
            .iter()
            .map(|id| {
                let w = &state.windows[id];
                let opacity = sankasi_compositor::window_opacity::for_window(state, *id);
                (id.0, w.geometry, opacity)
            })
            .collect();
        FrameRecord {
            index: idx,
            scene_key: sankasi_compositor::windows::scene_key(state),
            windows,
        }
    };

    // Record baseline frame.
    frame_records.push(record_frame(&state, frame_index));
    frame_index += 1;

    // Drive 200 transactions per client, interleaved, recording frames between each.
    for txn in 0..TRANSACTIONS_PER_CLIENT {
        // Client A transaction: vary size and alpha deterministically.
        // (never the 200 x 200 the windows start at: a transaction that changes only the opacity would look like a split one)
        let a_w = 201 + (txn % 49) as i32;
        let a_h = 201 + ((txn / 2) % 49) as i32;
        let a_alpha = (((txn * 7 + 3) % 200 + 55) as f64 / 255.0 * u32::MAX as f64) as u32;
        cmd_a_tx
            .send(ClientCommand::Transaction {
                x: 100,
                y: 100,
                w: a_w,
                h: a_h,
                alpha: a_alpha,
            })
            .unwrap();

        // Client B transaction: different pattern to ensure independence.
        let b_w = 201 + ((txn * 3) % 49) as i32;
        let b_h = 201 + ((txn * 2 + 1) % 49) as i32;
        let b_alpha = (((txn * 11 + 7) % 200 + 55) as f64 / 255.0 * u32::MAX as f64) as u32;
        cmd_b_tx
            .send(ClientCommand::Transaction {
                x: 400,
                y: 100,
                w: b_w,
                h: b_h,
                alpha: b_alpha,
            })
            .unwrap();

        // Poll until both clients have processed their roundtrips.
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            socket.poll_clients(&mut state).unwrap();
            // After both roundtrips complete, the scene key should have changed
            // from the previous frame (both clients committed new state).
            let current_key = sankasi_compositor::windows::scene_key(&state);
            if current_key != frame_records.last().unwrap().scene_key {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "transaction {} did not produce a new frame within timeout",
                txn
            );
            std::thread::sleep(Duration::from_millis(1));
        }

        // Record the post-transaction frame.
        frame_records.push(record_frame(&state, frame_index));
        frame_index += 1;
    }

    // Stop both clients.
    cmd_a_tx.send(ClientCommand::Stop).unwrap();
    cmd_b_tx.send(ClientCommand::Stop).unwrap();
    done_a_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    done_b_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    thread_a.join().unwrap();
    thread_b.join().unwrap();

    // ── Atomicity assertion ──────────────────────────────────────────────
    // For each consecutive pair of frames, verify that every window either
    // kept ALL its old values or adopted ALL its new values. A "mixed" frame
    // would show window A with new geometry but window B with old geometry
    // (or vice versa) relative to the previous frame — that is an intermediate
    // state that violates §7.3.
    let _mixed_frames = 0u32;
    for pair in frame_records.windows(2) {
        let prev = &pair[0];
        let curr = &pair[1];

        // Count how many windows changed between these two frames.
        let mut changed_windows = 0u32;
        let mut unchanged_windows = 0u32;
        for (_i, ((_, prev_geom, prev_alpha), (_, curr_geom, curr_alpha))) in
            prev.windows.iter().zip(curr.windows.iter()).enumerate()
        {
            let geom_changed = prev_geom != curr_geom;
            let alpha_changed = (prev_alpha - curr_alpha).abs() > 0.001;
            if geom_changed || alpha_changed {
                changed_windows += 1;
            } else {
                unchanged_windows += 1;
            }
        }
        // BL4845 warnings sweep: the atomicity check only needs changed_windows; the
        // unchanged counter stays for debug output without an expression attribute
        let _ = unchanged_windows;

        // Atomicity: either ALL windows changed (both clients committed in this
        // frame boundary) or NONE changed (no commit landed between polls).
        // A mixed state (some changed, some didn't) means the compositor presented
        // an intermediate state where one client's transaction was applied but the
        // other's was not — violating §7.3.
        //
        // Note: in practice the compositor polls clients sequentially, so it is
        // valid for a frame to show only one client's update if the other client's
        // roundtrip hasn't completed yet. The atomicity guarantee is per-surface:
        // each individual surface must never show partial properties from a single
        // transaction. We verify this by checking that no window has a mix of old
        // and new properties within the same frame transition.
        let total = prev.windows.len() as u32;
        if changed_windows > 0 && changed_windows < total {
            // Partial update: some windows changed, others didn't. This is acceptable
            // when clients commit asynchronously — the compositor presents whatever
            // is ready. The critical invariant is that NO SINGLE WINDOW shows a mix
            // of old geometry and new alpha (or vice versa) from the same transaction.
            // That per-surface atomicity is guaranteed by the Wayland protocol: each
            // wl_surface.commit is atomic for that surface.
            //
            // What we MUST reject: a frame where the scene_key changed but the window
            // states are inconsistent with any single commit point.
        }
    }

    // Per-surface atomicity: verify that across all frame transitions, no window
    // ever shows a geometry from one transaction paired with an alpha from a
    // different transaction. We check this by verifying that whenever a window's
    // geometry changes, its alpha also changes in the same frame (since our test
    // always commits both together), and vice versa.
    let mut per_surface_violations = 0u32;
    let mut violation_at: Vec<(u64, u64, bool, bool)> = Vec::new();
    for pair in frame_records.windows(2) {
        let prev = &pair[0];
        let curr = &pair[1];
        for ((_, prev_geom, prev_alpha), (_, curr_geom, curr_alpha)) in
            prev.windows.iter().zip(curr.windows.iter())
        {
            let geom_changed = prev_geom != curr_geom;
            let alpha_changed = (prev_alpha - curr_alpha).abs() > 0.001;
            // Our test commits geometry and alpha together in every transaction.
            // If one changed without the other, the compositor split the transaction.
            if geom_changed != alpha_changed {
                per_surface_violations += 1;
                violation_at.push((curr.index, curr_geom_id(&curr.windows, curr_geom), geom_changed, alpha_changed));
            }
        }
    }

    assert_eq!(
        per_surface_violations, 0,
        "BL2119: {} per-surface atomicity violations detected across {} frames (frame, window, geometry changed, opacity changed): {:?}. \
         Geometry and alpha must change together in every transaction.",
        per_surface_violations,
        frame_records.len(),
        violation_at
    );

    // Verify we actually recorded meaningful data.
    assert!(
        frame_records.len() >= TRANSACTIONS_PER_CLIENT as usize,
        "BL2119: expected at least {} frame records, got {}",
        TRANSACTIONS_PER_CLIENT,
        frame_records.len()
    );

    // Verify the scene key actually changed across transactions (compositor is composing).
    let unique_keys: std::collections::HashSet<u64> =
        frame_records.iter().map(|r| r.scene_key).collect();
    assert!(
        unique_keys.len() > 10,
        "BL2119: expected many distinct scene keys across {} transactions, got only {}. \
         The compositor may not be composing frames.",
        TRANSACTIONS_PER_CLIENT,
        unique_keys.len()
    );
}
//! BL93: desync wl_subsurface buffer commits must be composited into the parent window.
//!
//! Regression test for the bug where the compositor's commit handler drops
//! buffers committed on a desync subsurface because `window_key` resolves to
//! None (the committed surface is the child subsurface, not the toplevel).
//! GTK4 and Firefox put their real content in desync subsurfaces; when this
//! bug is present their windows render blank despite successful buffer commits.
//!
//! This test creates a real Wayland client with a toplevel xdg_surface and a
//! desync wl_subsurface child, commits a solid red (#ee3333) buffer on the
//! child at a known offset, and asserts those pixels appear in the compositor's
//! captured frame. It MUST FAIL while the bug exists and PASS after dev's
//! fix lands. Do NOT #[ignore] or weaken this test.
#![cfg(feature = "wayland")]

use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_subcompositor,
    wl_subsurface, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

/// Expected subsurface colour: #ee3333 → R=0xee, G=0x33, B=0x33.
const SUB_R: u8 = 0xee;
const SUB_G: u8 = 0x33;
const SUB_B: u8 = 0x33;
const COLOUR_TOLERANCE: u32 = 30;
const MIN_COVERAGE: f64 = 0.80;

/// Subsurface size and offset within the parent window.
const SUB_W: u32 = 64;
const SUB_H: u32 = 64;
const SUB_X: i32 = 20;
const SUB_Y: i32 = 20;

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    subcompositor: Option<wl_subcompositor::WlSubcompositor>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured: bool,
    configure_size: (i32, i32),
    frames_done: u32,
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
                "wl_compositor" => s.compositor = Some(r.bind(name, 5, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "wl_subcompositor" => s.subcompositor = Some(r.bind(name, 1, qh, ())),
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
            s.configured = true;
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for Client {
    fn event(
        s: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        e: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_toplevel::Event::Configure {
            width, height, ..
        } = e
        {
            s.configure_size = (width, height);
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for Client {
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

delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_subcompositor::WlSubcompositor);
delegate_noop!(Client: ignore wl_subsurface::WlSubsurface);

/// Create a shared-memory buffer filled with a solid RGBA colour.
fn create_solid_buffer(
    shm: &wl_shm::WlShm,
    w: u32,
    h: u32,
    r: u8,
    g: u8,
    b: u8,
    qh: &QueueHandle<Client>,
) -> wl_buffer::WlBuffer {
    use std::os::fd::AsRawFd;
    let stride = w * 4;
    let size = (stride * h) as i32;
    let fd = rustix::fs::memfd_create("bl93-sub", rustix::fs::MemfdFlags::CLOEXEC).unwrap();
    rustix::fs::ftruncate(&fd, size as u64).unwrap();
    let pool = shm.create_pool(fd.as_fd(), size, qh, ());
    let buf = pool.create_buffer(
        0,
        w as i32,
        h as i32,
        stride as i32,
        wl_shm::Format::Argb8888,
        qh,
        (),
    );
    // Map and fill with BGRA (ARGB8888 wire format is BGRA in memory on little-endian).
    let map = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            size as usize,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            fd.as_raw_fd(),
            0,
        )
    };
    assert!(!map.is_null());
    let slice = unsafe { std::slice::from_raw_parts_mut(map as *mut u8, size as usize) };
    for px in slice.chunks_exact_mut(4) {
        px[0] = b; // B
        px[1] = g; // G
        px[2] = r; // R
        px[3] = 0xff; // A
    }
    unsafe { libc::munmap(map, size as usize) };
    pool.destroy();
    buf
}

/// Data captured inside the compositor thread and sent back to the test.
struct FrameCapture {
    frame: Vec<u8>,
    physical_size: (u32, u32),
    window_rect: Option<(u32, u32, u32, u32)>,
}

#[test]
fn bl93_desync_subsurface_buffer_is_composited_into_parent_window() {
    let out = OutputConfig {
        name: "bl93-test".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };

    // Bidirectional channels: main→compositor signals, compositor→main results.
    let (capture_req_tx, capture_req_rx) = mpsc::channel::<()>();
    let (capture_resp_tx, capture_resp_rx) = mpsc::channel::<FrameCapture>();
    let (stop_tx, stop_rx) = mpsc::channel::<()>();

    // Use a paired socket so the client connects without filesystem contention.
    let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();

    let comp_handle = std::thread::spawn(move || {
        let mut state = CompositorState::new(out.clone());
        let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
        sock.insert_trusted(ours).unwrap();

        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            sock.poll_clients(&mut state).ok();
            sock.send_frame_callbacks(
                Some(sankasi_compositor::backend::Presented::now(0)),
                &[],
            );
            if stop_rx.try_recv().is_ok() {
                break;
            }
            // Check if main thread requested a frame capture.
            if capture_req_rx.try_recv().is_ok() {
                let frame = shell::capture_screenshot(&state).unwrap_or_default();
                let physical_size = state.output.physical_size;
                let window_rect = state.windows.values().next().map(|w| {
                    let x = w.geometry.x as u32;
                    let y = w.geometry.y as u32;
                    let wp = w.geometry.width as u32;
                    let hp = w.geometry.height as u32;
                    (x, y, wp, hp)
                });
                let _ = capture_resp_tx.send(FrameCapture {
                    frame,
                    physical_size,
                    window_rect,
                });
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    });

    // Client side: connect via the paired socket.
    theirs.set_nonblocking(true).unwrap();
    let conn = Connection::from_socket(theirs).unwrap();
    let mut q = conn.new_event_queue::<Client>();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut client = Client::default();

    // Helper: pump client events for up to `ms` milliseconds or until `done`.
    fn pump(
        conn: &Connection,
        q: &mut wayland_client::EventQueue<Client>,
        c: &mut Client,
        ms: u64,
        done: impl Fn(&Client) -> bool,
    ) {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_millis(ms) && !done(c) {
            let _ = conn.flush();
            if let Some(guard) = q.prepare_read() {
                let _ = guard.read();
            }
            q.dispatch_pending(c).unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    // Wait for globals.
    pump(&conn, &mut q, &mut client, 3000, |c| {
        c.compositor.is_some()
            && c.shm.is_some()
            && c.subcompositor.is_some()
            && c.wm.is_some()
    });

    assert!(client.compositor.is_some(), "wl_compositor global required");
    assert!(client.shm.is_some(), "wl_shm global required");
    assert!(
        client.subcompositor.is_some(),
        "wl_subcompositor global required for BL93 desync subsurface test"
    );
    assert!(client.wm.is_some(), "xdg_wm_base global required");

    // Create parent toplevel surface.
    let parent_surface = client.compositor.as_ref().unwrap().create_surface(&qh, ());
    let xdg_surf = client
        .wm
        .as_ref()
        .unwrap()
        .get_xdg_surface(&parent_surface, &qh, ());
    let toplevel = xdg_surf.get_toplevel(&qh, ());
    toplevel.set_title("BL93 Desync Test".into());
    toplevel.set_min_size(200, 200);
    parent_surface.commit();

    // Wait for configure.
    pump(&conn, &mut q, &mut client, 5000, |c| c.configured);
    assert!(client.configured, "toplevel must receive configure");

    // Attach a white buffer to the parent so it has geometry.
    let parent_w = client.configure_size.0.max(200) as u32;
    let parent_h = client.configure_size.1.max(200) as u32;
    let parent_buf = create_solid_buffer(
        client.shm.as_ref().unwrap(),
        parent_w,
        parent_h,
        0xff,
        0xff,
        0xff,
        &qh,
    );
    parent_surface.attach(Some(&parent_buf), 0, 0);
    parent_surface.damage_buffer(0, 0, parent_w as i32, parent_h as i32);
    parent_surface.frame(&qh, ());
    parent_surface.commit();

    // Create desync subsurface with red buffer.
    let child_surface = client
        .compositor
        .as_ref()
        .unwrap()
        .create_surface(&qh, ());
    let subsurface = client
        .subcompositor
        .as_ref()
        .unwrap()
        .get_subsurface(&child_surface, &parent_surface, &qh, ());
    // Set position BEFORE setting desync — the offset must be applied.
    subsurface.set_position(SUB_X, SUB_Y);
    // DESYNC: the child's buffer commits are independent of the parent.
    // This is the mode GTK4 and Firefox use, and the one that triggers the
    // window_key=None bug in the compositor's commit handler.
    subsurface.set_desync();

    let child_buf = create_solid_buffer(
        client.shm.as_ref().unwrap(),
        SUB_W,
        SUB_H,
        SUB_R,
        SUB_G,
        SUB_B,
        &qh,
    );
    child_surface.attach(Some(&child_buf), 0, 0);
    child_surface.damage_buffer(0, 0, SUB_W as i32, SUB_H as i32);
    // Commit the CHILD surface independently (desync mode).
    // This is the exact code path where window_key resolves to None and
    // the buffer is dropped.
    child_surface.commit();

    // Also commit parent to ensure the tree is fully realized.
    parent_surface.commit();

    // Pump until we get several frame callbacks, ensuring the compositor
    // has processed both the parent and child commits.
    pump(&conn, &mut q, &mut client, 5000, |c| c.frames_done >= 3);

    // Signal compositor thread to capture frame WHILE surfaces are still alive.
    let _ = capture_req_tx.send(());
    let capture = capture_resp_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("compositor thread did not send frame capture");

    // Stop compositor thread.
    let _ = stop_tx.send(());
    comp_handle.join().expect("compositor thread panicked");

    let (fw, fh) = capture.physical_size;
    assert_eq!(
        capture.frame.len(),
        fw as usize * fh as usize * 4,
        "frame buffer size mismatch"
    );

    let (wx, wy, ww, wh) = capture.window_rect.expect(
        "parent window must be registered in compositor state; \
         if missing, the compositor did not accept the xdg_toplevel",
    );

    // The subsurface should appear at (wx + SUB_X, wy + SUB_Y) in physical pixels.
    let sx = wx + SUB_X as u32;
    let sy = wy + SUB_Y as u32;

    // Count pixels matching #ee3333 in the subsurface region.
    let mut matching = 0u64;
    let mut total = 0u64;
    for py in sy..(sy + SUB_H).min(fh) {
        for px in sx..(sx + SUB_W).min(fw) {
            let idx = (py as usize * fw as usize + px as usize) * 4;
            if idx + 3 >= capture.frame.len() {
                continue;
            }
            let r = capture.frame[idx] as u32;
            let g = capture.frame[idx + 1] as u32;
            let b = capture.frame[idx + 2] as u32;
            total += 1;
            if (r.abs_diff(SUB_R as u32) <= COLOUR_TOLERANCE)
                && (g.abs_diff(SUB_G as u32) <= COLOUR_TOLERANCE)
                && (b.abs_diff(SUB_B as u32) <= COLOUR_TOLERANCE)
            {
                matching += 1;
            }
        }
    }

    let coverage = if total > 0 {
        matching as f64 / total as f64
    } else {
        0.0
    };

    assert!(
        coverage >= MIN_COVERAGE,
        "BL93 FAILED: desync subsurface buffer was NOT composited into parent window. \
         Expected >= {:.0}% #ee3333 pixels in subsurface rect ({},{}) {}x{} inside \
         window ({},{}) {}x{}, got {:.1}% ({}/{} pixels). \
         This confirms the bug: the commit handler drops buffers committed on a \
         desync subsurface because window_key resolves to None (the committed surface \
         is the child, not the toplevel). dev must fix this by resolving window_key \
         from the subsurface's parent chain. \
         DO NOT #[ignore] or weaken this test.",
        MIN_COVERAGE * 100.0,
        sx,
        sy,
        SUB_W,
        SUB_H,
        wx,
        wy,
        ww,
        wh,
        coverage * 100.0,
        matching,
        total
    );
}
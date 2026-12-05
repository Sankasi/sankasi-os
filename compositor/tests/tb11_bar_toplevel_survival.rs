//! TB11-toplevel-survival: the real sankasi-top-bar binary must survive
//! when a real xdg_toplevel window is mapped on the compositor. Regression
//! for the test machine where the bar crashed with "Missing event_created_child
//! specialization for event opcode 0 of zwlr_foreign_toplevel_manager_v1"
//! whenever any window opened — the wayland-client library panicked because
//! the event_created_child! macro was at module level instead of inside
//! the impl Dispatch block.
//!
//! This test spawns the real bar binary against the headless compositor,
//! waits for it to connect and receive configure, then spawns a REAL
//! xdg_toplevel client that creates and maps a window (triggering the
//! compositor's foreign-toplevel-manager to broadcast EVT_TOPLEVEL to all
//! subscribed clients including the bar). It then pumps for 2 seconds and
//! asserts the bar process is still alive. Without the fix inside the
//! impl Dispatch block, the bar panics when EVT_TOPLEVEL arrives.

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

// --- Inline xdg_toplevel client ---

#[derive(Default)]
struct ToplevelClient {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured: bool,
}

impl Dispatch<wl_registry::WlRegistry, ()> for ToplevelClient {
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

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for ToplevelClient {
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

impl Dispatch<xdg_surface::XdgSurface, ()> for ToplevelClient {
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

delegate_noop!(ToplevelClient: ignore wl_compositor::WlCompositor);
delegate_noop!(ToplevelClient: ignore wl_shm::WlShm);
delegate_noop!(ToplevelClient: ignore wl_shm_pool::WlShmPool);
delegate_noop!(ToplevelClient: ignore wl_buffer::WlBuffer);
delegate_noop!(ToplevelClient: ignore wl_surface::WlSurface);
delegate_noop!(ToplevelClient: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(ToplevelClient: ignore wl_callback::WlCallback);

/// Spawn a minimal xdg_toplevel client that creates a window, commits a
/// buffer, and returns once configured. The connection stays alive (and
/// the window stays mapped) until the returned Connection is dropped.
fn spawn_toplevel_client(socket_path: &std::path::Path) -> Connection {
    let conn =
        Connection::from_socket(std::os::unix::net::UnixStream::connect(socket_path).unwrap())
            .unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = ToplevelClient::default();
    q.roundtrip(&mut c).unwrap();

    let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
    let top = xs.get_toplevel(&qh, ());
    top.set_app_id("com.test.survival".into());
    top.set_title("Survival Test Window".into());
    surface.commit();

    // Wait for initial configure from compositor.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !c.configured && Instant::now() < deadline {
        q.blocking_dispatch(&mut c).unwrap();
    }
    assert!(c.configured, "toplevel client did not receive configure within 5s");

    // Create and attach a solid-colour buffer so the window is mapped.
    let f = tempfile::tempfile().unwrap();
    let w = 200i32;
    let h = 200i32;
    let px: Vec<u8> = (0..w * h)
        .flat_map(|_| [0x44u8, 0x88u8, 0xCCu8, 255u8])
        .collect();
    (&f).write_all(&px).unwrap();
    let pool = c
        .shm
        .as_ref()
        .unwrap()
        .create_pool(f.as_fd(), w * h * 4, &qh, ());
    let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
    surface.attach(Some(&buf), 0, 0);
    surface.damage_buffer(0, 0, w, h);
    surface.commit();
    q.roundtrip(&mut c).unwrap();

    eprintln!("tb11: toplevel client window created and mapped");
    conn
}

// --- Test infrastructure ---

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn native_top_bar_bin() -> PathBuf {
    let st = Command::new(env!("CARGO"))
        .args([
            "build", "-j", "8", "--quiet",
            "-p", "sankasi-top-bar-native",
            "--bin", "sankasi-top-bar",
        ])
        .current_dir(repo())
        .status()
        .expect("cargo build sankasi-top-bar-native");
    assert!(st.success(), "cargo build sankasi-top-bar-native");
    let target_dir = std::env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| repo().join("target"));
    target_dir.join("debug").join("sankasi-top-bar")
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn bar_survives_real_toplevel_creation_for_2_seconds() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let tag = format!("tb11-surv-{}", std::process::id());
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(&tag);
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = tmp.join("rt");
    std::fs::create_dir_all(&rt).unwrap();

    let sock_name = format!("wayland-{}", tag);
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    std::env::set_var("SANKASI_WAYLAND_SOCKET", &sock_name);

    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    let sock_path = sock.socket_path().to_path_buf();
    assert!(sock_path.exists(), "compositor socket must exist after bind");
    sock.shell_filter_off_for_tests();
    let display = sock_path.file_name().unwrap().to_string_lossy().to_string();

    // Phase 1: spawn the real bar binary.
    let bin = native_top_bar_bin();
    let mut bar_cmd = Command::new(&bin);
    bar_cmd
        .env("XDG_RUNTIME_DIR", &rt)
        .env("WAYLAND_DISPLAY", &display)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut bar_child = bar_cmd.spawn().expect("spawn sankasi-top-bar");

    let stderr_reader = bar_child.stderr.take().map(|stderr| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let mut reader = std::io::BufReader::new(stderr);
            let _ = reader.read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).to_string()
        })
    });

    let mut _kill = Kill(bar_child);

    // Pump until bar receives configure (up to 5s).
    let t0 = Instant::now();
    let configure_deadline = Duration::from_secs(5);
    while t0.elapsed() < configure_deadline {
        sock.poll_clients(&mut state).unwrap();
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );
        std::thread::sleep(Duration::from_millis(2));

        if let Ok(Some(status)) = _kill.0.try_wait() {
            let log = stderr_reader.and_then(|h| h.join().ok()).unwrap_or_default();
            panic!("bar exited with {:?} before configure.\nstderr:\n{}", status, log);
        }
    }

    // Phase 2: spawn a REAL xdg_toplevel client that maps a window.
    // This triggers the compositor's foreign-toplevel-manager to send
    // EVT_TOPLEVEL to the bar. Without event_created_child! inside the
    // impl Dispatch block, the bar panics here.
    let _toplevel_conn = spawn_toplevel_client(&sock_path);

    // Pump aggressively to deliver EVT_TOPLEVEL to the bar.
    for _ in 0..50 {
        sock.poll_clients(&mut state).unwrap();
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );
        std::thread::sleep(Duration::from_millis(2));
    }

    // Phase 3: assert the bar survives 2 seconds after toplevel creation.
    let survival_deadline = Duration::from_secs(2);
    let t1 = Instant::now();
    while t1.elapsed() < survival_deadline {
        sock.poll_clients(&mut state).unwrap();
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );
        std::thread::sleep(Duration::from_millis(2));

        if let Ok(Some(status)) = _kill.0.try_wait() {
            let log = stderr_reader.and_then(|h| h.join().ok()).unwrap_or_default();
            panic!(
                "bar CRASHED {:.1}s after toplevel creation (expected 2s survival).\n\
                 Exit: {:?}\n\
                 If error mentions 'event_created_child' or \
                 'zwlr_foreign_toplevel_manager_v1', the macro is missing \
                 or placed outside the impl Dispatch block.\n\
                 stderr:\n{}",
                t1.elapsed().as_secs_f64(), status, log
            );
        }
    }

    eprintln!(
        "bar survived {:.1}s after real toplevel creation — event_created_child fix verified",
        t1.elapsed().as_secs_f64()
    );

    drop(_kill);
    let final_stderr = stderr_reader.and_then(|h| h.join().ok()).unwrap_or_default();
    if !final_stderr.is_empty() {
        eprintln!("bar stderr tail:\n{}",
            final_stderr.lines().rev().take(5).collect::<Vec<_>>().join("\n"));
    }
}
//! CG11: only the desktop's own surfaces get the privileged protocol. A client that connects to the compositor's
//! socket, as an app does, sees layer shell only until the first client comes through the shell broker
//! (shell_clients.rs; the fallback for a desktop whose compositor-panels predates it); from then on only broker clients
//! see it. No client sees a protocol that reads the screen: the compositor offers none.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, QueueHandle};

#[derive(Default)]
struct Globals(Vec<String>);

impl Dispatch<wl_registry::WlRegistry, ()> for Globals {
    fn event(
        s: &mut Self,
        _: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { interface, .. } = e {
            s.0.push(interface);
        }
    }
}

/// The globals a client on `stream` is offered, while the compositor runs on this thread.
fn globals(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    stream: UnixStream,
) -> Vec<String> {
    let (tx, rx) = mpsc::channel();
    let t = std::thread::spawn(move || {
        let conn = Connection::from_socket(stream).unwrap();
        let mut q = conn.new_event_queue();
        conn.display().get_registry(&q.handle(), ());
        let mut g = Globals::default();
        q.roundtrip(&mut g).unwrap();
        tx.send(g.0).unwrap();
    });
    let t0 = Instant::now();
    loop {
        sock.poll_clients(state).unwrap();
        if let Ok(g) = rx.try_recv() {
            t.join().unwrap();
            return g;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "the client got no registry"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Both tests set XDG_RUNTIME_DIR, which the socket reads when it binds.
static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn layer_shell_is_for_the_desktops_surfaces_only_and_nothing_reads_the_screen() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("sankasi-cg11-{}", std::process::id()));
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
    let path = sock.socket_path().to_path_buf();
    let app = || UnixStream::connect(&path).unwrap();

    // DP3 regression (13 Nov): the filter is on from the start, so an ordinary client never sees layer shell,
    // even before a broker connects. The old fallback (filter off until first trusted client) let any client
    // bind zwlr_layer_shell_v1 if DP3 ran before the shell broker arrived.
    let before = globals(&mut sock, &mut state, app());
    assert!(
        !before.iter().any(|g| g == "zwlr_layer_shell_v1"),
        "DP3: an ordinary client must not see layer shell even before a broker connects: {before:?}"
    );

    // the shell broker hands compositor-panels one end of a pair; the compositor inserts the other as trusted
    let (ours, theirs) = UnixStream::pair().unwrap();
    sock.insert_trusted(ours).unwrap();
    let shell = globals(&mut sock, &mut state, theirs);
    assert!(
        shell.iter().any(|g| g == "zwlr_layer_shell_v1"),
        "{shell:?}"
    );

    let after = globals(&mut sock, &mut state, app());
    assert!(
        !after.iter().any(|g| g == "zwlr_layer_shell_v1"),
        "an app may not put a surface above the windows or take the keyboard: {after:?}"
    );
    assert!(
        after.iter().any(|g| g == "xdg_wm_base"),
        "it still gets windows"
    );
    for g in after.iter().chain(&shell) {
        for capture in ["screencopy", "image_copy", "export_dmabuf", "image_capture"] {
            assert!(!g.contains(capture), "{g}: no client may read the screen");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn in_a_session_a_shell_component_holds_a_capability_from_the_start() {
    // DG14: being one of the desktop's surfaces is a broker connection the session hands out, not a layer-shell role
    // an app asks for: with the session's broker the very first plain client gets windows only
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("sankasi-dg14-{}", std::process::id()));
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
    let path = sock.socket_path().to_path_buf();
    // as main does when sankasi-session handed it a broker (shell_clients::ShellBroker::is_the_sessions)
    sock.shell_filter_from_start();

    let first = globals(&mut sock, &mut state, UnixStream::connect(&path).unwrap());
    assert!(
        !first.iter().any(|g| g == "zwlr_layer_shell_v1"),
        "an app that connects before the desktop's surfaces gets no shell role: {first:?}"
    );
    assert!(first.iter().any(|g| g == "xdg_wm_base"), "it gets windows");

    let (ours, theirs) = UnixStream::pair().unwrap();
    sock.insert_trusted(ours).unwrap();
    let shell = globals(&mut sock, &mut state, theirs);
    assert!(
        shell.iter().any(|g| g == "zwlr_layer_shell_v1"),
        "a broker client is one of the desktop's surfaces: {shell:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The PC check script (tools/check_cg11_pc.sh) ships with the tree and is executable;
/// the client filter and Mesh socket review it validates are what the real compositor enforces.
#[test]
fn cg11_pc_check_script_ships_and_is_executable() {
    // CARGO_MANIFEST_DIR = .../compositor; go up 1 to reach the repo root.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    let script = root.join("tools").join("check_cg11_pc.sh");
    assert!(script.is_file(), "check_cg11_pc.sh must ship with the tree");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&script).unwrap().permissions().mode();
        assert_ne!(mode & 0o111, 0, "check_cg11_pc.sh must be executable");
    }
}

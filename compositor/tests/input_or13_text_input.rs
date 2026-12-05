//! OR13: the compositor offers text-input-v3 to every client (a text field says where its caret is, the focused client alone
//! gets the composed text) and input-method-v2 only to the desktop's own (platform-trusted) clients: an input method sees every
//! key and every text field. A client the compositor did not vouch for never sees the input-method global.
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

/// The test sets XDG_RUNTIME_DIR, which the socket reads when it binds.
static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn text_input_is_offered_to_every_client_and_input_method_only_to_trusted_ones() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("sankasi-or13-{}", std::process::id()));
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
    let app = globals(&mut sock, &mut state, UnixStream::connect(&path).unwrap());
    assert!(
        app.iter().any(|g| g == "zwp_text_input_manager_v3"),
        "an app with a text field gets text-input-v3: {app:?}"
    );
    assert!(
        !app.iter().any(|g| g.contains("input_method")),
        "an app never sees the input method, which reads every key: {app:?}"
    );
    let (ours, theirs) = UnixStream::pair().unwrap();
    sock.insert_trusted(ours).unwrap();
    let shell = globals(&mut sock, &mut state, theirs);
    assert!(
        shell.iter().any(|g| g == "zwp_input_method_manager_v2"),
        "a platform-trusted client (the desktop's input method) gets input-method-v2: {shell:?}"
    );
    assert!(
        shell.iter().any(|g| g == "zwp_text_input_manager_v3"),
        "{shell:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

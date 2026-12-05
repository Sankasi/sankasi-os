//! Settings' actual client must remain responsive to absent or stalled managers.
#![cfg(feature = "wayland")]
#[path = "../../apps/settings/src/tenv.rs"]
mod tenv;
#[path = "../../apps/settings/src/wlr_outputs.rs"]
mod settings_client;
use std::{
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

#[test]
fn bl501_settings_client_bounds_a_server_that_never_dispatches() {
    let (_unresponsive, client) = UnixStream::pair().unwrap();
    let conn = wayland_client::Connection::from_socket(client).unwrap();
    let started = Instant::now();
    let result = settings_client::apply_positions_on_connection(conn, &Default::default());
    assert!(result.unwrap_err().contains("did not respond"));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "a wedged compositor must not freeze Settings"
    );
}

#[test]
fn bl501_settings_client_handles_a_real_manager_hidden_from_untrusted_apps() {
    use sankasi_compositor::{
        state::{CompositorState, OutputConfig},
        wayland_socket::WaylandSocket,
    };
    let directory = tempfile::tempdir().unwrap();
    let previous = std::env::var_os("XDG_RUNTIME_DIR");
    std::env::set_var("XDG_RUNTIME_DIR", directory.path());
    let output = OutputConfig::default();
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    if let Some(previous) = previous {
        std::env::set_var("XDG_RUNTIME_DIR", previous);
    } else {
        std::env::remove_var("XDG_RUNTIME_DIR");
    }
    let (ours, theirs) = UnixStream::pair().unwrap();
    socket
        .insert_client_as_for_tests(ours, false, true)
        .unwrap();
    let mut state = CompositorState::new(output);
    let (done, rx) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until && rx.try_recv().is_err() {
            socket.poll_clients(&mut state).unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
    });
    let conn = wayland_client::Connection::from_socket(theirs).unwrap();
    let started = Instant::now();
    let result = settings_client::apply_positions_on_connection(conn, &Default::default());
    assert_eq!(
        result.unwrap(),
        false,
        "untrusted clients cannot discover or configure outputs"
    );
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "an unsupported manager must complete discovery without freezing Settings"
    );
    done.send(()).unwrap();
    server.join().unwrap();
}

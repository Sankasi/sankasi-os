//! A compositor must never take over the Wayland socket of a live one, and must put its own socket back if something
//! replaces it (the owner PC, 13 Nov: a second process unlinked and re-bound `wayland-0` and died, so every external
//! client got "NoCompositor" / connection refused while the real compositor kept running). One test, so the env
//! variables it sets are not raced.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Duration;

fn out() -> OutputConfig {
    OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (640, 480),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    }
}

#[test]
fn second_compositor_cannot_clobber_a_live_socket_and_a_replaced_socket_is_bound_again() {
    let dir = std::env::temp_dir().join(format!("sankasi-sock-clobber-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    std::env::remove_var("SANKASI_WAYLAND_SOCKET");
    let mut state = CompositorState::new(out());

    // 1. The first compositor binds wayland-0; a second one in the same runtime dir is refused and leaves it alone.
    let mut first = WaylandSocket::bind_with_output(&out()).unwrap();
    let path = dir.join("wayland-0");
    assert_eq!(first.socket_path(), path);
    assert!(
        UnixStream::connect(&path).is_ok(),
        "the live socket accepts"
    );
    let second = WaylandSocket::bind_with_output(&out());
    assert!(
        second.is_err(),
        "a second compositor must not take over a live socket"
    );
    assert!(
        UnixStream::connect(&path).is_ok(),
        "the live socket still accepts after the refused bind"
    );

    // 2. A test rig or nested compositor with its own name binds beside it and does not touch wayland-0.
    std::env::set_var("SANKASI_WAYLAND_SOCKET", "wayland-test-1");
    let mut other = WaylandSocket::bind_with_output(&out()).unwrap();
    assert_eq!(other.socket_path(), dir.join("wayland-test-1"));
    assert!(UnixStream::connect(&path).is_ok());
    other.shutdown();
    assert!(!dir.join("wayland-test-1").exists());
    std::env::remove_var("SANKASI_WAYLAND_SOCKET");

    // 3. Something replaces the socket file with a dead one (what a killed second compositor leaves): the first
    // notices within a second and binds the name again.
    std::fs::remove_file(&path).unwrap();
    drop(UnixListener::bind(&path).unwrap()); // file stays, nobody listens
    assert!(
        UnixStream::connect(&path).is_err(),
        "the replaced socket is dead"
    );
    std::thread::sleep(Duration::from_millis(1100));
    first.poll_clients(&mut state).unwrap();
    assert!(
        UnixStream::connect(&path).is_ok(),
        "the compositor bound its socket again"
    );

    // 4. Shutdown removes only a file the compositor owns.
    first.shutdown();
    assert!(!path.exists());
    drop(first);

    // 5. A stale file with no lock and no listener (a crash) does not stop a new compositor.
    drop(UnixListener::bind(&path).unwrap());
    let third = WaylandSocket::bind_with_output(&out()).unwrap();
    assert!(UnixStream::connect(&path).is_ok());
    drop(third);
    let _ = std::fs::remove_dir_all(&dir);
}

//! BL2479: the compositor publishes the latched modifiers for the top bar: `$XDG_RUNTIME_DIR/sankasi/sticky-keys` holds "Shift" while it
//! is latched and nothing otherwise (the bar polls it, like `capture-state`).
#![cfg(feature = "wayland")]
use sankasi_compositor::{state::{CompositorState, OutputConfig}, wayland_socket::WaylandSocket};

#[test]
fn bl2479_the_latched_modifiers_reach_the_file_the_bar_reads() {
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    let mut state = CompositorState::new(OutputConfig { name: "BL2479".into(), physical_size: (640, 360), scale: 1.0, ..Default::default() });
    let mut socket = WaylandSocket::bind_headless();
    let file = runtime.path().join("sankasi/sticky-keys");
    let read = || std::fs::read_to_string(&file).unwrap_or_else(|e| format!("<{e}>"));
    socket.poll_clients(&mut state).unwrap();
    assert_eq!(read(), "", "nothing latched");
    state.sticky_latched = "Shift".into();
    socket.poll_clients(&mut state).unwrap();
    assert_eq!(read(), "Shift", "latched: the bar can show it");
    state.sticky_latched = String::new();
    socket.poll_clients(&mut state).unwrap();
    assert_eq!(read(), "", "used: gone again");
    std::env::remove_var("XDG_RUNTIME_DIR");
}

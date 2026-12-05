//! Minimal test client for the needs_present auto-present fix.
//!
//! Creates a Window, enters wait_events(), and does NOT call present() manually.
//! The auto-present logic in wait_events/poll_events should commit a background
//! buffer after the first configure, which the compositor logs as w140.
//!
//! This is the e2e regression test for the blank-window bug: every
//! xdg_toplevel.configure must be followed by at least one attach/commit.
//!
//! Run against a headless compositor:
//! WAYLAND_DISPLAY=/tmp/sankasi-wayland-headless-<PID> \
//! cargo run --example auto_present_test

use sankasi_toolkit::window::{Window, WindowConfig};

fn main() {
    env_logger::init();
    log::info!("auto_present_test starting");

    let mut window = Window::new(WindowConfig {
        title: "Auto-Present Test".into(),
        width: 640,
        height: 480,
        app_id: "auto-present-test".into(),
    })
    .expect("failed to create Wayland window");

    log::info!("window created, entering event loop (no manual present)");

    // Enter the event loop. The auto-present logic in wait_events() should
    // commit a background buffer after the first configure arrives.
    // We exit after a few iterations since this is a test, not a real app.
    let mut iterations = 0;
    while !window.is_closed() && iterations < 20 {
        let _events = window.wait_events();
        iterations += 1;
        log::info!("iteration {iterations}, size={:?}", window.size());
    }

    log::info!("auto_present_test exiting after {iterations} iterations");
}
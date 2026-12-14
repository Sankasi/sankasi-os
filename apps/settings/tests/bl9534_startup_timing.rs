//! BL9534 (settings/startup-15s): Settings must show its first window in under
//! 500 ms. The main thread must not block on D-Bus or service calls during
//! startup; all initialization phases complete before the event loop begins.

/// BL9534: the first-frame path uses a 0 ms wait_events_or_fds timeout so the
/// compositor receives a buffer immediately instead of blocking up to 60 s.
#[test]
fn bl9534_first_frame_uses_zero_timeout() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("first_frame") && src.contains("wait_events_or_fds"),
        "BL9534: main.rs must track first_frame and pass it to wait_events_or_fds"
    );
    // The timeout expression must use 0 when first_frame is true. Find the
    // actual call site (not a comment) by searching for window.wait_events_or_fds.
    let call_marker = "window.wait_events_or_fds";
    let wait_idx = src.find(call_marker).expect("wait_events_or_fds call exists");
    let after = &src[wait_idx..];
    let line_end = after.find('\n').unwrap_or(after.len());
    let call_line = &after[..line_end];
    assert!(
        call_line.contains("first_frame") && call_line.contains("{ 0 }"),
        "BL9534: wait_events_or_fds must use 0 ms timeout when first_frame is true, got: {call_line}"
    );
}

/// BL9534: first_frame_drawn is set to true after the first iteration so
/// subsequent loops use the normal adaptive timeout, not 0 ms forever.
#[test]
fn bl9534_first_frame_flag_cleared_after_first_iteration() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("first_frame_drawn") && src.contains("std::mem::replace"),
        "BL9534: first_frame_drawn must be toggled via mem::replace so only the first iteration uses 0 ms"
    );
}

/// BL9534: no blocking D-Bus or service calls exist between "sankasi-settings
/// starting" and the event loop. All poll functions use try_recv or are gated
/// by visibility flags that are false on the first iteration.
#[test]
fn bl9534_no_blocking_calls_before_event_loop() {
    let src = include_str!("../src/main.rs");
    // Find the region between the starting log and the while loop.
    let start_marker = "sankasi-settings starting";
    let loop_marker = "while !window.is_closed()";
    let start_idx = src.find(start_marker).expect("starting log exists");
    let loop_idx = src.find(loop_marker).expect("event loop exists");
    assert!(
        loop_idx > start_idx,
        "BL9534: event loop must come after the starting log"
    );
    let init_region = &src[start_idx..loop_idx];
    // These blocking patterns must NOT appear in the initialization region.
    let blocking_patterns = [
        "block_on",
        ".recv()",
        ".recv_timeout(",
        "std::thread::sleep",
        "Command::new",
        ".output()",
        ".wait()",
    ];
    for pat in &blocking_patterns {
        assert!(
            !init_region.contains(pat),
            "BL9534: initialization must not contain blocking call '{pat}' before the event loop"
        );
    }
}

/// BL9534: network::poll, bluetooth::poll, and os_update::poll are all called
/// in the event loop (not during initialization), and network::poll only calls
/// ensure() when visible is true — which is false on the first iteration since
/// the default panel is not Network.
#[test]
fn bl9534_network_poll_gated_by_visibility() {
    let src = include_str!("../src/network/live.rs");
    let poll_fn = src.find("pub fn poll(visible: bool)").expect("network poll exists");
    let after = &src[poll_fn..];
    let fn_end = after.find("\n}").unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    assert!(
        fn_body.contains("if visible") && fn_body.contains("ensure()"),
        "BL9534: network::poll must gate ensure() behind the visible flag"
    );
}

/// BL9534: the pc5-usercheck.sh script enforces the < 1500 ms threshold for
/// Settings open time on real hardware.
#[test]
fn bl9534_usercheck_enforces_1500ms_threshold() {
    let script = std::fs::read_to_string(
        std::env::var("HOME").unwrap_or_else(|_| "/home/robin".into()) + "/bin/pc5-usercheck.sh",
    )
    .unwrap_or_default();
    assert!(
        script.contains("-gt 1500") && script.contains("Settings took"),
        "BL9534: pc5-usercheck.sh must enforce 1500 ms threshold for Settings open time"
    );
}
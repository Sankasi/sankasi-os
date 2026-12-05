//! BL662: XWayland primary-selection sync — middle-click paste works
//! bidirectionally between xterm (X11) and native Wayland apps.
//!
//! The compositor's `ClipboardBridge` caches primary selection content and
//! tracks ownership so that when an X11 client sets PRIMARY (e.g. xterm
//! text selection / xclip), a Wayland client can read it via
//! zwp_primary_selection, and vice versa (wl-copy → xterm middle-click).
//!
//! This headless test exercises the bridge directly:
//! 1. Simulates an X11 client setting primary selection content.
//! 2. Asserts the bridge caches it and reports X11 ownership.
//! 3. Simulates a Wayland client reading the cached primary content.
//! 4. Simulates a Wayland client setting new primary content.
//! 5. Asserts the bridge updates to Wayland ownership.
//! 6. Simulates an X11 client reading the cached primary content.
//! 7. Asserts content parity in both directions.

use sankasi_compositor::xwayland::{ClipboardBridge, SelectionOwner};

/// BL662: X11 → Wayland primary selection sync.
/// An X11 client (xterm/xclip) sets PRIMARY; a Wayland client reads it.
#[test]
fn bl662_primary_x11_to_wayland_parity() {
    let mut bridge = ClipboardBridge::new();

    // Step 1: X11 client sets primary selection (simulating xclip -selection primary).
    let x11_text = b"hello from xterm";
    bridge.sync_primary_x11_to_wl(x11_text.to_vec());

    // Step 2: Bridge caches content and reports X11 ownership.
    assert_eq!(bridge.primary_owner(), SelectionOwner::X11);
    let cached = bridge.primary_content().expect("primary content should be cached after X11 set");
    assert_eq!(cached, x11_text, "cached primary must match what X11 set");

    // Step 3: Wayland client reads the cached content (simulating middle-click paste).
    // In production this goes through zwp_primary_selection_source.send; here we
    // verify the bridge serves the same bytes that xclip wrote.
    let wayland_read = bridge.primary_content().unwrap();
    assert_eq!(wayland_read, x11_text, "Wayland must read exactly what X11 set");
}

/// BL662: Wayland → X11 primary selection sync.
/// A Wayland client (wl-copy --primary) sets PRIMARY; an X11 client reads it.
#[test]
fn bl662_primary_wayland_to_x11_parity() {
    let mut bridge = ClipboardBridge::new();

    // Step 4: Wayland client sets primary selection (simulating wl-copy --primary).
    let wl_text = b"hello from wayland";
    bridge.sync_primary_wl_to_x11(wl_text.to_vec());

    // Step 5: Bridge updates to Wayland ownership.
    assert_eq!(bridge.primary_owner(), SelectionOwner::Wayland);
    let cached = bridge.primary_content().expect("primary content should be cached after WL set");
    assert_eq!(cached, wl_text, "cached primary must match what Wayland set");

    // Step 6: X11 client reads the cached content (simulating xterm middle-click).
    let x11_read = bridge.primary_content().unwrap();
    assert_eq!(x11_read, wl_text, "X11 must read exactly what Wayland set");
}

/// BL662: bidirectional round-trip — X11 sets, Wayland reads, Wayland overwrites, X11 reads back.
/// Verifies that ownership transitions correctly and content is never stale.
#[test]
fn bl662_primary_bidirectional_round_trip() {
    let mut bridge = ClipboardBridge::new();

    // X11 sets initial content.
    let first = b"first selection";
    bridge.sync_primary_x11_to_wl(first.to_vec());
    assert_eq!(bridge.primary_owner(), SelectionOwner::X11);
    assert_eq!(bridge.primary_content().unwrap(), first);

    // Wayland reads it.
    assert_eq!(bridge.primary_content().unwrap(), first);

    // Wayland overwrites with new content.
    let second = b"second selection";
    bridge.sync_primary_wl_to_x11(second.to_vec());
    assert_eq!(bridge.primary_owner(), SelectionOwner::Wayland);
    assert_eq!(bridge.primary_content().unwrap(), second);

    // X11 reads the updated content — must NOT see the old value.
    assert_eq!(bridge.primary_content().unwrap(), second,
        "X11 must see the latest primary content after Wayland overwrite");

    // X11 overwrites again.
    let third = b"third selection";
    bridge.sync_primary_x11_to_wl(third.to_vec());
    assert_eq!(bridge.primary_owner(), SelectionOwner::X11);
    assert_eq!(bridge.primary_content().unwrap(), third);

    // Wayland reads the latest.
    assert_eq!(bridge.primary_content().unwrap(), third,
        "Wayland must see the latest primary content after X11 overwrite");
}

/// BL662: clearing the bridge resets both content and ownership.
#[test]
fn bl662_primary_clear_resets_state() {
    let mut bridge = ClipboardBridge::new();

    bridge.sync_primary_x11_to_wl(b"data".to_vec());
    assert!(bridge.primary_content().is_some());
    assert_eq!(bridge.primary_owner(), SelectionOwner::X11);

    bridge.clear();
    assert!(bridge.primary_content().is_none(), "clear must remove cached primary content");
    assert_eq!(bridge.primary_owner(), SelectionOwner::None, "clear must reset primary owner");
}

/// BL662: clipboard and primary selection are independent channels.
/// Setting one must not affect the other.
#[test]
fn bl662_clipboard_and_primary_independent() {
    let mut bridge = ClipboardBridge::new();

    // Set clipboard via Wayland.
    bridge.sync_clipboard_wl_to_x11(b"clipboard data".to_vec());
    // Set primary via X11.
    bridge.sync_primary_x11_to_wl(b"primary data".to_vec());

    assert_eq!(bridge.clipboard_owner(), SelectionOwner::Wayland);
    assert_eq!(bridge.primary_owner(), SelectionOwner::X11);
    assert_eq!(bridge.clipboard_content().unwrap(), b"clipboard data");
    assert_eq!(bridge.primary_content().unwrap(), b"primary data");

    // Overwrite primary — clipboard must remain unchanged.
    bridge.sync_primary_wl_to_x11(b"new primary".to_vec());
    assert_eq!(bridge.clipboard_content().unwrap(), b"clipboard data",
        "overwriting primary must not touch clipboard");
    assert_eq!(bridge.primary_content().unwrap(), b"new primary");
}
//! BL2746: Always-on-top persists across session save/restore and is toggled by Alt+F5.
//!
//! Tests:
//! 1. Alt+F5 toggles always-on-top on the focused window (complementing the window menu).
//! 2. Session save captures always_on_top in Placement; restore reinstates it.
//! 3. Restored always-on-top window stays above a later-raised sibling.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_compositor::input::{InputSeat, KeyModifiers};
use sankasi_compositor::session_restore::{placement_of, WmSnapshot, WindowRecord};
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

const ALT: KeyModifiers = KeyModifiers {
    shift: false,
    ctrl: false,
    alt: true,
    super_key: false,
};
const NONE: KeyModifiers = KeyModifiers {
    shift: false,
    ctrl: false,
    alt: false,
    super_key: false,
};
// Evdev 63 = KEY_F5
const F5: u32 = 63;

fn desk() -> (CompositorState, InputSeat) {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL2746".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        ..Default::default()
    });
    s.display_modes.reduced_motion = true;
    windows::add_window(
        &mut s,
        WindowId(1),
        "Terminal".into(),
        Rect {
            x: 100,
            y: 100,
            width: 600,
            height: 400,
        },
        "com.test.terminal".into(),
    );
    windows::add_window(
        &mut s,
        WindowId(2),
        "Browser".into(),
        Rect {
            x: 200,
            y: 200,
            width: 800,
            height: 600,
        },
        "com.test.browser".into(),
    );
    s.motion.active.clear();
    windows::activate(&mut s, WindowId(1));
    let seat = InputSeat::new_test(1920, 1080);
    (s, seat)
}

/// BL2746: Alt+F5 toggles always-on-top on the focused window.
#[test]
fn bl2746_alt_f5_toggles_always_on_top() {
    let (mut s, seat) = desk();

    // Initially not always-on-top.
    assert!(
        !s.always_on_top.contains(&WindowId(1)),
        "BL2746: Window 1 must not be always-on-top initially"
    );

    // Press Alt+F5 to enable.
    seat.simulate_key_with_modifiers(F5, ALT, &mut s);
    assert!(
        s.always_on_top.contains(&WindowId(1)),
        "BL2746: Alt+F5 must enable always-on-top"
    );
    assert!(
        s.windows[&WindowId(1)].always_on_top,
        "BL2746: per-window flag must match global set"
    );

    // Press Alt+F5 again to disable.
    seat.simulate_key_with_modifiers(F5, ALT, &mut s);
    assert!(
        !s.always_on_top.contains(&WindowId(1)),
        "BL2746: second Alt+F5 must disable always-on-top"
    );
    assert!(
        !s.windows[&WindowId(1)].always_on_top,
        "BL2746: per-window flag must clear on toggle off"
    );
}

/// BL2746: placement_of captures always_on_top for session persistence.
#[test]
fn bl2746_placement_captures_always_on_top() {
    let (mut s, seat) = desk();

    // Enable always-on-top via Alt+F5.
    seat.simulate_key_with_modifiers(F5, ALT, &mut s);

    let p = placement_of(&s, WindowId(1)).expect("BL2746: placement must exist");
    assert!(
        p.always_on_top,
        "BL2746: placement must capture always_on_top=true"
    );

    // Disable and verify placement reflects that too.
    seat.simulate_key_with_modifiers(F5, ALT, &mut s);
    let p2 = placement_of(&s, WindowId(1)).expect("BL2746: placement must exist after toggle");
    assert!(
        !p2.always_on_top,
        "BL2746: placement must capture always_on_top=false after toggle off"
    );
}

/// BL2746: session save/restore round-trips always_on_top and the restored
/// window stays above a later-raised sibling.
#[test]
fn bl2746_session_restore_preserves_always_on_top_stacking() {
    let (mut s, seat) = desk();

    // Enable always-on-top on Window 1.
    seat.simulate_key_with_modifiers(F5, ALT, &mut s);
    assert!(
        s.always_on_top.contains(&WindowId(1)),
        "BL2746: pre-save always-on-top must be set"
    );

    // Build a snapshot with both windows.
    let snap = WmSnapshot {
        version: 1,
        active_workspace: 0,
        windows: vec![
            WindowRecord {
                identifier: "win1".into(),
                app_id: "com.test.terminal".into(),
                placement: placement_of(&s, WindowId(1)).unwrap(),
            },
            WindowRecord {
                identifier: "win2".into(),
                app_id: "com.test.browser".into(),
                placement: placement_of(&s, WindowId(2)).unwrap(),
            },
        ],
    };

    // Simulate a fresh compositor state (as if after reboot).
    let mut s2 = CompositorState::new(OutputConfig {
        name: "BL2746-restore".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        ..Default::default()
    });
    s2.display_modes.reduced_motion = true;

    // Re-add windows and apply placements from the snapshot.
    for rec in &snap.windows {
        let id = if rec.identifier == "win1" {
            WindowId(1)
        } else {
            WindowId(2)
        };
        windows::add_window(
            &mut s2,
            id,
            rec.app_id.clone(),
            Rect {
                x: rec.placement.x,
                y: rec.placement.y,
                width: rec.placement.width,
                height: rec.placement.height,
            },
            rec.app_id.clone(),
        );
        // Apply the saved placement including always_on_top.
        sankasi_compositor::session_restore::apply_placement_for_test(&mut s2, id, &rec.placement);
    }

    // Verify always-on-top was restored.
    assert!(
        s2.always_on_top.contains(&WindowId(1)),
        "BL2746: always-on-top must survive session restore"
    );
    assert!(
        s2.windows[&WindowId(1)].always_on_top,
        "BL2746: per-window flag must survive session restore"
    );

    // Window 1 (always-on-top) must be at the top of stacking order.
    assert_eq!(
        *windows::stacking_order(&s2).last().unwrap(),
        WindowId(1),
        "BL2746: restored always-on-top window must be above all others"
    );

    // Focus (raise) Window 2 — the always-on-top Window 1 must stay above.
    windows::activate(&mut s2, WindowId(2));
    assert_eq!(
        *windows::stacking_order(&s2).last().unwrap(),
        WindowId(1),
        "BL2746: restored always-on-top stays above a later-raised sibling"
    );
}
//! BL3445: copy/move progress dialog — 6 px bar with 3 px radius, ETA recalculated every 500 ms,
//! pause toggle within instant token (80 ms).

use crate::dialogs::CopyProgress;
use std::time::{Duration, Instant};

/// BL3445: CopyProgress fraction returns correct value for partial transfer.
#[test]
fn bl3445_fraction_computed_from_bytes() {
    let mut p = CopyProgress::new(10, 1000);
    p.update(500, 5, "file.txt");
    assert!((p.fraction() - 0.5).abs() < 1e-9, "BL3445: 500/1000 = 0.5");
}

/// BL3445: eta_secs returns None when speed is zero (paused or just started).
#[test]
fn bl3445_eta_none_when_speed_zero() {
    let p = CopyProgress::new(10, 1000);
    assert!(p.eta_secs().is_none(), "BL3445: no ETA when speed_bps is 0");
}

/// BL3445: eta_secs returns Some when speed is positive and transfer incomplete.
#[test]
fn bl3445_eta_some_when_transferring() {
    let mut p = CopyProgress::new(10, 1000);
    p.update(500, 5, "file.txt");
    p.speed_bps = 100.0; // 100 bytes/sec
    let eta = p.eta_secs().expect("BL3445: ETA must be Some during transfer");
    assert_eq!(eta, 5, "BL3445: 500 remaining / 100 bps = 5 seconds");
}

/// BL3445: pause toggles the paused flag.
#[test]
fn bl3445_pause_toggle() {
    let mut p = CopyProgress::new(1, 100);
    assert!(!p.paused, "BL3445: starts unpaused");
    assert!(p.toggle_pause(), "BL3445: toggle returns true when now paused");
    assert!(p.paused);
    assert!(!p.toggle_pause(), "BL3445: toggle returns false when now resumed");
    assert!(!p.paused);
}

/// BL3445: progress bar height constant is 6 px per design decision.
#[test]
fn bl3445_progress_bar_height_is_6px() {
    let src = include_str!("view.rs");
    assert!(
        src.contains("let bar_h = 6u32;"),
        "BL3445: progress bar height must be 6 px"
    );
}

/// BL3445: progress bar uses fill_rounded_rect with radius 3.
#[test]
fn bl3445_progress_bar_has_corner_radius_3() {
    let src = include_str!("view.rs");
    assert!(
        src.contains("fill_rounded_rect(bar_x, bar_y, bar_w, bar_h, 3,"),
        "BL3445: progress bar must use corner radius 3"
    );
}

/// BL3445: ETA recalculation gate is 500 ms in the transfer worker.
#[test]
fn bl3445_eta_recalc_interval_is_500ms() {
    let src = include_str!("transfer.rs");
    assert!(
        src.contains("Duration::from_millis(500)"),
        "BL3445: ETA must be recalculated every 500 ms"
    );
}

/// BL3445: progress update interval is 33 ms (≥30 Hz).
#[test]
fn bl3445_progress_update_at_least_30hz() {
    let src = include_str!("transfer.rs");
    assert!(
        src.contains("Duration::from_millis(33)"),
        "BL3445: progress must update at ≥30 Hz (33 ms)"
    );
}
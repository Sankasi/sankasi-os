//! BL523: Output power management — DPMS off after idle timeout, wake on input.
//!
//! Headless test asserting wlr-output-management power state transitions:
//! 1. IdlePolicyManager starts with DpmsState::On
//! 2. After idle_timeout + dpms_after_idle elapses without activity, tick() emits
//!    DpmsChange(DpmsState::Off)
//! 3. report_activity() after DPMS off emits DpmsChange(DpmsState::On) (wake)
//!
//! This exercises the full idle→DPMS→wake cycle that Settings > Power configures
//! via desktop.json dpms_timeout_secs.

use sankasi_compositor::session::idle_policy::{
    DpmsState, IdleEvent, IdlePolicyConfig, IdlePolicyManager, PowerPolicy,
};
use std::time::Duration;

/// Build a policy with short timeouts so the test runs in milliseconds.
fn short_policy(idle_ms: u64, dpms_ms: u64) -> IdlePolicyConfig {
    IdlePolicyConfig {
        ac: PowerPolicy {
            idle_timeout: Duration::from_millis(idle_ms),
            lock_after_idle: Duration::from_secs(3600), // effectively never
            dpms_after_idle: Duration::from_millis(dpms_ms),
            lid_close_action: Default::default(),
        },
        battery: PowerPolicy {
            idle_timeout: Duration::from_millis(idle_ms),
            lock_after_idle: Duration::from_secs(3600),
            dpms_after_idle: Duration::from_millis(dpms_ms),
            lid_close_action: Default::default(),
        },
        auto_lock_enabled: false,
        lock_on_suspend: false,
    }
}

#[test]
fn bl523_dpms_starts_on() {
    let mgr = IdlePolicyManager::with_config(short_policy(50, 50));
    assert_eq!(mgr.dpms_state(), DpmsState::On, "DPMS must start On");
}

#[test]
fn bl523_dpms_off_after_idle_plus_dpms_delay() {
    let mut mgr = IdlePolicyManager::with_config(short_policy(50, 50));

    // Wait for idle_timeout + dpms_after_idle to elapse.
    std::thread::sleep(Duration::from_millis(120));
    mgr.tick();

    let events = mgr.drain_events();
    let dpms_off = events
        .iter()
        .any(|e| matches!(e, IdleEvent::DpmsChange(DpmsState::Off)));
    assert!(
        dpms_off,
        "tick() must emit DpmsChange(Off) after idle+dpms delay; events={events:?}"
    );
    assert_eq!(mgr.dpms_state(), DpmsState::Off, "state must be Off after tick");
}

#[test]
fn bl523_activity_wakes_from_dpms_off() {
    let mut mgr = IdlePolicyManager::with_config(short_policy(50, 50));

    // Drive DPMS off.
    std::thread::sleep(Duration::from_millis(120));
    mgr.tick();
    let _ = mgr.drain_events(); // consume the Off event
    assert_eq!(mgr.dpms_state(), DpmsState::Off);

    // Simulate user input waking the display.
    mgr.report_activity();

    let events = mgr.drain_events();
    let dpms_on = events
        .iter()
        .any(|e| matches!(e, IdleEvent::DpmsChange(DpmsState::On)));
    assert!(
        dpms_on,
        "report_activity() must emit DpmsChange(On) to wake from DPMS; events={events:?}"
    );
    assert_eq!(
        mgr.dpms_state(),
        DpmsState::On,
        "state must be On after wake"
    );
}

#[test]
fn bl523_no_dpms_off_before_timeout() {
    let mut mgr = IdlePolicyManager::with_config(short_policy(500, 500));

    // Tick before any timeout elapses — no DPMS change expected.
    mgr.tick();
    let events = mgr.drain_events();
    let dpms_change = events
        .iter()
        .any(|e| matches!(e, IdleEvent::DpmsChange(_)));
    assert!(
        !dpms_change,
        "no DpmsChange before timeout; events={events:?}"
    );
    assert_eq!(mgr.dpms_state(), DpmsState::On);
}
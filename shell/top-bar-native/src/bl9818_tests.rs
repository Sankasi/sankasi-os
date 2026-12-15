//! BL9818 (design-gap/clock-panel-missing): the notification centre's shipped open
//! path must run on the popover kind's own clock. BL3029 gave the panel the slow
//! 360 ms open token, but `popup_frame()` retargeted on the generic 140 ms plan,
//! so the panel's endpoint bookkeeping (`endpoint_painted`) settled on the wrong
//! duration and an open could be reported settled before its settled frame was
//! painted (evidence 43-motion-popover-open-settled.png: a selected clock with
//! no panel).

use crate::motion::{popover_duration_kind, popover_frame_from, popover_frame_from_kind, popover_frame_kind, PopoverFrame};

const SLOW: bool = true; // BL3029: Notifications (and ControlCentre) use the slow token

/// BL9818: the kind-aware open retarget takes the panel's full 360 ms — not the
/// shell's generic 140 ms. At 140 ms a half-open panel must still be animating.
#[test]
fn bl9818_notification_panel_open_retargets_on_the_slow_token() {
    assert_eq!(popover_duration_kind(SLOW, true, false), 360.0);
    let from = PopoverFrame { opacity: 0.0, dy_px: -4.0, done: false };
    let mid = popover_frame_from_kind(SLOW, from, true, 140.0, false);
    assert!(!mid.done, "BL9818: at the generic 140 ms mark the slow panel must still be animating");
    assert!(mid.opacity > 0.0 && mid.opacity < 1.0);
    let end = popover_frame_from_kind(SLOW, from, true, 360.0, false);
    assert_eq!((end.opacity, end.dy_px, end.done), (1.0, 0.0, true), "BL9818: settled exactly at the 360 ms token");
}

/// BL9818: a half-open panel interrupted by a close (mouse or keyboard, per the
/// BL9818 manual script) retargets from its displayed frame and closes fully
/// within the 80 ms exit token.
#[test]
fn bl9818_interrupted_panel_closes_from_its_displayed_frame() {
    let from = PopoverFrame { opacity: 0.0, dy_px: -4.0, done: false };
    let half_open = popover_frame_from_kind(SLOW, from, true, 180.0, false);
    assert!(!half_open.done && half_open.opacity > 0.0 && half_open.opacity < 1.0, "mid-way through the slow open, easing has the panel partway in: {}", half_open.opacity);
    let closed = popover_frame_from_kind(SLOW, half_open, false, 80.0, false);
    assert_eq!((closed.opacity, closed.done), (0.0, true), "BL9818: the 80 ms close ends at the closed rest frame");
    // and the generic path is unchanged for ordinary popovers (140 ms open)
    assert_eq!(popover_duration_kind(false, true, false), 140.0);
    let end = popover_frame_from_kind(false, from, true, 140.0, false);
    assert!(end.done);
    // reduced motion: everything lands instantly
    let instant = popover_frame_from_kind(SLOW, from, true, 0.0, true);
    assert_eq!((instant.opacity, instant.done), (1.0, true));
    // the legacy two-arg retarget keeps the generic plan
    let generic = popover_frame_from(from, true, 140.0, false);
    assert_eq!(generic.opacity, popover_frame_kind(false, true, 140.0, false).opacity);
}

/// BL9818: the shipped open path in popup.rs must use the kind-aware retarget
/// gated on the slow-token kinds (Notifications / ControlCentre).
#[test]
fn bl9818_shipped_popup_frame_uses_kind_aware_open_retarget() {
    let src = include_str!("popup.rs");
    assert!(src.contains("popover_frame_from_kind(slow_open"), "BL9818: popup_frame must retarget the open motion with the popover kind's clock");
    assert!(src.contains("PopupKind::ControlCentre | PopupKind::Notifications"), "BL9818: the slow token covers exactly the two slow panels");
    // and motion.rs exposes the kind-aware retarget
    let motion = include_str!("motion.rs");
    assert!(motion.contains("pub fn popover_frame_from_kind"), "BL9818: motion must expose the kind-aware retarget");
}

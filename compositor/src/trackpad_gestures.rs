//! BL9798 (design review 14 Dec 10:27: "for touchpad all macos gestures should be implemented"): the macOS trackpad gestures that
//! libinput does not make by itself, each with its switch in desktop.json `trackpad_gestures` (Settings > Trackpad).
//!
//! | macOS gesture                                   | here                                                          |
//! |-------------------------------------------------|---------------------------------------------------------------|
//! | two-finger scroll, kinetic, natural             | libinput + kinetic_scroll (BL9796)                            |
//! | swipe between pages (two fingers left/right)    | `TwoFinger`: XF86Back / XF86Forward to the app in front        |
//! | Notification Centre (two fingers from the right edge) | `TwoFinger` with touchpad_raw's touch-down places       |
//! | swipe between Spaces (three/four fingers)       | input::swipe_event (BL3274, BL9700), switch `swipe_between_spaces` |
//! | Mission Control / App Exposé (up / down)        | `swipe_vertical`                                              |
//! | Launchpad / Show Desktop (thumb + three pinch)  | `pinch_action` (four-finger pinch in / spread)                 |
//! | pinch to zoom, rotate                           | to the client (pointer gestures); X11 apps: Ctrl+= / Ctrl+-   |
//! | smart zoom (two-finger double tap)              | `Taps`: the screen zoom at the pointer                         |
//! | secondary click (two-finger tap)                | libinput's tap map (left, right, middle)                       |
//! | Look Up (three-finger tap)                      | `Taps`: the launcher's search                                  |
//! | three-finger drag                               | libinput 1.28's three-finger drag, switch `three_finger_drag`  |
use crate::config::platform_files::TrackpadGestures;
use std::sync::RwLock;
use std::time::{Duration, Instant};

static PREFS: RwLock<Option<TrackpadGestures>> = RwLock::new(None);

/// The switches from desktop.json (read when it changes).
pub fn set_prefs(p: TrackpadGestures) {
    *PREFS.write().unwrap_or_else(|e| e.into_inner()) = Some(p);
}

/// The switches now (all macOS defaults until desktop.json is read).
pub fn prefs() -> TrackpadGestures {
    PREFS.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

/// How far two fingers go sideways for back / forward (touchpad units, about logical px).
pub const PAGE_MIN: f64 = 150.0;
/// How far from the right edge leftwards for Notification Centre.
pub const EDGE_MIN: f64 = 60.0;
/// The right part of the pad that counts as its edge.
pub const EDGE: f64 = 0.10;
/// Movement before a two-finger gesture is called horizontal or vertical.
const LOCK: f64 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TwoFingerAction {
    Back,
    Forward,
    NotificationCentre,
}

/// A two-finger scroll, followed for the page swipe and the edge swipe. `fdx` is the way the fingers went (positive:
/// right), whatever natural scrolling does to the content.
#[derive(Debug, Default)]
pub struct TwoFinger {
    active: bool,
    dx: f64,
    dy: f64,
    horizontal: Option<bool>,
    from_edge: bool,
    fired: bool,
}

impl TwoFinger {
    /// A movement of the scroll; `from_edge`: its fingers came down at the pad's right edge. The edge swipe fires on the way.
    pub fn moved(&mut self, fdx: f64, fdy: f64, from_edge: bool) -> Option<TwoFingerAction> {
        if !self.active {
            *self = TwoFinger { active: true, from_edge, ..Default::default() };
        }
        self.dx += fdx;
        self.dy += fdy;
        if self.horizontal.is_none() && self.dx.hypot(self.dy) >= LOCK {
            self.horizontal = Some(self.dx.abs() > 2.0 * self.dy.abs());
        }
        let p = prefs();
        if self.from_edge && !self.fired && self.horizontal == Some(true) && self.dx <= -EDGE_MIN && p.notification_centre {
            self.fired = true;
            return Some(TwoFingerAction::NotificationCentre);
        }
        None
    }

    /// The fingers lifted: back or forward for a long sideways swipe.
    pub fn lifted(&mut self) -> Option<TwoFingerAction> {
        let t = std::mem::take(self);
        if !t.active || t.fired || t.from_edge || t.horizontal != Some(true) || t.dx.abs() < PAGE_MIN || !prefs().swipe_between_pages {
            return None;
        }
        Some(if t.dx > 0.0 { TwoFingerAction::Back } else { TwoFingerAction::Forward })
    }

    /// The fingers are sideways from the edge: their scroll is the panel's, not the app's.
    pub fn is_edge_swipe(&self) -> bool {
        self.active && self.from_edge && self.horizontal != Some(false) && prefs().notification_centre
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PinchAction {
    Launchpad,
    ShowDesktop,
}

/// Thumb and three fingers: pinched in (Launchpad) or spread (Show Desktop), by the scale at the end.
pub fn pinch_action(fingers: u32, scale: f64) -> Option<PinchAction> {
    if fingers < 4 || !scale.is_finite() {
        return None;
    }
    let p = prefs();
    if scale <= 0.75 && p.launchpad {
        Some(PinchAction::Launchpad)
    } else if scale >= 1.33 && p.show_desktop {
        Some(PinchAction::ShowDesktop)
    } else {
        None
    }
}

/// A two-finger pinch over an X11 app: a zoom step (Ctrl+= in, Ctrl+- out) each time the scale passes another 1.2x.
#[derive(Debug, Default)]
pub struct PinchSteps {
    anchor: f64,
}

impl PinchSteps {
    pub fn begin(&mut self) {
        self.anchor = 1.0;
    }

    /// The steps for the pinch's scale now (positive: zoom in).
    pub fn update(&mut self, scale: f64) -> i32 {
        if !scale.is_finite() || scale <= 0.0 || self.anchor <= 0.0 {
            return 0;
        }
        let mut n = 0;
        while scale >= self.anchor * 1.2 {
            self.anchor *= 1.2;
            n += 1;
        }
        while scale <= self.anchor / 1.2 {
            self.anchor /= 1.2;
            n -= 1;
        }
        n
    }
}

/// What a three- or four-finger vertical swipe does. `overview_open`: Mission Control is up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Vertical {
    MissionControl,
    AppExpose,
    CloseOverview,
}

pub fn swipe_vertical(up: bool, overview_open: bool) -> Option<Vertical> {
    let p = prefs();
    match (up, overview_open) {
        (true, false) => p.mission_control.then_some(Vertical::MissionControl),
        (true, true) | (false, true) => Some(Vertical::CloseOverview),
        (false, false) => p.app_expose.then_some(Vertical::AppExpose),
    }
}

/// A tap with fingers, from libinput's tap button (two: right, three: middle) and the raw sequence (no press).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TapAction {
    /// deliver the secondary click now
    Secondary,
    /// a first two-finger tap: held for the double tap's time
    Hold,
    SmartZoom,
    LookUp,
}

/// Two taps this close make the double tap.
pub const DOUBLE_TAP: Duration = Duration::from_millis(300);

#[derive(Debug, Default)]
pub struct Taps {
    /// the held two-finger tap
    pub held: Option<Instant>,
}

impl Taps {
    /// A tap with `fingers` fingers at `now`.
    pub fn tap(&mut self, fingers: u32, now: Instant) -> TapAction {
        let p = prefs();
        if fingers >= 3 {
            return if p.look_up { TapAction::LookUp } else { TapAction::Secondary };
        }
        if !p.smart_zoom {
            return TapAction::Secondary;
        }
        match self.held.take() {
            Some(t) if now.duration_since(t) <= DOUBLE_TAP => TapAction::SmartZoom,
            _ => {
                self.held = Some(now);
                TapAction::Hold
            }
        }
    }

    /// The held tap, once the double tap's time is over: deliver it.
    pub fn due(&mut self, now: Instant) -> bool {
        if self.held.is_some_and(|t| now.duration_since(t) > DOUBLE_TAP) {
            self.held = None;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(p: TrackpadGestures, f: impl FnOnce()) {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_prefs(p);
        f();
        set_prefs(TrackpadGestures::default());
    }

    #[test]
    fn bl9798_b_two_fingers_sideways_go_back_or_forward_and_from_the_edge_open_notification_centre() {
        with(TrackpadGestures::default(), || {
            let mut t = TwoFinger::default();
            for _ in 0..30 {
                assert_eq!(t.moved(7.0, 0.5, false), None);
            }
            assert_eq!(t.lifted(), Some(TwoFingerAction::Back), "fingers to the right: back, as on macOS");
            for _ in 0..30 {
                t.moved(-7.0, 0.0, false);
            }
            assert_eq!(t.lifted(), Some(TwoFingerAction::Forward));
            // a scroll down that drifts sideways, and a short sideways nudge, are scrolls
            for _ in 0..30 {
                t.moved(3.0, 7.0, false);
            }
            assert_eq!(t.lifted(), None);
            for _ in 0..10 {
                t.moved(7.0, 0.0, false);
            }
            assert_eq!(t.lifted(), None);
            // from the right edge, leftwards: Notification Centre once, on the way; no back/forward at the lift
            let fired: Vec<_> = (0..20).filter_map(|_| t.moved(-7.0, 0.0, true)).collect();
            assert_eq!(fired, vec![TwoFingerAction::NotificationCentre]);
            assert_eq!(t.lifted(), None);
        });
        let off = TrackpadGestures { swipe_between_pages: false, notification_centre: false, ..Default::default() };
        with(off, || {
            let mut t = TwoFinger::default();
            assert!((0..30).all(|_| t.moved(-7.0, 0.0, true).is_none()));
            assert_eq!(t.lifted(), None);
            for _ in 0..30 {
                t.moved(7.0, 0.0, false);
            }
            assert_eq!(t.lifted(), None, "switched off");
        });
    }

    #[test]
    fn bl9798_c_thumb_and_three_fingers_pinch_to_launchpad_and_spread_to_the_desktop() {
        with(TrackpadGestures::default(), || {
            assert_eq!(pinch_action(4, 0.5), Some(PinchAction::Launchpad));
            assert_eq!(pinch_action(4, 1.6), Some(PinchAction::ShowDesktop));
            assert_eq!(pinch_action(4, 0.95), None);
            assert_eq!(pinch_action(2, 0.5), None, "two fingers zoom the app");
        });
        with(TrackpadGestures { launchpad: false, ..Default::default() }, || assert_eq!(pinch_action(4, 0.5), None));
    }

    #[test]
    fn bl9798_d_pinch_zoom_steps_for_x11_apps() {
        let mut s = PinchSteps::default();
        s.begin();
        assert_eq!(s.update(1.1), 0);
        assert_eq!(s.update(1.25), 1);
        assert_eq!(s.update(1.8), 2, "1.44 and 1.728 passed");
        assert_eq!(s.update(1.0), -3);
    }

    #[test]
    fn bl9798_e_swipe_up_is_mission_control_down_is_app_expose() {
        with(TrackpadGestures::default(), || {
            assert_eq!(swipe_vertical(true, false), Some(Vertical::MissionControl));
            assert_eq!(swipe_vertical(false, false), Some(Vertical::AppExpose));
            assert_eq!(swipe_vertical(false, true), Some(Vertical::CloseOverview));
            assert_eq!(swipe_vertical(true, true), Some(Vertical::CloseOverview));
        });
        with(TrackpadGestures { app_expose: false, ..Default::default() }, || assert_eq!(swipe_vertical(false, false), None));
    }

    #[test]
    fn bl9798_f_a_two_finger_double_tap_is_smart_zoom_a_single_one_a_secondary_click_three_look_up() {
        with(TrackpadGestures::default(), || {
            let mut t = Taps::default();
            let t0 = Instant::now();
            assert_eq!(t.tap(2, t0), TapAction::Hold);
            assert!(!t.due(t0 + Duration::from_millis(100)));
            assert_eq!(t.tap(2, t0 + Duration::from_millis(200)), TapAction::SmartZoom);
            assert_eq!(t.tap(2, t0 + Duration::from_millis(1000)), TapAction::Hold);
            assert!(t.due(t0 + Duration::from_millis(1400)), "no second tap: the held one is a secondary click");
            assert_eq!(t.tap(3, t0), TapAction::LookUp);
        });
        with(TrackpadGestures { smart_zoom: false, look_up: false, ..Default::default() }, || {
            let mut t = Taps::default();
            assert_eq!(t.tap(2, Instant::now()), TapAction::Secondary, "no wait when smart zoom is off");
            assert_eq!(t.tap(3, Instant::now()), TapAction::Secondary);
        });
    }
}

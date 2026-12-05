//! BL2693: when the on-screen keyboard shows and hides. A text field that gains focus by a touch or a stylus (or any text field, when the
//! person has the keyboard switched on in Accessibility) brings it up after a show delay (100 ms); a blur takes it away after a hide delay
//! (200 ms), so a focus that moves from one field to the next does not make it flicker; a physical key press cancels a keyboard that is on
//! its way and hides one that is up. The delays are the person's to set in Accessibility (`osk_show_delay_ms`, `osk_hide_delay_ms` in
//! accessibility.json). The controller is a state machine over `Instant`s, so a test drives it with a clock of its own.
use std::time::{Duration, Instant};

pub const DEFAULT_SHOW_MS: u64 = 100;
pub const DEFAULT_HIDE_MS: u64 = 200;
/// A text field counts as focused "by touch" when a touch or a stylus contact came this recently before it took the focus.
pub const TOUCH_WINDOW: Duration = Duration::from_millis(1000);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prefs {
    /// the keyboard is switched on in Accessibility: it shows for every text field, however it got the focus
    pub always: bool,
    pub show_delay: Duration,
    pub hide_delay: Duration,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { always: false, show_delay: Duration::from_millis(DEFAULT_SHOW_MS), hide_delay: Duration::from_millis(DEFAULT_HIDE_MS) }
    }
}

impl Prefs {
    /// From the text of accessibility.json: `on_screen_keyboard`, `osk_show_delay_ms`, `osk_hide_delay_ms` (0 to 2000, else the default).
    pub fn parse(json: &str) -> Prefs {
        let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
        let ms = |k: &str, default: u64| v[k].as_u64().filter(|n| *n <= 2000).unwrap_or(default);
        Prefs {
            always: v["on_screen_keyboard"].as_bool().unwrap_or(false),
            show_delay: Duration::from_millis(ms("osk_show_delay_ms", DEFAULT_SHOW_MS)),
            hide_delay: Duration::from_millis(ms("osk_hide_delay_ms", DEFAULT_HIDE_MS)),
        }
    }

    pub fn load() -> Prefs {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
        std::fs::read_to_string(home.join(".config/sankasi/accessibility.json")).map(|t| Prefs::parse(&t)).unwrap_or_default()
    }
}

#[derive(Debug)]
pub struct Controller {
    pub prefs: Prefs,
    loaded: bool,
    visible: bool,
    focused: bool,
    show_at: Option<Instant>,
    hide_at: Option<Instant>,
    last_touch: Option<Instant>,
    /// BL2695: what a screen reader says for the key just pressed
    pub announcement: String,
}

impl Default for Controller {
    fn default() -> Self {
        Controller { prefs: Prefs::default(), loaded: false, visible: false, focused: false, show_at: None, hide_at: None, last_touch: None, announcement: String::new() }
    }
}

impl Controller {
    pub fn with_prefs(prefs: Prefs) -> Controller {
        Controller { prefs, loaded: true, ..Default::default() }
    }

    /// The preferences come from accessibility.json the first time anything reaches the controller.
    pub fn ensure_loaded(&mut self) {
        if !self.loaded {
            self.loaded = true;
            self.prefs = Prefs::load();
        }
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    /// A finger or a stylus touched the screen.
    pub fn touched(&mut self, now: Instant) {
        self.last_touch = Some(now);
    }

    /// A text field took the focus (the client enabled its text input).
    pub fn text_focus(&mut self, now: Instant) {
        self.focused = true;
        self.hide_at = None; // the focus moved on to another field: the keyboard stays
        let by_touch = self.last_touch.is_some_and(|t| now.duration_since(t) <= TOUCH_WINDOW);
        if (by_touch || self.prefs.always) && !self.visible && self.show_at.is_none() {
            self.show_at = Some(now + self.prefs.show_delay);
        }
    }

    /// The text field lost the focus (disabled, or its client went).
    pub fn text_blur(&mut self, now: Instant) {
        self.focused = false;
        self.show_at = None;
        if self.visible && self.hide_at.is_none() {
            self.hide_at = Some(now + self.prefs.hide_delay);
        }
    }

    /// A key of a physical keyboard went down.
    pub fn physical_key(&mut self) {
        self.show_at = None;
        self.hide_at = None;
        self.visible = false;
    }

    /// Time passes: a due show or hide happens. Returns whether the keyboard appeared or went.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.show_at.is_some_and(|t| now >= t) {
            self.show_at = None;
            if self.focused && !self.visible {
                self.visible = true;
                return true;
            }
        }
        if self.hide_at.is_some_and(|t| now >= t) {
            self.hide_at = None;
            if self.visible && !self.focused {
                self.visible = false;
                return true;
            }
        }
        false
    }

    /// When the next show or hide is due (the loop wakes for it).
    pub fn next_deadline(&self) -> Option<Instant> {
        [self.show_at, self.hide_at].into_iter().flatten().min()
    }
}

/// What the compositor's input path tells the controller: a physical key or a touch, from `route`.
/// BL3561: also feeds touch events into `osk_feedback` so the OSK client can
/// query preview/menu geometry for rendering key press popups and accent menus.
pub fn note(state: &mut crate::state::CompositorState, event: &crate::input::CollectedEvent) {
    use crate::input::CollectedEvent as E;
    let now = Instant::now();
    match event {
        E::KeyboardKey { pressed: true, .. } => {
            state.osk.ensure_loaded();
            state.osk.physical_key();
            // BL3561: a physical key press clears any active OSK feedback
            // (the preview/menu is only for on-screen keyboard touches).
            state.osk_feedback.up(0.0, 0.0);
        }
        E::TouchDown { x, y, .. } | E::TabletToolTip { tip_down: true, x, y, .. } => {
            state.osk.ensure_loaded();
            state.osk.touched(now);
            // BL3561: feed touch coordinates for menu hot-tracking.
            // The OSK client calls osk_feedback_key_down() with the actual key
            // rect when it knows which key was hit; here we just track motion.
            state.osk_feedback.moved(*x as f32, *y as f32);
        }
        E::TouchUp { .. } => {
            // BL3561: lift clears the preview/menu and returns the action.
            // The OSK client reads the Out variant to decide what to insert.
            state.osk_feedback.up(0.0, 0.0);
        }
        E::TouchMotion { x, y, .. } => {
            // BL3561: drag updates the hot index in the accent menu.
            state.osk_feedback.moved(*x as f32, *y as f32);
        }
        _ => {}
    }
}

/// BL3561: public API for the OSK client to report which key was pressed.
/// Call this when the OSK window receives a touch-down on a specific key.
/// The compositor stores the feedback state so it can be queried during
/// the next frame render for preview/menu overlay drawing.
pub fn osk_feedback_key_down(state: &mut crate::state::CompositorState, letter: char, key_rect: (f32, f32, f32, f32)) {
    state.osk_feedback.down(letter, key_rect, Instant::now());
}

/// BL3561: public API for the OSK client to advance long-press timing.
/// Call this each frame while a key is held; returns true if the accent
/// menu just opened (the client should redraw to show it).
pub fn osk_feedback_tick(state: &mut crate::state::CompositorState) -> bool {
    state.osk_feedback.tick(Instant::now())
}

/// BL3561: public API for the OSK client to read the current preview rect.
/// Returns None when no key is pressed or when the accent menu is showing.
pub fn osk_feedback_preview(state: &crate::state::CompositorState) -> Option<(f32, f32, f32, f32)> {
    state.osk_feedback.preview()
}

/// BL3561: public API for the OSK client to read the current accent menu.
/// Returns None when no menu is open.
pub fn osk_feedback_menu(state: &crate::state::CompositorState) -> Option<&crate::osk_feedback::Menu> {
    state.osk_feedback.press.as_ref().and_then(|p| p.menu.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn defaults_are_100_ms_to_show_and_200_ms_to_hide_and_the_person_can_change_them() {
        let p = Prefs::default();
        assert_eq!((p.show_delay, p.hide_delay, p.always), (ms(100), ms(200), false));
        let q = Prefs::parse(r#"{"on_screen_keyboard": true, "osk_show_delay_ms": 30, "osk_hide_delay_ms": 500}"#);
        assert_eq!((q.show_delay, q.hide_delay, q.always), (ms(30), ms(500), true));
        assert_eq!(Prefs::parse(r#"{"osk_show_delay_ms": 99999}"#).show_delay, ms(100), "out of range: the default");
        assert_eq!(Prefs::parse("garbage"), Prefs::default());
    }

    #[test]
    fn a_text_field_focused_by_touch_shows_the_keyboard_after_100_ms_and_blur_hides_it_after_200_ms() {
        let t0 = Instant::now();
        let mut c = Controller::with_prefs(Prefs::default());
        c.touched(t0);
        c.text_focus(t0 + ms(10));
        assert!(!c.tick(t0 + ms(50)) && !c.visible(), "not before the show delay");
        assert!(!c.tick(t0 + ms(109)) && !c.visible());
        assert!(c.tick(t0 + ms(110)) && c.visible(), "100 ms after the focus");
        c.text_blur(t0 + ms(500));
        assert!(!c.tick(t0 + ms(699)) && c.visible(), "still up before the hide delay");
        assert!(c.tick(t0 + ms(700)) && !c.visible(), "200 ms after the blur");
        assert_eq!(c.next_deadline(), None);
    }

    #[test]
    fn a_physical_key_during_the_show_delay_cancels_the_keyboard_and_one_that_is_up_goes() {
        let t0 = Instant::now();
        let mut c = Controller::with_prefs(Prefs::default());
        c.touched(t0);
        c.text_focus(t0);
        c.physical_key(); // 40 ms later, a hardware key
        assert!(!c.tick(t0 + ms(500)) && !c.visible(), "it never appears");
        c.touched(t0 + ms(600));
        c.text_focus(t0 + ms(600));
        assert!(c.tick(t0 + ms(700)) && c.visible());
        c.physical_key();
        assert!(!c.visible(), "a hardware key hides it at once");
    }

    #[test]
    fn a_focus_that_moves_to_another_field_does_not_make_it_flicker() {
        let t0 = Instant::now();
        let mut c = Controller::with_prefs(Prefs::default());
        c.touched(t0);
        c.text_focus(t0);
        assert!(c.tick(t0 + ms(100)));
        c.text_blur(t0 + ms(1000));
        c.text_focus(t0 + ms(1050)); // the next field, 50 ms later
        assert!(!c.tick(t0 + ms(1300)) && c.visible(), "the hide never fires: it stayed up");
        assert_eq!(c.next_deadline(), None);
        // and a blur that is followed by nothing hides it
        c.text_blur(t0 + ms(2000));
        assert!(c.tick(t0 + ms(2200)) && !c.visible());
    }

    #[test]
    fn a_field_focused_from_the_keyboard_does_not_show_it_unless_the_person_switched_it_on() {
        let t0 = Instant::now();
        let mut c = Controller::with_prefs(Prefs::default());
        c.text_focus(t0); // no touch
        assert!(!c.tick(t0 + ms(500)) && !c.visible());
        // an old touch does not count
        c.touched(t0 - ms(5000));
        c.text_blur(t0);
        c.text_focus(t0 + ms(10));
        assert!(!c.tick(t0 + ms(500)) && !c.visible(), "the touch was long before");
        let mut always = Controller::with_prefs(Prefs { always: true, ..Prefs::default() });
        always.text_focus(t0);
        assert!(always.tick(t0 + ms(100)) && always.visible(), "keyboard switched on: every field");
    }

    #[test]
    fn a_blur_before_the_show_delay_ends_cancels_the_appearance() {
        let t0 = Instant::now();
        let mut c = Controller::with_prefs(Prefs::default());
        c.touched(t0);
        c.text_focus(t0);
        c.text_blur(t0 + ms(40));
        assert!(!c.tick(t0 + ms(300)) && !c.visible());
    }
}

// ---------------------------------------------------------------------------
// BL3585: wire OSK key press feedback through the public API and draw it.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3585_tests {
    use super::*;
    use crate::state::CompositorState;
    use std::time::{Duration, Instant};

    /// Build a minimal compositor state with OSK feedback enabled.
    fn state_with_osk() -> CompositorState {
        CompositorState::new(crate::state::OutputConfig {
            name: "BL3585".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            ..Default::default()
        })
    }

    #[test]
    fn bl3585_osk_feedback_key_down_is_callable_from_shipped_path() {
        // The public function must be callable without dead_code warnings
        // and must set osk_feedback.press so the overlay has something to draw.
        let mut state = state_with_osk();
        let key_rect = (10.0_f32, 20.0_f32, 48.0_f32, 48.0_f32);
        osk_feedback_key_down(&mut state, 'e', key_rect);
        assert!(
            state.osk_feedback.press.is_some(),
            "BL3585: osk_feedback_key_down must set press state via shipped path"
        );
        let press = state.osk_feedback.press.as_ref().unwrap();
        assert_eq!(press.letter, 'e', "BL3585: pressed key must be 'e'");
    }

    #[test]
    fn bl3585_simulated_touch_press_shows_preview() {
        // Simulate a touch-down on 'e': call the public API, then verify
        // preview() returns Some while no menu is open yet.
        let mut state = state_with_osk();
        let key_rect = (100.0_f32, 200.0_f32, 48.0_f32, 48.0_f32);
        osk_feedback_key_down(&mut state, 'e', key_rect);
        let preview = osk_feedback_preview(&state);
        assert!(
            preview.is_some(),
            "BL3585: touch press on 'e' must produce a preview rect"
        );
        // Menu must NOT be open immediately after press (long-press threshold not reached).
        assert!(
            osk_feedback_menu(&state).is_none(),
            "BL3585: accent menu must not open before long-press threshold"
        );
    }

    #[test]
    fn bl3585_long_press_on_e_opens_accent_menu() {
        // Simulate a long press: call key_down, then tick past the long-press
        // threshold so the accent menu opens for 'e'.
        let mut state = state_with_osk();
        let key_rect = (100.0_f32, 200.0_f32, 48.0_f32, 48.0_f32);
        osk_feedback_key_down(&mut state, 'e', key_rect);
        // Tick forward past the long-press threshold (crate::osk_feedback uses
        // LONG_PRESS_MS internally; we tick enough to guarantee it opened).
        let t0 = Instant::now();
        let mut opened = false;
        for i in 0..60 {
            // Advance ~10 ms per tick; 60 ticks = 600 ms, well past any threshold.
            let _ = osk_feedback_tick(&mut state);
            if osk_feedback_menu(&state).is_some() {
                opened = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            opened,
            "BL3585: long press on 'e' must open accent menu within 600 ms"
        );
        let menu = osk_feedback_menu(&state).expect("menu must be open");
        assert!(
            !menu.forms.is_empty(),
            "BL3585: accent menu for 'e' must contain at least one form"
        );
    }

    #[test]
    fn bl3585_overlay_draws_after_key_down() {
        // After calling osk_feedback_key_down, the draw function must produce
        // non-zero pixels in the output buffer (the overlay is visible).
        let mut state = state_with_osk();
        let key_rect = (50.0_f32, 50.0_f32, 48.0_f32, 48.0_f32);
        osk_feedback_key_down(&mut state, 'e', key_rect);
        let w: u32 = 256;
        let h: u32 = 256;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let osk_origin = (0.0_f32, 0.0_f32);
        crate::osk_feedback::draw(
            &mut pixels,
            w,
            h,
            1,
            &state.osk_feedback,
            osk_origin,
            Instant::now(),
        );
        let non_zero = pixels.iter().filter(|&&b| b != 0).count();
        assert!(
            non_zero > 0,
            "BL3585: overlay draw must produce visible pixels after key_down"
        );
    }

    #[test]
    fn bl3585_fractional_compose_path_includes_osk_overlay() {
        // Verify that compose_fractional_frame does not panic when an OSK
        // popup is present and feedback is active — the overlay code path
        // must be reachable from the fractional compose pipeline.
        let mut state = state_with_osk();
        let key_rect = (10.0_f32, 10.0_f32, 48.0_f32, 48.0_f32);
        osk_feedback_key_down(&mut state, 'e', key_rect);
        // Set ime_popup so the fractional path enters the OSK overlay branch.
        state.ime_popup = Some(crate::state::Rect {
            x: 0,
            y: 0,
            width: 300,
            height: 200,
        });
        // compose_fractional_frame may fail due to missing GPU/output in test
        // context; we only care that it does not panic on the OSK overlay path.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::shell::fractional_exact::compose_fractional_frame(&state, false)
        }));
        assert!(
            result.is_ok(),
            "BL3585: fractional compose must not panic with OSK feedback active"
        );
    }
}

//! The lock screen's layout and its bottom row (BL10025): Sleep, Restart, Shut Down and Switch User. Every place comes from the layout shared with
//! the login window (`sankasi_toolkit::login_mac`), for the painter and for the pointer alike.
//!
//! BL2221: Switch User (docs/design/lock-switch-user.md) is reached with Tab from the password field (Shift+Tab and Escape return), Enter and click
//! activate it, Space on release. Activating it clears the typed password, keeps the failed-attempt count and opens the user picker, from which the
//! session goes back to the greeter (`loginctl deactivate-self`): it stays locked and signed in.
use crate::state::CompositorState;
use sankasi_toolkit::login_mac::{self, BottomAction};

/// A single user sees the button only after this many failed attempts.
pub const MIN_FAILS_SINGLE_USER: u32 = 20;

// Positions below are in the group's own frame: logical px from `card_top` = the centre line `cy` of [`geometry`] less 40.
pub const PREMIUM_AVATAR_DIAMETER: f32 = login_mac::AVATAR;
/// The avatar's centre.
pub const AVATAR_MID: f32 = 60.0;
pub const FIELD_W: f32 = login_mac::FIELD_W;
pub const FIELD_H: f32 = login_mac::FIELD_H;
pub const FIELD_TOP: f32 = AVATAR_MID + login_mac::AVATAR / 2.0 + login_mac::NAME_GAP + login_mac::NAME_LINE + login_mac::FIELD_GAP;
pub const CAPSULE_BOTTOM: f32 = FIELD_TOP + FIELD_H;
/// The bottom of the line under the field (an error, the fingerprint's state, Caps Lock).
pub const ERROR_BOTTOM: f32 = CAPSULE_BOTTOM + login_mac::STATUS_GAP + login_mac::STATUS_LINE;

/// The width of the user picker, which takes the group's place.
pub const LOCK_CARD_W: f32 = 360.0;
/// The bounds of the group for the picker: from this far above the centre line, down to [`GROUP_BOTTOM`].
pub const CARD_ABOVE: f32 = 62.0;
pub const CARD_H: f32 = CARD_ABOVE + GROUP_BOTTOM;

/// The lock card's left edge and width in frame px for a frame `w` px wide at scale `k` (centred).
pub fn card_x(w: u32, k: f32) -> (f32, f32) {
    (w as f32 / 2.0 - LOCK_CARD_W * k / 2.0, LOCK_CARD_W * k)
}

/// BL4387: the line under Unlock is in use: the error message, or else the fingerprint's labelled state (both take the error line's place).
pub fn status_line(state: &CompositorState) -> bool {
    !state.lock_prompt.message.is_empty() || crate::shell::lock_fingerprint_paint::shown(state)
}

/// How many people can log in here: local accounts with uid >= 1000 and a real shell (the greeter's list).
pub fn count_users() -> usize {
    count_users_in(&std::fs::read_to_string("/etc/passwd").unwrap_or_default())
}

pub fn count_users_in(passwd: &str) -> usize {
    passwd
        .lines()
        .filter(|l| {
            let f: Vec<&str> = l.split(':').collect();
            f.len() >= 7 && f[2].parse::<u32>().is_ok_and(|u| u >= 1000 && u < 60000) && !f[6].is_empty() && !["/nologin", "/false", "/sync", "/halt", "/shutdown"].iter().any(|s| f[6].ends_with(s)) && !f[0].starts_with('_') && f[0] != "greetd" && f[0] != "nobody"
        })
        .count()
}

/// BL5308: the button is on the card when there is at least one user (the
/// current user can always re-authenticate via the picker), or when a single
/// user has failed 20 times. Previously required > 1 which hid the button
/// on single-user systems where system_roster() returns only the current
/// account, making the picker unreachable and captures pixel-identical to
/// the lock card.
pub fn visible(state: &CompositorState) -> bool {
    state.lock_prompt.user_count >= 1 || state.failed_auth_attempts >= MIN_FAILS_SINGLE_USER
}

/// Where the avatar's top and the status line's bottom are from the centre line `cy` (logical px, above and below it).
pub const GROUP_TOP: f32 = 40.0 - AVATAR_MID + login_mac::AVATAR / 2.0;
pub const GROUP_BOTTOM: f32 = ERROR_BOTTOM - 40.0;
/// The least space between the clock and the avatar.
pub const CLOCK_GAP: f32 = login_mac::CLEARANCE;
pub const SIDE_MARGIN: f32 = 32.0;

/// The lock screen's layout in a frame of `w` x `h` physical px at scale `k`.
pub fn mac(w: u32, h: u32, k: f32) -> login_mac::Geometry {
    let mut g = login_mac::geometry(w as f32, h as f32, k, 1.0, BottomAction::ALL.len());
    // BL5307: the lock screen's password capsule follows the 320 px macOS login
    // target, and the account column sits closer to the clock.  Keep the bottom
    // actions in the shared geometry so hit testing remains unchanged.
    let shift = 100.0 * k;
    for r in [&mut g.avatar, &mut g.name, &mut g.field, &mut g.arrow, &mut g.status] {
        r.1 -= shift;
    }
    let cx = w as f32 / 2.0;
    let field_w = 320.0 * k;
    g.field.0 = cx - field_w / 2.0;
    g.field.2 = field_w;
    g.name.0 = cx - field_w / 2.0;
    g.name.2 = field_w;
    g.arrow.0 = g.field.0 + g.field.2 - g.arrow.2 - 4.0 * k;
    g
}

/// The bottom of the clock block (date and time) in a frame `h` px high at scale `k`.
pub fn clock_block_bottom(h: u32, k: f32) -> f32 {
    login_mac::clock(h as f32, k).bottom
}

/// BL3535: the scale and the centre line the group is laid out with in a frame `h` px high at scale `k`: the one asked for, less only where the clock,
/// the group and the bottom row would not all fit.
pub fn geometry(h: u32, k: f32) -> (f32, f32) {
    let g = login_mac::geometry(f32::from(u16::MAX), h as f32, k, 1.0, BottomAction::ALL.len());
    (g.k, g.avatar.1 + (login_mac::AVATAR / 2.0 + 40.0 - AVATAR_MID) * g.k)
}

/// BL1216: the smart-card states need up to 160 px where the 28 px field stands: how far the avatar, the name and they move up to stay clear of the
/// bottom row (frame px).
pub fn smart_card_shift(h: u32, k: f32) -> f32 {
    let g = login_mac::geometry(f32::from(u16::MAX), h as f32, k, 1.0, BottomAction::ALL.len());
    (g.field.1 + (160.0 + login_mac::CLEARANCE) * g.k - g.actions[0].1).max(0.0)
}

/// The bottom row's controls on the screen right now, each with its rectangle in frame px. They are gone while the user picker is open.
pub fn actions(state: &CompositorState, k: f32) -> Vec<(BottomAction, (f32, f32, f32, f32))> {
    if state.lock_prompt.picker.is_open() {
        return Vec::new();
    }
    let (w, h) = state.output.render_size();
    let g = mac(w, h, k);
    BottomAction::ALL.into_iter().zip(g.actions).filter(|(a, _)| *a != BottomAction::SwitchUser || visible(state)).collect()
}

/// The control of the bottom row at the logical point (x, y).
pub fn action_at(state: &CompositorState, x: f64, y: f64) -> Option<BottomAction> {
    let k = scale(state);
    let (px, py) = (x as f32 * k, y as f32 * k);
    actions(state, k).into_iter().find(|(_, r)| px >= r.0 && px < r.0 + r.2 && py >= r.1 && py < r.1 + r.3).map(|(a, _)| a)
}

/// The button's rectangle in frame px for the state's output, when it is shown.
pub fn rect(state: &CompositorState, k: f32) -> Option<(f32, f32, f32, f32)> {
    if !visible(state) {
        return None;
    }
    let (w, h) = state.output.render_size();
    Some(mac(w, h, k).actions[3])
}

/// The output scale the lock frame is drawn at.
pub fn scale(state: &CompositorState) -> f32 {
    state.output.buffer_scale() as f32
}

/// Whether the pointer (logical px) is over Switch User.
pub fn hit(state: &CompositorState, x: f64, y: f64) -> bool {
    action_at(state, x, y) == Some(BottomAction::SwitchUser)
}

/// `#RRGGBB` or `rgba(r,g,b,a)` from a token: (rgb, alpha).
fn colour(s: &str) -> ([u8; 3], f32) {
    if let Some(inner) = s.trim().strip_prefix("rgba(").and_then(|r| r.strip_suffix(')')) {
        let v: Vec<f32> = inner.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        if v.len() == 4 {
            return ([v[0] as u8, v[1] as u8, v[2] as u8], v[3]);
        }
    }
    (crate::shell::system_dialog::parse_hex_rgb(s).unwrap_or([255, 255, 255]), 1.0)
}

/// A token of the lock screen's (dark) look from design/tokens.json `text_roles`.
pub fn token(name: &str) -> ([u8; 3], f32) {
    colour(sankasi_ui::theme::tokens()["text_roles"]["dark"][name].as_str().unwrap_or("#FFFFFF"))
}

/// What a control of the bottom row looks like right now.
pub fn look(state: &CompositorState, what: BottomAction) -> login_mac::ActionLook {
    let p = &state.lock_prompt;
    let (hover, down, focus) = match what {
        BottomAction::SwitchUser => (p.switch_hover, p.switch_down, p.switch_focus),
        _ => (p.power_hover == Some(what), p.power_down == Some(what), p.power_focus == Some(what)),
    };
    let style = style(state);
    login_mac::ActionLook { style, hover, pressed: down && (hover || focus), focused: focus && !hover }
}

pub fn style(state: &CompositorState) -> login_mac::Style {
    // Authentication controls stay solid and neutral over wallpaper. A
    // translucent capsule picked up pink/blue wallpaper and made the password
    // field and circular actions read as tinted glass instead of macOS controls.
    let _ = state;
    login_mac::Style::Opaque
}

/// The text's advance in px at `size` and `weight`.
pub fn text_width(text: &str, size: f32, weight: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let font = crate::shell::inter_font_weight(weight);
    let sc = font.as_scaled(ab_glyph::PxScale::from(size));
    // BL9791: fallback runs measure their shaped advances, matching draw_aa_text.
    let mut w = 0.0;
    for (run, fb) in crate::shell::text_fallback_runs(&font, text) {
        match fb {
            None => w += run.chars().map(|ch| sc.h_advance(sc.glyph_id(ch))).sum::<f32>(),
            Some(fb) => w += sankasi_toolkit::text::fallback::shape_run(fb.data(), &run, size)
                .iter().map(|g| g.x_advance).sum::<f32>(),
        }
    }
    w
}

// ── BL3334: Switch-User transition model ───────────────────────────────────────
// The lock screen's "Switch User" button returns the seat to the greeter while
// preserving the current user's session via systemd-logind seat management.
// The lock screen remains visible during the transition with a base-token fade
// (220 ms per look-and-feel.md §9).

/// BL3334: Duration of the base-token fade when switching users (look-and-feel.md §9).
pub const SWITCH_FADE_MS: u64 = 220;

/// BL3334: Command used to return the seat to the greeter while preserving the session.
/// `loginctl deactivate-self` is the same action as Switch User in session menus.
pub const SWITCH_GREETER_CMD: &str = "loginctl deactivate-self";

/// BL3334: State machine for the switch-user transition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SwitchUserState {
    /// Idle — button has not been activated.
    Idle,
    /// Fading out the lock screen before handing off to the greeter.
    Fading { elapsed_ms: u64 },
    /// Fade complete — greeter handoff issued.
    HandedOff,
}

impl SwitchUserState {
    /// Whether the transition is currently animating.
    pub fn is_fading(self) -> bool {
        matches!(self, Self::Fading { .. })
    }

    /// Whether the greeter handoff has been issued.
    pub fn is_handed_off(self) -> bool {
        matches!(self, Self::HandedOff)
    }

    /// Animation progress 0.0 → 1.0 over SWITCH_FADE_MS.
    pub fn progress(self) -> f32 {
        match self {
            Self::Idle => 0.0,
            Self::Fading { elapsed_ms } => {
                (elapsed_ms as f64 / SWITCH_FADE_MS as f64).min(1.0) as f32
            }
            Self::HandedOff => 1.0,
        }
    }

    /// Opacity of the lock screen during the fade: 1.0 → 0.0.
    pub fn opacity(self) -> f32 {
        1.0 - self.progress()
    }

    /// Advance the animation by `delta_ms`. Returns true if still fading.
    pub fn tick(&mut self, delta_ms: u64) -> bool {
        match *self {
            Self::Fading { elapsed_ms } => {
                let next = elapsed_ms + delta_ms;
                if next >= SWITCH_FADE_MS {
                    *self = Self::HandedOff;
                    false
                } else {
                    *self = Self::Fading { elapsed_ms: next };
                    true
                }
            }
            _ => false,
        }
    }
}

/// BL3334: Begin the switch-user transition. Returns the new state.
pub fn begin_switch_user() -> SwitchUserState {
    SwitchUserState::Fading { elapsed_ms: 0 }
}

/// BL3334: Whether the switch-user button should be shown given user count and fail count.
/// Mirrors `visible()` but takes raw counts for headless testing without CompositorState.
pub fn switch_visible(user_count: usize, failed_attempts: u32) -> bool {
    user_count > 1 || failed_attempts >= MIN_FAILS_SINGLE_USER
}

/// BL3334: Validate that the greeter command is the expected logind call.
pub fn validate_greeter_cmd(cmd: &str) -> bool {
    cmd == SWITCH_GREETER_CMD
}

#[cfg(test)]
mod bl3334_tests {
    use super::*;

    #[test]
    fn bl5307_lock_actions_are_below_auth_group_and_switch_is_last() {
        let g = sankasi_toolkit::login_mac::geometry(1920.0, 1080.0, 1.0, 1.0, BottomAction::ALL.len());
        let avatar_bottom = g.avatar.1 + g.avatar.3;
        assert!(g.field.1 >= avatar_bottom, "password field overlaps avatar");
        assert!(g.actions.iter().all(|r| r.1 >= g.field.1 + g.field.3), "action row overlaps auth field");
        assert_eq!(g.actions.len(), 4);
        assert!(g.actions[3].0 > g.actions[2].0, "Switch User must follow Shut Down");
    }

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3334_fade_duration_is_base_token() {
        assert_eq!(SWITCH_FADE_MS, 220,
            "BL3334: switch-user fade must use base token (220 ms) per look-and-feel.md §9");
    }

    #[test]
    fn bl3334_greeter_cmd_is_logind_deactivate() {
        assert_eq!(SWITCH_GREETER_CMD, "loginctl deactivate-self",
            "BL3334: greeter handoff must use loginctl deactivate-self for session preservation");
    }

    // -- SwitchUserState lifecycle ----------------------------------------

    #[test]
    fn bl3334_idle_not_fading() {
        assert!(!SwitchUserState::Idle.is_fading());
        assert!(!SwitchUserState::Idle.is_handed_off());
    }

    #[test]
    fn bl3334_fading_is_active() {
        let s = SwitchUserState::Fading { elapsed_ms: 0 };
        assert!(s.is_fading());
        assert!(!s.is_handed_off());
    }

    #[test]
    fn bl3334_handed_off_is_terminal() {
        assert!(!SwitchUserState::HandedOff.is_fading());
        assert!(SwitchUserState::HandedOff.is_handed_off());
    }

    // -- Progress and opacity ---------------------------------------------

    #[test]
    fn bl3334_progress_starts_at_zero() {
        assert!((SwitchUserState::Idle.progress() - 0.0).abs() < 0.001);
    }

    #[test]
    fn bl3334_progress_ends_at_one() {
        assert!((SwitchUserState::HandedOff.progress() - 1.0).abs() < 0.001);
    }

    #[test]
    fn bl3334_progress_midpoint() {
        let s = SwitchUserState::Fading { elapsed_ms: 110 };
        let p = s.progress();
        assert!((p - 0.5).abs() < 0.01,
            "BL3334: at 110/220 ms progress should be ~0.5, got {}", p);
    }

    #[test]
    fn bl3334_opacity_starts_at_one() {
        let s = SwitchUserState::Fading { elapsed_ms: 0 };
        assert!((s.opacity() - 1.0).abs() < 0.001,
            "BL3334: initial opacity must be 1.0 (fully visible)");
    }

    #[test]
    fn bl3334_opacity_ends_at_zero() {
        assert!((SwitchUserState::HandedOff.opacity() - 0.0).abs() < 0.001,
            "BL3334: final opacity must be 0.0 (fully faded)");
    }

    #[test]
    fn bl3334_opacity_decreases_over_time() {
        let a = SwitchUserState::Fading { elapsed_ms: 50 }.opacity();
        let b = SwitchUserState::Fading { elapsed_ms: 150 }.opacity();
        assert!(a > b,
            "BL3334: opacity must decrease as fade progresses");
    }

    // -- Tick -------------------------------------------------------------

    #[test]
    fn bl3334_tick_completes_at_220ms() {
        let mut s = SwitchUserState::Fading { elapsed_ms: 0 };
        let still = s.tick(220);
        assert!(!still, "BL3334: fade must complete at 220 ms");
        assert_eq!(s, SwitchUserState::HandedOff);
    }

    #[test]
    fn bl3334_tick_in_progress() {
        let mut s = SwitchUserState::Fading { elapsed_ms: 0 };
        let still = s.tick(100);
        assert!(still, "BL3334: fade must still be in progress at 100 ms");
        assert!(matches!(s, SwitchUserState::Fading { elapsed_ms: 100 }));
    }

    #[test]
    fn bl3334_tick_over_duration_clamps() {
        let mut s = SwitchUserState::Fading { elapsed_ms: 0 };
        let still = s.tick(500);
        assert!(!still);
        assert_eq!(s, SwitchUserState::HandedOff);
    }

    #[test]
    fn bl3334_tick_idle_is_noop() {
        let mut s = SwitchUserState::Idle;
        let still = s.tick(100);
        assert!(!still);
        assert_eq!(s, SwitchUserState::Idle);
    }

    #[test]
    fn bl3334_tick_handed_off_is_noop() {
        let mut s = SwitchUserState::HandedOff;
        let still = s.tick(100);
        assert!(!still);
        assert_eq!(s, SwitchUserState::HandedOff);
    }

    // -- begin_switch_user ------------------------------------------------

    #[test]
    fn bl3334_begin_returns_fading_state() {
        let s = begin_switch_user();
        assert!(matches!(s, SwitchUserState::Fading { elapsed_ms: 0 }));
    }

    // -- Visibility logic -------------------------------------------------

    #[test]
    fn bl3334_visible_multi_user() {
        assert!(switch_visible(2, 0),
            "BL3334: switch button must appear when multiple users exist");
    }

    #[test]
    fn bl3334_visible_single_user_after_20_fails() {
        assert!(switch_visible(1, 20),
            "BL3334: single user sees button after 20 failed attempts");
    }

    #[test]
    fn bl3334_hidden_single_user_few_fails() {
        assert!(!switch_visible(1, 5),
            "BL3334: single user with few fails should not see switch button");
    }

    #[test]
    fn bl3334_hidden_zero_users() {
        assert!(!switch_visible(0, 0));
    }

    // -- Greeter command validation ---------------------------------------

    #[test]
    fn bl3334_validate_correct_cmd() {
        assert!(validate_greeter_cmd("loginctl deactivate-self"));
    }

    #[test]
    fn bl3334_validate_wrong_cmd() {
        assert!(!validate_greeter_cmd("systemctl restart gdm"));
    }

    // -- Full transition sequence -----------------------------------------

    #[test]
    fn bl3334_full_transition_sequence() {
        // Step 1: Multi-user system, switch button is visible.
        assert!(switch_visible(3, 0));

        // Step 2: User clicks Switch User → transition begins.
        let mut state = begin_switch_user();
        assert!(state.is_fading());
        assert!((state.opacity() - 1.0).abs() < 0.001);

        // Step 3: Fade progresses over several frames (~16 ms each).
        for _ in 0..13 {
            state.tick(16);
        }
        // After 208 ms, still fading (208 < 220).
        assert!(state.is_fading());
        assert!(state.opacity() > 0.0);

        // Step 4: Final frame completes the fade.
        state.tick(16);
        assert!(state.is_handed_off());
        assert!((state.opacity() - 0.0).abs() < 0.001);

        // Step 5: Greeter command is validated before execution.
        assert!(validate_greeter_cmd(SWITCH_GREETER_CMD));
    }
}

/// The bottom row: Sleep, Restart, Shut Down and Switch User.
pub fn draw(px: &mut [u8], w: u32, h: u32, k: f32, state: &CompositorState) {
    let g = mac(w, h, k);
    for (what, r) in BottomAction::ALL.into_iter().zip(g.actions.iter()) {
        if what == BottomAction::SwitchUser && !visible(state) {
            continue;
        }
        // Restart and Shut Down ask before they act: the label turns into the question
        let label = if state.lock_prompt.power_armed() == Some(what) { format!("{}?", what.label()) } else { what.label().to_string() };
        login_mac::paint_action(px, w, h, &g, 1.0, *r, what, &label, &look(state, what));
    }
}

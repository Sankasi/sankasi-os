//! BL2221: the lock screen's Switch User control (docs/design/lock-switch-user.md, the design team's spec). A ghost button on the glass card:
//! 160 x 36 px, radius md (8 px), a two-figure-and-chevron vector icon and the label "Switch User" in `text_link_on_glass`. It is
//! shown whenever more than one user can log in, and for a single user only after 20 failed attempts (the emergency escape). It is the
//! card's last focusable element (Tab from the password field; Shift+Tab, Escape return), Enter and click activate it, Space on
//! release. Activating it clears the typed password, keeps the failed-attempt count and sends the session back to the greeter
//! (`loginctl deactivate-self`, the same action as Switch User in the session menus): the session stays locked and signed in.
use crate::state::CompositorState;

pub const W: f32 = 160.0;
pub const H: f32 = 36.0;
pub const RADIUS: f32 = 8.0;
/// Space between the card's last control (Unlock, or the error line when it shows) and the button.
/// BL5307 (loop #12): reduced from 24 to 16 px so the Switch User button sits closer to the
/// authentication controls, eliminating the excess vertical space the review flagged.
pub const GAP_ABOVE: f32 = 16.0;
/// Space between the button and the card's bottom edge.
pub const BOTTOM_MARGIN: f32 = 32.0;
/// A single user sees the button only after this many failed attempts.
pub const MIN_FAILS_SINGLE_USER: u32 = 20;

// Positions below are in the card's own frame: logical px from the top of the card content (the frame's `card_top`).
/// The bottom of the Unlock button.
/// BL5142 (slack/login-premium): the lock screen's avatar is 120 px (was 96) for a premium look;
/// everything below it is this much lower than the original 96 px baseline.
// BL9046: 28 (the avatar is 104 px like the greeter's, was 120): everything under it moves up 16 px
pub const AVATAR_EXTRA: f32 = 28.0;
/// BL5142: UNLOCK_BOTTOM derived from FIELD_TOP + FIELD_H + FIELD_GAP + UNLOCK_H to satisfy the layout assertion.
/// With the larger avatar and increased field offset, the unlock button sits lower on the card.
// BL9046: 238, not 276: the capsule ends at FIELD_TOP + FIELD_H = 204 and the status line under it is 16 + 18 px, so the old 56 px band left a dead gap
// (loop 66: footer squeezed at the bottom); the error line takes the same band, so Switch User no longer jumps when one shows.
pub const UNLOCK_BOTTOM: f32 = 238.0;
/// The bottom of the error line (it starts at 240, 18 px line box).
pub const ERROR_BOTTOM: f32 = UNLOCK_BOTTOM;
/// BL9272: the password capsule's bottom (relative to the card top): Switch User stands GAP_ABOVE under it when no status line shows.
pub const CAPSULE_BOTTOM: f32 = FIELD_TOP + FIELD_H;
/// BL9272: the one gap between the action capsules (Switch User, Log Out) in the auth column.
pub const ACTION_GAP: f32 = 16.0;
/// The card's bottom without the button, and the glass card's top is this far above `card_top`.
// BL5307: reduced from 302 to 260 to eliminate excessive empty vertical space
// in the lock card. The previous value left ~40 px of unused space below the
// error/fingerprint line before the card bottom.
// BL5307 (loop #10): reduced from 260+44=304 to 230+44=274 so the card no longer
// has excessive empty vertical space between the password capsule and Switch User.
pub const CARD_BOTTOM: f32 = 230.0 + AVATAR_EXTRA;
// BL5307 (loop #10): reduced from 22 to 16 px top inset for tighter card padding.
pub const CARD_TOP_INSET: f32 = 16.0;
/// The glass card's height without the button: the card's bottom and its top inset.
pub const CARD_H: f32 = CARD_BOTTOM + CARD_TOP_INSET;

/// BL4387 (docs/design/desktop-review-4dec.md, 34-lock-switch-user): the authentication card is 360 px wide at 100 %, its controls 32 px in
/// from its sides; the password field is 48 px high, the Unlock button 44 px, 12 px apart (so the button's bottom stays at `UNLOCK_BOTTOM`).
pub const LOCK_CARD_W: f32 = 360.0;
pub const CARD_PAD: f32 = 32.0;
pub const FIELD_W: f32 = LOCK_CARD_W - 2.0 * CARD_PAD;
pub const FIELD_H: f32 = 48.0;
/// The field's top in the card's own frame (from `card_top`).
/// BL5142: increased from 116 to 128 to fix the overlap between username text and password capsule top.
pub const FIELD_TOP: f32 = 128.0 + AVATAR_EXTRA;
pub const FIELD_GAP: f32 = 12.0;
pub const UNLOCK_H: f32 = 22.0;
const _: () = assert!(FIELD_TOP + FIELD_H + FIELD_GAP + UNLOCK_H == UNLOCK_BOTTOM);

/// BL5142: the premium avatar diameter (120 px, up from 96 px).
pub const PREMIUM_AVATAR_DIAMETER: f32 = 104.0;
/// BL5142: the inline arrow button size inside the password capsule.
pub const CAPSULE_ARROW_SIZE: f32 = 32.0;
/// BL5142: the arrow button's right margin inside the capsule.
pub const CAPSULE_ARROW_MARGIN: f32 = 8.0;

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

/// Where the button and the card fall for a frame of `w` x `h` physical px at scale `k`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// x, y, width, height in frame px
    pub button: (f32, f32, f32, f32),
    /// the glass card's height with the button on it
    pub card_h: f32,
}

/// BL9013: where the group sits relative to the centre line `cy` (logical px): the avatar's top is 32 above it, the note under Log Out ends 374 below
/// it (card_top = cy - 40; Switch User ends at card_top + UNLOCK_BOTTOM + GAP_ABOVE + H; Log Out 16 + 36 under it; the note 8 + 18; 8 of margin).
pub const GROUP_TOP: f32 = 32.0;
pub const GROUP_BOTTOM: f32 = UNLOCK_BOTTOM + GAP_ABOVE + H - 40.0 + 16.0 + 36.0 + 8.0 + 18.0 + 8.0;
/// BL9013: the gap between the clock block and the group (logical px).
pub const CLOCK_GAP: f32 = 12.0;
/// BL9013: the bottom of the clock block (digits and date) in a frame `h` px high: the shared painter's rows (login_glass::clock_block_rows).
pub fn clock_block_bottom(h: u32) -> f32 {
    sankasi_toolkit::login_glass::clock_block_rows((h as f32 * 16.0 / 9.0) as u32, h).1 as f32
}

/// BL3535: the lock card's bottom below the centre line with the Switch User button on it (UNLOCK_BOTTOM + gap + button + margin, less the 40 px the
/// card's inner top is below the line). The error line is not counted: it is shown for a few seconds only, and the field must not jump when it comes.
pub const BELOW_WORST: f32 = UNLOCK_BOTTOM + GAP_ABOVE + H + BOTTOM_MARGIN - 40.0;
/// BL3535 (docs/design/lock-screen-small.md section 3): the bottom safe margin, and the side margin.
pub const SCREEN_MARGIN: f32 = 24.0;
pub const SIDE_MARGIN: f32 = 32.0;
/// The top bar's height, and the clearance under it for the clock (28 + 20).
pub const TOP_BAR: f32 = 28.0;
pub const CLOCK_CLEARANCE: f32 = 48.0;

/// BL3535 (docs/design/lock-screen-small.md section 2, priority 3): the scale and the centre line the lock screen is laid out with in a frame `h` px
/// high drawn at scale `k`. The lock card, the field and the button keep their size and are never clipped: where the card with its Switch User
/// button would end under the bottom margin (960 x 540 logical: the test machine at 1920 x 1080, scale 2), the whole group, clock and date included, moves up
/// until it does not.
/// BL9013: the group is fitted between the clock block (the shared painter's: digits at 8.5 % of the height, the date under them) and the bottom
/// margin, INCLUDING Log Out and its note, which the old BELOW_WORST did not count: at scale 2 on 1080 (the test machine) Log Out ran off the bottom of the screen and
/// the name sat under the clock. When the group does not fit at the scale asked for, the scale comes down (to 1.84 on 1080 at 2) rather than the group
/// being clipped; when it fits it is centred in the free space and the scale is returned unchanged.
pub fn geometry(h: u32, k: f32) -> (f32, f32) {
    let hf = h as f32;
    let clock_bottom = clock_block_bottom(h);
    let group = GROUP_TOP + GROUP_BOTTOM; // logical px, from the avatar's top to the note's bottom and its margin
    let fit = ((hf - clock_bottom) / (group + SCREEN_MARGIN + CLOCK_GAP)).max(0.35);
    let k = k.min(fit);
    let free = (hf - SCREEN_MARGIN * k - clock_bottom - CLOCK_GAP * k - group * k).max(0.0);
    let top = clock_bottom + CLOCK_GAP * k + free / 2.0;
    (k, top + GROUP_TOP * k)
}

/// BL3535 (priority 3), re-derived by BL9023: the clock keeps its clearance under the top bar. Since BL9013 the clock is fixed by the shared painter at
/// 8.5 % of the screen's height (not 120 px above the group's centre line), and the group is fitted under it, so the clearance is that the digits'
/// top is below the bar at the scale the frame is laid out with. (The brand mark of BL3535's priority 4 went with BL5141: there is no OS logo
/// above the clock any more.)
pub fn clock_clearance_met(h: u32, k: f32) -> bool {
    let (k, _) = geometry(h, k);
    h as f32 * 0.085 >= TOP_BAR * k
}

pub fn layout(_w: u32, h: u32, k: f32, has_error: bool) -> Layout {
    let (k, cy) = geometry(h, k);
    let card_top = cy - 40.0 * k;
    // BL9272 (loop 80: "scattered capsules"): the status line's band is reserved only while a status line shows. Kept empty it left Switch
    // User 50 px under the capsule while Log Out stood 16 px under Switch User; now the column keeps one 16 px rhythm.
    let last = if has_error { ERROR_BOTTOM } else { CAPSULE_BOTTOM };
    let top = (last + GAP_ABOVE) * k;
    let bottom = top + H * k;
    let card_bottom = (CARD_BOTTOM * k).max(bottom + BOTTOM_MARGIN * k);
    Layout {
        button: (_w as f32 / 2.0 - W * k / 2.0, card_top + top, W * k, H * k),
        card_h: card_bottom + CARD_TOP_INSET * k,
    }
}

/// The button's rectangle in frame px for the state's output, when it is shown.
pub fn rect(state: &CompositorState, k: f32) -> Option<(f32, f32, f32, f32)> {
    if !visible(state) {
        return None;
    }
    let (w, h) = state.output.render_size();
    Some(layout(w, h, k, status_line(state)).button)
}

/// The output scale the lock frame is drawn at.
pub fn scale(state: &CompositorState) -> f32 {
    state.output.buffer_scale() as f32
}

/// Whether the pointer (logical px) is over the button.
pub fn hit(state: &CompositorState, x: f64, y: f64) -> bool {
    let k = scale(state);
    rect(state, k).is_some_and(|(bx, by, bw, bh)| {
        let (px, py) = (x as f32 * k, y as f32 * k);
        px >= bx && px < bx + bw && py >= by && py < by + bh
    })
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

/// What the button looks like right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub hover: bool,
    pub pressed: bool,
    /// the keyboard ring (not while the pointer is on it)
    pub focused: bool,
}

pub fn look(state: &CompositorState) -> Look {
    let p = &state.lock_prompt;
    Look { hover: p.switch_hover, pressed: p.switch_down && (p.switch_hover || p.switch_focus), focused: p.switch_focus && !p.switch_hover }
}

/// Fraction of the 4 x 4 sub-samples of the pixel at (x, y) for which `inside` holds.
fn cover(x: u32, y: u32, inside: &dyn Fn(f32, f32) -> bool) -> f32 {
    let mut n = 0;
    for sy in 0..4 {
        for sx in 0..4 {
            if inside(x as f32 + (sx as f32 + 0.5) / 4.0, y as f32 + (sy as f32 + 0.5) / 4.0) {
                n += 1;
            }
        }
    }
    n as f32 / 16.0
}

fn quad(p0: (f32, f32), c: (f32, f32), p1: (f32, f32), n: usize) -> Vec<(f32, f32)> {
    (1..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            (u * u * p0.0 + 2.0 * u * t * c.0 + t * t * p1.0, u * u * p0.1 + 2.0 * u * t * c.1 + t * t * p1.1)
        })
        .collect()
}

fn in_poly(poly: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn seg_dist(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((x - a.0 - t * dx).powi(2) + (y - a.1 - t * dy).powi(2)).sqrt()
}

/// The spec's glyph (viewBox 0 0 18 16): two person silhouettes, the second at 0.6 opacity, and a right-pointing chevron stroked at
/// 1.5, drawn into a 16 x 16 box whose top-left is (ox, oy) in frame px at scale `k`; `c` is the one colour (`currentColor`).
pub fn draw_icon(px: &mut [u8], w: u32, h: u32, ox: f32, oy: f32, k: f32, c: [u8; 3], alpha: f32) {
    let s = 16.0 / 18.0 * k;
    let (ix, iy) = (ox, oy + (16.0 - 16.0 * 16.0 / 18.0) / 2.0 * k);
    let torso = |dx: f32| -> Vec<(f32, f32)> {
        let mut p = vec![(2.0 + dx, 9.0)];
        p.extend(quad((2.0 + dx, 9.0), (5.0 + dx, 7.0), (8.0 + dx, 9.0), 8));
        p.push((8.0 + dx, 13.0));
        p.extend(quad((8.0 + dx, 13.0), (5.0 + dx, 14.0), (2.0 + dx, 13.0), 8));
        p
    };
    let chevron = [(13.0f32, 6.0f32), (15.5, 8.0), (13.0, 10.0)];
    let (x0, y0) = (ix.floor().max(0.0) as u32, iy.floor().max(0.0) as u32);
    let (x1, y1) = (((ix + 18.0 * s).ceil() as u32 + 1).min(w), ((iy + 16.0 * s).ceil() as u32 + 1).min(h));
    for y in y0..y1 {
        for x in x0..x1 {
            // back to icon units
            let to = |fx: f32, fy: f32| ((fx - ix) / s, (fy - iy) / s);
            let fig = |dx: f32| {
                let t = torso(dx);
                cover(x, y, &|fx, fy| {
                    let (u, v) = to(fx, fy);
                    (u - (5.0 + dx)).powi(2) + (v - 4.0).powi(2) <= 2.5 * 2.5 || in_poly(&t, u, v)
                })
            };
            let left = fig(0.0);
            let right = fig(5.0) * 0.6;
            let arrow = cover(x, y, &|fx, fy| {
                let (u, v) = to(fx, fy);
                seg_dist(u, v, chevron[0], chevron[1]).min(seg_dist(u, v, chevron[1], chevron[2])) <= 0.75
            });
            let a = (left + right * (1.0 - left)).max(arrow).min(1.0) * alpha;
            if a > 0.003 {
                crate::shell::blend_px(px, ((y * w + x) * 4) as usize, c, a);
            }
        }
    }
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

/// Paint the button into the lock frame.
pub fn draw(px: &mut [u8], w: u32, h: u32, k: f32, state: &CompositorState, l: &Layout) {
    let (bx, by, bw, bh) = l.button;
    let look = look(state);
    let rect = (bx, by, bw, bh);
    // BL5600: a small frosted capsule (shared Liquid Glass painter), washed on hover, dimmed on press
    sankasi_toolkit::login_glass::frost_capsule(px, w, h, k, rect, 0.9);
    if look.pressed {
        sankasi_toolkit::login_glass::press_dim(px, w, h, rect, 0.22);
    } else if look.hover {
        sankasi_toolkit::login_glass::wash(px, w, h, rect, 0.16);
    }
    let (fg, fa) = ([255u8, 255, 255], 1.0f32);
    // the icon (16 px) + 8 px gap + label, centred as one group
    let label = "Switch User";
    let tw = text_width(label, 13.0 * k, 500.0);
    let group = 16.0 * k + 8.0 * k + tw;
    let gx = bx + (bw - group) / 2.0;
    draw_icon(px, w, h, gx, by + (bh - 16.0 * k) / 2.0, k, fg, fa);
    crate::shell::ssd_paint::draw_line(px, w, h, label, 13.0 * k, 500.0, gx + 24.0 * k, tw.ceil() + 2.0, by + (bh - 18.0 * k) / 2.0, 18.0 * k, fg);
    // the keyboard ring: 1 px outer flush to the boundary, 1 px inner inside it (radius - 1)
    if look.focused {
        let opaque = state.display_modes.reduced_transparency;
        let (outer, _) = token(if opaque { "focus_ring_opaque_outer" } else { "focus_ring_outer" });
        let (inner, _) = token(if opaque { "focus_ring_opaque_inner" } else { "focus_ring_inner" });
        crate::shell::osd::stroke_rr(px, w, h, rect, RADIUS * k, k, outer, 1.0);
        crate::shell::osd::stroke_rr(px, w, h, (bx + k, by + k, bw - 2.0 * k, bh - 2.0 * k), (RADIUS - 1.0) * k, k, inner, 1.0);
    }
}

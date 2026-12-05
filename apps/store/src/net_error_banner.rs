//! BL3049: inline network-error retry banner at the top of the browse view.
//!
//! Height 48 px, `surface.elevated` background (mapped to `panel` token), `error` icon (20 px)
//! in `danger` token, message in `body` 13/18 `text_primary`, Retry button in `text_action`
//! (mapped to `accent`). Banner slides down from the top edge over `base` (220 ms) standard
//! ease per look-and-feel.md §9; dismiss on success uses reverse at `instant` (80 ms).

use std::time::{Duration, Instant};

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Banner height in logical pixels.
pub const BANNER_H: i32 = 48;
/// Error icon size in logical pixels.
pub const ICON_SIZE: i32 = 20;
/// Slide-in duration: `base` token from look-and-feel.md §9.
pub const SLIDE_IN_MS: u64 = 220;
/// Dismiss duration: `instant` token from look-and-feel.md §9.
pub const DISMISS_MS: u64 = 80;
/// Retry button width.
pub const RETRY_W: i32 = 72;
/// Retry button height.
pub const RETRY_H: i32 = 28;

/// Animation state for the network-error retry banner.
#[derive(Clone, Debug)]
pub struct BannerAnim {
    /// When the current animation phase started.
    pub since: Option<Instant>,
    /// Whether the banner is currently showing (true) or dismissing (false).
    pub showing: bool,
    /// Current vertical offset in logical pixels (0 = fully visible, BANNER_H = fully hidden).
    pub offset: f32,
}

impl Default for BannerAnim {
    fn default() -> Self {
        Self { since: None, showing: false, offset: BANNER_H as f32 }
    }
}

impl BannerAnim {
    /// Start the slide-in animation.
    pub fn begin_show(&mut self, now: Instant) {
        if !self.showing && self.since.is_none() {
            self.showing = true;
            self.since = Some(now);
            self.offset = BANNER_H as f32;
        } else if !self.showing {
            // Was dismissing; reverse to showing.
            self.showing = true;
            self.since = Some(now);
        }
    }

    /// Start the dismiss animation.
    pub fn begin_dismiss(&mut self, now: Instant) {
        if self.showing {
            self.showing = false;
            self.since = Some(now);
        }
    }

    /// Advance the animation to `now`. Returns true if still animating.
    pub fn tick(&mut self, now: Instant, reduce_motion: bool) -> bool {
        let Some(start) = self.since else { return false };
        if reduce_motion {
            self.offset = if self.showing { 0.0 } else { BANNER_H as f32 };
            if !self.showing {
                self.since = None;
            }
            return false;
        }
        let elapsed = now.saturating_duration_since(start);
        if self.showing {
            let dur = Duration::from_millis(SLIDE_IN_MS);
            if elapsed >= dur {
                self.offset = 0.0;
                self.since = None;
                false
            } else {
                let t = elapsed.as_secs_f64() / dur.as_secs_f64();
                // Standard ease: cubic-bezier(0.2, 0.8, 0.2, 1) approximated as ease-out.
                let e = sankasi_motion::registry().curve("standard").eval(t.clamp(0.0, 1.0)) as f32;
                self.offset = BANNER_H as f32 * (1.0 - e);
                true
            }
        } else {
            let dur = Duration::from_millis(DISMISS_MS);
            if elapsed >= dur {
                self.offset = BANNER_H as f32;
                self.since = None;
                false
            } else {
                let t = elapsed.as_secs_f64() / dur.as_secs_f64();
                let e = sankasi_motion::registry().curve("standard").eval(t.clamp(0.0, 1.0)) as f32;
                self.offset = BANNER_H as f32 * e;
                true
            }
        }
    }

    /// Whether the banner is currently visible (fully or partially), or starting to show.
    pub fn is_visible(&self) -> bool {
        self.showing || self.offset < BANNER_H as f32
    }
}

/// Draw the network-error retry banner. `content_x` is the left edge of the main content area
/// (right of the sidebar), `width` is the full window width. Returns the y-offset applied
/// (0 when fully visible).
pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    content_x: i32,
    width: u32,
    anim: &BannerAnim,
    message: &str,
) -> i32 {
    if !anim.is_visible() {
        return BANNER_H;
    }
    let y_off = anim.offset.round() as i32;
    let y = -BANNER_H + y_off;
    let w = width as i32 - content_x;

    // Background: surface.elevated → panel token.
    let bg = theme.token("panel").unwrap_or(sankasi_toolkit::controls::raised(theme));
    crate::design::blend_rounded(buf, content_x, y, w, BANNER_H, 0.0, bg, 1.0);

    // Bottom border: 1 px divider.
    let line = theme.line;
    buf.fill_rect(content_x, y + BANNER_H - 1, w as u32, 1, line);

    // Error icon: ⚠ glyph in danger colour, 20 px.
    let danger = theme.token("danger").unwrap_or([0xCC, 0x44, 0x44]);
    let icon_x = content_x + 16;
    let icon_y = y + (BANNER_H - ICON_SIZE) / 2;
    // Draw a simple triangle warning glyph.
    let asc = font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(
        buf, font, icon_x, icon_y + asc + 2, "⚠", danger,
    );

    // Message: body 13/18 text_primary.
    let fg = theme.fg;
    let msg_x = icon_x + ICON_SIZE + 12;
    let msg_y = y + (BANNER_H - 18) / 2;
    sankasi_toolkit::text::draw_text_baseline(buf, font, msg_x, msg_y + asc, message, fg);

    // Retry button: right-aligned, accent background, accent_fg text.
    let btn_x = content_x + w - RETRY_W - 16;
    let btn_y = y + (BANNER_H - RETRY_H) / 2;
    let accent = theme.accent;
    let accent_fg = theme.accent_fg;
    crate::design::button_themed(buf, theme, font, btn_x, btn_y, RETRY_W, RETRY_H, "Retry", accent, accent_fg);

    y_off
}

/// The retry button's hit rectangle, accounting for the current animation offset.
pub fn retry_hit_rect(content_x: i32, width: u32, anim: &BannerAnim) -> Option<(i32, i32, i32, i32)> {
    if !anim.is_visible() {
        return None;
    }
    let y_off = anim.offset.round() as i32;
    let y = -BANNER_H + y_off;
    let w = width as i32 - content_x;
    let btn_x = content_x + w - RETRY_W - 16;
    let btn_y = y + (BANNER_H - RETRY_H) / 2;
    Some((btn_x, btn_y, RETRY_W, RETRY_H))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl3049_banner_height_is_48px() {
        assert_eq!(BANNER_H, 48);
    }

    #[test]
    fn bl3049_icon_size_is_20px() {
        assert_eq!(ICON_SIZE, 20);
    }

    #[test]
    fn bl3049_slide_in_is_base_token_220ms() {
        assert_eq!(SLIDE_IN_MS, 220, "look-and-feel.md §9: base = 220 ms");
    }

    #[test]
    fn bl3049_dismiss_is_instant_token_80ms() {
        assert_eq!(DISMISS_MS, 80, "look-and-feel.md §9: instant = 80 ms");
    }

    #[test]
    fn bl3049_anim_starts_hidden_and_slides_in() {
        let mut a = BannerAnim::default();
        assert!(!a.is_visible(), "initially hidden");
        let t0 = Instant::now();
        a.begin_show(t0);
        assert!(a.is_visible(), "visible after begin_show");
        assert!(a.tick(t0, false), "animating at start");
        // After full duration, fully visible and no longer animating.
        let t_end = t0 + Duration::from_millis(SLIDE_IN_MS);
        assert!(!a.tick(t_end, false), "done animating");
        assert_eq!(a.offset, 0.0, "fully visible");
    }

    #[test]
    fn bl3049_anim_dismisses_at_instant_speed() {
        let mut a = BannerAnim::default();
        let t0 = Instant::now();
        a.begin_show(t0);
        let t_shown = t0 + Duration::from_millis(SLIDE_IN_MS);
        a.tick(t_shown, false);
        assert_eq!(a.offset, 0.0);
        a.begin_dismiss(t_shown);
        let t_done = t_shown + Duration::from_millis(DISMISS_MS);
        assert!(!a.tick(t_done, false), "dismiss complete");
        assert!(!a.is_visible(), "hidden after dismiss");
    }

    #[test]
    fn bl3049_reduce_motion_skips_animation() {
        let mut a = BannerAnim::default();
        let t0 = Instant::now();
        a.begin_show(t0);
        assert!(!a.tick(t0, true), "no animation under reduce motion");
        assert_eq!(a.offset, 0.0, "instantly visible");
    }

    #[test]
    fn bl3049_retry_hit_rect_is_none_when_hidden() {
        let a = BannerAnim::default();
        assert!(retry_hit_rect(200, 1200, &a).is_none());
    }

    #[test]
    fn bl3049_retry_hit_rect_present_when_visible() {
        let mut a = BannerAnim::default();
        a.begin_show(Instant::now());
        a.tick(Instant::now() + Duration::from_millis(SLIDE_IN_MS), true);
        let r = retry_hit_rect(200, 1200, &a).expect("visible");
        assert_eq!(r.2, RETRY_W);
        assert_eq!(r.3, RETRY_H);
        assert!(r.0 > 200, "button is in the content area");
    }
}
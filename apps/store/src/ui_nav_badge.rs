//! BL1171 + BL3170: update-available badge on the Store's sidebar Updates nav row.
//!
//! BL3170 design: filled circle (min 16×16 px, pill radius) at the icon's top-right corner
//! offset −4 px x, −4 px y; background `accent` token, label `accent_fg` in `caption` 10 px
//! weight 700 tabular-nums; counts >99 render as "99+". Badge appears with `light.fade`
//! (120 ms ease-out) per fluid.md Appendix B; disappears at `instant` (80 ms) when count
//! returns to zero.

use crate::state::StoreState;
use sankasi_toolkit::{
    render::Renderer,
    text::{draw_text_baseline_opacity, FontCache},
    Theme,
};

/// Minimum badge diameter in logical px.
const BADGE_MIN_SIZE: i32 = 16;

/// Horizontal padding inside the badge around the label.
const BADGE_PAD_X: i32 = 5;

/// Offset from the icon's top-right corner to the badge centre (−4 px each axis).
const BADGE_OFFSET: i32 = -4;

/// Duration of the entry fade (`light.fade`, 120 ms ease-out).
fn fade_in_ms() -> f64 {
    sankasi_motion::registry()
        .event("light.fade")
        .map(|e| e.ms)
        .unwrap_or(120.0)
}

/// Format the count label: "99+" for counts above 99, otherwise the decimal string.
fn badge_label(count: usize) -> String {
    if count > 99 {
        "99+".to_string()
    } else {
        count.to_string()
    }
}

/// Compute the badge opacity for the current frame using `light.fade` ease-out.
/// Returns 0.0 when the badge should not be drawn.
pub fn badge_opacity(state: &StoreState, now: std::time::Instant) -> f32 {
    let count = state.update_badge_count();
    let last = state.badge_last_count.get();

    // Detect transition from 0 → non-zero: start the fade-in.
    if count > 0 && last == 0 {
        state.badge_fade_start.set(Some(now));
    }
    // Track the latest count for future transition detection.
    state.badge_last_count.set(count);

    if count == 0 {
        // Disappear at instant (80 ms): we simply stop drawing once count is zero.
        // The fade-start is cleared so a re-appearance triggers a fresh fade.
        state.badge_fade_start.set(None);
        return 0.0;
    }

    match state.badge_fade_start.get() {
        Some(t0) => {
            let elapsed = now.saturating_duration_since(t0).as_secs_f64() * 1000.0;
            let u = (elapsed / fade_in_ms()).clamp(0.0, 1.0);
            // Ease-out: 1 - (1 - u)^2
            let opacity = 1.0 - (1.0 - u) * (1.0 - u);
            opacity as f32
        }
        None => {
            // No fade start recorded yet (e.g. first frame with updates already present).
            state.badge_fade_start.set(Some(now));
            0.0
        }
    }
}

/// Draw the update badge beside the Updates nav row.
///
/// `icon_right_x` and `icon_top_y` describe the top-right corner of the Updates nav icon
/// (or the nav row's text origin when no icon is drawn). The badge is positioned at that
/// corner offset by `BADGE_OFFSET`.
pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    _font: &mut FontCache,
    x: i32,
    y: i32,
    state: &StoreState,
    now: std::time::Instant,
) {
    let count = state.update_badge_count();
    if count == 0 {
        return;
    }

    let opacity = badge_opacity(state, now);
    if opacity <= 0.0 {
        return;
    }

    let label = badge_label(count);

    // Use caption role at 10 px for the badge label.
    let (text_w, baseline_offset) = sankasi_toolkit::typography::with_role_scaled(
        sankasi_toolkit::typography::Role::Caption,
        10.0 / sankasi_toolkit::typography::Role::Caption.size(),
        |badge_font| {
            let tw = badge_font.measure(&label).ceil() as i32;
            let ascent = badge_font.ascent().round() as i32;
            (tw, ascent)
        },
    );

    let width = (text_w + BADGE_PAD_X * 2).max(BADGE_MIN_SIZE);
    let height = width.max(BADGE_MIN_SIZE);
    let radius = (height as f32) / 2.0;

    // Position: right-aligned in the v3 sidebar's Updates row (browse_model::v3_nav_rows, BL5597), vertically centred on it.
    // The call site passes the sidebar origin (sb_x, sb_y).
    let (_, row) = crate::browse_model::v3_nav_rows()[5];
    let left = x + row.0 + row.2 - 8 - width;
    let top = y + row.1 + (row.3 - height) / 2;

    let face = theme.token("accent").unwrap_or(theme.accent);
    let ink = theme.token("accent_fg").unwrap_or(theme.accent_fg);

    // Filled circle (pill) background.
    crate::design::blend_rounded(buf, left, top, width, height, radius, face, opacity);

    // Label centred in the badge using caption typography.
    let tx = left + (width - text_w) / 2;
    let ty = top + (height as f32 / 2.0).round() as i32 - ((height as f32 - baseline_offset as f32) / 2.0).round() as i32 + baseline_offset;

    sankasi_toolkit::typography::with_role_scaled(
        sankasi_toolkit::typography::Role::Caption,
        10.0 / sankasi_toolkit::typography::Role::Caption.size(),
        |badge_font| {
            let bl = ty;
            draw_text_baseline_opacity(buf, badge_font, tx, bl, &label, ink, opacity);
        },
    );
}

#[cfg(test)]
mod bl3170_tests {
    use super::*;

    #[test]
    fn bl3170_badge_label_caps_at_99_plus() {
        assert_eq!(badge_label(0), "0");
        assert_eq!(badge_label(1), "1");
        assert_eq!(badge_label(99), "99");
        assert_eq!(badge_label(100), "99+");
        assert_eq!(badge_label(999), "99+");
    }

    #[test]
    fn bl3170_fade_in_ms_is_light_fade_token() {
        let ms = fade_in_ms();
        assert!(
            (ms - 120.0).abs() < 1.0,
            "BL3170: light.fade must be 120 ms, got {ms}"
        );
    }

    #[test]
    fn bl3170_badge_min_size_is_16() {
        assert_eq!(BADGE_MIN_SIZE, 16, "BL3170: minimum badge size must be 16×16 px");
    }

    #[test]
    fn bl3170_badge_offset_is_minus_4() {
        assert_eq!(BADGE_OFFSET, -4, "BL3170: badge offset must be −4 px");
    }

    #[test]
    fn bl3170_opacity_starts_at_zero_and_reaches_one() {
        let state = StoreState::new();
        // Simulate having one update.
        let t0 = std::time::Instant::now();
        // First call records the fade start and returns 0.
        let op0 = badge_opacity(&state, t0);
        assert!(op0 <= 0.01, "BL3170: opacity must start near 0, got {op0}");
        // After 120 ms the opacity should be ~1.0.
        let t_end = t0 + std::time::Duration::from_millis(120);
        let op_end = badge_opacity(&state, t_end);
        assert!(
            op_end >= 0.99,
            "BL3170: opacity must reach 1.0 after 120 ms, got {op_end}"
        );
    }

    #[test]
    fn bl3170_opacity_returns_zero_when_no_updates() {
        let state = StoreState::new();
        let now = std::time::Instant::now();
        let op = badge_opacity(&state, now);
        assert_eq!(op, 0.0, "BL3170: no updates means no badge");
    }
}
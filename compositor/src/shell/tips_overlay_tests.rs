//! BL2619: tests for the first-boot tips overlay.

use super::*;
use std::time::{Duration, Instant};

#[test]
fn bl2619_layout_positions_overlay_16px_from_bottom_right_at_280px_wide() {
    let (ox, oy, ow, oh) = layout(1920, 1080, 1);
    assert_eq!(ow, WIDTH, "BL2619: overlay must be 280 px wide");
    assert_eq!(ox, 1920 - WIDTH - CORNER_OFFSET, "BL2619: 16 px from right edge");
    // y should place it 16 px from bottom
    assert!(oy + oh <= 1080 - CORNER_OFFSET, "BL2619: must be within 16 px of bottom");
    assert!(oy > 0, "BL2619: overlay must not go off top");
}

#[test]
fn bl2619_layout_scales_with_output_scale() {
    let (_, _, ow1, _) = layout(1920, 1080, 1);
    let (_, _, ow2, _) = layout(3840, 2160, 2);
    assert_eq!(ow2, ow1 * 2, "BL2619: overlay width must scale 2× at scale 2");
}

#[test]
fn bl2619_show_sets_shown_at_and_dismiss_clears_it() {
    let mut tips = TipsOverlay::default();
    assert!(!tips.is_visible());
    tips.show();
    assert!(tips.is_visible());
    assert!(tips.shown_at.is_some());
    tips.dismiss();
    assert!(!tips.is_visible());
    assert!(tips.shown_at.is_none());
}

#[test]
fn bl2619_auto_dismiss_after_8_seconds() {
    let mut tips = TipsOverlay::default();
    tips.shown_at = Some(Instant::now() - Duration::from_secs(9));
    assert!(tips.check_auto_dismiss(), "BL2619: must auto-dismiss after 8 s");
    assert!(!tips.is_visible());
}

#[test]
fn bl2619_no_auto_dismiss_before_8_seconds() {
    let mut tips = TipsOverlay::default();
    tips.shown_at = Some(Instant::now() - Duration::from_secs(7));
    assert!(!tips.check_auto_dismiss(), "BL2619: must not dismiss before 8 s");
    assert!(tips.is_visible());
}

#[test]
fn bl2619_toggle_dont_show_flips_checkbox() {
    let mut tips = TipsOverlay::default();
    assert!(!tips.dont_show_again);
    tips.toggle_dont_show();
    assert!(tips.dont_show_again);
    tips.toggle_dont_show();
    assert!(!tips.dont_show_again);
}

#[test]
fn bl2619_hit_test_checkbox_at_bottom_of_overlay() {
    let (ox, oy, _ow, oh) = layout(1920, 1080, 1);
    // Checkbox is near the bottom-left of the overlay.
    let cb_x = ox as f64 + PAD as f64 + 7.0;
    let cb_y = oy as f64 + oh as f64 - (PAD as f64 + 10.0);
    assert_eq!(
        hit_test(1920, 1080, 1, cb_x, cb_y),
        Some(HitAction::Checkbox),
        "BL2619: click on checkbox area must return Checkbox"
    );
}

#[test]
fn bl2619_hit_test_inside_overlay_returns_dismiss() {
    let (ox, oy, _ow, _oh) = layout(1920, 1080, 1);
    // Click in the middle of the overlay (not on checkbox).
    let mid_x = ox as f64 + 100.0;
    let mid_y = oy as f64 + 40.0;
    assert_eq!(
        hit_test(1920, 1080, 1, mid_x, mid_y),
        Some(HitAction::Dismiss),
        "BL2619: click inside overlay must return Dismiss"
    );
}

#[test]
fn bl2619_hit_test_outside_overlay_returns_none() {
    assert_eq!(
        hit_test(1920, 1080, 1, 100.0, 100.0),
        None,
        "BL2619: click outside overlay must return None"
    );
}

#[test]
fn bl2619_shortcuts_list_has_three_entries() {
    assert_eq!(SHORTCUTS.len(), 3, "BL2619: must show exactly 3 shortcuts");
    assert_eq!(SHORTCUTS[0].0, "Super");
    assert_eq!(SHORTCUTS[1].0, "Super+D");
    assert_eq!(SHORTCUTS[2].0, "Super+Tab");
}

#[test]
fn bl2619_draw_does_not_panic_when_visible() {
    use crate::state::CompositorState;
    let mut state = CompositorState::new_test();
    state.tips_overlay.shown_at = Some(Instant::now());
    let (w, h) = (1920u32, 1080u32);
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    draw(&mut pixels, w, h, &state, 1);
    // Verify at least some non-zero pixels were drawn in the overlay region.
    let (ox, oy, ow, oh) = layout(w, h, 1);
    let mut non_zero = 0u32;
    for py in oy..oy + oh {
        for px in ox..ox + ow {
            let idx = (py * w + px) as usize * 4;
            if idx + 3 < pixels.len() && pixels[idx + 3] > 0 {
                non_zero += 1;
            }
        }
    }
    assert!(non_zero > 100, "BL2619: draw must produce visible pixels in overlay region, got {}", non_zero);
}
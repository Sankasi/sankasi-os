//! BL1441: per-element hover tracking drives the icon-button hover fill.
use super::*;
use crate::motion::HighlightTransition;
use std::time::{Duration, Instant};

fn painted(theme: &sankasi_ui::theme::Theme, hover_anim: f64, active: bool, scale: f32) -> Pixmap {
    let mut pm = Pixmap::new((40.0 * scale) as u32, (40.0 * scale) as u32).unwrap();
    paint_icon_button_fill(&mut pm, theme, 6.0, 6.0, 28.0, 28.0, active, hover_anim, scale, ButtonKind::Status);
    pm
}

/// Simulated pointer enter/leave on one element: its own highlight transition
/// feeds the production fill painter; entering fills, leaving clears, and a
/// neighbouring element that was never entered stays unfilled.
#[test]
fn bl1441_pointer_enter_fills_only_the_hovered_element_and_leave_clears_it() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let t0 = Instant::now();
            let mut wifi = HighlightTransition::settled(false, t0);
            let mut volume = HighlightTransition::settled(false, t0);
            let idle = painted(&theme, wifi.frame_value(t0, false), false, scale);
            // BL9792 (over BL5179): the island rests flat — away from the glyph there
            // is no fill at all; the hover wash is the only rest-adjacent chrome.
            assert_eq!(idle.pixel((10.0 * scale) as u32, (20.0 * scale) as u32).unwrap().alpha(), 0, "no rest fill away from the glyph");

            wifi.retarget(true, t0, false);
            let t1 = t0 + Duration::from_secs(1);
            let enter = painted(&theme, wifi.frame_value(t1, false), false, scale);
            assert!(enter.data() != idle.data(), "pointer enter must paint a hover fill over the resting capsule");
            let other = painted(&theme, volume.frame_value(t1, false), false, scale);
            assert!(other.data() == idle.data(), "a non-hovered element must stay unfilled");
            let c = (20.0 * scale) as u32;
            assert!(enter.pixel(c, c).unwrap().alpha() > 0);

            wifi.retarget(false, t1, false);
            let leave = painted(&theme, wifi.frame_value(t1 + Duration::from_secs(1), false), false, scale);
            assert!(leave.data() == idle.data(), "pointer leave must clear the fill");

            let active = painted(&theme, 1.0, true, scale);
            assert!(active.data() != enter.data(), "active fill differs from hover fill");
        }
    }
}

//! BL1441: per-element hover tracking drives the icon-button hover fill.
use super::*;
use crate::motion::HighlightTransition;
use std::time::{Duration, Instant};

fn painted(theme: &sankasi_ui::theme::Theme, hover_anim: f64, active: bool, scale: f32) -> Pixmap {
    let mut pm = Pixmap::new((40.0 * scale) as u32, (40.0 * scale) as u32).unwrap();
    paint_icon_button_fill(&mut pm, theme, 6.0, 6.0, 28.0, 28.0, active, hover_anim, scale);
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
            assert!(idle.data().chunks_exact(4).all(|p| p[3] == 0), "no fill before pointer enters");

            wifi.retarget(true, t0, false);
            let t1 = t0 + Duration::from_secs(1);
            let enter = painted(&theme, wifi.frame_value(t1, false), false, scale);
            assert!(enter.data().chunks_exact(4).any(|p| p[3] > 0), "pointer enter must paint a hover fill");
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

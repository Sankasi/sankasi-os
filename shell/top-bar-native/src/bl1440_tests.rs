/// BL1440: app-icon active indicator dot vertical position must be ph - 4.0;
/// verify dot sits 2 px above bottom edge with 2 px radius. Headless test
/// calls focus_dot and asserts the returned y-coordinate equals bar_h - 4.0
/// and the radius is 2.0 (diameter 4 px), matching spec §Top Bar.
use super::*;
use crate::bar::BAR_HEIGHT;

#[test]
fn bl1440_focus_dot_centre_is_bar_height_minus_4() {
 let bar_h = BAR_HEIGHT as f32;
 let (_cx, cy, _r) = focus_dot(100.0, 28.0, bar_h);
 assert_eq!(
 cy, bar_h - 4.0,
 "BL1440: dot centre y must be bar_h - 4.0 = {}, got {}",
 bar_h - 4.0, cy
 );
}

#[test]
fn bl1440_focus_dot_radius_is_2px() {
 let (_cx, _cy, r) = focus_dot(100.0, 28.0, BAR_HEIGHT as f32);
 assert_eq!(
 r, 2.0,
 "BL1440: dot radius must be 2.0 px (4 px diameter), got {}", r
 );
}

#[test]
fn bl1440_focus_dot_bottom_edge_is_2px_above_bar_bottom() {
 let bar_h = BAR_HEIGHT as f32;
 let (_cx, cy, r) = focus_dot(100.0, 28.0, bar_h);
 let bottom_edge = cy + r;
 let expected_bottom = bar_h - 2.0;
 assert_eq!(
 bottom_edge, expected_bottom,
 "BL1440: dot bottom edge must be 2 px above bar bottom \
 ({} - 2 = {}), got {}",
 bar_h, expected_bottom, bottom_edge
 );
}

#[test]
fn bl1440_focus_dot_stays_inside_bar_at_all_scales() {
 // Verify the dot never extends below the bar boundary regardless
 // of the bar height passed in (covers scale-independent logic).
 for bar_h in [28.0_f32, 35.0, 42.0, 56.0] {
 let (_cx, cy, r) = focus_dot(50.0, 28.0, bar_h);
 assert!(
 cy + r <= bar_h,
 "BL1440: dot bottom edge ({}) must not exceed bar height ({})",
 cy + r, bar_h
 );
 assert!(
 cy - r >= 0.0,
 "BL1440: dot top edge ({}) must not go above bar top",
 cy - r
 );
 }
}
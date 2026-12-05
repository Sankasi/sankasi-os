//! BL3240 / BL3241: XWayland on more than one output. X11 has one screen, so Xwayland has one client scale; it follows the output the X11 windows
//! the user is working with are on (the focused one's, else the one holding most of them), not the densest output anywhere, so a 2x laptop panel
//! does not double every X11 app on a 1x monitor. The DPI told to X11 toolkits (Xft/DPI, 96 per scale step) follows the same scale.
//! Popups (override-redirect menus, tooltips, drop-downs) are placed by the X11 client in X pixels from the parent's X position; the compositor
//! maps them to logical coordinates with the same scale, so a popup sits at the parent's logical position plus its offset divided by the scale. A
//! press outside every X11 window dismisses the popups that stay open (the toolkit never hears a click on a Wayland surface or the desktop).
//! Needs real hardware: a mixed-DPI pair of physical displays (this is verified headless with a 2x virtual output and a real Xwayland).
use crate::state::{Rect, WindowId};

/// The X11 client scale: the scale (ceiling of the exact one) of the output the focused X11 window is on; with none focused, of the output that
/// holds most X11 windows (ties: the denser); with no X11 window, the densest output (what a window opened next would need).
/// `scales`: each output's exact scale by index; `windows`: the output index of each mapped managed X11 window; `active`: the focused one's.
pub fn scale_for(scales: &[f64], windows: &[usize], active: Option<usize>) -> u32 {
    let step = |i: usize| scales.get(i).copied().unwrap_or(1.0).ceil().max(1.0) as u32;
    if let Some(i) = active {
        return step(i);
    }
    if windows.is_empty() {
        return (0..scales.len()).map(step).max().unwrap_or(1);
    }
    let mut count = vec![0usize; scales.len().max(1)];
    for &w in windows {
        if let Some(c) = count.get_mut(w) {
            *c += 1;
        }
    }
    let best = count.iter().copied().max().unwrap_or(0);
    (0..count.len()).filter(|&i| count[i] == best).map(step).max().unwrap_or(1)
}

/// The DPI X11 toolkits are told for a scale.
pub fn dpi_for(scale: u32) -> u32 {
    96 * scale.max(1)
}

/// An X11 position (pixels) as a logical one.
pub fn to_logical(px: (i32, i32), scale: u32) -> (i32, i32) {
    let s = scale.max(1) as i32;
    (px.0.div_euclid(s), px.1.div_euclid(s))
}

/// Where a popup sits in logical space: its parent's logical origin plus the offset the X11 client gave it from the parent (both in X pixels)
/// over the scale. This is also where smithay's own conversion puts it when the parent is at its configured place.
pub fn popup_origin(parent_x11: (i32, i32), popup_x11: (i32, i32), parent_logical: (i32, i32), scale: u32) -> (i32, i32) {
    let off = to_logical((popup_x11.0 - parent_x11.0, popup_x11.1 - parent_x11.1), scale);
    (parent_logical.0 + off.0, parent_logical.1 + off.1)
}

/// The popups a press at `at` dismisses: when it lands on none of the X11 windows (`all`, the popups included), every popup in `popups`; a press
/// on an X11 window is the toolkit's own to handle (it sees it, and closes its popup itself).
pub fn dismissed_by_press(popups: &[WindowId], all: &[(WindowId, Rect)], at: (f64, f64)) -> Vec<WindowId> {
    let inside = |r: &Rect| {
        at.0 >= r.x as f64 && at.0 < r.x as f64 + r.width as f64 && at.1 >= r.y as f64 && at.1 < r.y as f64 + r.height as f64
    };
    if all.iter().any(|(_, r)| inside(r)) {
        return Vec::new();
    }
    popups.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_focused_x11_windows_output_decides_the_scale() {
        let scales = [1.0, 2.0];
        assert_eq!(scale_for(&scales, &[0, 0, 1], Some(0)), 1, "focused on the 1x output: 1x even with a window on the 2x one");
        assert_eq!(scale_for(&scales, &[0, 1], Some(1)), 2);
    }

    #[test]
    fn without_a_focused_window_the_output_with_most_x11_windows_decides() {
        let scales = [1.0, 2.0];
        assert_eq!(scale_for(&scales, &[0, 0, 1], None), 1);
        assert_eq!(scale_for(&scales, &[1, 1, 0], None), 2);
        assert_eq!(scale_for(&scales, &[0, 1], None), 2, "a tie goes to the denser");
    }

    #[test]
    fn with_no_x11_window_the_densest_output_is_ready_for_the_next() {
        assert_eq!(scale_for(&[1.0, 2.0], &[], None), 2);
        assert_eq!(scale_for(&[1.0], &[], None), 1);
        assert_eq!(scale_for(&[], &[], None), 1);
    }

    #[test]
    fn a_fractional_output_rounds_up_for_the_x11_scale() {
        assert_eq!(scale_for(&[1.5], &[0], Some(0)), 2);
        assert_eq!(scale_for(&[1.25, 1.0], &[1], Some(1)), 1);
    }

    #[test]
    fn the_dpi_is_96_per_step() {
        assert_eq!((dpi_for(1), dpi_for(2), dpi_for(3)), (96, 192, 288));
    }

    #[test]
    fn a_popup_sits_at_its_parents_origin_plus_its_offset_over_the_scale() {
        // 2x: the parent is at X pixel (200, 300) = logical (100, 150); a menu 40 x 60 px below-right of it is 20 x 30 logical further
        assert_eq!(popup_origin((200, 300), (240, 360), (100, 150), 2), (120, 180));
        assert_eq!(popup_origin((200, 300), (240, 360), (200, 300), 1), (240, 360));
        // a popup above-left of the parent (a drop-up) is placed the same way
        assert_eq!(popup_origin((200, 300), (160, 240), (100, 150), 2), (80, 120));
        // a secondary output offset is part of the parent's logical origin
        assert_eq!(popup_origin((4000, 0), (4010, 20), (2000, 0), 2), (2005, 10));
    }

    #[test]
    fn a_press_outside_every_x11_window_dismisses_the_popups_and_one_inside_does_not() {
        let r = |x, y, w, h| Rect { x, y, width: w, height: h };
        let all = [(WindowId(1), r(0, 0, 400, 300)), (WindowId(2), r(100, 100, 80, 120))];
        assert_eq!(dismissed_by_press(&[WindowId(2)], &all, (900.0, 700.0)), vec![WindowId(2)]);
        assert!(dismissed_by_press(&[WindowId(2)], &all, (350.0, 250.0)).is_empty(), "on the parent: the toolkit handles it");
        assert!(dismissed_by_press(&[WindowId(2)], &all, (120.0, 150.0)).is_empty(), "on the popup itself");
        assert!(dismissed_by_press(&[], &all, (900.0, 700.0)).is_empty(), "no popup, nothing to dismiss");
    }
}

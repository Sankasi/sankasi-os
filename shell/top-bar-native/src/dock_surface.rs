//! BL10123: bottom Dock surface geometry shared by the layer-shell client.
//! Rendering and input stay in the Dock client; this module is deliberately
//! Wayland-free so geometry is testable without a compositor.

pub const DEFAULT_ICON: u32 = 48;
pub const MIN_ICON: u32 = 32;
pub const MAX_ICON: u32 = 72;
pub const GAP: u32 = 8;
pub const BOTTOM_MARGIN: u32 = 12;
pub const PILL_RADIUS: u32 = 18;

pub fn icon_size(requested: u32) -> u32 { requested.clamp(MIN_ICON, MAX_ICON) }

/// Returns (x, y, width, height) in logical pixels for the centered pill.
pub fn pill_rect(output_w: u32, output_h: u32, icons: usize, requested: u32) -> (i32, i32, u32, u32) {
    let icon = icon_size(requested);
    let count = icons.max(1) as u32;
    let width = count * icon + count.saturating_sub(1) * GAP + 24;
    let height = icon + 24;
    (((output_w.saturating_sub(width)) / 2) as i32,
     output_h.saturating_sub(BOTTOM_MARGIN + height) as i32,
     width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_is_centered_and_clamped() {
        let r = pill_rect(2880, 1800, 7, 48);
        assert_eq!(r, (1204, 1716, 376, 72));
        assert_eq!(icon_size(1), MIN_ICON);
        assert_eq!(icon_size(999), MAX_ICON);
    }

    #[test]
    fn dock_has_no_auto_hide_geometry() {
        assert!(BOTTOM_MARGIN > 0);
        assert_eq!(DEFAULT_ICON, 48);
    }
}

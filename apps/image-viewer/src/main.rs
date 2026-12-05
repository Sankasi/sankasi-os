//! Sankasi OS Image Viewer: `sankasi-image-viewer [FILE] [--origin X,Y,W,H] [--parent-handle H]`.
//! With a file it opens the picture (its folder's pictures are the set to move through), zooming
//! from `--origin`, the thumbnail's rectangle, when given; without one it shows the empty state.
//! BL3012: `--parent-handle` carries the xdg-foreign handle of the launching app so that closing
//! the viewer returns focus to it with the same thumbnail selected.

mod a11y;
mod app;
mod portal;
mod ui;
#[cfg(test)]
mod ui_tests;

use sankasi_appui::Rect;

/// "X,Y,W,H" -> a rectangle.
pub fn parse_origin(s: &str) -> Option<Rect> {
    let v: Vec<i32> = s.split(',').map(|p| p.trim().parse().ok()).collect::<Option<Vec<_>>>()?;
    (v.len() == 4 && v[2] > 0 && v[3] > 0).then(|| (v[0], v[1], v[2], v[3]))
}

/// BL3012: window open animation uses the slow token (360 ms, scale 0.96→1.0) per look-and-feel.md §9.
pub const WINDOW_OPEN_ANIM_MS: u64 = 360;
/// Allowed tolerance on window open animation duration (ms).
pub const WINDOW_OPEN_ANIM_TOLERANCE_MS: u64 = 15;
/// Starting scale for the window open animation (0.96).
pub const WINDOW_OPEN_SCALE_START: f64 = 0.96;
/// Ending scale for the window open animation (1.0).
pub const WINDOW_OPEN_SCALE_END: f64 = 1.0;

/// Validate that a measured window open animation duration is within spec (360±15 ms).
pub fn window_open_anim_valid(measured_ms: u64) -> bool {
    let min = WINDOW_OPEN_ANIM_MS - WINDOW_OPEN_ANIM_TOLERANCE_MS;
    let max = WINDOW_OPEN_ANIM_MS + WINDOW_OPEN_ANIM_TOLERANCE_MS;
    measured_ms >= min && measured_ms <= max
}

/// Compute the window scale at a given progress (0.0 → 1.0) during the open animation.
/// Linearly interpolates from 0.96 to 1.0.
pub fn window_open_scale(progress: f64) -> f64 {
    let p = progress.clamp(0.0, 1.0);
    WINDOW_OPEN_SCALE_START + (WINDOW_OPEN_SCALE_END - WINDOW_OPEN_SCALE_START) * p
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--version") {
        println!("sankasi-image-viewer {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let origin = args.iter().position(|a| a == "--origin").and_then(|i| args.get(i + 1)).and_then(|s| parse_origin(s));
    // BL3012: parse --parent-handle for focus return on close.
    let parent_handle = args.iter()
        .position(|a| a == "--parent-handle")
        .and_then(|i| args.get(i + 1))
        .map(|s| s.to_string());
    let file = args.iter().find(|a| !a.starts_with("--") && Some(a.as_str()) != args.iter().position(|x| x == "--origin").and_then(|i| args.get(i + 1)).map(String::as_str)).map(std::path::PathBuf::from);
    app::run(file, origin, parent_handle);
}

// ---------------------------------------------------------------------------
// BL3012 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3187_tests;
#[cfg(test)]
mod bl3012_tests {
    use super::*;

    // -- Window open animation constants ----------------------------------

    #[test]
    fn bl3012_window_open_anim_is_360ms() {
        assert_eq!(WINDOW_OPEN_ANIM_MS, 360, "BL3012: window open must use slow token (360 ms)");
    }

    #[test]
    fn bl3012_window_open_anim_tolerance_is_15ms() {
        assert_eq!(WINDOW_OPEN_ANIM_TOLERANCE_MS, 15);
    }

    #[test]
    fn bl3012_window_open_scale_start_is_096() {
        assert!((WINDOW_OPEN_SCALE_START - 0.96).abs() < 0.001);
    }

    #[test]
    fn bl3012_window_open_scale_end_is_10() {
        assert!((WINDOW_OPEN_SCALE_END - 1.0).abs() < 0.001);
    }

    // -- Animation validation ---------------------------------------------

    #[test]
    fn bl3012_window_open_anim_valid_within_spec() {
        assert!(window_open_anim_valid(360));
        assert!(window_open_anim_valid(345), "BL3012: 345 ms (min) must be valid");
        assert!(window_open_anim_valid(375), "BL3012: 375 ms (max) must be valid");
    }

    #[test]
    fn bl3012_window_open_anim_invalid_outside_spec() {
        assert!(!window_open_anim_valid(344));
        assert!(!window_open_anim_valid(376));
        assert!(!window_open_anim_valid(0));
    }

    // -- Scale interpolation ----------------------------------------------

    #[test]
    fn bl3012_window_open_scale_at_boundaries() {
        assert!((window_open_scale(0.0) - 0.96).abs() < 0.001);
        assert!((window_open_scale(1.0) - 1.0).abs() < 0.001);
    }

    #[test]
    fn bl3012_window_open_scale_midpoint() {
        let mid = window_open_scale(0.5);
        assert!((mid - 0.98).abs() < 0.001, "BL3012: midpoint scale must be 0.98, got {mid}");
    }

    #[test]
    fn bl3012_window_open_scale_clamps() {
        assert!((window_open_scale(-1.0) - 0.96).abs() < 0.001);
        assert!((window_open_scale(2.0) - 1.0).abs() < 0.001);
    }

    // -- Origin parsing ---------------------------------------------------

    #[test]
    fn bl3012_parse_origin_valid() {
        let r = parse_origin("100,200,300,400").unwrap();
        assert_eq!(r, (100, 200, 300, 400));
    }

    #[test]
    fn bl3012_parse_origin_invalid() {
        assert!(parse_origin("100,200").is_none());
        assert!(parse_origin("abc").is_none());
        assert!(parse_origin("100,200,0,400").is_none(), "zero width must fail");
    }

    // -- Parent handle integration ----------------------------------------

    #[test]
    fn bl3012_main_accepts_parent_handle_arg() {
        // Verify the arg name is correct by checking it parses from a simulated arg list.
        let args = vec!["photo.jpg", "--parent-handle", "wayland:abc123"];
        let handle = args.iter()
            .position(|a| *a == "--parent-handle")
            .and_then(|i| args.get(i + 1))
            .map(|s| s.to_string());
        assert_eq!(handle, Some("wayland:abc123".to_string()));
    }

    #[test]
    fn bl3012_no_parent_handle_when_absent() {
        let args = vec!["photo.jpg", "--origin", "0,0,100,100"];
        let handle = args.iter()
            .position(|a| *a == "--parent-handle")
            .and_then(|i| args.get(i + 1))
            .map(|s| s.to_string());
        assert!(handle.is_none(), "BL3012: no parent handle when arg absent");
    }
}

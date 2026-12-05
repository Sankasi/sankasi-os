/// BL1457: with reduced motion the shell popover has a 0 ms duration and every sampled frame,
/// from the very first one, is already at its final position (open: opaque, dy 0; close: gone).
use super::*;

const FRAME_MS: f64 = 1000.0 / 60.0;

#[test]
fn bl1457_reduced_motion_popover_first_frame_is_final_for_open_and_close() {
    assert_eq!(popover_duration_ms(true, true), 0.0, "open must take 0 ms");
    assert_eq!(popover_duration_ms(false, true), 0.0, "close must take 0 ms");
    for kind_cc in [false, true] {
        assert_eq!(popover_duration_kind(kind_cc, true, true), 0.0);
        assert_eq!(popover_duration_kind(kind_cc, false, true), 0.0);
    }
    // Frame sequence across a would-be 140 ms open: no intermediate frame ever appears.
    for i in 0..12 {
        let t = i as f64 * FRAME_MS;
        let o = popover_frame(true, t, true);
        assert!(o.done, "open frame {i} must be done");
        assert_eq!((o.opacity, o.dy_px), (1.0, 0.0), "open frame {i} must be at the final position");
        let c = popover_frame(false, t, true);
        assert!(c.done, "close frame {i} must be done");
        assert_eq!((c.opacity, c.dy_px), (0.0, -4.0), "close frame {i} must be fully gone");
    }
    // A retarget from a half-open picture also snaps to the final position.
    let half = PopoverFrame { opacity: 0.5, dy_px: -2.0, done: false };
    let f = popover_frame_from(half, true, 0.0, true);
    assert!(f.done && f.opacity == 1.0 && f.dy_px == 0.0);
}

#[test]
fn bl1457_motion_enabled_popover_still_animates_so_the_test_is_not_vacuous() {
    assert_eq!(popover_duration_ms(true, false), 140.0);
    let first = popover_frame(true, 0.0, false);
    assert!(!first.done && first.opacity < 1.0);
}

/// BL1422: popover open uses the fast 140 ms standard ease, close the instant 80 ms.
/// Frame-sequence timing measurement: sample the popover at 60 Hz frame times and
/// check when the transition completes and that it follows the standard curve.
use super::*;

const FRAME_MS: f64 = 1000.0 / 60.0;

/// Frames (at 60 Hz, starting at t=0) until the first frame reporting `done`.
fn frames_until_done(opening: bool) -> (usize, Vec<PopoverFrame>) {
    let mut seq = Vec::new();
    for i in 0..60 {
        let f = popover_frame(opening, i as f64 * FRAME_MS, false);
        seq.push(f);
        if f.done {
            return (i, seq);
        }
    }
    panic!("popover transition never completed");
}

#[test]
fn bl1422_open_completes_at_140ms_frame_close_at_80ms_frame() {
    let (open_done, open_seq) = frames_until_done(true);
    let (close_done, close_seq) = frames_until_done(false);
    // 140 / 16.667 = 8.4 -> first frame at or past 140 ms is frame 9 (150 ms).
    assert_eq!(open_done, 9, "open must finish on the first frame at/after 140 ms");
    // 80 / 16.667 = 4.8 -> first frame at or past 80 ms is frame 5 (83.3 ms).
    assert_eq!(close_done, 5, "close must finish on the first frame at/after 80 ms");
    assert!(open_done as f64 * FRAME_MS >= 140.0 && (open_done - 1) as f64 * FRAME_MS < 140.0);
    assert!(close_done as f64 * FRAME_MS >= 80.0 && (close_done - 1) as f64 * FRAME_MS < 80.0);
    // Open: opacity rises monotonically 0 -> 1 with no overshoot; close falls 1 -> 0.
    assert_eq!(open_seq[0].opacity, 0.0);
    assert_eq!(open_seq[open_done].opacity, 1.0);
    assert!(open_seq.windows(2).all(|w| w[1].opacity >= w[0].opacity && w[1].opacity <= 1.0));
    assert_eq!(close_seq[0].opacity, 1.0);
    assert_eq!(close_seq[close_done].opacity, 0.0);
    assert!(close_seq.windows(2).all(|w| w[1].opacity <= w[0].opacity && w[1].opacity >= 0.0));
    // Close is strictly shorter than open (instant < fast).
    assert!(close_done < open_done);
}

#[test]
fn bl1422_open_frames_follow_the_standard_curve() {
    let curve = sankasi_motion::registry().curve("standard");
    for i in 0..9 {
        let t = i as f64 * FRAME_MS;
        let f = popover_frame(true, t, false);
        let want = curve.eval(t / 140.0) as f32;
        assert!((f.opacity - want).abs() < 1e-6, "frame {i} at {t:.1} ms: {} vs standard {}", f.opacity, want);
    }
    for i in 0..5 {
        let t = i as f64 * FRAME_MS;
        let f = popover_frame(false, t, false);
        let want = 1.0 - curve.eval(t / 80.0) as f32;
        assert!((f.opacity - want).abs() < 1e-6, "close frame {i} at {t:.1} ms");
    }
}

/// BL1278: popover open/close animation uses fast 140 ms standard ease for open and instant 80 ms for close
/// (not a spring curve). This test asserts the motion registry durations, the standard easing curve, and
/// reduced-motion instant behaviour — real-data assertions against the motion primitives, not stubs.
#[test]
fn bl1278_popover_uses_140ms_standard_ease_open_and_80ms_close_not_spring() {
    // Duration: open is 140 ms, close is 80 ms (fast, not spring which would be longer).
    assert_eq!(popover_duration_ms(true, false), 140.0,
        "BL1278: popover open must be 140 ms standard ease");
    assert_eq!(popover_duration_ms(false, false), 80.0,
        "BL1278: popover close must be 80 ms instant");

    // Easing: open follows the standard curve monotonically with no overshoot (spring would overshoot).
    let curve = sankasi_motion::registry().curve("standard");
    for i in 0..=9 {
        let t = i as f64 * FRAME_MS;
        let f = popover_frame(true, t, false);
        let want = curve.eval(t / 140.0) as f32;
        assert!((f.opacity - want).abs() < 1e-6,
            "BL1278: open frame {i} at {t:.1} ms must follow standard curve: got {} want {}", f.opacity, want);
    }
    // No overshoot: opacity never exceeds 1.0 during open.
    for i in 0..=12 {
        let f = popover_frame(true, i as f64 * FRAME_MS, false);
        assert!(f.opacity <= 1.0 + 1e-6,
            "BL1278: open opacity must not overshoot 1.0 (spring would): frame {i} = {}", f.opacity);
    }

    // Close reverses in 80 ms using the same standard curve.
    for i in 0..=5 {
        let t = i as f64 * FRAME_MS;
        let f = popover_frame(false, t, false);
        let want = 1.0 - curve.eval(t / 80.0) as f32;
        assert!((f.opacity - want).abs() < 1e-6,
            "BL1278: close frame {i} at {t:.1} ms must follow reverse standard curve");
    }

    // Reduced motion: both open and close are instant (opacity jumps to endpoint immediately).
    let rm_open = popover_frame(true, 0.0, true);
    let rm_close = popover_frame(false, 0.0, true);
    assert_eq!(rm_open.opacity, 1.0, "BL1278: reduced motion open must be instant");
    assert_eq!(rm_close.opacity, 0.0, "BL1278: reduced motion close must be instant");
    assert!(rm_open.done, "BL1278: reduced motion open must report done immediately");
    assert!(rm_close.done, "BL1278: reduced motion close must report done immediately");
}

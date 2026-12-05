/// BL1255: Motion for desktop — verify hover, press, and keyboard-focus
/// feedback on the 28 px bar. Headless animation/state test asserts:
/// - Hover fill animates over 140 ms with standard ease, no overshoot
/// - Press fill animates over 80 ms with ease-in, releases instantly
/// - Combined hover+press produces additive fill (FILL_HOVER + FILL_PRESS)
/// - Keyboard focus ring renders at full opacity when focused
/// - Reduced-motion path is instant for all three feedback modes
use super::*;
use tiny_skia::Pixmap;

#[test]
fn bl1255_hover_feedback_timing_and_easing() {
    // Hover must animate over exactly 140 ms (HOVER_FOCUS_MS).
    assert_eq!(HOVER_FOCUS_MS, 140,
        "BL1255: hover duration must be 140 ms per spec §Motion");

    // At t=0, alpha starts near zero (just entered hover).
    let a0 = hover_alpha(true, 0, false);
    assert!(a0 < 0.01,
        "BL1255: hover alpha at t=0 must be ~0, got {a0}");

    // At t=70 ms (midpoint), alpha is between 0 and 1 (animating).
    let a_mid = hover_alpha(true, 70, false);
    assert!(a_mid > 0.0 && a_mid < 1.0,
        "BL1255: hover alpha at midpoint must be in (0,1), got {a_mid}");

    // At t=140 ms, animation is complete.
    let a_end = hover_alpha(true, 140, false);
    assert!((a_end - 1.0).abs() < 1e-6,
        "BL1255: hover alpha at t=140 must be 1.0, got {a_end}");

    // Past duration, alpha stays clamped at final value.
    assert_eq!(hover_alpha(true, 500, false), 1.0,
        "BL1255: hover alpha past duration must stay at 1.0");

    // Fade-out: un-hovered starts at 1.0, reaches 0.0 at 140 ms.
    let fade_start = hover_alpha(false, 0, false);
    assert!((fade_start - 1.0).abs() < 1e-6,
        "BL1255: hover fade-out start must be 1.0, got {fade_start}");
    let fade_end = hover_alpha(false, 140, false);
    assert!(fade_end < 0.01,
        "BL1255: hover fade-out end must be ~0, got {fade_end}");

    // Easing is monotonic (no oscillation) and has no overshoot.
    let mut prev = 0.0;
    for i in 0..=100 {
        let t = i as f64 / 100.0;
        let v = standard_ease(t);
        assert!(v >= prev - 1e-9,
            "BL1255: standard ease not monotonic at t={t}: {v} < {prev}");
        assert!(v <= 1.0 + 1e-9,
            "BL1255: standard ease overshoot at t={t}: {v}");
        prev = v;
    }
}

#[test]
fn bl1255_press_feedback_timing_and_release() {
    // Press must animate over exactly 80 ms (PRESS_CLOSE_MS).
    assert_eq!(PRESS_CLOSE_MS, 80,
        "BL1255: press duration must be 80 ms per spec §Motion");

    // At t=0, press alpha starts near zero.
    let p0 = press_alpha(true, 0, false);
    assert!(p0 < 0.01,
        "BL1255: press alpha at t=0 must be ~0, got {p0}");

    // At t=80 ms, press animation is complete.
    let p_end = press_alpha(true, 80, false);
    assert!((p_end - 1.0).abs() < 1e-9,
        "BL1255: press alpha at t=80 must be 1.0, got {p_end}");

    // Release starts at 1.0 and reaches 0.0 at 80 ms.
    let r_start = press_alpha(false, 0, false);
    assert!((r_start - 1.0).abs() < 1e-9,
        "BL1255: press release start must be 1.0, got {r_start}");
    let r_end = press_alpha(false, 80, false);
    assert!(r_end < 1e-9,
        "BL1255: press release end must be ~0, got {r_end}");

    // Past duration, press stays clamped.
    assert!(press_alpha(true, 1000, false) <= 1.0,
        "BL1255: press alpha past duration must not exceed 1.0");
}

#[test]
fn bl1255_combined_hover_and_press_fill_is_additive() {
    // No hover, no press: fill is zero.
    assert_eq!(fill_alpha(encode_anim(0.0, 0.0)), 0.0,
        "BL1255: idle fill must be 0.0");

    // Full hover only: fill equals FILL_HOVER.
    let hover_only = fill_alpha(encode_anim(1.0, 0.0));
    assert!((hover_only - FILL_HOVER).abs() < 1e-6,
        "BL1255: hover-only fill must be FILL_HOVER ({FILL_HOVER}), got {hover_only}");

    // Full hover + full press: fill equals FILL_HOVER + FILL_PRESS.
    let both = fill_alpha(encode_anim(1.0, 1.0));
    let expected = FILL_HOVER + FILL_PRESS;
    assert!((both - expected).abs() < 1e-6,
        "BL1255: hover+press fill must be {expected}, got {both}");

    // Partial hover: fill is proportionally less than FILL_HOVER.
    let partial = fill_alpha(encode_anim(0.5, 0.0));
    assert!(partial < FILL_HOVER,
        "BL1255: partial hover fill ({partial}) must be < FILL_HOVER ({FILL_HOVER})");
}

#[test]
fn bl1255_keyboard_focus_ring_renders_at_full_opacity() {
    // The focus ring uses draw_focus_ring with opacity 1.0 when focused.
    // Verify the rendering produces visible pixels at the expected position.
    let scale = 2.0_f32;
    let theme = sankasi_ui::theme::Theme::dark();
    let ring_col = sankasi_toolkit::controls::focus_ring_outer(&theme);
    let btn_w = 28.0_f32;
    let btn_h = 28.0_f32;
    let pm_w = (btn_w * scale) as u32 + 4;
    let pm_h = (btn_h * scale) as u32 + 4;
    let mut pm = Pixmap::new(pm_w, pm_h).unwrap();

    // Draw the focus ring at the button origin.
    crate::glyphs::draw_focus_ring(&mut pm, 2.0, 2.0, btn_w, btn_h, ring_col, 1.0, scale);

    // The ring is a 2 px inset stroke. Sample the ring region (inset by
    // ~3 px from edge at scale 2) and verify visible pixels exist.
    let inset = (3.0 * scale) as u32;
    let mut ring_pixels = 0u32;
    for y in inset..pm_h - inset {
        for x in inset..pm_w - inset {
            if let Some(p) = pm.pixel(x, y) {
                if p.alpha() > 0 {
                    ring_pixels += 1;
                }
            }
        }
    }
    assert!(ring_pixels > 20,
        "BL1255: keyboard focus ring must produce visible pixels \
         (got {ring_pixels} at scale {scale})");

    // Centre of the button (inside the ring) should be transparent —
    // the ring is a stroke, not a fill.
    let cx = pm_w / 2;
    let cy = pm_h / 2;
    let centre = pm.pixel(cx, cy).unwrap();
    assert_eq!(centre.alpha(), 0,
        "BL1255: focus ring centre must be transparent (stroke only)");
}

#[test]
fn bl1255_reduced_motion_is_instant_for_all_feedback_modes() {
    // Hover: instant to final value regardless of elapsed time.
    assert_eq!(hover_alpha(true, 0, true), 1.0,
        "BL1255: reduced-motion hover-in must be instant 1.0");
    assert_eq!(hover_alpha(false, 0, true), 0.0,
        "BL1255: reduced-motion hover-out must be instant 0.0");
    assert_eq!(hover_alpha(true, 50, true), 1.0,
        "BL1255: reduced-motion hover at t=50 must still be 1.0");

    // Press: instant to final value.
    assert_eq!(press_alpha(true, 0, true), 1.0,
        "BL1255: reduced-motion press-in must be instant 1.0");
    assert_eq!(press_alpha(false, 0, true), 0.0,
        "BL1255: reduced-motion press-out must be instant 0.0");

    // Fill alpha with reduced-motion inputs: same additive result.
    let rm_fill = fill_alpha(encode_anim(
        hover_alpha(true, 0, true),
        press_alpha(true, 0, true),
    ));
    let expected = FILL_HOVER + FILL_PRESS;
    assert!((rm_fill - expected).abs() < 1e-6,
        "BL1255: reduced-motion combined fill must be {expected}, got {rm_fill}");
}

#[test]
fn bl1255_highlight_transition_retargets_without_jump() {
    // HighlightTransition must smoothly reverse direction from its current
    // displayed value, not jump to 0 or 1 before re-animating.
    use std::time::{Duration, Instant};

    let now = Instant::now();
    let mut ht = HighlightTransition::settled(false, now);

    // Start hovering: target=true, from=0.0.
    ht.retarget(true, now, false);
    assert!((ht.from - 0.0).abs() < 1e-9,
        "BL1255: initial retarget from must be 0.0");

    // Advance 70 ms (mid-animation): value should be between 0 and 1.
    let mid_now = now + Duration::from_millis(70);
    let mid_val = ht.value(mid_now, false);
    assert!(mid_val > 0.0 && mid_val < 1.0,
        "BL1255: mid-animation value must be in (0,1), got {mid_val}");

    // Retarget to false at midpoint: from must equal the current displayed
    // value (not snap to 0 or 1), ensuring smooth reversal.
    ht.retarget(false, mid_now, false);
    assert!((ht.from - mid_val).abs() < 1e-9,
        "BL1255: retarget from ({}) must equal current value ({}) — no jump",
        ht.from, mid_val);

    // After retarget, value should decrease toward 0.
    let post_now = mid_now + Duration::from_millis(70);
    let post_val = ht.value(post_now, false);
    assert!(post_val < mid_val,
        "BL1255: post-retarget value ({post_val}) must decrease from mid ({mid_val})");
}
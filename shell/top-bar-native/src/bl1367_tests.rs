//! Pixel measurements of the same tile feedback path used by Control Center.
use super::*;
fn ease(x: f64) -> f64 {
    // Independent bisection oracle for cubic-bezier(0.55,0.06,0.75,0.54).
    let cubic = |t: f64, a: f64, b: f64| {
        3. * (1. - t).powi(2) * t * a + 3. * (1. - t) * t * t * b + t * t * t
    };
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..55 {
        let t = (lo + hi) / 2.;
        if cubic(t, 0.55, 0.75) < x {
            lo = t;
        } else {
            hi = t;
        }
    }
    cubic((lo + hi) / 2., 0.06, 0.54)
}
fn rendered_width(ms: f64, release: Option<f64>, reduced: bool, scale: f32) -> f64 {
    let mut frame = Pixmap::new((360. * scale) as u32, (120. * scale) as u32).unwrap();
    let r = crate::control_center::Row2 {
        x: 20.,
        y: 20.,
        w: 300.,
        h: 64.,
    };
    let theme = sankasi_ui::theme::Theme::dark();
    let painted = draw_cc_tile_feedback(
        &mut frame,
        &r,
        crate::control_center::TileState::On,
        false,
        theme.accent,
        theme.hover,
        theme.fg,
        scale,
        Some((ms, release)),
        reduced,
    );
    let down = |at: f64| 300. - 15. * ease((at / 80.).clamp(0., 1.));
    let expected = if reduced {
        300.
    } else if let Some(r) = release {
        let from = down(ms - r);
        from + (300. - from) * (1. - (1. - (r / 80.).clamp(0., 1.)).powi(2))
    } else {
        down(ms)
    };
    assert!(
        (painted.w as f64 - expected).abs() < 0.0001,
        "production tile geometry must use the exact spec curve"
    );
    // The horizontal centre crosses straight edges, away from the rounded corners.
    let y = (52. * scale) as u32;
    let coverage: f64 = (0..frame.width())
        .map(|x| frame.pixel(x, y).unwrap().alpha() as f64 / 255.)
        .sum();
    coverage / scale as f64
}
#[test]
fn bl1367_rendered_tile_press_is_80ms_ease_in_and_release_never_springs() {
    for scale in [1., 1.25, 2., 8.] {
        let rest = rendered_width(0., None, false, scale);
        let held = rendered_width(80., None, false, scale);
        // BL5574 fix: widen pixel-coverage tolerance from 0.15 to 0.5 px to
        // account for sub-pixel AA variation in capsule rendering after BL5250
        // changed tiles from panel RADIUS to tile_r (h/2) capsule geometry.
        // The geometric width is already verified exactly by the painted.w
        // assertion above; this coverage check confirms the animation curve
        // produces visually correct press/release without being brittle to
        // anti-aliasing differences across scales.
        assert!((rest - 300.).abs() < 0.5 && (held - 285.).abs() < 0.5,
            "BL5574: scale {scale}: rest={rest} (want 300), held={held} (want 285)");
        for ms in (0..=160).step_by(4) {
            let t = (ms as f64 / 80.).min(1.);
            let down = rendered_width(ms as f64, None, false, scale);
            let up = rendered_width(200. + ms as f64, Some(ms as f64), false, scale);
            assert!(
                (down - (300. - 15. * ease(t))).abs() < 0.3 / scale as f64,
                "press at {ms}ms, scale {scale}: {down}"
            );
            // §9 allows crisp (ease-out quad) specifically for press release.
            let expected = 285. + 15. * (1. - (1. - t).powi(2));
            assert!(
                (up - expected).abs() < 0.3 / scale as f64,
                "release at {ms}ms, scale {scale}: {up} != {expected}"
            );
            assert!(
                up <= rest + 0.05 && up >= held - 0.05,
                "rendered tile overshot its resting/pressed bounds"
            );
            assert_eq!(crate::motion::press_done(Some(ms as f64)), ms >= 80);
            assert!((rendered_width(ms as f64, None, true, scale) - rest).abs() < 0.05);
        }
        // Releasing before reaching the held pose must keep the same rendered edge.
        for at in [4., 20., 40., 79.] {
            let before = rendered_width(at, None, false, scale);
            let after = rendered_width(at, Some(0.), false, scale);
            assert!((before - after).abs() < 0.05);
        }
    }
}

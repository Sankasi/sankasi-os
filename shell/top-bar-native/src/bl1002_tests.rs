//! Measure committed painter output on the production press clock, not timing constants.
use super::*;
use std::time::{Duration, Instant};
fn ease(t: f64) -> f64 {
    let at = |s: f64, a: f64, b: f64| {
        3. * (1. - s).powi(2) * s * a + 3. * (1. - s) * s * s * b + s * s * s
    };
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..48 {
        let s = (lo + hi) / 2.;
        if at(s, 0.55, 0.75) < t {
            lo = s
        } else {
            hi = s
        }
    }
    at((lo + hi) / 2., 0.06, 0.54)
}
#[test]
fn bl1002_bar_and_control_centre_render_80ms_ease_in_press_frames() {
    let out = std::env::temp_dir().join("bl1002-press");
    std::fs::create_dir_all(&out).unwrap();
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        for scale in [1., 1.25, 2.] {
            let now = Instant::now();
            let mut press = crate::motion::PressTransition::new(now);
            press.retarget(true, now, false);
            let render = |press: &mut crate::motion::PressTransition, ms: u64, reduced: bool| {
                let mut pm = Pixmap::new((400. * scale) as u32, (140. * scale) as u32).unwrap();
                let alpha = press.frame_value(now + Duration::from_millis(ms), reduced);
                glyphs::draw_button_states(
                    &mut pm,
                    10.,
                    10.,
                    28.,
                    28.,
                    crate::motion::button_state(0., alpha, false),
                    theme.hover,
                    theme.accent,
                    theme.fg,
                    scale,
                );
                let r = crate::control_center::Row2 {
                    x: 70.,
                    y: 10.,
                    w: 300.,
                    h: 100.,
                };
                draw_cc_tile_feedback(
                    &mut pm,
                    &r,
                    crate::control_center::TileState::On,
                    false,
                    theme.accent,
                    theme.hover,
                    theme.fg,
                    scale,
                    Some((ms as f64, None)),
                    reduced,
                );
                pm
            };
            let mut final_press = press.clone();
            let final_pm = render(&mut final_press, 1000, false);
            let mut finished = None;
            let mut changed = 0;
            let mut previous = None;
            for ms in (0..=88).step_by(4) {
                let p = render(&mut press, ms, false);
                let alpha = p
                    .pixel((24. * scale) as u32, (24. * scale) as u32)
                    .unwrap()
                    .alpha() as f64
                    / 255.;
                assert!(
                    (alpha - ease((ms as f64 / 80.).min(1.))).abs() < 0.006,
                    "actual bar ink {alpha} at {ms}ms"
                );
                if ms == 40 {
                    assert!(
                        alpha < 0.35,
                        "ease-in must accelerate, not use standard ease-out"
                    );
                }
                let y = (60. * scale) as u32;
                let coverage: f64 = ((60. * scale) as u32..p.width())
                    .map(|x| p.pixel(x, y).unwrap().alpha() as f64 / 255.)
                    .sum();
                let expected = 300. - 15. * ease((ms as f64 / 80.).min(1.));
                assert!(
                    (coverage / scale as f64 - expected).abs() < 0.35 / scale as f64,
                    "CC painted width {coverage} at {ms}ms"
                );
                if p.data() == final_pm.data() {
                    finished.get_or_insert(ms);
                }
                if previous
                    .as_ref()
                    .is_some_and(|v: &Vec<u8>| v.as_slice() != p.data())
                {
                    changed += 1;
                }
                previous = Some(p.data().to_vec());
                if [0, 20, 40, 60, 80].contains(&ms) {
                    p.save_png(out.join(format!("native-{}-{scale}-{ms}.png", theme.dark)))
                        .unwrap();
                }
            }
            assert!((70..=90).contains(&finished.unwrap()));
            assert!(changed >= 10, "must measure at least ten changed frames");
            assert!(!press.needs_frame(false));
            let mut reduced = crate::motion::PressTransition::new(now);
            reduced.retarget(true, now, true);
            assert!(render(&mut reduced, 0, true).data() == render(&mut reduced, 80, true).data());
            assert!(!reduced.needs_frame(true));
            eprintln!(
                "BL1002_NATIVE dark={} scale={scale} finish={} changed_frames={changed}",
                theme.dark,
                finished.unwrap()
            );
        }
    }
}

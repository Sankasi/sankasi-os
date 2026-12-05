//! Real title-bar press state and rendered RGBA frames on the compositor clock.
use super::*;
use std::time::Duration;
#[test]
fn bl1002_ssd_press_reaches_the_rendered_endpoint_in_80ms() {
    let _home = crate::home_guard();
    for dark in [true, false] {
        for scale in [1, 2] {
            let clock = crate::windows::motion::freeze_clock();
            let (mut state, id) = super::tests::test_state_with_window(true);
            let look = crate::shell::SsdLook::for_windows(&crate::theme::Theme::default(), dark);
            let render = |state: &crate::state::CompositorState| {
                let ws = &state.windows[&id];
                let r = titlebar_rect(ws);
                let (w, h) = (r.width * scale, r.height * scale);
                let mut pixels = vec![0; (w * h * 4) as usize];
                crate::shell::draw_ssd_at(&mut pixels, w, h, ws, scale, (r.x, r.y), &look);
                (pixels, w, h)
            };
            crate::windows::set_pressed_button(&mut state, id, Some(2));
            let mut frames = Vec::new();
            let mut previous = None;
            let mut changed = 0;
            for ms in (0..=88).step_by(4) {
                let (p, w, h) = render(&state);
                if previous.as_ref().is_some_and(|v: &Vec<u8>| *v != p) {
                    changed += 1;
                }
                previous = Some(p.clone());
                frames.push((ms, p, w, h));
                clock.advance(Duration::from_millis(4));
            }
            // A fully held reference is independent of the claimed 80ms endpoint.
            clock.advance(Duration::from_millis(1000));
            let endpoint_pixels = render(&state).0;
            let endpoint = &endpoint_pixels;
            let finish = frames.iter().find(|f| &f.1 == endpoint).unwrap().0;
            assert!((70..=90).contains(&finish), "actual SSD finish {finish}ms");
            assert!(changed >= 10);
            // Compare the real half-time colour transformation with an independently
            // evaluated ease-in oracle, away from the glyph and rounded perimeter.
            let r = button_rects(&state.windows[&id])[2];
            let tb = titlebar_rect(&state.windows[&id]);
            let x = (r.x - tb.x + MACOS_BTN_HIT as i32 / 2 + 3) * scale as i32;
            let y = (r.y - tb.y + MACOS_BTN_HIT as i32 / 2) * scale as i32;
            let at = ((y as u32 * frames[0].2 + x as u32) * 4) as usize;
            let e = reference(0.5);
            for c in 0..3 {
                let a = frames[0].1[at + c] as f64;
                let b = endpoint[at + c] as f64;
                let actual = frames[10].1[at + c] as f64;
                assert!((actual - (a + (b - a) * e)).abs() <= 1.5);
            }
            state.display_modes.reduced_motion = true;
            crate::windows::set_pressed_button(&mut state, id, None);
            let rest = render(&state).0;
            crate::windows::set_pressed_button(&mut state, id, Some(2));
            let immediate = render(&state).0;
            clock.advance(Duration::from_millis(100));
            assert_eq!(immediate, render(&state).0);
            assert_ne!(rest, immediate);
            assert!(!press_animating(&state.windows[&id]));
            let out = std::env::temp_dir().join("bl1002-press");
            std::fs::create_dir_all(&out).unwrap();
            for (ms, p, w, h) in frames.iter().filter(|f| [0, 20, 40, 60, 80].contains(&f.0)) {
                image::save_buffer(
                    out.join(format!("ssd-{dark}-{scale}-{ms}.png")),
                    p,
                    *w,
                    *h,
                    image::ColorType::Rgba8,
                )
                .unwrap();
            }
            eprintln!(
                "BL1002_SSD dark={dark} scale={scale} finish={finish} changed_frames={changed}"
            );
        }
    }
}
fn reference(t: f64) -> f64 {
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

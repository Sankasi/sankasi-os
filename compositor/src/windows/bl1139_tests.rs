//! BL1139: first-buffer lifecycle, presentation-time sampling and real snapshot pixels.
use super::*;

fn ease(x: f64) -> f64 {
    let b = |t: f64, a: f64, c: f64| {
        3.0 * (1.0 - t).powi(2) * t * a + 3.0 * (1.0 - t) * t * t * c + t.powi(3)
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..55 {
        let t = (lo + hi) / 2.0;
        if b(t, 0.2, 0.2) < x {
            lo = t
        } else {
            hi = t
        }
    }
    b((lo + hi) / 2.0, 0.8, 1.0)
}

#[test]
fn bl1139_first_buffer_frames_scale_096_to_1_and_finish_at_360ms() {
    let _home = crate::home_guard();
    for scale in [1, 2] {
        for hz in [60u64, 120, 144] {
            let mut s = state(scale as f64);
            s.display_modes.reduced_motion = false;
            s.active_theme.motion.reduce_motion = false;
            let at = Rect {
                x: 100,
                y: 100,
                width: 600,
                height: 300,
            };
            let id = window(&mut s, 1139, at, [40, 200, 100]);
            let cb = s
                .windows
                .get_mut(&id)
                .unwrap()
                .client_pixels
                .take()
                .unwrap();
            s.motion.seen.remove(&id);
            let start = now();
            tick_at(&mut s, start);
            assert!(
                !s.motion.active.contains_key(&id),
                "no buffer, no open motion"
            );
            s.windows.get_mut(&id).unwrap().client_pixels = Some(cb);
            tick_at(&mut s, start);
            let m = s
                .motion
                .active
                .get(&id)
                .expect("first client buffer starts open")
                .clone();
            assert_eq!(m.kind, Kind::Open);
            let frame = frame_of(&s.windows[&id]);
            let icon = dock_target(&s);
            let (w, h) = (900 * scale, 600 * scale);
            // The rounded client mask excludes border pixels from the green
            // content. Measure the source contour instead of equating it with
            // the full window frame (which also contains decoration pixels).
            let source_ink: Vec<_> = (0..m.snap.width)
                .filter(|&x| {
                    let p = px(&m.snap.pixels, m.snap.width, x, m.snap.height / 2);
                    p[1] as i16 - p[0] as i16 > 100
                })
                .collect();
            let source_width = source_ink.last().unwrap() - source_ink.first().unwrap() + 1;
            let mut settled = None;
            let mut previous_width = 0;
            let mut distinct = std::collections::HashSet::new();
            for n in 0..=60 {
                let elapsed = Duration::from_nanos(n * 1_000_000_000 / hz);
                let v = sample(&m, start + elapsed, frame, icon);
                let t = elapsed.as_secs_f64() * 1000.0;
                // BL1640 (fluid.md 9-10, 12.3): the open is the standard geometry spring, not the 360 ms curve
                let e = m.drive.as_ref().expect("the open is a spring").state(m.start, start + elapsed).position;
                assert!(
                    (v.opacity - e).abs() < 1e-6,
                    "{hz}Hz at {t}ms: the spring's fade"
                );
                assert!(e <= 1.0 + 1e-9, "no overshoot for a document");
                let expected = frame.width as f64 * (0.96 + 0.04 * e);
                assert!(
                    (v.outline.w - expected).abs() < 1e-6,
                    "no overshoot or timing drift"
                );
                // The alpha-zero initial pose cannot be measured on a background.
                // Paint a diagnostic opaque copy through the actual snapshot scaler,
                // keeping geometry, client pixels, mask, bands and output scale intact.
                let mut diagnostic = v.clone();
                diagnostic.opacity = 1.0;
                let mut pixels = vec![255u8; (w * h * 4) as usize];
                draw_bands(&mut pixels, w, h, &m.snap, &diagnostic, scale);
                let row = ((v.outline.y + v.outline.h / 2.0) * scale as f64).round() as u32;
                let ink: Vec<_> = (0..w)
                    .filter(|&x| {
                        let p = px(&pixels, w, x, row);
                        p[1] as i16 - p[0] as i16 > 100
                    })
                    .collect();
                let width = ink.last().unwrap() - ink.first().unwrap() + 1;
                let expected_ink = source_width as f64 * expected / frame.width as f64;
                assert!(
                    (width as f64 - expected_ink).abs() <= 2.0,
                    "real scaled client width {width}, expected {expected_ink} physical at {scale}x"
                );
                assert!(
                    width >= previous_width,
                    "rendered scale must grow monotonically"
                );
                previous_width = width;
                distinct.insert(width);
                // Also paint the unmodified, fading production visual and measure it.
                pixels.fill(255);
                draw_bands(&mut pixels, w, h, &m.snap, &v, scale);
                let center = px(
                    &pixels,
                    w,
                    ((v.outline.x + v.outline.w / 2.0) * scale as f64) as u32,
                    row,
                );
                for (actual, color) in center.into_iter().zip([40.0, 200.0, 100.0]) {
                    let want = 255.0 + (color - 255.0) * e;
                    assert!(
                        (actual as f64 - want).abs() <= 2.0,
                        "actual rendered fade at {t}ms"
                    );
                }
                if let Some(dir) = std::env::var_os("SANKASI_BL1139_EVIDENCE") {
                    if hz == 60 && [0, 1, 11, 22].contains(&n) {
                        std::fs::create_dir_all(&dir).unwrap();
                        let path =
                            std::path::PathBuf::from(dir).join(format!("open-{scale}x-{n:02}.png"));
                        image::save_buffer(path, &pixels, w, h, image::ColorType::Rgba8).unwrap();
                    }
                }
                tick_at(&mut s, start + elapsed);
                println!(
                    "BL1139 frame scale={scale} hz={hz} ns={} width={width} alpha={} done={}",
                    elapsed.as_nanos(),
                    v.opacity,
                    v.done
                );
                if v.done {
                    assert!(
                        !s.motion.active.contains_key(&id),
                        "settled animation leaves the repaint loop"
                    );
                    settled = Some(t);
                    break;
                }
                assert!(
                    s.motion.active.contains_key(&id),
                    "must repaint until the spring settles"
                );
            }
            let measured = settled.expect("animation must terminate");
            let bound = m.drive.as_ref().unwrap().settle_ms();
            assert!(
                (bound - 1000.0 / hz as f64..=bound + 1000.0 / hz as f64).contains(&measured) && measured <= 360.0,
                "measured {measured}ms at {hz}Hz against the token's {bound} ms (the old 360 ms is the upper bound)"
            );
            assert!(
                distinct.len() >= 8,
                "real frames must grow through multiple sizes"
            );
            assert!(!sample(&m, start + Duration::from_millis(bound.floor() as u64 - 1), frame, icon).done);
            assert!(sample(&m, start + Duration::from_millis(bound.ceil() as u64), frame, icon).done);
            assert!(
                !tick_at(&mut s, start + Duration::from_millis(500)),
                "no repeated enter"
            );
            println!(
                "BL1139 measured scale={scale} hz={hz} duration_ms={measured} distinct_widths={}",
                distinct.len()
            );
        }
    }
}

#[test]
fn bl1139_reduced_motion_first_buffer_is_final_without_animation() {
    let _home = crate::home_guard();
    for theme_setting in [false, true] {
        let mut s = state(1.0);
        s.display_modes.reduced_motion = !theme_setting;
        s.active_theme.motion.reduce_motion = theme_setting;
        let id = window(&mut s, 1139, AT, [40, 200, 100]);
        // BL9031: an unfocused window is drawn dimmed (inactive dimming); this test reads the content's exact colour
        s.windows.get_mut(&id).unwrap().focused = true;
        s.windows.get_mut(&id).unwrap().focus_t = None;
        s.motion.seen.remove(&id);
        tick_at(&mut s, now());
        assert!(s.motion.seen.contains(&id));
        // BL3284 (look-and-feel.md section 9 wins over fluid.md 15): Reduce motion is a cut, no cross-fade
        assert!(s.motion.active.get(&id).is_none(), "no motion at all: the first buffer is final");
        tick_at(&mut s, now());
        let frame = crate::shell::capture_screenshot(&s).unwrap();
        assert_eq!(px(&frame, 1920, 800, 550), [40, 200, 100]);
        assert_eq!(duration(Kind::Open, true), Duration::ZERO);
    }
}

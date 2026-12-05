//! BL1266 observes production controls, renderer pixels and input dispatch.
use super::*;
use sankasi_toolkit::render::u32_to_rgb;
use std::time::{Duration, Instant};

fn block(theme: &Theme, scale: f32, now: Instant) -> Renderer {
    users_motion::begin_frame(now);
    hits::clear();
    let mut frame = Renderer::new_scaled_f(960, 480, scale);
    frame.clear(theme.panel);
    night_light::draw(&mut frame, theme, &mut FontCache::new(13.0), 272, 20, 640);
    frame
}
fn crop(frame: &Renderer, y: i32, h: i32) -> Vec<[u8; 3]> {
    let (w, _) = frame.size_px();
    (frame.px(y)..frame.px(y + h))
        .flat_map(|row| {
            frame.pixels()[row as usize * w as usize + frame.px(272) as usize
                ..row as usize * w as usize + frame.px(912) as usize]
                .iter()
                .map(|p| u32_to_rgb(*p))
        })
        .collect()
}
fn evidence(frame: &Renderer, name: &str) {
    if let Ok(dir) = std::env::var("BL1266_EVIDENCE_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        let rgb: Vec<u8> = frame.pixels().iter().flat_map(|p| u32_to_rgb(*p)).collect();
        let (w, h) = frame.size_px();
        image::save_buffer(
            format!("{dir}/{name}.png"),
            &rgb,
            w,
            h,
            image::ColorType::Rgb8,
        )
        .unwrap();
    }
}
// Independent inversion of standard cubic-bezier(.2,.8,.2,1).
fn ease(u: f64) -> f64 {
    let bez = |t: f64, a: f64, b: f64| {
        3.0 * (1.0 - t).powi(2) * t * a + 3.0 * (1.0 - t) * t * t * b + t.powi(3)
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..48 {
        let t = (lo + hi) / 2.0;
        if bez(t, 0.2, 0.2) < u {
            lo = t
        } else {
            hi = t
        }
    }
    bez((lo + hi) / 2.0, 0.8, 1.0)
}
#[test]
fn bl1266_real_dependent_pixels_follow_standard_ease_and_reverse_without_jumping() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 2.0] {
            // BL2399: Manual and off is now a one-row summary that is replaced, not veiled, when it turns on, so the strength and temperature
            // fade only exists behind a schedule; the custom window's stepper fade is the one that remains to measure
            for custom in [true] {
                reset_animations();
                let mut cfg = crate::desktop_config::DesktopConfig::default();
                // Manual with the switch on: the window's steppers are veiled; the same block with a custom schedule has them live
                cfg.night_light = true;
                cfg.night_light_schedule = String::new();
                crate::desktop_config::save(&cfg).unwrap();
                let now = Instant::now();
                let (y, h) = if custom { (136, 44) } else { (180, 76) };
                let off = crop(&block(&theme, scale, now), y, h);
                if custom {
                    cfg.night_light_schedule = "custom".into();
                } else {
                    cfg.night_light = true;
                }
                crate::desktop_config::save(&cfg).unwrap();
                let start = block(&theme, scale, now);
                assert!(
                    crop(&start, y, h) == off,
                    "toggle starts at displayed endpoint"
                );
                assert!(hits::all().iter().any(|h| if custom {
                    matches!(h.act, Act::NlTime { .. })
                } else {
                    matches!(h.act, Act::NlStrength { .. } | Act::NlTemperature { .. })
                }));
                let mid = block(&theme, scale, now + Duration::from_millis(50));
                let mid_pixels = crop(&mid, y, h);
                let end = block(&theme, scale, now + Duration::from_millis(125));
                let on = crop(&end, y, h);
                let changed = off.iter().zip(&on).filter(|(a, b)| a != b).count();
                assert!(changed > 100, "actual dependent-control ink differs");
                let t = ease(50.0 / 125.0);
                let mut max = 0;
                for ((a, b), p) in off.iter().zip(&on).zip(&mid_pixels) {
                    for c in 0..3 {
                        let expected =
                            (a[c] as f64 + (b[c] as f64 - a[c] as f64) * t).round() as u8;
                        max = max.max(expected.abs_diff(p[c]));
                    }
                }
                assert!(max <= 1, "real easing pixel error={max}, scale={scale}");
                assert!(!display_motion::animating(now + Duration::from_millis(125)));
                assert!(hits::all().iter().any(|h| if custom {
                    matches!(h.act, Act::NlTime { .. })
                } else {
                    matches!(h.act, Act::NlStrength { .. })
                }));
                evidence(&start, &format!("{}-{scale}-{custom}-000", theme.dark));
                evidence(&mid, &format!("{}-{scale}-{custom}-050", theme.dark));
                evidence(&end, &format!("{}-{scale}-{custom}-125", theme.dark));
                // Restart, then reverse while still in flight.
                reset_animations();
                cfg.night_light = true;
                cfg.night_light_schedule = String::new();
                crate::desktop_config::save(&cfg).unwrap();
                block(&theme, scale, now);
                if custom {
                    cfg.night_light_schedule = "custom".into()
                } else {
                    cfg.night_light = true
                }
                crate::desktop_config::save(&cfg).unwrap();
                block(&theme, scale, now);
                let before = block(&theme, scale, now + Duration::from_millis(50));
                cfg.night_light = true;
                cfg.night_light_schedule = String::new();
                crate::desktop_config::save(&cfg).unwrap();
                let after = block(&theme, scale, now + Duration::from_millis(50));
                assert!(
                    crop(&before, y, h) == crop(&after, y, h),
                    "reversal preserves displayed pixels"
                );
                assert!(!hits::all().iter().any(|h| matches!(h.act, Act::NlTime { .. })));
                assert!(
                    crop(
                        &block(&theme, scale, now + Duration::from_millis(175)),
                        y,
                        h
                    ) == off
                );
                let mut reduced = theme.clone();
                reduced.reduce_motion = true;
                if custom {
                    cfg.night_light_schedule = "custom".into()
                } else {
                    cfg.night_light = true
                }
                crate::desktop_config::save(&cfg).unwrap();
                assert!(
                    crop(
                        &block(&reduced, scale, now + Duration::from_millis(176)),
                        y,
                        h
                    ) == on,
                    "reduced motion applies endpoint immediately"
                );
                assert!(!display_motion::animating(now + Duration::from_millis(176)));
            }
        }
    }
}

#[test]
fn bl1266_pointer_drag_previews_brightness_strength_and_warmth_before_release() {
    hits::reset_pointer();
    reset_animations();
    let mut cfg = crate::desktop_config::DesktopConfig::default();
    cfg.night_light = true;
    cfg.night_light_schedule = String::new();
    crate::desktop_config::save(&cfg).unwrap();
    let mut state = crate::state::SettingsState::new();
    state.jump_to_panel(
        crate::state::PANELS
            .iter()
            .position(|p| matches!(p, Panel::Display))
            .unwrap(),
    );
    let theme = Theme::dark();
    let mut frame = Renderer::new(1040, 1600);
    frame.clear(theme.bg);
    users_motion::begin_frame(Instant::now());
    hits::clear();
    draw_display(&mut frame, &theme, &mut FontCache::new(13.0), 272, 48, 720);
    let all = hits::all();
    for kind in 0..3 {
        let hit = all
            .iter()
            .find(|h| {
                matches!(
                    (kind, &h.act),
                    (0, Act::Brightness { .. })
                        | (1, Act::NlStrength { .. })
                        | (2, Act::NlTemperature { .. })
                )
            })
            .unwrap();
        let (tx, tw) = match hit.act {
            Act::Brightness { track_x, track_w }
            | Act::NlStrength { track_x, track_w }
            | Act::NlTemperature { track_x, track_w } => (track_x, track_w),
            _ => unreachable!(),
        };
        let y = hit.y + hit.h / 2;
        state.pointer_move(tx, y);
        state.pointer_down(tx, y);
        let mut samples = Vec::new();
        for pct in [20, 40, 60, 80] {
            // Pointer capture survives leaving the track vertically, as a slider should.
            assert!(state.pointer_move(tx + tw * pct / 100, y + 80));
            let actual = crate::desktop_config::load();
            match kind {
                // BL3567: the slider writes display_brightness (what the compositor reads): 0.1 at the left end to 1.0 at the right
                0 => assert!((actual.display_brightness - (0.1 + 0.9 * pct as f32 / 100.0)).abs() < 0.02, "brightness {} at {pct} %", actual.display_brightness),
                1 => assert!((actual.night_light_strength - pct as f32 / 100.0).abs() < 0.001),
                _ => assert_eq!(
                    actual.night_light_temperature,
                    Some(crate::night_light_ui::kelvin_at(pct as f64 / 100.0))
                ),
            }
            if kind == 0 {
                hits::clear();
                frame.clear(theme.bg);
                draw_display(&mut frame, &theme, &mut FontCache::new(13.0), 272, 48, 720);
                let actual_hit = hits::all()
                    .into_iter()
                    .find(|h| matches!(h.act, Act::Brightness { .. }))
                    .unwrap();
                let Act::Brightness { track_x, track_w } = actual_hit.act else {
                    unreachable!()
                };
                let cx = track_x + track_w * pct / 100;
                let cy = actual_hit.y + actual_hit.h / 2;
                assert_eq!(
                    u32_to_rgb(frame.pixels()[(cy * 1040 + cx) as usize]),
                    [255; 3],
                    "actual brightness thumb tracks the drag before release"
                );
                evidence(&frame, &format!("drag-brightness-{pct}"));
            }
            if kind != 0 {
                let preview = block(&theme, 1.0, Instant::now());
                samples.push(preview.pixels()[265 * 960 + 780]);
                evidence(&preview, &format!("drag-{kind}-{pct}"));
            }
        }
        if kind != 0 {
            assert!(
                samples.windows(2).all(|p| p[0] != p[1]),
                "actual preview updates on every motion before release"
            );
        }
        let before = std::fs::read(crate::desktop_config::config_path()).unwrap();
        state.pointer_up();
        state.pointer_move(tx, y);
        assert!(
            std::fs::read(crate::desktop_config::config_path()).unwrap() == before,
            "release ends capture"
        );
        // Restore the actual pane targets after drawing the isolated preview.
        hits::clear();
        draw_display(&mut frame, &theme, &mut FontCache::new(13.0), 272, 48, 720);
    }
    let hit = hits::all()
        .into_iter()
        .find(|h| matches!(h.act, Act::Brightness { .. }))
        .unwrap();
    let Act::Brightness { track_x, track_w } = hit.act else {
        unreachable!()
    };
    state.pointer_down(track_x + track_w / 2, hit.y + hit.h / 2);
    let before = crate::desktop_config::load().output_brightness;
    state.jump_to_panel(
        crate::state::PANELS
            .iter()
            .position(|p| matches!(p, Panel::Network))
            .unwrap(),
    );
    state.pointer_move(track_x + track_w, hit.y);
    assert_eq!(
        crate::desktop_config::load().output_brightness,
        before,
        "leaving Display cancels capture"
    );
    hits::reset_pointer();
}

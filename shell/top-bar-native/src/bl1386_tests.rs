//! BL1386: §2.4 sliders (volume, brightness) — 200 px wide (the volume popover's track is 160 px since BL3930/BL3967), 20 px track, 16×16 pill thumb,
//! accent fill, border unfilled. Measures real rendered pixels at multiple scales in both themes.
#[allow(unused_imports)] // BL4845 warnings sweep
use super::*;
use crate::draw::draw_popover_slider;
use crate::volume_slider::volume_track;
use tiny_skia::Pixmap;

fn rgb(pm: &Pixmap, x: f32, y: f32, scale: f32) -> [u8; 3] {
    let px = (x * scale).floor() as u32;
    let py = (y * scale).floor() as u32;
    match pm.pixel(px, py) {
        Some(p) => [p.red(), p.green(), p.blue()],
        None => [0, 0, 0],
    }
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

fn alpha(pm: &Pixmap, x: f32, y: f32, scale: f32) -> u8 {
    let px = (x * scale).floor() as u32;
    let py = (y * scale).floor() as u32;
    pm.pixel(px, py).map(|p| p.alpha()).unwrap_or(0)
}

/// BL1386: the volume slider is 200 px wide, has a 20 px tall track, a 16×16 thumb,
/// accent-filled up to the value and border-coloured beyond it. Verified by measuring
/// real rendered pixels at scales 1, 1.25, 1.5 and 2 in both dark and light themes.
#[test]
fn bl1386_slider_dimensions_and_token_colours() {
    use sankasi_toolkit::controls::spec;
    // Confirm the spec reads the token values (20/20), not the fallbacks (6/18).
    assert_eq!(spec::slider_track(), 20.0, "track height from tokens");
    // look-and-feel section 2.4 (coordinator ruling 29 Nov, superseding BL1428's r=10): a 16 x 16 thumb on the 20 px track.
    assert_eq!(spec::slider_thumb(), 16.0, "thumb diameter from tokens (section 2.4)");

    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
        let popup_w = 280.0_f32;
        let t = volume_track(popup_w);
        // BL3930/BL3967 (design 2.5/5 review): the volume popover's track is 160 px inside its 200 px popover (look-and-feel §2.4 keeps
        // 200 px for the other sliders); volume_track clamps it to the room available.
        assert!(
            (t.w - crate::volume_slider::TRACK_W).abs() < 1.0 && (t.w - 160.0).abs() < 1.0,
            "volume slider width must be 160 px (got {})",
            t.w
        );

        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            for frac in [0.0_f32, 0.3, 0.5, 0.75, 1.0] {
                let buf_h = 200u32;
                let mut pm = Pixmap::new((popup_w * scale) as u32, buf_h).unwrap();
                let cy = t.row_top + t.row_h / 2.0;
                draw_popover_slider(&mut pm, t.x, cy, t.w, frac, &theme, scale);

                let track_h = spec::slider_track();
                let thumb_d = spec::slider_thumb();
                let track_top = cy - track_h / 2.0;
                let track_bot = cy + track_h / 2.0;
                #[allow(unused_variables)] // BL4845 warnings sweep
                let thumb_cx = t.x + t.w * frac.clamp(0.0, 1.0);

                // Track height: verify the track spans exactly 20 px by checking that
                // pixels at the vertical centre are painted and pixels 1 px beyond each
                // edge are not. Probe at the horizontal centre to avoid pill corners.
                // BL1428: the thumb is now as tall as the track (20 px) and its 1 px shadow ring sits just outside it,
                // so probe the track away from the thumb.
                let probe_x = t.x + t.w * if frac < 0.5 { 0.9 } else { 0.1 };
                assert!(
                    alpha(&pm, probe_x, cy, scale) > 0,
                    "track centre is painted (scale={scale}, frac={frac})"
                );
                assert!(
                    alpha(&pm, probe_x, track_top + 1.0, scale) > 0,
                    "track top+1 is painted (scale={scale}, frac={frac})"
                );
                assert!(
                    alpha(&pm, probe_x, track_bot - 1.0, scale) > 0,
                    "track bot-1 is painted (scale={scale}, frac={frac})"
                );
                assert_eq!(
                    alpha(&pm, probe_x, track_top - 1.0, scale),
                    0,
                    "track top-1 is clear (scale={scale}, frac={frac})"
                );
                assert_eq!(
                    alpha(&pm, probe_x, track_bot + 1.0, scale),
                    0,
                    "track bot+1 is clear (scale={scale}, frac={frac})"
                );

                // Filled portion uses accent colour.
                if frac > 0.05 {
                    let filled_x = t.x + t.w * frac * 0.5;
                    assert_eq!(
                        rgb(&pm, filled_x, cy, scale),
                        accent,
                        "filled track is accent at frac={frac} scale={scale}"
                    );
                }

                // Unfilled portion uses mix(raised, fg, 0.16) per controls_skia::draw_slider,
                // not the raw border token. Verify it matches that computation and is not accent.
                if frac < 0.95 {
                    let unfilled_x = t.x + t.w * (frac + (1.0 - frac) * 0.5);
                    let c = rgb(&pm, unfilled_x, cy, scale);
                    let raised = sankasi_toolkit::controls::raised(&theme);
                    let expected_unfilled = mix(raised, theme.fg, 0.16);
                    assert_eq!(
                        c, expected_unfilled,
                        "unfilled track is mix(raised,fg,0.16) at frac={frac} scale={scale}"
                    );
                    assert_ne!(
                        c, accent,
                        "unfilled track must not be accent at frac={frac} scale={scale}"
                    );
                }

                // Thumb: 16×16 white circle resting on the 20 px track's end caps: draw_slider clamps the centre to
                // [x + track/2, x + w - track/2], so replicate that clamp here.
                let thumb_r = thumb_d / 2.0;
                let end = track_h.max(thumb_d) / 2.0;
                let actual_thumb_cx = (t.x + t.w * frac.clamp(0.0, 1.0))
                    .clamp(t.x + end, t.x + t.w - end);
                assert_eq!(
                    rgb(&pm, actual_thumb_cx, cy, scale),
                    [255, 255, 255],
                    "thumb centre is white at frac={frac} scale={scale}"
                );
                // Thumb extends ±8 px from centre horizontally and vertically.
                assert!(
                    alpha(&pm, actual_thumb_cx - thumb_r + 1.0, cy, scale) > 200,
                    "thumb left edge opaque at frac={frac} scale={scale}"
                );
                assert!(
                    alpha(&pm, actual_thumb_cx + thumb_r - 1.0, cy, scale) > 200,
                    "thumb right edge opaque at frac={frac} scale={scale}"
                );
                assert!(
                    alpha(&pm, actual_thumb_cx, cy - thumb_r + 1.0, scale) > 200,
                    "thumb top edge opaque at frac={frac} scale={scale}"
                );
                assert!(
                    alpha(&pm, actual_thumb_cx, cy + thumb_r - 1.0, scale) > 200,
                    "thumb bottom edge opaque at frac={frac} scale={scale}"
                );
                println!(
                    "BL1386 dark={} frac={frac} scale={scale}: track={}x{} thumb={}x{} accent={:?}",
                    theme.dark,
                    t.w,
                    track_h,
                    thumb_d,
                    thumb_d,
                    accent,
                );
            }
        }
    }
}

/// BL1386: the control-center slider also uses the same 20 px track and 16 px thumb spec.
#[test]
fn bl1386_cc_slider_uses_same_spec() {
    use sankasi_toolkit::controls::spec;
    assert_eq!(spec::slider_track(), 20.0);
    assert_eq!(spec::slider_thumb(), 16.0, "section 2.4: a 16 px thumb");
}
//! BL1353: look-and-feel.md conformance — toggle switches are 40×22 px pill tracks
//! with an 18 px white knob inset 2 px, off track muted, on track accent, identical
//! at fractional scales. Test measures the real rendered output, not constants.
use super::*;
use crate::render::Renderer;
use sankasi_ui::theme::Theme;

fn u32_to_rgb_local(p: u32) -> [u8; 3] {
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

fn rgb_at(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (stride, _) = b.size_px();
    u32_to_rgb_local(b.pixels()[(y as u32 * stride + x as u32) as usize])
}

/// Luminance of an RGB triple (simple average for brightness comparison).
fn lum(c: [u8; 3]) -> i32 {
    c[0] as i32 + c[1] as i32 + c[2] as i32
}

/// BL1353: at scale 1, switch track is 40×22, knob is 18 px white inset 2 px,
/// off track is muted, on track is accent. Measured from rendered pixels.
#[test]
fn bl1353_switch_dimensions_and_colours_at_scale_1() {
    for theme in [Theme::dark(), Theme::light()] {
        // Off-state switch at (20, 20).
        let mut buf = Renderer::new(100, 60);
        let bg = theme.token("panel").unwrap_or(theme.panel);
        buf.clear(bg);
        draw_switch(&mut buf, &theme, 20, 20, 0.0, false);

        let centre_y = 20 + SWITCH_H / 2; // 31

        // Track width: pixel at x=59 (right edge) must be painted, x=60 must be bg.
        assert_ne!(rgb_at(&buf, 59, centre_y), bg,
            "BL1353: track right edge (x=59) must be painted");
        assert_eq!(rgb_at(&buf, 60, centre_y), bg,
            "BL1353: pixel beyond track (x=60) must be background");

        // Track height: pixel at y=41 (bottom edge) must be painted, y=42 must be bg.
        let centre_x = 20 + SWITCH_W / 2; // 40
        assert_ne!(rgb_at(&buf, centre_x, 41), bg,
            "BL1353: track bottom edge (y=41) must be painted");
        assert_eq!(rgb_at(&buf, centre_x, 42), bg,
            "BL1353: pixel below track (y=42) must be background");

        // Knob centre at x=31: the standard off knob colour (BL4726: white on dark, dark on light).
        let want_knob = crate::standard::switch_knob(false, true, theme.dark);
        assert_eq!(rgb_at(&buf, 31, centre_y), want_knob,
            "BL1353: off-state knob centre must be the standard off knob colour");

        // Knob spans ~18 px starting at inset=2 from track left (x=22).
        // BL4726: knob interior must contrast with the track (brighter on dark,
        // darker on light — the light off knob is dark, the track is light).
        let track_sample = rgb_at(&buf, 45, centre_y);
        let knob_interior = rgb_at(&buf, 28, centre_y);
        if theme.dark {
            assert!(lum(knob_interior) > lum(track_sample) + 100,
                "BL1353: knob interior {:?} must be much brighter than track {:?}",
                knob_interior, track_sample);
        } else {
            assert!(lum(knob_interior) < lum(track_sample) - 30,
                "BL1353: light-theme knob interior {:?} must be darker than track {:?}",
                knob_interior, track_sample);
        }

        // BL4726: pixel left of knob (x=21) is track, not knob — darker than the
        // knob on dark (track dark), lighter on light (track light).
        let left_of_knob = rgb_at(&buf, 21, centre_y);
        if theme.dark {
            assert!(lum(left_of_knob) < lum(knob_interior) - 100,
                "BL1353: pixel left of knob {:?} must be darker than knob {:?}",
                left_of_knob, knob_interior);
        } else {
            assert!(lum(left_of_knob) > lum(knob_interior) + 100,
                "BL1353: light-theme pixel left of knob {:?} must be lighter than knob {:?}",
                left_of_knob, knob_interior);
        }

        let muted = theme.token("muted").unwrap_or([146, 156, 168]);
        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
        // BL4726: off-state track must be exactly the standard neutral track colour,
        // not the accent.
        let want_off_track = crate::standard::switch_track(false, true, theme.dark);
        assert_eq!(track_sample, want_off_track,
            "BL1353: off-state track {:?} must be the standard neutral track {:?}",
            track_sample, want_off_track);
        assert_ne!(track_sample, accent,
            "BL1353: off-state track must not be the accent {:?}", accent);

        // On-state switch: knob slides right, track becomes accent.
        let mut buf_on = Renderer::new(100, 60);
        buf_on.clear(bg);
        draw_switch(&mut buf_on, &theme, 20, 20, 1.0, false);

        // On-state knob centre at x=49 must be white.
        assert_eq!(rgb_at(&buf_on, 49, centre_y), [255, 255, 255],
            "BL1353: on-state knob centre must be white");

        // On-state track colour must be accent.
        let track_on = rgb_at(&buf_on, 25, centre_y);
        let dist_accent_on = (track_on[0] as i32 - accent[0] as i32).abs()
            + (track_on[1] as i32 - accent[1] as i32).abs()
            + (track_on[2] as i32 - accent[2] as i32).abs();
        let dist_muted_on = (track_on[0] as i32 - muted[0] as i32).abs()
            + (track_on[1] as i32 - muted[1] as i32).abs()
            + (track_on[2] as i32 - muted[2] as i32).abs();
        assert!(dist_accent_on < dist_muted_on,
            "BL1353: on-state track {:?} must be closer to accent {:?} than muted {:?}",
            track_on, accent, muted);
    }
}

/// BL1353: switch dimensions scale correctly at fractional scales (1.25, 1.5, 1.75, 2.0).
/// Track width, height, knob diameter and inset all scale proportionally.
#[test]
fn bl1353_switch_scales_identically_at_fractional_scales() {
    for theme in [Theme::dark(), Theme::light()] {
        for &scale in &[1.25_f32, 1.5, 1.75, 2.0] {
            let cw = ((100.0 * scale).ceil() as u32).max(100);
            let ch = ((60.0 * scale).ceil() as u32).max(60);
            let mut buf = Renderer::new_scaled_f(cw, ch, scale);
            let bg = theme.token("panel").unwrap_or(theme.panel);
            buf.clear(bg);
            let ox = 20i32;
            let oy = 20i32;
            draw_switch(&mut buf, &theme, ox, oy, 0.0, false);

            let (stride, _) = buf.size_px();
            let pixels = buf.pixels();
            let sample = |lx: i32, ly: i32| -> [u8; 3] {
                let sx = (lx as f32 * scale).round() as u32;
                let sy = (ly as f32 * scale).round() as u32;
                let idx = (sy * stride + sx) as usize;
                if idx < pixels.len() { u32_to_rgb_local(pixels[idx]) } else { bg }
            };

            let centre_ly = oy + SWITCH_H / 2;

            // Track right edge at logical x=59 must be painted.
            assert_ne!(sample(59, centre_ly), bg,
                "BL1353: track right edge must be painted at scale={scale}");

            // Pixel beyond track at logical x=60 must be background.
            assert_eq!(sample(60, centre_ly), bg,
                "BL1353: pixel beyond track must be bg at scale={scale}");

            // Track bottom edge at logical y=41 must be painted.
            let centre_lx = ox + SWITCH_W / 2;
            assert_ne!(sample(centre_lx, 41), bg,
                "BL1353: track bottom edge must be painted at scale={scale}");

            // Knob centre at logical (31, 31) is the standard off knob colour (BL4726).
            let want_knob = crate::standard::switch_knob(false, true, theme.dark);
            assert_eq!(sample(31, centre_ly), want_knob,
                "BL1353: knob centre must be the standard off knob at scale={scale}");

            // Knob interior must contrast with the track (brighter on dark, darker on light — BL4726).
            let knob_int = sample(28, centre_ly);
            let track_right = sample(45, centre_ly);
            if theme.dark {
                assert!(lum(knob_int) > lum(track_right) + 100,
                    "BL1353: knob {:?} must be brighter than track {:?} at scale={scale}",
                    knob_int, track_right);
            } else {
                assert!(lum(knob_int) < lum(track_right) - 30,
                    "BL1353: light-theme knob {:?} must be darker than track {:?} at scale={scale}",
                    knob_int, track_right);
            }

            // BL4726: pixel left of knob (logical x=21) must be track, not knob —
            // brighter than the knob on light (track is light), darker on dark.
            let left = sample(21, centre_ly);
            if theme.dark {
                assert!(lum(left) < lum(knob_int) - 100,
                    "BL1353: left-of-knob {:?} must be darker than knob {:?} at scale={scale}",
                    left, knob_int);
            } else {
                assert!(lum(left) > lum(knob_int) + 100,
                    "BL1353: left-of-knob {:?} must be lighter than knob {:?} at scale={scale}",
                    left, knob_int);
            }
        }
    }
}
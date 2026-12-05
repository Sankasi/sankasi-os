//! BL2094: the scale chooser's miniature is a live downscaled render of the desktop at the chosen scale: it follows the scale,
//! matches a higher quality reference render at that scale, and is as bright as the desktop it stands for.
use super::*;

fn luminance(c: [u8; 3]) -> f64 {
    (0.2126 * c[0] as f64 + 0.7152 * c[1] as f64 + 0.0722 * c[2] as f64) / 255.0
}

fn mean_luminance(p: &[[u8; 3]]) -> f64 {
    p.iter().map(|c| luminance(*c)).sum::<f64>() / p.len() as f64
}

fn mean_abs_diff(a: &[[u8; 3]], b: &[[u8; 3]]) -> f64 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(x, y)| (0..3).map(|i| (x[i] as f64 - y[i] as f64).abs()).sum::<f64>() / 3.0).sum::<f64>() / a.len() as f64 / 255.0
}

#[test]
fn bl2094_the_miniature_follows_the_chosen_scale_matches_its_reference_and_is_as_bright_as_the_desktop() {
    let modes = ds::modes((2560, 1440), None);
    let (small, large) = (modes[0], modes[4]);
    assert!(large.width > small.width, "the two scales are different desktops ({} and {} logical px wide)", small.width, large.width);
    let (w, h) = (150u32, 84u32);
    for theme in [Theme::dark(), Theme::light()] {
        let a = miniature_pixels(&theme, &small, w, h, 3);
        let b = miniature_pixels(&theme, &large, w, h, 3);
        // selecting another scale changes the picture: a larger desktop shows smaller windows
        assert!(mean_abs_diff(&a, &b) > 0.005, "the miniature changes with the scale ({})", mean_abs_diff(&a, &b));
        // each matches a reference render of its scale (twice the supersampling) within tolerance
        for (mode, got) in [(&small, &a), (&large, &b)] {
            let reference = miniature_pixels(&theme, mode, w, h, 6);
            let d = mean_abs_diff(got, &reference);
            assert!(d < 0.02, "{}x{}: within 2 percent of the reference, got {d}", mode.width, mode.height);
            // and as bright as the desktop itself (the same scene at the logical size), within 8 percent
            let desktop = downscale(&desktop_scene(&theme, mode, mode.width, mode.height), 1);
            let (m, dsk) = (mean_luminance(got), mean_luminance(&desktop));
            assert!((m - dsk).abs() <= 0.08 * dsk.max(0.05), "{}x{}: miniature luminance {m:.3} against the desktop's {dsk:.3}", mode.width, mode.height);
        }
    }
    // the card paints it: a Looks like card shows the scene's pixels, not a flat panel colour
    let theme = Theme::dark();
    let mut buf = Renderer::new(400, 200);
    buf.clear(theme.bg);
    let first = thumbnail(&mut buf, &theme, 10, 10, 152, 86, &small);
    assert!(first > 0);
    let sample = |x: usize, y: usize| buf.pixels()[(10 + y) * 400 + 10 + x];
    assert_ne!(sample(20, 20), sample(20, 70), "the wallpaper gradient runs down the miniature");
}

/// BL2444: measured on the pixels the card actually paints (the real thumbnail and downsample path), the miniature's mean
/// luminance is within 8 levels (of 255) of the desktop it stands for at the chosen scale, in the 3 channels.
#[test]
fn bl2444_the_painted_miniature_is_within_8_levels_of_the_live_desktop_at_every_scale() {
    for theme in [Theme::dark(), Theme::light()] {
        for mode in ds::modes((2560, 1440), None) {
            let mut buf = Renderer::new(400, 200);
            buf.clear([128, 128, 128]);
            let (x, y, w, h) = (10, 10, 152, 86);
            thumbnail(&mut buf, &theme, x, y, w, h, &mode);
            let (iw, ih) = ((w - 2) as usize, (h - 2) as usize);
            let mut painted = Vec::new();
            for py in 6..ih - 6 {
                for px in 6..iw - 6 {
                    painted.push(sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as usize + 1 + py) * 400 + x as usize + 1 + px]));
                }
            }
            let desktop = downscale(&desktop_scene(&theme, &mode, mode.width, mode.height), 1);
            for ch in 0..3 {
                let m = painted.iter().map(|c| c[ch] as f64).sum::<f64>() / painted.len() as f64;
                let d = desktop.iter().map(|c| c[ch] as f64).sum::<f64>() / desktop.len() as f64;
                assert!((m - d).abs() <= 8.0, "{}x{} channel {ch}: miniature {m:.1} against the desktop's {d:.1} (levels)", mode.width, mode.height);
            }
        }
    }
}

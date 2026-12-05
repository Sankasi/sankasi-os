//! Fractional display scales (1.25, 1.5, 1.75; e3j). The desktop is laid out at the logical size
//! (`OutputConfig::logical_size`, 2560x1440 for 3840x2160 at 1.5), clients and the shell draw at the integer
//! `buffer_scale` (2) as they do at scale 2, the compositor composes the frame at `render_size` (5120x2880) and this
//! scales it down to the monitor once, with a Lanczos-3 filter, so text and lines stay sharp, never blurred up.
//! It is the "safe equivalent" of wp_fractional_scale_v1: no client needs to know the scale is fractional.

/// Lanczos window: the filter reaches three source pixels (scaled by the ratio) either side of its centre.
const LANCZOS_A: f64 = 3.0;

fn lanczos3(x: f64) -> f64 {
    let x = x.abs();
    if x < 1e-9 {
        1.0
    } else if x >= LANCZOS_A {
        0.0
    } else {
        let px = std::f64::consts::PI * x;
        LANCZOS_A * px.sin() * (px / LANCZOS_A).sin() / (px * px)
    }
}

/// For each destination pixel along one axis: the first source pixel and the Lanczos-3 weights over the source pixels it
/// covers (the filter is stretched by the ratio when shrinking, so it is a proper low-pass), normalised to sum to 1 so a
/// flat colour stays exactly that colour.
fn spans(src: u32, dst: u32) -> Vec<(usize, Vec<f32>)> {
    let ratio = src as f64 / dst as f64;
    let stretch = ratio.max(1.0);
    let support = LANCZOS_A * stretch;
    (0..dst)
        .map(|i| {
            let centre = (i as f64 + 0.5) * ratio - 0.5;
            let lo = (centre - support).ceil().max(0.0) as usize;
            let hi = ((centre + support).floor() as isize).clamp(0, src as isize - 1) as usize;
            let lo = lo.min(hi);
            let mut w: Vec<f64> = (lo..=hi).map(|k| lanczos3((k as f64 - centre) / stretch)).collect();
            let sum: f64 = w.iter().sum();
            if sum.abs() < 1e-12 {
                // degenerate: nearest source pixel
                let n = (centre.round().clamp(0.0, src as f64 - 1.0) as usize).clamp(lo, hi);
                w.iter_mut().for_each(|x| *x = 0.0);
                w[n - lo] = 1.0;
            } else {
                w.iter_mut().for_each(|x| *x /= sum);
            }
            (lo, w.into_iter().map(|x| x as f32).collect())
        })
        .collect()
}

/// Scale an RGBA frame `sw` x `sh` to `dw` x `dh` (a fractional output's 2x frame down to the monitor) with a separable
/// Lanczos-3 filter, once: text and thin lines stay sharp where an area average would soften them (section 1 of
/// docs/design/scaling-and-splash.md).
pub fn downscale(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    if (sw, sh) == (dw, dh) {
        return src.to_vec();
    }
    let xs = spans(sw, dw);
    let ys = spans(sh, dh);
    let mut out = vec![0u8; dw as usize * dh as usize * 4];
    let row_b = dw as usize * 4;
    let src_row = sw as usize * 4;
    let n = if dh < 64 {
        1
    } else {
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 8)
    };
    let per = (dh as usize).div_ceil(n);
    std::thread::scope(|sc| {
        for (c, chunk) in out.chunks_mut(per * row_b).enumerate() {
            let (xs, ys) = (&xs, &ys);
            sc.spawn(move || {
                // one destination row: the vertical filter over the source rows into a row of f32, then the horizontal one
                let mut line = vec![0f32; sw as usize * 4];
                for (j, o) in chunk.chunks_mut(row_b).enumerate() {
                    let (fy, wy) = &ys[c * per + j];
                    line.iter_mut().for_each(|v| *v = 0.0);
                    for (k, &w) in wy.iter().enumerate() {
                        let r0 = (fy + k) * src_row;
                        for (acc, &p) in line.iter_mut().zip(&src[r0..r0 + src_row]) {
                            *acc += p as f32 * w;
                        }
                    }
                    for (x, (fx, wx)) in xs.iter().enumerate() {
                        let mut acc = [0f32; 4];
                        for (k, &w) in wx.iter().enumerate() {
                            let i = (fx + k) * 4;
                            acc[0] += line[i] * w;
                            acc[1] += line[i + 1] * w;
                            acc[2] += line[i + 2] * w;
                            acc[3] += line[i + 3] * w;
                        }
                        let d = &mut o[x * 4..x * 4 + 4];
                        for ch in 0..4 {
                            d[ch] = acc[ch].round().clamp(0.0, 255.0) as u8;
                        }
                    }
                }
            });
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::OutputConfig;

    fn out(scale: f64) -> OutputConfig {
        OutputConfig {
            name: "T".into(),
            physical_size: (3840, 2160),
            scale,
            refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    #[test]
    fn fractional_scales_give_a_larger_desktop_rendered_at_the_next_whole_scale() {
        let o = out(1.5);
        assert!(o.is_fractional_scale());
        assert_eq!(o.logical_size(), (2560, 1440));
        assert_eq!(o.buffer_scale(), 2);
        assert_eq!(o.render_size(), (5120, 2880));
        let o = out(1.25);
        assert_eq!((o.logical_size(), o.buffer_scale()), ((3072, 1728), 2));
        let o = out(1.75);
        assert_eq!(o.logical_size(), (2194, 1234));
        // whole scales are unchanged
        let o = out(2.0);
        assert!(!o.is_fractional_scale());
        assert_eq!(
            (o.logical_size(), o.render_size(), o.buffer_scale()),
            ((1920, 1080), (3840, 2160), 2)
        );
        assert_eq!(out(1.0).render_size(), (3840, 2160));
    }

    #[test]
    fn fit_scale_offers_the_fractional_steps_and_keeps_the_desktop_usable() {
        assert_eq!(OutputConfig::fit_scale((3840, 2160), 1.5), 1.5);
        assert_eq!(OutputConfig::fit_scale((3840, 2160), 1.25), 1.25);
        assert_eq!(
            OutputConfig::fit_scale((3840, 2160), 1.7),
            1.75,
            "nearest step"
        );
        assert_eq!(OutputConfig::fit_scale((3840, 2160), 2.0), 2.0);
        // 1920x1080 at 1.5 would be 1280x720: allowed; at 1.75 it is too small, so 1.5
        assert_eq!(OutputConfig::fit_scale((1920, 1080), 1.5), 1.5);
        assert_eq!(OutputConfig::fit_scale((1920, 1080), 1.75), 1.5);
        assert_eq!(
            OutputConfig::fit_scale((1920, 1080), 2.0),
            1.0,
            "a whole scale stays whole"
        );
        assert_eq!(OutputConfig::fit_scale((3840, 2160), f64::NAN), 1.0);
    }

    #[test]
    fn downscale_keeps_flat_colour_exact_and_averages_detail() {
        let (sw, sh, dw, dh) = (40, 20, 30, 15); // 0.75, as 1.5 renders at 2
        let flat = [10u8, 200, 30, 255].repeat((sw * sh) as usize);
        let d = downscale(&flat, sw, sh, dw, dh);
        assert_eq!(d.len(), (dw * dh * 4) as usize);
        assert!(d.chunks(4).all(|p| p == [10, 200, 30, 255]));
        // one-pixel black and white columns average to grey
        let mut stripes = vec![0u8; (sw * sh * 4) as usize];
        for y in 0..sh {
            for x in 0..sw {
                let v = if x % 2 == 0 { 0 } else { 255 };
                let i = ((y * sw + x) * 4) as usize;
                stripes[i..i + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        let d = downscale(&stripes, sw, sh, dw, dh);
        let mean = d.chunks(4).map(|p| p[0] as u32).sum::<u32>() / (dw * dh);
        assert!((120..=135).contains(&mean), "{mean}");
    }

    #[test]
    fn a_frame_at_1_5_is_composed_at_5120x2880_and_shown_at_3840x2160() {
        let mut s = crate::state::CompositorState::new(out(1.5));
        s.cursor_position = (100.0, 100.0);
        let f = crate::shell::capture_screenshot(&s).unwrap();
        assert_eq!(f.len(), 3840 * 2160 * 4, "the monitor's size");
        let big = vec![0u8; 5120 * 2880 * 4];
        let best = (0..5)
            .map(|_| {
                let t = std::time::Instant::now();
                let _ = downscale(&big, 5120, 2880, 3840, 2160);
                t.elapsed()
            })
            .min()
            .unwrap();
        eprintln!("1.5 downscale 5120x2880 -> 3840x2160: best of 5 {best:?}");
    }
}

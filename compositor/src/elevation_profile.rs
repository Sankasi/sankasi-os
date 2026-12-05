//! BL2282 (depth-text-glass.md section 1.1): the luminance profile a floating surface's shadow leaves on its backdrop, predicted by summing the
//! two Gaussian layers of its elevation level over the real backdrop, and the comparison that a capture (or any series of measured pixels) must
//! pass. `verify` names the level, the offset and the channel where a measurement leaves the tolerance, so a missing ambient layer or a wrong sigma
//! is reported as such; `report` prints measured against predicted. Used by the live-capture tests (compositor/src/elevation_live_tests.rs).

/// One shadow layer: offset y, blur (the full width; the Gaussian sigma is half of it), alpha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layer {
    pub y: f64,
    pub blur: f64,
    pub alpha: f64,
}

/// The canonical layers of elevation `level` (2, 3 or 4) for the theme's mode: depth-text-glass.md section 1.1, contact then ambient.
pub fn spec(level: u8, dark: bool) -> [Layer; 2] {
    let (c, a) = match (level, dark) {
        (2, true) => ((1.0, 2.0, 0.36), (6.0, 14.0, 0.26)),
        (2, false) => ((1.0, 2.0, 0.22), (6.0, 14.0, 0.18)),
        (3, true) => ((1.0, 2.0, 0.24), (14.0, 28.0, 0.28)),
        (3, false) => ((1.0, 2.0, 0.16), (14.0, 28.0, 0.22)),
        (_, true) => ((1.0, 2.0, 0.24), (24.0, 56.0, 0.36)),
        (_, false) => ((1.0, 2.0, 0.18), (24.0, 56.0, 0.28)),
    };
    [Layer { y: c.0, blur: c.1, alpha: c.2 }, Layer { y: a.0, blur: a.1, alpha: a.2 }]
}

/// Gaussian-blurred coverage of the interval [a, b] at `p` for blur `sigma`.
pub fn coverage(p: f64, a: f64, b: f64, sigma: f64) -> f64 {
    let erf = |x: f64| {
        let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
        let y = 1.0 - (((((1.061_405_429 * t - 1.453_152_027) * t) + 1.421_413_741) * t - 0.284_496_736) * t + 0.254_829_592) * t * (-x * x).exp();
        x.signum() * y
    };
    let k = std::f64::consts::SQRT_2 * sigma;
    0.5 * (erf((p - a) / k) - erf((p - b) / k))
}

/// The value of one channel `bg` of the backdrop after `layers` of shadow tint `tint` around the rectangle (x, y, w, h) at the pixel centre (px, py):
/// each layer's alpha times the separable Gaussian coverage, stacked as 1 - prod(1 - a cov), the tint multiplied in.
pub fn predict(layers: &[Layer], bg: u8, tint: u8, (px, py): (f64, f64), (x, y, w, h): (f64, f64, f64, f64)) -> u8 {
    let mut keep = 1.0;
    for l in layers {
        let s = l.blur / 2.0;
        keep *= 1.0 - l.alpha * coverage(py, y + l.y, y + h + l.y, s) * coverage(px, x, x + w, s);
    }
    let a8 = ((1.0 - keep) * 255.0).round() / 255.0;
    (bg as f64 * (1.0 - a8 + a8 * tint as f64 / 255.0)).round() as u8
}

/// The offsets below the surface's bottom edge the check samples, in px.
pub const OFFSETS: [i32; 4] = [2, 6, 14, 40];

/// One sample: the offset below the edge, the backdrop there, the measured pixel and the predicted one.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub offset: i32,
    pub backdrop: [u8; 3],
    pub measured: [u8; 3],
    pub predicted: [u8; 3],
}

/// The predicted samples for a surface of elevation `level` at `rect` over `backdrop(offset)` with shadow tint `tint`.
pub fn predicted_series(level: u8, dark: bool, rect: (f64, f64, f64, f64), tint: [u8; 3], backdrop: impl Fn(i32) -> [u8; 3]) -> Vec<Sample> {
    let layers = spec(level, dark);
    let mid_x = rect.0 + rect.2 / 2.0;
    OFFSETS
        .iter()
        .map(|&d| {
            let bg = backdrop(d);
            let at = (mid_x, rect.1 + rect.3 + d as f64 - 0.5);
            let p = [0, 1, 2].map(|c| predict(&layers, bg[c], tint[c], at, rect));
            Sample { offset: d, backdrop: bg, measured: p, predicted: p }
        })
        .collect()
}

/// `Err` naming the level, the offset and the channel of the first sample whose measured value is more than `tol` levels from the predicted.
pub fn verify(level: u8, samples: &[Sample], tol: i32) -> Result<(), String> {
    for s in samples {
        for c in 0..3 {
            let (m, p) = (s.measured[c] as i32, s.predicted[c] as i32);
            if (m - p).abs() > tol {
                return Err(format!("e{level}: {} px below the edge, channel {c}: measured {m} against the predicted {p} over a backdrop of {} (tolerance {tol})", s.offset, s.backdrop[c]));
            }
        }
    }
    Ok(())
}

/// The measured against the predicted values as lines of text (what the live check prints).
pub fn report(level: u8, label: &str, samples: &[Sample]) -> String {
    let mut out = format!("e{level} {label}:\n");
    for s in samples {
        out.push_str(&format!("  {:>2} px: measured {:?} predicted {:?} (backdrop {:?}, darkening {} of {})\n", s.offset, s.measured, s.predicted, s.backdrop, s.backdrop[0] as i32 - s.measured[0] as i32, s.backdrop[0] as i32 - s.predicted[0] as i32));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: (f64, f64, f64, f64) = (300.0, 200.0, 400.0, 300.0);
    const TINT: [u8; 3] = [8, 10, 14];

    fn backdrop(_: i32) -> [u8; 3] {
        [170, 176, 184]
    }

    /// A capture rendered from layers other than the spec's: the same series from `layers`.
    fn rendered(level: u8, layers: &[Layer]) -> Vec<Sample> {
        let mut s = predicted_series(level, true, RECT, TINT, backdrop);
        let mid_x = RECT.0 + RECT.2 / 2.0;
        for smp in &mut s {
            let at = (mid_x, RECT.1 + RECT.3 + smp.offset as f64 - 0.5);
            smp.measured = [0, 1, 2].map(|c| predict(layers, smp.backdrop[c], TINT[c], at, RECT));
        }
        s
    }

    /// BL2282: synthetic captures rendered from the exact layers pass for e2, e3 and e4, in both modes; a missing ambient layer and a wrong sigma
    /// fail naming the level and the offset.
    #[test]
    fn bl2282_exact_layers_pass_and_a_missing_ambient_layer_or_a_wrong_sigma_fail_naming_the_level() {
        for level in [2u8, 3, 4] {
            for dark in [true, false] {
                let exact = predicted_series(level, dark, RECT, TINT, backdrop);
                verify(level, &exact, 1).unwrap();
                let layers = spec(level, dark);
                // the shadow is detectable: the darkening falls with the distance and the profile has a visible tail at 40 px for e3 and e4
                let drops: Vec<i32> = exact.iter().map(|s| s.backdrop[0] as i32 - s.predicted[0] as i32).collect();
                assert!(drops.windows(2).all(|w| w[0] >= w[1]) && drops[0] > drops[3], "e{level} dark={dark}: {drops:?}");
                if dark {
                    // a capture with the ambient layer missing
                    let missing = rendered(level, &layers[..1]);
                    let err = verify(level, &missing, 2).expect_err("a missing ambient layer must fail");
                    assert!(err.starts_with(&format!("e{level}: ")), "names the level: {err}");
                    assert!(err.contains(" px below the edge"), "names the offset: {err}");
                    // a capture whose ambient layer has the wrong sigma (blur x 1.6)
                    let wrong = rendered(level, &[layers[0], Layer { blur: layers[1].blur * 1.6, ..layers[1] }]);
                    let err = verify(level, &wrong, 2).expect_err("a wrong sigma must fail");
                    assert!(err.starts_with(&format!("e{level}: ")), "{err}");
                }
            }
        }
    }
}

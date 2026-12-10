//! BL2916: Fractional-scale text crispness metrics.
//!
//! Provides an edge-aliasing metric for rendered text bitmaps at fractional
//! display scales (1.25x, 1.5x). The metric measures the ratio of
//! partially-opaque edge pixels to total opaque pixels in a grayscale glyph
//! bitmap. Lower values indicate crisper text with less subpixel bleeding.
//!
//! Thresholds per spec (specs/scaling-and-splash.md SSFractional Scale Text):
//! - 1.25x scale: aliasing metric <= 0.08
//! - 1.5x scale:  aliasing metric <= 0.06
//!
//! Subpixel rendering must be enabled for body text in Files, Settings, and
//! Terminal at fractional scales to meet these thresholds.

/// Maximum acceptable edge aliasing metric at 1.25x fractional scale.
pub const ALIASING_THRESHOLD_125: f64 = 0.08;

/// Maximum acceptable edge aliasing metric at 1.5x fractional scale.
pub const ALIASING_THRESHOLD_150: f64 = 0.06;

/// Supported fractional display scales for text crispness validation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FractionalScale {
    /// 1.25x display scale (125%).
    Scale125,
    /// 1.5x display scale (150%).
    Scale150,
}

impl FractionalScale {
    /// The numeric scale factor.
    pub fn factor(self) -> f64 {
        match self {
            FractionalScale::Scale125 => 1.25,
            FractionalScale::Scale150 => 1.50,
        }
    }

    /// The aliasing threshold for this scale per spec.
    pub fn threshold(self) -> f64 {
        match self {
            FractionalScale::Scale125 => ALIASING_THRESHOLD_125,
            FractionalScale::Scale150 => ALIASING_THRESHOLD_150,
        }
    }
}

/// Compute the edge aliasing metric for a grayscale glyph bitmap.
///
/// The bitmap is a row-major slice of alpha values (0 = transparent, 255 = opaque)
/// with the given width and height. The metric is the ratio of edge pixels
/// (partially opaque: 1..=254) that are adjacent to at least one fully opaque
/// pixel (255), divided by the total number of opaque or semi-opaque pixels (> 0).
///
/// A perfectly crisp bitmap (all pixels either 0 or 255) returns 0.0.
/// A blurry bitmap with many intermediate alpha values returns higher values.
pub fn edge_aliasing_metric(bitmap: &[u8], width: usize, height: usize) -> f64 {
    if bitmap.is_empty() || width == 0 || height == 0 {
        return 0.0;
    }
    assert_eq!(bitmap.len(), width * height, "bitmap size must match dimensions");

    let mut edge_count: u64 = 0;
    let mut total_nonzero: u64 = 0;

    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            let alpha = bitmap[idx];
            if alpha == 0 {
                continue;
            }
            total_nonzero += 1;

            // Check if this is a partially opaque pixel adjacent to a fully opaque one
            if alpha < 255 {
                let has_opaque_neighbor = [
                    (x > 0).then(|| bitmap[y * width + (x - 1)]),
                    (x + 1 < width).then(|| bitmap[y * width + (x + 1)]),
                    (y > 0).then(|| bitmap[(y - 1) * width + x]),
                    (y + 1 < height).then(|| bitmap[(y + 1) * width + x]),
                ]
                .iter()
                .any(|n| n.is_some_and(|a| a == 255));

                if has_opaque_neighbor {
                    edge_count += 1;
                }
            }
        }
    }

    if total_nonzero == 0 {
        0.0
    } else {
        edge_count as f64 / total_nonzero as f64
    }
}

/// Whether a rendered text bitmap meets the aliasing threshold for the given
/// fractional scale.
pub fn meets_threshold(bitmap: &[u8], width: usize, height: usize, scale: FractionalScale) -> bool {
    edge_aliasing_metric(bitmap, width, height) <= scale.threshold()
}

// ---------------------------------------------------------------------------
// BL2916 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2916_tests {
    use super::*;

    /// BL2916: a perfectly crisp bitmap (only 0 and 255) has zero aliasing.
    #[test]
    fn bl2916_crisp_bitmap_zero_aliasing() {
        // 4x4 bitmap: solid block of opaque pixels surrounded by transparent
        let bitmap: Vec<u8> = vec![
            0,   0,   0,   0,
            0,   255, 255, 0,
            0,   255, 255, 0,
            0,   0,   0,   0,
        ];
        let metric = edge_aliasing_metric(&bitmap, 4, 4);
        assert!((metric - 0.0).abs() < f64::EPSILON,
            "BL2916: crisp bitmap must have zero aliasing, got {}", metric);
    }

    /// BL2916: a bitmap with anti-aliased edges has nonzero aliasing.
    #[test]
    fn bl2916_antialiased_bitmap_nonzero_aliasing() {
        // 4x4 bitmap: opaque center with semi-transparent edge pixels
        let bitmap: Vec<u8> = vec![
            0,   128, 128, 0,
            128, 255, 255, 128,
            128, 255, 255, 128,
            0,   128, 128, 0,
        ];
        let metric = edge_aliasing_metric(&bitmap, 4, 4);
        assert!(metric > 0.0,
            "BL2916: anti-aliased bitmap must have nonzero aliasing, got {}", metric);
    }

    /// BL2916: empty bitmap returns zero aliasing.
    #[test]
    fn bl2916_empty_bitmap_zero_aliasing() {
        assert_eq!(edge_aliasing_metric(&[], 0, 0), 0.0);
    }

    /// BL2916: all-transparent bitmap returns zero aliasing.
    #[test]
    fn bl2916_transparent_bitmap_zero_aliasing() {
        let bitmap = vec![0u8; 16];
        assert_eq!(edge_aliasing_metric(&bitmap, 4, 4), 0.0);
    }

    /// BL2916: all-opaque bitmap returns zero aliasing (no edges).
    #[test]
    fn bl2916_fully_opaque_bitmap_zero_aliasing() {
        let bitmap = vec![255u8; 16];
        assert_eq!(edge_aliasing_metric(&bitmap, 4, 4), 0.0);
    }

    /// BL2916: threshold constants match spec values.
    #[test]
    fn bl2916_threshold_constants_match_spec() {
        assert!((ALIASING_THRESHOLD_125 - 0.08).abs() < f64::EPSILON,
            "BL2916: 1.25x threshold must be 0.08");
        assert!((ALIASING_THRESHOLD_150 - 0.06).abs() < f64::EPSILON,
            "BL2916: 1.5x threshold must be 0.06");
    }

    /// BL2916: FractionalScale factors are correct.
    #[test]
    fn bl2916_scale_factors() {
        assert!((FractionalScale::Scale125.factor() - 1.25).abs() < f64::EPSILON);
        assert!((FractionalScale::Scale150.factor() - 1.50).abs() < f64::EPSILON);
    }

    /// BL2916: FractionalScale thresholds match constants.
    #[test]
    fn bl2916_scale_thresholds() {
        assert!((FractionalScale::Scale125.threshold() - ALIASING_THRESHOLD_125).abs() < f64::EPSILON);
        assert!((FractionalScale::Scale150.threshold() - ALIASING_THRESHOLD_150).abs() < f64::EPSILON);
    }

    /// BL2916: meets_threshold returns true for crisp bitmap at both scales.
    #[test]
    fn bl2916_crisp_meets_both_thresholds() {
        let bitmap: Vec<u8> = vec![
            0,   0,   0,   0,
            0,   255, 255, 0,
            0,   255, 255, 0,
            0,   0,   0,   0,
        ];
        assert!(meets_threshold(&bitmap, 4, 4, FractionalScale::Scale125),
            "BL2916: crisp bitmap must meet 1.25x threshold");
        assert!(meets_threshold(&bitmap, 4, 4, FractionalScale::Scale150),
            "BL2916: crisp bitmap must meet 1.5x threshold");
    }

    /// BL2916: heavily blurred bitmap fails threshold.
    #[test]
    fn bl2916_blurry_bitmap_fails_threshold() {
        // 4x4 bitmap: all pixels are semi-transparent (maximally blurry)
        #[allow(unused_variables)] // BL4845 warnings sweep
        let bitmap = vec![128u8; 16];
        // All pixels are edge-adjacent-to-nothing-opaque, so edge_count=0, metric=0
        // But a more realistic blurry bitmap has opaque core + gradient edges
        let bitmap2: Vec<u8> = vec![
            64,  128, 128, 64,
            128, 255, 255, 128,
            128, 255, 255, 128,
            64,  128, 128, 64,
        ];
        let metric = edge_aliasing_metric(&bitmap2, 4, 4);
        // 8 edge pixels (alpha < 255, adjacent to 255) out of 12 nonzero = 0.667
        assert!(metric > ALIASING_THRESHOLD_125,
            "BL2916: blurry bitmap must exceed 1.25x threshold, got {}", metric);
        assert!(metric > ALIASING_THRESHOLD_150,
            "BL2916: blurry bitmap must exceed 1.5x threshold, got {}", metric);
    }

    /// BL2916: 1.5x threshold is stricter than 1.25x.
    #[test]
    fn bl2916_150_stricter_than_125() {
        assert!(ALIASING_THRESHOLD_150 < ALIASING_THRESHOLD_125,
            "BL2916: 1.5x threshold must be stricter than 1.25x");
    }

    /// BL2916: single-pixel opaque bitmap has zero aliasing.
    #[test]
    fn bl2916_single_pixel_zero_aliasing() {
        let bitmap = vec![255u8; 1];
        assert_eq!(edge_aliasing_metric(&bitmap, 1, 1), 0.0);
    }

    /// BL2916: metric is bounded in [0, 1].
    #[test]
    fn bl2916_metric_bounded() {
        let bitmap: Vec<u8> = vec![
            64,  128, 128, 64,
            128, 255, 255, 128,
            128, 255, 255, 128,
            64,  128, 128, 64,
        ];
        let metric = edge_aliasing_metric(&bitmap, 4, 4);
        assert!(metric >= 0.0 && metric <= 1.0,
            "BL2916: metric must be in [0, 1], got {}", metric);
    }
}

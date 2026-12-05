//! Fractional scale protocol support and buffer sizing (row 868).
//!
//! Implements wp_fractional_scale_v1 preferred scale computation and
//! per-output buffer allocation rules for HiDPI rendering.

/// Minimum supported scale factor.
pub const MIN_SCALE: f64 = 1.0;
/// Maximum supported scale factor.
pub const MAX_SCALE: f64 = 3.0;
/// Scale increment granularity (0.25 = 25%).
pub const SCALE_STEP: f64 = 0.25;

/// Clamp and round a scale factor to valid range and granularity.
pub fn normalize_scale(scale: f64) -> f64 {
    let clamped = scale.clamp(MIN_SCALE, MAX_SCALE);
    (clamped / SCALE_STEP).round() * SCALE_STEP
}

/// The smallest and largest scale a "Looks like" mode (docs/design/scaling-and-splash.md section 1) may imply.
pub const MIN_EXACT_SCALE: f64 = 0.5;
pub const MAX_EXACT_SCALE: f64 = 4.0;

/// A scale kept exactly: clamped to `MIN_EXACT_SCALE..=MAX_EXACT_SCALE` and rounded to the 1/120 grid of the
/// wp_fractional_scale_v1 wire format, so 1.2766 (3008 x 1692 on 4K) and 0.9375 survive where `normalize_scale` would
/// have made them 1.25 and 1.0.
pub fn exact_scale(scale: f64) -> f64 {
    if !scale.is_finite() {
        return 1.0;
    }
    (scale.clamp(MIN_EXACT_SCALE, MAX_EXACT_SCALE) * 120.0).round() / 120.0
}

/// Compute the integer ceiling scale for buffer allocation.
/// Buffers are allocated at ceil(fractional_scale) to avoid fractional pixels.
pub fn buffer_scale(fractional_scale: f64) -> u32 {
    let exact = exact_scale(fractional_scale);
    (exact - 1e-9).ceil().max(1.0) as u32
}

/// Encode a fractional scale as the wp_fractional_scale_v1 wire format
/// (scale * 120, where 120 = 1.0×).
pub fn encode_fractional_scale(scale: f64) -> u32 {
    (exact_scale(scale) * 120.0).round() as u32
}

/// Decode a wp_fractional_scale_v1 wire value back to f64.
pub fn decode_fractional_scale(wire: u32) -> f64 {
    exact_scale(wire as f64 / 120.0)
}

/// Compute the preferred fractional scale for a surface mapped to one or more outputs.
/// Returns the highest scale among all occupied outputs.
pub fn preferred_scale(output_scales: &[f64]) -> f64 {
    output_scales.iter().copied().map(exact_scale).reduce(f64::max).unwrap_or(1.0)
}

/// Compute the logical size of a buffer given its physical dimensions and scale.
pub fn logical_size_from_buffer(buffer_w: u32, buffer_h: u32, scale: f64) -> (f64, f64) {
    let s = exact_scale(scale);
    (buffer_w as f64 / s, buffer_h as f64 / s)
}

/// Compute the required buffer dimensions for a given logical size and scale.
pub fn buffer_size_from_logical(logical_w: f64, logical_h: f64, scale: f64) -> (u32, u32) {
    let s = exact_scale(scale);
    let bw = (logical_w * s).ceil() as u32;
    let bh = (logical_h * s).ceil() as u32;
    (bw.max(1), bh.max(1))
}

/// Clamp a scale factor to [MIN_SCALE, MAX_SCALE] in SCALE_STEP increments.
pub fn clamp_scale(scale: f64) -> f64 {
    normalize_scale(scale)
}

/// Encode a scale factor as the wp_fractional_scale_v1 wire value (scale × 120).
pub fn scale_to_fractional_120(scale: f64) -> u32 {
    encode_fractional_scale(scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_clamps_below_min() {
        assert!((normalize_scale(0.5) - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn normalize_clamps_above_max() {
        assert!((normalize_scale(5.0) - 3.0).abs() < f64::EPSILON);
    }

    #[test]
    fn normalize_rounds_to_quarter_steps() {
        assert!((normalize_scale(1.3) - 1.25).abs() < f64::EPSILON);
        assert!((normalize_scale(1.6) - 1.5).abs() < f64::EPSILON);
        assert!((normalize_scale(1.9) - 2.0).abs() < f64::EPSILON);
    }

    #[test]
    fn buffer_scale_is_ceiling() {
        assert_eq!(buffer_scale(1.0), 1);
        assert_eq!(buffer_scale(1.25), 2);
        assert_eq!(buffer_scale(1.5), 2);
        assert_eq!(buffer_scale(2.0), 2);
        assert_eq!(buffer_scale(2.5), 3);
    }

    #[test]
    fn fractional_scale_wire_roundtrip() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
            let wire = encode_fractional_scale(scale);
            let decoded = decode_fractional_scale(wire);
            assert!(
                (decoded - scale).abs() < 0.01,
                "scale {scale} -> wire {wire} -> decoded {decoded}"
            );
        }
    }

    #[test]
    fn preferred_scale_picks_highest() {
        assert!((preferred_scale(&[1.0, 1.5, 2.0]) - 2.0).abs() < f64::EPSILON);
        assert!((preferred_scale(&[1.0]) - 1.0).abs() < f64::EPSILON);
        assert!((preferred_scale(&[]) - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn buffer_size_from_logical_rounds_up() {
        let (w, h) = buffer_size_from_logical(1920.0, 1080.0, 1.5);
        assert_eq!(w, 2880);
        assert_eq!(h, 1620);
    }

    #[test]
    fn logical_size_from_buffer_divides_by_scale() {
        let (w, h) = logical_size_from_buffer(3840, 2160, 2.0);
        assert!((w - 1920.0).abs() < f64::EPSILON);
        assert!((h - 1080.0).abs() < f64::EPSILON);
    }

    // --- Acceptance criteria tests (hidpi-fractional-scale.md §8.3) ---

    /// Row 1: wp_fractional_scale_v1 advertises correct preferred scale.
    /// The wire encoding must round-trip for all valid fractional steps,
    /// and preferred_scale must return the highest among multiple outputs.
    #[test]
    fn row1_preferred_scale_wire_encoding_covers_all_steps() {
        // All valid fractional steps in [1.0, 3.0] at 0.25 granularity
        let steps = [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 2.75, 3.0];
        for &s in &steps {
            let wire = encode_fractional_scale(s);
            let back = decode_fractional_scale(wire);
            assert!(
                (back - s).abs() < f64::EPSILON,
                "wire roundtrip failed for {s}: got {back} (wire={wire})"
            );
        }
        // Multi-output: preferred is max
        assert!((preferred_scale(&[1.25, 1.75]) - 1.75).abs() < f64::EPSILON);
        assert!((preferred_scale(&[2.0, 1.0, 1.5]) - 2.0).abs() < f64::EPSILON);
    }

    /// Row 2: Legacy clients receive integer ceil(scale) via wl_output.scale.
    /// buffer_scale() returns ceil(normalize_scale(f)) for fractional values.
    #[test]
    fn row2_legacy_clients_get_integer_ceil_scale() {
        // Fractional scales map to the next integer for wl_output.scale
        assert_eq!(buffer_scale(1.25), 2, "1.25 -> ceil 2");
        assert_eq!(buffer_scale(1.5), 2, "1.5 -> ceil 2");
        assert_eq!(buffer_scale(1.75), 2, "1.75 -> ceil 2");
        assert_eq!(buffer_scale(2.25), 3, "2.25 -> ceil 3");
        assert_eq!(buffer_scale(2.5), 3, "2.5 -> ceil 3");
        // Whole scales pass through unchanged
        assert_eq!(buffer_scale(1.0), 1);
        assert_eq!(buffer_scale(2.0), 2);
        assert_eq!(buffer_scale(3.0), 3);
    }

    /// Row 3: Buffer allocation uses ceil(scale) to avoid fractional pixels.
    #[test]
    fn row3_buffer_allocation_avoids_fractional_pixels() {
        // At 1.5x, a 1920x1080 logical surface needs 2880x1620 physical pixels
        let (bw, bh) = buffer_size_from_logical(1920.0, 1080.0, 1.5);
        assert_eq!(bw, 2880);
        assert_eq!(bh, 1620);
        // Reverse: physical / scale = logical
        let (lw, lh) = logical_size_from_buffer(2880, 1620, 1.5);
        assert!((lw - 1920.0).abs() < f64::EPSILON);
        assert!((lh - 1080.0).abs() < f64::EPSILON);
        // Edge case: very small logical size still produces at least 1px buffer
        let (w, h) = buffer_size_from_logical(0.1, 0.1, 1.5);
        assert!(w >= 1 && h >= 1);
    }
}

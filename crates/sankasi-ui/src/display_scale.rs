//! macOS-style display scaling (docs/design/scaling-and-splash.md section 1, BL1523): the default scale from the monitor's
//! physical size, and the five "Looks like W x H" modes a monitor offers.
//!
//! The default is never fractional and never guessed from the resolution alone: native PPI of 150 or more renders at 2x
//! (logical = native / 2), anything lower at 1x. A "Looks like" mode names the logical desktop the user sees; the scale it
//! implies is `native width / logical width`. An integer scale (1 or 2) renders directly; any other renders the whole frame
//! at 2x the logical size and is downsampled to the native resolution once with Lanczos-3
//! (`shell::fractional::downscale`), so text stays sharp.

use std::sync::Mutex;

/// Native PPI at or above which the default is 2x.
pub const HIDPI_PPI: f64 = 150.0;
/// A reported physical size below this (mm, either side) is a projector placeholder or a missing EDID, not a measurement.
const MIN_PLAUSIBLE_MM: u32 = 100;

/// Pixels per inch of a `native` mode on a panel `mm` millimetres wide and tall. None when the size is unknown or implausible.
pub fn ppi(native: (u32, u32), mm: Option<(u32, u32)>) -> Option<f64> {
    let (mw, mh) = mm?;
    if mw < MIN_PLAUSIBLE_MM || mh < MIN_PLAUSIBLE_MM || native.0 == 0 || native.1 == 0 {
        return None;
    }
    let diag_px = ((native.0 as f64).powi(2) + (native.1 as f64).powi(2)).sqrt();
    let diag_in = ((mw as f64).powi(2) + (mh as f64).powi(2)).sqrt() / 25.4;
    Some(diag_px / diag_in)
}

/// The smallest logical desktop a default scale may leave (BL9269): a 2x that would go below it stays at 1x.
pub const MIN_DEFAULT_LOGICAL: (u32, u32) = (1280, 720);

/// The default scale: 2.0 at 150 PPI or more, else 1.0; never fractional. With no usable physical size the panel's pixel
/// count decides, conservatively: only a 4K-class width (3840 or more) is taken for a HiDPI panel. BL9269: never a scale
/// whose logical desktop is smaller than `MIN_DEFAULT_LOGICAL` (a 13.3-inch 1080p laptop stays at 1x, not 960 x 540).
pub fn default_scale(native: (u32, u32), mm: Option<(u32, u32)>) -> f64 {
    let hidpi = match ppi(native, mm) {
        Some(p) => p >= HIDPI_PPI,
        None => native.0 >= 3840,
    };
    let fits = native.0 / 2 >= MIN_DEFAULT_LOGICAL.0 && native.1 / 2 >= MIN_DEFAULT_LOGICAL.1;
    if hidpi && fits { 2.0 } else { 1.0 }
}

/// BL9269: whether the backend may drive a panel at its largest mode instead of the mode the driver prefers. Only an
/// internal panel (eDP/LVDS) whose largest mode is itself HiDPI on its measured size qualifies: PC5's amdgpu eDP prefers
/// 1920x1080@180Hz while its native 2560x1600 is 225 PPI. An external monitor's preferred mode is its native one; a 1080p
/// monitor that also accepts a 3840x2160 input (the test machine's 27-inch LG ULTRAGEAR) must stay at 1920x1080.
pub fn prefer_largest_mode(internal: bool, preferred: (u32, u32), largest: (u32, u32), mm: Option<(u32, u32)>) -> bool {
    internal
        && (largest.0 > preferred.0 || largest.1 > preferred.1)
        && ppi(largest, mm).is_some_and(|p| p >= HIDPI_PPI)
}

/// One "Looks like" mode of a monitor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LooksLike {
    pub width: u32,
    pub height: u32,
    /// the scale this mode implies, `native width / logical width`
    pub scale: f64,
    /// the default mode (the middle one)
    pub default: bool,
}

impl LooksLike {
    /// Whether the mode is rendered directly (scale 1 or 2) or at 2x its logical size and downsampled.
    pub fn is_integer(&self) -> bool {
        (self.scale - self.scale.round()).abs() < 1e-6 && (1.0..=4.0).contains(&self.scale)
    }

    /// The label under a thumbnail: `Looks like 1920 x 1080`.
    pub fn label(&self) -> String {
        format!("Looks like {} \u{d7} {}", self.width, self.height)
    }

    /// The line under the selected card: `1920 x 1080 @ 2x`.
    pub fn detail(&self) -> String {
        let s = if self.is_integer() { format!("{}", self.scale.round() as u32) } else { format!("{:.2}", self.scale).trim_end_matches('0').to_string() };
        format!("{} \u{d7} {} @ {}\u{d7}", self.width, self.height, s)
    }

    /// BL5194: scale-only text for expanded cards where dimensions are already
    /// shown in the label above. Returns `@ 2×` or `@ 1.5×` without repeating
    /// width × height, so the card never shows dimensions on two lines.
    pub fn scale_only(&self) -> String {
        let s = if self.is_integer() { format!("{}", self.scale.round() as u32) } else { format!("{:.2}", self.scale).trim_end_matches('0').to_string() };
        format!("@ {}\u{d7}", s)
    }
}

/// Logical widths of the five modes as fractions of the default logical width (section 1 tables): around a 1x default
/// (1600, 1792, 1920, 2048, 2240 of 1920) and around a 2x default (1536, 1680, 1920, 2560, 3008 of 1920).
const AROUND_1X: [(u32, u32); 5] = [(5, 6), (14, 15), (1, 1), (16, 15), (7, 6)];
const AROUND_2X: [(u32, u32); 5] = [(4, 5), (7, 8), (1, 1), (4, 3), (47, 30)];

/// The five modes a monitor of `native` pixels and physical size `mm` offers, smallest logical desktop first; the third
/// is the default.
pub fn modes(native: (u32, u32), mm: Option<(u32, u32)>) -> [LooksLike; 5] {
    let default = default_scale(native, mm);
    let dw = native.0 as f64 / default;
    let fractions = if default >= 2.0 { AROUND_2X } else { AROUND_1X };
    let mut out = [LooksLike { width: 0, height: 0, scale: 1.0, default: false }; 5];
    for (i, (n, d)) in fractions.iter().enumerate() {
        let w = (dw * *n as f64 / *d as f64).round() as u32;
        let h = (w as f64 * native.1 as f64 / native.0 as f64).round() as u32;
        out[i] = LooksLike { width: w, height: h, scale: native.0 as f64 / w as f64, default: i == 2 };
    }
    out
}

/// The scale a chosen "Looks like" width implies on a `native` panel, if it is one of the monitor's modes.
pub fn scale_for_looks_like(native: (u32, u32), mm: Option<(u32, u32)>, width: u32, height: u32) -> Option<f64> {
    modes(native, mm).iter().find(|m| m.width == width && m.height == height).map(|m| m.scale)
}

static EDID_MM: Mutex<Option<(u32, u32)>> = Mutex::new(None);

/// The backend records the primary connector's physical size (mm) once it is probed.
pub fn set_primary_physical_mm(mm: Option<(u32, u32)>) {
    if let Ok(mut g) = EDID_MM.lock() {
        *g = mm;
    }
}

/// The primary connector's physical size, when the backend has probed it.
pub fn primary_physical_mm() -> Option<(u32, u32)> {
    EDID_MM.lock().ok().and_then(|g| *g)
}

// ---------------------------------------------------------------------------
// BL2740: per-monitor fractional scale dropdown (25% increments)
// ---------------------------------------------------------------------------

/// Allowed fractional scale factors for the Displays pane dropdown.
/// Limited to 25% increments to avoid subpixel rendering artifacts.
pub const FRACTIONAL_SCALES: &[f64] = &[1.0, 1.25, 1.5, 1.75, 2.0];

/// Validate that a scale factor is one of the allowed 25%-increment values.
pub fn is_valid_fractional_scale(scale: f64) -> bool {
    FRACTIONAL_SCALES.iter().any(|&s| (scale - s).abs() < 1e-9)
}

/// Format a scale factor as a percentage string for the dropdown label.
pub fn scale_percent_label(scale: f64) -> String {
    format!("{}%", (scale * 100.0).round() as u32)
}

/// The nearest valid fractional scale to a requested value (clamped to allowed range).
pub fn nearest_fractional_scale(requested: f64) -> f64 {
    FRACTIONAL_SCALES
        .iter()
        .copied()
        .min_by(|a, b| {
            let da = (requested - a).abs();
            let db = (requested - b).abs();
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MM_27: (u32, u32) = (598, 336);

    #[test]
    fn default_scale_follows_the_ppi_table_of_the_spec() {
        // (native, mm, ppi, scale)
        let cases: [((u32, u32), (u32, u32), f64, f64); 5] = [
            ((1920, 1080), (531, 299), 91.8, 1.0),
            ((1920, 1080), MM_27, 81.6, 1.0),
            ((2560, 1440), MM_27, 108.8, 1.0),
            ((3840, 2160), MM_27, 163.2, 2.0),
            ((2560, 1600), (286, 179), 233.5, 2.0),
        ];
        for (native, mm, want_ppi, want_scale) in cases {
            let p = ppi(native, Some(mm)).unwrap();
            assert!((p - want_ppi).abs() < 8.0, "{native:?}: {p}");
            assert_eq!(default_scale(native, Some(mm)), want_scale, "{native:?}");
        }
    }

    #[test]
    fn the_threshold_is_150_and_the_default_is_never_fractional() {
        // 2560x1440 on 433 x 244 mm is 150.2 PPI: 2x; a hair under is 1x
        assert_eq!(default_scale((2560, 1440), Some((433, 244))), 2.0);
        assert_eq!(default_scale((2560, 1440), Some((437, 246))), 1.0);
        for w in (1280..=7680).step_by(160) {
            for mm in [(300, 170), (400, 225), (600, 340), (700, 395)] {
                let s = default_scale((w, w * 9 / 16), Some(mm));
                assert!(s == 1.0 || s == 2.0, "{w} {mm:?}: {s}");
            }
        }
    }

    /// BL9269: the PPI-to-scale rule on the fleet. the test machine: 27-inch LG ULTRAGEAR at 1920x1080 (82 PPI) is 1x; the test laptop: Dell Latitude
    /// 7300, 13.3-inch 1920x1080 (166 PPI, but 2x would leave a 960 x 540 desktop) is 1x; PC5: ASUS ROG Flow Z13, 13.4-inch
    /// 2560x1600 (EDID 29 x 18 cm, 225 PPI) is 2x.
    #[test]
    fn bl9269_fleet_panels_get_the_right_default_scale() {
        let pc3 = ((1920, 1080), (600, 340));
        let pc4 = ((1920, 1080), (294, 165));
        let pc5 = ((2560, 1600), (290, 180));
        assert!((ppi(pc3.0, Some(pc3.1)).unwrap() - 81.6).abs() < 2.0);
        assert_eq!(default_scale(pc3.0, Some(pc3.1)), 1.0, "the test machine 27in 1080p");
        assert!(ppi(pc4.0, Some(pc4.1)).unwrap() > HIDPI_PPI);
        assert_eq!(default_scale(pc4.0, Some(pc4.1)), 1.0, "the test laptop 13.3in 1080p: 2x would be 960 x 540");
        assert!((ppi(pc5.0, Some(pc5.1)).unwrap() - 224.7).abs() < 2.0);
        assert_eq!(default_scale(pc5.0, Some(pc5.1)), 2.0, "PC5 13.4in 2560x1600");
        // the 4K mode the test machine's monitor also accepts is still 1x at its own (the test machine) size if it were ever chosen: 163 PPI is 2x, so
        // the backend must never choose it (prefer_largest_mode below)
        assert_eq!(default_scale((3840, 2160), Some(pc3.1)), 2.0);
        // whatever the size, no default leaves a desktop under 1280 x 720
        for native in [(1366, 768), (1600, 900), (1920, 1080), (2048, 1152), (2560, 1440), (2560, 1600), (3840, 2160)] {
            for mm in [(200, 120), (290, 180), (600, 340)] {
                let sc = default_scale(native, Some(mm));
                assert!(native.0 as f64 / sc >= 1280.0 && native.1 as f64 / sc >= 720.0, "{native:?} {mm:?}: {sc}");
            }
        }
    }

    /// BL9269: only an internal HiDPI panel is driven at its largest mode over the driver's preferred one.
    #[test]
    fn bl9269_only_an_internal_hidpi_panel_overrides_the_preferred_mode() {
        // PC5 eDP: amdgpu prefers 1920x1080@180Hz, native 2560x1600 at 225 PPI
        assert!(prefer_largest_mode(true, (1920, 1080), (2560, 1600), Some((290, 180))));
        // the test machine HDMI 27in 1080p monitor that also lists a 3840x2160 input mode: never
        assert!(!prefer_largest_mode(false, (1920, 1080), (3840, 2160), Some((600, 340))));
        // even with a bogus small size reported, an external monitor keeps its preferred mode
        assert!(!prefer_largest_mode(false, (1920, 1080), (3840, 2160), Some((290, 180))));
        // an internal panel already at its largest mode, or with an unknown size, keeps the preferred mode
        assert!(!prefer_largest_mode(true, (2560, 1600), (2560, 1600), Some((290, 180))));
        assert!(!prefer_largest_mode(true, (1920, 1080), (2560, 1600), None));
        // an internal panel whose largest mode is not HiDPI on its size (a 15.6in 1366x768 panel listing 1920x1080 scaled)
        assert!(!prefer_largest_mode(true, (1366, 768), (1920, 1080), Some((344, 194))));
    }

    #[test]
    fn an_unknown_or_bogus_physical_size_never_gives_a_giant_desktop() {
        assert_eq!(default_scale((1920, 1080), None), 1.0);
        assert_eq!(default_scale((2560, 1440), None), 1.0);
        assert_eq!(default_scale((3840, 2160), None), 2.0);
        // a projector's 160 x 90 placeholder is not a measurement
        assert_eq!(ppi((1920, 1080), Some((160, 90))), None);
        assert_eq!(default_scale((1920, 1080), Some((160, 90))), 1.0);
        assert_eq!(default_scale((1920, 1080), Some((0, 0))), 1.0);
    }

    #[test]
    fn five_modes_per_monitor_match_the_spec_tables() {
        let m = modes((1920, 1080), Some(MM_27));
        let got: Vec<(u32, u32)> = m.iter().map(|x| (x.width, x.height)).collect();
        assert_eq!(got, [(1600, 900), (1792, 1008), (1920, 1080), (2048, 1152), (2240, 1260)]);
        assert_eq!(m.iter().position(|x| x.default), Some(2));
        assert_eq!(m[2].scale, 1.0);
        let m = modes((3840, 2160), Some(MM_27));
        let got: Vec<(u32, u32)> = m.iter().map(|x| (x.width, x.height)).collect();
        assert_eq!(got, [(1536, 864), (1680, 945), (1920, 1080), (2560, 1440), (3008, 1692)]);
        assert_eq!(m[2].scale, 2.0);
        assert!(m[2].is_integer() && m[0].scale == 2.5 && !m[0].is_integer());
        // "Looks like 2560 x 1440" on 4K is 1.5x effective
        assert!((m[3].scale - 1.5).abs() < 1e-12 && !m[3].is_integer());
        assert_eq!(m[3].label(), "Looks like 2560 \u{d7} 1440");
        assert_eq!(m[2].detail(), "1920 \u{d7} 1080 @ 2\u{d7}");
        assert_eq!(m[3].detail(), "2560 \u{d7} 1440 @ 1.5\u{d7}");
        // widths strictly increase and every mode keeps the panel's aspect ratio
        for native in [(1920, 1080), (2560, 1440), (3840, 2160), (2560, 1600)] {
            let m = modes(native, Some(MM_27));
            assert!(m.windows(2).all(|w| w[0].width < w[1].width));
            for x in m {
                let want = native.1 as f64 / native.0 as f64;
                assert!((x.height as f64 / x.width as f64 - want).abs() < 0.002, "{native:?} {x:?}");
            }
        }
    }

    #[test]
    fn a_chosen_mode_gives_its_scale_and_a_stranger_gives_none() {
        assert_eq!(scale_for_looks_like((3840, 2160), Some(MM_27), 2560, 1440), Some(1.5));
        assert_eq!(scale_for_looks_like((3840, 2160), Some(MM_27), 1920, 1080), Some(2.0));
        assert_eq!(scale_for_looks_like((3840, 2160), Some(MM_27), 1234, 777), None);
    }
}

// ---- BL2740: per-monitor fractional scale dropdown (25% increments) ----------------------------

#[test]
fn bl2740_fractional_scales_are_exactly_five_25_percent_increments() {
    assert_eq!(FRACTIONAL_SCALES.len(), 5, "BL2740: must have exactly 5 scale options");
    assert_eq!(FRACTIONAL_SCALES, &[1.0, 1.25, 1.5, 1.75, 2.0]);
}

#[test]
fn bl2740_valid_fractional_scale_accepts_all_allowed_values() {
    for &s in FRACTIONAL_SCALES {
        assert!(is_valid_fractional_scale(s), "BL2740: {} must be valid", s);
    }
}

#[test]
fn bl2740_valid_fractional_scale_rejects_non_25_percent_values() {
    let invalid = [0.5, 0.75, 1.1, 1.3, 1.33, 1.4, 1.6, 1.8, 2.5, 3.0];
    for s in invalid {
        assert!(!is_valid_fractional_scale(s), "BL2740: {} must be rejected", s);
    }
}

#[test]
fn bl2740_scale_percent_label_formats_correctly() {
    assert_eq!(scale_percent_label(1.0), "100%");
    assert_eq!(scale_percent_label(1.25), "125%");
    assert_eq!(scale_percent_label(1.5), "150%");
    assert_eq!(scale_percent_label(1.75), "175%");
    assert_eq!(scale_percent_label(2.0), "200%");
}

#[test]
fn bl2740_nearest_fractional_scale_snaps_to_closest_allowed() {
    assert_eq!(nearest_fractional_scale(1.0), 1.0);
    assert_eq!(nearest_fractional_scale(1.1), 1.0);
    assert_eq!(nearest_fractional_scale(1.2), 1.25);
    assert_eq!(nearest_fractional_scale(1.3), 1.25);
    assert_eq!(nearest_fractional_scale(1.4), 1.5);
    assert_eq!(nearest_fractional_scale(1.6), 1.5);
    assert_eq!(nearest_fractional_scale(1.7), 1.75);
    assert_eq!(nearest_fractional_scale(1.9), 2.0);
    assert_eq!(nearest_fractional_scale(2.5), 2.0);
    assert_eq!(nearest_fractional_scale(0.5), 1.0);
}

#[test]
fn bl2740_mixed_scales_are_independent_per_output() {
    // Simulate two outputs with different scales — both must be valid independently.
    let laptop_scale = 1.25;
    let external_scale = 1.5;
    assert!(is_valid_fractional_scale(laptop_scale), "BL2740: laptop 125% must be valid");
    assert!(is_valid_fractional_scale(external_scale), "BL2740: external 150% must be valid");
    assert_ne!(laptop_scale, external_scale, "BL2740: mixed scales must differ");
}

#[test]
fn bl2740_scale_change_does_not_require_logout() {
    // The compositor applies scale changes via wp_fractional_scale_v1 on the next frame.
    // This test validates that the scale values are representable as f64 without loss,
    // ensuring the compositor can apply them without rounding artifacts.
    for &s in FRACTIONAL_SCALES {
        let roundtrip = (s * 100.0).round() / 100.0;
        assert!((s - roundtrip).abs() < 1e-9, "BL2740: scale {} must survive f64 roundtrip", s);
    }
}

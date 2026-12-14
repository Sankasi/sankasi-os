//! BL1438: right-cluster date width comes from real shaped-text measurement.
use crate::bar::{BarLayout, ClockFormat, Element};
use crate::text::TextRenderer;

fn date_slot(layout: &BarLayout) -> (String, f32, f32) {
    let (e, x, _, w) = layout.elements.iter().find(|e| matches!(e.0, Element::DateTime(_))).unwrap();
    let Element::DateTime(label) = e else { unreachable!() };
    (label.clone(), *x, *w)
}

/// compute() must ignore a (wildly wrong) caller estimate for the clock and
/// reserve exactly measure_line + padding, at scale 2 (3840 physical px).
#[test]
fn bl1438_date_width_uses_measure_line_not_estimate_at_scale_2() {
    for format in [ClockFormat::TwentyFour, ClockFormat::Twelve] {
        let mut layout = BarLayout::new();
        let estimate = |t: &str| t.len() as f32 * 40.0;
        layout.compute(3840.0, 28.0, &[], "Files", &estimate, 0, "us", &["us".into()], format);
        let (label, x, w) = date_slot(&layout);
        let real = TextRenderer::new(13.0).measure_line(&label);
        // BL4125: edge_pad is 13 px per design defect-hunt review (was 8 px)
        assert!((w - real - 13.0).abs() < 0.001, "{label}: slot {w} vs shaped {real}+13");
        assert!(w < label.len() as f32 * 40.0 / 2.0, "estimate must not leak into the slot");
        assert!(x >= 0.0 && x + w <= 3840.0);
    }
}

/// The widest possible tabular strings (all 8s, longest month/weekday) must
/// fit their slot: no neighbouring right-cluster element overlaps the date.
#[test]
fn bl1438_longest_date_string_slot_encloses_shaped_advance_without_overlap() {
    let mut t = TextRenderer::new(13.0);
    let longest = ["Wed 28 Sep 88:88 PM", "Wed 28 Sep 88:88", "Mon 28 May 88:88 PM"];
    let widest = longest.iter().map(|s| t.measure_line(s)).fold(0.0_f32, f32::max);
    let narrow = t.measure_line("Mon 1 Jan 1:11");
    assert!(widest > narrow + 20.0, "shaping must distinguish widths: {widest} vs {narrow}");
    for format in [ClockFormat::TwentyFour, ClockFormat::Twelve] {
        let mut layout = BarLayout::new();
        layout.compute(3840.0, 28.0, &[], "Files", &|s: &str| s.len() as f32 * 7.0, 0, "us", &["us".into()], format);
        let (label, x, w) = date_slot(&layout);
        // BL4125: edge_pad is 13 px per design defect-hunt review (was 8 px)
        assert!(w >= t.measure_line(&label) + 13.0 - 0.001);
        let mut right: Vec<_> = layout.elements.iter()
            .filter(|e| !matches!(e.0, Element::AppGrid | Element::AppMenu | Element::AppIcon { .. } | Element::CentreTitle { .. }))
            .map(|e| (e.1, e.1 + e.3)).collect();
        right.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for p in right.windows(2) {
            assert!(p[1].0 >= p[0].1 - 0.001, "overlap near date at x={x}: {p:?}");
        }
    }
}

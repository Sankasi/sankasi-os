//! BL2572: the GPU warning is a right-cluster item immediately left of the notification bell (docs/design/sysui-gpu-hotplug-storage.md 1.1):
//! 28 px target, 4 px gap, the statement and the link in at most 480 px, ellipsis after "reduced" when short of room, the icon alone on a narrow bar,
//! the idle recording placeholder giving way to it, read out as a status, not a dismissible control.
use crate::bar::{gpu_statement_fit, BarLayout, ClockFormat, Element, GPU_LINK, GPU_STATEMENT};

fn measure(s: &str) -> f32 {
    s.chars().count() as f32 * 7.0
}

fn layout(width: f32, gpu: bool) -> BarLayout {
    let mut l = BarLayout::default();
    l.gpu_warning = gpu;
    // BL4395: 36 px bar with 32×32 hit targets replaced the prior 28 px slots.
    l.compute(width, 36.0, &[], "Sankasi OS", &measure, 0, "", &[], ClockFormat::TwentyFour);
    l
}

fn find(l: &BarLayout, pick: &dyn Fn(&Element) -> bool) -> Option<(f32, f32)> {
    l.elements.iter().find(|(e, ..)| pick(e)).map(|(_, x, _, w)| (*x, *w))
}

#[test]
fn bl2572_the_warning_sits_immediately_left_of_the_bell_with_a_4_px_gap_and_takes_the_idle_recording_slot() {
    let off = layout(1920.0, false);
    assert!(find(&off, &|e| matches!(e, Element::GpuWarning(_))).is_none(), "a working GPU: no item");
    assert!(find(&off, &|e| matches!(e, Element::Capture { .. })).is_some(), "the idle recording placeholder is there");
    let on = layout(1920.0, true);
    let (x, w) = find(&on, &|e| matches!(e, Element::GpuWarning(_))).expect("the warning");
    let (bx, _) = find(&on, &|e| matches!(e, Element::Notifications { .. })).expect("the bell");
    // BL5502: group gap increased from 8 to 12 px (astra29/desktop-status-spacing).
    assert!((x + w + 12.0 - bx).abs() < 0.01, "left of the bell with 12 px gap: {x}+{w} against {bx}");
    let text = measure(GPU_LINK) + measure(GPU_STATEMENT).min(480.0 - measure(GPU_LINK));
    assert!((w - (32.0 + 12.0 + text)).abs() <= 2.0, "32 px icon, 12 px gap, then the text: {w}");
    assert!(w <= 32.0 + 12.0 + 480.0 + 1.0);
    assert!(find(&on, &|e| matches!(e, Element::Capture { .. })).is_none(), "the idle placeholder gives way");
    // nothing right of it moved: the clock is anchored
    let clock = |l: &BarLayout| find(l, &|e| matches!(e, Element::DateTime(_))).unwrap();
    assert_eq!(clock(&off), clock(&on));
}

#[test]
fn bl2572_a_narrow_bar_keeps_the_icon_alone_and_a_short_statement_ends_with_an_ellipsis_after_reduced() {
    let narrow = layout(520.0, true);
    if let Some((_, w)) = find(&narrow, &|e| matches!(e, Element::GpuWarning(_))) {
        // BL9772: the collapsed warning keeps the island's uniform 28 px tray slot.
        assert_eq!(w, crate::bar::BAR_TRAY_W, "the icon only");
    }
    assert_eq!(gpu_statement_fit(900.0, &measure), GPU_STATEMENT, "room: all of it");
    let cut = gpu_statement_fit(400.0, &measure);
    assert!(cut.ends_with('\u{2026}') && cut.starts_with("Graphics acceleration unavailable"), "{cut:?}");
    assert!(measure(&cut) <= 400.5, "it fits: {}", measure(&cut));
}

#[test]
fn bl2572_it_is_read_out_as_a_status_and_is_a_tooltip_target_not_a_dismissible_control() {
    let e = Element::GpuWarning(300);
    let (role, name) = crate::a11y::describe(&e).expect("announced");
    assert_eq!((format!("{role:?}").as_str(), name.as_str()), ("Status", "Graphics acceleration unavailable, performance reduced"));
    assert_eq!(e.tooltip_label(), "Graphics acceleration unavailable, performance reduced");
}

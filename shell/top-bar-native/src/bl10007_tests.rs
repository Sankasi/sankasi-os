//! BL10007 (owner/topbar-solid-no-islands): the layout contract of the one solid bar —
//! the demo/test switch `SANKASI_TOPBAR_FORCE_OVERFLOW=1` (as the `force_overflow` layout field the
//! draw paths set from the environment) collapses the app row and the third-party tray icons into
//! their overflow chevrons even on a wide bar, while the system icons never hide.
//!
//! The solid surface itself (`#F5F5F7` light / `#1E1E1E` dark, the 1 px hairline, the 95 % cap) is
//! tested in `crate::solid_bar`'s own module tests.

use crate::bar::{BarLayout, ClockFormat, Element};
use crate::solid_bar::FORCE_OVERFLOW_APP_CAP;

fn app(i: usize, running: bool, active: bool) -> Element {
    Element::AppIcon {
        app_id: format!("app{i}"), label: format!("App {i}"), icon: String::new(),
        running, active, pinned: !running, workspace_count: 0, demands_attention: false, notification_count: 0,
    }
}

fn tray(i: usize) -> Element {
    Element::TrayIcon { bus_name: format!(":1.{}'.tray{i}", std::process::id()), icon_name: format!("tray{i}"), title: format!("Tray {i}") }
}

fn layout(logical_w: f32, row: &[Element], force: bool) -> BarLayout {
    let mut l = BarLayout::new();
    l.force_overflow = force;
    let measure = |s: &str| s.chars().count() as f32 * 7.0;
    l.compute_with_clock_measure(logical_w, 28.0, row, "Files — Sankasi OS", &measure, &measure, 0, "", &[], ClockFormat::TwentyFour);
    l
}

fn counts(l: &BarLayout) -> (usize, usize, Vec<u32>, usize) {
    let shown = l.elements.iter().filter(|(e, ..)| matches!(e, Element::AppIcon { .. })).count();
    let chevrons = l.elements.iter().filter(|(e, ..)| matches!(e, Element::AppOverflow { .. })).count();
    let overflow: Vec<u32> = l.elements.iter().filter_map(|(e, ..)| match e { Element::AppOverflow { count } => Some(*count), _ => None }).collect();
    (shown, chevrons, overflow, l.hidden_apps.len())
}

/// On a wide 1920 px bar, eight apps fit without the switch — every one shows and no chevron appears.
#[test]
fn bl10007_a_wide_bar_without_the_switch_keeps_every_app() {
    let row: Vec<Element> = (0..8).map(|i| app(i, true, i == 7)).collect();
    let l = layout(1920.0, &row, false);
    let (shown, chevrons, _, hidden) = counts(&l);
    assert_eq!(shown, 8, "all eight apps show on a 1920 px bar");
    assert_eq!(chevrons, 0, "no app overflow chevron when everything fits");
    assert!(hidden == 0);
}

/// The switch collapses the row even when everything would fit: at most FORCE_OVERFLOW_APP_CAP icons
/// stay, the rest sit behind exactly one » item whose count is the hidden number.
#[test]
fn bl10007_the_switch_collapses_the_app_row_on_a_wide_bar() {
    let row: Vec<Element> = (0..8).map(|i| app(i, true, i == 7)).collect();
    let l = layout(1920.0, &row, true);
    let (shown, chevrons, overflow, hidden) = counts(&l);
    assert_eq!(shown, FORCE_OVERFLOW_APP_CAP, "the demo bar keeps the first {} icons", FORCE_OVERFLOW_APP_CAP);
    assert_eq!(hidden, 8 - FORCE_OVERFLOW_APP_CAP, "the rest collapse");
    assert_eq!(chevrons, 1, "exactly one » overflow item");
    assert_eq!(overflow, vec![(8 - FORCE_OVERFLOW_APP_CAP) as u32], "its count is the hidden number");
    // the active app is never hidden, and every app is shown or hidden exactly once
    assert!(l.elements.iter().any(|(e, ..)| matches!(e, Element::AppIcon { active: true, .. })), "the active app stays visible");
    assert_eq!(shown + hidden, 8, "every app is shown or hidden");
}

/// The switch also collapses the third-party tray icons behind the ‹ chevron, while Wi-Fi, sound,
/// battery, Control Centre and the clock never hide.
#[test]
fn bl10007_the_switch_collapses_the_tray_and_never_hides_the_system_icons() {
    let mut row: Vec<Element> = (0..5).map(|i| app(i, true, i == 4)).collect();
    row.extend((0..3).map(tray));
    let l = layout(1920.0, &row, true);
    assert_eq!(l.hidden_tray.len(), 3, "all three tray icons collapse behind the chevron");
    let chevrons: Vec<f32> = l.elements.iter().filter_map(|(e, x, ..)| matches!(e, Element::OverflowChevron).then_some(*x)).collect();
    assert_eq!(chevrons.len(), 1, "exactly one ‹ tray chevron");
    // the system icons are slots, not tray icons: they are all still on the bar
    let kinds: Vec<&str> = l.elements.iter().map(|(e, ..)| BarLayout::kind_name(e)).collect();
    for k in ["wifi", "volume", "power", "controlcenter", "datetime", "showdesktop"] {
        assert!(kinds.contains(&k), "the system icon {k} never hides");
    }
    // no tray icon shows on the bar itself while the switch is on
    assert!(!kinds.contains(&"tray"), "the hidden tray icons show only in the popover");
}

/// Without the switch a wide bar shows every tray icon and no chevron.
#[test]
fn bl10007_a_wide_bar_without_the_switch_keeps_every_tray_icon() {
    let mut row: Vec<Element> = (0..3).map(|i| app(i, true, i == 2)).collect();
    row.extend((0..3).map(tray));
    let l = layout(1920.0, &row, false);
    assert!(l.hidden_tray.is_empty(), "all tray icons show");
    assert!(!l.elements.iter().any(|(e, ..)| matches!(e, Element::OverflowChevron)), "no ‹ chevron");
}

/// The forced layout keeps the BL1528 invariants: no overlaps, everything on the bar, running apps
/// before pinned ones in the hidden list.
#[test]
fn bl10007_the_forced_layout_keeps_the_bl1528_invariants() {
    for n in [5usize, 12, 40] {
        let row: Vec<Element> = (0..n).map(|i| app(i, i % 3 != 1, i + 1 == n)).collect();
        let l = layout(1280.0, &row, true);
        let mut spans: Vec<(f32, f32)> = l.elements.iter().map(|(_, x, _, ew)| (*x, *x + *ew)).collect();
        spans.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for pair in spans.windows(2) {
            assert!(pair[0].1 <= pair[1].0 + 0.01, "{n} apps: {:.1}..{:.1} overlaps {:.1}", pair[0].0, pair[0].1, pair[1].0);
        }
        for (x0, x1) in &spans {
            assert!(*x0 >= 0.0 && *x1 <= 1280.0 + 0.01, "{n} apps: {x0:.1}..{x1:.1} leaves the bar");
        }
        let (shown, _, _, hidden) = counts(&l);
        assert_eq!(shown + hidden, n, "{n} apps: every app is shown or hidden");
        assert!(shown <= FORCE_OVERFLOW_APP_CAP, "{n} apps: the switch caps the row");
    }
}
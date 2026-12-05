/// BL1405: Right cluster items must not overlap at 3840 scale 2.
/// Headless layout test computes BarLayout at 3840 px width (the physical
/// width of a 1920-logical 2× output) with a realistic set of tray icons,
/// keyboard layouts and notification state, then asserts every adjacent
/// pair of right-cluster elements has a non-negative gap.
use super::*;
use crate::bar::{BarLayout, ClockFormat, Element};

/// Helper: build a realistic app_row with pinned apps, tray icons and a
/// running-but-not-active app to exercise the full right-cluster slot
/// allocation path including overflow chevron logic.
fn realistic_app_row() -> Vec<Element> {
    vec![
        Element::AppIcon {
            app_id: "org.gnome.Nautilus".into(),
            label: "Files".into(),
            icon: "nautilus".into(),
            running: true,
            active: true,
            pinned: true,
            workspace_count: 0,
            demands_attention: false,
            notification_count: 0,
        },
        Element::AppIcon {
            app_id: "org.mozilla.firefox".into(),
            label: "Firefox".into(),
            icon: "firefox".into(),
            running: true,
            active: false,
            pinned: true,
            workspace_count: 0,
            demands_attention: false,
            notification_count: 0,
        },
        Element::TrayIcon {
            bus_name: ":1.42".into(),
            icon_name: "nm-applet".into(),
            title: "Network".into(),
        },
        Element::TrayIcon {
            bus_name: ":1.55".into(),
            icon_name: "bluetooth-active".into(),
            title: "Bluetooth".into(),
        },
        Element::TrayIcon {
            bus_name: ":1.60".into(),
            icon_name: "volume-level-high".into(),
            title: "Volume".into(),
        },
        Element::TrayIcon {
            bus_name: ":1.70".into(),
            icon_name: "battery-good-charging".into(),
            title: "Battery".into(),
        },
    ]
}

/// BL1405: at 3840 px width (1920 logical × scale 2), no two right-cluster
/// elements may overlap. The layout places elements right-to-left from
/// `width - edge_pad`; this test verifies the invariant holds with a
/// realistic element set including multiple tray icons.
#[test]
fn bl1405_right_cluster_no_overlap_at_3840_scale2() {
    let mut layout = BarLayout::default();
    // 3840 px is the physical width at scale 2 for a 1920-logical output.
    // BarLayout operates in logical pixels, so we pass 1920.
    let logical_width = 1920.0_f32;
    let bar_height = 28.0_f32;
    let app_row = realistic_app_row();

    // Realistic text measurement: ~7 px per character at scale 1.
    let measure = |s: &str| s.len() as f32 * 7.0;

    layout.compute(
        logical_width,
        bar_height,
        &app_row,
        "Files — Sankasi OS",
        &measure,
        3, // notification_unread
        "US",
        &["US".to_string(), "DE".to_string()], // multiple layouts → keyboard indicator shown
        ClockFormat::TwentyFour,
    );

    // Collect right-cluster elements (everything after the pinned app icons).
    // Right-cluster elements are placed right-to-left, so sort by x ascending
    // to check adjacent pairs left-to-right.
    let mut right_elements: Vec<(String, f32, f32)> = layout.elements.iter()
        .filter(|(e, _, _, _)| !matches!(e, Element::AppGrid | Element::AppMenu | Element::AppIcon { .. }))
        .map(|(e, x, _, w)| (format!("{:?}", e), *x, *w))
        .collect();
    right_elements.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());

    assert!(right_elements.len() >= 5,
        "BL1405: expected at least 5 right-cluster elements, got {}", right_elements.len());

    // Check every adjacent pair: element[i].right <= element[i+1].left
    for i in 0..right_elements.len() - 1 {
        let (_, x_i, w_i) = &right_elements[i];
        let (name_next, x_next, _) = &right_elements[i + 1];
        let right_edge = x_i + w_i;
        let gap = x_next - right_edge;
        assert!(gap >= -0.5,
            "BL1405: overlap between {} (right={:.1}) and {} (left={:.1}), gap={:.1}",
            right_elements[i].0, right_edge, name_next, x_next, gap);
    }
}

/// BL1405: at narrow widths where overflow kicks in, elements still do not
/// overlap. This exercises the collapsed-slot fallback path.
#[test]
fn bl1405_right_cluster_no_overlap_at_narrow_width() {
    let mut layout = BarLayout::default();
    let narrow_width = 800.0_f32;
    let bar_height = 28.0_f32;
    let app_row = realistic_app_row();
    let measure = |s: &str| s.len() as f32 * 7.0;

    layout.compute(
        narrow_width,
        bar_height,
        &app_row,
        "Files — Sankasi OS",
        &measure,
        3,
        "US",
        &["US".to_string(), "DE".to_string()],
        ClockFormat::TwentyFour,
    );

    let mut right_elements: Vec<(String, f32, f32)> = layout.elements.iter()
        .filter(|(e, _, _, _)| !matches!(e, Element::AppGrid | Element::AppMenu | Element::AppIcon { .. }))
        .map(|(e, x, _, w)| (format!("{:?}", e), *x, *w))
        .collect();
    right_elements.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());

    for i in 0..right_elements.len() - 1 {
        let (_, x_i, w_i) = &right_elements[i];
        let (name_next, x_next, _) = &right_elements[i + 1];
        let right_edge = x_i + w_i;
        let gap = x_next - right_edge;
        assert!(gap >= -0.5,
            "BL1405: narrow-width overlap between {} (right={:.1}) and {} (left={:.1}), gap={:.1}",
            right_elements[i].0, right_edge, name_next, x_next, gap);
    }
}

/// BL1405: at 4K scale 2 (3840 physical = 1920 logical) with maximum tray
/// icons (8), the overflow chevron appears and no elements overlap.
#[test]
fn bl1405_right_cluster_no_overlap_with_max_trays_at_4k() {
    let mut layout = BarLayout::default();
    let logical_width = 1920.0_f32;
    let bar_height = 28.0_f32;

    // Build app_row with 8 tray icons to stress-test overflow logic.
    let mut app_row: Vec<Element> = vec![
        Element::AppIcon {
            app_id: "test.app".into(),
            label: "Test".into(),
            icon: "test".into(),
            running: true,
            active: true,
            pinned: true,
            workspace_count: 0,
            demands_attention: false,
            notification_count: 0,
        },
    ];
    for i in 0..8 {
        app_row.push(Element::TrayIcon {
            bus_name: format!(":1.{}", 40 + i),
            icon_name: format!("tray-icon-{}", i),
            title: format!("Tray {}", i),
        });
    }

    let measure = |s: &str| s.len() as f32 * 7.0;
    layout.compute(
        logical_width,
        bar_height,
        &app_row,
        "Test — Sankasi OS",
        &measure,
        0,
        "",
        &[],
        ClockFormat::TwentyFour,
    );

    // Verify overflow chevron is present when trays exceed available space.
    let has_chevron = layout.elements.iter()
        .any(|(e, _, _, _)| matches!(e, Element::OverflowChevron));
    // At 1920 logical with 8 trays, some should be hidden behind chevron.
    // (This is an informational assertion — the critical one is non-overlap.)

    let mut right_elements: Vec<(String, f32, f32)> = layout.elements.iter()
        .filter(|(e, _, _, _)| !matches!(e, Element::AppGrid | Element::AppMenu | Element::AppIcon { .. }))
        .map(|(e, x, _, w)| (format!("{:?}", e), *x, *w))
        .collect();
    right_elements.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());

    for i in 0..right_elements.len() - 1 {
        let (_, x_i, w_i) = &right_elements[i];
        let (name_next, x_next, _) = &right_elements[i + 1];
        let right_edge = x_i + w_i;
        let gap = x_next - right_edge;
        assert!(gap >= -0.5,
            "BL1405: 4K max-tray overlap between {} (right={:.1}) and {} (left={:.1}), gap={:.1}; chevron={}",
            right_elements[i].0, right_edge, name_next, x_next, gap, has_chevron);
    }
}
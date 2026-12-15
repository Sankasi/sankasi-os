//! BL1293: exercise computed button rectangles through the production pointer lookup.
use crate::bar::{BarLayout, ClockFormat, Element, BAR_HEIGHT};
use crate::output::element_at;
use std::collections::BTreeSet;

#[test]
fn bl1293_computed_buttons_are_exactly_28_logical_with_half_open_pointer_edges() {
    let mut seen = BTreeSet::new();
    for width in [768.0, 1280.0, 1920.0] {
        for tray_count in [0, 2, 48] {
            let mut apps = vec![Element::AppIcon {
                app_id: "bl1293-files".into(), label: "Files".into(), icon: "folder".into(),
                running: true, active: true, pinned: true,
                workspace_count: 1, demands_attention: false, notification_count: 0,
            }];
            apps.extend((0..tray_count).map(|i| Element::TrayIcon {
                bus_name: format!("org.bl1293.Tray{i}"),
                icon_name: "folder".into(), title: format!("Tray {i}"),
            }));
            let mut layout = BarLayout::new();
            layout.has_app_menu = true; // BL2979 omits the app menu of an app without one: this focused app has a menu
            layout.compute(width, BAR_HEIGHT as f32, &apps, "", &|s| s.len() as f32 * 7.0,
                3, "us", &["us".into(), "de".into()], ClockFormat::TwentyFour);
            for (idx, (element, x, y, w)) in layout.elements.iter().enumerate() {
                // Text regions have measured widths; this row concerns icon buttons.
                if matches!(element, Element::CentreTitle { .. } | Element::DateTime(_) | Element::KeyboardLayout(_)) {
                    continue;
                }
                let kind = BarLayout::kind_name(element);
                seen.insert(kind);
                // BL4395: BAR_BTN_W changed from 28 to 32.
                assert_eq!((*y, *w), (0.0, 32.0), "{kind}, output {width}, trays {tray_count}");
                assert!(*x >= 0.0 && x + w <= width, "{kind} fits the output");
                for scale in [1.0_f32, 1.25, 1.5, 2.0] {
                    // BL4395: BAR_BTN_W changed from 28 to 32.
                    assert_eq!(w * scale, 32.0 * scale, "physical target width");
                    // Round-trip physical pixel centres to logical pointer coordinates.
                    // (the first and last physical pixel whose centre lies in the half-open logical span; BL1438 made the
                    // date slot's width, and so the right cluster's x, fractional)
                    let first = ((x * scale) - 0.5).ceil() + 0.5;
                    let last = ((x + w) * scale - 0.5).ceil() - 0.5;
                    for physical_x in [first, last] {
                        for physical_y in [0.5, BAR_HEIGHT as f32 * scale - 0.5] {
                            let hit = element_at(&layout.elements, physical_x / scale, physical_y / scale);
                            assert!(hit.is_some_and(|e| std::ptr::eq(e, element)),
                                "{kind} misses inside edge at {scale}x: {physical_x}, {physical_y} (width {width}, trays {tray_count}, x={x} w={w}, hit {:?}, row {:?})",
                                hit.map(BarLayout::kind_name),
                                layout.elements.iter().map(|(e, x, _, w)| (BarLayout::kind_name(e), *x, *w)).collect::<Vec<_>>());
                        }
                    }
                }
                assert!(element_at(&layout.elements, *x, 14.0).is_some_and(|e| std::ptr::eq(e, element)));
                // BL9717 supersedes the BL4395 painted-span exclusion: the hit span now extends to the
                // midpoint of the gutter on each side (no dead zone between adjacent controls), so the
                // exclusion edges are the hit-span boundaries, not the painted rect. Vertical edges unchanged.
                let (hit_start, hit_end) = crate::output::hit_span(&layout.elements, idx);
                for (px, py) in [(hit_start - 0.01, 14.0), (hit_end, 14.0), (*x, -0.01), (*x, 28.0)] {
                    assert!(!element_at(&layout.elements, px, py).is_some_and(|e| std::ptr::eq(e, element)),
                        "{kind} must exclude outside/upper edges ({px}, {py})");
                }
                // BL9717: the gutter midpoint on the right belongs to this control (larger effective target).
                if hit_end > *x + *w {
                    assert!(element_at(&layout.elements, hit_end - 0.01, 14.0).is_some_and(|e| std::ptr::eq(e, element)),
                        "{kind} must own the gutter up to the midpoint");
                }
            }
            if tray_count == 48 {
                assert!(!layout.hidden_tray.is_empty(), "exercise overflow, not just a roomy bar");
            }
        }
    }
    // BL9643 renamed the inline app-menu element to MenuBarTitles ("menubar"); BL9717 updates the coverage set.
    for expected in ["appgrid", "menubar", "appicon", "showdesktop", "tray", "overflow", "user", "power", "volume", "wifi", "controlcenter", "notifications", "capture"] {
        assert!(seen.contains(expected), "missing coverage for {expected}: {seen:?}");
    }
}

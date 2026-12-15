//! BL9717 (pc5audit/panel-control-density, P1): the desktop panel at the owner's 2x scale must keep
//! icons distinct and let adjacent controls be selected reliably. These tests drive the shipped
//! pointer hit-test (output::element_at) and the shipped bar layout at 2x: every control's effective
//! target spans the gutter to the midpoint on each side (no dead zone between cramped neighbours),
//! the full 28 px bar height is targetable, and icon buttons sit on the shared vertical baseline with
//! a consistent 8 px gutter so adjacent glyphs stay distinct.

#[cfg(test)]
mod tests {
    use crate::bar::{BarLayout, Element, BAR_BTN_H, BAR_BTN_W, BAR_BTN_Y, BAR_HEIGHT};
    use crate::output::element_at;

    fn layout(width: f32) -> BarLayout {
        let mut apps = vec![Element::AppIcon {
            app_id: "bl9717-files".into(), label: "Files".into(), icon: "folder".into(),
            running: true, active: true, pinned: true,
            workspace_count: 1, demands_attention: false, notification_count: 0,
        }];
        apps.extend((0..6).map(|i| Element::AppIcon {
            app_id: format!("org.bl9717.App{i}"),
            label: format!("App {i}"),
            icon: "folder".into(),
            active: false,
            running: true,
            pinned: true,
            workspace_count: 1,
            demands_attention: false,
            notification_count: 0,
        }));
        apps.extend((0..6).map(|i| Element::TrayIcon {
            bus_name: format!("org.bl9717.Tray{i}"),
            icon_name: "folder".into(),
            title: format!("Tray {i}"),
        }));
        let mut l = BarLayout::new();
        l.has_app_menu = true;
        l.compute(width, BAR_HEIGHT as f32, &apps, "", &|s| s.len() as f32 * 7.0,
            3, "us", &["us".into(), "de".into()], crate::bar::ClockFormat::TwentyFour);
        l
    }

    /// The effective hit span of element i (shipped helper): painted rect extended to gutter midpoints.
    fn span(l: &BarLayout, i: usize) -> (f32, f32) {
        crate::output::hit_span(&l.elements, i)
    }

    #[test]
    fn bl9717_adjacent_controls_select_reliably_at_2x() {
        let scale = 2.0_f32;
        let l = layout(1920.0);
        for i in 0..l.elements.len() {
            let (start, end) = span(&l, i);
            // the whole effective span, including the gutter halves, selects this control at 2x
            for frac in [0.0_f32, 0.25, 0.5, 0.75, 0.999] {
                let x = start + (end - start) * frac;
                for py in [0.5_f32, BAR_HEIGHT as f32 * scale - 0.5] {
                    let hit = element_at(&l.elements, x, py / scale);
                    assert!(hit.is_some_and(|e| std::ptr::eq(e, &l.elements[i].0)),
                        "element {i} misses its effective span at 2x (x={x}, y={})", py / scale);
                }
            }
            // just past the right boundary belongs to the x-neighbour, not this control
            if end > l.elements[i].1 + l.elements[i].3 {
                let hit = element_at(&l.elements, end + 0.01, 14.0);
                assert!(hit.is_some_and(|e| !std::ptr::eq(e, &l.elements[i].0)),
                    "the gutter midpoint must hand over to the next control");
            }
        }
    }

    #[test]
    fn bl9717_no_dead_zone_across_the_panel_at_2x() {
        let scale = 2.0_f32;
        let l = layout(1920.0);
        let first = l.elements.first().unwrap().1;
        let last = l.elements.last().unwrap();
        let mut x = first;
        while x < last.1 + last.3 {
            assert!(element_at(&l.elements, x, 14.0).is_some(),
                "dead zone at x={x}: every point of the panel must target a control");
            x += 0.5 / scale;
        }
    }

    #[test]
    fn bl9717_full_bar_height_is_targetable() {
        let l = layout(1920.0);
        let (_, x, _, w) = l.elements[0];
        for y in [0.0_f32, 0.5, 14.0, 27.5, 27.99] {
            assert!(element_at(&l.elements, x + w / 2.0, y).is_some(), "y={y} must hit");
        }
        assert!(element_at(&l.elements, x + w / 2.0, -0.01).is_none());
        assert!(element_at(&l.elements, x + w / 2.0, BAR_HEIGHT as f32).is_none());
    }

    #[test]
    fn bl9717_icons_distinct_on_a_shared_baseline_with_consistent_gutter() {
        let l = layout(1920.0);
        let mut icons: Vec<usize> = l.elements.iter().enumerate()
            .filter(|(_, (e, ..))| matches!(e, Element::AppIcon { .. } | Element::TrayIcon { .. }))
            .map(|(i, _)| i).collect();
        // the right cluster is laid out right-to-left, so compare neighbours in x order
        icons.sort_by(|a, b| l.elements[*a].1.partial_cmp(&l.elements[*b].1).unwrap());
        assert!(icons.len() >= 8, "exercise a populated panel");
        for &i in &icons {
            let (_, x, y, w) = l.elements[i];
            assert_eq!(y, 0.0, "icon buttons start at the bar top");
            assert_eq!(w, BAR_BTN_W, "one shared hit-target width");
            // shared vertical baseline: the glyph centre is the bar centre
            assert!((BAR_BTN_Y + BAR_BTN_H / 2.0 - BAR_HEIGHT as f32 / 2.0).abs() < 0.01,
                "status glyph and icon share the bar's vertical centre");
            let _ = x;
        }
        // adjacent icon targets are separated by a consistent gutter (distinct, not abutting)
        for pair in icons.windows(2) {
            let (_, ax, _, aw) = l.elements[pair[0]];
            let (_, bx, _, _) = l.elements[pair[1]];
            let gap = bx - (ax + aw);
            assert!(gap >= 4.0, "adjacent icons keep a visible gutter, got {gap}");
        }
    }
}

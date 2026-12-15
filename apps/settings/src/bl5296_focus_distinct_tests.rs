//! BL5296 (defect/20-settings-focus-ring, loop #42): the keyboard focus ring must read distinct from
//! the selection pill's material rim and accent stripe, not coincide with them. These tests drive the
//! shipped focusnav::sync geometry and the shipped selection + focus-ring painters: the sidebar ring
//! is inset inside the selection pill with a visible gap, and its crisp blue pixels sit clear of the
//! pill's perimeter.

#[cfg(test)]
mod tests {
    use crate::state::SettingsState;
    use sankasi_toolkit::focus::FocusManager;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// The shipped sidebar focus rect for the first panel, via focusnav::sync.
    fn sidebar_focus_rect() -> sankasi_toolkit::Rect {
        let mut fm = FocusManager::new();
        let state = SettingsState::new();
        crate::focusnav::sync(&mut fm, &state, (240, 200));
        let label = state.panel_labels()[0].to_string();
        let nodes = fm.accessible_nodes();
        let (_, _, _, rect, _, _) = nodes
            .iter()
            .find(|(_, _, name, ..)| *name == label)
            .expect("first sidebar panel is a focus target");
        *rect
    }

    #[test]
    fn bl5296_sidebar_focus_ring_is_inset_clear_of_the_selection_pill() {
        let r = sidebar_focus_rect();
        // selection pill is drawn at x8, y+2, w224, h32 (draw_sidebar_layer); the ring must sit
        // >=3 px inside it on every side so the two perimeters never coincide.
        assert!(r.x - 8.0 >= 3.0, "ring left inset from pill: {}", r.x);
        assert!(r.w <= 224.0 - 6.0, "ring width inset from pill: {}", r.w);
        assert!(r.h <= 32.0 - 6.0, "ring height inset from pill: {}", r.h);
    }

    #[test]
    fn bl5296_focus_ring_pixels_are_distinct_from_the_selection_rim() {
        let theme = Theme::dark();
        let ring_col = sankasi_toolkit::controls::focus_ring_color(&theme);
        let mut buf = Renderer::new(240, 80);
        buf.clear(theme.panel);
        // the shipped selection pill (opaque path) at its drawn rect
        sankasi_toolkit::controls::draw_selection_tint(
            &mut buf, &theme, 8, 2, 224, 32,
            sankasi_toolkit::controls::spec::radius("selection"), 1.0,
        );
        // the shipped keyboard ring at the shipped synced rect
        let r = sidebar_focus_rect();
        sankasi_toolkit::focus::draw_focus_ring_themed(
            &mut buf, r.x, r.y, r.w, r.h,
            sankasi_toolkit::controls::spec::radius("control"), &theme,
        );
        let px = |x: u32, y: u32| -> [u8; 3] {
            sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * 240 + x) as usize])
        };
        let near = |c: [u8; 3], t: [u8; 3]| {
            (0..3).all(|k| (c[k] as i32 - t[k] as i32).abs() <= 24)
        };
        let mid_y = (r.y + r.h / 2.0) as u32;
        // draw_focus_ring_themed insets its 2 px band by 2, so the ring's left edge is r.x+2
        let ring_x = (r.x + 2.0) as u32;
        assert!(near(px(ring_x, mid_y), ring_col), "focus ring edge must be the crisp focus colour");
        assert!(near(px(ring_x + 1, mid_y), ring_col), "focus ring band is 2 px of crisp colour");
        // the pill's outer perimeter and the gap between pill and ring do NOT carry the ring colour
        assert!(!near(px(8, mid_y), ring_col), "pill perimeter must not read as the focus ring");
        for gx in 9..ring_x {
            assert!(!near(px(gx, mid_y), ring_col), "gap between pill and ring must be free of ring colour at x={gx}");
        }
    }
}

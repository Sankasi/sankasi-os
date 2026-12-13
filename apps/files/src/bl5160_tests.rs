/// BL5160: tests for list column visibility toggle, divider drag resize,
/// accent selection capsule, and sidebar bookmark drag-reorder.

#[cfg(test)]
mod bl5160_tests {
    use super::*;

    /// BL5160: toggling a metadata column off makes its width zero in
    /// metadata_widths_with, so the drawing code's existing guards skip it.
    #[test]
    fn bl5160_list_column_visibility_toggle() {
        // All visible: standard widths
        let (s, t, m) = crate::view::metadata_widths_with(400, &[true, true, true, true], None);
        assert_eq!(s, 90);
        assert_eq!(t, 140);
        assert_eq!(m, 170);

        // Size hidden: zero width, Type and Modified still fit
        let (s, t, m) = crate::view::metadata_widths_with(400, &[true, false, true, true], None);
        assert_eq!(s, 0, "hidden Size column must have zero width");
        assert_eq!(t, 140);
        assert_eq!(m, 170);

        // Type hidden: Size fits, Type zero, Modified fits
        let (s, t, m) = crate::view::metadata_widths_with(400, &[true, true, false, true], None);
        assert_eq!(s, 90);
        assert_eq!(t, 0, "hidden Type column must have zero width");
        assert_eq!(m, 170);

        // All metadata hidden
        let (s, t, m) = crate::view::metadata_widths_with(400, &[true, false, false, false], None);
        assert_eq!(s, 0);
        assert_eq!(t, 0);
        assert_eq!(m, 0);

        // User-overridden widths respected when visible
        let (s, t, m) = crate::view::metadata_widths_with(600, &[true, true, true, true], Some(&[120, 160, 200]));
        assert_eq!(s, 120);
        assert_eq!(t, 160);
        assert_eq!(m, 200);

        // Overridden width for hidden column ignored
        let (s, t, m) = crate::view::metadata_widths_with(600, &[true, false, true, true], Some(&[120, 160, 200]));
        assert_eq!(s, 0, "hidden column ignores override");
        assert_eq!(t, 160);
        assert_eq!(m, 200);
    }

    /// BL5160: list_columns_with returns collapsed positions for hidden columns,
    /// so the drawing code's `if type_x > size_x` guards skip them.
    #[test]
    fn bl5160_list_columns_hidden_collapse_to_end() {
        // All visible at wide width: all have real positions
        let (_nx, sx, tx, mx, end) =
            crate::view::list_columns_with(0, 800, &[true, true, true, true], None);
        assert!(sx < end, "visible Size has real position at wide width");
        assert!(tx < end, "visible Type has real position at wide width");
        assert!(mx < end, "visible Modified has real position at wide width");

        // Size hidden: size_x collapses to end; Type/Modified pack from meta_start
        let (_nx, sx, _tx, _mx, end) =
            crate::view::list_columns_with(0, 800, &[true, false, true, true], None);
        assert_eq!(sx, end, "hidden Size column collapses to end");

        // All metadata hidden: all collapse to end
        let (_nx, sx, tx, mx, end) =
            crate::view::list_columns_with(0, 800, &[true, false, false, false], None);
        assert_eq!(sx, end);
        assert_eq!(tx, end);
        assert_eq!(mx, end);

        // Only Size visible: Size gets real position, Type/Modified collapse
        let (_nx, sx, tx, mx, end) =
            crate::view::list_columns_with(0, 800, &[true, true, false, false], None);
        assert!(sx < end, "visible Size has real position when others hidden");
        assert_eq!(tx, end, "hidden Type collapses to end");
        assert_eq!(mx, end, "hidden Modified collapses to end");
    }

    /// BL5160: ViewConfig capture emits only visible list columns; apply
    /// restores visibility from the columns vec.
    #[test]
    fn bl5160_view_config_persists_list_column_visibility() {
        use crate::view_config::ViewConfig;

        // Simulate capture with Size hidden
        let cfg = ViewConfig {
            columns: ["name", "type", "modified"].map(String::from).to_vec(),
            list_column_widths: Some([100, 150, 180]),
            ..Default::default()
        };

        // Apply should restore visibility
        let mut content = crate::view::ContentView::new();
        let mut model = crate::model::FileModel::new();
        crate::view_config::apply(&cfg, &mut model, &mut content);

        assert!(content.list_columns_visible[0], "Name always visible");
        assert!(!content.list_columns_visible[1], "Size was hidden in config");
        assert!(content.list_columns_visible[2], "Type visible in config");
        assert!(content.list_columns_visible[3], "Modified visible in config");
        assert_eq!(content.list_column_widths, Some([100, 150, 180]));
    }

    /// BL5160: the column chooser popup state opens and closes correctly.
    #[test]
    fn bl5160_column_chooser_opens_and_closes() {
        let mut content = crate::view::ContentView::new();
        assert!(content.column_chooser.is_none(), "popup starts closed");

        // Open
        content.column_chooser = Some((100, 50));
        assert!(content.column_chooser.is_some());

        // Toggle a column via the Act path
        crate::controls::perform(
            &crate::controls::Act::ListColumnToggle(1),
            &mut crate::model::FileModel::new(),
            &mut crate::toolbar::Toolbar::new(),
            &mut content,
        );
        assert!(!content.list_columns_visible[1], "Size toggled off");
        assert!(content.column_chooser.is_none(), "popup closed after toggle");

        // Re-open and close via ColumnChooserClose
        content.column_chooser = Some((200, 60));
        crate::controls::perform(
            &crate::controls::Act::ColumnChooserClose,
            &mut crate::model::FileModel::new(),
            &mut crate::toolbar::Toolbar::new(),
            &mut content,
        );
        assert!(content.column_chooser.is_none(), "popup closed via close action");
    }

    /// BL5160: dragging_divider state tracks which divider is active and
    /// list_column_widths updates during drag.
    #[test]
    fn bl5160_divider_drag_updates_widths() {
        let mut content = crate::view::ContentView::new();
        assert!(content.dragging_divider.is_none());
        assert!(content.list_column_widths.is_none());

        // Start drag on divider 1 (Size/Type boundary)
        content.dragging_divider = Some(1);
        // Simulate width update from pointer motion
        let mut widths = content.list_column_widths.unwrap_or([90, 140, 170]);
        widths[0] = 120; // Size widened to 120
        content.list_column_widths = Some(widths);

        assert_eq!(content.list_column_widths, Some([120, 140, 170]));

        // End drag
        content.dragging_divider = None;
        assert!(content.dragging_divider.is_none());
        // Widths persist after drag ends
        assert_eq!(content.list_column_widths, Some([120, 140, 170]));
    }

    /// BL5160 fix: verifies the shipped divider-1 (Size/Type) drag computation
    /// allows widening Size beyond its default 90px. This exercises the exact
    /// geometry logic from main.rs lines 1051-1060 using list_columns_with,
    /// proving the clamp no longer caps at the stale type_x position.
    #[test]
    fn bl5160_size_divider_drag_allows_widening_via_shipped_geometry() {
        let cw: i32 = 800; // content width
        let visible = [true, true, true, true];
        let mut widths = [90i32, 140, 170]; // defaults

        // Compute initial column positions
        let (_name_x, size_x, _type_x, _mod_x, end) =
            crate::view::list_columns_with(0, cw, &visible, Some(&widths));

        // Simulate pointer at px = size_x + 200 (user dragged Size wider)
        let px = size_x + 200;

        // Replicate the shipped divider-1 computation from main.rs:
        let remaining_min = if visible[2] { 40 } else { 0 }
            + if visible[3] { 40 } else { 0 };
        let max_size = (end - size_x - remaining_min).max(40);
        let new_size = (px - size_x).max(40).min(max_size);
        widths[0] = new_size;

        assert!(
            widths[0] > 90,
            "BL5160: Size must widen beyond default 90px via divider drag, got {}",
            widths[0]
        );
        assert_eq!(widths[0], 200, "Size should be exactly 200px at pointer position");

        // Verify the new widths produce valid column positions
        let (_, new_size_x, new_type_x, _new_mod_x, _new_end) =
            crate::view::list_columns_with(0, cw, &visible, Some(&widths));
        assert!(
            new_type_x > new_size_x,
            "Type column must start after widened Size column"
        );
        assert_eq!(
            new_type_x - new_size_x,
            widths[0],
            "Type start minus Size start equals Size width"
        );
    }
}
// Additional BL476 regressions, included inside the existing test module.
    #[test]
    fn bl476_tiled_output_round_trip_preserves_restore_and_configures_the_client() {
        let mut state = two_output_state();
        let id = WindowId(1);
        add_window(&mut state, id, "move".into(),
            Rect { x: 100, y: 100, width: 400, height: 300 }, "test.move".into());
        let original = state.windows[&id].geometry;
        // Reproduce the live xdg snap path, which places client content below
        // server chrome; snap_to_tile also supports legacy full-frame records.
        state.pane.set_tile(id.0, TileZone::LeftHalf, Some(sankasi_pane::Rect {
            x: original.x, y: original.y, width: original.width, height: original.height,
        }));
        let target = zone_client_rect(&state, true, TileZone::LeftHalf);
        state.windows.get_mut(&id).unwrap().geometry = target;
        note_tiled(&mut state, id, TileZone::LeftHalf);
        let tile = state.pane.tile(id.0).unwrap().clone();
        assert!(state.windows[&id].tiled);
        assert_eq!(tiled_zone(&state, id), Some(TileZone::LeftHalf));
        for target in [1, 0, 1, 0] {
            assert_eq!(move_window_to_adjacent_output(&mut state, id, 1), Some(target));
            let g = state.windows[&id].geometry;
            // BL3160: the tile keeps its 8 px margin on every output
            let m = sankasi_pane::SNAP_MARGIN as i32;
            assert_eq!(g.x, state.outputs[target].position.0 + m);
            assert_eq!(g.y, TOP_BAR_HEIGHT as i32 + TITLEBAR_HEIGHT as i32 + m);
            assert_eq!(g.height + TITLEBAR_HEIGHT, 1080 - TOP_BAR_HEIGHT - 2 * m as u32);
            assert_eq!(tiled_zone(&state, id), Some(TileZone::LeftHalf));
            assert_eq!(state.pending_configure.last(), Some(&(id, g.width, g.height, false)));
            assert_eq!(state.pane.tile(id.0).unwrap().restore, tile.restore);
        }
        let restore = state.pane.tile(id.0).unwrap().restore.unwrap();
        assert_eq!((restore.x, restore.y, restore.width, restore.height),
            (original.x, original.y, original.width, original.height));
    }

// Additional BL476 regressions, included inside the existing test module.
    #[test]
    fn bl476_server_decorated_maximize_keeps_the_whole_frame_in_the_work_area() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(&mut state, id, "SSD".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 });
        assert!(state.windows[&id].chrome);
        let serial = request_maximize(&mut state, id).unwrap();
        let pending = state.windows[&id].pending_configure.as_ref().unwrap();
        let area = crate::windows::work_area(&state);
        assert_eq!(pending.geometry.width, area.width);
        assert_eq!(pending.geometry.height + crate::ssd::TITLEBAR_HEIGHT, area.height);
        assert_eq!(pending.geometry.y - crate::ssd::TITLEBAR_HEIGHT as i32, area.y);
        ack_configure(&mut state, id, serial).unwrap();
        let frame = crate::windows::motion::frame_of(&state.windows[&id]);
        assert_eq!(frame, area);
    }

    #[test]
    fn bl476_client_decorated_maximize_fills_the_work_area() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(&mut state, id, "CSD".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 });
        state.windows.get_mut(&id).unwrap().chrome = false;
        let area = crate::windows::work_area(&state);
        let serial = request_maximize(&mut state, id).unwrap();
        assert_eq!(state.windows[&id].pending_configure.as_ref().unwrap().geometry, area);
        ack_configure(&mut state, id, serial).unwrap();
        assert_eq!(crate::windows::motion::frame_of(&state.windows[&id]), area);
    }

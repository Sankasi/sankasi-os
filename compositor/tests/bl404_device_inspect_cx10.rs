//! BL404: real modifier events, workspace membership, and the live inspect contract.
use sankasi_compositor::{
    input::{CollectedEvent, InputSeat},
    inspect::{report, Bounds, Surfaces},
    state::{CompositorState, OutputConfig, Rect, WindowId},
    windows,
};

fn chord(seat: &mut InputSeat, state: &mut CompositorState, code: u32, shift: bool, ctrl: bool) {
    // The production frame loop confirms the prior workspace render before a later chord.
    windows::confirm_workspace_transit(state);
    let mut events = vec![CollectedEvent::KeyboardKey {
        keycode: 125,
        pressed: true,
    }];
    if shift {
        events.push(CollectedEvent::KeyboardKey {
            keycode: 42,
            pressed: true,
        });
    }
    if ctrl {
        events.push(CollectedEvent::KeyboardKey {
            keycode: 29,
            pressed: true,
        });
    }
    events.extend([
        CollectedEvent::KeyboardKey {
            keycode: code,
            pressed: true,
        },
        CollectedEvent::KeyboardKey {
            keycode: code,
            pressed: false,
        },
    ]);
    if ctrl {
        events.push(CollectedEvent::KeyboardKey {
            keycode: 29,
            pressed: false,
        });
    }
    if shift {
        events.push(CollectedEvent::KeyboardKey {
            keycode: 42,
            pressed: false,
        });
    }
    events.push(CollectedEvent::KeyboardKey {
        keycode: 125,
        pressed: false,
    });
    seat.device_events(events, state);
}

#[test]
fn bl404_all_nine_real_workspace_chords_move_only_the_focused_window_and_report_it() {
    let mut state = CompositorState::new(OutputConfig {
        name: "BL404".into(),
        physical_size: (1280, 800),
        ..Default::default()
    });
    let mut seat = InputSeat::new_test(1280, 800);
    assert_eq!(
        state.pane.workspaces().len(),
        4,
        "preserve the established four-workspace default"
    );
    while state.pane.workspaces().len() < 9 {
        chord(&mut seat, &mut state, 13, false, true);
    }
    for id in [41, 42] {
        windows::add_window(
            &mut state,
            WindowId(id),
            format!("BL404 {id}"),
            Rect {
                x: 40,
                y: 80,
                width: 400,
                height: 300,
            },
            format!("bl404.{id}"),
        );
        windows::set_window_workspace(&mut state, WindowId(id), Some(0));
    }
    let surfaces = Surfaces::default();
    let mut last = None;
    for target in 0..9 {
        chord(&mut seat, &mut state, 2, false, false);
        windows::set_focus(&mut state, Some(WindowId(41)));
        chord(&mut seat, &mut state, target as u32 + 2, true, false);
        assert_eq!(
            state.pane.active_workspace(),
            0,
            "moving must not switch workspace {target}"
        );
        assert_eq!(windows::window_workspace(&state, WindowId(41)), target);
        assert_eq!(
            windows::window_workspace(&state, WindowId(42)),
            0,
            "the other window must stay put"
        );
        let moved = report(
            &state,
            &surfaces,
            Bounds {
                max_depth: 8,
                max_breadth: 100,
            },
            &mut last,
        );
        let window = moved["windows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["id"] == 41)
            .unwrap();
        assert_eq!(
            window["workspace"], target,
            "the live check must observe actual window membership"
        );
        chord(&mut seat, &mut state, target as u32 + 2, false, false);
        assert_eq!(state.pane.active_workspace(), target);
        assert!(windows::is_window_visible(&state, WindowId(41)));
        let shown = report(
            &state,
            &surfaces,
            Bounds {
                max_depth: 8,
                max_breadth: 100,
            },
            &mut last,
        );
        let rows = shown["workspaces"]
            .as_array()
            .expect("inspect must expose workspaces for the coordinator check");
        assert_eq!(rows.len(), 9);
        assert_eq!(rows.iter().filter(|w| w["active"] == true).count(), 1);
        assert_eq!(rows[target]["index"], target);
        assert_eq!(rows[target]["active"], true);
        assert_eq!(shown["active_workspace"], target);
        assert_eq!(rows[target]["windows"], if target == 0 { 2 } else { 1 });
        windows::set_focus(&mut state, Some(WindowId(41)));
        chord(&mut seat, &mut state, 2, true, false);
        assert_eq!(windows::window_workspace(&state, WindowId(41)), 0);
    }
    // Even empty workspaces with identical pixels have different selected workspace state.
    chord(&mut seat, &mut state, 8, false, false);
    report(
        &state,
        &surfaces,
        Bounds {
            max_depth: 8,
            max_breadth: 100,
        },
        &mut last,
    );
    chord(&mut seat, &mut state, 9, false, false);
    let switched = report(
        &state,
        &surfaces,
        Bounds {
            max_depth: 8,
            max_breadth: 100,
        },
        &mut last,
    );
    assert_eq!(
        switched["frame"]["change"], "changed",
        "workspace selection must participate in inspect change detection"
    );
    assert_eq!(state.pane.workspaces().len(), 9);
}

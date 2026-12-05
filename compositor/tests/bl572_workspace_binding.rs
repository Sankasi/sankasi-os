//! BL572: real window placement/pixels on two mixed-scale outputs, not just stored metadata.
use sankasi_compositor::{
    output_workspaces,
    state::{
        ClientBufferPixels, CompositorState, OutputConfig, OutputId, OutputInfo, Rect, WindowId,
    },
    windows,
};
fn desk() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (1280, 720),
        scale: 1.0,
        ..Default::default()
    });
    s.outputs.push(OutputInfo {
        id: OutputId(99),
        config: OutputConfig {
            physical_size: (1600, 1200),
            scale: 2.0,
            ..Default::default()
        },
        position: (1280, -40),
        active: true,
        primary: false,
    });
    s.output_workspaces.insert(s.outputs[0].id, 0);
    s.output_workspaces.insert(OutputId(99), 1);
    windows::add_window(
        &mut s,
        WindowId(1),
        "Blue".into(),
        Rect {
            x: 100,
            y: 100,
            width: 400,
            height: 300,
        },
        "bl572".into(),
    );
    let w = s.windows.get_mut(&WindowId(1)).unwrap();
    w.geometry = Rect {
        x: 100,
        y: 100,
        width: 400,
        height: 300,
    };
    w.chrome = false;
    w.ssd_radius = 0;
    w.focus_t = None;
    w.client_pixels = Some(ClientBufferPixels {
        width: 400,
        height: 300,
        scale: 1,
        pixels: [30, 80, 200, 255].repeat(400 * 300),
    });
    s.motion.active.clear();
    s.motion.ghosts.clear();
    s.pending_configure.clear();
    s
}
fn bind(s: &mut CompositorState, workspace: usize, output: Option<OutputId>) -> bool {
    match output {
        Some(id) => {
            let Some(index) = s.outputs.iter().position(|o| o.active && o.id == id) else {
                return false;
            };
            output_workspaces::assign(s, workspace, index)
        }
        None => s.pane.set_workspace_output(workspace, None),
    }
}
fn pixel(s: &CompositorState, logical: (u32, u32)) -> [u8; 4] {
    let (w, h) = s.output.physical_size;
    let scale = s.output.buffer_scale();
    let mut frame = [5, 10, 15, 255].repeat((w * h) as usize);
    windows::motion::draw_windows(&mut frame, w, h, s, scale, true);
    let i = ((logical.1 * scale * w + logical.0 * scale) * 4) as usize;
    frame[i..i + 4].try_into().unwrap()
}
#[test]
#[serial_test::serial(workspace_bindings)]
fn bl572_window_membership_move_follows_bound_output_and_draws_there_at_2x() {
    let mut s = desk();
    assert!(bind(&mut s, 1, Some(OutputId(99))));
    assert_eq!(pixel(&s, (300, 250)), [30, 80, 200, 255]);
    assert!(windows::move_window_to_workspace(&mut s, WindowId(1), 1));
    let g = s.windows[&WindowId(1)].geometry;
    assert_eq!(
        g,
        Rect {
            x: 1380,
            y: 60,
            width: 400,
            height: 300
        }
    );
    assert_eq!(s.window_output[&WindowId(1)], 1);
    assert_eq!(windows::window_workspace(&s, WindowId(1)), 1);
    assert!(s
        .pending_configure
        .contains(&(WindowId(1), 400, 300, false)));
    s.motion.active.clear();
    s.motion.ghosts.clear();
    assert_eq!(
        pixel(&s, (300, 250)),
        [5, 10, 15, 255],
        "no stale client content left on source output"
    );
    let view = s.enter_output_view(1).unwrap();
    assert_eq!(pixel(&s, (300, 250)), [30, 80, 200, 255]);
    s.leave_output_view(view);
    s.pending_configure.clear();
    windows::follow_workspace_output(&mut s, WindowId(1));
    assert!(
        s.pending_configure.is_empty(),
        "reapplying the binding is idempotent"
    );
    assert_eq!(s.windows[&WindowId(1)].geometry, g);
}
#[test]
#[serial_test::serial(workspace_bindings)]
fn bl572_assignment_command_moves_existing_members_and_follows_stable_hotplug_slots() {
    let mut s = desk();
    output_workspaces::tick_with_slots(&mut s, &[0, 4]);
    assert_eq!(
        output_workspaces::command("assign-workspace-output 4 0"),
        "ok"
    );
    // The queued request names stable OutputId, not an array position or old slot.
    s.outputs.swap(0, 1);
    output_workspaces::tick_with_slots(&mut s, &[4, 0]);
    assert_eq!(s.pane.workspace_output(0), Some(99));
    assert_eq!(s.window_output[&WindowId(1)], 0);
    assert_eq!(s.windows[&WindowId(1)].geometry.x, 1380);
    assert_eq!(
        output_workspaces::command("assign-workspace-output 4 99"),
        "error unknown workspace"
    );
    assert_eq!(
        output_workspaces::command("assign-workspace-output 99 0"),
        "error unknown output"
    );
    assert!(s.pane.set_workspace_output(0, None));
    output_workspaces::tick_with_slots(&mut s, &[4, 0]);
    assert_eq!(s.pane.workspace_output(0), None);
}
#[test]
#[serial_test::serial(workspace_bindings)]
fn bl572_fullscreen_saved_rect_and_tiled_zone_follow_the_target_work_area() {
    let mut s = desk();
    let id = WindowId(1);
    let old = s.windows[&id].geometry;
    {
        let w = s.windows.get_mut(&id).unwrap();
        w.fullscreen = true;
        w.saved_geometry = Some(old);
        w.geometry = Rect {
            x: 0,
            y: 0,
            width: 1280,
            height: 720,
        };
    }
    assert!(bind(&mut s, 0, Some(OutputId(99))));
    assert_eq!(
        s.windows[&id].geometry,
        Rect {
            x: 1280,
            y: -40,
            width: 800,
            height: 600
        }
    );
    assert_eq!(
        s.windows[&id].saved_geometry,
        Some(Rect {
            x: 1380,
            y: 60,
            ..old
        })
    );
    let mut s = desk();
    windows::snap_to_tile(&mut s, id, sankasi_pane::TileZone::LeftHalf).unwrap();
    assert!(bind(&mut s, 0, Some(OutputId(99))));
    assert_eq!(
        windows::tiled_zone(&s, id),
        Some(sankasi_pane::TileZone::LeftHalf)
    );
    let g = s.windows[&id].geometry;
    assert_eq!(g.x, 1280);
    assert_eq!(g.width, 400);
    assert!(g.y >= -40 && g.y + g.height as i32 <= 560);
    let prior = s.windows[&id].geometry;
    assert!(!bind(&mut s, 0, Some(OutputId(12345))));
    assert_eq!(s.windows[&id].geometry, prior);
    assert!(!bind(&mut s, 99, None));
}
#[test]
fn bl572_legacy_pane_files_can_bind_and_remove_restored_workspaces() {
    let mut p = sankasi_pane::PaneModel::new();
    p.add_workspace().unwrap();
    p.add_workspace().unwrap();
    let mut old: serde_json::Value = serde_json::from_str(&p.to_json()).unwrap();
    old.as_object_mut().unwrap().remove("workspace_outputs");
    let mut restored = sankasi_pane::PaneModel::from_json(&old.to_string()).unwrap();
    assert!(restored.set_workspace_output(2, Some(99)));
    assert!(restored.remove_workspace(1));
    assert_eq!(restored.workspace_output(1), Some(99));
    let saved = sankasi_pane::PaneModel::from_json(&restored.to_json()).unwrap();
    assert_eq!(saved.workspace_output(1), Some(99));
}

#[test]
#[serial_test::serial(workspace_bindings)]
fn bl572_all_members_move_and_large_floating_clients_fit_the_smaller_output() {
    let mut s = desk();
    for id in [2, 3] {
        windows::add_window(
            &mut s,
            WindowId(id),
            format!("extra {id}"),
            Rect {
                x: 100,
                y: 100,
                width: 200,
                height: 200,
            },
            "bl572".into(),
        );
    }
    windows::set_window_workspace(&mut s, WindowId(3), Some(2));
    let unaffected = s.windows[&WindowId(3)].geometry;
    s.windows.get_mut(&WindowId(1)).unwrap().geometry = Rect {
        x: 1000,
        y: 600,
        width: 900,
        height: 500,
    };
    windows::set_window_output(&mut s, WindowId(1), Some(0));
    s.windows.get_mut(&WindowId(2)).unwrap().minimized = true;
    windows::set_focus(&mut s, Some(WindowId(1)));
    assert!(bind(&mut s, 0, Some(OutputId(99))));
    for id in [WindowId(1), WindowId(2)] {
        assert_eq!(s.window_output[&id], 1);
        let g = s.windows[&id].geometry;
        assert!(g.x >= 1280 && g.x + g.width as i32 <= 2080);
        assert!(g.y >= -40 && g.y + g.height as i32 <= 560);
    }
    assert_eq!(s.windows[&WindowId(1)].geometry.width, 800);
    assert_eq!(
        s.focused_window,
        Some(WindowId(1)),
        "assignment selects its destination desktop and retains visible focus"
    );
    assert!(windows::is_window_visible(&s, WindowId(1)));
    assert!(s.windows[&WindowId(2)].minimized);
    assert_eq!(s.windows[&WindowId(3)].geometry, unaffected);
    assert_eq!(windows::window_workspace(&s, WindowId(3)), 2);
}

#[test]
#[serial_test::serial(workspace_bindings)]
fn bl572_primary_home_does_not_pull_a_secondary_maximized_window_back() {
    let mut s = desk();
    let id = WindowId(1);
    s.home_work_area = Some(Rect {
        x: 200,
        y: 80,
        width: 1000,
        height: 600,
    });
    s.windows.get_mut(&id).unwrap().maximized = true;
    assert!(bind(&mut s, 0, Some(OutputId(99))));
    let target = s.windows[&id].geometry;
    assert!(!windows::contain_in_work_area(&mut s, id));
    assert_eq!(s.windows[&id].geometry, target);
    assert_eq!(s.window_output[&id], 1);
}

#[test]
#[serial_test::serial(workspace_bindings)]
fn bl572_accepted_assignment_survives_an_in_flight_workspace_transition() {
    let mut s = desk();
    output_workspaces::tick_with_slots(&mut s, &[0, 4]);
    windows::switch_workspace(&mut s, 2);
    assert!(s.workspace_transit.is_some());
    assert_eq!(
        output_workspaces::command("assign-workspace-output 4 0"),
        "ok"
    );
    output_workspaces::tick_with_slots(&mut s, &[0, 4]);
    assert_eq!(
        s.pane.workspace_output(0),
        None,
        "assignment waits for the transit"
    );
    assert_eq!(s.windows[&WindowId(1)].geometry.x, 100);
    windows::confirm_workspace_transit(&mut s);
    output_workspaces::tick_with_slots(&mut s, &[0, 4]);
    assert_eq!(
        s.pane.workspace_output(0),
        Some(99),
        "an accepted assignment must not disappear during transit"
    );
    assert_eq!(output_workspaces::active(&s, 1), 0);
    assert_eq!(s.window_output[&WindowId(1)], 1);
    assert_eq!(s.windows[&WindowId(1)].geometry.x, 1380);
    s.motion.active.clear();
    s.motion.ghosts.clear();
    assert_eq!(pixel(&s, (300, 250)), [5, 10, 15, 255]);
    let view = s.enter_output_view(1).unwrap();
    assert_eq!(pixel(&s, (300, 250)), [30, 80, 200, 255]);
    s.leave_output_view(view);
    s.pending_configure.clear();
    output_workspaces::tick_with_slots(&mut s, &[0, 4]);
    assert!(
        s.pending_configure.is_empty(),
        "the deferred move executes once"
    );
}

#[test]
#[serial_test::serial(workspace_bindings)]
fn bl572_accepted_switch_and_new_workspace_wait_without_creating_partial_state() {
    for create in [false, true] {
        let mut s = desk();
        output_workspaces::tick_with_slots(&mut s, &[0, 4]);
        let before = s.pane.workspaces().len();
        windows::switch_workspace(&mut s, 2);
        let active_before = output_workspaces::active(&s, 1);
        let command = if create {
            "new-workspace-output 4"
        } else {
            "switch-workspace-output 4 0"
        };
        assert_eq!(output_workspaces::command(command), "ok");
        output_workspaces::tick_with_slots(&mut s, &[0, 4]);
        assert_eq!(
            s.pane.workspaces().len(),
            before,
            "busy creation cannot leave a hidden extra workspace"
        );
        assert_eq!(output_workspaces::active(&s, 1), active_before);
        windows::confirm_workspace_transit(&mut s);
        output_workspaces::tick_with_slots(&mut s, &[0, 4]);
        assert_eq!(s.pane.workspaces().len(), before + usize::from(create));
        assert_eq!(
            output_workspaces::active(&s, 1),
            if create { before } else { 0 }
        );
        if create {
            assert_eq!(s.pane.workspace_output(before), Some(99));
        }
        output_workspaces::tick_with_slots(&mut s, &[0, 4]);
        assert_eq!(
            s.pane.workspaces().len(),
            before + usize::from(create),
            "the queued request executes once"
        );
    }
}

#[test]
#[serial_test::serial(workspace_bindings)]
fn bl572_accepted_assignment_waits_until_the_output_render_view_is_restored() {
    let mut s = desk();
    output_workspaces::tick_with_slots(&mut s, &[0, 4]);
    assert_eq!(
        output_workspaces::command("assign-workspace-output 4 0"),
        "ok"
    );
    let view = s.enter_output_view(1).unwrap();
    output_workspaces::tick_with_slots(&mut s, &[0, 4]);
    assert_eq!(s.pane.workspace_output(0), None);
    s.leave_output_view(view);
    output_workspaces::tick_with_slots(&mut s, &[0, 4]);
    assert_eq!(s.pane.workspace_output(0), Some(99));
    assert_eq!(
        s.windows[&WindowId(1)].geometry.x,
        1380,
        "the deferred move must use desktop coordinates after leaving the render view"
    );
}

#[test]
#[serial_test::serial(workspace_bindings)]
fn bl572_deferred_requests_resume_when_animation_finishes_or_transit_times_out() {
    use std::time::{Duration, Instant};
    for expired in [false, true] {
        let mut s = desk();
        output_workspaces::tick_with_slots(&mut s, &[0, 4]);
        let before = s.pane.workspaces().len();
        windows::switch_workspace(&mut s, 2);
        let transit = s.workspace_transit.as_mut().unwrap();
        transit.anim_start = Instant::now() - Duration::from_millis(400);
        transit.deadline = if expired {
            Instant::now() - Duration::from_millis(1)
        } else {
            Instant::now() + Duration::from_secs(1)
        };
        assert_eq!(output_workspaces::command("new-workspace-output 4"), "ok");
        output_workspaces::tick_with_slots(&mut s, &[0, 4]);
        assert!(
            s.workspace_transit.is_none(),
            "the normal tick must resolve a completed or expired transit"
        );
        assert_eq!(s.pane.workspaces().len(), before + 1);
        assert_eq!(output_workspaces::active(&s, 1), before);
        assert_eq!(s.pane.workspace_output(before), Some(99));
        assert_eq!(
            output_workspaces::active(&s, 0),
            if expired { 0 } else { 2 },
            "an expired transit rolls back; a completed animation keeps the selected desktop"
        );
    }
}

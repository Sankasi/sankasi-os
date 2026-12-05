//! Accepted bar requests must keep their desktop when workspace deletion
//! renumbers the strip before the main thread drains its launch-socket queue.
use sankasi_compositor::{
    output_workspaces as outputs,
    shell::capture_screenshot,
    state::{
        ClientBufferPixels, CompositorState, OutputConfig, OutputId, OutputInfo, Rect, WindowId,
    },
    windows,
};
const INK: [u8; 4] = [36, 160, 72, 255];
fn desk() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (640, 480),
        ..Default::default()
    });
    s.outputs.push(OutputInfo {
        id: OutputId(42),
        config: OutputConfig {
            physical_size: (1000, 750),
            scale: 1.25,
            ..Default::default()
        },
        position: (640, 100),
        active: true,
        primary: false,
    });
    s.display_modes.reduced_motion = true;
    s.display_modes.reduced_transparency = true;
    s.cursor_position = (5.0, 5.0);
    outputs::tick_with_slots(&mut s, &[4, 7]);
    s
}
fn add(s: &mut CompositorState, id: WindowId, workspace: usize) {
    let r = Rect {
        x: 80,
        y: 100,
        width: 180,
        height: 120,
    };
    windows::add_window(
        s,
        id,
        "queued desktop identity".into(),
        r,
        "bl572-queue-cx4".into(),
    );
    let w = s.windows.get_mut(&id).unwrap();
    w.geometry = r;
    w.chrome = false;
    w.maximized = false;
    w.fullscreen = false;
    w.tiled = false;
    w.ssd_radius = 0;
    w.client_pixels = Some(ClientBufferPixels {
        width: 180,
        height: 120,
        scale: 1,
        pixels: INK.repeat(180 * 120),
    });
    w.client_seq = sankasi_compositor::state::next_commit();
    windows::set_window_workspace(s, id, Some(workspace));
    s.motion.active.clear();
    s.retained.entering.clear();
}
fn painted_on(s: &mut CompositorState, id: WindowId, output: usize) {
    assert_eq!(outputs::window_output(s, id), output);
    let old = s.enter_output_view(output).unwrap();
    let g = s.windows[&id].geometry;
    let (x, y) = (
        ((g.x + 20) as f64 * s.output.scale as f64) as u32,
        ((g.y + 20) as f64 * s.output.scale as f64) as u32,
    );
    let frame = capture_screenshot(s).unwrap();
    let i = ((y * s.output.physical_size.0 + x) * 4) as usize;
    assert_eq!(
        &frame[i..i + 4],
        &INK,
        "the originally selected desktop's client must paint on its assigned monitor"
    );
    s.leave_output_view(old);
}
#[test]
#[serial_test::serial(workspace_bindings)]
fn bl572_queued_assignment_follows_its_workspace_after_an_earlier_desktop_is_removed() {
    let mut s = desk();
    windows::add_workspace(&mut s);
    let intended = WindowId(1);
    let bystander = WindowId(2);
    add(&mut s, intended, 2);
    add(&mut s, bystander, 3);
    let identity = s.pane.workspaces()[2];
    let bystander_geometry = s.windows[&bystander].geometry;
    let seq = s.windows[&intended].client_seq;
    s.pending_configure.clear();
    outputs::tick_with_slots(&mut s, &[4, 7]);
    assert_eq!(outputs::command("assign-workspace-output 7 2"), "ok");
    assert!(windows::remove_workspace(&mut s, 1));
    outputs::tick_with_slots(&mut s, &[4, 7]);
    let selected = s
        .pane
        .workspaces()
        .iter()
        .position(|id| *id == identity)
        .unwrap();
    assert_eq!(selected, 1);
    assert_eq!(
        s.pane.workspace_output(selected),
        Some(42),
        "the accepted request must follow the same desktop, not its old strip index"
    );
    assert_eq!(
        s.pane.workspace_output(2),
        None,
        "the bystander's desktop must remain unbound"
    );
    assert_eq!(s.windows[&bystander].geometry, bystander_geometry);
    assert_eq!(
        s.windows[&intended].client_seq, seq,
        "moving does not fabricate a client repaint"
    );
    assert!(s.pending_configure.iter().any(|(id, ..)| *id == intended));
    assert!(!s.pending_configure.iter().any(|(id, ..)| *id == bystander));
    painted_on(&mut s, intended, 1);
}
#[test]
#[serial_test::serial(workspace_bindings)]
fn bl572_queued_switch_follows_its_workspace_after_strip_indices_shift() {
    let mut s = desk();
    windows::add_workspace(&mut s);
    let id = WindowId(3);
    add(&mut s, id, 2);
    assert!(windows::set_workspace_output(&mut s, 2, Some(OutputId(42))));
    outputs::tick_with_slots(&mut s, &[4, 7]);
    assert_eq!(outputs::command("switch-workspace-output 7 2"), "ok");
    assert!(windows::remove_workspace(&mut s, 1));
    outputs::tick_with_slots(&mut s, &[4, 7]);
    assert_eq!(
        outputs::active(&s, 1),
        1,
        "switch the original desktop after its index changes"
    );
    assert_eq!(
        outputs::active(&s, 0),
        0,
        "the other monitor stays on its desktop"
    );
    painted_on(&mut s, id, 1);
}
#[test]
#[serial_test::serial(workspace_bindings)]
fn bl572_removed_targets_do_not_rebind_a_replacement_at_the_same_strip_index() {
    let mut s = desk();
    let count = s.pane.workspaces().len();
    let last = count - 1;
    let removed = s.pane.workspaces()[last];
    assert_eq!(
        outputs::command(&format!("assign-workspace-output 7 {last}")),
        "ok"
    );
    assert_eq!(
        outputs::command(&format!("switch-workspace-output 7 {last}")),
        "ok"
    );
    assert_eq!(outputs::command("new-workspace-output 7"), "ok");
    assert!(windows::remove_workspace(&mut s, last));
    let replacement = windows::add_workspace(&mut s);
    assert_eq!(replacement, last);
    assert_ne!(
        s.pane.workspaces()[replacement],
        removed,
        "retain main's guarantee that replacement desktops get a fresh stable ID"
    );
    outputs::tick_with_slots(&mut s, &[4, 7]);
    assert_eq!(
        s.pane.workspace_output(replacement),
        None,
        "a removed target cannot be replaced by a different desktop at the same strip index"
    );
    assert_eq!(
        s.pane.workspaces().len(),
        count + 1,
        "an independent queued New Desktop request still runs"
    );
    assert_eq!(s.pane.workspace_output(count), Some(42));
    assert_eq!(outputs::active(&s, 1), count);
}
#[test]
#[serial_test::serial(workspace_bindings)]
fn bl572_refused_removal_keeps_the_accepted_binding_and_published_view() {
    let mut s = desk();
    let id = WindowId(4);
    add(&mut s, id, 2);
    outputs::tick_with_slots(&mut s, &[4, 7]);
    assert_eq!(outputs::command("assign-workspace-output 7 2"), "ok");
    assert!(!windows::remove_workspace(&mut s, 0));
    assert!(!windows::remove_workspace(&mut s, usize::MAX));
    assert!(outputs::command("workspace-view 7").starts_with("ok "));
    outputs::tick_with_slots(&mut s, &[4, 7]);
    assert_eq!(s.pane.workspace_output(2), Some(42));
    painted_on(&mut s, id, 1);
}

#[test]
#[serial_test::serial(workspace_bindings)]
fn bl572_changed_strip_rejects_stale_commands_until_a_fresh_view_is_published() {
    let mut s = desk();
    assert!(windows::remove_workspace(&mut s, 1));
    assert_eq!(
        outputs::output_id_for_slot(7),
        Some(OutputId(42)),
        "workspace churn must not erase the monitor's stable identity"
    );
    let reply = outputs::command("workspace-view 7");
    let view: outputs::Snapshot = serde_json::from_str(reply.strip_prefix("ok ").unwrap()).unwrap();
    assert!(view.ids.is_empty());
    assert_eq!(view.active, None);
    assert!(outputs::command("assign-workspace-output 7 1").starts_with("error "));
    assert!(outputs::command("switch-workspace-output 7 1").starts_with("error "));
    let before = s.pane.workspaces().len();
    assert_eq!(
        outputs::command("new-workspace-output 7"),
        "ok",
        "New Desktop names only a monitor, not a stale strip position"
    );
    outputs::tick_with_slots(&mut s, &[4, 7]);
    assert_eq!(s.pane.workspaces().len(), before + 1);
    assert_eq!(s.pane.workspace_output(before), Some(42));
    assert!(outputs::command("workspace-view 7").starts_with("ok "));
    assert_eq!(outputs::command("assign-workspace-output 7 1"), "ok");
    outputs::tick_with_slots(&mut s, &[4, 7]);
    assert_eq!(s.pane.workspace_output(1), Some(42));
}

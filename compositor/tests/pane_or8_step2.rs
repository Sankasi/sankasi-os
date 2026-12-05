//! OR8 step 2 (docs/design/pane-split.md), headless: Pane's layout transactions land on the frame tick, whole or not at all, and a
//! window with a resize in flight is not resized again until its client answers.
use sankasi_compositor::layout_tx::{self, RESIZE_TIMEOUT_FRAMES};
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use sankasi_pane::protocol::{Op, Reply, Transaction};
use sankasi_pane::Rect as PRect;

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });
    for (id, app) in [(1u64, "org.sankasi.files"), (2, "org.sankasi.mail")] {
        windows::add_window(
            &mut s,
            WindowId(id),
            app.into(),
            Rect {
                x: 50 * id as i32,
                y: 50,
                width: 640,
                height: 480,
            },
            app.into(),
        );
    }
    s
}

/// The initial geometry of a window after add_window, which centres it in the
/// usable area (TS2). Tests that assert "nothing moved yet" must compare
/// against this, not against the coordinates passed to add_window.
fn initial_geometry(s: &CompositorState, id: u64) -> (i32, i32, u32, u32) {
    geometry(s, id)
}

fn prect(x: i32, y: i32, w: u32, h: u32) -> PRect {
    PRect {
        x,
        y,
        width: w,
        height: h,
    }
}

fn geo(id: u64, w: u32, h: u32) -> Op {
    Op::Geometry {
        id,
        rect: prect(10, 20, w, h),
    }
}

fn tx(seq: u64, ops: Vec<Op>) -> Transaction {
    Transaction {
        seq,
        frame: None,
        ops,
    }
}

fn geometry(s: &CompositorState, id: u64) -> (i32, i32, u32, u32) {
    let g = s.windows[&WindowId(id)].geometry;
    (g.x, g.y, g.width, g.height)
}

fn reply(s: &mut CompositorState) -> Reply {
    let mut r = s.layout.take_replies();
    assert_eq!(r.len(), 1, "{r:?}");
    r.remove(0)
}

fn rejected_reason(r: &Reply) -> &str {
    match r {
        Reply::Rejected { reason, .. } => reason,
        other => panic!("not rejected: {other:?}"),
    }
}

#[test]
fn a_transaction_waits_for_the_tick_then_lands_and_the_client_is_told() {
    let mut s = state();
    layout_tx::submit(&mut s, tx(1, vec![geo(1, 800, 600)]));
    assert_eq!(
        geometry(&s, 1),
        initial_geometry(&s, 1),
        "nothing moves on submit"
    );
    assert_eq!(s.layout.queued(), 1);
    assert!(s.layout.take_replies().is_empty());
    layout_tx::commit(&mut s);
    assert_eq!(geometry(&s, 1), (10, 20, 800, 600));
    assert_eq!(reply(&mut s), Reply::Applied { seq: 1 });
    assert_eq!(
        s.pending_configure,
        vec![(WindowId(1), 800, 600, false)],
        "asked of the client the way every resize is"
    );
    assert_eq!(s.layout.applied, 1);
}

#[test]
fn one_change_that_cannot_be_applied_refuses_the_whole_transaction() {
    let mut s = state();
    let initial_focus = s.focused_window;
    s.pending_configure.clear();
    layout_tx::submit(
        &mut s,
        tx(
            1,
            vec![
                geo(1, 800, 600),
                Op::Focus { id: Some(2) },
                geo(99, 800, 600),
            ],
        ),
    );
    layout_tx::commit(&mut s);
    assert_eq!(rejected_reason(&reply(&mut s)), "no window 99");
    assert_eq!(
        geometry(&s, 1),
        initial_geometry(&s, 1),
        "the valid change was not applied either"
    );
    assert_eq!(s.focused_window, initial_focus, "nor the focus");
    assert!(s.pending_configure.is_empty());
    assert_eq!(s.layout.rejected, 1);
}

#[test]
fn sizes_a_window_cannot_have_are_refused() {
    let mut s = state();
    for (seq, (w, h)) in [
        (1, (100, 100)),
        (2, (320, 239)),
        (3, (319, 240)),
        (4, (20000, 600)),
        (5, (800, 20000)),
    ] {
        layout_tx::submit(&mut s, tx(seq, vec![geo(1, w, h)]));
        layout_tx::commit(&mut s);
        let r = reply(&mut s);
        assert!(
            rejected_reason(&r).starts_with("window 1 cannot be"),
            "{w}x{h}: {r:?}"
        );
    }
    layout_tx::submit(&mut s, tx(6, vec![geo(1, 320, 240)]));
    layout_tx::commit(&mut s);
    assert_eq!(
        reply(&mut s),
        Reply::Applied { seq: 6 },
        "the smallest size is fine"
    );
}

#[test]
fn a_full_screen_window_is_not_resized_by_pane() {
    let mut s = state();
    s.windows.get_mut(&WindowId(1)).unwrap().fullscreen = true;
    layout_tx::submit(&mut s, tx(1, vec![geo(1, 800, 600)]));
    layout_tx::commit(&mut s);
    assert_eq!(rejected_reason(&reply(&mut s)), "window 1 is full screen");
}

#[test]
fn a_window_with_a_resize_in_flight_is_busy_until_its_client_commits() {
    let mut s = state();
    layout_tx::submit(&mut s, tx(1, vec![geo(1, 800, 600)]));
    layout_tx::commit(&mut s);
    assert_eq!(reply(&mut s), Reply::Applied { seq: 1 });
    assert!(s.layout.resize_in_flight(WindowId(1)));
    // a second resize before the client answered
    layout_tx::submit(&mut s, tx(2, vec![geo(1, 900, 700)]));
    layout_tx::commit(&mut s);
    assert_eq!(
        rejected_reason(&reply(&mut s)),
        "busy: window 1 has a resize in flight"
    );
    assert_eq!(geometry(&s, 1), (10, 20, 800, 600));
    // another window is not held up by it
    layout_tx::submit(&mut s, tx(3, vec![geo(2, 700, 500)]));
    layout_tx::commit(&mut s);
    assert_eq!(reply(&mut s), Reply::Applied { seq: 3 });
    // the client commits a buffer: the resize is answered
    s.windows.get_mut(&WindowId(1)).unwrap().client_seq += 1;
    layout_tx::submit(&mut s, tx(4, vec![geo(1, 900, 700)]));
    layout_tx::commit(&mut s);
    assert_eq!(reply(&mut s), Reply::Applied { seq: 4 });
    assert_eq!(geometry(&s, 1), (10, 20, 900, 700));
}

#[test]
fn a_client_that_never_answers_does_not_block_pane_for_ever() {
    let mut s = state();
    layout_tx::submit(&mut s, tx(1, vec![geo(1, 800, 600)]));
    layout_tx::commit(&mut s);
    s.layout.take_replies();
    for _ in 0..RESIZE_TIMEOUT_FRAMES - 1 {
        layout_tx::commit(&mut s);
    }
    assert!(s.layout.resize_in_flight(WindowId(1)));
    layout_tx::commit(&mut s);
    assert!(
        !s.layout.resize_in_flight(WindowId(1)),
        "after {RESIZE_TIMEOUT_FRAMES} frames it is let go"
    );
    layout_tx::submit(&mut s, tx(2, vec![geo(1, 900, 700)]));
    layout_tx::commit(&mut s);
    assert_eq!(reply(&mut s), Reply::Applied { seq: 2 });
}

#[test]
fn a_window_that_closed_clears_its_resize_and_hidden_state() {
    let mut s = state();
    layout_tx::submit(
        &mut s,
        tx(
            1,
            vec![
                geo(1, 800, 600),
                Op::Visible {
                    id: 1,
                    visible: false,
                },
            ],
        ),
    );
    layout_tx::commit(&mut s);
    assert!(s.layout.resize_in_flight(WindowId(1)) && s.layout.is_hidden(WindowId(1)));
    windows::remove_window(&mut s, WindowId(1));
    assert!(!s.layout.resize_in_flight(WindowId(1)) && !s.layout.is_hidden(WindowId(1)));
}

#[test]
fn doors_replies_a_replayed_sequence_a_stale_tick_and_a_window_that_went_while_waiting() {
    let mut s = state();
    layout_tx::submit(&mut s, tx(5, vec![geo(1, 800, 600)]));
    layout_tx::submit(&mut s, tx(5, vec![geo(2, 800, 600)]));
    let at_the_door = s.layout.take_replies();
    assert_eq!(at_the_door.len(), 1);
    assert_eq!(
        rejected_reason(&at_the_door[0]),
        "sequence number is not past the last one"
    );
    layout_tx::commit(&mut s);
    assert_eq!(reply(&mut s), Reply::Applied { seq: 5 });
    // made for a tick that has passed
    let mut late = tx(6, vec![geo(2, 800, 600)]);
    late.frame = Some(0);
    layout_tx::submit(&mut s, late);
    assert!(rejected_reason(&reply(&mut s)).starts_with("stale"));
    // the window closes while its transaction waits
    layout_tx::submit(&mut s, tx(7, vec![geo(2, 800, 600)]));
    windows::remove_window(&mut s, WindowId(2));
    layout_tx::commit(&mut s);
    assert_eq!(rejected_reason(&reply(&mut s)), "no window 2");
}

#[test]
fn a_transaction_made_for_a_later_tick_waits_for_it() {
    let mut s = state();
    let mut t = tx(1, vec![geo(1, 800, 600)]);
    t.frame = Some(3);
    layout_tx::submit(&mut s, t);
    layout_tx::commit_at(&mut s, 1);
    layout_tx::commit_at(&mut s, 2);
    assert_eq!(geometry(&s, 1), initial_geometry(&s, 1));
    assert!(s.layout.take_replies().is_empty());
    layout_tx::commit_at(&mut s, 3);
    assert_eq!(geometry(&s, 1), (10, 20, 800, 600));
    assert_eq!(reply(&mut s), Reply::Applied { seq: 1 });
}

#[test]
fn visible_hides_and_shows_a_window_without_touching_its_workspace() {
    let mut s = state();
    assert!(windows::is_window_visible(&s, WindowId(1)));
    let workspace_before = s.pane.assigned_workspace(1);
    layout_tx::submit(
        &mut s,
        tx(
            1,
            vec![Op::Visible {
                id: 1,
                visible: false,
            }],
        ),
    );
    layout_tx::commit(&mut s);
    assert!(!windows::is_window_visible(&s, WindowId(1)));
    assert!(windows::is_window_visible(&s, WindowId(2)));
    assert_eq!(
        s.pane.assigned_workspace(1),
        workspace_before,
        "Pane's workspace record is as it was"
    );
    layout_tx::submit(
        &mut s,
        tx(
            2,
            vec![Op::Visible {
                id: 1,
                visible: true,
            }],
        ),
    );
    layout_tx::commit(&mut s);
    assert!(windows::is_window_visible(&s, WindowId(1)));
}

#[test]
fn order_and_focus_changes_land_together() {
    let mut s = state();
    layout_tx::submit(
        &mut s,
        tx(
            1,
            vec![Op::Order { ids: vec![2, 1] }, Op::Focus { id: Some(1) }],
        ),
    );
    layout_tx::commit(&mut s);
    assert_eq!(reply(&mut s), Reply::Applied { seq: 1 });
    assert_eq!(s.focused_window, Some(WindowId(1)));
    let stacking = windows::stacking_order(&s);
    assert_eq!(
        stacking.last(),
        Some(&WindowId(1)),
        "the last named is topmost"
    );
    // order and focus that cannot be: a minimised window takes no focus, an order names no window twice
    s.windows.get_mut(&WindowId(2)).unwrap().minimized = true;
    layout_tx::submit(&mut s, tx(2, vec![Op::Focus { id: Some(2) }]));
    layout_tx::commit(&mut s);
    assert_eq!(
        rejected_reason(&reply(&mut s)),
        "window 2 is minimised and cannot take the focus"
    );
    layout_tx::submit(&mut s, tx(3, vec![Op::Order { ids: vec![1, 1] }]));
    layout_tx::commit(&mut s);
    assert_eq!(
        rejected_reason(&reply(&mut s)),
        "order names window 1 twice"
    );
    layout_tx::submit(&mut s, tx(4, vec![Op::Focus { id: None }]));
    layout_tx::commit(&mut s);
    assert_eq!(reply(&mut s), Reply::Applied { seq: 4 });
    assert_eq!(s.focused_window, None);
}

#[test]
fn transactions_land_in_the_order_they_were_made() {
    let mut s = state();
    layout_tx::submit(&mut s, tx(1, vec![geo(1, 800, 600)]));
    layout_tx::submit(&mut s, tx(2, vec![geo(1, 900, 700)])); // busy after the first
    layout_tx::submit(&mut s, tx(3, vec![geo(2, 700, 500)]));
    layout_tx::commit(&mut s);
    let r = s.layout.take_replies();
    assert_eq!(r[0], Reply::Applied { seq: 1 });
    assert!(rejected_reason(&r[1]).starts_with("busy"));
    assert_eq!(r[2], Reply::Applied { seq: 3 });
}

#[test]
fn the_main_loop_commits_layout_right_after_the_clients_are_polled() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs")).unwrap();
    let poll = src
        .find("wayland_socket.poll_clients(&mut state)?;")
        .expect("the loop polls clients");
    let commit = src
        .find("layout_tx::commit(&mut state);")
        .expect("the loop commits Pane's layout");
    assert!(
        commit > poll && commit - poll < 400,
        "the layout commit follows the client poll"
    );
    assert!(src.contains("mod layout_tx;"));
}

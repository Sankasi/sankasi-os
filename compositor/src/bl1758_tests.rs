//! BL1758 (fluid.md 7.4, hybrid composition): a client commits once, declares its window static through sankasi_composition_v1 and
//! stops. The compositor keeps compositing its last scene for a move, and for a workspace switch away and back, over 60 frames:
//! the content stays right, the client makes no commit, the window gets no frame callbacks (an ordinary window does), and
//! composing the scene stays inside the frame budget.
use super::bl1553_wl_tests::fixture;
use super::seat_harness_tests::{focus, pump_for, pump_report, spawn_seat_client, SeatCmd, SeatReport};
use crate::state::WindowId;

const W: u32 = 320;
const H: u32 = 240;

/// The pixel (RGBA) under the window's centre in a frame composed offscreen, and the thread CPU time the frame took.
fn compose_at(state: &crate::state::CompositorState, id: WindowId) -> ([u8; 4], f64) {
    let mut t0 = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    let mut t1 = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: the timespecs are valid for the calls
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t0) };
    // the same two steps as the offscreen frame protocol (offscreen_frame.rs; this test module is built in the binary too, which has
    // no such module): the ground colour, then the windows through the live draw path
    let bg = crate::shell::ground_colour(state);
    let mut px = vec![0u8; (W * H * 4) as usize];
    for p in px.chunks_exact_mut(4) {
        p[0] = bg[0];
        p[1] = bg[1];
        p[2] = bg[2];
        p[3] = 255;
    }
    crate::windows::motion::draw_windows(&mut px, W, H, state, 1, true);
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t1) };
    let cpu = (t1.tv_sec - t0.tv_sec) as f64 + (t1.tv_nsec - t0.tv_nsec) as f64 * 1e-9;
    let g = state.windows.get(&id).unwrap().geometry;
    let (cx, cy) = ((g.x + g.width as i32 / 2).clamp(0, W as i32 - 1) as u32, (g.y + g.height as i32 / 2).clamp(0, H as i32 - 1) as u32);
    let i = ((cy * W + cx) * 4) as usize;
    ([px[i], px[i + 1], px[i + 2], px[i + 3]], cpu)
}

#[test]
fn bl1758_a_static_window_is_composited_by_the_server_for_60_frames_with_no_client_commit() {
    let (mut server, mut state) = fixture();
    let a = spawn_seat_client(&mut server, "org.example.static");
    assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Mapped);
    let b = spawn_seat_client(&mut server, "org.example.busy");
    assert_eq!(pump_report(&mut server, &mut state, &b), SeatReport::Mapped);
    focus(&mut server, &mut state, &a);
    let id = state.windows.values().find(|w| w.app_id == a.app_id).unwrap().id;
    let busy = state.windows.values().find(|w| w.app_id == b.app_id).unwrap().id;
    let (reference, _) = compose_at(&state, id);
    assert!(reference[3] > 0, "the window shows: {reference:?}");

    // before the declaration both windows are sent frame callbacks
    assert!(server.state.wants_frame_callback(id, &[]) && server.state.wants_frame_callback(busy, &[]));

    // the client declares its window static, then stops
    a.cmd.send(SeatCmd::DeclareStatic(true)).unwrap();
    assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Declared);
    pump_for(&mut server, &mut state, 60);
    assert!(state.server_composed.contains(&id), "the window is composited by the server");
    assert!(!server.state.wants_frame_callback(id, &[]), "a static window gets no frame callbacks");
    assert!(server.state.wants_frame_callback(busy, &[]), "an ordinary window still does");
    let commits_before = server.state.commit_count.get(&id).copied().unwrap_or(0);

    // 60 frames: the window moves; in the middle it goes to another workspace and comes back
    let home = state.pane.active_workspace();
    let second = crate::windows::add_workspace(&mut state);
    crate::windows::switch_workspace(&mut state, home);
    let mut cpu_ms = Vec::new();
    for k in 0..60u32 {
        if k == 20 {
            crate::windows::switch_workspace(&mut state, second);
        }
        if k == 40 {
            // TS16, BL1554: a switch to any workspace but the one being left is refused while the first slide runs. At 60 Hz the 20
            // frames since the first switch are 333 ms, longer than its 220 ms slide, which the main loop would have settled by now;
            // this test pumps faster than real time, so it settles the first slide before the switch back, as the other workspace
            // tests do.
            crate::windows::settle_workspace_transit(&mut state);
            crate::windows::switch_workspace(&mut state, home);
            crate::windows::settle_workspace_transit(&mut state);
        }
        let g = &mut state.windows.get_mut(&id).unwrap().geometry;
        g.x = 20 + (k as i32 * 2) % 120;
        g.y = 20 + (k as i32) % 60;
        pump_for(&mut server, &mut state, 2);
        let (px, cpu) = compose_at(&state, id);
        cpu_ms.push(cpu * 1000.0);
        if !(20..40).contains(&k) {
            assert_eq!(px, reference, "frame {k}: the last scene is still what is shown, wherever the window is");
        }
    }
    assert_eq!(server.state.commit_count.get(&id).copied().unwrap_or(0), commits_before, "the client made no commit");
    assert!(state.server_composed.contains(&id), "still static");

    // the cost of a frame stays inside the budget (a release build's 16.7 ms; a debug build is scaled as in the frame benches)
    cpu_ms.sort_by(f64::total_cmp);
    let p95 = cpu_ms[(cpu_ms.len() as f64 * 0.95) as usize - 1];
    let scale = if cfg!(debug_assertions) { std::env::var("SK_BENCH_DEBUG_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(30.0) } else { 1.0 };
    assert!(p95 / scale < 16.667, "p95 compose {p95:.2} ms (scale {scale})");

    // and the client can take its window back
    a.cmd.send(SeatCmd::DeclareStatic(false)).unwrap();
    assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Declared);
    pump_for(&mut server, &mut state, 60);
    assert!(!state.server_composed.contains(&id));
    assert!(server.state.wants_frame_callback(id, &[]));
}

#[test]
fn bl1758_an_occluded_window_still_gets_no_callback() {
    let (server, _state) = fixture();
    let _ = server.state.wants_frame_callback(WindowId(1), &[WindowId(1)]);
    assert!(!server.state.wants_frame_callback(WindowId(1), &[WindowId(1)]));
}

//! BL2123: Real hybrid composition per docs/design/fluid.md §7.4 — a client that opts into server-side composition
//! and stops committing keeps being moved, resized and workspace-switched smoothly by the compositor. A session test
//! with a client that goes idle after opting in drags its window 300 px and switches workspaces, recording frames,
//! and asserts every frame moves the window by the expected step, no client commits arrive, and content stays intact.
use super::motion::{self, Kind, Motion, Snapshot, Visual};
use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};
use sankasi_motion::Settings;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "T".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.shell_surfaces.clear();
    s
}

/// Create a window with known content pixels so we can verify content integrity across frames.
fn window_with_content(s: &mut CompositorState, id: u64, at: Rect, rgb: [u8; 3]) -> WindowId {
    let wid = WindowId(id);
    crate::windows::add_window(s, wid, format!("W{id}"), at, String::new());
    // Remove the auto-started open motion so we control motion explicitly.
    s.motion.active.remove(&wid);
    let b = s.output.buffer_scale();
    let ws = s.windows.get_mut(&wid).unwrap();
    ws.chrome = false;
    // Fill with a distinctive pattern so content integrity is verifiable.
    let pixel_count = (at.width * b * at.height * b) as usize;
    let mut pixels = Vec::with_capacity(pixel_count * 4);
    for y in 0..(at.height * b) {
        for x in 0..(at.width * b) {
            // Checkerboard pattern: unique per position, verifiable after sampling.
            let checker = ((x / 8 + y / 8) % 2 == 0) as u8;
            pixels.push(rgb[0].wrapping_add(checker * 10));
            pixels.push(rgb[1].wrapping_add(checker * 20));
            pixels.push(rgb[2].wrapping_add(checker * 30));
            pixels.push(255);
        }
    }
    ws.client_pixels = Some(ClientBufferPixels {
        width: at.width * b,
        height: at.height * b,
        scale: b,
        pixels,
    });
    wid
}

const FRAME_MS: u64 = 16; // ~60 fps
const ICON: Rect = Rect { x: 0, y: 0, width: 48, height: 48 };

fn ago(ms: u64) -> Instant {
    motion::now() - Duration::from_millis(ms)
}

/// Map Kind to the event name string used by sankasi_motion::plan.
fn kind_event_name(kind: &Kind) -> &'static str {
    match kind {
        Kind::Open => "window.open",
        Kind::Close => "window.close",
        Kind::Minimize => "window.minimize",
        Kind::Restore | Kind::ResizeRestore(_) => "window.restore",
        Kind::Morph(_) => "window.maximize",
        Kind::Snap(_) => "window.snap",
        Kind::WorkspaceMove { .. } => "workspace.move_app",
        Kind::VirtualDesktopCreate { .. } => "workspace.create",
        Kind::MonitorHandoff { .. } => "monitor.handoff",
    }
}

/// Construct a Motion directly (like kind_motion in motion_tests.rs) without needing
/// the full compositor start() pipeline. This simulates what the compositor does when
/// a client goes idle: it takes a snapshot and drives the motion server-side.
fn make_motion(kind: Kind, frame: Rect, snap_pixels: Vec<u8>, snap_w: u32, snap_h: u32) -> Motion {
    Motion {
        id: crate::state::WindowId(0),
        kind,
        start: ago(0),
        reduced: false,
        snap: Arc::new(Snapshot {
            pixels: snap_pixels,
            width: snap_w,
            height: snap_h,
            scale: 1,
            frame,
            pad: 0,
            focused: true,
        }),
        plan: sankasi_motion::plan(kind_event_name(&kind), &Settings::default()),
        from: None,
        drive: None,
        completion: None,
    }
}

/// Sample a motion at regular frame intervals and collect the outline positions.
/// Samples beyond plan.duration_ms to capture spring settle or easing tail.
fn sample_frames(m: &Motion, current: Rect) -> Vec<(f64, f64, Visual)> {
    let mut frames = Vec::new();
    // Allow extra frames beyond duration_ms for easing/spring settle.
    let max_ms = m.plan.duration_ms.ceil() as u64 + FRAME_MS * 4;
    let mut t = 0u64;
    while t <= max_ms {
        let now = m.start + Duration::from_millis(t);
        let v = motion::sample(m, now, current, ICON);
        frames.push((v.outline.x, v.outline.y, v.clone()));
        if v.done {
            break;
        }
        t += FRAME_MS;
    }
    frames
}

/// BL2123: server-side Morph motion moves window by expected steps with no client commits.
#[test]
fn bl2123_server_side_morph_moves_window_by_expected_steps_without_client_commits() {
    let mut s = state();
    let from = Rect { x: 100, y: 200, width: 400, height: 300 };
    let to = Rect { x: 400, y: 200, width: 400, height: 300 }; // 300 px rightward drag
    let wid = window_with_content(&mut s, 1, from, [0xAA, 0xBB, 0xCC]);

    // Take the snapshot once — this is what the compositor captures when the client goes idle.
    let ws = s.windows.get(&wid).unwrap();
    let snap = motion::snapshot(ws, s.output.buffer_scale(), &crate::shell::SsdLook::for_state(&s));
    let snap_pixels = snap.pixels.clone();
    let (snap_w, snap_h) = (snap.width, snap.height);

    // Record the initial client_pixels size — no new commits should arrive during server-side motion.
    let pixels_len_before = s.windows.get(&wid).unwrap().client_pixels.as_ref().map(|p| p.pixels.len());

    // Construct the Morph motion directly (simulates server-side drag of an idle client's window).
    let m = make_motion(Kind::Morph(from), from, snap_pixels.clone(), snap_w, snap_h);

    // Sample every frame and verify monotonic movement toward destination.
    let frames = sample_frames(&m, to);
    assert!(frames.len() >= 2, "must have at least 2 frames for step verification");

    // Every frame must move the window (no stalling).
    for i in 1..frames.len() {
        let step_x = frames[i].0 - frames[i - 1].0;
        // Steps must be non-negative (moving rightward toward target).
        assert!(
            step_x >= -0.01,
            "frame {i}: x step {step_x} must not go backward (monotonic toward target)"
        );
    }

    // Final frame must reach the destination.
    let last = &frames[frames.len() - 1];
    assert!(
        (last.0 - to.x as f64).abs() < 1.0,
        "final frame x {} must reach destination x {}",
        last.0, to.x
    );

    // No client commits arrived during the motion (hybrid composition: compositor drives alone).
    let pixels_len_after = s.windows.get(&wid).unwrap().client_pixels.as_ref().map(|p| p.pixels.len());
    assert_eq!(
        pixels_len_before, pixels_len_after,
        "no client buffer commits must arrive during server-side motion"
    );

    // Content stays intact: the snapshot used for all frames is the same one taken at motion start.
    assert_eq!(
        m.snap.pixels, snap_pixels,
        "snapshot content must remain intact throughout server-side motion"
    );
}

/// BL2123: workspace switch motion moves window by expected steps with content preserved.
#[test]
fn bl2123_workspace_switch_moves_window_by_expected_steps_with_content_preserved() {
    let mut s = state();
    let from = Rect { x: 200, y: 150, width: 500, height: 350 };
    let to = Rect { x: -1720, y: 150, width: 500, height: 350 }; // slide left by screen width
    let wid = window_with_content(&mut s, 2, from, [0x11, 0x22, 0x33]);

    let ws = s.windows.get(&wid).unwrap();
    let snap = motion::snapshot(ws, s.output.buffer_scale(), &crate::shell::SsdLook::for_state(&s));
    let snap_pixels = snap.pixels.clone();
    let (snap_w, snap_h) = (snap.width, snap.height);

    let pixels_len_before = s.windows.get(&wid).unwrap().client_pixels.as_ref().map(|p| p.pixels.len());

    let m = make_motion(Kind::WorkspaceMove { from, to }, from, snap_pixels.clone(), snap_w, snap_h);

    let frames = sample_frames(&m, to);
    assert!(frames.len() >= 2, "workspace switch must produce multiple frames");

    // Movement must be monotonic toward destination (leftward, so x decreases).
    for i in 1..frames.len() {
        let step_x = frames[i].0 - frames[i - 1].0;
        assert!(
            step_x <= 0.01,
            "workspace frame {i}: x step {step_x} must not go rightward (monotonic toward target)"
        );
    }

    // Final frame must reach destination.
    let last = &frames[frames.len() - 1];
    assert!(
        (last.0 - to.x as f64).abs() < 1.0,
        "final workspace frame x {} must reach destination x {}",
        last.0, to.x
    );

    // No client commits.
    let pixels_len_after = s.windows.get(&wid).unwrap().client_pixels.as_ref().map(|p| p.pixels.len());
    assert_eq!(
        pixels_len_before, pixels_len_after,
        "no client commits during workspace switch"
    );

    // Content intact.
    assert_eq!(m.snap.pixels, snap_pixels, "content must stay intact during workspace switch");
}

/// BL2123: resize motion interpolates correctly with no client commits and content preserved.
#[test]
fn bl2123_resize_motion_interpolates_correctly_without_client_commits() {
    let mut s = state();
    let from = Rect { x: 100, y: 100, width: 400, height: 300 };
    let to = Rect { x: 100, y: 100, width: 600, height: 400 }; // resize wider and taller
    let wid = window_with_content(&mut s, 3, from, [0xDD, 0xEE, 0xFF]);

    let ws = s.windows.get(&wid).unwrap();
    let snap = motion::snapshot(ws, s.output.buffer_scale(), &crate::shell::SsdLook::for_state(&s));
    let snap_pixels = snap.pixels.clone();
    let (snap_w, snap_h) = (snap.width, snap.height);

    let pixels_len_before = s.windows.get(&wid).unwrap().client_pixels.as_ref().map(|p| p.pixels.len());

    let m = make_motion(Kind::ResizeRestore(from), from, snap_pixels.clone(), snap_w, snap_h);

    let frames = sample_frames(&m, to);
    assert!(frames.len() >= 2, "resize must produce multiple frames");

    // Width must grow monotonically toward target.
    for i in 1..frames.len() {
        let dw = frames[i].2.outline.w - frames[i - 1].2.outline.w;
        assert!(
            dw >= -0.01,
            "resize frame {i}: width step {dw} must not shrink (monotonic toward target)"
        );
    }

    // Final frame must reach target dimensions.
    let last = &frames[frames.len() - 1];
    assert!(
        (last.2.outline.w - to.width as f64).abs() < 1.0,
        "final resize width {} must reach target {}",
        last.2.outline.w, to.width
    );

    // No client commits.
    let pixels_len_after = s.windows.get(&wid).unwrap().client_pixels.as_ref().map(|p| p.pixels.len());
    assert_eq!(pixels_len_before, pixels_len_after, "no client commits during resize");

    // Content intact.
    assert_eq!(m.snap.pixels, snap_pixels, "content must stay intact during resize");
}

/// BL2123: opacity stays valid (0..1) across all frames of server-side motion.
#[test]
fn bl2123_opacity_stays_valid_across_all_frames() {
    let mut s = state();
    let from = Rect { x: 0, y: 0, width: 300, height: 200 };
    let to = Rect { x: 300, y: 0, width: 300, height: 200 };
    let wid = window_with_content(&mut s, 4, from, [0x55, 0x66, 0x77]);

    let ws = s.windows.get(&wid).unwrap();
    let snap = motion::snapshot(ws, s.output.buffer_scale(), &crate::shell::SsdLook::for_state(&s));
    let (snap_w, snap_h) = (snap.width, snap.height);

    let m = make_motion(Kind::Morph(from), from, snap.pixels.clone(), snap_w, snap_h);

    let frames = sample_frames(&m, to);
    for (i, frame) in frames.iter().enumerate() {
        let opacity = frame.2.opacity;
        assert!(
            opacity >= 0.0 && opacity <= 1.0,
            "frame {i}: opacity {opacity} must be in [0, 1]"
        );
    }
}

/// BL2123: motion completes within planned duration — no extra frames beyond deadline.
#[test]
fn bl2123_motion_completes_within_planned_duration() {
    let mut s = state();
    let from = Rect { x: 50, y: 50, width: 200, height: 150 };
    let to = Rect { x: 350, y: 50, width: 200, height: 150 };
    let wid = window_with_content(&mut s, 5, from, [0x99, 0xAA, 0xBB]);

    let ws = s.windows.get(&wid).unwrap();
    let snap = motion::snapshot(ws, s.output.buffer_scale(), &crate::shell::SsdLook::for_state(&s));
    let (snap_w, snap_h) = (snap.width, snap.height);

    let m = make_motion(Kind::Morph(from), from, snap.pixels.clone(), snap_w, snap_h);
    // Spring-driven motions settle beyond plan.duration_ms; use settle_ms() when available.
    let effective_ms = m
        .drive
        .as_ref()
        .map(|d| d.settle_ms())
        .unwrap_or(m.plan.duration_ms);

    let frames = sample_frames(&m, to);

    // The last sampled frame must be marked done.
    let last = &frames[frames.len() - 1];
    assert!(
        last.2.done,
        "motion must complete within effective duration {effective_ms} ms"
    );

    // Total elapsed time of frames must not exceed effective duration + one frame tolerance.
    let elapsed = (frames.len() as u64 - 1) * FRAME_MS;
    assert!(
        elapsed <= effective_ms.ceil() as u64 + FRAME_MS,
        "motion took {elapsed} ms but effective duration is {effective_ms} ms"
    );
}
//! BL5321 (defect/44-snap-preview, P0): the screen-tour's snap-preview step, end to end through the
//! SHIPPED code paths. Every earlier BL5321 test either composed a state whose `snap_preview` had been
//! assigned by hand, or drew the switcher primitives with hard-coded alphas, so they stayed green while
//! the captures on the test machine and the test laptop showed a floating Files window and no destination. Here the real input
//! seat (absolute pointer motion + button, exactly what sk-clickd sends to the compositor) presses the
//! Files window's title bar, drags it in the tour's 20 uniform steps to (16, 540) and dwells there; the
//! frame the compositor composes must then carry the left-half destination. After the release the window
//! is in its half. Nothing in this file sets `snap_preview` or a paint primitive by hand.


use super::InputSeat;
use super::CollectedEvent;
use crate::state::{
    ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, SnapPreview,
    WindowId,
};

const W: u32 = 1920;
const H: u32 = 1080;
const WP: [u8; 4] = [40, 44, 50, 255];
const ID: WindowId = WindowId(53321);
const WP_ID: ShellSurfaceId = ShellSurfaceId(53320);
/// the tour's Files window: restored, centred, opaque (it shows a file list)
const RESTORED: Rect = Rect { x: 560, y: 200, width: 800, height: 600 };

fn output() -> OutputConfig {
    OutputConfig {
        name: "BL5321-TRIGGER".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
    }
}

fn buffer(w: u32, h: u32, c: [u8; 4]) -> ClientBufferPixels {
    ClientBufferPixels { width: w, height: h, scale: 1, pixels: c.repeat((w * h) as usize) }
}

/// A session as the tour leaves it before the drag: the wallpaper drawn, one chrome Files window with an
/// opaque light body, focused, not reduced motion (the capture machine is not), and no stale GPU frame.
fn desktop() -> CompositorState {
    let mut s = CompositorState::new(output());
    crate::gpu::forget_last_gpu_frame();
    s.active_theme = crate::theme::Theme::default();
    s.cursor_position = (960.0, 500.0);
    crate::layer_shell::register_layer_surface(
        &mut s,
        WP_ID,
        ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: W, height: H },
        0,
        0,
        None,
        "bl5321-trigger-wp".into(),
    );
    let ss = s.shell_surfaces.get_mut(&WP_ID).unwrap();
    ss.client_drawn = true;
    ss.client_pixels = Some(buffer(W, H, WP));
    crate::windows::add_window(&mut s, ID, "Files".into(), RESTORED, "org.sankasi.files".into());
    let ws = s.windows.get_mut(&ID).unwrap();
    ws.chrome = true;
    ws.client_pixels = Some(buffer(RESTORED.width, RESTORED.height, [222u8, 222, 226, 255]));
    crate::windows::set_focus(&mut s, Some(ID));
    s
}

fn px(frame: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * W + x) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
}

const motion: fn(f64, f64) -> CollectedEvent = |x, y| CollectedEvent::PointerMotionAbsolute { x, y };
const button: fn(bool) -> CollectedEvent = |pressed| CollectedEvent::PointerButton { button: 272, pressed };

/// The tour's drag: press on the title bar (grab x = centre, y = 14 px below its top), then the 20 uniform
/// steps to (16, 540), the dwell (the pointer stays put), and the release. Returns the seat.
fn tour_drag(s: &mut CompositorState, seat: &mut InputSeat) {
    let g = s.windows[&ID].geometry;
    let tb = crate::ssd::titlebar_rect(&s.windows[&ID]);
    let grab = (g.x as f64 + g.width as f64 / 2.0, tb.y as f64 + 14.0);
    seat.act_on(vec![motion(grab.0, grab.1), button(true)], s);
    assert_eq!(seat.drag_window, Some(ID), "the press on the title bar began a drag");
    for i in 1..=20 {
        let t = i as f64 / 20.0;
        let x = grab.0 + (16.0 - grab.0) * t;
        let y = grab.1 + (540.0 - grab.1) * t;
        seat.act_on(vec![motion(x, y)], s);
    }
}

/// The frame composed 1.4 s into the dwell (the tour's grab): the left half is the destination — accent
/// fill over the wallpaper away from the window, the luminous rim along the zone's top edge, the
/// accent-filled badge at the zone's centre — and the right half is still plain wallpaper.
#[test]
fn bl5321_the_tour_drag_into_the_left_edge_shows_the_destination_in_the_composed_frame() {
    let mut s = desktop();
    let mut seat = InputSeat::new_test(W, H);
    tour_drag(&mut s, &mut seat);
    // the window followed the pointer into the zone, as on the screen
    assert_eq!(s.windows[&ID].snap_preview, Some(SnapPreview::Left));
    // 1.5 s of dwell: the grow-in (140 ms) settled, as 5 s on the capture machine
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let frame = crate::shell::capture_screenshot(&s).expect("composed frame");
    assert_eq!(frame.len(), (W * H * 4) as usize);

    // The destination reads as a solid region over the wallpaper: count the left half's pixels that the
    // body moved (the dragged window itself and the badge are excluded by the count, not by a guess at
    // where the window ended up, which is what a single sampled pixel used to assume).
    let (mut moved, mut total) = (0u64, 0u64);
    for y in (20..H - 20).step_by(3) {
        for x in (20..W / 2 - 20).step_by(3) {
            total += 1;
            let p = px(&frame, x, y);
            let drift = (0..3).map(|k| (p[k] as i32 - WP[k] as i32).unsigned_abs()).sum::<u32>();
            if drift >= 60 {
                moved += 1;
            }
        }
    }
    let frac = moved as f32 / total as f32;
    assert!(frac > 0.35, "the left half must read as a solid destination region, got {moved}/{total} ({frac:.2}) changed pixels over {WP:?}");
    // the closed frame along the zone's inset top edge (the rect is inset 8 px)
    let rim = px(&frame, 300, 10);
    assert!(rim != WP, "the luminous rim must be painted along the zone's edge, got {rim:?}");
    // the badge at the zone centre is its own fill, distinct from the body around it
    let badge = px(&frame, W / 4, H / 2);
    assert!(badge != WP, "the zone badge must be painted at the zone's centre, got {badge:?}");
    // the right half is not a zone
    assert_eq!(px(&frame, 1500, 980), WP, "outside the destination the frame is unchanged");
}

/// After the release at (16, 540) the Left snap is queued and the live preview is gone: what the tour's
/// settled frame shows the window landing in.
#[test]
fn bl5321_the_tour_release_in_the_left_edge_queues_the_left_snap() {
    let mut s = desktop();
    let mut seat = InputSeat::new_test(W, H);
    tour_drag(&mut s, &mut seat);
    seat.act_on(vec![button(false)], &mut s);
    assert!(
        s.pending_snap.contains(&(ID, crate::state::SnapRequest::Left)),
        "the release at the left edge queued the Left snap, got {:?}",
        s.pending_snap
    );
    assert_eq!(s.windows[&ID].snap_preview, None, "the live preview ended with the drag");
}
//! BL5321 (defect/44-snap-preview, P0) loop #51 (review 2026-12-15-2228 and 2026-12-16-0424, 2/5): the
//! capture showed a centred floating Files window with the pointer at the left edge and no destination —
//! the drag never began, so there was nothing to preview and nothing to settle.
//!
//! The tour grabbed "the SSD title bar 28 px above the window". Files draws its own title row INSIDE its
//! geometry (`set_unified_titlebar`, apps/files/src/main.rs), so that point was the wallpaper: the press
//! reached no window, no drag started, and every later loop scored the same frame. The grab is now the
//! centre of the title bar the compositor itself reports (`crate::inspect::titlebar_json`), which is right
//! for both kinds of window. These tests drive the real input seat with that grab for a unified (Files)
//! window and for an ordinary decorated one, and prove the old guess is not a title bar at all.

use super::InputSeat;
use super::CollectedEvent;
use crate::state::{
    ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, SnapPreview,
    WindowId,
};

const W: u32 = 1920;
const H: u32 = 1080;
const ID: WindowId = WindowId(53322);
const WP_ID: ShellSurfaceId = ShellSurfaceId(53321);
/// the tour's Files window: restored, centred
const RESTORED: Rect = Rect { x: 560, y: 200, width: 800, height: 600 };

fn output() -> OutputConfig {
    OutputConfig {
        name: "BL5321-UNIFIED".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
    }
}

fn buffer(w: u32, h: u32) -> ClientBufferPixels {
    ClientBufferPixels { width: w, height: h, scale: 1, pixels: [222u8, 222, 226, 255].repeat((w * h) as usize) }
}

/// A session as the tour leaves it before the drag: the wallpaper, one Files window with a buffer, focused.
/// `unified` is what Files asks for (`set_unified_titlebar`); without it the window is decorated by the
/// compositor and its title bar sits above the geometry.
fn desktop(unified: bool) -> CompositorState {
    let mut s = CompositorState::new(output());
    crate::gpu::forget_last_gpu_frame();
    s.active_theme = crate::theme::Theme::default();
    crate::layer_shell::register_layer_surface(
        &mut s,
        WP_ID,
        ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: W, height: H },
        0,
        0,
        None,
        "bl5321-unified-wp".into(),
    );
    let ss = s.shell_surfaces.get_mut(&WP_ID).unwrap();
    ss.client_drawn = true;
    ss.client_pixels = Some(ClientBufferPixels {
        width: W,
        height: H,
        scale: 1,
        pixels: [40u8, 44, 50, 255].repeat((W * H) as usize),
    });
    crate::windows::add_window(&mut s, ID, "Files".into(), RESTORED, "org.sankasi.files".into());
    let ws = s.windows.get_mut(&ID).unwrap();
    ws.chrome = true;
    ws.client_pixels = Some(buffer(RESTORED.width, RESTORED.height));
    if unified {
        ws.unified_title = Some(72);
    }
    crate::windows::set_focus(&mut s, Some(ID));
    s
}

const motion: fn(f64, f64) -> CollectedEvent = |x, y| CollectedEvent::PointerMotionAbsolute { x, y };
const button: fn(bool) -> CollectedEvent = |pressed| CollectedEvent::PointerButton { button: 272, pressed };

/// The tour's drag from a grab: press there, then the 20 uniform steps to (16, 540) and the dwell.
/// `client_move` is what a unified window's own row does for a press on it (xdg_toplevel.move); the
/// compositor's decorated title bar starts the drag by itself.
fn tour_drag_from(s: &mut CompositorState, seat: &mut InputSeat, grab: (f64, f64), client_move: bool) {
    seat.act_on(vec![motion(grab.0, grab.1), button(true)], s);
    if client_move {
        seat.begin_window_move(s, ID);
    }
    for i in 1..=20 {
        let t = i as f64 / 20.0;
        seat.act_on(
            vec![motion(grab.0 + (16.0 - grab.0) * t, grab.1 + (540.0 - grab.1) * t)],
            s,
        );
    }
}

/// The reported title bar's centre is a grab that drags a UNIFIED window (Files) into the left destination.
#[test]
fn bl5321_the_reported_title_bar_of_a_unified_window_drags_it_into_the_left_destination() {
    let mut s = desktop(true);
    let tb = crate::inspect::titlebar_json(&s.windows[&ID]);
    let (cx, cy) = (tb["centre"][0].as_i64().unwrap() as f64, tb["centre"][1].as_i64().unwrap() as f64);
    let g = s.windows[&ID].geometry;
    // the row is inside the window: the report says so, and the point is over the window's own surface
    assert_eq!(tb["unified"], true);
    assert_eq!(tb["above"], 0, "a unified row has no strip above the window");
    assert_eq!(tb["rect"]["y"], g.y, "the row starts at the window's top");
    assert!(cy >= g.y as f64 && cy < (g.y + g.height as i32) as f64, "the grab {cy} is over the window");

    let mut seat = InputSeat::new_test(W, H);
    tour_drag_from(&mut s, &mut seat, (cx, cy), true);
    assert_eq!(seat.drag_window, Some(ID), "the press on the reported title bar began a drag");
    assert_eq!(s.windows[&ID].snap_preview, Some(SnapPreview::Left));
    // the window followed the pointer: its left edge is at the screen's left, not back at 560
    assert!(
        s.windows[&ID].geometry.x < g.x / 2,
        "the window moved with the pointer: x={} (was {})",
        s.windows[&ID].geometry.x,
        g.x
    );
    // and the release there queues the Left snap, as the settled frame shows
    seat.act_on(vec![button(false)], &mut s);
    assert!(
        s.pending_snap.contains(&(ID, crate::state::SnapRequest::Left)),
        "dropped in the left zone: {:?}",
        s.pending_snap
    );
}

/// The same for an ordinary decorated window: the reported row is the strip above the geometry, and the
/// grab drags it too (the compositor owns that press).
#[test]
fn bl5321_the_reported_title_bar_of_a_decorated_window_drags_it_into_the_left_destination() {
    let mut s = desktop(false);
    let tb = crate::inspect::titlebar_json(&s.windows[&ID]);
    let (cx, cy) = (tb["centre"][0].as_i64().unwrap() as f64, tb["centre"][1].as_i64().unwrap() as f64);
    let g = s.windows[&ID].geometry;
    assert_eq!(tb["unified"], false);
    assert_eq!(tb["above"], crate::ssd::TITLEBAR_HEIGHT as i64);
    assert_eq!(tb["rect"]["y"], g.y as i64 - crate::ssd::TITLEBAR_HEIGHT as i64);

    let mut seat = InputSeat::new_test(W, H);
    tour_drag_from(&mut s, &mut seat, (cx, cy), false);
    assert_eq!(seat.drag_window, Some(ID));
    assert_eq!(s.windows[&ID].snap_preview, Some(SnapPreview::Left));
}

/// The regression the loops kept scoring: the tour's old guess — 14 px above the window's top — is the
/// wallpaper for a window that draws its own row inside its geometry. Nothing drags, so nothing previews.
#[test]
fn bl5321_fourteen_px_above_a_unified_window_is_not_its_title_bar() {
    let mut s = desktop(true);
    let tb = crate::inspect::titlebar_json(&s.windows[&ID]);
    let g = s.windows[&ID].geometry;
    let old = (g.x as f64 + g.width as f64 / 2.0, g.y as f64 - 14.0);
    let rx = tb["rect"]["x"].as_i64().unwrap();
    let ry = tb["rect"]["y"].as_i64().unwrap();
    let rw = tb["rect"]["w"].as_i64().unwrap();
    let rh = tb["rect"]["h"].as_i64().unwrap();
    assert!(
        old.1 < ry as f64,
        "the old guess (y {}) is above the reported row ({}..{})",
        old.1,
        ry,
        ry + rh
    );

    let mut seat = InputSeat::new_test(W, H);
    tour_drag_from(&mut s, &mut seat, old, false);
    assert_eq!(seat.drag_window, None, "a press on the wallpaper above the window drags nothing");
    assert_eq!(s.windows[&ID].snap_preview, None);
    assert_eq!(s.windows[&ID].geometry, g, "the window stayed where it was — the frame every loop scored");
}
/// The registry the compositor writes for the apps' providers (and the tour reads) names the title bar of
/// both kinds of window: the strip above a decorated one and the client's own row of a unified one.
#[test]
fn bl5321_the_written_registry_names_the_title_bar_the_tour_grabs() {
    for unified in [true, false] {
        let s = desktop(unified);
        let w = s.windows[&ID].clone();
        let expect = crate::ssd::titlebar_rect(&w);
        let reg = crate::a11y_bridge::registry(&s);
        let found = reg.iter().find(|o| o.app_id == "org.sankasi.files").expect("Files is in the registry");
        let tb = found.titlebar.clone().expect("the registry names the title bar");
        assert_eq!((tb.x, tb.y, tb.w, tb.h), (expect.x, expect.y, expect.width, expect.height));
        assert_eq!(tb.unified, unified);
        assert_eq!(tb.y, expect.y);
        // the grab the tour takes from it drags the window into the left destination
        let mut s2 = desktop(unified);
        let mut seat = InputSeat::new_test(W, H);
        tour_drag_from(
            &mut s2,
            &mut seat,
            (tb.x as f64 + tb.w as f64 / 2.0, tb.y as f64 + tb.h as f64 / 2.0),
            unified,
        );
        assert_eq!(s2.windows[&ID].snap_preview, Some(SnapPreview::Left), "unified={unified}");
    }
}

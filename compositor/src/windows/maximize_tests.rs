//! Maximized windows stay below the top bar (owner PC, 6 Nov: with the package top bar at 3840x2160 scale 2 a
//! maximized Code window drew its titlebar over the bar; its close and minimise buttons sat on the clock).

use super::*;
use crate::state::{OutputConfig, ShellKind, ShellSurfaceId};

fn state(physical: (u32, u32), scale: f64) -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "T".into(),
        physical_size: physical,
        scale,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        })
}

fn native_bar(s: &mut CompositorState) {
    let (w, _) = s.output.logical_size();
    crate::shell::add_shell_surface(
        s,
        ShellSurfaceId(1),
        ShellKind::TopBar,
        Rect {
            x: 0,
            y: 0,
            width: w,
            height: 32,
        },
        10,
    );
}

/// The DP4 package bar: a Panel layer surface with a 32 px exclusive zone.
fn package_bar(s: &mut CompositorState, zone: u32) {
    let (w, _) = s.output.logical_size();
    crate::layer_shell::register_layer_surface(
        s,
        ShellSurfaceId(5000),
        ShellKind::TopBar,
        Rect {
            x: 0,
            y: 0,
            width: w,
            height: zone,
        },
        20,
        zone,
        None,
        String::new(),
    );
}

#[test]
fn top_reserve_comes_from_the_bar_in_use() {
    let mut s = state((1920, 1080), 1.0);
    assert_eq!(
        top_reserve(&s),
        TOP_BAR_HEIGHT,
        "no bar yet: the old constant"
    );
    native_bar(&mut s);
    assert_eq!(top_reserve(&s), 32);
    let mut p = state((1920, 1080), 1.0);
    package_bar(&mut p, 32);
    assert_eq!(top_reserve(&p), 32, "the package bar's exclusive zone");
    package_bar(&mut p, 40);
    assert_eq!(top_reserve(&p), 40);
    // a hidden bar reserves nothing
    p.shell_surfaces
        .get_mut(&ShellSurfaceId(5000))
        .unwrap()
        .visible = false;
    assert_eq!(top_reserve(&p), TOP_BAR_HEIGHT);
}

#[test]
fn a_maximized_window_with_a_titlebar_starts_below_bar_and_titlebar() {
    // 3840x2160 at scale 2, the owner PC
    let mut s = state((3840, 2160), 2.0);
    package_bar(&mut s, 32);
    let r = maximized_rect(&s, true);
    // 14 Nov: TITLEBAR_HEIGHT=28, so maximized y = 32+28=60, height = 1080-60
    assert_eq!((r.x, r.y, r.width, r.height), (0, 32 + 28, 1920, 1080 - 60));
    // the titlebar is drawn TITLEBAR_HEIGHT above the geometry: it starts at the bar's lower edge, not on the bar
    assert_eq!(r.y - TITLEBAR_HEIGHT as i32, 32);
    let r = maximized_rect(&s, false);
    assert_eq!(
        (r.y, r.height),
        (32, 1080 - 32),
        "a chromeless window only clears the bar"
    );
}

#[test]
fn the_titlebar_of_a_maximized_window_no_longer_covers_the_bar() {
    let mut s = state((1920, 1080), 1.0);
    package_bar(&mut s, 32);
    let id = WindowId(1001);
    let r = maximized_rect(&s, true);
    add_window(&mut s, id, "Code".into(), r, String::new());
    let ws = s.windows.get_mut(&id).unwrap();
    ws.chrome = true;
    ws.maximized = true;
    ws.geometry = r;
    let ws = &s.windows[&id];
    let tb = crate::ssd::titlebar_rect(ws);
    assert!(tb.y >= 32, "titlebar at y {} overlaps the 32 px bar", tb.y);
    for b in crate::ssd::button_rects(ws) {
        assert!(b.y >= 32, "a titlebar button at y {} sits on the bar", b.y);
    }
}

#[test]
fn maximized_and_snapped_windows_end_above_the_dock() {
    // owner PC: the dock covered the bottom of maximized windows. The dock package floats (720 x 104, 4 px off the
    // bottom edge) and reserves no exclusive zone.
    let mut s = state((3840, 2160), 2.0);
    package_bar(&mut s, 32);
    crate::layer_shell::register_layer_surface(
        &mut s,
        ShellSurfaceId(5001),
        ShellKind::Dock,
        Rect {
            x: 600,
            y: 1080 - 4 - 104,
            width: 720,
            height: 104,
        },
        20,
        0,
        None,
        String::new(),
    );
    assert_eq!(bottom_reserve(&s), 108);
    // DG4 (design review 7 Nov): the dock floats over the window area, so a maximised or snapped window reaches the bottom
    let r = maximized_rect(&s, true);
    assert_eq!(
        r.y + r.height as i32,
        1080,
        "under the dock, to the bottom edge"
    );
    // BL3160: the half keeps the 8 px margin from the bottom edge too
    let half = snap_rect(&s, true, false);
    assert_eq!(half.y + half.height as i32, 1080 - 8);
    // a hidden dock keeps nothing free
    s.shell_surfaces
        .get_mut(&ShellSurfaceId(5001))
        .unwrap()
        .visible = false;
    assert_eq!(bottom_reserve(&s), 0);
    // 14 Nov: TITLEBAR_HEIGHT=28, so maximized height = 1080-60
    assert_eq!(maximized_rect(&s, true).height, 1080 - 60);
}

// ---- design review 22 Nov 03:50 MST: the desktop lives inside Home's work area, every window keeps its title bar ----

fn with_home(s: &mut CompositorState, reported: Option<Rect>) {
    let (w, h) = s.output.logical_size();
    s.home_work_area = Some(Rect {
        x: 0,
        y: 0,
        width: w,
        height: h,
    });
    s.home_content = reported;
}

/// What Home reports from its laid-out `home-content-area`: right of the 248 px pane, under the top row, above the composer.
const HOME_CONTENT: Rect = Rect {
    x: 248,
    y: 76,
    width: 1664,
    height: 900,
};

#[test]
fn the_work_area_is_homes_reported_rect_while_home_runs() {
    let mut s = state((1920, 1080), 1.0);
    package_bar(&mut s, 32);
    assert_eq!(
        work_area(&s).x,
        0,
        "without Home the work area is the screen below the bar"
    );
    with_home(&mut s, Some(HOME_CONTENT));
    assert_eq!(work_area(&s), HOME_CONTENT);
    assert_eq!(home_content_rect(&s), Some(HOME_CONTENT));
}

#[test]
fn before_home_reports_the_fallback_insets_keep_windows_off_the_pane_and_composer() {
    let mut s = state((1920, 1080), 1.0);
    with_home(&mut s, None);
    let wa = work_area(&s);
    let (l, t, r, b) = HOME_FALLBACK_INSETS;
    assert_eq!((wa.x, wa.y), (l as i32, t as i32));
    assert_eq!(wa.width, 1920 - l - r);
    assert_eq!(wa.height, 1080 - t - b);
}

#[test]
fn a_reported_rect_outside_the_surface_is_clamped_to_it() {
    let mut s = state((1920, 1080), 1.0);
    with_home(
        &mut s,
        Some(Rect {
            x: 1800,
            y: -50,
            width: 900,
            height: 5000,
        }),
    );
    let wa = work_area(&s);
    assert!(wa.x >= 0 && wa.y >= 0);
    assert!(wa.x + wa.width as i32 <= 1920 && wa.y + wa.height as i32 <= 1080);
}

#[test]
fn a_maximized_window_fills_the_work_area_and_keeps_its_title_bar_inside_it() {
    let mut s = state((1920, 1080), 1.0);
    with_home(&mut s, Some(HOME_CONTENT));
    let r = maximized_rect(&s, true);
    // the client area leaves the 28 px title bar; the bar's top edge is the work area's top edge
    assert_eq!(r.x, HOME_CONTENT.x);
    assert_eq!(r.y - TITLEBAR_HEIGHT as i32, HOME_CONTENT.y);
    assert_eq!(r.width, HOME_CONTENT.width);
    assert_eq!(
        r.y + r.height as i32,
        HOME_CONTENT.y + HOME_CONTENT.height as i32
    );
}

/// the test machine WN6 (26 Nov) read a maximized Terminal at y=56 h=1024 against a work area y=28 h=1052 and took it for a 28 px gap
/// from a second exclusive zone. It is the title bar: the inspect report gives the client rect, and the title bar sits
/// inside the work area. Without Home the same rule holds: the client starts one title bar below the work area's top and
/// ends exactly at its bottom, whatever the exclusive zones reserve.
#[test]
fn a_maximized_client_is_the_work_area_minus_its_title_bar_without_home() {
    let s = state((1920, 1080), 1.0);
    let wa = work_area(&s);
    let r = maximized_rect(&s, true);
    assert_eq!(r.x, wa.x);
    assert_eq!(r.y, wa.y + TITLEBAR_HEIGHT as i32, "the client starts one title bar below the work area's top");
    assert_eq!(r.height + TITLEBAR_HEIGHT, wa.height, "title bar + client fill the work area exactly");
    assert_eq!(r.y + r.height as i32, wa.y + wa.height as i32, "and end at its bottom");
    // an undecorated (client-side decorated) window fills the work area itself
    let u = maximized_rect(&s, false);
    assert_eq!((u.y, u.height), (wa.y, wa.height));
}

#[test]
fn a_new_app_opens_in_the_work_area_with_a_title_bar() {
    let mut s = state((1920, 1080), 1.0);
    with_home(&mut s, Some(HOME_CONTENT));
    let id = WindowId(2001);
    add_window(
        &mut s,
        id,
        "Calc".into(),
        Rect {
            x: 10,
            y: 10,
            width: 400,
            height: 300,
        },
        "org.sankasi.calculator".into(),
    );
    let ws = &s.windows[&id];
    assert!(
        ws.chrome,
        "the title bar is not removed for a window in Home's work area"
    );
    assert!(ws.maximized);
    assert_eq!(ws.host_id, Some(HOME_HOST));
    let edge = crate::ssd::edge_rect(ws);
    // the whole frame, title bar included, is inside the work area
    assert!(edge.x >= HOME_CONTENT.x && edge.y >= HOME_CONTENT.y);
    assert!(edge.x + edge.width as i32 <= HOME_CONTENT.x + HOME_CONTENT.width as i32);
    assert!(edge.y + edge.height as i32 <= HOME_CONTENT.y + HOME_CONTENT.height as i32);
    assert_eq!(crate::ssd::client_rect(ws).y, ws.geometry.y);
    // a hosted window is not drawn without decoration
    let look = crate::shell::SsdLook::default();
    assert!(crate::gpu::layers::window_deco(ws, 1, &look).is_some());
}

#[test]
fn a_floating_window_is_fitted_and_resized_only_inside_the_work_area() {
    let mut s = state((1920, 1080), 1.0);
    with_home(&mut s, Some(HOME_CONTENT));
    let f = fit_in_work_area(
        &s,
        Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        true,
    );
    assert!(f.x >= HOME_CONTENT.x, "not over the left pane");
    assert!(
        f.y - TITLEBAR_HEIGHT as i32 >= HOME_CONTENT.y,
        "not over the top row"
    );
    let g = fit_in_work_area(
        &s,
        Rect {
            x: 1800,
            y: 1000,
            width: 800,
            height: 600,
        },
        true,
    );
    assert!(g.x + g.width as i32 <= HOME_CONTENT.x + HOME_CONTENT.width as i32);
    assert!(
        g.y + g.height as i32 <= HOME_CONTENT.y + HOME_CONTENT.height as i32,
        "not over the composer"
    );
    let big = resize_rect(&s, f, EDGE_LEFT | EDGE_BOTTOM, -2000, 2000, true);
    assert!(big.x >= HOME_CONTENT.x);
    assert!(big.y + big.height as i32 <= HOME_CONTENT.y + HOME_CONTENT.height as i32);
}

#[test]
fn a_window_tiles_and_maximises_at_the_edges_of_the_work_area_not_the_screen() {
    use crate::state::SnapRequest;
    let mut s = state((1920, 1080), 1.0);
    // no Home: the screen's edges, as before
    assert_eq!(snap_area(&s).width, 1920);
    assert_eq!(
        edge_snap_in(2.0, 500.0, snap_area(&s)),
        Some(SnapRequest::Left)
    );
    with_home(&mut s, Some(HOME_CONTENT));
    let a = snap_area(&s);
    assert_eq!(a, HOME_CONTENT);
    // at the work area's left edge (right of the pane) it tiles left; at the screen edge over the pane too (past it)
    assert_eq!(edge_snap_in(250.0, 500.0, a), Some(SnapRequest::Left));
    assert_eq!(edge_snap_in(2.0, 500.0, a), Some(SnapRequest::Left));
    assert_eq!(edge_snap_in(1910.0, 500.0, a), Some(SnapRequest::Right));
    assert_eq!(edge_snap_in(900.0, 78.0, a), Some(SnapRequest::Maximize));
    assert_eq!(edge_snap_in(900.0, 500.0, a), None);
    // BL357 (snap_rect comment, windows/mod.rs line 443): a half tile is against the physical output edge, not Home's pane
    // BL3160: inset by the 8 px SNAP_MARGIN like every zone
    let r = snap_rect(&s, true, false);
    assert_eq!(r.x, 8);
    assert_eq!(r.width, (1920 - 16) / 2);
}

fn open(s: &mut CompositorState, n: u64, w: u32, h: u32) -> WindowId {
    let id = WindowId(n);
    add_window(
        s,
        id,
        "App".into(),
        Rect {
            x: 290,
            y: 100,
            width: w,
            height: h,
        },
        "org.sankasi.calculator".into(),
    );
    id
}

fn frame_inside(s: &CompositorState, id: WindowId, wa: Rect) {
    let ws = &s.windows[&id];
    let tb = if ws.chrome { TITLEBAR_HEIGHT as i32 } else { 0 };
    let g = ws.geometry;
    assert!(
        g.x >= wa.x && g.y - tb >= wa.y,
        "{g:?} not over the pane or top row of {wa:?}"
    );
    assert!(
        g.x + g.width as i32 <= wa.x + wa.width as i32,
        "{g:?} past the right edge of {wa:?}"
    );
    assert!(
        g.y + g.height as i32 <= wa.y + wa.height as i32,
        "{g:?} over the composer of {wa:?}"
    );
}

#[test]
fn a_floating_window_with_an_oversized_size_is_shrunk_into_the_work_area() {
    let mut s = state((1920, 1080), 1.0);
    with_home(&mut s, Some(HOME_CONTENT));
    let id = open(&mut s, 3001, 3000, 2000);
    // the app is not maximised (the user restored it, or the client committed its own size)
    s.windows.get_mut(&id).unwrap().maximized = false;
    s.windows.get_mut(&id).unwrap().geometry = Rect {
        x: 290,
        y: 100,
        width: 2400,
        height: 1500,
    };
    s.pending_configure.clear();
    assert!(contain_in_work_area(&mut s, id));
    frame_inside(&s, id, HOME_CONTENT);
    assert_eq!(
        s.pending_configure.last().map(|c| (c.0, c.1, c.2)),
        Some((
            id,
            s.windows[&id].geometry.width,
            s.windows[&id].geometry.height
        )),
        "the client is told its new size"
    );
    assert!(!contain_in_work_area(&mut s, id), "nothing more to do");
}

#[test]
fn windows_follow_homes_work_area_when_it_is_reported_after_they_mapped() {
    let mut s = state((1920, 1080), 1.0);
    with_home(&mut s, None); // mapped under the fallback insets
    let max = open(&mut s, 3101, 600, 400);
    let floating = open(&mut s, 3102, 1200, 700);
    {
        let w = s.windows.get_mut(&floating).unwrap();
        w.maximized = false;
        w.geometry = Rect {
            x: 1000,
            y: 800,
            width: 1200,
            height: 700,
        };
    }
    // Home then reports a smaller area (its composer is two lines tall)
    let report = Rect {
        x: 248,
        y: 76,
        width: 1500,
        height: 820,
    };
    s.home_content = Some(report);
    contain_all_in_work_area(&mut s);
    frame_inside(&s, max, report);
    frame_inside(&s, floating, report);
    assert_eq!(
        s.windows[&max].geometry,
        maximized_rect(&s, true),
        "a maximised window fills the report"
    );
    // and as the composer grows again the windows give way
    let smaller = Rect {
        x: 248,
        y: 76,
        width: 1500,
        height: 700,
    };
    s.home_content = Some(smaller);
    contain_all_in_work_area(&mut s);
    frame_inside(&s, max, smaller);
    frame_inside(&s, floating, smaller);
}

/// BL774 (WN3, the test machine 26 Nov): Super+Down on a window that fills the work area must restore it even when it was never flagged
/// maximized (apps open at the maximized size); a snapped window goes back; a normal floating window is minimised
/// (docs/user-guide.md: "restore or minimise").
#[test]
fn bl774_super_down_restores_what_fills_the_work_area_unsnaps_and_minimises_the_rest() {
    let mut s = state((1920, 1080), 1.0);
    native_bar(&mut s);
    let id = WindowId(7);
    add_window(&mut s, id, "T".into(), Rect { x: 0, y: 0, width: 100, height: 100 }, "com.test.t".into());
    let m = maximized_rect(&s, true);
    s.windows.get_mut(&id).unwrap().geometry = m;
    assert!(!s.windows[&id].maximized, "never flagged");
    assert!(fills_work_area(&s, id), "but it fills the work area");
    assert_eq!(restore_action(false, fills_work_area(&s, id), false), RestoreAction::Unmaximize);
    // a floating window of its own size does not fill it
    s.windows.get_mut(&id).unwrap().geometry = Rect { x: 200, y: 100, width: 800, height: 600 };
    assert!(!fills_work_area(&s, id));
    assert_eq!(restore_action(false, false, false), RestoreAction::Minimise);
    assert_eq!(restore_action(false, false, true), RestoreAction::Unsnap);
    assert_eq!(restore_action(true, false, true), RestoreAction::Unmaximize, "maximized wins over snapped");
    // a half does not count as filling it
    let half = snap_rect(&s, true, false);
    s.windows.get_mut(&id).unwrap().geometry = half;
    assert!(!fills_work_area(&s, id));
}

/// BL874: the greeter covers the whole output with no chrome (it used to be a maximized window under an empty top-bar strip, with a
/// title row of traffic lights and a tab strip over its top edge); any other app keeps its chrome.
#[test]
fn the_greeter_window_covers_the_output_without_chrome() {
    let mut s = state((1920, 1080), 1.0);
    native_bar(&mut s);
    let g = Rect { x: 0, y: 40, width: 800, height: 600 };
    add_window(&mut s, WindowId(1), "Sankasi OS".into(), g, GREETER_APP_ID.into());
    add_window(&mut s, WindowId(2), "Files".into(), g, "sankasi-files".into());
    assert!(s.windows[&WindowId(1)].chrome, "an ordinary window has chrome before the rule");
    assert!(make_greeter_fullscreen(&mut s, WindowId(1)));
    let w = &s.windows[&WindowId(1)];
    assert!(!w.chrome && w.fullscreen && !w.maximized);
    assert_eq!((w.geometry.x, w.geometry.y, w.geometry.width, w.geometry.height), (0, 0, 1920, 1080));
    assert_eq!(s.pending_configure.last().map(|c| (c.0, c.1, c.2)), Some((WindowId(1), 1920, 1080)));
    assert!(s.auto_hide_bars, "no bar over the greeter");
    // another app is not touched
    assert!(!make_greeter_fullscreen(&mut s, WindowId(2)));
    assert!(s.windows[&WindowId(2)].chrome && !s.windows[&WindowId(2)].fullscreen);
}

/// BL4318: on the live USB the compositor runs in kiosk mode (greeter mode) with the installer as its only client, and the installer covers the whole output with no chrome, as the greeter
/// does. In the ordinary desktop session (not greeter mode) the installer keeps its window and its chrome.
#[test]
fn the_installer_is_the_whole_screen_only_in_the_live_kiosk_session() {
    let g = Rect { x: 0, y: 40, width: 800, height: 600 };
    let mut s = state((1920, 1080), 1.0);
    native_bar(&mut s);
    add_window(&mut s, WindowId(1), "Sankasi OS installer".into(), g, INSTALLER_APP_ID.into());
    assert!(!make_greeter_fullscreen(&mut s, WindowId(1)), "an installer started inside a desktop session is an ordinary window");
    assert!(s.windows[&WindowId(1)].chrome && !s.windows[&WindowId(1)].fullscreen);
    s.greeter_mode = true; // SANKASI_GREETER_MODE=1, what image/live/sankasi-installer-session.sh sets
    assert!(is_kiosk_app(&s, INSTALLER_APP_ID) && is_kiosk_app(&s, GREETER_APP_ID) && !is_kiosk_app(&s, "sankasi-files"));
    assert!(make_greeter_fullscreen(&mut s, WindowId(1)));
    let w = &s.windows[&WindowId(1)];
    assert!(!w.chrome && w.fullscreen && !w.maximized);
    assert_eq!((w.geometry.x, w.geometry.y, w.geometry.width, w.geometry.height), (0, 0, 1920, 1080));
    assert!(!kiosk_needs_fullscreen(&s, WindowId(1)), "already fullscreen: the map-time rule must not send another configure on every commit (the blank-screen loop of build 7)");
}

#[test]
fn the_kiosk_rule_runs_once_for_a_window_that_is_not_fullscreen_yet() {
    let g = Rect { x: 0, y: 40, width: 800, height: 600 };
    let mut s = state((1920, 1080), 1.0);
    native_bar(&mut s);
    add_window(&mut s, WindowId(1), "Sankasi OS installer".into(), g, INSTALLER_APP_ID.into());
    assert!(!kiosk_needs_fullscreen(&s, WindowId(1)), "not in the kiosk session");
    s.greeter_mode = true;
    assert!(kiosk_needs_fullscreen(&s, WindowId(1)));
    assert!(make_greeter_fullscreen(&mut s, WindowId(1)));
    assert!(!kiosk_needs_fullscreen(&s, WindowId(1)));
    assert!(!kiosk_needs_fullscreen(&s, WindowId(99)), "no such window");
}

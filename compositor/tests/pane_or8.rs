//! OR8 (docs/design/pane-split.md), step 1, headless: the window policy (workspaces, focus order, tiling) is Pane's model
//! (platform/pane) and the compositor goes through it. A Pane restart (its state through the file, then reattachment to the
//! compositor's windows) moves no window and changes no window's visibility, focus order or stacking.
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows::{self, TileZone};

fn state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

fn rect(x: i32, y: i32, w: u32, h: u32) -> Rect {
    Rect {
        x,
        y,
        width: w,
        height: h,
    }
}

/// Three windows: files on workspace 1, mail tiled left, notes unassigned; focus order notes, mail, files.
fn busy() -> CompositorState {
    let mut s = state();
    windows::add_workspace(&mut s);
    for (id, app, g) in [
        (1, "org.sankasi.files", rect(100, 100, 800, 600)),
        (2, "org.sankasi.mail", rect(200, 150, 700, 500)),
        (3, "org.sankasi.notes", rect(300, 200, 640, 480)),
    ] {
        windows::add_window(&mut s, WindowId(id), app.into(), g, app.into());
    }
    windows::set_window_workspace(&mut s, WindowId(1), Some(1));
    windows::snap_to_tile(&mut s, WindowId(2), TileZone::LeftHalf).unwrap();
    for id in [1, 2, 3] {
        windows::set_focus(&mut s, Some(WindowId(id)));
    }
    s
}

/// What a person could see move: every window's geometry, whether it is shown, the switcher and stacking orders, the focus.
#[derive(Debug, PartialEq)]
struct Picture {
    geometry: Vec<(u64, Rect)>,
    shown: Vec<(u64, bool)>,
    switcher: Vec<WindowId>,
    stacking: Vec<WindowId>,
    focus: Option<WindowId>,
}

fn picture(s: &CompositorState) -> Picture {
    let mut ids: Vec<WindowId> = s.windows.keys().copied().collect();
    ids.sort_by_key(|w| w.0);
    Picture {
        geometry: ids.iter().map(|w| (w.0, s.windows[w].geometry)).collect(),
        shown: ids
            .iter()
            .map(|w| (w.0, windows::is_window_visible(s, *w)))
            .collect(),
        switcher: windows::switcher_order(s),
        stacking: windows::stacking_order(s),
        focus: s.focused_window,
    }
}

fn live(s: &CompositorState) -> Vec<(u64, String)> {
    s.windows
        .values()
        .map(|w| (w.id.0, w.app_id.clone()))
        .collect()
}

#[test]
fn the_compositors_window_calls_are_recorded_in_pane() {
    let s = busy();
    // four workspaces by default (BL132) plus the one `busy` adds
    assert_eq!(s.pane.workspaces(), [0, 1, 2, 3, 4]);
    assert_eq!(s.pane.assigned_workspace(1), Some(1));
    assert_eq!(s.pane.mru(), [3, 2, 1]);
    assert_eq!(s.focus_mru().map(|w| w.0).collect::<Vec<_>>(), [3, 2, 1]);
    // every window announced its identity when it opened
    let report = s.pane.clone().reattach(&live(&s));
    assert_eq!(report.kept, vec![1, 2, 3]);
    assert!(report.dropped.is_empty() && report.unknown.is_empty());
}

#[test]
fn a_pane_restart_through_its_file_moves_no_window() {
    let mut s = busy();
    let before = picture(&s);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pane").join("state.json");
    sankasi_pane::save_atomic(&file, &s.pane).unwrap();
    // Pane goes away and comes back: a new model from the file, then reattachment to the windows the compositor has
    s.pane = sankasi_pane::PaneModel::new();
    let mut back = sankasi_pane::load(&file).unwrap().unwrap();
    let report = back.reattach(&live(&s));
    assert_eq!(report.kept, vec![1, 2, 3]);
    s.pane = back;
    assert_eq!(
        picture(&s),
        before,
        "geometry, visibility, switcher order, stacking and focus are as they were"
    );
    // and it still works afterwards
    windows::switch_workspace(&mut s, 1);
    assert!(windows::is_window_visible(&s, WindowId(1)));
}

#[test]
fn a_pane_that_lost_its_state_moves_no_window_either_it_only_forgets_the_workspaces() {
    let mut s = busy();
    let geometry = picture(&s).geometry;
    s.pane = sankasi_pane::PaneModel::new();
    assert_eq!(
        picture(&s).geometry,
        geometry,
        "windows keep their places without Pane's records"
    );
    assert!(
        windows::is_window_visible(&s, WindowId(1)),
        "with no workspace record every window follows the active one"
    );
}

#[test]
fn tiling_comes_from_pane_and_a_window_dragged_out_goes_back() {
    let mut s = state();
    windows::add_window(
        &mut s,
        WindowId(1),
        "W".into(),
        rect(120, 140, 700, 500),
        "app".into(),
    );
    // TS2 centres the window in the usable area; capture the real initial
    // geometry so restore assertions match what add_window actually placed.
    let initial = s.windows[&WindowId(1)].geometry;
    let (ux, uy, uw, uh) = windows::usable_area(&s);
    windows::snap_to_tile(&mut s, WindowId(1), TileZone::RightHalf).unwrap();
    let g = s.windows[&WindowId(1)].geometry;
    assert_eq!(
        (g.x, g.y, g.width, g.height),
        (ux + (uw / 2) as i32, uy, uw - uw / 2, uh)
    );
    let tile = *s.pane.tile(1).unwrap();
    assert_eq!(tile.zone, TileZone::RightHalf);
    assert_eq!(
        tile.restore.map(|r| (r.x, r.y, r.width, r.height)),
        Some((initial.x, initial.y, initial.width, initial.height))
    );
    // tiled again into another zone: it still goes back to where it was before the first tile
    windows::snap_to_tile(&mut s, WindowId(1), TileZone::TopLeft).unwrap();
    assert_eq!(
        s.pane.tile(1).unwrap().restore.map(|r| (r.x, r.y)),
        Some((initial.x, initial.y))
    );
    // taking it out of the tile by a move forgets the tile
    windows::begin_move(&mut s, WindowId(1), 10, 10).unwrap();
    assert_eq!(s.pane.tile(1), None);
}

#[test]
fn the_six_zones_partition_the_usable_area() {
    let mut s = state();
    windows::add_window(
        &mut s,
        WindowId(1),
        "W".into(),
        rect(0, 0, 400, 300),
        "app".into(),
    );
    let (ux, uy, uw, uh) = windows::usable_area(&s);
    let mut area = 0u64;
    for zone in [
        TileZone::TopLeft,
        TileZone::TopRight,
        TileZone::BottomLeft,
        TileZone::BottomRight,
    ] {
        windows::snap_to_tile(&mut s, WindowId(1), zone).unwrap();
        let g = s.windows[&WindowId(1)].geometry;
        assert!(
            g.x >= ux
                && g.y >= uy
                && g.x + g.width as i32 <= ux + uw as i32
                && g.y + g.height as i32 <= uy + uh as i32
        );
        area += g.width as u64 * g.height as u64;
    }
    assert_eq!(
        area,
        uw as u64 * uh as u64,
        "four quarters cover the whole usable area"
    );
}

#[test]
fn a_closed_window_leaves_pane_and_hands_over_the_focus() {
    let mut s = busy();
    windows::remove_window(&mut s, WindowId(3));
    assert_eq!(
        s.pane.mru(),
        [2, 1].map(|x: u64| x),
        "the closed window is out of the order"
    );
    assert_eq!(
        s.focused_window,
        Some(WindowId(2)),
        "focus goes to the most recently focused window"
    );
    assert_eq!(s.pane.tile(3), None);
    windows::remove_window(&mut s, WindowId(2));
    assert_eq!(s.pane.tile(2), None, "its tile is forgotten");
}

#[test]
fn a_workspace_that_does_not_exist_is_not_assigned() {
    let mut s = state();
    windows::add_window(
        &mut s,
        WindowId(1),
        "W".into(),
        rect(0, 0, 400, 300),
        "app".into(),
    );
    windows::set_window_workspace(&mut s, WindowId(1), Some(5));
    assert!(
        windows::is_window_visible(&s, WindowId(1)),
        "it is not hidden for good on a workspace nobody can switch to"
    );
}

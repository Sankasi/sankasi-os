//! BL1638 (the collection behaviours data model) and BL1639 (they are enforced), docs/design/fluid.md 12.2.
//!
//! BL1638: every bit is set through the live request path (the launch socket's `window-behavior` command, applied by the main loop's
//! tick) and read back; a conflicting pair is refused; an app's rule in window-rules.toml sets them when its window opens.
//! BL1639: a headless session with five windows carrying different bits, asserting workspace membership, the switcher list and the
//! full screen and tiling outcomes of each, and that a stationary window does not move while the workspace slides.
use super::collection::{self, CollectionBehavior as B};
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig};

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL1638".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.cursor_position = (-100.0, -100.0);
    s.display_modes.reduced_motion = false;
    s
}

fn window(s: &mut CompositorState, id: u64, app: &str, r: Rect, colour: [u8; 3]) -> WindowId {
    let wid = WindowId(id);
    add_window(s, wid, format!("w{id}"), r, app.into());
    let ws = s.windows.get_mut(&wid).unwrap();
    ws.geometry = r;
    ws.chrome = false;
    ws.client_pixels = Some(ClientBufferPixels { width: r.width, height: r.height, scale: 1, pixels: [colour[0], colour[1], colour[2], 255].repeat((r.width * r.height) as usize) });
    s.motion.active.remove(&wid);
    wid
}

fn r(x: i32, y: i32, w: u32, h: u32) -> Rect {
    Rect { x, y, width: w, height: h }
}

// ---- BL1638 ----------------------------------------------------------------------------------------------------------------

#[test]
#[serial_test::serial(window_behavior)]
fn bl1638_every_bit_is_set_through_the_launch_socket_and_read_back() {
    let mut s = state();
    let id = window(&mut s, 1638, "com.test.bits", r(100, 100, 300, 200), [20, 20, 20]);
    collection::tick(&mut s); // the window is published to the request path
    assert_eq!(collection::command("window-behavior 1638"), "ok ", "a new window carries no behavior");
    assert_eq!(collection::BEHAVIORS.len(), 16);
    for (name, bit) in collection::BEHAVIORS {
        assert_eq!(collection::command(&format!("window-behavior 1638 set {name}")), "ok", "{name}: accepted");
        collection::tick(&mut s);
        assert_eq!(collection::command("window-behavior 1638"), format!("ok {name}"), "{name} reads back");
        assert_eq!(collection::get(&s, id), *bit, "{name}: the window's set is that one bit");
        assert_eq!(collection::command(&format!("window-behavior 1638 clear {name}")), "ok");
        collection::tick(&mut s);
        assert_eq!(collection::command("window-behavior 1638"), "ok ", "{name} clears");
    }
    // several compatible bits at once, read in table order
    for n in ["stationary", "allWorkspaces", "tilingAllowed"] {
        assert_eq!(collection::command(&format!("window-behavior 1638 set {n}")), "ok");
    }
    collection::tick(&mut s);
    assert_eq!(collection::command("window-behavior 1638"), "ok allWorkspaces,tilingAllowed,stationary");
    // what the request path does not know
    assert!(collection::command("window-behavior 1638 set nonsense").starts_with("error unknown behavior"));
    assert!(collection::command("window-behavior 9999 set stationary").starts_with("error unknown window"));
    assert!(collection::command("window-behavior x").starts_with("error"));
}

#[test]
#[serial_test::serial(window_behavior)]
fn bl1638_a_conflicting_pair_is_refused_and_the_set_is_unchanged() {
    let mut s = state();
    let id = window(&mut s, 1639, "com.test.conflict", r(100, 100, 300, 200), [20, 20, 20]);
    collection::tick(&mut s);
    assert_eq!(collection::command("window-behavior 1639 set tilingAllowed"), "ok");
    collection::tick(&mut s);
    let refused = collection::command("window-behavior 1639 set tilingDisallowed");
    assert_eq!(refused, "error conflicting behaviors tilingAllowed and tilingDisallowed");
    collection::tick(&mut s);
    assert_eq!(collection::get(&s, id), B::TILING_ALLOWED, "the set is unchanged by the refused request");
    // two requests in one tick cannot slip a pair past the check
    assert_eq!(collection::command("window-behavior 1639 set fullscreenPrimary"), "ok");
    assert!(collection::command("window-behavior 1639 set fullscreenDisabled").starts_with("error conflicting"));
    collection::tick(&mut s);
    assert_eq!(collection::get(&s, id), B::TILING_ALLOWED.with(B::FULLSCREEN_PRIMARY));
    // and the model refuses it directly too
    assert!(collection::set_bits(&mut s, id, B::TILING_DISALLOWED).is_err());
    assert!(collection::set_bits(&mut s, id, B::PRIMARY.with(B::AUXILIARY)).is_err());
    assert_eq!(collection::get(&s, id), B::TILING_ALLOWED.with(B::FULLSCREEN_PRIMARY));
}

#[test]
fn bl1638_an_app_rule_sets_its_windows_behaviors_when_they_open() {
    let mut s = state();
    s.window_collection_rules = crate::window_rules::parse_collection_rules(
        r#"
[[rules]]
app_id = "com.test.pinned"
collection = ["allWorkspaces", "stationary", "ignoredByCycling"]

[[rules]]
app_id = "com.test.confused"
collection = ["tilingAllowed", "tilingDisallowed", "transient"]
"#,
    );
    let pinned = window(&mut s, 1, "com.test.pinned", r(100, 100, 300, 200), [20, 20, 20]);
    assert_eq!(collection::get(&s, pinned), B::ALL_WORKSPACES.with(B::STATIONARY).with(B::IGNORED_BY_CYCLING));
    let confused = window(&mut s, 2, "com.test.confused", r(500, 100, 300, 200), [20, 20, 20]);
    assert_eq!(collection::get(&s, confused), B::TILING_ALLOWED.with(B::TRANSIENT), "the second of a conflicting pair is refused, the rest apply");
    let plain = window(&mut s, 3, "com.test.plain", r(900, 100, 300, 200), [20, 20, 20]);
    assert_eq!(collection::get(&s, plain), B::NONE);
}

#[test]
fn bl1638_default_lets_the_shell_infer_the_rest_without_overruling_the_window() {
    let mut s = state();
    let id = window(&mut s, 1, "com.test.inferred", r(100, 100, 300, 200), [20, 20, 20]);
    assert_eq!(collection::effective(&s, id), B::NONE, "no behavior and no default: nothing inferred");
    collection::set_bits(&mut s, id, B::DEFAULT).unwrap();
    let e = collection::effective(&s, id);
    for b in [B::MANAGED_BY_SHELL, B::TILING_ALLOWED, B::FULLSCREEN_PRIMARY, B::PARTICIPATES_IN_CYCLE] {
        assert!(e.contains(b), "inferred {:?}", b.names());
    }
    collection::set_bits(&mut s, id, B::TILING_DISALLOWED).unwrap();
    let e = collection::effective(&s, id);
    assert!(e.contains(B::TILING_DISALLOWED) && !e.contains(B::TILING_ALLOWED), "an inferred behavior never contradicts a set one");
}

// ---- BL1639 ----------------------------------------------------------------------------------------------------------------

/// Five windows with different bits, two workspaces.
struct Session {
    s: CompositorState,
    everywhere: WindowId,
    stationary: WindowId,
    transient: WindowId,
    ignored: WindowId,
    locked: WindowId,
    plain: WindowId,
}

fn session() -> Session {
    let mut s = state();
    add_workspace(&mut s);
    let everywhere = window(&mut s, 11, "com.test.everywhere", r(60, 120, 200, 150), [200, 60, 60]);
    let stationary = window(&mut s, 12, "com.test.stationary", r(300, 120, 200, 150), [60, 200, 60]);
    let transient = window(&mut s, 13, "com.test.transient", r(540, 120, 200, 150), [60, 60, 200]);
    let ignored = window(&mut s, 14, "com.test.ignored", r(780, 120, 200, 150), [200, 200, 60]);
    let locked = window(&mut s, 15, "com.test.locked", r(1020, 120, 200, 150), [60, 200, 200]);
    let plain = window(&mut s, 16, "com.test.plain", r(1260, 120, 200, 150), [200, 60, 200]);
    for (id, bits) in [
        (everywhere, B::ALL_WORKSPACES),
        (stationary, B::STATIONARY),
        (transient, B::TRANSIENT),
        (ignored, B::IGNORED_BY_CYCLING),
        (locked, B::FULLSCREEN_DISABLED.with(B::TILING_DISALLOWED)),
    ] {
        collection::set_bits(&mut s, id, bits).unwrap();
    }
    // every window but the pinned one belongs to workspace 0
    for id in [stationary, transient, ignored, locked, plain] {
        set_window_workspace(&mut s, id, Some(0));
    }
    set_window_workspace(&mut s, everywhere, Some(0));
    Session { s, everywhere, stationary, transient, ignored, locked, plain }
}

#[test]
fn bl1639_all_workspaces_windows_are_present_in_every_workspace() {
    let mut x = session();
    assert!(is_window_visible(&x.s, x.everywhere) && is_window_visible(&x.s, x.plain));
    x.s.pane.switch_workspace(1);
    assert!(is_window_visible(&x.s, x.everywhere), "allWorkspaces: still shown on the other workspace");
    assert!(!is_window_visible(&x.s, x.plain), "a plain window stays on its own workspace");
    let counts = crate::workspace_mgmt::counts(&x.s);
    assert_eq!(counts[1], 1, "the strip counts the pinned window on workspace 1");
    assert_eq!(counts[0], 6, "and on workspace 0");
}

#[test]
fn bl1639_transient_and_ignored_by_cycling_windows_are_absent_from_the_switcher_and_the_overview() {
    let x = session();
    let list = switcher_order(&x.s);
    assert!(!list.contains(&x.transient), "transient is not shown in the switcher or the overview");
    assert!(!list.contains(&x.ignored), "ignoredByCycling is excluded from cycling");
    for id in [x.everywhere, x.stationary, x.locked, x.plain] {
        assert!(list.contains(&id), "{:?} is listed", id);
    }
    assert_eq!(list.len(), 4);
}

#[test]
fn bl1639_fullscreen_disabled_refuses_fullscreen_and_tiling_disallowed_floats() {
    let mut x = session();
    assert!(set_fullscreen(&mut x.s, x.locked, true).is_err(), "fullscreenDisabled refuses the request");
    assert!(!x.s.windows[&x.locked].fullscreen);
    assert!(crate::xdg_shell::request_fullscreen(&mut x.s, x.locked).is_err(), "and the xdg-shell request");
    assert!(snap_to_tile(&mut x.s, x.locked, TileZone::LeftHalf).is_err(), "tilingDisallowed: not tiled");
    assert!(!x.s.windows[&x.locked].tiled, "it floats");
    assert!(!tile_key(&mut x.s, x.locked, sankasi_pane::Arrow::Left));
    // the plain window does both
    assert!(snap_to_tile(&mut x.s, x.plain, TileZone::LeftHalf).is_ok(), "a plain window tiles");
    assert!(x.s.windows[&x.plain].tiled);
}

/// A stationary window keeps its place while the new workspace slides in over the outgoing picture; a plain one slides with it.
#[test]
fn bl1639_a_stationary_window_does_not_move_during_a_workspace_transition() {
    let mut x = session();
    // the two windows live on workspace 1 (the one being switched to); workspace 0 is the outgoing picture
    for id in [x.stationary, x.plain] {
        set_window_workspace(&mut x.s, id, Some(1));
    }
    let area = |s: &CompositorState, id: WindowId| {
        let f = crate::windows::motion::frame_of(&s.windows[&id]);
        (f.x.max(0) as usize, f.y.max(0) as usize, f.width as usize, f.height as usize)
    };
    let region = |frame: &[u8], (x, y, w, h): (usize, usize, usize, usize)| -> Vec<u8> {
        (y..y + h).flat_map(|row| frame[(row * 1920 + x) * 4..(row * 1920 + x + w) * 4].to_vec()).collect()
    };
    switch_workspace(&mut x.s, 1);
    assert!(x.s.workspace_transit.is_some() && x.s.workspace_from.is_some(), "the switch is sliding");
    // settled frame: where the windows stand
    let t0 = x.s.workspace_transit.as_ref().unwrap().clone();
    {
        let t = x.s.workspace_transit.as_mut().unwrap();
        t.motion_clock = std::time::Instant::now() + std::time::Duration::from_secs(600);
        t.deadline = std::time::Instant::now() + std::time::Duration::from_secs(900);
    }
    let mid_before = {
        crate::windows::motion::step_workspace_motion_by(&mut x.s, 0.3);
        assert!(crate::windows::motion::workspace_slide(&x.s).is_some(), "mid-slide");
        crate::shell::capture_screenshot(&x.s).unwrap()
    };
    // the unslid frame: the same workspace once the slide is over
    crate::windows::motion::step_workspace_motion_by(&mut x.s, 5.0);
    x.s.workspace_transit.as_mut().unwrap().motion_clock = std::time::Instant::now();
    settle_workspace_transit(&mut x.s);
    x.s.workspace_from = None;
    let settled = crate::shell::capture_screenshot(&x.s).unwrap();
    let _ = t0;
    let (sa, pa) = (area(&x.s, x.stationary), area(&x.s, x.plain));
    // the interior of each window's frame (inset 8 px, clear of the border and shadow)
    let inner = |a: (usize, usize, usize, usize)| (a.0 + 8, a.1 + 40, a.2 - 16, a.3 - 48);
    assert_eq!(region(&mid_before, inner(sa)), region(&settled, inner(sa)), "the stationary window is exactly where it will stand: it did not slide");
    assert_ne!(region(&mid_before, inner(pa)), region(&settled, inner(pa)), "a plain window is still sliding (the control)");
}

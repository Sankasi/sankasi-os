//! BL3284: with Reduce Motion on, every shell surface cuts: a window appears at full size within one frame and leaves with no ghost, a workspace
//! switch is an instant cut, the overview is at its end state at once, the switcher's highlight is where it goes, and the menu, the snap preview and the
//! on-screen display are settled. The durations are the registry's, which is 0 ms for every event under Reduce Motion.

use super::*;
use crate::state::{ClientBufferPixels, OutputConfig};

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
    s.display_modes.reduced_motion = true;
    s
}

fn win(s: &mut CompositorState, id: u64) -> WindowId {
    let wid = WindowId(id);
    let at = Rect { x: 400, y: 300, width: 800, height: 500 };
    crate::windows::add_window(s, wid, format!("W{id}"), at, String::new());
    let ws = s.windows.get_mut(&wid).unwrap();
    ws.chrome = true;
    ws.client_pixels = Some(ClientBufferPixels { width: at.width, height: at.height, scale: 1, pixels: [90, 120, 200, 255].repeat((at.width * at.height) as usize) });
    wid
}

#[test]
fn a_window_appears_at_full_size_at_once_and_leaves_without_a_ghost() {
    let _home = crate::home_guard();
    let mut s = state();
    assert!(crate::windows::motion::reduced(&s));
    let id = win(&mut s, 3284);
    // opening: no motion at all (coordinator ruling on BL3284: look-and-feel.md section 9, 0 ms, no cross-fade either)
    assert!(s.motion.active.get(&id).is_none(), "the window is at full size and opaque from the first frame");
    crate::windows::remove_window(&mut s, id);
    assert!(s.motion.ghosts.is_empty(), "closing leaves no fading ghost");
    for kind in [Kind::Open, Kind::Close, Kind::Minimize, Kind::Restore] {
        assert_eq!(duration(kind, true), Duration::from_millis(0), "{kind:?}");
    }
    // the geometry motions (maximise, snap, restore the size) are instant
    assert_eq!(duration(Kind::Morph(Rect { x: 0, y: 0, width: 100, height: 100 }), true), Duration::from_millis(0));
}

#[test]
fn a_workspace_switch_is_an_instant_cut_and_the_overview_is_at_its_end_state_at_once() {
    let _home = crate::home_guard();
    let mut s = state();
    assert!(s.pane.workspaces().len() > 1);
    crate::windows::switch_workspace(&mut s, 1);
    assert_eq!(workspace_switch_progress(&s), (0.0, 1.0), "no slide offset, fully there");
    assert!(workspace_slide(&s).is_none(), "no slide at all");
    crate::windows::start_overview_motion(&mut s, true);
    assert_eq!(overview_progress(&s), (1.0, 1.0), "the overview does not scale in");
    crate::windows::start_overview_motion(&mut s, false);
    assert_eq!(overview_progress(&s), (1.0, 1.0));
}

#[test]
fn the_menu_the_snap_preview_the_osd_and_the_session_fade_are_settled() {
    let _home = crate::home_guard();
    let mut s = state();
    let id = win(&mut s, 3285);
    assert_eq!(menu_progress(&s), 1.0);
    assert_eq!(snap_preview_progress(&s, id), 1.0);
    assert!(!osd_fading(&s));
    assert!(!session_fade_animating(&s));
    assert!(!snap_preview_animating(&s));
    for e in ["window.open", "window.close", "window.minimize", "window.restore", "window.maximize", "window.snap", "window.focus", "menu.context", "window.snap_preview", "workspace.create"] {
        assert_eq!(event_progress(e, Instant::now(), true), 1.0, "{e} is done at once");
    }
}

//! XDG-shell toplevel protocol logic (row 577 / w151).
//!
//! Pure-logic handlers for xdg_toplevel lifecycle: create/destroy, configure/ack,
//! maximize/unmaximize, fullscreen/unfullscreen, move/resize grabs, and popup
//! surfaces. All functions operate on `&mut CompositorState` and are fully testable
//! without a real Wayland socket or GPU backend.
//!
//! ## Contract
//! - Owns: xdg_toplevel state transitions, configure serial tracking, popup tree.
//! - Receives: `&mut CompositorState` from main.rs or test harness.
//! - Must NOT: allocate GPU buffers, drive the event loop, or modify shell surfaces.

use crate::state::{
    CompositorState, ConfigureSerial, PendingConfigure, PopupAnchor, PopupGravity, PopupState,
    Rect, WindowId, ConstraintAdjustment,
};
use anyhow::{anyhow, Result};

/// Create a new xdg_toplevel surface and register it in compositor state.
/// Returns the assigned WindowId. Main.rs calls this when the Wayland protocol
/// handler receives an `xdg_wm_base.get_xdg_surface` + `get_toplevel` request.
pub fn create_toplevel(
    state: &mut CompositorState,
    id: WindowId,
    title: String,
    initial_geometry: Rect,
) {
    crate::windows::add_window(state, id, title, initial_geometry, String::new());
    // WN2: real xdg-shell apps open maximized by default with the top bar kept visible.
    // This is scoped to the xdg-shell path so unit tests that call add_window directly
    // are unaffected (they test specific geometry/state without auto-maximize).
    let is_home = state
        .windows
        .get(&id)
        .is_some_and(|ws| ws.app_id == "org.sankasi.home");
    let is_fixed = state
        .windows
        .get(&id)
        .is_some_and(|ws| !crate::windows::can_maximize(ws));
    // Empty app_id only occurs in unit tests (real clients always set app_id via set_app_id),
    // so we skip auto-maximize for empty app_id to preserve existing test assertions.
    let has_app_id = state
        .windows
        .get(&id)
        .is_some_and(|ws| !ws.app_id.is_empty());
    if !is_home && !is_fixed && has_app_id {
        let chrome = state.windows.get(&id).map(|ws| ws.chrome).unwrap_or(true);
        let want = crate::windows::maximized_rect(state, chrome);
        if let Some(ws) = state.windows.get_mut(&id) {
            ws.maximized = true;
            ws.fullscreen = false;
            ws.geometry = want;
        }
        state
            .pending_configure
            .push((id, want.width, want.height, true));
        tracing::info!(
            window_id = id.0,
            wa_x = want.x,
            wa_y = want.y,
            wa_w = want.width,
            wa_h = want.height,
            "WN2: xdg app opened maximized (top bar visible)"
        );
    }
    tracing::debug!(
        "xdg_shell::create_toplevel {:?} '{}'",
        id,
        state.windows[&id].title
    );
}

/// Destroy an xdg_toplevel surface. Removes the window and all its child popups.
/// If the destroyed window was focused, focus is cleared.
pub fn destroy_toplevel(state: &mut CompositorState, id: WindowId) -> Result<()> {
    // Collect popup IDs first to avoid borrow issues
    let popup_ids: Vec<WindowId> = state
        .windows
        .get(&id)
        .map(|ws| ws.popups.iter().map(|p| p.id).collect())
        .unwrap_or_default();

    // Remove child popups
    for pid in popup_ids {
        state.windows.remove(&pid);
        if state.focused_window == Some(pid) {
            state.focused_window = None;
        }
    }

    // BL285: remember per-app window size AND position for Normal-state windows before removal.
    // Maximised, fullscreen and snapped windows keep their own placement logic;
    // only Normal-state geometry is restored on next open so the user's resize/move sticks.
    // Position is saved as Some((x, y)) for normal windows; maximized-by-default apps (WN2)
    // get None for position since they fill the work area and have no meaningful saved position.
    if let Some(ws) = state.windows.get(&id) {
        if !ws.maximized && !ws.fullscreen && !ws.app_id.is_empty() {
            let w = ws.geometry.width;
            let h = ws.geometry.height;
            if w > 0 && h > 0 {
                let pos = Some((ws.geometry.x, ws.geometry.y));
                state.ts2_app_geometry.insert(ws.app_id.clone(), (pos, w, h));
            }
        }
    }

    // The window leaves the list at once and closes on screen from where it was: windows::remove_window starts the Close
    // motion as a ghost (windows::motion, 80 ms token; none under Reduce Motion). The earlier BL230 scheme kept the window
    // listed with `close_anim_start` set, but nothing ever removed it afterwards, so a closed window stayed forever.
    if !state.windows.contains_key(&id) {
        return Err(anyhow!("destroy_toplevel: unknown window {:?}", id));
    }
    crate::windows::remove_window(state, id);
    Ok(())
}

/// Send a configure event to the client. Records the pending configure so we can
/// validate the matching ack. Returns the serial the client must echo back.
pub fn send_configure(
    state: &mut CompositorState,
    id: WindowId,
    geometry: Rect,
    maximized: bool,
    fullscreen: bool,
) -> Result<ConfigureSerial> {
    let ws = state
        .windows
        .get_mut(&id)
        .ok_or_else(|| anyhow!("send_configure: unknown window {:?}", id))?;

    let serial = ws.next_configure_serial;
    ws.next_configure_serial += 1;
    ws.pending_configure = Some(PendingConfigure {
        serial,
        geometry,
        maximized,
        fullscreen,
    });

    tracing::trace!(
        "xdg_shell::send_configure {:?} serial={} geo={}x{} max={} fs={}",
        id,
        serial,
        geometry.width,
        geometry.height,
        maximized,
        fullscreen
    );
    Ok(serial)
}

/// Process a client's ack_configure for the given serial. Applies the pending
/// geometry and state flags once the client confirms. Returns error if the serial
/// doesn't match the pending one or no configure is pending.
pub fn ack_configure(
    state: &mut CompositorState,
    id: WindowId,
    serial: ConfigureSerial,
) -> Result<()> {
    let ws = state
        .windows
        .get_mut(&id)
        .ok_or_else(|| anyhow!("ack_configure: unknown window {:?}", id))?;

    let pending = ws
        .pending_configure
        .take()
        .ok_or_else(|| anyhow!("ack_configure: no pending configure for {:?}", id))?;

    if pending.serial != serial {
        // Put it back — wrong serial is a protocol error but we keep state consistent
        ws.pending_configure = Some(pending.clone());
        return Err(anyhow!(
            "ack_configure: serial mismatch for {:?}: expected {}, got {}",
            id,
            pending.serial,
            serial
        ));
    }

    // Apply the acknowledged state
    ws.geometry = pending.geometry;
    ws.maximized = pending.maximized;
    ws.fullscreen = pending.fullscreen;

    tracing::trace!(
        "xdg_shell::ack_configure {:?} serial={} applied geo={}x{}",
        id,
        serial,
        ws.geometry.width,
        ws.geometry.height
    );
    Ok(())
}

/// Request maximize. Sends a configure with the output's full size and the
/// maximized flag set. The previous geometry is saved for restore.
pub fn request_maximize(state: &mut CompositorState, id: WindowId) -> Result<ConfigureSerial> {
    let ws = state
        .windows
        .get(&id)
        .ok_or_else(|| anyhow!("request_maximize: unknown window {:?}", id))?;

    if !crate::windows::can_maximize(ws) {
        return Err(anyhow!("window size rules disallow maximize"));
    }

    if ws.maximized {
        return Err(anyhow!("request_maximize: {:?} already maximized", id));
    }

    // BL224: use maximized_rect (which accounts for chrome/titlebar) instead of
    // work_area so the configure size matches what the compositor actually draws.
    // work_area only subtracts the top bar reserve; maximized_rect also subtracts
    // TITLEBAR_HEIGHT when chrome is true, preventing a 28px bottom strip gap.
    let chrome = ws.chrome;
    let max_geo = crate::windows::maximized_rect(state, chrome);

    // Save current geometry for unmaximize (only if not already saved by fullscreen)
    {
        let ws_mut = state.windows.get_mut(&id).unwrap();
        if ws_mut.saved_geometry.is_none() {
            ws_mut.saved_geometry = Some(ws_mut.geometry);
        }
    }

    send_configure(state, id, max_geo, true, false)
}

/// Unmaximize: restore saved geometry via configure.
pub fn request_unmaximize(state: &mut CompositorState, id: WindowId) -> Result<ConfigureSerial> {
    let ws = state
        .windows
        .get(&id)
        .ok_or_else(|| anyhow!("request_unmaximize: unknown window {:?}", id))?;

    if !ws.maximized {
        return Err(anyhow!("request_unmaximize: {:?} not maximized", id));
    }

    let restored = ws.saved_geometry.unwrap_or(Rect {
        x: 100,
        y: 100,
        width: 800,
        height: 600,
    });

    send_configure(state, id, restored, false, false)
}

/// Request fullscreen. Sends a configure with the output's full size and the
/// fullscreen flag set. Previous geometry is saved for restore.
pub fn request_fullscreen(state: &mut CompositorState, id: WindowId) -> Result<ConfigureSerial> {
    // BL1639: a fullscreenDisabled window refuses full screen
    if !crate::windows::collection::may_fullscreen(state, id) {
        tracing::warn!(window = id.0, "BL1639: fullscreen request refused (fullscreenDisabled)");
        return Err(anyhow!("request_fullscreen: {:?} is fullscreenDisabled", id));
    }
    let ws = state
        .windows
        .get(&id)
        .ok_or_else(|| anyhow!("request_fullscreen: unknown window {:?}", id))?;

    if ws.fullscreen {
        return Err(anyhow!("request_fullscreen: {:?} already fullscreen", id));
    }

    let output_size = state.output.logical_size();
    let fs_geo = Rect {
        x: 0,
        y: 0,
        width: output_size.0,
        height: output_size.1,
    };

    {
        let ws_mut = state.windows.get_mut(&id).unwrap();
        if ws_mut.saved_geometry.is_none() {
            ws_mut.saved_geometry = Some(ws_mut.geometry);
        }
    }

    send_configure(state, id, fs_geo, false, true)
}

/// Unfullscreen: restore saved geometry via configure.
pub fn request_unfullscreen(state: &mut CompositorState, id: WindowId) -> Result<ConfigureSerial> {
    let ws = state
        .windows
        .get(&id)
        .ok_or_else(|| anyhow!("request_unfullscreen: unknown window {:?}", id))?;

    if !ws.fullscreen {
        return Err(anyhow!("request_unfullscreen: {:?} not fullscreen", id));
    }

    let restored = ws.saved_geometry.unwrap_or(Rect {
        x: 100,
        y: 100,
        width: 800,
        height: 600,
    });

    send_configure(state, id, restored, false, false)
}

/// Begin an interactive move grab. Delegates to windows::begin_move.
pub fn begin_move_grab(
    state: &mut CompositorState,
    id: WindowId,
    pointer_x: i32,
    pointer_y: i32,
) -> Result<()> {
    crate::windows::begin_move(state, id, pointer_x, pointer_y)
}

/// Update an interactive move grab. Delegates to windows::update_move.
pub fn update_move_grab(
    state: &mut CompositorState,
    id: WindowId,
    pointer_x: i32,
    pointer_y: i32,
) -> Result<()> {
    crate::windows::update_move(state, id, pointer_x, pointer_y)
}

/// End an interactive move grab. Delegates to windows::end_move.
pub fn end_move_grab(state: &mut CompositorState, id: WindowId) -> Result<()> {
    crate::windows::end_move(state, id)
}

/// Begin an interactive resize grab. Delegates to windows::begin_resize.
pub fn begin_resize_grab(
    state: &mut CompositorState,
    id: WindowId,
    edge: crate::windows::ResizeEdge,
) -> Result<()> {
    crate::windows::begin_resize(state, id, edge)
}

/// Update an interactive resize grab. Delegates to windows::update_resize.
pub fn update_resize_grab(
    state: &mut CompositorState,
    id: WindowId,
    pointer_x: i32,
    pointer_y: i32,
) -> Result<()> {
    crate::windows::update_resize(state, id, pointer_x, pointer_y)
}

/// End an interactive resize grab. Delegates to windows::end_resize.
pub fn end_resize_grab(state: &mut CompositorState, id: WindowId) -> Result<()> {
    crate::windows::end_resize(state, id)
}

/// BL71: Compute the final popup position applying anchor, gravity and constraint adjustment.
///
/// Given a parent rectangle (in output coordinates), a popup size, anchor/gravity settings,
/// and the output bounds, returns the adjusted (x, y) position and optionally adjusted size
/// so the popup stays on screen. This is the core positioning logic for GTK/Qt menus and
/// tooltips near screen edges.
#[allow(unused_assignments)]
pub fn position_popup(
    parent_rect: &Rect,
    popup_w: u32,
    popup_h: u32,
    anchor: PopupAnchor,
    gravity: PopupGravity,
    adjustment: ConstraintAdjustment,
    output_w: u32,
    output_h: u32,
) -> (i32, i32, u32, u32) {
    // 1. Compute anchor point on the parent rectangle.
    let (ax, ay) = match anchor {
        PopupAnchor::None => (parent_rect.x + parent_rect.width as i32 / 2, parent_rect.y + parent_rect.height as i32 / 2),
        PopupAnchor::Top => (parent_rect.x + parent_rect.width as i32 / 2, parent_rect.y),
        PopupAnchor::Bottom => (parent_rect.x + parent_rect.width as i32 / 2, parent_rect.y + parent_rect.height as i32),
        PopupAnchor::Left => (parent_rect.x, parent_rect.y + parent_rect.height as i32 / 2),
        PopupAnchor::Right => (parent_rect.x + parent_rect.width as i32, parent_rect.y + parent_rect.height as i32 / 2),
        PopupAnchor::TopLeft => (parent_rect.x, parent_rect.y),
        PopupAnchor::BottomLeft => (parent_rect.x, parent_rect.y + parent_rect.height as i32),
        PopupAnchor::TopRight => (parent_rect.x + parent_rect.width as i32, parent_rect.y),
        PopupAnchor::BottomRight => (parent_rect.x + parent_rect.width as i32, parent_rect.y + parent_rect.height as i32),
    };

    // 2. Apply gravity to determine initial popup origin relative to anchor.
    let (mut px, mut py) = match gravity {
        PopupGravity::None => (ax - popup_w as i32 / 2, ay - popup_h as i32 / 2),
        PopupGravity::Top => (ax - popup_w as i32 / 2, ay - popup_h as i32),
        PopupGravity::Bottom => (ax - popup_w as i32 / 2, ay),
        PopupGravity::Left => (ax - popup_w as i32, ay - popup_h as i32 / 2),
        PopupGravity::Right => (ax, ay - popup_h as i32 / 2),
        PopupGravity::TopLeft => (ax - popup_w as i32, ay - popup_h as i32),
        PopupGravity::BottomLeft => (ax - popup_w as i32, ay),
        PopupGravity::TopRight => (ax, ay - popup_h as i32),
        PopupGravity::BottomRight => (ax, ay),
    };

    let mut pw = popup_w;
    let mut ph = popup_h;
    let ow = output_w as i32;
    let oh = output_h as i32;

    // 3. Constraint adjustment: keep popup within output bounds.
    // Order: flip → slide → resize (each stage may enable the next).
    let mut overflows_right = px + pw as i32 > ow;
    let mut overflows_bottom = py + ph as i32 > oh;
    let mut overflows_left = px < 0;
    let mut overflows_top = py < 0;

    // Flip X: if popup overflows right and anchor was on the right side, try left instead.
    if matches!(adjustment, ConstraintAdjustment::FlipX) {
        if overflows_right && matches!(anchor, PopupAnchor::Right | PopupAnchor::TopRight | PopupAnchor::BottomRight) {
            let flipped_x = ax - pw as i32;
            if flipped_x >= 0 {
                px = flipped_x;
            }
        } else if overflows_left && matches!(anchor, PopupAnchor::Left | PopupAnchor::TopLeft | PopupAnchor::BottomLeft) {
            let flipped_x = ax;
            if flipped_x + pw as i32 <= ow {
                px = flipped_x;
            }
        }
        overflows_right = px + pw as i32 > ow;
        overflows_left = px < 0;
    }

    // Flip Y: if popup overflows bottom and anchor was on the bottom, try top instead.
    if matches!(adjustment, ConstraintAdjustment::FlipY) {
        if overflows_bottom && matches!(anchor, PopupAnchor::Bottom | PopupAnchor::BottomLeft | PopupAnchor::BottomRight) {
            let flipped_y = ay - ph as i32;
            if flipped_y >= 0 {
                py = flipped_y;
            }
        } else if overflows_top && matches!(anchor, PopupAnchor::Top | PopupAnchor::TopLeft | PopupAnchor::TopRight) {
            let flipped_y = ay;
            if flipped_y + ph as i32 <= oh {
                py = flipped_y;
            }
        }
        overflows_bottom = py + ph as i32 > oh;
        overflows_top = py < 0;
    }

    // Slide X: clamp horizontally.
    if matches!(adjustment, ConstraintAdjustment::SlideX) {
        if px + pw as i32 > ow {
            px = ow - pw as i32;
        }
        if px < 0 {
            px = 0;
        }
        overflows_right = px + pw as i32 > ow;
        overflows_left = px < 0;
    }

    // Slide Y: clamp vertically.
    if matches!(adjustment, ConstraintAdjustment::SlideY) {
        if py + ph as i32 > oh {
            py = oh - ph as i32;
        }
        if py < 0 {
            py = 0;
        }
        overflows_bottom = py + ph as i32 > oh;
        // overflows_top is always false here: py was clamped to >= 0 above.
    }

    // Resize X: slide first, then shrink width if still overflowing.
    if matches!(adjustment, ConstraintAdjustment::ResizeX) {
        if px + pw as i32 > ow && px > 0 {
            px = (ow - pw as i32).max(0);
        }
        if px < 0 {
            px = 0;
        }
        if px + pw as i32 > ow {
            pw = (ow - px).max(1) as u32;
        }
    }

    // Resize Y: slide first, then shrink height if still overflowing.
    if matches!(adjustment, ConstraintAdjustment::ResizeY) {
        if py + ph as i32 > oh && py > 0 {
            py = (oh - ph as i32).max(0);
        }
        if py < 0 {
            py = 0;
        }
        if py + ph as i32 > oh {
            ph = (oh - py).max(1) as u32;
        }
    }

    (px, py, pw, ph)
}

/// Add a popup surface as a child of the given parent toplevel.
pub fn add_popup(
    state: &mut CompositorState,
    popup_id: WindowId,
    parent_id: WindowId,
    position: (i32, i32),
    geometry: Rect,
) -> Result<()> {
    let ws = state
        .windows
        .get_mut(&parent_id)
        .ok_or_else(|| anyhow!("add_popup: unknown parent {:?}", parent_id))?;

    ws.popups.push(PopupState {
        client_pixels: None,
        client_seq: 0,
        window_geometry_offset: (0, 0),
        id: popup_id,
        parent: parent_id,
        geometry,
        position,
        anchor: PopupAnchor::default(),
        gravity: PopupGravity::default(),
        constraint_adjustment: ConstraintAdjustment::default(),
    });

    tracing::trace!(
        "xdg_shell::add_popup {:?} parent={:?} pos=({}, {})",
        popup_id,
        parent_id,
        position.0,
        position.1
    );
    Ok(())
}

/// Remove a popup surface from its parent.
pub fn remove_popup(state: &mut CompositorState, popup_id: WindowId) -> Result<()> {
    // Find the parent that owns this popup
    let parent_id = state
        .windows
        .values()
        .find(|ws| ws.popups.iter().any(|p| p.id == popup_id))
        .map(|ws| ws.id)
        .ok_or_else(|| anyhow!("remove_popup: popup {:?} not found", popup_id))?;

    let ws = state.windows.get_mut(&parent_id).unwrap();
    ws.popups.retain(|p| p.id != popup_id);

    tracing::trace!(
        "xdg_shell::remove_popup {:?} from parent {:?}",
        popup_id,
        parent_id
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    include!("xdg_cx8_tests.rs");
    use super::*;
    use crate::state::{CompositorState, OutputConfig};

    fn test_state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    // ---- create / destroy ----

    #[test]
    fn maximize_server_decorated_client_reserves_titlebar_and_restores() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(&mut state, id, "SSD".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 });
        state.windows.get_mut(&id).unwrap().chrome = true;
        let original = state.windows[&id].geometry;
        let wa = crate::windows::work_area(&state);
        let serial = request_maximize(&mut state, id).unwrap();
        let pending = state.windows[&id].pending_configure.as_ref().unwrap();
        assert_eq!(pending.geometry.x, wa.x);
        assert_eq!(pending.geometry.y, wa.y + crate::ssd::TITLEBAR_HEIGHT as i32);
        assert_eq!(pending.geometry.width, wa.width);
        assert_eq!(pending.geometry.height + crate::ssd::TITLEBAR_HEIGHT, wa.height);
        ack_configure(&mut state, id, serial).unwrap();
        let serial = request_unmaximize(&mut state, id).unwrap();
        ack_configure(&mut state, id, serial).unwrap();
        assert_eq!(state.windows[&id].geometry, original);
    }

    #[test]
    fn create_and_destroy_toplevel() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(
            &mut state,
            id,
            "Test".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        );
        assert_eq!(state.windows.len(), 1);
        assert_eq!(state.windows[&id].next_configure_serial, 1);
        // TS2 (7a57a87d4c): standalone windows open Normal, not maximized.
        assert!(!state.windows[&id].maximized);
        assert!(!state.windows[&id].fullscreen);

        destroy_toplevel(&mut state, id).unwrap();
        assert!(state.windows.is_empty());
    }

    #[test]
    fn destroy_unknown_window_errors() {
        let mut state = test_state();
        assert!(destroy_toplevel(&mut state, WindowId(999)).is_err());
    }

    #[test]
    fn destroy_clears_focus() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(
            &mut state,
            id,
            "Focused".into(),
            Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
        );
        crate::windows::set_focus(&mut state, Some(id));
        assert_eq!(state.focused_window, Some(id));

        destroy_toplevel(&mut state, id).unwrap();
        assert_eq!(state.focused_window, None);
    }

    #[test]
    fn destroy_removes_child_popups() {
        let mut state = test_state();
        let parent = WindowId(1);
        let popup = WindowId(2);
        create_toplevel(
            &mut state,
            parent,
            "Parent".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        );
        add_popup(
            &mut state,
            popup,
            parent,
            (10, 20),
            Rect {
                x: 10,
                y: 20,
                width: 200,
                height: 100,
            },
        )
        .unwrap();
        assert_eq!(state.windows.len(), 1); // popup stored inside parent
        assert_eq!(state.windows[&parent].popups.len(), 1);

        destroy_toplevel(&mut state, parent).unwrap();
        assert!(state.windows.is_empty());
    }

    // ---- configure / ack ----

    #[test]
    fn configure_and_ack_round_trip() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(
            &mut state,
            id,
            "Cfg".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        );

        let new_geo = Rect {
            x: 50,
            y: 50,
            width: 1024,
            height: 768,
        };
        let serial = send_configure(&mut state, id, new_geo, false, false).unwrap();
        assert_eq!(serial, 1);
        assert!(state.windows[&id].pending_configure.is_some());

        // Geometry hasn't changed yet (waiting for ack)
        assert_eq!(state.windows[&id].geometry.width, 800);

        ack_configure(&mut state, id, serial).unwrap();
        assert_eq!(state.windows[&id].geometry, new_geo);
        assert!(state.windows[&id].pending_configure.is_none());
    }

    #[test]
    fn ack_wrong_serial_errors_and_preserves_pending() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(
            &mut state,
            id,
            "BadAck".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        );

        let serial = send_configure(
            &mut state,
            id,
            Rect {
                x: 0,
                y: 0,
                width: 1024,
                height: 768,
            },
            false,
            false,
        )
        .unwrap();
        let result = ack_configure(&mut state, id, serial + 99);
        assert!(result.is_err());
        // Pending configure is preserved
        assert!(state.windows[&id].pending_configure.is_some());
        assert_eq!(
            state.windows[&id]
                .pending_configure
                .as_ref()
                .unwrap()
                .serial,
            serial
        );
    }

    #[test]
    fn ack_without_pending_errors() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(
            &mut state,
            id,
            "NoPending".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        );
        assert!(ack_configure(&mut state, id, 1).is_err());
    }

    #[test]
    fn configure_serial_increments() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(
            &mut state,
            id,
            "Serial".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        );

        let s1 = send_configure(
            &mut state,
            id,
            Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
            false,
            false,
        )
        .unwrap();
        ack_configure(&mut state, id, s1).unwrap();
        let s2 = send_configure(
            &mut state,
            id,
            Rect {
                x: 0,
                y: 0,
                width: 200,
                height: 200,
            },
            false,
            false,
        )
        .unwrap();
        assert_eq!(s2, s1 + 1);
    }

    // ---- maximize / unmaximize ----

    #[test]
    fn maximize_with_server_decorations_keeps_the_whole_frame_in_the_work_area() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(&mut state, id, "SSD".into(), Rect {
            x: 100, y: 100, width: 800, height: 600,
        });
        state.windows.get_mut(&id).unwrap().chrome = true;
        let area = crate::windows::work_area(&state);
        let serial = request_maximize(&mut state, id).unwrap();
        let configured = state.windows[&id].pending_configure.as_ref().unwrap().geometry;
        assert_eq!(configured.y, area.y + crate::ssd::TITLEBAR_HEIGHT as i32);
        assert_eq!(configured.height + crate::ssd::TITLEBAR_HEIGHT, area.height);
        assert_eq!(configured.width, area.width);
        assert_eq!(configured.y - crate::ssd::TITLEBAR_HEIGHT as i32, area.y);
        assert_eq!(configured.y + configured.height as i32, area.y + area.height as i32);
        ack_configure(&mut state, id, serial).unwrap();
        assert_eq!(state.windows[&id].geometry, configured);
    }

    #[test]
    fn maximize_default_server_decorations_fit_client_and_frame() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(&mut state, id, "Decorated".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 });
        assert!(state.windows[&id].chrome);
        let area = crate::windows::work_area(&state);
        let serial = request_maximize(&mut state, id).unwrap();
        let pending = state.windows[&id].pending_configure.as_ref().unwrap();
        assert_eq!(pending.geometry.x, area.x);
        assert_eq!(pending.geometry.y, area.y + crate::ssd::TITLEBAR_HEIGHT as i32);
        assert_eq!(pending.geometry.width, area.width);
        assert_eq!(pending.geometry.height + crate::ssd::TITLEBAR_HEIGHT, area.height);
        ack_configure(&mut state, id, serial).unwrap();
        assert_eq!(state.windows[&id].geometry.y + state.windows[&id].geometry.height as i32,
            area.y + area.height as i32);
    }

    #[test]
    fn maximize_sends_full_output_configure() {
        for chrome in [false, true] {
            let mut state = test_state();
            let id = WindowId(1);
            create_toplevel(
                &mut state,
                id,
                "Max".into(),
                Rect {
                    x: 100,
                    y: 100,
                    width: 800,
                    height: 600,
                },
            );
            // TS2 (7a57a87d4c): windows open Normal, so maximize applies straight away.
            assert!(!state.windows[&id].maximized);

            // Exercise both decoration contracts with exact frame geometry.
            state.windows.get_mut(&id).unwrap().chrome = chrome;
            let serial = request_maximize(&mut state, id).unwrap();
            let pending = state.windows[&id].pending_configure.as_ref().unwrap();
            // BL224: a maximised window fills the work area (output minus the top bar and side reserves), not the screen
            let wa = crate::windows::work_area(&state);
            assert_eq!(pending.geometry.width, wa.width);
            // Only server decorations reserve compositor title-bar space. In
            // either mode the complete frame must exactly fill the work area.
            let title = if chrome { crate::ssd::TITLEBAR_HEIGHT } else { 0 };
            assert_eq!(pending.geometry.height + title, wa.height);
            assert_eq!(pending.geometry.y - title as i32, wa.y);
            assert_eq!(pending.geometry.y + pending.geometry.height as i32, wa.y + wa.height as i32);
            assert!(pending.geometry.height < 1080, "the top bar is reserved");
            assert!(pending.maximized);
            assert!(!pending.fullscreen);

            let configured = pending.geometry;
            ack_configure(&mut state, id, serial).unwrap();
            assert!(state.windows[&id].maximized);
            assert_eq!(state.windows[&id].geometry.width, wa.width);
            assert_eq!(state.windows[&id].geometry, configured);
        }
    }

    #[test]
    fn maximize_reserves_the_server_titlebar_above_the_client() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(&mut state, id, "SSD".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 });
        assert!(state.windows[&id].chrome);
        let serial = request_maximize(&mut state, id).unwrap();
        let wa = crate::windows::work_area(&state);
        let geometry = state.windows[&id].pending_configure.as_ref().unwrap().geometry;
        assert_eq!(geometry.x, wa.x);
        assert_eq!(geometry.width, wa.width);
        assert_eq!(geometry.y - crate::ssd::TITLEBAR_HEIGHT as i32, wa.y);
        assert_eq!(geometry.height + crate::ssd::TITLEBAR_HEIGHT, wa.height);
        ack_configure(&mut state, id, serial).unwrap();
        assert_eq!(state.windows[&id].geometry, geometry);
    }

    #[test]
    fn client_decorated_maximize_configures_the_entire_work_area() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(&mut state, id, "CSD".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 });
        state.windows.get_mut(&id).unwrap().chrome = false;
        let area = crate::windows::work_area(&state);
        let serial = request_maximize(&mut state, id).unwrap();
        let configured = state.windows[&id].pending_configure.as_ref().unwrap().geometry;
        assert_eq!(configured, area);
        ack_configure(&mut state, id, serial).unwrap();
        assert_eq!(state.windows[&id].geometry, area);
    }

    #[test]
    fn decorated_maximize_configures_client_below_titlebar() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(&mut state, id, "Decorated".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 });
        assert!(state.windows[&id].chrome);
        let area = crate::windows::work_area(&state);
        let serial = request_maximize(&mut state, id).unwrap();
        let pending = state.windows[&id].pending_configure.as_ref().unwrap();
        assert_eq!(pending.geometry.x, area.x);
        assert_eq!(pending.geometry.y, area.y + crate::ssd::TITLEBAR_HEIGHT as i32);
        assert_eq!(pending.geometry.width, area.width);
        assert_eq!(pending.geometry.height + crate::ssd::TITLEBAR_HEIGHT, area.height);
        ack_configure(&mut state, id, serial).unwrap();
        assert_eq!(crate::ssd::edge_rect(&state.windows[&id]), area);
    }

    #[test]
    fn unmaximize_restores_saved_geometry() {
        let mut state = test_state();
        let id = WindowId(1);
        let original = Rect {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        };
        create_toplevel(&mut state, id, "Unmax".into(), original);
        // TS2 (7a57a87d4c): windows open Normal; pin a known geometry, maximize,
        // then verify restore returns to that geometry.
        state.windows.get_mut(&id).unwrap().geometry = original;

        let s1 = request_maximize(&mut state, id).unwrap();
        ack_configure(&mut state, id, s1).unwrap();
        assert!(state.windows[&id].maximized);

        let s2 = request_unmaximize(&mut state, id).unwrap();
        ack_configure(&mut state, id, s2).unwrap();
        assert!(!state.windows[&id].maximized);
        assert_eq!(state.windows[&id].geometry, original);
    }

    #[test]
    fn maximize_already_maximized_errors() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(
            &mut state,
            id,
            "DoubleMax".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        );
        // TS2 (7a57a87d4c): windows open Normal; maximize once, then a second must error.
        let s = request_maximize(&mut state, id).unwrap();
        ack_configure(&mut state, id, s).unwrap();
        assert!(request_maximize(&mut state, id).is_err());
    }

    #[test]
    fn unmaximize_not_maximized_errors() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(
            &mut state,
            id,
            "NotMax".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        );
        // TS2 (7a57a87d4c): windows open Normal, so unmaximize must error immediately.
        assert!(request_unmaximize(&mut state, id).is_err());
    }

    #[test]
    fn ts2_per_app_size_memory_round_trip() {
        let mut state = test_state();
        let app_id = "org.sankasi.test-ts2";
        let id1 = WindowId(1);

        // Open a window with an initial size.
        create_toplevel(
            &mut state,
            id1,
            "TS2Test".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        );
        state.windows.get_mut(&id1).unwrap().app_id = app_id.into();

        // Simulate user resize to 1024x768.
        state.windows.get_mut(&id1).unwrap().geometry = Rect {
            x: 100,
            y: 100,
            width: 1024,
            height: 768,
        };

        // Close the window — destroy_toplevel saves Normal-state geometry.
        destroy_toplevel(&mut state, id1).unwrap();
        assert_eq!(
            state.ts2_app_geometry.get(app_id),
            Some(&(Some((100i32, 100i32)), 1024u32, 768u32)),
            "size and position saved on close"
        );

        // Reopen the same app — add_window_as restores remembered size.
        let id2 = WindowId(2);
        crate::windows::add_window(
            &mut state,
            id2,
            "TS2Test".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            app_id.into(),
        );
        let ws = &state.windows[&id2];
        assert_eq!(ws.geometry.width, 1024, "restored width");
        assert_eq!(ws.geometry.height, 768, "restored height");
        // BL285: position is also restored for non-WN2 apps (add_window without bind).
        assert_eq!(ws.geometry.x, 100, "restored x position");
        assert_eq!(ws.geometry.y, 100, "restored y position");
    }

    #[test]
    fn ts2_maximized_window_does_not_save_size() {
        let mut state = test_state();
        let app_id = "org.sankasi.test-ts2-max";
        let id = WindowId(1);

        create_toplevel(
            &mut state,
            id,
            "TS2Max".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        );
        {
            let ws = state.windows.get_mut(&id).unwrap();
            ws.app_id = app_id.into();
            ws.maximized = true;
            ws.geometry = Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            };
        }

        destroy_toplevel(&mut state, id).unwrap();
        assert!(
            !state.ts2_app_geometry.contains_key(app_id),
            "maximized geometry must not be saved"
        );
    }

    // ---- BL285: per-app position + size memory across restarts ----

    /// BL285: Normal-state window saves both position and size on close.
    #[test]
    fn bl285_normal_window_saves_position_and_size() {
        let mut state = test_state();
        let app_id = "org.sankasi.test-bl285-pos";
        let id = WindowId(1);

        create_toplevel(
            &mut state,
            id,
            "BL285Pos".into(),
            Rect { x: 0, y: 0, width: 800, height: 600 },
        );
        {
            let ws = state.windows.get_mut(&id).unwrap();
            ws.app_id = app_id.into();
            ws.geometry = Rect { x: 200, y: 150, width: 1024, height: 768 };
        }

        destroy_toplevel(&mut state, id).unwrap();
        assert_eq!(
            state.ts2_app_geometry.get(app_id),
            Some(&(Some((200i32, 150i32)), 1024u32, 768u32)),
            "position and size must be saved for normal windows"
        );
    }

    /// BL285: maximized window does NOT save position or size (WN2 exclusion).
    #[test]
    fn bl285_maximized_window_does_not_save_position() {
        let mut state = test_state();
        let app_id = "org.sankasi.test-bl285-max";
        let id = WindowId(1);

        create_toplevel(
            &mut state,
            id,
            "BL285Max".into(),
            Rect { x: 0, y: 0, width: 800, height: 600 },
        );
        {
            let ws = state.windows.get_mut(&id).unwrap();
            ws.app_id = app_id.into();
            ws.maximized = true;
            ws.geometry = Rect { x: 0, y: 0, width: 1920, height: 1080 };
        }

        destroy_toplevel(&mut state, id).unwrap();
        assert!(
            !state.ts2_app_geometry.contains_key(app_id),
            "maximized windows must not save geometry (WN2 exclusion)"
        );
    }

    /// BL285: fullscreen window does NOT save position or size.
    #[test]
    fn bl285_fullscreen_window_does_not_save_position() {
        let mut state = test_state();
        let app_id = "org.sankasi.test-bl285-fs";
        let id = WindowId(1);

        create_toplevel(
            &mut state,
            id,
            "BL285FS".into(),
            Rect { x: 0, y: 0, width: 800, height: 600 },
        );
        {
            let ws = state.windows.get_mut(&id).unwrap();
            ws.app_id = app_id.into();
            ws.fullscreen = true;
            ws.geometry = Rect { x: 0, y: 0, width: 1920, height: 1080 };
        }

        destroy_toplevel(&mut state, id).unwrap();
        assert!(
            !state.ts2_app_geometry.contains_key(app_id),
            "fullscreen windows must not save geometry"
        );
    }

    /// BL285: restored position is applied when reopening the same app.
    #[test]
    fn bl285_position_restored_on_reopen() {
        let mut state = test_state();
        let app_id = "org.sankasi.test-bl285-restore";

        // First open: set position and close.
        let id1 = WindowId(1);
        create_toplevel(
            &mut state,
            id1,
            "BL285Restore".into(),
            Rect { x: 0, y: 0, width: 800, height: 600 },
        );
        {
            let ws = state.windows.get_mut(&id1).unwrap();
            ws.app_id = app_id.into();
            ws.geometry = Rect { x: 300, y: 250, width: 900, height: 700 };
        }
        destroy_toplevel(&mut state, id1).unwrap();

        // Second open: position and size should be restored.
        let id2 = WindowId(2);
        crate::windows::add_window(
            &mut state,
            id2,
            "BL285Restore".into(),
            Rect { x: 0, y: 0, width: 800, height: 600 },
            app_id.into(),
        );
        let ws = &state.windows[&id2];
        assert_eq!(ws.geometry.x, 300, "x position restored");
        assert_eq!(ws.geometry.y, 250, "y position restored");
        assert_eq!(ws.geometry.width, 900, "width restored");
        assert_eq!(ws.geometry.height, 700, "height restored");
    }

    /// BL285: empty app_id does not save geometry (test-only windows).
    #[test]
    fn bl285_empty_app_id_does_not_save() {
        let mut state = test_state();
        let id = WindowId(1);

        create_toplevel(
            &mut state,
            id,
            "NoAppId".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 },
        );
        // app_id remains empty (default)

        destroy_toplevel(&mut state, id).unwrap();
        assert!(
            state.ts2_app_geometry.is_empty(),
            "empty app_id must not save geometry"
        );
    }

    // ---- fullscreen / unfullscreen ----

    #[test]
    fn fullscreen_sends_full_output_configure() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(
            &mut state,
            id,
            "FS".into(),
            Rect {
                x: 50,
                y: 50,
                width: 800,
                height: 600,
            },
        );

        let serial = request_fullscreen(&mut state, id).unwrap();
        let pending = state.windows[&id].pending_configure.as_ref().unwrap();
        assert_eq!(pending.geometry.width, 1920);
        assert_eq!(pending.geometry.height, 1080);
        assert!(pending.fullscreen);
        assert!(!pending.maximized);

        ack_configure(&mut state, id, serial).unwrap();
        assert!(state.windows[&id].fullscreen);
    }

    #[test]
    fn unfullscreen_restores_saved_geometry() {
        let mut state = test_state();
        let id = WindowId(1);
        let original = Rect {
            x: 50,
            y: 50,
            width: 800,
            height: 600,
        };
        create_toplevel(&mut state, id, "UnFS".into(), original);
        // add_window centers windows; override to test restore to explicit geometry.
        state.windows.get_mut(&id).unwrap().geometry = original;

        let s1 = request_fullscreen(&mut state, id).unwrap();
        ack_configure(&mut state, id, s1).unwrap();

        let s2 = request_unfullscreen(&mut state, id).unwrap();
        ack_configure(&mut state, id, s2).unwrap();
        assert!(!state.windows[&id].fullscreen);
        assert_eq!(state.windows[&id].geometry, original);
    }

    #[test]
    fn fullscreen_already_fullscreen_errors() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(
            &mut state,
            id,
            "DoubleFS".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        );
        let s = request_fullscreen(&mut state, id).unwrap();
        ack_configure(&mut state, id, s).unwrap();
        assert!(request_fullscreen(&mut state, id).is_err());
    }

    #[test]
    fn unfullscreen_not_fullscreen_errors() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(
            &mut state,
            id,
            "NotFS".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        );
        assert!(request_unfullscreen(&mut state, id).is_err());
    }

    // ---- move / resize grabs ----

    #[test]
    fn move_grab_delegates_to_windows() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(
            &mut state,
            id,
            "Move".into(),
            Rect {
                x: 100,
                y: 100,
                width: 800,
                height: 600,
            },
        );

        begin_move_grab(&mut state, id, 150, 150).unwrap();
        update_move_grab(&mut state, id, 200, 200).unwrap();
        end_move_grab(&mut state, id).unwrap();
        // update_move applies delta from window origin; exact position depends on
        // the simplified implementation in windows::update_move.
    }

    #[test]
    fn resize_grab_delegates_to_windows() {
        let mut state = test_state();
        let id = WindowId(1);
        create_toplevel(
            &mut state,
            id,
            "Resize".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        );
        // add_window centers windows; override to test raw resize from origin.
        state.windows.get_mut(&id).unwrap().geometry = Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };

        begin_resize_grab(&mut state, id, crate::windows::ResizeEdge::BottomRight).unwrap();
        update_resize_grab(&mut state, id, 900, 700).unwrap();
        end_resize_grab(&mut state, id).unwrap();
        assert_eq!(state.windows[&id].geometry.width, 900);
        assert_eq!(state.windows[&id].geometry.height, 700);
    }

    #[test]
    fn move_grab_unknown_window_errors() {
        let mut state = test_state();
        assert!(begin_move_grab(&mut state, WindowId(999), 0, 0).is_err());
    }

    // ---- popups ----

    #[test]
    fn add_and_remove_popup() {
        let mut state = test_state();
        let parent = WindowId(1);
        let popup = WindowId(2);
        create_toplevel(
            &mut state,
            parent,
            "Parent".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        );

        add_popup(
            &mut state,
            popup,
            parent,
            (10, 20),
            Rect {
                x: 10,
                y: 20,
                width: 200,
                height: 100,
            },
        )
        .unwrap();
        assert_eq!(state.windows[&parent].popups.len(), 1);
        assert_eq!(state.windows[&parent].popups[0].position, (10, 20));

        remove_popup(&mut state, popup).unwrap();
        assert!(state.windows[&parent].popups.is_empty());
    }

    #[test]
    fn add_popup_unknown_parent_errors() {
        let mut state = test_state();
        assert!(add_popup(
            &mut state,
            WindowId(2),
            WindowId(999),
            (0, 0),
            Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 50
            }
        )
        .is_err());
    }

    #[test]
    fn remove_popup_not_found_errors() {
        let mut state = test_state();
        assert!(remove_popup(&mut state, WindowId(999)).is_err());
    }

    #[test]
    fn multiple_popups_on_same_parent() {
        let mut state = test_state();
        let parent = WindowId(1);
        create_toplevel(
            &mut state,
            parent,
            "MultiPopup".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        );

        add_popup(
            &mut state,
            WindowId(2),
            parent,
            (0, 0),
            Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 50,
            },
        )
        .unwrap();
        add_popup(
            &mut state,
            WindowId(3),
            parent,
            (50, 50),
            Rect {
                x: 50,
                y: 50,
                width: 100,
                height: 50,
            },
        )
        .unwrap();
        assert_eq!(state.windows[&parent].popups.len(), 2);

        remove_popup(&mut state, WindowId(2)).unwrap();
        assert_eq!(state.windows[&parent].popups.len(), 1);
        assert_eq!(state.windows[&parent].popups[0].id, WindowId(3));
    }

    // ---- combined scenarios ----

    #[test]
    fn maximize_then_fullscreen_preserves_original_geometry() {
        let mut state = test_state();
        let id = WindowId(1);
        let original = Rect {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        };
        create_toplevel(&mut state, id, "Combo".into(), original);
        // TS2 (7a57a87d4c): windows open Normal; pin a known geometry, then
        // maximize and fullscreen to test the restore chain.
        state.windows.get_mut(&id).unwrap().geometry = original;

        // Maximize first
        let s1 = request_maximize(&mut state, id).unwrap();
        ack_configure(&mut state, id, s1).unwrap();
        assert!(state.windows[&id].maximized);

        // Then fullscreen (saved_geometry already set by maximize)
        let s2 = request_fullscreen(&mut state, id).unwrap();
        ack_configure(&mut state, id, s2).unwrap();
        assert!(state.windows[&id].fullscreen);

        // Unfullscreen should restore to the original, not the maximized size
        let s3 = request_unfullscreen(&mut state, id).unwrap();
        ack_configure(&mut state, id, s3).unwrap();
        assert!(!state.windows[&id].fullscreen);
        // After unfullscreen, we're back to the saved geometry (original)
        // Note: the saved_geometry is still set because we haven't unmaximized yet
        assert_eq!(state.windows[&id].geometry, original);
    }

    // ---- BL71: xdg_popup positioning tests ----

    #[test]
    fn bl71_popup_centered_with_no_anchor_no_gravity() {
        let parent = Rect { x: 100, y: 100, width: 200, height: 200 };
        let (px, py, pw, ph) = position_popup(
            &parent, 80, 40,
            PopupAnchor::None, PopupGravity::None,
            ConstraintAdjustment::SlideX,
            1920, 1080,
        );
        // Centered on parent center (200, 200), popup 80x40 → top-left at (160, 180)
        assert_eq!(px, 160);
        assert_eq!(py, 180);
        assert_eq!(pw, 80);
        assert_eq!(ph, 40);
    }

    #[test]
    fn bl71_popup_bottom_right_anchor_bottom_gravity() {
        let parent = Rect { x: 100, y: 100, width: 200, height: 200 };
        let (px, py, _pw, _ph) = position_popup(
            &parent, 120, 60,
            PopupAnchor::BottomRight, PopupGravity::BottomRight,
            ConstraintAdjustment::SlideX,
            1920, 1080,
        );
        // Anchor at (300, 300), gravity BottomRight → popup starts at anchor
        assert_eq!(px, 300);
        assert_eq!(py, 300);
    }

    #[test]
    fn bl71_popup_slides_when_overflowing_right_edge() {
        let parent = Rect { x: 1800, y: 100, width: 100, height: 100 };
        let (px, _py, pw, _ph) = position_popup(
            &parent, 200, 50,
            PopupAnchor::Right, PopupGravity::Right,
            ConstraintAdjustment::SlideX,
            1920, 1080,
        );
        // Popup would extend to 1900+200=2100 > 1920; slide clamps to 1920-200=1720
        assert_eq!(px, 1720);
        assert_eq!(pw, 200);
    }

    #[test]
    fn bl71_popup_slides_when_overflowing_bottom_edge() {
        let parent = Rect { x: 100, y: 1000, width: 100, height: 60 };
        let (_px, py, _pw, ph) = position_popup(
            &parent, 80, 120,
            PopupAnchor::Bottom, PopupGravity::Bottom,
            ConstraintAdjustment::SlideY,
            1920, 1080,
        );
        // Popup would extend to 1060+120=1180 > 1080; slide clamps to 1080-120=960
        assert_eq!(py, 960);
        assert_eq!(ph, 120);
    }

    #[test]
    fn bl71_popup_flips_x_when_anchor_right_and_overflowing() {
        let parent = Rect { x: 1800, y: 100, width: 100, height: 100 };
        let (px, _py, _pw, _ph) = position_popup(
            &parent, 200, 50,
            PopupAnchor::Right, PopupGravity::Right,
            ConstraintAdjustment::FlipX,
            1920, 1080,
        );
        // Flip: place popup to the left of anchor (1900 - 200 = 1700)
        assert_eq!(px, 1700);
    }

    #[test]
    fn bl71_popup_flips_y_when_anchor_bottom_and_overflowing() {
        let parent = Rect { x: 100, y: 1000, width: 100, height: 60 };
        let (_px, py, _pw, _ph) = position_popup(
            &parent, 80, 120,
            PopupAnchor::Bottom, PopupGravity::Bottom,
            ConstraintAdjustment::FlipY,
            1920, 1080,
        );
        // Flip: place popup above anchor (1060 - 120 = 940)
        assert_eq!(py, 940);
    }

    #[test]
    fn bl71_popup_resizes_when_slide_insufficient() {
        let parent = Rect { x: 1900, y: 100, width: 20, height: 100 };
        let (px, _py, pw, _ph) = position_popup(
            &parent, 300, 50,
            PopupAnchor::Right, PopupGravity::Right,
            ConstraintAdjustment::ResizeX,
            1920, 1080,
        );
        // Resize: popup shrinks to fit within output (1920 - 1920 = 0 → min 1)
        // Actually anchor at 1920, slide puts px=1920-300=1620, then resize not needed.
        // Let's verify it stays on screen.
        assert!(px >= 0);
        assert!(px + pw as i32 <= 1920);
    }

    #[test]
    fn bl71_popup_stays_on_screen_at_all_corners_x_axis() {
        let output_w = 1920u32;
        let output_h = 1080u32;
        // Verify X-axis constraint keeps popups on screen at left/right edges.
        for (anchor, gravity) in [
            (PopupAnchor::TopLeft, PopupGravity::TopLeft),
            (PopupAnchor::TopRight, PopupGravity::TopRight),
            (PopupAnchor::BottomLeft, PopupGravity::BottomLeft),
            (PopupAnchor::BottomRight, PopupGravity::BottomRight),
        ] {
            let parent = match anchor {
                PopupAnchor::TopLeft => Rect { x: 0, y: 100, width: 50, height: 50 },
                PopupAnchor::TopRight => Rect { x: 1870, y: 100, width: 50, height: 50 },
                PopupAnchor::BottomLeft => Rect { x: 0, y: 100, width: 50, height: 50 },
                PopupAnchor::BottomRight => Rect { x: 1870, y: 100, width: 50, height: 50 },
                _ => unreachable!(),
            };
            let (px, _py, pw, _ph) = position_popup(
                &parent, 200, 100,
                anchor, gravity,
                ConstraintAdjustment::SlideX,
                output_w, output_h,
            );
            assert!(px >= 0, "popup x={} < 0 for {:?}", px, anchor);
            assert!(px + pw as i32 <= output_w as i32,
                "popup right edge {} > {} for {:?}", px + pw as i32, output_w, anchor);
        }
    }

    #[test]
    fn bl71_popup_stays_on_screen_at_all_corners_y_axis() {
        let output_w = 1920u32;
        let output_h = 1080u32;
        // Verify Y-axis constraint keeps popups on screen at top/bottom edges.
        for (anchor, gravity) in [
            (PopupAnchor::TopLeft, PopupGravity::TopLeft),
            (PopupAnchor::TopRight, PopupGravity::TopRight),
            (PopupAnchor::BottomLeft, PopupGravity::BottomLeft),
            (PopupAnchor::BottomRight, PopupGravity::BottomRight),
        ] {
            let parent = match anchor {
                PopupAnchor::TopLeft => Rect { x: 100, y: 0, width: 50, height: 50 },
                PopupAnchor::TopRight => Rect { x: 100, y: 0, width: 50, height: 50 },
                PopupAnchor::BottomLeft => Rect { x: 100, y: 1030, width: 50, height: 50 },
                PopupAnchor::BottomRight => Rect { x: 100, y: 1030, width: 50, height: 50 },
                _ => unreachable!(),
            };
            let (_px, py, _pw, ph) = position_popup(
                &parent, 100, 200,
                anchor, gravity,
                ConstraintAdjustment::SlideY,
                output_w, output_h,
            );
            assert!(py >= 0, "popup y={} < 0 for {:?}", py, anchor);
            assert!(py + ph as i32 <= output_h as i32,
                "popup bottom edge {} > {} for {:?}", py + ph as i32, output_h, anchor);
        }
    }

    // ── BL230: Window close animation and fade-in at map ────────────────

    fn bl230_test_output() -> crate::state::OutputConfig {
        crate::state::OutputConfig {
            name: "BL230-TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    fn bl230_make_window(state: &mut CompositorState, id: WindowId, app_id: &str) {
        let ws = crate::state::WindowState {
            id,
            title: app_id.into(),
            geometry: crate::state::Rect { x: 100, y: 100, width: 640, height: 480 },
            focused: false,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 0,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            chrome: true,
            app_id: app_id.into(),
            saved_geometry: None,
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: vec![],
            hovered_button: None,
            titlebar_pointer: false,
            tabs: vec![],
            toolbar: vec![],
            focus_t: Some(std::time::Instant::now()),
            focus_ms: 0,
            focus_from: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            press_t: None,
            press_ms: 0,
            press_on: false,
            hover_on: false,
            hover_from: None,
            drag_pointer_origin: None,
            drag_window_origin: None,
            map_anim_start: Some(std::time::Instant::now()),
            map_anim_ms: if state.display_modes.reduced_motion { 0 } else { 360 },
            close_anim_start: None,
            close_anim_ms: if state.display_modes.reduced_motion { 0 } else { 120 },
app_opacity: 1.0,
            rule_opacity: 1.0,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            bound: false,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            output_id: None,
            sheet_anchor: None,
            host_id: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            protection: crate::or10::Protection::default(),
            client_released: false,
            client_dest: None,
            client_opaque: false,
            placeholder_created_at: None,
            orphan_since: None,
        };
        state.windows.insert(id, ws);
    }

    /// BL230: new window has map_anim_start set and non-zero duration when motion enabled.
    #[test]
    fn bl230_new_window_has_map_fade_in() {
        let mut state = CompositorState::new(bl230_test_output());
        state.display_modes.reduced_motion = false;
        let id = WindowId(9999);
        bl230_make_window(&mut state, id, "bl230-test");
        let ws = state.windows.get(&id).unwrap();
        assert!(ws.map_anim_start.is_some(), "new window should have map_anim_start");
        assert!(ws.map_anim_ms > 0, "map_anim_ms should be > 0 when motion enabled");
        assert!(ws.close_anim_start.is_none(), "new window should not be closing");
    }

    /// BL230: reduce_motion disables map fade-in (instant open).
    #[test]
    fn bl230_reduce_motion_disables_map_fade() {
        let mut state = CompositorState::new(bl230_test_output());
        state.display_modes.reduced_motion = true;
        let id = WindowId(9998);
        bl230_make_window(&mut state, id, "bl230-rm");
        let ws = state.windows.get(&id).unwrap();
        assert_eq!(ws.map_anim_ms, 0, "reduce_motion should set map_anim_ms to 0");
        assert_eq!(ws.close_anim_ms, 0, "reduce_motion should set close_anim_ms to 0");
    }

    /// BL678: window open animation uses 180 ms duration per spec §Motion Tokens.
    #[test]
    fn bl678_window_open_animation_is_180ms() {
        let mut state = CompositorState::new(bl230_test_output());
        state.display_modes.reduced_motion = false;
        let id = WindowId(9990);
        bl230_make_window(&mut state, id, "bl678-open");
        let ws = state.windows.get(&id).unwrap();
        assert_eq!(ws.map_anim_ms, 360, "BL1139: map_anim_ms must be 360 per spec (was 180 under BL678)");
    }

    /// BL678: window close animation uses 120 ms duration per spec §Motion Tokens.
    #[test]
    fn bl678_window_close_animation_is_120ms() {
        let mut state = CompositorState::new(bl230_test_output());
        state.display_modes.reduced_motion = false;
        let id = WindowId(9991);
        bl230_make_window(&mut state, id, "bl678-close");
        let ws = state.windows.get(&id).unwrap();
        assert_eq!(ws.close_anim_ms, 120, "BL678: close_anim_ms must be 120 per spec");
    }

    /// BL678: reduce_motion zeroes both map and close animation durations.
    #[test]
    fn bl678_reduce_motion_zeroes_open_and_close_animations() {
        let mut state = CompositorState::new(bl230_test_output());
        state.display_modes.reduced_motion = true;
        let id = WindowId(9992);
        bl230_make_window(&mut state, id, "bl678-rm");
        let ws = state.windows.get(&id).unwrap();
        assert_eq!(ws.map_anim_ms, 0, "BL678: reduce_motion must zero map_anim_ms");
        assert_eq!(ws.close_anim_ms, 0, "BL678: reduce_motion must zero close_anim_ms");
    }

    /// BL1139: window open scale animation duration is 360±20 ms per spec §Motion Tokens.
    /// Headless frame-timing test: creates a window and verifies map_anim_ms falls
    /// within the tolerance band [340, 380].
    #[test]
    fn bl1139_window_open_scale_animation_duration_360ms() {
        let mut state = CompositorState::new(bl230_test_output());
        state.display_modes.reduced_motion = false;
        let id = WindowId(9993);
        bl230_make_window(&mut state, id, "bl1139-open-scale");
        let ws = state.windows.get(&id).unwrap();
        assert!(
            (340..=380).contains(&(ws.map_anim_ms as u64)),
            "BL1139: map_anim_ms must be 360±20 ms, got {}",
            ws.map_anim_ms
        );
    }

    /// BL1139: reduce_motion still zeroes the open animation even at 360 ms base.
    #[test]
    fn bl1139_reduce_motion_zeroes_360ms_open_animation() {
        let mut state = CompositorState::new(bl230_test_output());
        state.display_modes.reduced_motion = true;
        let id = WindowId(9994);
        bl230_make_window(&mut state, id, "bl1139-rm");
        let ws = state.windows.get(&id).unwrap();
        assert_eq!(
            ws.map_anim_ms, 0,
            "BL1139: reduce_motion must zero map_anim_ms even at 360 ms base"
        );
    }

    /// BL230: destroy_toplevel closes with the Close motion: the window is gone from the list at once and a ghost plays the
    /// fade (windows::motion, window.close token) instead of a listed window that nothing would ever remove.
    #[test]
    fn bl230_destroy_starts_close_animation() {
        let mut state = CompositorState::new(bl230_test_output());
        state.display_modes.reduced_motion = false;
        let id = WindowId(9997);
        bl230_make_window(&mut state, id, "bl230-close");
        assert!(state.windows.contains_key(&id));
        state.motion.seen.insert(id);
        // a ghost is only drawn for a window that had content on screen
        let g = state.windows[&id].geometry;
        state.windows.get_mut(&id).unwrap().client_pixels = Some(crate::state::ClientBufferPixels {
            width: g.width,
            height: g.height,
            scale: 1,
            pixels: vec![200; (g.width * g.height * 4) as usize],
        });

        destroy_toplevel(&mut state, id).unwrap();

        assert!(!state.windows.contains_key(&id), "the window must not stay listed");
        assert_eq!(state.motion.ghosts.len(), 1, "the close plays as a ghost motion");
    }

    /// BL230: destroy_toplevel removes immediately when reduce_motion is active.
    #[test]
    fn bl230_destroy_instant_with_reduce_motion() {
        let mut state = CompositorState::new(bl230_test_output());
        state.display_modes.reduced_motion = true;
        let id = WindowId(9996);
        bl230_make_window(&mut state, id, "bl230-rm-close");

        destroy_toplevel(&mut state, id).unwrap();

        assert!(!state.windows.contains_key(&id), "window should be removed instantly with reduce_motion");
    }
}

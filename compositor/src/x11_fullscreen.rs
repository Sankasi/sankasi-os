//! BL9954: an X11 app (Chrome/YouTube on PC5, which run under Xwayland) asks for full screen through the X window
//! manager protocol, `_NET_WM_STATE` CLIENT_MESSAGE, or already carries `_NET_WM_STATE_FULLSCREEN` when it maps.
//! Nothing answered it, so the window stayed a normal window under the top bar.
//!
//! The X side needs no new protocol work: smithay's `XwmHandler` already decodes the `_NET_WM_STATE` message and calls
//! `fullscreen_request`/`unfullscreen_request` for the window that sent it (`compositor/third_party/smithay/.../xwm/mod.rs`).
//! This file is the policy between that handler and `crate::windows::set_fullscreen` — the same path F11 and the green
//! button use, which expands the window to the whole output, hides the bar and puts the window and the bar back on exit:
//!
//! * the handler runs on the Wayland event loop, the compositor state is only there in the drain, so a request is queued
//!   here and applied by `drain` in order;
//! * an override-redirect window (a menu, a tooltip) is not managed and is left alone;
//! * a window that is not in the compositor state yet (its first buffer has not arrived) keeps its request queued until
//!   the drain finds it.

use crate::state::{CompositorState, Rect, WindowId};
use std::collections::HashMap;

/// What the X window manager did with one full-screen request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// a managed window asked to enter full screen
    Entered,
    /// a managed window asked to leave full screen
    Left,
    /// the window asked for the state it already has: nothing to do
    Same,
    /// an override-redirect window (a menu): not managed, nothing to do
    OverrideRedirect,
    /// the request does not name a window of ours
    Unknown,
}

/// Which X11 windows asked for full screen, what they asked, and what the compositor must still apply. Shared by the
/// X window manager handler (a `_NET_WM_STATE` message, a window that maps full screen) and the drain, which applies it
/// to `CompositorState` through `crate::windows::set_fullscreen`.
#[derive(Clone, Debug, Default)]
pub struct X11FullScreen {
    /// the requests still to be applied, in the order the clients sent them
    queued: Vec<(WindowId, bool)>,
    /// the state each window last asked for (so a repeat of the same request is not applied twice)
    asked: HashMap<WindowId, bool>,
}

impl X11FullScreen {
    /// One request from the X window manager: `enter` is what the client asked for (smithay decoded the message and the
    /// window's `_NET_WM_STATE`). `id` is the compositor window it names (`None`: it is not one of ours).
    pub fn note_request(&mut self, id: Option<WindowId>, override_redirect: bool, enter: bool) -> Outcome {
        if override_redirect {
            return Outcome::OverrideRedirect;
        }
        let Some(id) = id else { return Outcome::Unknown };
        if self.asked.get(&id) == Some(&enter) {
            return Outcome::Same;
        }
        self.asked.insert(id, enter);
        if !self.queued.iter().any(|(w, _)| *w == id) {
            self.queued.push((id, enter));
        } else if let Some(slot) = self.queued.iter_mut().find(|(w, _)| *w == id) {
            slot.1 = enter;
        }
        if enter {
            Outcome::Entered
        } else {
            Outcome::Left
        }
    }

    /// The window maps: a client that maps with `_NET_WM_STATE_FULLSCREEN` set (a video player started full screen) is
    /// full screen from its first buffer, without sending a message.
    pub fn note_mapped(&mut self, id: WindowId, fullscreen: bool) {
        if fullscreen {
            self.note_request(Some(id), false, true);
        }
    }

    /// The window is gone from the X server: forget it.
    pub fn forget(&mut self, id: WindowId) {
        self.queued.retain(|(w, _)| *w != id);
        self.asked.remove(&id);
    }

    /// The drain: apply what the X11 clients asked, through `crate::windows::set_fullscreen`. Returns the windows whose
    /// full-screen state changed. A window that is not in the compositor state yet keeps its request for the next drain.
    pub fn drain(&mut self, state: &mut CompositorState) -> Vec<WindowId> {
        // what the compositor did on its own (F11, the green button) is the state the next request is compared with: a window it took out
        // of full screen could not go back, its request counted as a repeat
        for (id, asked) in self.asked.iter_mut().filter(|(id, _)| !self.queued.iter().any(|(q, _)| q == *id)) {
            if let Some(w) = state.windows.get(id) {
                *asked = w.fullscreen;
            }
        }
        let pending = std::mem::take(&mut self.queued);
        let mut changed = Vec::new();
        for (id, want) in pending {
            if !state.windows.contains_key(&id) {
                // not registered yet (its first buffer has not arrived): try again next drain
                self.queued.push((id, want));
                continue;
            }
            if state.windows[&id].fullscreen == want {
                if want {
                    state.client_fullscreen.insert(id);
                }
                continue;
            }
            match crate::windows::set_fullscreen(state, id, want) {
                Ok(now) => {
                    if now != want {
                        // refused (fullscreenDisabled): the client's ask stands, it is not applied again
                        self.asked.insert(id, !want);
                        continue;
                    }
                    if now {
                        state.client_fullscreen.insert(id);
                    }
                    changed.push(id);
                }
                Err(e) => {
                    tracing::warn!(window = id.0, error = %e, "BL9954: full-screen request refused");
                    self.asked.insert(id, !want);
                }
            }
        }
        changed
    }

    /// The geometry a full-screen X11 window gets: the whole output it is on.
    pub fn fullscreen_rect(state: &CompositorState, id: WindowId) -> Rect {
        let idx = crate::windows::output_for_window(state, id);
        match (idx != 0, state.outputs.get(idx)) {
            (true, Some(o)) => {
                let (w, h) = o.config.logical_size();
                Rect { x: o.position.0, y: o.position.1, width: w, height: h }
            }
            _ => {
                let (w, h) = state.primary_output().logical_size();
                Rect { x: 0, y: 0, width: w, height: h }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig};

    fn desk() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (2560, 1600),
            scale: 1.0,
            ..Default::default()
        })
    }

    fn window(state: &mut CompositorState, id: u64, g: Rect) {
        crate::windows::add_window(state, WindowId(id), "Chrome".into(), g, "google-chrome".into());
    }

    const SMALL: Rect = Rect { x: 100, y: 80, width: 800, height: 600 };

    /// BL9954: an X11 window's `_NET_WM_STATE_FULLSCREEN` set makes it the whole output and hides the bar.
    #[test]
    fn bl9954_x11_client_fullscreen_fills_the_output() {
        let mut state = desk();
        window(&mut state, 1, SMALL);
        let mut fs = X11FullScreen::default();
        let (ow, oh) = state.primary_output().logical_size();
        assert_eq!(fs.note_request(Some(WindowId(1)), false, true), Outcome::Entered);
        assert_eq!(fs.drain(&mut state), vec![WindowId(1)], "the window changed");
        let g = state.windows[&WindowId(1)].geometry;
        assert_eq!(
            (g.x, g.y, g.width, g.height),
            (0, 0, ow, oh),
            "the whole output, over the bar"
        );
        assert!(state.auto_hide_bars, "the bar is hidden");
    }

    /// BL9954: leaving full screen (the client removes the state) restores the exact place and size and the bar.
    #[test]
    fn bl9954_x11_client_untoggled_restores_exact_geometry() {
        let mut state = desk();
        window(&mut state, 1, SMALL);
        let mut fs = X11FullScreen::default();
        fs.note_request(Some(WindowId(1)), false, true);
        fs.drain(&mut state);
        assert_eq!(fs.note_request(Some(WindowId(1)), false, false), Outcome::Left);
        fs.drain(&mut state);
        let ws = &state.windows[&WindowId(1)];
        assert!(!ws.fullscreen, "left full screen");
        assert_eq!(ws.geometry, SMALL, "back at its place and size");
        assert!(!state.auto_hide_bars, "the bar is back");
    }

    /// BL9954: a repeat of the request the window already has is not applied again.
    #[test]
    fn bl9954_x11_repeat_is_a_no_op() {
        let mut state = desk();
        window(&mut state, 1, SMALL);
        let mut fs = X11FullScreen::default();
        fs.note_request(Some(WindowId(1)), false, true);
        fs.drain(&mut state);
        let full = X11FullScreen::fullscreen_rect(&state, WindowId(1));
        assert_eq!(state.windows[&WindowId(1)].geometry, full);
        assert_eq!(fs.note_request(Some(WindowId(1)), false, true), Outcome::Same);
        assert!(fs.drain(&mut state).is_empty());
        assert_eq!(state.windows[&WindowId(1)].geometry, full, "unchanged");
    }

    /// BL9954: a window that maps already full screen is full screen without sending a message; a window that is not in
    /// the compositor state yet keeps its request until it is.
    #[test]
    fn bl9954_x11_mapped_fullscreen_and_late_registration() {
        let mut state = desk();
        let mut fs = X11FullScreen::default();
        fs.note_mapped(WindowId(7), true);
        assert!(fs.drain(&mut state).is_empty(), "not registered yet");
        window(&mut state, 7, SMALL);
        assert_eq!(fs.drain(&mut state), vec![WindowId(7)]);
        let ws = &state.windows[&WindowId(7)];
        assert!(ws.fullscreen, "full screen from its first buffer");
        assert!(state.auto_hide_bars);
        fs.forget(WindowId(7));
        assert!(fs.asked.is_empty() && fs.queued.is_empty());
    }

    /// BL9954: a full screen F11 made (the compositor's own path) is left, and a client that then asks to leave is
    /// answered; an override-redirect window (a menu) asking for full screen is not managed and is left alone.
    #[test]
    fn bl9954_x11_f11_and_menus() {
        let mut state = desk();
        window(&mut state, 1, SMALL);
        window(&mut state, 2, SMALL);
        let (ow, _) = state.primary_output().logical_size();
        let mut fs = X11FullScreen::default();
        // F11 on window 1, the compositor's own path
        crate::windows::set_fullscreen(&mut state, WindowId(1), true).ok();
        assert_eq!(state.windows[&WindowId(1)].geometry.width, ow, "F11 fills the output");
        // the client answers with the state it has (none): it leaves, back at its place
        fs.note_request(Some(WindowId(1)), false, false);
        fs.drain(&mut state);
        assert_eq!(state.windows[&WindowId(1)].geometry, SMALL, "back where it was");
        // override-redirect (a menu) asking for full screen: not managed
        assert_eq!(fs.note_request(Some(WindowId(2)), true, true), Outcome::OverrideRedirect);
        assert_eq!(state.windows[&WindowId(2)].geometry, SMALL, "the menu's window is untouched");
    }
}

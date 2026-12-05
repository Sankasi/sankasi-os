//! BL4357: Ctrl+Alt+F1..F10 switch the virtual terminal (so a text login is always reachable), and the seat's pause and resume are answered.
//!
//! The display and the input devices are opened through a libseat session (backend::init). Leaving the VT makes logind pause the session; the session
//! notifier must be dispatched for the pause to be acknowledged (without it a switch away hangs until logind gives up), and on the way back the input
//! devices must be resumed (libinput suspend/resume) or the keyboard stays dead. The display needs nothing more: every frame sets the CRTC again.

/// What the seat did to this session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VtEvent {
    /// the VT was left: the devices are taken away
    Pause,
    /// the VT is ours again
    Activate,
}

/// The VT a Ctrl+Alt+F<n> chord asks for: F1..F10 are the evdev keycodes 59..=68.
pub fn vt_for_key(keycode: u32) -> Option<i32> {
    (59..=68).contains(&keycode).then(|| keycode as i32 - 58)
}

#[cfg(feature = "wayland")]
mod imp {
    use super::VtEvent;
    use smithay::backend::session::libseat::{LibSeatSession, LibSeatSessionNotifier};
    use smithay::backend::session::{Event, Session};
    use smithay::reexports::calloop::EventLoop;
    use std::cell::RefCell;

    thread_local! {
        static LOOP: RefCell<Option<EventLoop<'static, Vec<VtEvent>>>> = const { RefCell::new(None) };
        static SESSION: RefCell<Option<LibSeatSession>> = const { RefCell::new(None) };
    }

    /// Take over the session's notifier: its events are collected by [`poll`].
    pub fn install(session: LibSeatSession, notifier: LibSeatSessionNotifier) {
        match EventLoop::<Vec<VtEvent>>::try_new() {
            Ok(el) => {
                let inserted = el.handle().insert_source(notifier, |event, _, out| {
                    out.push(match event {
                        Event::PauseSession => VtEvent::Pause,
                        Event::ActivateSession => VtEvent::Activate,
                    });
                });
                if inserted.is_err() {
                    tracing::warn!("BL4357: the seat notifier could not be registered: VT switching is off");
                    return;
                }
                LOOP.with(|l| *l.borrow_mut() = Some(el));
                SESSION.with(|s| *s.borrow_mut() = Some(session));
            }
            Err(e) => tracing::warn!(error = %e, "BL4357: no event loop for the seat notifier: VT switching is off"),
        }
    }

    /// The pause / activate events since the last call (acknowledges a pause).
    pub fn poll() -> Vec<VtEvent> {
        let mut out = Vec::new();
        LOOP.with(|l| {
            if let Some(el) = l.borrow_mut().as_mut() {
                if let Err(e) = el.dispatch(Some(std::time::Duration::ZERO), &mut out) {
                    tracing::warn!(error = %e, "BL4357: seat dispatch failed");
                }
            }
        });
        out
    }

    /// Ask the seat to switch to VT `n`. False when there is no seat session (tests, a root-run session) or it refused.
    pub fn switch_to(n: i32) -> bool {
        SESSION.with(|s| match s.borrow_mut().as_mut() {
            Some(sess) => match sess.change_vt(n) {
                Ok(()) => true,
                Err(e) => {
                    tracing::warn!(error = ?e, vt = n, "BL4357: the VT switch was refused");
                    false
                }
            },
            None => false,
        })
    }
}

#[cfg(feature = "wayland")]
pub use imp::{install, poll, switch_to};

#[cfg(not(feature = "wayland"))]
pub fn poll() -> Vec<VtEvent> {
    Vec::new()
}
#[cfg(not(feature = "wayland"))]
pub fn switch_to(_n: i32) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f1_to_f10_are_vts_one_to_ten_and_nothing_else_is() {
        assert_eq!(vt_for_key(59), Some(1));
        assert_eq!(vt_for_key(61), Some(3));
        assert_eq!(vt_for_key(68), Some(10));
        assert_eq!(vt_for_key(58), None, "Caps Lock");
        assert_eq!(vt_for_key(87), None, "F11");
        assert_eq!(vt_for_key(20), None, "T");
    }
}

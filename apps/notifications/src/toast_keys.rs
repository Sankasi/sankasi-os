#![cfg_attr(not(test), allow(dead_code))]
//! BL2189: toasts are reachable without a pointer.
//!
//! The documented shortcut (Super+Shift+N, in `sankasi-shortcuts`) makes the compositor hand the keyboard to the toast layer
//! surface and drop a request file for this daemon (`$XDG_RUNTIME_DIR/sankasi/toast-focus`). The newest toast is then focused;
//! Tab and Shift+Tab move between its stops (the toast itself, then each action button), Enter runs the focused stop (the
//! toast: its default action, which opens the sending app), Escape dismisses the toast. When the keyboard is let go (the toast
//! is dealt with, or it timed out) the layer surface takes `keyboard_interactivity: none` again and the compositor gives the
//! keys back to the window that had them.
//!
//! `ToastKeys` is the state machine; what touches the Wayland surface sits behind `Host`, so the headless test drives the very
//! same code the layer surface does.

use crate::model::NotificationStore;

#[cfg(test)]
pub use crate::model::CLOSED_DISMISSED;


/// The keys the toast navigation acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Tab,
    BackTab,
    Enter,
    Escape,
}

/// The key for an evdev code (Shift held makes Tab a BackTab).
pub fn key_from_evdev(code: u32, shift: bool) -> Option<Key> {
    match code {
        15 if shift => Some(Key::BackTab),
        15 => Some(Key::Tab),
        28 | 96 => Some(Key::Enter),
        1 => Some(Key::Escape),
        _ => None,
    }
}

/// What the navigation needs from the toast surface and the desktop.
pub trait Host {
    /// Ask for the keyboard (on-demand interactivity); the compositor has already pointed it at the surface.
    fn take_keyboard(&mut self);
    /// Let go of the keyboard: the window that had it before gets it back.
    fn return_focus(&mut self);
}

/// Where the keyboard focus is: a toast and, when it is one of its action buttons, that action's key (None: the toast).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Focus {
    pub id: u32,
    pub action: Option<String>,
    /// BL3367: the stop was just activated from the keyboard: it shows the pressed face for `PRESS_MS` (the instant token, 80 ms)
    pub pressed: bool,
}

/// BL3367: how long the pressed face of an action button shows after Enter (look-and-feel section 9: the instant token).
pub const PRESS_MS: u64 = 80;

/// The keyboard focus on the toasts.
#[derive(Default)]
pub struct ToastKeys {
    /// the focused toast and its stop (0 the toast, 1.. its action buttons)
    at: Option<(u32, usize)>,
    /// BL3367: the stop Enter just ran, and when
    pressed: Option<(Focus, std::time::Instant)>,
}

/// The file the compositor writes when the shortcut is pressed.
pub fn request_path() -> Option<std::path::PathBuf> {
    let rt = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(std::path::PathBuf::from(rt).join("sankasi").join("toast-focus"))
}

/// Whether the focus shortcut was pressed since the last call (the request is consumed).
pub fn take_request() -> bool {
    request_path().is_some_and(|p| std::fs::remove_file(p).is_ok())
}

impl ToastKeys {
    pub fn new() -> Self {
        Self::default()
    }

    /// The stops of a toast: itself, then each action button shown on it.
    fn stops(n: &crate::model::Notification) -> Vec<Option<String>> {
        std::iter::once(None).chain(crate::toast_action_keys(n).into_iter().map(Some)).collect()
    }

    /// Whether the toast keyboard focus is held.
    pub fn active(&self) -> bool {
        self.at.is_some()
    }

    /// The shortcut: focus the newest toast (on the toast itself). False when there is none (nothing is taken).
    pub fn focus_newest(&mut self, store: &NotificationStore, host: &mut dyn Host) -> bool {
        let Some(newest) = store.active_toasts().last().map(|n| n.id) else { return false };
        self.at = Some((newest, 0));
        host.take_keyboard();
        true
    }

    /// The focus now; a toast that went away (timed out, dismissed by its app) releases the keyboard.
    pub fn focus(&mut self, store: &NotificationStore, host: &mut dyn Host) -> Option<Focus> {
        let (id, stop) = self.at?;
        let Some(n) = store.active_toasts().into_iter().find(|n| n.id == id) else {
            self.release(host);
            return None;
        };
        let stops = Self::stops(&n);
        let stop = stop.min(stops.len() - 1);
        self.at = Some((id, stop));
        Some(Focus { id, action: stops[stop].clone(), pressed: false })
    }

    /// BL3367: the stop Enter ran, while its pressed face still shows (80 ms from the press): drawn on the closing toast.
    pub fn pressed_focus(&self, now: std::time::Instant) -> Option<Focus> {
        self.pressed.as_ref().filter(|(_, at)| now.saturating_duration_since(*at) < std::time::Duration::from_millis(PRESS_MS)).map(|(f, _)| f.clone())
    }

    fn release(&mut self, host: &mut dyn Host) {
        if self.at.take().is_some() {
            host.return_focus();
        }
    }

    /// A key press while the toast surface has the keyboard.
    pub fn key(&mut self, key: Key, store: &NotificationStore, host: &mut dyn Host) {
        let Some(f) = self.focus(store, host) else { return };
        let Some(n) = store.active_toasts().into_iter().find(|n| n.id == f.id) else { return };
        let stops = Self::stops(&n);
        let (id, stop) = self.at.unwrap_or((f.id, 0));
        match key {
            Key::Tab => self.at = Some((id, (stop + 1) % stops.len())),
            Key::BackTab => self.at = Some((id, (stop + stops.len() - 1) % stops.len())),
            Key::Enter => {
                // the toast itself runs its default action (the sending app opens); a button runs its own
                self.pressed = Some((Focus { pressed: true, ..f.clone() }, std::time::Instant::now()));
                let action = f.action.unwrap_or_else(|| "default".to_string());
                let _ = crate::handle_bar_request(store, crate::model::BarRequest::InvokeAction(id, action));
                store.mark_read(id);
                self.close(id, store, host);
            }
            Key::Escape => self.close(id, store, host),
        }
    }

    /// The toast is dealt with: it closes (dismissed by the user) and the keyboard goes back to the window.
    fn close(&mut self, id: u32, store: &NotificationStore, host: &mut dyn Host) {
        store.dismiss_toast(id); // sends NotificationClosed(id, 2)
        self.release(host);
    }
}

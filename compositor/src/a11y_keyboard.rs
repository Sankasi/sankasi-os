//! BL3437: the keyboard monitor a screen reader needs, as other compositors expose it: `org.freedesktop.a11y.KeyboardMonitor` on the session
//! bus (name `org.freedesktop.a11y.Manager`, path `/org/freedesktop/a11y/Manager`). Orca asks the compositor for the keys it needs
//! (its modifier, usually Insert or CapsLock, and the keystrokes held with it) because a Wayland client cannot see keys that are
//! not sent to it. The compositor then sends those keys to Orca (the `KeyEvent` signal) instead of to the focused app.
//!
//! - `WatchKeyboard` / `UnwatchKeyboard`: every key is also sent to the watcher; the app still gets it.
//! - `GrabKeyboard` / `UngrabKeyboard`: every key goes to the grabber and to nobody else.
//! - `SetKeyGrabs(modifiers, keystrokes)`: each modifier keysym in `modifiers` is grabbed, and while one is held every key is too; each
//!   `(keysym, modifier mask)` of `keystrokes` is grabbed when pressed with exactly those modifiers.
//! The release of a key whose press was taken is taken too (the app never sees half a key). Grabs end when the client leaves the bus.
//!
//! `KeyboardMonitor` is the model (what is taken, what is sent); the service is the D-Bus face the compositor's input path feeds.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// X11-style modifier mask bits of `KeyEvent.state`.
pub mod mask {
    pub const SHIFT: u32 = 1;
    pub const LOCK: u32 = 2;
    pub const CONTROL: u32 = 4;
    pub const MOD1: u32 = 8; // Alt
    pub const MOD4: u32 = 64; // Super
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub released: bool,
    pub state: u32,
    pub keysym: u32,
    pub unichar: u32,
    pub keycode: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// the app gets the key as before
    Pass,
    /// the key was taken by a screen reader: nobody else gets it
    Taken,
}

#[derive(Default, Clone)]
struct Client {
    watching: bool,
    grabbing: bool,
    modifiers: Vec<u32>,
    keystrokes: Vec<(u32, u32)>,
}

#[derive(Default)]
pub struct KeyboardMonitor {
    clients: HashMap<String, Client>,
    /// presses that were taken (by keycode): their releases are too
    taken: HashSet<u16>,
    /// grabbed modifier keys now held (by keycode)
    held: HashSet<u16>,
    /// what is waiting to be sent as `KeyEvent`
    outbox: Vec<KeyEvent>,
}

impl KeyboardMonitor {
    pub fn watch(&mut self, who: &str, on: bool) {
        self.clients.entry(who.to_string()).or_default().watching = on;
    }

    pub fn grab(&mut self, who: &str, on: bool) {
        self.clients.entry(who.to_string()).or_default().grabbing = on;
    }

    pub fn set_key_grabs(&mut self, who: &str, modifiers: Vec<u32>, keystrokes: Vec<(u32, u32)>) {
        let c = self.clients.entry(who.to_string()).or_default();
        c.modifiers = modifiers;
        c.keystrokes = keystrokes;
    }

    /// A client left the bus: its watches and grabs go with it.
    pub fn forget(&mut self, who: &str) {
        self.clients.remove(who);
        if !self.active() {
            self.taken.clear();
            self.held.clear();
        }
    }

    pub fn clients(&self) -> Vec<String> {
        self.clients.keys().cloned().collect()
    }

    /// Whether anyone watches, grabs or has set key grabs: the input path skips the monitor entirely when not.
    pub fn active(&self) -> bool {
        self.clients.values().any(|c| c.watching || c.grabbing || !c.modifiers.is_empty() || !c.keystrokes.is_empty())
    }

    pub fn has_key_grabs(&self) -> bool {
        self.clients.values().any(|c| !c.modifiers.is_empty() || !c.keystrokes.is_empty())
    }

    /// A key event from the keyboard: `keycode` (evdev), `keysym` (xkb) and `unichar` as typed, `state` the modifier mask before the key. What
    /// is sent goes to the outbox; the verdict says whether the app may have the key.
    pub fn process(&mut self, keycode: u16, pressed: bool, keysym: u32, unichar: u32, state: u32) -> Verdict {
        if !self.active() {
            return Verdict::Pass;
        }
        let grab_all = self.clients.values().any(|c| c.grabbing);
        let watch = self.clients.values().any(|c| c.watching);
        let is_grabbed_modifier = self.clients.values().any(|c| c.modifiers.contains(&keysym));
        let is_grabbed_keystroke = self.clients.values().any(|c| c.keystrokes.iter().any(|(s, m)| *s == keysym && *m == state));
        let take = if pressed {
            let taken = grab_all || is_grabbed_modifier || is_grabbed_keystroke || !self.held.is_empty();
            if taken {
                self.taken.insert(keycode);
            }
            taken
        } else {
            // the release of what was taken; a grabbed modifier's release ends its hold
            self.taken.remove(&keycode) || grab_all
        };
        if is_grabbed_modifier {
            if pressed {
                self.held.insert(keycode);
            } else {
                self.held.remove(&keycode);
            }
        }
        if take || watch {
            self.outbox.push(KeyEvent { released: !pressed, state, keysym, unichar, keycode });
        }
        if take { Verdict::Taken } else { Verdict::Pass }
    }

    pub fn take_outbox(&mut self) -> Vec<KeyEvent> {
        std::mem::take(&mut self.outbox)
    }
}

/// The shared model and the wake-up of the thread that sends the signals.
#[derive(Clone, Default)]
pub struct Shared {
    pub monitor: Arc<Mutex<KeyboardMonitor>>,
    wake: Arc<tokio::sync::Notify>,
}

impl Shared {
    /// The input path's call: classify a key; wakes the sender when something is to be sent.
    pub fn process(&self, keycode: u16, pressed: bool, keysym: u32, unichar: u32, state: u32) -> Verdict {
        let Ok(mut m) = self.monitor.lock() else { return Verdict::Pass };
        let v = m.process(keycode, pressed, keysym, unichar, state);
        let pending = !m.outbox.is_empty();
        drop(m);
        if pending {
            self.wake.notify_one();
        }
        v
    }

    pub fn active(&self) -> bool {
        self.monitor.lock().map(|m| m.active()).unwrap_or(false)
    }

    /// Waits until a key is to be sent, or until it is time to look whether a client left the bus. BL9951: it polled every 5 ms, and
    /// those 200 wake-ups a second were a fifth of the idle compositor's CPU.
    async fn due(&self) {
        let _ = tokio::time::timeout(CLIENT_CHECK, self.wake.notified()).await;
    }
}

/// How often the clients are checked for having left the bus.
const CLIENT_CHECK: std::time::Duration = std::time::Duration::from_secs(1);

struct Manager {
    shared: Shared,
}

fn sender(hdr: &zbus::message::Header<'_>) -> String {
    hdr.sender().map(|s| s.to_string()).unwrap_or_default()
}

#[zbus::interface(name = "org.freedesktop.a11y.KeyboardMonitor")]
impl Manager {
    fn grab_keyboard(&self, #[zbus(header)] hdr: zbus::message::Header<'_>) {
        if let Ok(mut m) = self.shared.monitor.lock() {
            m.grab(&sender(&hdr), true);
        }
    }

    fn ungrab_keyboard(&self, #[zbus(header)] hdr: zbus::message::Header<'_>) {
        if let Ok(mut m) = self.shared.monitor.lock() {
            m.grab(&sender(&hdr), false);
        }
    }

    fn watch_keyboard(&self, #[zbus(header)] hdr: zbus::message::Header<'_>) {
        if let Ok(mut m) = self.shared.monitor.lock() {
            m.watch(&sender(&hdr), true);
        }
    }

    fn unwatch_keyboard(&self, #[zbus(header)] hdr: zbus::message::Header<'_>) {
        if let Ok(mut m) = self.shared.monitor.lock() {
            m.watch(&sender(&hdr), false);
        }
    }

    fn set_key_grabs(&self, #[zbus(header)] hdr: zbus::message::Header<'_>, modifiers: Vec<u32>, keystrokes: Vec<(u32, u32)>) {
        if let Ok(mut m) = self.shared.monitor.lock() {
            m.set_key_grabs(&sender(&hdr), modifiers, keystrokes);
        }
    }
}

pub const NAME: &str = "org.freedesktop.a11y.Manager";
pub const PATH: &str = "/org/freedesktop/a11y/Manager";
pub const IFACE: &str = "org.freedesktop.a11y.KeyboardMonitor";

/// Own the name on the session bus and send the signals (a thread of its own; the compositor's loop never waits for the bus). Returns
/// `Shared`, which the input path feeds; with no session bus the monitor simply never has a client.
pub fn start() -> Shared {
    let shared = Shared::default();
    let s = shared.clone();
    let _ = std::thread::Builder::new().name("a11y-keyboard".into()).spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build() else { return };
        rt.block_on(async move {
            let built = zbus::connection::Builder::session()
                .and_then(|b| b.name(NAME))
                .and_then(|b| b.serve_at(PATH, Manager { shared: s.clone() }));
            let builder = match built {
                Ok(b) => b,
                Err(e) => {
                    tracing::warn!("a11y keyboard monitor: {e}");
                    eprintln!("a11y keyboard monitor: {e}");
                    return;
                }
            };
            let conn = match builder.build().await {
                Ok(c) => c,
                Err(e) => {
                    tracing::warn!("a11y keyboard monitor: the session bus is not there or the name is taken: {e}");
                    eprintln!("a11y keyboard monitor: {e}");
                    return;
                }
            };
            tracing::info!("a11y keyboard monitor: {NAME} is up");
            let mut last_check = std::time::Instant::now();
            loop {
                // (an async wait: the runtime also runs the bus's own tasks, which a blocking wait here would starve)
                s.due().await;
                let events = s.monitor.lock().map(|mut m| m.take_outbox()).unwrap_or_default();
                for e in events {
                    let _ = conn.emit_signal(None::<&str>, PATH, IFACE, "KeyEvent", &(e.released, e.state, e.keysym, e.unichar, e.keycode)).await;
                }
                if last_check.elapsed() >= CLIENT_CHECK {
                    last_check = std::time::Instant::now();
                    let who = s.monitor.lock().map(|m| m.clients()).unwrap_or_default();
                    if !who.is_empty() {
                        if let Ok(dbus) = zbus::fdo::DBusProxy::new(&conn).await {
                            for w in who {
                                let gone = match zbus::names::BusName::try_from(w.as_str()) {
                                    Ok(n) => !dbus.name_has_owner(n).await.unwrap_or(true),
                                    Err(_) => false,
                                };
                                if gone {
                                    if let Ok(mut m) = s.monitor.lock() {
                                        m.forget(&w);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });
    });
    shared
}

/// The modifier mask of the held modifiers, in the X11 bits `KeyEvent.state` uses.
pub fn mask_of(shift: bool, ctrl: bool, alt: bool, super_key: bool, caps: bool) -> u32 {
    (if shift { mask::SHIFT } else { 0 })
        | (if caps { mask::LOCK } else { 0 })
        | (if ctrl { mask::CONTROL } else { 0 })
        | (if alt { mask::MOD1 } else { 0 })
        | (if super_key { mask::MOD4 } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    const INSERT: u32 = 0xff63;
    const A: u32 = 0x61;

    /// BL9951: with nothing to send the sender sleeps until the next client check; a key wakes it at once, also one that came before it waited.
    #[test]
    fn bl9951_the_sender_sleeps_until_a_key_is_to_be_sent() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let s = Shared::default();
            let t = std::time::Instant::now();
            s.due().await;
            assert!(t.elapsed() >= CLIENT_CHECK, "idle: woke after {:?}", t.elapsed());
            s.monitor.lock().unwrap().watch(":1.5", true);
            s.process(30, true, A, A, 0);
            let t = std::time::Instant::now();
            s.due().await;
            assert!(t.elapsed() < CLIENT_CHECK / 4, "a key is sent at once: {:?}", t.elapsed());
            assert_eq!(s.monitor.lock().unwrap().take_outbox().len(), 1);
        });
    }

    #[test]
    fn nothing_is_taken_and_nothing_sent_while_nobody_asked() {
        let mut m = KeyboardMonitor::default();
        assert_eq!(m.process(30, true, A, 97, 0), Verdict::Pass);
        assert!(m.take_outbox().is_empty());
    }

    #[test]
    fn a_watcher_hears_every_key_and_the_app_still_gets_it() {
        let mut m = KeyboardMonitor::default();
        m.watch(":1.5", true);
        assert_eq!(m.process(30, true, A, 97, 0), Verdict::Pass);
        assert_eq!(m.process(30, false, A, 97, 0), Verdict::Pass);
        let sent = m.take_outbox();
        assert_eq!(sent.len(), 2);
        assert!(!sent[0].released && sent[1].released);
        m.watch(":1.5", false);
        assert_eq!(m.process(30, true, A, 97, 0), Verdict::Pass);
        assert!(m.take_outbox().is_empty());
    }

    #[test]
    fn a_grabbed_keyboard_takes_everything_press_and_release() {
        let mut m = KeyboardMonitor::default();
        m.grab(":1.5", true);
        assert_eq!(m.process(30, true, A, 97, 0), Verdict::Taken);
        assert_eq!(m.process(30, false, A, 97, 0), Verdict::Taken);
        assert_eq!(m.take_outbox().len(), 2);
        m.grab(":1.5", false);
        assert_eq!(m.process(30, true, A, 97, 0), Verdict::Pass);
    }

    #[test]
    fn a_grabbed_modifier_takes_itself_and_every_key_while_it_is_held() {
        let mut m = KeyboardMonitor::default();
        m.set_key_grabs(":1.5", vec![INSERT], vec![]);
        assert_eq!(m.process(30, true, A, 97, 0), Verdict::Pass, "a plain key is the app's");
        assert_eq!(m.process(30, false, A, 97, 0), Verdict::Pass);
        assert_eq!(m.process(110, true, INSERT, 0, 0), Verdict::Taken, "the screen reader modifier");
        assert_eq!(m.process(30, true, A, 97, 0), Verdict::Taken, "and a key with it");
        assert_eq!(m.process(110, false, INSERT, 0, 0), Verdict::Taken);
        // the A pressed under the modifier is released after it: that release is still the reader\'s
        assert_eq!(m.process(30, false, A, 97, 0), Verdict::Taken);
        assert_eq!(m.process(30, true, A, 97, 0), Verdict::Pass, "back to the app");
        let sent = m.take_outbox();
        assert_eq!(sent.iter().map(|e| (e.keysym, e.released)).collect::<Vec<_>>(), vec![(INSERT, false), (A, false), (INSERT, true), (A, true)]);
    }

    #[test]
    fn a_grabbed_keystroke_is_taken_only_with_exactly_its_modifiers() {
        let mut m = KeyboardMonitor::default();
        m.set_key_grabs(":1.5", vec![], vec![(A, mask::CONTROL | mask::MOD1)]);
        assert_eq!(m.process(30, true, A, 97, mask::CONTROL), Verdict::Pass);
        assert_eq!(m.process(30, true, A, 97, mask::CONTROL | mask::MOD1), Verdict::Taken);
        assert_eq!(m.process(30, false, A, 97, 0), Verdict::Taken, "its release too");
    }

    #[test]
    fn a_client_that_leaves_takes_its_grabs_with_it() {
        let mut m = KeyboardMonitor::default();
        m.set_key_grabs(":1.5", vec![INSERT], vec![]);
        m.grab(":1.6", true);
        m.forget(":1.6");
        assert_eq!(m.process(30, true, A, 97, 0), Verdict::Pass, "the other client\'s keyboard grab is gone");
        assert_eq!(m.process(110, true, INSERT, 0, 0), Verdict::Taken, "this one stays");
        m.forget(":1.5");
        assert!(!m.active());
    }

    #[test]
    fn the_mask_is_the_x11_one() {
        assert_eq!(mask_of(true, false, true, false, false), 1 | 8);
        assert_eq!(mask_of(false, true, false, true, true), 4 | 64 | 2);
    }
}

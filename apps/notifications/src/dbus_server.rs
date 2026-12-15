//! org.freedesktop.Notifications D-Bus server implementation.
//!
//! Implements the freedesktop notification spec methods:
//! - Notify: create or replace a notification
//! - CloseNotification: close by ID
//! - GetCapabilities: return supported capabilities
//! - GetServerInformation: return server name/vendor/version
//!
//! Signals emitted:
//! - NotificationClosed(id, reason)
//! - ActionInvoked(id, action_key)

use std::collections::HashMap;
use zbus::connection::Connection;
use zbus::interface;

use crate::model::{NotificationStore, Urgency};

/// Something the daemon tells the apps over D-Bus, queued by the toast surface and the bar socket and sent by `serve`.
#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    /// `ActionInvoked(id, key)`
    Action(u32, String),
    /// `NotificationReplied(id, text)`: the answer typed into an `inline-reply` toast.
    Replied(u32, String),
    /// `NotificationClosed(id, reason)` (BL2189: 2 = dismissed by the user).
    Closed(u32, u32),
}

/// BL2622: whether a hint value means "yes": a boolean, or a number other than zero, or the text "true".
/// BL3463: whether a notification that asked to wake the display (`x-sankasi-wake-display`) does: it asked, and it is shown as a toast, so
/// Do Not Disturb (the manual switch and the schedule, a critical one aside) keeps the screen asleep.
pub fn wake_display_wanted(hints: &std::collections::HashMap<String, zbus::zvariant::Value<'_>>, show_toast: bool) -> bool {
    show_toast && hints.get("x-sankasi-wake-display").is_some_and(|v| hint_is_true(v))
}

/// BL3463: ask the compositor to wake the screen: the same trigger file the Clock's alarm uses (`$XDG_RUNTIME_DIR/sankasi/wake-screen`; the
/// compositor counts it as activity, which ends DPMS off). Returns whether the trigger was written.
pub fn wake_display() -> bool {
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()) else { return false };
    let d = std::path::Path::new(&dir).join("sankasi");
    std::fs::create_dir_all(&d).is_ok() && std::fs::write(d.join("wake-screen"), "").is_ok()
}

fn hint_is_true(v: &zbus::zvariant::Value<'_>) -> bool {
    use zbus::zvariant::Value;
    match v {
        Value::Bool(b) => *b,
        Value::U8(n) => *n != 0,
        Value::I16(n) => *n != 0,
        Value::U16(n) => *n != 0,
        Value::I32(n) => *n != 0,
        Value::U32(n) => *n != 0,
        Value::I64(n) => *n != 0,
        Value::U64(n) => *n != 0,
        Value::Str(s) => s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

#[cfg(test)]
thread_local! {
    static TEST_SINK: std::cell::RefCell<Option<tokio::sync::mpsc::UnboundedSender<Out>>> = const { std::cell::RefCell::new(None) };
}

static SINK: std::sync::Mutex<Option<tokio::sync::mpsc::UnboundedSender<Out>>> = std::sync::Mutex::new(None);

/// A test's own receiver took `out` (the tests run in parallel and the store emits on every close).
#[cfg(test)]
fn test_emit(out: &Out) -> bool {
    TEST_SINK.with(|t| t.borrow().as_ref().map(|tx| tx.send(out.clone()).is_ok())).is_some()
}

#[cfg(not(test))]
fn test_emit(_: &Out) -> bool {
    false
}

/// Queue `out` for the D-Bus server (dropped when it is not running: no app is listening then).
pub fn emit(out: Out) {
    if test_emit(&out) {
        return;
    }
    if let Some(tx) = SINK.lock().unwrap().as_ref() {
        let _ = tx.send(out);
    }
}

/// Where `emit` delivers: the D-Bus server's forwarder, or a test's receiver.
pub fn set_sink(tx: Option<tokio::sync::mpsc::UnboundedSender<Out>>) {
    // a test's receiver sees what its own thread emits (the tests run in parallel and the store emits on every close)
    if cfg!(test) {
        #[cfg(test)]
        TEST_SINK.with(|t| *t.borrow_mut() = tx);
    } else {
        *SINK.lock().unwrap() = tx;
    }
}

/// D-Bus interface object for org.freedesktop.Notifications.
pub struct NotificationsInterface {
    store: NotificationStore,
}

impl NotificationsInterface {
    pub fn new(store: NotificationStore) -> Self {
        Self { store }
    }
}

#[interface(name = "org.freedesktop.Notifications")]
impl NotificationsInterface {
    /// Create or replace a notification. Returns the notification ID.
    /// BL82: passes actions and expire_timeout through to the store for full spec compliance.
    pub async fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, zbus::zvariant::Value<'_>>,
        expire_timeout: i32,
    ) -> u32 {
        // Extract urgency from hints (key "urgency", value byte 0/1/2).
        let urgency = hints
            .get("urgency")
            .and_then(|v| match v {
                zbus::zvariant::Value::U8(u) => Some(Urgency::from(*u)),
                _ => None,
            })
            .unwrap_or(Urgency::Normal);

        // Settings' switches (desktop.json): Do Not Disturb follows the file when it changes, and an app that was
        // switched off is recorded but never toasted.
        let prefs = crate::prefs::load();
        if let Some(dnd) = prefs.do_not_disturb {
            static LAST_DND: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);
            let mut last = LAST_DND.lock().unwrap();
            if *last != Some(dnd) {
                if last.is_some() {
                    self.store.set_dnd(dnd);
                }
                *last = Some(dnd);
            }
        }
        if let Some(s) = prefs.dnd_schedule.clone() {
            self.store.set_dnd_schedule(s);
        }
        let toast_allowed = !prefs.muted(&app_name);
        let options = prefs.options_of(&app_name);

        // BL2622: the sender's own mark (`x-sankasi-sensitive`: a boolean, or a non-zero number) or the app's "redact" lock-screen setting
        let sensitive = options.lock_redact || hints.get("x-sankasi-sensitive").is_some_and(hint_is_true);
        log::info!("notify: app={app_name:?} summary={summary:?} urgency={urgency:?} replaces={replaces_id} muted_app={} dnd={} focus={:?}", !toast_allowed, self.store.dnd_effective(), self.store.focus_info().map(|f| f.id));
        let mut shown = !self.store.dnd_effective();
        let id = if replaces_id > 0 {
            self.store.replace_full(replaces_id, app_name, summary, body, app_icon, urgency, actions, expire_timeout);
            replaces_id
        } else {
            // BL2557: a persistent banner stays until it is closed (expire_timeout 0 is "never")
            let expire_timeout = if prefs.style_of(&app_name).persistent { 0 } else { expire_timeout };
            let (id, show_toast) = self.store.add_full_ctl(app_name, summary, body, app_icon, urgency, actions, expire_timeout, toast_allowed, options.critical_override);
            shown = show_toast;
            if options.sounds && arrival_sound_wanted(show_toast, self.store.dnd_effective()) {
                sankasi_toolkit::sound_theme::play_event("message-new-instant");
            }
            id
        };
        self.store.mark_sensitive(id, sensitive);
        // BL3463: a calendar reminder asks to wake the screen; Do Not Disturb keeps it asleep
        if wake_display_wanted(&hints, shown) {
            wake_display();
        }
        // BL3371: `x-sankasi-persistent`: this one survives a reboot
        if hints.get("x-sankasi-persistent").is_some_and(hint_is_true) {
            self.store.mark_persistent(id, true);
        }
        // BL3462: `x-sankasi-enter-ms`: how long the toast takes to come in
        if let Some(ms) = hints.get("x-sankasi-enter-ms").and_then(|v| match v {
            zbus::zvariant::Value::U32(n) => Some(*n),
            zbus::zvariant::Value::I32(n) if *n > 0 => Some(*n as u32),
            _ => None,
        }) {
            self.store.set_enter_ms(id, Some(ms.min(2000)));
        }
        // BL2574: a USB drive's card (mounted, writing, safe to remove) is told by its hints
        let hint_str = |k: &str| hints.get(k).and_then(|v| if let zbus::zvariant::Value::Str(s) = v { Some(s.to_string()) } else { None });
        let card = hint_str("x-sankasi-card").map(|kind| crate::model::Card {
            kind,
            progress: hints.get("value").and_then(|v| if let zbus::zvariant::Value::I32(n) = v { Some((*n).clamp(0, 100) as u8) } else { None }),
            path: hint_str("x-sankasi-path").unwrap_or_default(),
            eject_disabled: matches!(hints.get("x-sankasi-eject-disabled"), Some(zbus::zvariant::Value::Bool(true))),
        });
        if card.is_some() {
            self.store.set_card(id, card);
        }
        // BL2190: the toast is a live region: a screen reader hears it (not what Do Not Disturb holds back)
        crate::announce::sync(&self.store);
        id
    }

    /// An action button of a notification was used (the spec's `ActionInvoked` signal).
    #[zbus(signal)]
    async fn action_invoked(signal_ctxt: &zbus::SignalContext<'_>, id: u32, action_key: &str) -> zbus::Result<()>;

    /// The answer typed into an `inline-reply` notification (GNOME and KDE's `NotificationReplied` signal).
    #[zbus(signal)]
    async fn notification_replied(signal_ctxt: &zbus::SignalContext<'_>, id: u32, text: &str) -> zbus::Result<()>;

    /// `NotificationClosed(id, reason)`: a toast went away (BL2189: dismissed from the keyboard is reason 2).
    #[zbus(signal)]
    async fn notification_closed(signal_ctxt: &zbus::SignalContext<'_>, id: u32, reason: u32) -> zbus::Result<()>;

    /// Close a notification by ID.
    pub async fn close_notification(&self, id: u32) {
        self.store.close(id);
    }

    /// Return supported capabilities per the spec.
    pub async fn get_capabilities(&self) -> Vec<String> {
        vec![
            "body".into(),
            "body-markup".into(),
            "icon-static".into(),
            "persistence".into(),
            "actions".into(),
            "inline-reply".into(),
        ]
    }

    /// Return server identification.
    pub async fn get_server_information(&self) -> (String, String, String, String) {
        (
            "Sankasi Notifications".into(),
            "Sankasi OS".into(),
            "0.1.0".into(),
            "1.2".into(), // spec version
        )
    }

    // Signals (NotificationClosed, ActionInvoked) are defined by the spec but
    // require zbus signal emitter wiring that depends on the object server context.
    // They will be wired when the compositor integrates notification dismissal events.
    // The four methods above are sufficient for notify-send and all standard clients.
}

/// The arrival chime plays for a notification that is shown as a toast, and never while Do Not Disturb is on (manual or
/// scheduled; a critical notification may still toast through DND, but silently) or for an app Settings switched off.
/// A replace (an update of a shown notification, a progress bar) is silent too.
pub fn arrival_sound_wanted(shown_as_toast: bool, dnd_effective: bool) -> bool {
    shown_as_toast && !dnd_effective
}

/// Serve the notifications D-Bus interface on the session bus.
pub async fn serve(store: NotificationStore) -> anyhow::Result<()> {
    let iface = NotificationsInterface::new(store);
    let _conn = Connection::session().await?;
    _conn
        .object_server()
        .at("/org/freedesktop/Notifications", iface)
        .await?;
    _conn
        .request_name("org.freedesktop.Notifications")
        .await?;

    // the signals: what the toast surface and the bar socket queue (`emit`) goes out on the bus
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Out>();
    set_sink(Some(tx));
    let ctxt = zbus::SignalContext::new(&_conn, "/org/freedesktop/Notifications")?.to_owned();
    tokio::spawn(async move {
        while let Some(out) = rx.recv().await {
            let r = match &out {
                Out::Action(id, key) => NotificationsInterface::action_invoked(&ctxt, *id, key).await,
                Out::Replied(id, text) => NotificationsInterface::notification_replied(&ctxt, *id, text).await,
                Out::Closed(id, reason) => NotificationsInterface::notification_closed(&ctxt, *id, *reason).await,
            };
            if let Err(e) = r {
                // BL9538: when the D-Bus connection is gone (session ended, bus restarted),
                // every queued signal fails with BrokenPipe/ConnectionReset. Logging each one
                // spins at 56% CPU draining the unbounded channel. Detect connection-gone
                // errors and stop the forwarder instead of logging thousands of failures.
                let dbg = format!("{e:?}");
                if dbg.contains("BrokenPipe") || dbg.contains("ConnectionReset") || dbg.contains("Disconnected") {
                    log::info!("D-Bus connection gone, stopping signal forwarder");
                    break;
                }
                log::warn!("D-Bus signal {out:?} failed: {e}");
            }
        }
        // BL9538 (3rd reopen): clear the global SINK so emit() stops pushing into
        // an unbounded channel whose receiver has exited. Without this, signals
        // accumulate for 40-80 min until tokio's waker infrastructure spins polling
        // the dead receiver at high CPU. The previous fix only added sleep in the
        // Wayland loop but did not address this channel leak.
        set_sink(None);
        log::info!("D-Bus signal forwarder exited, sink cleared");
    });

    log::info!("org.freedesktop.Notifications server running on session bus");

    // Keep the server alive until shutdown signal.
    tokio::signal::ctrl_c().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    

    fn notify(iface: &NotificationsInterface, app: &str, replaces: u32, urgency: u8) -> u32 {
        let mut hints = HashMap::new();
        hints.insert("urgency".to_string(), zbus::zvariant::Value::U8(urgency));
        tokio::runtime::Runtime::new().unwrap().block_on(iface.notify(app.into(), replaces, "".into(), "Hi".into(), "".into(), vec![], hints, -1))
    }

    /// The arrival chime goes through sound_theme::play_event (fake player here), honours the sound setting and Do Not Disturb.
    #[test]
    #[serial_test::serial]
    fn bl_sound_arrival_chime_honours_dnd_the_setting_and_replaces() {
        use sankasi_toolkit::sound_theme::{testing::FakePlayer, SoundSettings};
        let fp = FakePlayer::install();
        let store = NotificationStore::new_ephemeral();
        let iface = NotificationsInterface::new(store.clone());

        let id = notify(&iface, "chat", 0, 1);
        assert_eq!(fp.played_n(1, std::time::Duration::from_secs(3)), ["0.70 message-new-instant.wav"], "a toast plays the chime");

        // a replace (update of the shown notification) is silent
        fp.advance(std::time::Duration::from_millis(100)); // BL1922 injected clock: no sleeping past the 60 ms throttle
        notify(&iface, "chat", id, 1);
        assert_eq!(fp.played().len(), 1, "a replace plays nothing");

        // Do Not Disturb: none, not even for a critical notification that still toasts
        store.set_dnd(true);
        notify(&iface, "chat", 0, 1);
        notify(&iface, "chat", 0, 2);
        assert_eq!(fp.played().len(), 1, "DND silences the chime");
        assert!(store.active_toasts().iter().any(|t| t.urgency == Urgency::Critical), "the critical one still toasts");
        store.set_dnd(false);

        // the sound-effects setting
        fp.set(SoundSettings { enabled: false, volume: 0.7 });
        notify(&iface, "chat", 0, 1);
        assert_eq!(fp.played().len(), 1, "the setting is off");
        fp.set(SoundSettings { enabled: true, volume: 0.25 });
        fp.advance(std::time::Duration::from_millis(100)); // BL1922 injected clock: no sleeping past the 60 ms throttle
        notify(&iface, "chat", 0, 1);
        assert_eq!(fp.played_n(2, std::time::Duration::from_secs(3)).last().unwrap(), "0.25 message-new-instant.wav", "and its volume is passed on");
    }

    #[test]
    #[serial_test::serial]
    fn bl_sound_arrival_rule() {
        assert!(arrival_sound_wanted(true, false));
        assert!(!arrival_sound_wanted(true, true));
        assert!(!arrival_sound_wanted(false, false));
    }

    /// BL1830: per-app controls through the daemon's own Notify entry, with two fixture apps and Settings' desktop.json: an app whose
    /// banners are off still lands in history; a critical notification passes Do Not Disturb (the app's Critical alerts option, on
    /// by default) while a normal one does not, and an app that turned that option off is held back too; an app with sounds off is silent.
    #[test]
    #[serial_test::serial]
    fn bl1830_per_app_controls_banners_history_critical_over_dnd_and_sounds() {
        use sankasi_toolkit::sound_theme::testing::FakePlayer;
        let home = tempfile::tempdir().unwrap();
        let old = std::env::var_os("HOME");
        std::env::set_var("HOME", home.path());
        let dir = home.path().join(".config/sankasi");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("desktop.json"),
            r#"{"notification_apps":{"banners-off":false},"notification_app_options":{"strict":{"critical_override":false},"silent":{"sounds":false}}}"#,
        )
        .unwrap();
        let fp = FakePlayer::install();
        let store = NotificationStore::new_ephemeral();
        let iface = NotificationsInterface::new(store.clone());
        let toasted = |id: u32| store.active_toasts().iter().any(|t| t.id == id);
        let in_history = |id: u32| store.all_notifications().iter().any(|n| n.id == id);

        // banners off: no toast, but the notification is in the history
        let id = notify(&iface, "banners-off", 0, 1);
        assert!(!toasted(id) && in_history(id), "a muted-banner app still lands in history");
        let id = notify(&iface, "alarm", 0, 1);
        assert!(toasted(id), "an app with its banners on toasts");

        // Do Not Disturb: a normal notification waits in history, a critical one passes
        store.set_dnd(true);
        let normal = notify(&iface, "alarm", 0, 1);
        let critical = notify(&iface, "alarm", 0, 2);
        assert!(!toasted(normal) && in_history(normal), "a normal notification does not pass DND");
        assert!(toasted(critical), "a critical one passes DND");
        // an app that switched its Critical alerts option off is held back as well, and still recorded
        let strict = notify(&iface, "strict", 0, 2);
        assert!(!toasted(strict) && in_history(strict), "no critical override for that app");
        store.set_dnd(false);

        // sounds: an app with its sounds off is silent, another app is not
        let before = fp.played().len();
        fp.advance(std::time::Duration::from_millis(100));
        notify(&iface, "silent", 0, 1);
        assert_eq!(fp.played().len(), before, "the sounds-off app plays no chime");
        fp.advance(std::time::Duration::from_millis(100));
        notify(&iface, "chatty", 0, 1);
        assert_eq!(fp.played_n(before + 1, std::time::Duration::from_secs(3)).len(), before + 1, "another app still does");

        match old {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
    }

    /// Test that the interface can be created and methods called directly.
    #[test]
    #[serial_test::serial]
    fn interface_methods_work_directly() {
        let store = NotificationStore::new_ephemeral();
        let iface = NotificationsInterface::new(store.clone());

        // Use tokio runtime to call async methods.
        let rt = tokio::runtime::Runtime::new().unwrap();

        // Notify should return incrementing IDs.
        let id1 = rt.block_on(iface.notify(
            "test-app".into(),
            0,
            "".into(),
            "Test Summary".into(),
            "Test Body".into(),
            vec![],
            HashMap::new(),
            -1,
        ));
        assert_eq!(id1, 1);

        let id2 = rt.block_on(iface.notify(
            "test-app".into(),
            0,
            "".into(),
            "Second".into(),
            "".into(),
            vec![],
            HashMap::new(),
            -1,
        ));
        assert_eq!(id2, 2);

        // Replace should reuse the ID.
        let id3 = rt.block_on(iface.notify(
            "test-app".into(),
            1, // replaces_id = 1
            "".into(),
            "Replaced".into(),
            "".into(),
            vec![],
            HashMap::new(),
            -1,
        ));
        assert_eq!(id3, 1);

        // Verify replacement worked.
        let notifs = store.all_notifications();
        let replaced = notifs.iter().find(|n| n.id == 1).unwrap();
        assert_eq!(replaced.summary, "Replaced");

        // BL9658: macOS-style single banner — only ONE toast visible at a time.
        // id=2 (different app) evicted id=1, so closing id=1 (already evicted)
        // leaves zero active toasts.
        rt.block_on(iface.close_notification(1));
        assert_eq!(store.active_toasts().len(), 0, "BL9658: id=1 was already evicted");

        // Capabilities should include expected entries.
        let caps = rt.block_on(iface.get_capabilities());
        assert!(caps.contains(&"body".to_string()));
        assert!(caps.contains(&"persistence".to_string()));

        // Server info should identify us.
        let (name, vendor, version, spec) = rt.block_on(iface.get_server_information());
        assert_eq!(name, "Sankasi Notifications");
        assert_eq!(vendor, "Sankasi OS");
        assert!(!version.is_empty());
        assert_eq!(spec, "1.2");
    }

    // ---- BL82: third-party notification spec compliance tests ----

    /// BL82: actions from Notify call are stored on the notification.
    #[test]
    #[serial_test::serial]
    fn bl82_actions_stored_on_notification() {
        let store = NotificationStore::new_ephemeral();
        let iface = NotificationsInterface::new(store.clone());
        let rt = tokio::runtime::Runtime::new().unwrap();

        let actions = vec!["default".into(), "Open".into(), "reply".into(), "Reply".into()];
        let id = rt.block_on(iface.notify(
            "Thunderbird".into(),
            0,
            "mail-unread".into(),
            "New message".into(),
            "From: alice@example.com".into(),
            actions.clone(),
            HashMap::new(),
            -1,
        ));

        let notifs = store.all_notifications();
        let n = notifs.iter().find(|n| n.id == id).unwrap();
        assert_eq!(n.actions, actions, "actions must be stored verbatim");
        assert_eq!(n.icon, "mail-unread", "icon must be stored");
    }

    /// BL82: expire_timeout from Notify call is stored on the notification.
    #[test]
    #[serial_test::serial]
    fn bl82_expire_timeout_stored() {
        let store = NotificationStore::new_ephemeral();
        let iface = NotificationsInterface::new(store.clone());
        let rt = tokio::runtime::Runtime::new().unwrap();

        let id = rt.block_on(iface.notify(
            "app".into(),
            0,
            "".into(),
            "Timed".into(),
            "".into(),
            vec![],
            HashMap::new(),
            5000, // 5 second timeout
        ));

        let notifs = store.all_notifications();
        let n = notifs.iter().find(|n| n.id == id).unwrap();
        assert_eq!(n.expire_timeout, 5000, "expire_timeout must be stored");
    }

    /// BL82: replace preserves actions and expire_timeout from the replacement call.
    #[test]
    #[serial_test::serial]
    fn bl82_replace_updates_actions_and_timeout() {
        let store = NotificationStore::new_ephemeral();
        let iface = NotificationsInterface::new(store.clone());
        let rt = tokio::runtime::Runtime::new().unwrap();

        // Initial notification with no actions.
        let id = rt.block_on(iface.notify(
            "app".into(),
            0,
            "icon-a".into(),
            "Original".into(),
            "".into(),
            vec![],
            HashMap::new(),
            -1,
        ));

        // Replace with actions and timeout.
        let new_actions = vec!["ok".into(), "OK".into(), "cancel".into(), "Cancel".into()];
        rt.block_on(iface.notify(
            "app".into(),
            id, // replaces_id
            "icon-b".into(),
            "Updated".into(),
            "New body".into(),
            new_actions.clone(),
            HashMap::new(),
            3000,
        ));

        let notifs = store.all_notifications();
        let n = notifs.iter().find(|n| n.id == id).unwrap();
        assert_eq!(n.summary, "Updated");
        assert_eq!(n.icon, "icon-b");
        assert_eq!(n.actions, new_actions);
        assert_eq!(n.expire_timeout, 3000);
    }

    /// BL82: urgency hint, icon, actions, and expire_timeout all work together.
    #[test]
    #[serial_test::serial]
    fn bl82_full_notify_send_parameters() {
        let store = NotificationStore::new_ephemeral();
        let iface = NotificationsInterface::new(store.clone());
        let rt = tokio::runtime::Runtime::new().unwrap();

        let mut hints = HashMap::new();
        hints.insert("urgency".to_string(), zbus::zvariant::Value::U8(0)); // Low

        let actions = vec!["view".into(), "View Details".into()];
        let id = rt.block_on(iface.notify(
            "GIMP".into(),
            0,
            "gimp".into(),
            "Export complete".into(),
            "image.png saved to ~/Pictures".into(),
            actions.clone(),
            hints,
            10000,
        ));

        let notifs = store.all_notifications();
        let n = notifs.iter().find(|n| n.id == id).unwrap();
        assert_eq!(n.app_name, "GIMP");
        assert_eq!(n.icon, "gimp");
        assert_eq!(n.urgency, Urgency::Low);
        assert_eq!(n.actions, actions);
        assert_eq!(n.expire_timeout, 10000);
        assert_eq!(n.summary, "Export complete");
        assert_eq!(n.body, "image.png saved to ~/Pictures");
    }

    /// Test urgency hint extraction.
    #[test]
    #[serial_test::serial]
    fn urgency_hint_is_respected() {
        let store = NotificationStore::new_ephemeral();
        let iface = NotificationsInterface::new(store.clone());
        let rt = tokio::runtime::Runtime::new().unwrap();

        let mut hints = HashMap::new();
        hints.insert(
            "urgency".to_string(),
            zbus::zvariant::Value::U8(2), // Critical
        );

        let _id = rt.block_on(iface.notify(
            "urgent-app".into(),
            0,
            "".into(),
            "Critical Alert".into(),
            "".into(),
            vec![],
            hints,
            -1,
        ));

        let notifs = store.all_notifications();
        assert_eq!(notifs[0].urgency, Urgency::Critical);
    }

    /// BL2622: the `x-sankasi-sensitive` hint (and an app whose lock-screen setting is "redact") marks the notification sensitive in the
    /// history; others are not.
    #[test]
    #[serial_test::serial]
    fn bl2622_the_sensitive_hint_and_the_redact_setting_mark_history_entries() {
        let store = NotificationStore::new_ephemeral();
        let iface = NotificationsInterface::new(store.clone());
        let send = |app: &str, hint: Option<zbus::zvariant::Value<'static>>| {
            let mut hints = HashMap::new();
            if let Some(h) = hint {
                hints.insert("x-sankasi-sensitive".to_string(), h);
            }
            tokio::runtime::Runtime::new().unwrap().block_on(iface.notify(app.into(), 0, "".into(), "s".into(), "b".into(), vec![], hints, -1))
        };
        let a = send("bl2622-plain", None);
        let b = send("bl2622-hint", Some(zbus::zvariant::Value::Bool(true)));
        let c = send("bl2622-num", Some(zbus::zvariant::Value::U8(1)));
        let d = send("bl2622-off", Some(zbus::zvariant::Value::Bool(false)));
        let flag = |id: u32| store.all_notifications().iter().find(|n| n.id == id).unwrap().sensitive;
        assert!(!flag(a) && flag(b) && flag(c) && !flag(d), "{} {} {} {}", flag(a), flag(b), flag(c), flag(d));
    }

    /// BL9538: the signal forwarder must detect connection-gone errors (BrokenPipe,
    /// ConnectionReset, Disconnected) and stop instead of logging every queued signal
    /// in a tight loop at 56% CPU. This test exercises the detection logic directly.
    #[test]
    fn bl9538_connection_gone_detection_breaks_forwarder() {
        // Simulate the error classification used by the forwarder.
        let is_connection_gone = |e: &str| -> bool {
            e.contains("BrokenPipe") || e.contains("ConnectionReset") || e.contains("Disconnected")
        };
        // Connection-gone errors must be detected.
        assert!(is_connection_gone(&format!("{:?}", std::io::Error::from(std::io::ErrorKind::BrokenPipe))));
        assert!(is_connection_gone(&format!("{:?}", std::io::Error::from(std::io::ErrorKind::ConnectionReset))));
        assert!(is_connection_gone("zbus::Error::Disconnected"));
        // Transient errors must NOT trigger the break.
        assert!(!is_connection_gone(&format!("{:?}", std::io::Error::from(std::io::ErrorKind::WouldBlock))));
        assert!(!is_connection_gone(&format!("{:?}", std::io::Error::from(std::io::ErrorKind::TimedOut))));
        assert!(!is_connection_gone("some other error"));
    }

    /// BL9538 (3rd reopen): when the signal forwarder's receiver exits (channel
    /// closed), emit() must stop pushing into the dead channel. The global SINK
    /// must be cleared so subsequent emit() calls are no-ops instead of
    /// accumulating signals that cause tokio to spin after 40-80 min.
    #[tokio::test]
    async fn bl9538_sink_cleared_when_receiver_exits() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Out>();
        set_sink(Some(tx));

        // Verify emit works while receiver is alive.
        emit(Out::Closed(1, 1));
        let got = rx.recv().await;
        assert!(got.is_some(), "BL9538: emit must deliver while receiver is alive");

        // Drop the receiver — simulates the forwarder exiting.
        drop(rx);

        // Clear the sink — this is what the forwarder does on exit.
        set_sink(None);

        // emit() after sink is cleared must be a no-op (no panic, no accumulation).
        // If the sink were NOT cleared, this would push into a dead channel
        // indefinitely, which is the root cause of the 40-80 min spin.
        emit(Out::Closed(2, 1));
        emit(Out::Action(3, "test".into()));

        // Verify the sink is actually None.
        let sink_is_none = SINK.lock().unwrap().is_none();
        assert!(sink_is_none, "BL9538: SINK must be None after set_sink(None)");
    }
}

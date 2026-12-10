//! The reminders on the session's notification service (org.freedesktop.Notifications), and the Snooze 15 min action coming back.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_calendar::reminders::{self, Engine, Notification, Notifier, Reminder};
use sankasi_calendar::Store;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

/// The notifications this process posted that can be snoozed: id -> the reminder.
type Posted = Arc<Mutex<Vec<(u32, Reminder)>>>;

pub struct Dbus {
    posted: Posted,
}

impl Dbus {
    pub fn new() -> Dbus {
        Dbus { posted: Posted::default() }
    }
}

/// BL3463 (superseded: the notification daemon decides, for the manual switch AND the schedule; the reminder is still posted, so it is in the
/// notification centre, but it does not wake the screen or toast): kept for the callers that read the manual switch.
/// Returns true when notifications should be silenced.
pub fn is_dnd() -> bool {
    let home = match std::env::var_os("HOME") {
        Some(h) => std::path::PathBuf::from(h),
        None => return false,
    };
    let path = home.join(".config").join("sankasi").join("desktop.json");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return false,
    };
    let v: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => return false,
    };
    v.get("do_not_disturb").and_then(|b| b.as_bool()).unwrap_or(false)
}

/// The hints of a reminder: whose it is, and (BL3463) that it asks to wake the display. The notification daemon honours the second unless Do Not
/// Disturb is on (the switch or the schedule), so the screen is woken for a reminder only when it would be shown.
pub fn reminder_hints() -> HashMap<&'static str, Value<'static>> {
    let mut hints: HashMap<&str, Value> = HashMap::new();
    hints.insert("desktop-entry", Value::from("sankasi-calendar"));
    hints.insert("x-sankasi-wake-display", Value::from(true));
    hints
}

impl Notifier for Dbus {
    fn notify(&mut self, n: &Notification, r: &Reminder) -> Result<(), String> {
        let conn = Connection::session().map_err(|e| e.to_string())?;
        let proxy = Proxy::new(&conn, SERVICE, PATH, SERVICE).map_err(|e| e.to_string())?;
        let mut actions: Vec<&str> = Vec::new();
        for (key, label) in &n.actions {
            actions.push(key);
            actions.push(label);
        }
        let hints = reminder_hints();
        let id: u32 = proxy.call("Notify", &("Calendar", 0u32, "x-office-calendar", n.summary.as_str(), n.body.as_str(), actions, hints, 15000i32)).map_err(|e| e.to_string())?;
        self.posted.lock().unwrap_or_else(|e| e.into_inner()).push((id, r.clone()));
        Ok(())
    }
}

/// Run every 15 s, and turn a click on Snooze into a snoozed reminder.
pub fn daemon() {
    let state = Engine::default_path();
    let engine = Arc::new(Mutex::new(Engine::load(&state)));
    let mut n = Dbus::new();
    let (posted, eng) = (n.posted.clone(), engine.clone());
    let state_for_listener = state.clone();
    let _ = std::thread::Builder::new().name("calendar-snooze".into()).spawn(move || {
        let Ok(conn) = Connection::session() else { return };
        let Ok(proxy) = Proxy::new(&conn, SERVICE, PATH, SERVICE) else { return };
        let Ok(signals) = proxy.receive_signal("ActionInvoked") else { return };
        for msg in signals {
            let Ok((id, action)) = msg.body().deserialize::<(u32, String)>() else { continue };
            if action != "snooze" {
                continue;
            }
            let found = posted.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(i, _)| *i == id).map(|(_, r)| r.clone());
            if let Some(r) = found {
                let mut e = eng.lock().unwrap_or_else(|e| e.into_inner());
                e.snooze(&r, chrono::Local::now().naive_local());
                let _ = e.save(&state_for_listener);
            }
        }
    });
    loop {
        let store = Store::load(&Store::default_path());
        {
            let mut e = engine.lock().unwrap_or_else(|e| e.into_inner());
            reminders::run(&mut e, &store, chrono::Local::now().naive_local(), &mut n, &state);
        }
        std::thread::sleep(std::time::Duration::from_secs(15));
    }
}

#[cfg(test)]
mod bl3463_tests {
    use super::reminder_hints;
    use zbus::zvariant::Value;

    /// BL3463: a reminder names its app and asks the notification daemon to wake the display; the daemon (which owns Do Not Disturb, the
    /// switch and the schedule) wakes it only when the reminder would be shown.
    #[test]
    fn a_reminder_names_its_app_and_asks_to_wake_the_display() {
        let h = reminder_hints();
        assert_eq!(h.get("x-sankasi-wake-display"), Some(&Value::from(true)));
        assert_eq!(h.get("desktop-entry"), Some(&Value::from("sankasi-calendar")));
    }
}

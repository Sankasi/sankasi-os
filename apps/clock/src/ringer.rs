//! The real ringer: the compositor's wake-screen trigger, the alert sound, and a notification on the session's service with Snooze and
//! Dismiss; `wait_for_answer` keeps the process for a minute to hear which was clicked.

use chrono::Timelike;
use sankasi_clock::alarms::{Alarms, Ring, Ringer};
use std::collections::HashMap;
use std::path::Path;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

pub struct System {
    id: u32,
}

impl System {
    pub fn new(id: u32) -> System {
        System { id }
    }
}

impl Ringer for System {
    fn wake_screen(&mut self) -> Result<(), String> {
        let dir = std::env::var_os("XDG_RUNTIME_DIR").ok_or("no XDG_RUNTIME_DIR")?;
        let d = Path::new(&dir).join("sankasi");
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        std::fs::write(d.join("wake-screen"), "").map_err(|e| format!("could not ask the compositor to wake the screen: {e}"))
    }

    fn play_tone(&mut self, tone: &str) -> Result<(), String> {
        if sankasi_sound::play_alert(&tone.to_lowercase()) || sankasi_sound::play_alert("bell") { Ok(()) } else { Err("no sound played (muted or no player)".into()) }
    }

    fn show(&mut self, r: &Ring) -> Result<(), String> {
        let conn = Connection::session().map_err(|e| e.to_string())?;
        let proxy = Proxy::new(&conn, SERVICE, PATH, SERVICE).map_err(|e| e.to_string())?;
        let title = if r.label.is_empty() { "Alarm".to_string() } else { r.label.clone() };
        // BL5175: shared 12/24-hour formatter (default 12-hour per owner preference).
 let body = sankasi_ui::time_format::format_time_from_parts(r.at.hour(), r.at.minute());
        let actions = vec!["snooze", "Snooze", "dismiss", "Dismiss"];
        let mut hints: HashMap<&str, Value> = HashMap::new();
        hints.insert("desktop-entry", Value::from("sankasi-clock"));
        hints.insert("urgency", Value::from(2u8));
        // BL3462: the alarm card comes in over the `slow` token (360 ms), not the toast's default
        hints.insert("x-sankasi-enter-ms", Value::from(sankasi_clock::alarms::ALARM_NOTIFICATION_ENTER_MS));
        let _: u32 = proxy.call("Notify", &("Clock", self.id, "alarm-clock", title.as_str(), body.as_str(), actions, hints, 0i32)).map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// Wait up to a minute for Snooze or Dismiss; 0 when answered or after the minute.
pub fn wait_for_answer(id: u32, at: chrono::NaiveDateTime, state: &Path) -> i32 {
    let Ok(conn) = Connection::session() else { return 0 };
    let Ok(proxy) = Proxy::new(&conn, SERVICE, PATH, SERVICE) else { return 0 };
    let Ok(signals) = proxy.receive_signal("ActionInvoked") else { return 0 };
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::spawn(move || {
        for msg in signals {
            if let Ok((_n, action)) = msg.body().deserialize::<(u32, String)>() {
                let _ = tx.send(action);
            }
        }
    });
    match rx.recv_timeout(std::time::Duration::from_secs(60)).as_deref() {
        Ok("snooze") => {
            let (_, args) = match super::snooze_alarm(state, id, chrono::Local::now().naive_local()) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("sankasi-clock: {e}");
                    return 1;
                }
            };
            let _ = std::process::Command::new("systemd-run").args(&args).status();
        }
        Ok("dismiss") => {
            let mut a = Alarms::load(state);
            a.dismiss(id, at);
            let _ = a.save(state);
        }
        _ => {}
    }
    0
}

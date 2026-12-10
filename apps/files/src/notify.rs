//! BL1848: desktop notifications from Files, over the session bus (org.freedesktop.Notifications): "Safe to remove" after an
//! eject, and "Open in Files" when a drive is plugged in. A click on the Open in Files notification comes back as an
//! ActionInvoked signal; `spawn_action_listener` turns it into a provider event so the window opens that drive.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

/// Notifications this process posted that carry an "Open in Files" action: id -> the drive's mount point.
static OPENABLE: Mutex<Vec<(u32, PathBuf)>> = Mutex::new(Vec::new());

#[cfg(test)]
thread_local! {
    /// A test points the notifier at its private bus.
    pub(crate) static BUS_ADDRESS: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

fn connect() -> Result<Connection, String> {
    #[cfg(test)]
    {
        if let Some(addr) = BUS_ADDRESS.with(|a| a.borrow().clone()) {
            return zbus::blocking::connection::Builder::address(addr.as_str()).and_then(|b| b.build()).map_err(|e| e.to_string());
        }
    }
    Connection::session().map_err(|e| e.to_string())
}

/// Post one notification. `open` makes it offer "Open in Files" for that folder. Returns the id the service gave it.
pub fn post(summary: &str, body: &str, icon: &str, open: Option<&Path>) -> Result<u32, String> {
    post_labelled(summary, body, icon, open, "Open in Files", 8000)
}

/// `post` with its own label on the action ("Open Folder" on the archive toast: BL2634).
pub fn post_labelled(summary: &str, body: &str, icon: &str, open: Option<&Path>, action_label: &str, timeout_ms: i32) -> Result<u32, String> {
    let conn = connect()?;
    let proxy = Proxy::new(&conn, SERVICE, PATH, SERVICE).map_err(|e| e.to_string())?;
    let actions: Vec<&str> = if open.is_some() { vec!["default", action_label] } else { vec![] };
    let mut hints: HashMap<&str, Value> = HashMap::new();
    hints.insert("desktop-entry", Value::from("sankasi-files"));
    if let Some(p) = open {
        hints.insert("x-sankasi-open", Value::from(p.to_string_lossy().to_string()));
    }
    let id: u32 = proxy.call("Notify", &("Files", 0u32, icon, summary, body, actions, hints, timeout_ms)).map_err(|e| e.to_string())?;
    if let Some(p) = open {
        OPENABLE.lock().unwrap_or_else(|e| e.into_inner()).push((id, p.to_path_buf()));
    }
    Ok(id)
}

/// Notifications that carry an Eject action: id -> the mount point to eject.
static EJECTABLE: Mutex<Vec<(u32, PathBuf)>> = Mutex::new(Vec::new());

/// BL2574: where a drive is mounted: `/run/media/$USER/<label>` (what udisks gives a removable volume).
pub fn media_mount_path(user: &str, label: &str) -> PathBuf {
    Path::new("/run/media").join(user).join(label)
}

/// BL2574 (docs/design/audio-usb-devices.md): post or change (`replaces` > 0) a USB drive's card. `kind` is the card state, the sender's
/// hints say how to draw it (progress, the path under the title, Eject out of reach) and the notification service does the rest.
#[allow(clippy::too_many_arguments)]
pub fn post_card(replaces: u32, summary: &str, body: &str, actions: &[&str], kind: &str, path: &str, progress: Option<u8>, eject_disabled: bool, expire_ms: i32) -> Result<u32, String> {
    let conn = connect()?;
    let proxy = Proxy::new(&conn, SERVICE, PATH, SERVICE).map_err(|e| e.to_string())?;
    let mut hints: HashMap<&str, Value> = HashMap::new();
    hints.insert("desktop-entry", Value::from("sankasi-files"));
    hints.insert("x-sankasi-card", Value::from(kind.to_string()));
    if !path.is_empty() {
        hints.insert("x-sankasi-path", Value::from(path.to_string()));
        hints.insert("x-sankasi-open", Value::from(path.to_string()));
    }
    if let Some(p) = progress {
        hints.insert("value", Value::from(p.min(100) as i32));
    }
    if eject_disabled {
        hints.insert("x-sankasi-eject-disabled", Value::from(true));
    }
    let actions: Vec<&str> = actions.to_vec();
    proxy.call("Notify", &("Files", replaces, "drive-removable-media", summary, body, actions, hints, expire_ms)).map_err(|e| e.to_string())
}

/// A drive was mounted: "USB Drive Mounted", its mount point under the title, and Open and Eject.
pub fn mounted(label: &str, mount: &Path) -> Result<u32, String> {
    let _ = label;
    let path = mount.to_string_lossy().to_string();
    let id = post_card(0, "USB Drive Mounted", &path, &["default", "Open", "open", "Open", "eject", "Eject"], "usb-mounted", &path, None, false, 8000)?;
    OPENABLE.lock().unwrap_or_else(|e| e.into_inner()).push((id, mount.to_path_buf()));
    EJECTABLE.lock().unwrap_or_else(|e| e.into_inner()).push((id, mount.to_path_buf()));
    Ok(id)
}

/// A drive was plugged in: the same card (kept under its old name for the callers that announce a new drive).
pub fn drive_plugged_in(label: &str, mount: &Path) -> Result<u32, String> {
    mounted(label, mount)
}

/// The eject is waiting on writes: the card (`id`, or a new one) becomes "Writing\u{2026} do not remove", Eject out of reach; `progress` is the
/// percentage when the filesystem reports one, else it is the spinner.
pub fn writing(id: Option<u32>, progress: Option<u8>) -> Result<u32, String> {
    post_card(id.unwrap_or(0), "Writing\u{2026} do not remove", "", &[], "usb-writing", "", progress, true, 0)
}

/// Unmounted and flushed: the card becomes "Safe to Remove" and goes by itself after 3 seconds.
pub fn safe_card(id: Option<u32>) -> Result<u32, String> {
    post_card(id.unwrap_or(0), "Safe to Remove", "You can unplug the USB drive.", &[], "usb-safe", "", None, false, 3000)
}

/// Which mount point the notification `id` asked to eject, when `action` is "eject".
pub fn eject_target(id: u32, action: &str) -> Option<PathBuf> {
    if action != "eject" {
        return None;
    }
    EJECTABLE.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(i, _)| *i == id).map(|(_, p)| p.clone())
}

/// BL2463: permission denied toast with a polkit retry action.
/// Posts "Permission denied — try running as administrator" with a "Retry as administrator" action
/// that triggers pkexec for the given command when clicked.
pub fn permission_denied_with_retry(command: &str) -> Result<u32, String> {
    let conn = connect()?;
    let proxy = Proxy::new(&conn, SERVICE, PATH, SERVICE).map_err(|e| e.to_string())?;
    let actions: Vec<&str> = vec!["retry-admin", "Retry as administrator"];
    let mut hints: HashMap<&str, Value> = HashMap::new();
    hints.insert("desktop-entry", Value::from("sankasi-files"));
    hints.insert("x-sankasi-retry-command", Value::from(command.to_string()));
    let id: u32 = proxy.call("Notify", &(
        "Files", 0u32, "dialog-error",
        "Permission denied",
        "Permission denied - try running as administrator.",
        actions, hints, 12000i32,
    )).map_err(|e| e.to_string())?;
    // Store the retry command so the action listener can invoke it.
    RETRY_COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).push((id, command.to_string()));
    Ok(id)
}

/// Notifications this process posted that carry a "Retry as administrator" action: id -> the command to re-run via pkexec.
pub static RETRY_COMMANDS: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());

/// Which command the notification with this id and "retry-admin" action asked to re-run.
pub fn retry_command(id: u32, action: &str) -> Option<String> {
    if action != "retry-admin" { return None; }
    RETRY_COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(i, _)| *i == id).map(|(_, cmd)| cmd.clone())
}

/// Which folder the notification with this id and action asked to open.
pub fn open_target(id: u32, action: &str) -> Option<PathBuf> {
    if action != "default" && action != "open" {
        return None;
    }
    OPENABLE.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(i, _)| *i == id).map(|(_, p)| p.clone())
}

/// Listen for clicks on our "Open in Files" notifications and report them as provider events.
pub fn spawn_action_listener(sink: crate::provider_events::EventSink) {
    let _ = std::thread::Builder::new().name("files-notify-actions".into()).spawn(move || {
        let Ok(conn) = Connection::session() else { return };
        let Ok(proxy) = Proxy::new(&conn, SERVICE, PATH, SERVICE) else { return };
        let Ok(signals) = proxy.receive_signal("ActionInvoked") else { return };
        for msg in signals {
            if let Ok((id, action)) = msg.body().deserialize::<(u32, String)>() {
                if let Some(path) = open_target(id, &action) {
                    sink.emit(crate::provider_events::ProviderEvent::OpenLocation(path));
                } else if let Some(mount) = eject_target(id, &action) {
                    sink.emit(crate::provider_events::ProviderEvent::EjectLocation { mount, card: id });
                }
            }
        }
    });
}

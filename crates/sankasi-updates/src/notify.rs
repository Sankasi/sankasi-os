//! Post a notification to the session's notification service over D-Bus: the standard `org.freedesktop.Notifications.Notify`, with actions.
//! (An earlier version wrote a JSON message to the notification daemon's bar socket, which only understands the bar's requests: the
//! notification never reached the toast. The portal's notifications and every other app already use this call.)

use std::collections::HashMap;
use std::io;
use std::time::Duration;
use zbus::zvariant::Value;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const CALL_TIMEOUT: Duration = Duration::from_secs(3);

/// The `actions` argument of Notify: key and label, flattened.
pub fn flat_actions<'a>(actions: &[(&'a str, &'a str)]) -> Vec<&'a str> {
    actions.iter().flat_map(|(k, l)| [*k, *l]).collect()
}

/// Everything of one Notify call.
pub struct Note<'a> {
    pub app: &'a str,
    pub icon: &'a str,
    pub summary: &'a str,
    pub body: &'a str,
    pub actions: &'a [(&'a str, &'a str)],
    /// Milliseconds; -1: the service's default, which keeps it until dismissed.
    pub expire_ms: i32,
    /// The `update-count` hint, for the update checker's notification.
    pub update_count: Option<u32>,
}

/// Send it and return the id the service gave it. A service that is not there, or does not answer in three seconds, is an error.
pub fn notify(note: &Note) -> io::Result<u32> {
    let owned = (
        note.app.to_string(),
        note.icon.to_string(),
        note.summary.to_string(),
        note.body.to_string(),
        flat_actions(note.actions).into_iter().map(String::from).collect::<Vec<_>>(),
        note.expire_ms,
        note.update_count,
    );
    // its own thread and runtime: callers are plain threads, or already inside a runtime
    std::thread::spawn(move || -> io::Result<u32> {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        rt.block_on(async move {
            let (app, icon, summary, body, actions, expire_ms, update_count) = owned;
            let call = async {
                let conn = zbus::Connection::session().await?;
                let mut hints: HashMap<&str, Value<'_>> = HashMap::from([("urgency", Value::U8(1)), ("transient", Value::Bool(false))]);
                if let Some(n) = update_count {
                    hints.insert("update-count", Value::U32(n));
                }
                let proxy = zbus::Proxy::new(&conn, SERVICE, PATH, SERVICE).await?;
                proxy.call::<_, _, u32>("Notify", &(app, 0u32, icon, summary, body, actions, hints, expire_ms)).await
            };
            match tokio::time::timeout(CALL_TIMEOUT, call).await {
                Ok(Ok(id)) => Ok(id),
                Ok(Err(e)) => Err(io::Error::other(e.to_string())),
                Err(_) => Err(io::Error::new(io::ErrorKind::TimedOut, "the notification service did not answer")),
            }
        })
    })
    .join()
    .map_err(|_| io::Error::other("the notification thread panicked"))?
}

/// Send it and wait for the service's answer.
pub fn post(app: &str, icon: &str, summary: &str, body: &str, actions: &[(&str, &str)]) -> io::Result<()> {
    post_with_timeout(app, icon, summary, body, actions, -1)
}

/// [`post`] with an expire timeout in milliseconds: a brief toast.
pub fn post_with_timeout(app: &str, icon: &str, summary: &str, body: &str, actions: &[(&str, &str)], expire_ms: i32) -> io::Result<()> {
    notify(&Note { app, icon, summary, body, actions, expire_ms, update_count: None }).map(|_| ())
}

/// BL3171: card kind for update-download progress notifications.
pub const CARD_UPDATE_DOWNLOAD: &str = "update-download";

/// BL3171: post or update a download-progress notification card. The notification
/// daemon replaces the existing card when called with the same `replace_id` (0 to
/// create a new one; subsequent calls pass the returned id). The card uses the
/// system-errors.md §3 container style: `surface.popover` material, blur 18 px,
/// e2 elevation, with a 4 px progress bar (`border` track, `accent` fill, pill
/// radius) and a right-aligned percentage label.
///
/// Returns the notification id for subsequent updates, or an error when the
/// session bus is unavailable.
pub fn post_download_progress(
    replace_id: u32,
    percent: u8,
    package_count: u32,
    downloaded_bytes: u64,
    total_bytes: u64,
) -> io::Result<u32> {
    let pct = percent.min(100);
    let body = if total_bytes > 0 {
        format!(
            "{} / {} · {} package{}",
            format_bytes(downloaded_bytes),
            format_bytes(total_bytes),
            package_count,
            if package_count == 1 { "" } else { "s" }
        )
    } else {
        format!(
            "{}% · {} package{}",
            pct,
            package_count,
            if package_count == 1 { "" } else { "s" }
        )
    };
    let owned = (
        "Sankasi Store".to_string(),
        "system-software-update".to_string(),
        "Downloading updates".to_string(),
        body,
        Vec::<String>::new(),
        -1i32,
        replace_id,
        pct,
    );
    std::thread::spawn(move || -> io::Result<u32> {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        rt.block_on(async move {
            let (app, icon, summary, body, actions, expire_ms, replace_id, pct) = owned;
            let call = async {
                let conn = zbus::Connection::session().await?;
                let mut hints: HashMap<&str, Value<'_>> = HashMap::from([
                    ("urgency", Value::U8(1)),
                    ("transient", Value::Bool(false)),
                    ("x-sankasi-card", Value::Str(CARD_UPDATE_DOWNLOAD.into())),
                    ("value", Value::I32(pct as i32)),
                ]);
                let proxy = zbus::Proxy::new(&conn, SERVICE, PATH, SERVICE).await?;
                proxy
                    .call::<_, _, u32>(
                        "Notify",
                        &(app, replace_id, icon, summary, body, actions, hints, expire_ms),
                    )
                    .await
            };
            match tokio::time::timeout(CALL_TIMEOUT, call).await {
                Ok(Ok(id)) => Ok(id),
                Ok(Err(e)) => Err(io::Error::other(e.to_string())),
                Err(_) => Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the notification service did not answer",
                )),
            }
        })
    })
    .join()
    .map_err(|_| io::Error::other("the notification thread panicked"))?
}

/// Format byte counts for the download progress body text.
pub fn format_bytes(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = KIB * 1024;
    const GIB: u64 = MIB * 1024;
    if bytes >= GIB {
        format!("{:.1} GiB", bytes as f64 / GIB as f64)
    } else if bytes >= MIB {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    } else if bytes >= KIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else {
        format!("{} B", bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_are_sent_as_key_label_pairs() {
        assert_eq!(flat_actions(&[("restart-now", "Restart"), ("k", "L")]), ["restart-now", "Restart", "k", "L"]);
    }

    #[test]
    fn a_missing_session_bus_is_an_error_not_a_hang() {
        // (no process-wide environment is changed: the bus address is read by the call's own thread, so run it in a child)
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "notify::tests::child_posts_without_a_bus", "--nocapture", "--test-threads=1"])
            .env("SANKASI_NOTIFY_CHILD", "1")
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/bus")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    }

    #[test]
    fn child_posts_without_a_bus() {
        if std::env::var("SANKASI_NOTIFY_CHILD").is_err() {
            return;
        }
        let start = std::time::Instant::now();
        assert!(post("a", "i", "Hello", "b", &[("k", "L")]).is_err());
        assert!(start.elapsed() < Duration::from_secs(4));
    }
}

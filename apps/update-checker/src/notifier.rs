//! Notification poster for update availability.
//!
//! Posts through the session's notification service (`org.freedesktop.Notifications.Notify` on D-Bus, see
//! `sankasi_updates::notify`). The notification opens the Store Updates tab when its action is used.

/// Post an "updates available" notification. Returns Ok when the service took it.
pub fn post_update_notification(summary: &str, body: &str, count: usize) -> anyhow::Result<()> {
    let id = sankasi_updates::notify::notify(&sankasi_updates::notify::Note {
        app: "Sankasi Update Checker",
        icon: "system-software-update",
        summary,
        body,
        // BL3468: Update All and View, gone by itself after 10 s
        actions: &sankasi_updates::notification_action::ACTIONS,
        expire_ms: sankasi_updates::notification_action::AUTO_DISMISS_MS,
        update_count: Some(count as u32),
    })?;
    log::info!("Update notification posted: {} (count={}, id={})", summary, count, id);
    // the checker is a short-lived timer job: a detached copy of it waits for the buttons (10 s at most) and acts
    if std::env::var("SANKASI_ACTIONS").map_or(true, |v| v != "0") {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).args(["--await-action", &id.to_string()]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
        }
    }
    Ok(())
}

/// BL2834: post a "restart required" notification with three action buttons:
/// "Restart now", "Schedule" and "Later". The notification stays until dismissed.
pub fn post_restart_required_notification() -> anyhow::Result<()> {
    let id = sankasi_updates::notify::notify(&sankasi_updates::notify::Note {
        app: "Sankasi Update Checker",
        icon: "system-reboot",
        summary: "Restart required",
        body: "Updates were installed that need a restart to take effect.",
        actions: &[
            ("restart-now", "Restart now"),
            ("schedule-restart", "Schedule"),
            ("later", "Later"),
        ],
        expire_ms: -1,
        update_count: None,
    })?;
    log::info!("Restart-required notification posted (id={})", id);
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn child_post_fails_gracefully_when_there_is_no_session_bus() {
        // the bus address is read from the environment of the process: a child with its own, so no test changes this one's
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "notifier::tests::child_posts", "--nocapture", "--test-threads=1"])
            .env("SANKASI_NOTIFIER_CHILD", "1")
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/bus")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    }

    #[test]
    fn child_posts() {
        if std::env::var("SANKASI_NOTIFIER_CHILD").is_err() {
            return;
        }
        assert!(super::post_update_notification("test", "body", 1).is_err(), "no bus: an error, not a panic");
    }
}

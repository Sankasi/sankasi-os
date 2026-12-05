//! BL2306: Real notification protocol behaviour over D-Bus.
//!
//! A session test with the real sankasi-notifications daemon on a private
//! session bus verifies the freedesktop notification protocol contract:
//!
//! 1. replaces_id updates a toast in place — the same ID is returned and
//!    the bar socket shows the updated summary/body/actions.
//! 2. expire_timeout is honoured — a toast with a short timeout disappears
//!    from GetToasts after the timeout elapses.
//! 3. Critical urgency never auto-dismisses — a critical toast with
//!    expire_timeout=-1 stays in GetToasts indefinitely.
//! 4. CloseNotification removes the toast from GetToasts.
//! 5. Actions are stored and visible through the bar socket.

use std::collections::HashMap;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Spawn a private dbus-daemon and return (address, child handle).
fn spawn_private_bus() -> (String, Child) {
    let mut child = Command::new("dbus-daemon")
        .args(["--session", "--print-address", "--fork"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn dbus-daemon");

    let mut buf = Vec::new();
    child.stdout.as_mut().unwrap().read_to_end(&mut buf).unwrap();
    let addr = String::from_utf8_lossy(&buf).trim().to_string();
    assert!(!addr.is_empty(), "dbus-daemon did not print an address");
    (addr, child)
}

/// Private HOME, runtime dir and bar socket for one daemon instance.
fn private_env_with_dir() -> (Vec<(&'static str, String)>, std::path::PathBuf) {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "bl2306-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let env = vec![
        ("HOME", dir.to_string_lossy().into_owned()),
        ("XDG_CONFIG_HOME", dir.join(".config").to_string_lossy().into_owned()),
        ("XDG_RUNTIME_DIR", dir.to_string_lossy().into_owned()),
        (
            "SANKASI_NOTIFICATIONS_SOCKET",
            dir.join("bar.sock").to_string_lossy().into_owned(),
        ),
        ("WAYLAND_DISPLAY", "no-such-display".to_string()),
    ];
    (env, dir)
}

/// Run an async block on a tokio runtime, connecting to the given bus address.
fn run_on_bus<F, Fut, T>(addr: &str, f: F) -> T
where
    F: FnOnce(zbus::Connection) -> Fut,
    Fut: std::future::Future<Output = T>,
{
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let bus_addr: zbus::Address = addr.parse().unwrap();
        let conn = zbus::connection::Builder::address(bus_addr)
            .unwrap()
            .build()
            .await
            .unwrap();

        // Wait up to 5s for the Notifications service to appear.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let probe = conn
                .call_method(
                    Some("org.freedesktop.Notifications"),
                    "/org/freedesktop/Notifications",
                    Some("org.freedesktop.Notifications"),
                    "GetServerInformation",
                    &(),
                )
                .await;
            if probe.is_ok() {
                break;
            }
            if Instant::now() >= deadline {
                panic!("org.freedesktop.Notifications did not appear on bus within 5s");
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        f(conn).await
    })
}

/// Call Notify on the real daemon over D-Bus (async — must be called inside run_on_bus).
async fn notify(
    conn: &zbus::Connection,
    app: &str,
    replaces_id: u32,
    summary: &str,
    body: &str,
    actions: &[&str],
    hints: &HashMap<String, zbus::zvariant::Value<'_>>,
    expire_timeout: i32,
) -> u32 {
    let action_vec: Vec<String> = actions.iter().map(|s| s.to_string()).collect();
    conn.call_method(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        Some("org.freedesktop.Notifications"),
        "Notify",
        &(app, replaces_id, "", summary, body, action_vec, hints, expire_timeout),
    )
    .await
    .unwrap()
    .body()
    .deserialize()
    .unwrap()
}

/// Call CloseNotification on the real daemon over D-Bus (async).
async fn close_notification(conn: &zbus::Connection, id: u32) {
    let _: () = conn
        .call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "CloseNotification",
            &(id,),
        )
        .await
        .unwrap()
        .body()
        .deserialize()
        .unwrap();
}

/// One request to the bar socket and the whole answer.
fn bar_request(sock: &std::path::Path, req: &str) -> serde_json::Value {
    use std::io::Write;
    let mut s = std::os::unix::net::UnixStream::connect(sock).expect("bar socket");
    s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    s.write_all(req.as_bytes()).unwrap();
    let mut buf = Vec::new();
    let _ = s.read_to_end(&mut buf);
    serde_json::from_slice(&buf).unwrap_or(serde_json::Value::Null)
}

/// Get active toasts from the bar socket.
fn get_toasts(sock: &std::path::Path) -> Vec<serde_json::Value> {
    let resp = bar_request(sock, "\"GetToasts\"");
    resp["Toasts"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// Get all notifications from the bar socket.
fn get_notifications(sock: &std::path::Path) -> Vec<serde_json::Value> {
    let resp = bar_request(sock, "\"GetNotifications\"");
    resp["Notifications"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// Check if a toast with the given ID is present in GetToasts (format: [[id, paused], ...]).
fn has_toast(toasts: &[serde_json::Value], id: u32) -> bool {
    toasts.iter().any(|t| {
        // Each toast is [id, paused] — check first element.
        t.as_array()
            .and_then(|a| a.first())
            .and_then(|v| v.as_u64())
            == Some(id as u64)
    })
}

/// Find a notification by ID in the GetNotifications response.
fn find_notification(notifs: &[serde_json::Value], id: u32) -> Option<&serde_json::Value> {
    notifs.iter().find(|n| n["id"].as_u64() == Some(id as u64))
}

// ---- BL2306 tests ---------------------------------------------------------------------------

/// replaces_id updates a toast in place: the same ID is returned, and the
/// bar socket shows the updated summary, body and actions — not a new entry.
#[test]
fn bl2306_replaces_id_updates_toast_in_place() {
    let (addr, _bus) = spawn_private_bus();
    let (env, dir) = private_env_with_dir();
    let sock = dir.join("bar.sock");

    let mut daemon = Command::new(env!("CARGO_BIN_EXE_sankasi-notifications"))
        .env("DBUS_SESSION_BUS_ADDRESS", &addr)
        .envs(env)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn sankasi-notifications");
    std::thread::sleep(Duration::from_millis(500));

    run_on_bus(&addr, |conn| async move {
        // Send initial notification with actions.
        let id = notify(
            &conn,
            "test-app",
            0,
            "Original Summary",
            "Original Body",
            &["action1", "Action One", "action2", "Action Two"],
            &HashMap::new(),
            -1,
        )
        .await;
        assert!(id > 0, "Notify returned valid ID");

        // Verify initial state via bar socket: toast is present, history has correct content.
        let toasts = get_toasts(&sock);
        assert!(has_toast(&toasts, id), "toast appears in GetToasts");
        let notifs = get_notifications(&sock);
        let notif = find_notification(&notifs, id).expect("notification in history");
        assert_eq!(notif["summary"].as_str(), Some("Original Summary"));
        assert_eq!(notif["body"].as_str(), Some("Original Body"));

        // Replace with same ID — must return the same ID.
        let id2 = notify(
            &conn,
            "test-app",
            id,
            "Updated Summary",
            "Updated Body",
            &["action3", "Action Three"],
            &HashMap::new(),
            -1,
        )
        .await;
        assert_eq!(
            id2, id,
            "BL2306: replaces_id must return the same ID, got {} vs {}",
            id2, id
        );

        // Give the daemon a moment to process the replacement.
        tokio::time::sleep(Duration::from_millis(100)).await;

        // The bar socket must show the toast is still present (not duplicated).
        let toasts = get_toasts(&sock);
        assert!(
            has_toast(&toasts, id),
            "BL2306: replaced toast still in GetToasts"
        );
        let count = toasts
            .iter()
            .filter(|t| {
                t.as_array()
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_u64())
                    == Some(id as u64)
            })
            .count();
        assert_eq!(
            count, 1,
            "BL2306: replaces_id must not create a duplicate toast"
        );

        // The history also shows the updated content.
        let notifs = get_notifications(&sock);
        let notif = find_notification(&notifs, id).expect("notification in history");
        assert_eq!(notif["summary"].as_str(), Some("Updated Summary"));
        assert_eq!(notif["body"].as_str(), Some("Updated Body"));
    });

    let _ = daemon.kill();
    let _ = daemon.wait();
}

/// expire_timeout is honoured: a toast with a short timeout disappears
/// from GetToasts after the timeout elapses.
#[test]
fn bl2306_expire_timeout_causes_auto_dismiss() {
    let (addr, _bus) = spawn_private_bus();
    let (env, dir) = private_env_with_dir();
    let sock = dir.join("bar.sock");

    let mut daemon = Command::new(env!("CARGO_BIN_EXE_sankasi-notifications"))
        .env("DBUS_SESSION_BUS_ADDRESS", &addr)
        .envs(env)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn sankasi-notifications");
    std::thread::sleep(Duration::from_millis(500));

    run_on_bus(&addr, |conn| async move {
        // Send a notification with a 1-second expire_timeout.
        let id = notify(
            &conn,
            "timeout-app",
            0,
            "Short-lived",
            "",
            &[],
            &HashMap::new(),
            1000, // 1 second
        )
        .await;
        assert!(id > 0);

        // Immediately visible.
        let toasts = get_toasts(&sock);
        assert!(
            has_toast(&toasts, id),
            "toast is visible immediately after Notify"
        );

        // Wait for the timeout to elapse plus some margin for the daemon's tick.
        tokio::time::sleep(Duration::from_millis(2000)).await;

        // The toast must have been auto-dismissed.
        let toasts = get_toasts(&sock);
        assert!(
            !has_toast(&toasts, id),
            "BL2306: toast with expire_timeout=1000ms must auto-dismiss after the timeout"
        );

        // But it remains in history.
        let notifs = get_notifications(&sock);
        assert!(
            find_notification(&notifs, id).is_some(),
            "BL2306: expired toast remains in notification history"
        );
    });

    let _ = daemon.kill();
    let _ = daemon.wait();
}

/// Critical urgency never auto-dismisses: a critical toast with
/// expire_timeout=-1 stays in GetToasts even after a long wait.
#[test]
fn bl2306_critical_urgency_never_auto_dismisses() {
    let (addr, _bus) = spawn_private_bus();
    let (env, dir) = private_env_with_dir();
    let sock = dir.join("bar.sock");

    let mut daemon = Command::new(env!("CARGO_BIN_EXE_sankasi-notifications"))
        .env("DBUS_SESSION_BUS_ADDRESS", &addr)
        .envs(env)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn sankasi-notifications");
    std::thread::sleep(Duration::from_millis(500));

    run_on_bus(&addr, |conn| async move {
        let mut hints = HashMap::new();
        hints.insert("urgency".to_string(), zbus::zvariant::Value::U8(2)); // Critical

        let id = notify(
            &conn,
            "critical-app",
            0,
            "Critical Alert",
            "This must persist",
            &[],
            &hints,
            -1, // No timeout
        )
        .await;
        assert!(id > 0);

        // Visible immediately.
        let toasts = get_toasts(&sock);
        assert!(
            has_toast(&toasts, id),
            "critical toast is visible immediately"
        );

        // Wait well beyond the default toast duration (5 seconds).
        tokio::time::sleep(Duration::from_millis(7000)).await;

        // The critical toast must still be present.
        let toasts = get_toasts(&sock);
        assert!(
            has_toast(&toasts, id),
            "BL2306: critical toast with expire_timeout=-1 must never auto-dismiss"
        );
    });

    let _ = daemon.kill();
    let _ = daemon.wait();
}

/// CloseNotification removes the toast from GetToasts immediately.
#[test]
fn bl2306_close_notification_removes_toast() {
    let (addr, _bus) = spawn_private_bus();
    let (env, dir) = private_env_with_dir();
    let sock = dir.join("bar.sock");

    let mut daemon = Command::new(env!("CARGO_BIN_EXE_sankasi-notifications"))
        .env("DBUS_SESSION_BUS_ADDRESS", &addr)
        .envs(env)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn sankasi-notifications");
    std::thread::sleep(Duration::from_millis(500));

    run_on_bus(&addr, |conn| async move {
        let id = notify(
            &conn,
            "close-app",
            0,
            "Will Be Closed",
            "",
            &[],
            &HashMap::new(),
            -1,
        )
        .await;
        assert!(id > 0);

        // Visible before close.
        let toasts = get_toasts(&sock);
        assert!(
            has_toast(&toasts, id),
            "toast is visible before CloseNotification"
        );

        // Close it.
        close_notification(&conn, id).await;
        tokio::time::sleep(Duration::from_millis(100)).await;

        // Must be gone from active toasts.
        let toasts = get_toasts(&sock);
        assert!(
            !has_toast(&toasts, id),
            "BL2306: CloseNotification must remove the toast from GetToasts"
        );

        // But it remains in history.
        let notifs = get_notifications(&sock);
        assert!(
            find_notification(&notifs, id).is_some(),
            "BL2306: closed toast remains in notification history"
        );
    });

    let _ = daemon.kill();
    let _ = daemon.wait();
}

/// Actions sent via Notify are stored and visible through the bar socket.
/// This verifies the action data path; actual ActionInvoked signal emission
/// requires toast UI interaction which is tested separately.
#[test]
fn bl2306_actions_are_stored_and_visible_in_bar_socket() {
    let (addr, _bus) = spawn_private_bus();
    let (env, dir) = private_env_with_dir();
    let sock = dir.join("bar.sock");

    let mut daemon = Command::new(env!("CARGO_BIN_EXE_sankasi-notifications"))
        .env("DBUS_SESSION_BUS_ADDRESS", &addr)
        .envs(env)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn sankasi-notifications");
    std::thread::sleep(Duration::from_millis(500));

    run_on_bus(&addr, |conn| async move {
        let id = notify(
            &conn,
            "action-app",
            0,
            "With Actions",
            "Click a button",
            &["reply", "Reply", "dismiss", "Dismiss"],
            &HashMap::new(),
            -1,
        )
        .await;
        assert!(id > 0);

        // The notification in history must carry the actions.
        let notifs = get_notifications(&sock);
        let notif = find_notification(&notifs, id).expect("notification in history");
        let actions = notif["actions"]
            .as_array()
            .expect("actions is an array");
        let action_keys: Vec<&str> = actions
            .iter()
            .filter_map(|a| a.as_str())
            .collect();
        assert!(
            action_keys.contains(&"reply"),
            "BL2306: action key 'reply' is stored: {:?}",
            action_keys
        );
        assert!(
            action_keys.contains(&"dismiss"),
            "BL2306: action key 'dismiss' is stored: {:?}",
            action_keys
        );

        // Replace with different actions — the old ones must be gone.
        let id2 = notify(
            &conn,
            "action-app",
            id,
            "With New Actions",
            "",
            &["accept", "Accept"],
            &HashMap::new(),
            -1,
        )
        .await;
        assert_eq!(id2, id, "replace reuses the same ID");
        tokio::time::sleep(Duration::from_millis(100)).await;

        let notifs = get_notifications(&sock);
        let notif = find_notification(&notifs, id).expect("notification still in history");
        let actions = notif["actions"]
            .as_array()
            .expect("actions is an array");
        let action_keys: Vec<&str> = actions
            .iter()
            .filter_map(|a| a.as_str())
            .collect();
        assert!(
            action_keys.contains(&"accept"),
            "BL2306: replaced actions contain 'accept': {:?}",
            action_keys
        );
        assert!(
            !action_keys.contains(&"reply"),
            "BL2306: replaced actions must not contain old 'reply': {:?}",
            action_keys
        );
    });

    let _ = daemon.kill();
    let _ = daemon.wait();
}

/// Urgency hint is passed through and stored correctly: Low (0), Normal (1),
/// Critical (2). The bar socket reflects the urgency value.
#[test]
fn bl2306_urgency_hint_is_stored_correctly() {
    let (addr, _bus) = spawn_private_bus();
    let (env, dir) = private_env_with_dir();
    let sock = dir.join("bar.sock");

    let mut daemon = Command::new(env!("CARGO_BIN_EXE_sankasi-notifications"))
        .env("DBUS_SESSION_BUS_ADDRESS", &addr)
        .envs(env)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn sankasi-notifications");
    std::thread::sleep(Duration::from_millis(500));

    run_on_bus(&addr, |conn| async move {
        // Low urgency (0).
        let mut low_hints = HashMap::new();
        low_hints.insert("urgency".to_string(), zbus::zvariant::Value::U8(0));
        let id_low = notify(&conn, "urg-app", 0, "Low", "", &[], &low_hints, -1).await;

        // Normal urgency (1, the default when no hint is given).
        let id_normal = notify(&conn, "urg-app", 0, "Normal", "", &[], &HashMap::new(), -1).await;

        // Critical urgency (2).
        let mut crit_hints = HashMap::new();
        crit_hints.insert("urgency".to_string(), zbus::zvariant::Value::U8(2));
        let id_crit = notify(&conn, "urg-app", 0, "Critical", "", &[], &crit_hints, -1).await;

        let notifs = get_notifications(&sock);

        let n_low = find_notification(&notifs, id_low).expect("low urgency notification");
        assert_eq!(
            n_low["urgency"].as_str(),
            Some("Low"),
            "BL2306: urgency hint 0 stored as Low"
        );

        let n_normal = find_notification(&notifs, id_normal).expect("normal urgency notification");
        assert_eq!(
            n_normal["urgency"].as_str(),
            Some("Normal"),
            "BL2306: no urgency hint defaults to Normal"
        );

        let n_crit = find_notification(&notifs, id_crit).expect("critical urgency notification");
        assert_eq!(
            n_crit["urgency"].as_str(),
            Some("Critical"),
            "BL2306: urgency hint 2 stored as Critical"
        );
    });

    let _ = daemon.kill();
    let _ = daemon.wait();
}
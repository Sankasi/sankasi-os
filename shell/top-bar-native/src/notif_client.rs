//! TB7 bell: Unix socket client for querying sankasi-notifications daemon.
//!
//! Protocol mirrors apps/notifications/src/model.rs BarRequest/BarResponse.
//! Socket path: $XDG_RUNTIME_DIR/sankasi-notifications.sock (the daemon runs as the user)
//!
//! The bar calls `poll_notifications()` periodically (e.g. every 500ms via
//! calloop timer) to update the bell unread count and notification list.
//! If the daemon isn't running or the socket is unavailable, returns empty
//! results silently — the bell just shows no badge.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use crate::state::NotificationInfo;

/// The socket in the user's runtime directory (the daemon cannot bind under /run as a normal user); `/run` only without one.
pub fn default_socket_path(xdg_runtime_dir: Option<&str>) -> String {
    match xdg_runtime_dir.filter(|d| !d.is_empty()) {
        Some(d) => format!("{}/sankasi-notifications.sock", d.trim_end_matches('/')),
        None => "/run/sankasi-notifications.sock".to_string(),
    }
}

/// `$SANKASI_NOTIFICATIONS_SOCKET` when set, else the default (matches the daemon).
fn socket_path() -> String {
    std::env::var("SANKASI_NOTIFICATIONS_SOCKET")
        .ok()
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| default_socket_path(std::env::var("XDG_RUNTIME_DIR").ok().as_deref()))
}
const TIMEOUT: Duration = Duration::from_millis(200);

/// Request sent to the notifications daemon (serde's default, externally tagged form: what the daemon reads).
#[derive(serde::Serialize)]
enum BarRequest {
    GetNotifications,
    GetDnd,
    SetDnd(bool),
    /// BL5054: turn DND on until the unix deadline; get when it ends.
    SetDndUntil(u64),
    GetDndUntil,
    /// BL3120: how many unread notifications Do Not Disturb is holding back.
    GetSuppressed,
    GetFocus,
    MarkRead(u32),
    /// BL466: clear a single notification from history by ID.
    ClearOne(u32),
    /// BL466: clear all notifications from history.
    ClearAll,
    /// BL1829: clear one app's group (history and popups).
    ClearApp(String),
    /// BL4954: snooze one app's notifications for `minutes` (0 ends the snooze).
    SnoozeApp(String, u64),
    /// BL4954: when this app's snooze ends (unix secs; 0 when it is not snoozed).
    GetSnooze(String),
    /// BL2422: run a notification's action (id, key): `default` is its default action, which brings the sending app forward.
    InvokeAction(u32, String),
    /// BL2603: send `text` as the reply to notification `id` (the app is told with `NotificationReplied`; the notification closes).
    Reply(u32, String),
}

/// The Focus mode in force, as the daemon reports it (`focus::FocusInfo` there).
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct FocusInfo {
    pub id: String,
    pub name: String,
    pub icon: String,
}

/// Response from the notifications daemon. The daemon serialises its `BarResponse` with serde's default (externally tagged)
/// form, e.g. `{"Notifications":[...]}` and `"Ok"`: this must be the same, an internally tagged enum here could not read a
/// list and every poll silently failed.
#[derive(serde::Deserialize)]
enum BarResponse {
    Notifications(Vec<NotificationInfo>),
    DndState(bool),
    Suppressed(u32),
    /// BL4954: when this app's snooze ends (unix secs; 0 when it is not snoozed).
    SnoozedUntil(u64),
    Ok,
    DndUntil(u64),
    Focus {
        active: Option<FocusInfo>,
        #[allow(dead_code)]
        manual: bool,
        #[allow(dead_code)]
        profiles: Vec<FocusInfo>,
    },
}

/// Send `req` and read the whole answer (the daemon closes the connection after it). None when the daemon is unreachable.
fn request(req: &BarRequest) -> Option<Vec<u8>> {
    request_at(&socket_path(), req)
}

fn request_at(path: &str, req: &BarRequest) -> Option<Vec<u8>> {
    let mut stream = UnixStream::connect(path).ok()?;
    stream.set_read_timeout(Some(TIMEOUT)).ok()?;
    stream.set_write_timeout(Some(TIMEOUT)).ok()?;
    stream.write_all(&serde_json::to_vec(req).ok()?).ok()?;
    let mut buf = Vec::new();
    // a timeout after some bytes still leaves a parsable answer when the daemon wrote it all
    let _ = stream.take(1 << 20).read_to_end(&mut buf);
    (!buf.is_empty()).then_some(buf)
}

pub fn parse_notifications(buf: &[u8]) -> Option<(u32, Vec<NotificationInfo>)> {
    match serde_json::from_slice::<BarResponse>(buf).ok()? {
        BarResponse::Notifications(notifs) => Some((notifs.iter().filter(|n| !n.read).count() as u32, notifs)),
        _ => None,
    }
}

pub fn parse_dnd(buf: &[u8]) -> Option<bool> {
    match serde_json::from_slice::<BarResponse>(buf).ok()? {
        BarResponse::DndState(d) => Some(d),
        _ => None,
    }
}

pub fn parse_suppressed(buf: &[u8]) -> Option<u32> {
    match serde_json::from_slice::<BarResponse>(buf).ok()? {
        BarResponse::Suppressed(n) => Some(n),
        _ => None,
    }
}

/// BL3120: the number of unread notifications Do Not Disturb is holding back (0 when the daemon is unreachable).
pub fn poll_suppressed() -> u32 {
    request(&BarRequest::GetSuppressed).and_then(|b| parse_suppressed(&b)).unwrap_or(0)
}

/// `Some(Some(info))` a Focus is on, `Some(None)` none is, `None` the answer was not a Focus answer.
pub fn parse_focus(buf: &[u8]) -> Option<Option<FocusInfo>> {
    match serde_json::from_slice::<BarResponse>(buf).ok()? {
        BarResponse::Focus { active, .. } => Some(active),
        _ => None,
    }
}

/// Poll the notifications daemon for unread count and notification list.
/// Returns (unread_count, all_notifications). If the daemon is unreachable,
/// returns (0, vec![]) — the bell shows no badge.
pub fn poll_notifications() -> (u32, Vec<NotificationInfo>) {
    request(&BarRequest::GetNotifications)
        .and_then(|b| {
            let r = parse_notifications(&b);
            if r.is_none() {
                log::warn!("notif socket: unreadable notification list ({} bytes)", b.len());
            }
            r
        })
        .unwrap_or((0, Vec::new()))
}

/// Query the current Do Not Disturb state from the notifications daemon.
/// Returns false if the daemon is unreachable.
pub fn poll_dnd() -> bool {
    request(&BarRequest::GetDnd).and_then(|b| parse_dnd(&b)).unwrap_or(false)
}

/// The Focus mode in force (None when no Focus is on or the daemon is unreachable).
pub fn poll_focus() -> Option<FocusInfo> {
    request(&BarRequest::GetFocus).and_then(|b| parse_focus(&b)).flatten()
}

/// Record on the daemon that notification `id` was read (so it is not counted unread again by the next poll).
pub fn mark_read(id: u32) -> bool {
    request(&BarRequest::MarkRead(id)).is_some_and(|b| serde_json::from_slice::<BarResponse>(&b).is_ok_and(|r| matches!(r, BarResponse::Ok)))
}

/// Set the Do Not Disturb state on the notifications daemon.
/// Returns true if the daemon acknowledged the request.
pub fn set_dnd(enabled: bool) -> bool {
    request(&BarRequest::SetDnd(enabled)).is_some_and(|b| serde_json::from_slice::<BarResponse>(&b).is_ok_and(|r| matches!(r, BarResponse::Ok)))
}

/// BL5054: turn DND on until the unix deadline (the Control Centre's timed choices).
/// Returns true if the daemon acknowledged the request.
pub fn set_dnd_until(until_secs: u64) -> bool {
    request(&BarRequest::SetDndUntil(until_secs)).is_some_and(|b| serde_json::from_slice::<BarResponse>(&b).is_ok_and(|r| matches!(r, BarResponse::Ok)))
}

/// BL5054: when the timed Do Not Disturb ends (unix secs; 0 when off or untimed or unreachable).
pub fn poll_dnd_until() -> u64 {
    request(&BarRequest::GetDndUntil).and_then(|b| serde_json::from_slice::<BarResponse>(&b).ok()).and_then(|r| match r { BarResponse::DndUntil(s) => Some(s), _ => None }).unwrap_or(0)
}

/// BL466: Clear a single notification from history by ID.
/// Returns true if the daemon acknowledged the request.
pub fn clear_one(id: u32) -> bool {
    request(&BarRequest::ClearOne(id)).is_some_and(|b| serde_json::from_slice::<BarResponse>(&b).is_ok_and(|r| matches!(r, BarResponse::Ok)))
}

/// BL466: Clear all notifications from history.
/// Returns true if the daemon acknowledged the request.
/// BL1829: Clear group: remove this app's notifications only.
pub fn clear_app(app: &str) -> bool {
    request(&BarRequest::ClearApp(app.to_string())).is_some_and(|b| serde_json::from_slice::<BarResponse>(&b).is_ok_and(|r| matches!(r, BarResponse::Ok)))
}

/// BL4954: snooze one app's notifications for `minutes` (0 ends the snooze). True when the daemon acknowledged it.
pub fn snooze_app(app: &str, minutes: u64) -> bool {
    request(&BarRequest::SnoozeApp(app.to_string(), minutes)).is_some_and(|b| serde_json::from_slice::<BarResponse>(&b).is_ok_and(|r| matches!(r, BarResponse::Ok)))
}

/// BL4954: when this app's snooze ends (unix secs), 0 when it is not snoozed or the daemon is unreachable.
pub fn snoozed_until(app: &str) -> u64 {
    request(&BarRequest::GetSnooze(app.to_string())).and_then(|b| serde_json::from_slice::<BarResponse>(&b).ok()).and_then(|r| match r { BarResponse::SnoozedUntil(s) => Some(s), _ => None }).unwrap_or(0)
}

/// BL2422: run notification `id`'s default action (Enter in the notification centre): the daemon tells the app (`ActionInvoked`) and
/// asks for its window. True when the daemon acknowledged it.
/// BL2603: run action `key` of notification `id` in the daemon (it tells the app). True when the daemon acknowledged it.
pub fn invoke_action(id: u32, key: &str) -> bool {
    ack(&socket_path(), &BarRequest::InvokeAction(id, key.to_string()))
}

/// BL2603: send a reply typed in the centre to notification `id`.
pub fn reply(id: u32, text: &str) -> bool {
    ack(&socket_path(), &BarRequest::Reply(id, text.to_string()))
}

fn ack(path: &str, req: &BarRequest) -> bool {
    request_at(path, req).is_some_and(|b| serde_json::from_slice::<BarResponse>(&b).is_ok_and(|r| matches!(r, BarResponse::Ok)))
}

#[cfg(test)]
pub(crate) fn suppressed_at_for_test(path: &str) -> u32 {
    request_at(path, &BarRequest::GetSuppressed).and_then(|b| parse_suppressed(&b)).unwrap_or(0)
}

#[cfg(test)]
pub(crate) fn invoke_action_at_for_test(path: &str, id: u32, key: &str) -> bool {
    ack(path, &BarRequest::InvokeAction(id, key.to_string()))
}

#[cfg(test)]
pub(crate) fn reply_at_for_test(path: &str, id: u32, text: &str) -> bool {
    ack(path, &BarRequest::Reply(id, text.to_string()))
}

pub fn invoke_default(id: u32) -> bool {
    invoke_default_at(&socket_path(), id)
}

fn invoke_default_at(path: &str, id: u32) -> bool {
    request_at(path, &BarRequest::InvokeAction(id, "default".to_string())).is_some_and(|b| serde_json::from_slice::<BarResponse>(&b).is_ok_and(|r| matches!(r, BarResponse::Ok)))
}

/// BL2422 test hook: `invoke_default` against the socket at `path`.
#[cfg(test)]
pub(crate) fn invoke_default_at_for_test(path: &str, id: u32) -> bool {
    invoke_default_at(path, id)
}

pub fn clear_all() -> bool {
    request(&BarRequest::ClearAll).is_some_and(|b| serde_json::from_slice::<BarResponse>(&b).is_ok_and(|r| matches!(r, BarResponse::Ok)))
}

#[cfg(test)]
mod socket_path_tests {
    use super::*;

    #[test]
    fn the_bar_looks_where_the_daemon_binds() {
        assert_eq!(default_socket_path(Some("/run/user/1000")), "/run/user/1000/sankasi-notifications.sock");
        assert_eq!(default_socket_path(None), "/run/sankasi-notifications.sock");
    }

    /// The bytes the real daemon sends (serde_json of its BarResponse, externally tagged) must parse in the bar.
    #[test]
    fn the_bar_parses_what_the_daemon_sends() {
        let notifs = br#"{"Notifications":[{"id":3,"app_name":"Slack","summary":"Hi","body":"there","icon":"","urgency":"Normal","timestamp":1700000000,"read":false,"actions":[],"expire_timeout":-1}]}"#;
        let (unread, list) = parse_notifications(notifs).expect("the daemon's notification list parses");
        assert_eq!((unread, list.len(), list[0].app_name.as_str()), (1, 1, "Slack"));
        assert!(parse_notifications(br#""Ok""#).is_none());
        assert_eq!(parse_dnd(br#"{"DndState":true}"#), Some(true));
        assert_eq!(parse_dnd(br#"{"DndState":false}"#), Some(false));
        assert_eq!(parse_suppressed(br#"{"Suppressed":3}"#), Some(3));
        assert_eq!(parse_suppressed(br#""Ok""#), None);
        let f = parse_focus(br#"{"Focus":{"active":{"id":"work","name":"Work","icon":"briefcase"},"manual":true,"profiles":[{"id":"work","name":"Work","icon":"briefcase"}]}}"#).expect("focus parses");
        assert_eq!(f.map(|i| (i.id, i.icon)), Some(("work".to_string(), "briefcase".to_string())));
        assert_eq!(parse_focus(br#"{"Focus":{"active":null,"manual":false,"profiles":[]}}"#), Some(None));
    }
}

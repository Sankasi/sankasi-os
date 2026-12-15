//! BL3120: Do Not Disturb holds notifications back without showing them, the Control Center tile counts the unread ones, and they pop up
//! when it is turned off.
use crate::handle_bar_request;
use crate::model::{BarRequest, BarResponse, NotificationStore, Urgency};

fn send(store: &NotificationStore, summary: &str, urgency: Urgency) -> (u32, bool) {
    store.add("Mail".into(), summary.into(), String::new(), String::new(), urgency)
}

fn suppressed(store: &NotificationStore) -> u32 {
    match handle_bar_request(store, BarRequest::GetSuppressed) {
        BarResponse::Suppressed(n) => n,
        other => panic!("expected Suppressed, got {other:?}"),
    }
}

#[test]
fn a_notification_during_dnd_shows_no_popup_and_raises_the_count() {
    let store = NotificationStore::new_ephemeral();
    assert_eq!(suppressed(&store), 0);
    store.set_dnd(true);
    let (_, shown) = send(&store, "one", Urgency::Normal);
    assert!(!shown, "no popup");
    assert!(store.display_toasts().is_empty());
    assert_eq!(suppressed(&store), 1);
    send(&store, "two", Urgency::Low);
    assert_eq!(suppressed(&store), 2, "the badge increments");
    // they are in the history all the same
    assert_eq!(store.all_notifications().len(), 2);
}

#[test]
fn critical_notifications_break_through_and_are_not_counted() {
    let store = NotificationStore::new_ephemeral();
    store.set_dnd(true);
    let (_, shown) = send(&store, "disk failing", Urgency::Critical);
    assert!(shown);
    assert_eq!(suppressed(&store), 0);
}

#[test]
fn reading_or_clearing_one_lowers_the_count() {
    let store = NotificationStore::new_ephemeral();
    store.set_dnd(true);
    let (a, _) = send(&store, "a", Urgency::Normal);
    let (b, _) = send(&store, "b", Urgency::Normal);
    store.mark_read(a);
    assert_eq!(suppressed(&store), 1);
    store.remove_notification(b);
    assert_eq!(suppressed(&store), 0);
}

#[test]
fn turning_dnd_off_delivers_what_was_held() {
    let store = NotificationStore::new_ephemeral();
    store.set_dnd(true);
    let (a, _) = send(&store, "a", Urgency::Normal);
    let (b, _) = send(&store, "b", Urgency::Normal);
    assert!(store.display_toasts().is_empty());
    store.set_dnd(false);
    // BL9658: macOS-style single banner — only ONE toast visible at a time.
    // DND-off delivers the newest held notification as the single banner;
    // older ones stay in history unread.
    let ids: Vec<u32> = store.display_toasts().iter().map(|(n, _)| n.id).collect();
    assert_eq!(ids.len(), 1, "BL9658: single banner after DND off");
    assert_eq!(ids[0], b, "the newest held notification is displayed");
    assert_eq!(suppressed(&store), 0, "and the badge is gone");
    // a second off does not deliver them again
    let before = store.display_toasts().len();
    store.set_dnd(false);
    assert_eq!(store.display_toasts().len(), before);
}

#[test]
fn a_burst_delivers_the_newest_three_and_keeps_the_rest_unread_in_history() {
    let store = NotificationStore::new_ephemeral();
    store.set_dnd(true);
    for i in 0..6 {
        send(&store, &format!("n{i}"), Urgency::Normal);
    }
    store.set_dnd(false);
    assert_eq!(store.display_toasts().len(), crate::model::MAX_TOASTS);
    assert_eq!(store.all_notifications().len(), 6);
}

#[test]
fn the_count_is_not_confused_by_what_arrives_with_dnd_off() {
    let store = NotificationStore::new_ephemeral();
    send(&store, "plain", Urgency::Normal);
    assert_eq!(suppressed(&store), 0);
    store.set_dnd(true);
    store.set_dnd(false);
    assert_eq!(suppressed(&store), 0);
}

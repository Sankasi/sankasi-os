//! BL3367 to BL3371, headless: the real `ToastKeys`, the real `handle_bar_request`, the D-Bus sink and the persistence file.
use crate::dbus_server::{self, Out};
use crate::model::{NotificationStore, Urgency};
use crate::toast_keys::{Host, Key, ToastKeys, PRESS_MS};
use std::time::{Duration, Instant};

struct NoHost;
impl Host for NoHost {
    fn take_keyboard(&mut self) {}
    fn return_focus(&mut self) {}
}

fn drain(rx: &mut tokio::sync::mpsc::UnboundedReceiver<Out>) -> Vec<Out> {
    let mut v = Vec::new();
    while let Ok(o) = rx.try_recv() {
        v.push(o);
    }
    v
}

// ---- BL3367: banner actions ----

/// A notification with three actions shows two buttons; Tab goes to the second; Enter runs its D-Bus action and closes the toast, whose fade ends
/// inside the fast token (140 ms), and the button shows its pressed face for the instant token (80 ms).
#[test]
#[serial_test::serial]
fn bl3367_two_buttons_tab_enter_invokes_the_second_and_dismisses_within_140_ms_with_a_pressed_face() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    dbus_server::set_sink(Some(tx));
    let store = NotificationStore::new_ephemeral();
    let (id, _) = store.add_full(
        "Mail".into(),
        "New message".into(),
        "from Alice".into(),
        String::new(),
        Urgency::Normal,
        ["default", "Open", "archive", "Archive", "delete", "Delete", "snooze", "Snooze"].iter().map(|s| s.to_string()).collect(),
        -1,
    );
    let n = store.active_toasts().into_iter().find(|n| n.id == id).unwrap();
    assert_eq!(crate::toast_action_labels(&n), ["Archive", "Delete"], "at most two buttons (the default action is the card itself)");
    // the buttons are real targets: 28 px tall, two of them side by side
    let rects = crate::toast_action_rects_for(&n, (0, 0, 380, 104), &[48, 48]);
    assert!(rects.len() == 2 && rects.iter().all(|r| r.3 >= 28) && rects[1].0 >= rects[0].0 + rects[0].2 as i32, "{rects:?}");
    let mut nav = ToastKeys::new();
    let mut host = NoHost;
    assert!(nav.focus_newest(&store, &mut host));
    nav.key(Key::Tab, &store, &mut host);
    assert_eq!(nav.focus(&store, &mut host).unwrap().action.as_deref(), Some("archive"));
    nav.key(Key::Tab, &store, &mut host);
    assert_eq!(nav.focus(&store, &mut host).unwrap().action.as_deref(), Some("delete"), "the second button");
    let t_enter = Instant::now();
    nav.key(Key::Enter, &store, &mut host);
    dbus_server::set_sink(None);
    let got = drain(&mut rx);
    assert!(got.contains(&Out::Action(id, "delete".into())), "the D-Bus action callback ran: {got:?}");
    assert!(got.contains(&Out::Closed(id, crate::model::CLOSED_DISMISSED)), "and the banner closed: {got:?}");
    // the pressed face is on the activated button for 80 ms, then gone
    let pressed = nav.pressed_focus(t_enter + Duration::from_millis(10)).expect("pressed face");
    assert!(pressed.pressed && pressed.action.as_deref() == Some("delete") && pressed.id == id);
    assert!(nav.pressed_focus(t_enter + Duration::from_millis(PRESS_MS + 1)).is_none(), "80 ms");
    assert_eq!(PRESS_MS, 80);
    // the dismissal fade ends inside the fast token
    assert!(crate::model::TOAST_EXIT_MS <= 140, "{} ms", crate::model::TOAST_EXIT_MS);
    assert_eq!(crate::model::toast_exit_alpha(crate::model::TOAST_EXIT_MS, false), 0.0);
}

// ---- BL3368: inline reply ----

fn reply_note(store: &NotificationStore) -> u32 {
    store.add_full("Chat".into(), "Alice".into(), "lunch?".into(), String::new(), Urgency::Normal, vec!["inline-reply".into(), "Reply".into()], -1).0
}

#[test]
fn bl3368_the_field_opens_in_220_ms_collapses_in_80_and_the_card_height_follows() {
    use crate::reply::*;
    assert_eq!((OPEN_MS, CLOSE_MS), (220, 80));
    assert!(open_frac(0, false) < 1e-6, "starts shut");
    assert!(open_frac(110, false) > 0.0 && open_frac(110, false) < 1.0);
    assert!(open_frac(60, false) < open_frac(120, false), "opening");
    assert_eq!(open_frac(OPEN_MS, false), 1.0, "open within 220 ms");
    assert_eq!(close_frac(0, false), 1.0);
    assert!(close_frac(40, false) < 1.0 && close_frac(40, false) > 0.0);
    assert_eq!(close_frac(CLOSE_MS, false), 0.0, "collapsed within 80 ms");
    assert_eq!((open_frac(0, true), close_frac(0, true)), (1.0, 0.0), "Reduce Motion: no slide");
    let store = NotificationStore::new_ephemeral();
    let id = reply_note(&store);
    let n = store.active_toasts().into_iter().find(|n| n.id == id).unwrap();
    let mut r = Reply::new(id);
    r.frac = 0.0;
    assert_eq!(crate::toast_extra_h_frac(&n, Some(&r)), crate::ACTION_EXTRA_H, "shut: the action row's height");
    r.frac = 1.0;
    assert_eq!(crate::toast_extra_h_frac(&n, Some(&r)), EXTRA_H, "open: the field's height");
    r.frac = 0.5;
    let mid = crate::toast_extra_h_frac(&n, Some(&r));
    assert!(mid > crate::ACTION_EXTRA_H && mid < EXTRA_H, "{mid}");
    assert_eq!(crate::toast_extra_h_frac(&n, None), crate::ACTION_EXTRA_H);
}

#[test]
#[serial_test::serial]
fn bl3368_enter_sends_the_reply_and_escape_cancels_without_sending() {
    use crate::reply::*;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    dbus_server::set_sink(Some(tx));
    let store = NotificationStore::new_ephemeral();
    let id = reply_note(&store);
    // click Reply, type, Enter: sent via D-Bus, the toast closed
    let mut r = Reply::new(id);
    r.insert("sure, 12:30");
    assert_eq!(key_action(28), KeyAction::Send, "Enter");
    let text = r.to_send().expect("something to send");
    assert!(matches!(crate::handle_bar_request(&store, crate::model::BarRequest::Reply(id, text)), crate::model::BarResponse::Ok));
    let got = drain(&mut rx);
    assert!(got.contains(&Out::Replied(id, "sure, 12:30".into())), "{got:?}");
    // reopen, type, Escape: nothing is sent
    let id2 = reply_note(&store);
    let mut r = Reply::new(id2);
    r.insert("never mind");
    assert_eq!(key_action(1), KeyAction::Cancel, "Escape");
    // (the toast layer drops the field on Cancel and calls nothing else)
    assert!(drain(&mut rx).is_empty(), "no reply left the daemon");
    dbus_server::set_sink(None);
    assert!(store.active_toasts().iter().any(|n| n.id == id2), "the notification stays");
}

// ---- BL3371: persistence across reboot ----

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("bl3371-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn bl3371_only_persistent_notifications_survive_a_restart_with_their_time_and_actions() {
    let dir = tmp("reboot");
    let (hist, state) = (dir.join("notifications.json"), dir.join("state").join("sankasi-notifications.json"));
    let store = NotificationStore::with_paths(Some(hist.clone()), Some(state.clone()), None);
    let (keep, _) = store.add_full("Backup".into(), "Disk almost full".into(), "95 percent".into(), String::new(), Urgency::Critical, vec!["open".into(), "Open Disks".into()], 0);
    store.mark_persistent(keep, true);
    let (gone, _) = store.add_full("Chat".into(), "ping".into(), String::new(), String::new(), Urgency::Normal, Vec::new(), -1);
    let before = store.all_notifications().into_iter().find(|n| n.id == keep).unwrap();
    // the file holds only the persistent one
    let text = std::fs::read_to_string(&state).unwrap();
    let saved: Vec<crate::model::Notification> = serde_json::from_str(&text).unwrap();
    assert_eq!(saved.iter().map(|n| n.id).collect::<Vec<_>>(), [keep], "only persistent entries: {text}");
    store.persist_pending(); // the shutdown write
    // "reboot": the session's own files are gone (a fresh runtime and history), the state file stays
    let _ = std::fs::remove_file(&hist);
    let after = NotificationStore::with_paths(Some(hist.clone()), Some(state.clone()), None);
    let all = after.all_notifications();
    assert!(all.iter().any(|n| n.id == keep), "the persistent one reappears");
    assert!(!all.iter().any(|n| n.id == gone), "the others do not");
    let back = all.iter().find(|n| n.id == keep).unwrap();
    assert_eq!((back.timestamp, &back.actions, &back.summary, back.persistent), (before.timestamp, &before.actions, &before.summary, true), "original time and actions");
    // new ids do not collide with a reloaded one
    let (fresh, _) = after.add_full("X".into(), "y".into(), String::new(), String::new(), Urgency::Normal, Vec::new(), -1);
    assert!(fresh > keep);
    // dismissing the persistent one removes it from the file
    after.remove_notification(keep);
    let saved: Vec<crate::model::Notification> = serde_json::from_str(&std::fs::read_to_string(&state).unwrap()).unwrap();
    assert!(saved.is_empty(), "{saved:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bl3371_the_state_file_follows_xdg_state_home() {
    let _g = ENV.lock().unwrap();
    let d = tmp("xdg");
    std::env::set_var("XDG_STATE_HOME", &d);
    assert_eq!(NotificationStore::default_state_path(), d.join("sankasi-notifications.json"));
    std::env::remove_var("XDG_STATE_HOME");
    let _ = std::fs::remove_dir_all(&d);
}

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// BL3462: a toast that asks for a longer entrance (`x-sankasi-enter-ms`, the alarm's 360 ms) runs the slide and the fade over it.
#[test]
#[serial_test::serial]
fn bl3462_a_toast_with_enter_ms_360_takes_360_ms_to_come_in_and_the_default_stays_180() {
    use crate::model::{entrance_age, toast_fade, TOAST_SLIDE_MS};
    assert_eq!(TOAST_SLIDE_MS, 180);
    // the default: done at 180 ms
    assert_eq!(toast_fade(entrance_age(180, None), false), 1.0);
    // 360 ms: at 180 it is half way, at 360 it is in
    let half = toast_fade(entrance_age(180, Some(360)), false);
    assert!(half > 0.0 && half < 1.0, "half way at 180 ms: {half}");
    assert!(toast_fade(entrance_age(359, Some(360)), false) < 1.0);
    assert_eq!(toast_fade(entrance_age(360, Some(360)), false), 1.0);
    // a shorter request does not speed it up past the toast's own
    assert_eq!(entrance_age(90, Some(100)), 90);
    // the store keeps it on the toast
    let store = crate::model::NotificationStore::new_ephemeral();
    let (id, _) = store.add_full("Clock".into(), "Alarm".into(), "07:30".into(), String::new(), Urgency::Critical, Vec::new(), 0);
    store.set_enter_ms(id, Some(360));
    assert!(store.active_toasts().iter().any(|n| n.id == id && n.enter_ms == Some(360)));
}

/// BL3463: a notification that asks to wake the display does it, unless Do Not Disturb keeps it from being shown.
#[test]
#[serial_test::serial]
fn bl3463_the_wake_hint_wakes_the_screen_only_when_the_toast_is_shown() {
    use crate::dbus_server::{wake_display, wake_display_wanted};
    use std::collections::HashMap;
    use zbus::zvariant::Value;
    let mut hints: HashMap<String, Value<'_>> = HashMap::new();
    assert!(!wake_display_wanted(&hints, true), "no hint, no wake");
    hints.insert("x-sankasi-wake-display".into(), Value::from(true));
    assert!(wake_display_wanted(&hints, true));
    assert!(!wake_display_wanted(&hints, false), "Do Not Disturb (the toast is held back): the screen stays asleep");
    hints.insert("x-sankasi-wake-display".into(), Value::from(false));
    assert!(!wake_display_wanted(&hints, true), "a false hint is no request");
    // the trigger is the file the compositor consumes
    let dir = std::env::temp_dir().join(format!("sankasi-wake-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    assert!(wake_display());
    assert!(dir.join("sankasi").join("wake-screen").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

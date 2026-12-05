//! BL2189 (toasts reachable without a pointer) and BL2190 (toasts announced to screen readers), headless: the same
//! `ToastKeys` the toast layer surface runs, the real D-Bus `Notify` entry, and a fake accessibility sink.
use crate::announce::{self, AccessibilitySink, Announcement, CentreItem, LiveRole};
use crate::dbus_server::{self, NotificationsInterface, Out};
use crate::model::{NotificationStore, Urgency};
use crate::toast_keys::{Focus, Host, Key, ToastKeys, CLOSED_DISMISSED};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

// ---- BL2189 ----

#[derive(Clone, Debug, PartialEq)]
enum Holder {
    Window(&'static str),
    Toast,
}

/// The compositor's side of the toast surface: who has the keys. Taking the keyboard remembers the window that had it; letting go
/// gives it back (what `keyboard_interactivity: none` makes the compositor do).
struct FakeHost {
    holder: Holder,
    before: Option<Holder>,
}

impl FakeHost {
    fn with_window(w: &'static str) -> Self {
        FakeHost { holder: Holder::Window(w), before: None }
    }
}

impl Host for FakeHost {
    fn take_keyboard(&mut self) {
        self.before = Some(std::mem::replace(&mut self.holder, Holder::Toast));
    }
    fn return_focus(&mut self) {
        if let Some(b) = self.before.take() {
            self.holder = b;
        }
    }
}

fn add(store: &NotificationStore, app: &str, summary: &str, actions: &[&str]) -> u32 {
    store.add_full(app.into(), summary.into(), "body".into(), String::new(), Urgency::Normal, actions.iter().map(|s| s.to_string()).collect(), -1).0
}

fn drain(rx: &mut tokio::sync::mpsc::UnboundedReceiver<Out>) -> Vec<Out> {
    let mut v = Vec::new();
    while let Ok(o) = rx.try_recv() {
        v.push(o);
    }
    v
}

#[test]
#[serial_test::serial]
fn bl2189_toasts_are_reached_with_the_shortcut_tab_enter_and_escape() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    dbus_server::set_sink(Some(tx));
    let store = NotificationStore::new_ephemeral();
    let older = add(&store, "BL2189 Mail", "Older", &["bl2189-open", "Open"]);
    let newer = add(&store, "BL2189 Chat", "Newer", &["default", "Open chat", "bl2189-view", "View", "bl2189-mute", "Mute"]);
    let mut host = FakeHost::with_window("editor");
    let mut nav = ToastKeys::new();

    // the shortcut: the newest toast has the keyboard (the toast itself), the editor had it before
    assert!(nav.focus_newest(&store, &mut host));
    assert_eq!(host.holder, Holder::Toast);
    assert_eq!(nav.focus(&store, &mut host), Some(Focus { id: newer, action: None, pressed: false }));

    // Tab walks its actions and wraps; Shift+Tab goes back
    nav.key(Key::Tab, &store, &mut host);
    assert_eq!(nav.focus(&store, &mut host), Some(Focus { id: newer, action: Some("bl2189-view".into()), pressed: false }));
    nav.key(Key::Tab, &store, &mut host);
    assert_eq!(nav.focus(&store, &mut host), Some(Focus { id: newer, action: Some("bl2189-mute".into()), pressed: false }));
    nav.key(Key::Tab, &store, &mut host);
    assert_eq!(nav.focus(&store, &mut host), Some(Focus { id: newer, action: None, pressed: false }), "wraps to the toast");
    nav.key(Key::BackTab, &store, &mut host);
    assert_eq!(nav.focus(&store, &mut host), Some(Focus { id: newer, action: Some("bl2189-mute".into()), pressed: false }));
    nav.key(Key::BackTab, &store, &mut host);
    assert_eq!(nav.focus(&store, &mut host), Some(Focus { id: newer, action: Some("bl2189-view".into()), pressed: false }));
    assert!(drain(&mut rx).is_empty(), "moving the focus runs nothing");

    // Enter runs the focused action: ActionInvoked, the toast is dismissed by the user, the editor has the keys again
    nav.key(Key::Enter, &store, &mut host);
    let got = drain(&mut rx);
    assert_eq!(got, vec![Out::Action(newer, "bl2189-view".into()), Out::Closed(newer, CLOSED_DISMISSED)], "{got:?}");
    assert_eq!(store.active_toasts().iter().map(|n| n.id).collect::<Vec<_>>(), vec![older]);
    assert_eq!(host.holder, Holder::Window("editor"), "focus returns to the previous window");
    assert!(!nav.active());

    // the shortcut again: now the older toast is the newest. Escape dismisses it and runs nothing
    assert!(nav.focus_newest(&store, &mut host));
    assert_eq!(nav.focus(&store, &mut host), Some(Focus { id: older, action: None, pressed: false }));
    nav.key(Key::Escape, &store, &mut host);
    assert_eq!(drain(&mut rx), vec![Out::Closed(older, CLOSED_DISMISSED)]);
    assert!(store.active_toasts().is_empty());
    assert_eq!(host.holder, Holder::Window("editor"));

    // nothing on screen: the shortcut takes nothing
    assert!(!nav.focus_newest(&store, &mut host));
    assert_eq!(host.holder, Holder::Window("editor"));
    dbus_server::set_sink(None);
}

#[test]
#[serial_test::serial]
fn bl2189_enter_on_the_toast_runs_its_default_action_and_opens_the_sending_app() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    dbus_server::set_sink(Some(tx));
    let store = NotificationStore::new_ephemeral();
    let id = add(&store, "bl2189-default-app", "Hello", &["default", "Open", "bl2189-extra", "Extra"]);
    let (mut host, mut nav) = (FakeHost::with_window("editor"), ToastKeys::new());
    assert!(nav.focus_newest(&store, &mut host));
    nav.key(Key::Enter, &store, &mut host);
    assert_eq!(drain(&mut rx), vec![Out::Action(id, "default".into()), Out::Closed(id, CLOSED_DISMISSED)]);
    let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let file = std::path::Path::new(&rt).join("sankasi/activate/bl2189-default-app");
    assert!(file.exists(), "the sending app is asked to come forward");
    let _ = std::fs::remove_file(file);
    assert_eq!(host.holder, Holder::Window("editor"));
    dbus_server::set_sink(None);
}

#[test]
fn bl2189_a_toast_that_times_out_under_the_focus_gives_the_keyboard_back() {
    let store = NotificationStore::new_ephemeral();
    let id = add(&store, "BL2189 Timer", "Soon gone", &[]);
    let (mut host, mut nav) = (FakeHost::with_window("editor"), ToastKeys::new());
    assert!(nav.focus_newest(&store, &mut host));
    store.dismiss_toast(id); // its app closed it
    assert_eq!(nav.focus(&store, &mut host), None);
    assert_eq!(host.holder, Holder::Window("editor"));
}

#[test]
fn bl2189_the_keys_are_tab_shift_tab_enter_and_escape() {
    use crate::toast_keys::key_from_evdev as k;
    assert_eq!((k(15, false), k(15, true), k(28, false), k(96, false), k(1, false), k(30, false)), (Some(Key::Tab), Some(Key::BackTab), Some(Key::Enter), Some(Key::Enter), Some(Key::Escape), None));
}

// ---- BL2190 ----

#[derive(Default)]
struct Rec {
    announced: Vec<Announcement>,
    centre: Vec<CentreItem>,
    live: Vec<Announcement>,
    focus: Option<Focus>,
}

struct FakeSink(Arc<Mutex<Rec>>);

impl AccessibilitySink for FakeSink {
    fn announce(&mut self, a: &Announcement) {
        self.0.lock().unwrap().announced.push(a.clone());
    }
    fn update(&mut self, live: &[Announcement], centre: &[CentreItem], focus: Option<&Focus>) {
        let mut r = self.0.lock().unwrap();
        r.live = live.to_vec();
        r.centre = centre.to_vec();
        r.focus = focus.cloned();
    }
}

fn send(iface: &NotificationsInterface, app: &str, summary: &str, body: &str, urgency: u8) -> u32 {
    let mut hints = HashMap::new();
    hints.insert("urgency".to_string(), zbus::zvariant::Value::U8(urgency));
    tokio::runtime::Runtime::new().unwrap().block_on(iface.notify(app.into(), 0, "".into(), summary.into(), body.into(), vec![], hints, -1))
}

#[test]
#[serial_test::serial] // they send notifications: the chime tests count the process-wide fake player
fn bl2190_toasts_are_live_regions_and_do_not_disturb_holds_back_normal_ones_only() {
    let _quiet = sankasi_toolkit::sound_theme::testing::FakePlayer::install(); // arrival chimes go to a fake player
    let rec = Arc::new(Mutex::new(Rec::default()));
    announce::set_thread_sink(Some(Box::new(FakeSink(rec.clone()))));
    let store = NotificationStore::new_ephemeral();
    let iface = NotificationsInterface::new(store.clone());

    // a normal and a critical notification: one announcement each, the right role, app name, summary and body
    let normal = send(&iface, "BL2190 Mail", "New message", "From Ana: lunch?", 1);
    let urgent = send(&iface, "BL2190 Battery", "Battery critical", "3% left", 2);
    announce::sync(&store); // another pass says nothing twice
    {
        let r = rec.lock().unwrap();
        assert_eq!(r.announced.len(), 2, "{:?}", r.announced);
        let (n, u) = (&r.announced[0], &r.announced[1]);
        assert_eq!((n.id, n.role), (normal, LiveRole::Status));
        assert_eq!((u.id, u.role), (urgent, LiveRole::Alert));
        assert_eq!(n.text, "BL2190 Mail: New message. From Ana: lunch?");
        assert_eq!(u.text, "BL2190 Battery: Battery critical. 3% left");
        assert_eq!((n.app_name.as_str(), n.summary.as_str(), n.body.as_str()), ("BL2190 Mail", "New message", "From Ana: lunch?"));
    }

    // Do Not Disturb: the normal toast is not announced, the critical one still is
    store.set_dnd(true);
    rec.lock().unwrap().announced.clear();
    send(&iface, "BL2190 Mail", "Second message", "later", 1);
    assert!(rec.lock().unwrap().announced.is_empty(), "nothing for a normal toast under Do Not Disturb");
    let urgent2 = send(&iface, "BL2190 Battery", "Shutting down", "1% left", 2);
    {
        let r = rec.lock().unwrap();
        assert_eq!(r.announced.len(), 1, "{:?}", r.announced);
        assert_eq!((r.announced[0].id, r.announced[0].role), (urgent2, LiveRole::Alert));
    }
    announce::set_thread_sink(None);
}

#[test]
#[serial_test::serial] // they send notifications: the chime tests count the process-wide fake player
fn bl2190_centre_items_carry_the_text_and_the_group_count() {
    let _quiet = sankasi_toolkit::sound_theme::testing::FakePlayer::install(); // arrival chimes go to a fake player
    let rec = Arc::new(Mutex::new(Rec::default()));
    announce::set_thread_sink(Some(Box::new(FakeSink(rec.clone()))));
    let store = NotificationStore::new_ephemeral();
    let iface = NotificationsInterface::new(store.clone());
    send(&iface, "BL2190 Chat", "One", "first", 1);
    send(&iface, "BL2190 Chat", "Two", "second", 1);
    send(&iface, "BL2190 Chat", "Three", "third", 1);
    send(&iface, "BL2190 Files", "Copied", "12 items", 1);
    let r = rec.lock().unwrap();
    let chat = r.centre.iter().find(|c| c.app_name == "BL2190 Chat").expect("a Chat group");
    assert_eq!(chat.count, 3);
    assert!(chat.name.contains("3 notifications"), "the group count is in the name: {}", chat.name);
    assert!(chat.name.contains("Three") && chat.name.contains("third"), "and the newest text: {}", chat.name);
    let files = r.centre.iter().find(|c| c.app_name == "BL2190 Files").unwrap();
    assert_eq!(files.name, "BL2190 Files: Copied. 12 items", "a single one is just its text");
    drop(r);
    announce::set_thread_sink(None);
}

#[test]
fn bl2190_the_published_tree_has_an_alert_a_status_and_the_centre_items() {
    use sankasi_toolkit::focus::Role;
    let store = NotificationStore::new_ephemeral();
    store.add_full("BL2190 App".into(), "Normal".into(), "<b>bold</b> body".into(), String::new(), Urgency::Normal, vec!["go".into(), "Go".into()], -1);
    store.add_full("BL2190 App".into(), "Urgent".into(), String::new(), String::new(), Urgency::Critical, vec![], -1);
    let live: Vec<Announcement> = store.active_toasts().iter().filter_map(|n| announce::announcement_for(n, false)).collect();
    let centre = announce::centre_items(&store.all_notifications());
    let focus = Focus { id: live[0].id, action: Some("go".into()), pressed: false };
    let tree = announce::tree_of(&live, &centre, Some(&focus));
    let status = tree.nodes.iter().find(|n| n.role == Role::Status).expect("a status live region");
    assert_eq!(status.name, "BL2190 App: Normal. bold body", "markup is not read out");
    assert!(tree.nodes.iter().any(|n| n.role == Role::Alert && n.name == "BL2190 App: Urgent"));
    assert!(tree.nodes.iter().any(|n| n.role == Role::Button && n.name == "Go" && n.focused), "the focused action is the focused node");
    let item = tree.nodes.iter().find(|n| n.role == Role::ListItem).unwrap();
    assert!(item.name.contains("2 notifications"), "{}", item.name);
    // published and read back, the roles survive
    let dir = std::env::temp_dir().join(format!("bl2190-{}", std::process::id()));
    let mut p = sankasi_a11y::Publisher::in_dir(&dir);
    assert!(p.publish(&tree));
    let back = sankasi_a11y::read_all(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(back.iter().any(|t| t.nodes.iter().any(|n| n.role == Role::Alert)) && back.iter().any(|t| t.nodes.iter().any(|n| n.role == Role::Status)));
}

// ---- NotificationClosed for every way a toast goes ----

#[test]
fn bl2189_every_close_sends_notification_closed_with_its_reason() {
    use crate::model::{CLOSED_BY_CALL, CLOSED_EXPIRED};
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    dbus_server::set_sink(Some(tx));
    let store = NotificationStore::new_ephemeral();
    // a click on the close cross or a swipe (dismiss_toast): reason 2
    let a = add(&store, "BL2189 Click", "Click", &[]);
    let _ = crate::handle_bar_request(&store, crate::model::BarRequest::DismissToast(a));
    assert_eq!(drain(&mut rx), vec![Out::Closed(a, CLOSED_DISMISSED)]);
    // a click on an action button: ActionInvoked, then the dismissal
    let b = add(&store, "BL2189 Click", "Button", &["bl2189-go", "Go"]);
    let _ = crate::handle_bar_request(&store, crate::model::BarRequest::InvokeAction(b, "bl2189-go".into()));
    store.dismiss_toast(b);
    assert_eq!(drain(&mut rx), vec![Out::Action(b, "bl2189-go".into()), Out::Closed(b, CLOSED_DISMISSED)]);
    // the countdown runs out: reason 1
    let c = store.add_full("BL2189 Timer".into(), "Short".into(), String::new(), String::new(), Urgency::Normal, vec![], 1000).0;
    store.expire_toasts_at(std::time::Instant::now() + std::time::Duration::from_secs(60));
    assert_eq!(drain(&mut rx), vec![Out::Closed(c, CLOSED_EXPIRED)]);
    store.expire_toasts_at(std::time::Instant::now() + std::time::Duration::from_secs(120));
    assert!(drain(&mut rx).is_empty(), "once");
    // the app closes it (CloseNotification): reason 3
    let d = add(&store, "BL2189 Call", "Call", &[]);
    store.close(d);
    assert_eq!(drain(&mut rx), vec![Out::Closed(d, CLOSED_BY_CALL)]);
    // a toast that is not on screen closes nothing
    store.dismiss_toast(d);
    store.close(999);
    assert!(drain(&mut rx).is_empty());
    dbus_server::set_sink(None);
}

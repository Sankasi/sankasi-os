#![cfg_attr(not(test), allow(dead_code))]
//! BL2190: toasts are announced to screen readers.
//!
//! Each toast is a live region: an `alert` for an urgent (critical) notification, a `status` for a normal one, carrying the app
//! name, the summary and the body. Do Not Disturb (manual, scheduled or a Focus) holds back the announcement of normal toasts only;
//! a critical one that gets through it is still spoken. The Notification Centre's list items expose the same text, one item per
//! app with the number of notifications in its group in the item's name.
//!
//! The words go to an `AccessibilitySink`. The real one (`TreeSink`) publishes this daemon's accessibility tree through
//! `sankasi-a11y` (`$XDG_RUNTIME_DIR/sankasi/a11y/sankasi-notifications.json`, which the AT-SPI provider and the AI driver read): a new live
//! node in it is what a screen reader speaks. A test hands in a fake sink.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::model::{Notification, NotificationStore, Urgency};
use crate::toast_keys::Focus;

/// The kind of live region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveRole {
    /// urgent: interrupts what is being read
    Alert,
    /// normal: spoken when the reader is idle
    Status,
}

/// One toast's announcement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Announcement {
    pub id: u32,
    pub role: LiveRole,
    pub app_name: String,
    pub summary: String,
    pub body: String,
    /// what is read: "App: summary. body"
    pub text: String,
    /// the action buttons shown on the toast (key, label)
    pub actions: Vec<(String, String)>,
}

/// A Notification Centre list item: one app's group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CentreItem {
    pub app_name: String,
    /// notifications of that app in the centre
    pub count: usize,
    /// the accessible name: the text of the newest, and "N notifications" when the group has more than one
    pub name: String,
}

/// Where announcements go.
pub trait AccessibilitySink {
    /// A live region has a new message (a screen reader speaks it once).
    fn announce(&mut self, a: &Announcement);
    /// The tree as it is now: the live regions on screen, the centre's list items and where the keyboard focus is.
    fn update(&mut self, live: &[Announcement], centre: &[CentreItem], focus: Option<&Focus>);
}

/// The notification's text with any markup tags dropped.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

/// "App: summary. body" (the body is left out when empty).
fn read_out(app: &str, summary: &str, body: &str) -> String {
    let (summary, body) = (plain(summary), plain(body));
    let mut t = if app.is_empty() { summary } else { format!("{app}: {summary}") };
    if !body.is_empty() {
        if !t.ends_with(['.', '!', '?']) {
            t.push('.');
        }
        t.push(' ');
        t.push_str(&body);
    }
    t
}

/// The announcement of a toast, or None when Do Not Disturb holds it back (normal and low urgency only).
pub fn announcement_for(n: &Notification, dnd_effective: bool) -> Option<Announcement> {
    let role = if n.urgency == Urgency::Critical { LiveRole::Alert } else { LiveRole::Status };
    if dnd_effective && role == LiveRole::Status {
        return None;
    }
    let keys = crate::toast_action_keys(n);
    let labels = crate::toast_action_labels(n);
    Some(Announcement {
        id: n.id,
        role,
        app_name: n.app_name.clone(),
        summary: plain(&n.summary),
        body: plain(&n.body),
        text: read_out(&n.app_name, &n.summary, &n.body),
        actions: keys.into_iter().zip(labels).collect(),
    })
}

/// The centre's list items, newest group first: one per app, named with the group's count when it holds more than one.
pub fn centre_items(all: &[Notification]) -> Vec<CentreItem> {
    let mut order: Vec<&str> = Vec::new();
    for n in all {
        if !order.contains(&n.app_name.as_str()) {
            order.push(&n.app_name);
        }
    }
    order
        .into_iter()
        .map(|app| {
            let group: Vec<&Notification> = all.iter().filter(|n| n.app_name == app).collect();
            let newest = group[0];
            let text = read_out(app, &newest.summary, &newest.body);
            let name = if group.len() > 1 { format!("{app}, {} notifications. {}", group.len(), text.strip_prefix(&format!("{app}: ")).unwrap_or(&text)) } else { text };
            CentreItem { app_name: app.to_string(), count: group.len(), name }
        })
        .collect()
}

/// Watches the toasts and the centre and tells the sink: each toast once (again when its text changes: a replace or a group
/// summary updating), none for what Do Not Disturb holds back.
#[derive(Default)]
pub struct Announcer {
    spoken: HashMap<u32, String>,
    focus: Option<Focus>,
}

impl Announcer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Where the keyboard focus is (shown as the focused node in the tree).
    pub fn set_focus(&mut self, focus: Option<Focus>) {
        self.focus = focus;
    }

    /// One pass: announce the toasts that are new, then hand the sink the tree as it is.
    pub fn sync(&mut self, store: &NotificationStore, sink: &mut dyn AccessibilitySink) {
        let dnd = store.dnd_effective();
        let toasts = store.active_toasts();
        let live: Vec<Announcement> = toasts.iter().filter_map(|n| announcement_for(n, dnd)).collect();
        for a in &live {
            if self.spoken.get(&a.id) != Some(&a.text) {
                self.spoken.insert(a.id, a.text.clone());
                sink.announce(a);
            }
        }
        // what has left the screen is forgotten (a reused id is spoken afresh)
        self.spoken.retain(|id, _| toasts.iter().any(|n| n.id == *id));
        sink.update(&live, &centre_items(&store.all_notifications()), self.focus.as_ref());
    }
}

/// The sink that publishes the daemon's accessibility tree.
pub struct TreeSink {
    publisher: sankasi_a11y::Publisher,
}

impl TreeSink {
    pub fn new() -> Self {
        TreeSink { publisher: sankasi_a11y::Publisher::new() }
    }
}

fn node(key: String, role: sankasi_toolkit::focus::Role, name: String, parent: Option<String>, focused: bool) -> sankasi_a11y::Node {
    sankasi_a11y::Node {
        key,
        role,
        name,
        bounds: sankasi_toolkit::Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 },
        enabled: true,
        focused,
        parent,
        selected: false,
        text: None,
        value: None,
    }
}

/// The tree of the toasts and the centre.
pub fn tree_of(live: &[Announcement], centre: &[CentreItem], focus: Option<&Focus>) -> sankasi_a11y::Tree {
    use sankasi_toolkit::focus::Role;
    let mut nodes = Vec::new();
    for a in live {
        let key = format!("toast-{}", a.id);
        let on_toast = focus.is_some_and(|f| f.id == a.id && f.action.is_none());
        nodes.push(node(key.clone(), if a.role == LiveRole::Alert { Role::Alert } else { Role::Status }, a.text.clone(), None, on_toast));
        for (akey, label) in &a.actions {
            let on = focus.is_some_and(|f| f.id == a.id && f.action.as_deref() == Some(akey.as_str()));
            nodes.push(node(format!("toast-{}-{akey}", a.id), Role::Button, label.clone(), Some(key.clone()), on));
        }
    }
    nodes.push(node("centre".into(), Role::List, "Notification Centre".into(), None, false));
    for (i, c) in centre.iter().enumerate() {
        nodes.push(node(format!("centre-{i}"), Role::ListItem, c.name.clone(), Some("centre".into()), false));
    }
    sankasi_a11y::Tree::new("sankasi-notifications", "Notifications", nodes)
}

impl AccessibilitySink for TreeSink {
    fn announce(&mut self, _a: &Announcement) {
        // the live node appears in the tree `update` publishes right after
    }
    fn update(&mut self, live: &[Announcement], centre: &[CentreItem], focus: Option<&Focus>) {
        self.publisher.publish(&tree_of(live, centre, focus));
    }
}

struct Global {
    announcer: Announcer,
    sink: Box<dyn AccessibilitySink + Send>,
}

static GLOBAL: Mutex<Option<Global>> = Mutex::new(None);

thread_local! {
    /// A test's own sink for the calls made on its thread (the tests run in parallel; the process's sink is shared).
    static OVERRIDE: std::cell::RefCell<Option<Global>> = const { std::cell::RefCell::new(None) };
}

/// Use `sink` for the calls made on this thread (a test's fake); None goes back to the process's sink.
pub fn set_thread_sink(sink: Option<Box<dyn AccessibilitySink + Send>>) {
    OVERRIDE.with(|o| *o.borrow_mut() = sink.map(|sink| Global { announcer: Announcer::new(), sink }));
}

fn with_global(f: impl FnOnce(&mut Global)) {
    let mut f = Some(f);
    OVERRIDE.with(|o| {
        if let Some(g) = o.borrow_mut().as_mut() {
            (f.take().unwrap())(g);
        }
    });
    if let Some(f) = f {
        let mut g = GLOBAL.lock().unwrap();
        f(g.get_or_insert_with(|| Global { announcer: Announcer::new(), sink: Box::new(TreeSink::new()) }));
    }
}

/// The live pass: called when a notification arrives, when the toasts change and every couple of seconds.
pub fn sync(store: &NotificationStore) {
    with_global(|g| g.announcer.sync(store, g.sink.as_mut()));
}

/// The keyboard focus moved: the tree shows it.
pub fn set_focus(store: &NotificationStore, focus: Option<Focus>) {
    with_global(|g| {
        g.announcer.set_focus(focus);
        g.announcer.sync(store, g.sink.as_mut());
    });
}

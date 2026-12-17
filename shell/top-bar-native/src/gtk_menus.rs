//! BL9871 item 4: the menus of a GTK app. They are not a `com.canonical.dbusmenu`: the items are an `org.gtk.Menus` (a list of menus
//! whose items link to sections and submenus), what they do is an action of an `org.gtk.Actions`: `app.` ones of the application, `win.`
//! ones of the window, `unity.` ones of appmenu-gtk-module, which exports a GTK 3 app's own menu bar this way beside the menu.
//!
//! `read` makes the same `MenuEntry` tree of it as a dbusmenu gives, so the rest of the bar does not know the difference.

use crate::sni::{MenuEntry, MenuKind};
use std::collections::{HashMap, HashSet};
use zbus::zvariant::{OwnedValue, Value};
use zbus::Connection;

const MENUS: &str = "org.gtk.Menus";
pub const ACTIONS: &str = "org.gtk.Actions";
/// Menus deeper than this, or a menu with more groups, are not read: an app may link a menu into itself.
const DEEPEST: usize = 8;
const MOST_GROUPS: usize = 512;

/// Where a window's menu and its actions are.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Address {
    pub menubar: String,
    /// `app.` actions
    pub app: String,
    /// `win.` actions
    pub window: String,
    /// `unity.` actions
    pub unity: String,
}

impl Address {
    fn actions_at(&self, prefix: &str) -> Option<&str> {
        let p = match prefix {
            "app" => &self.app,
            "win" => &self.window,
            "unity" => &self.unity,
            _ => return None,
        };
        (!p.is_empty()).then_some(p.as_str())
    }

    /// Whether a signal from `path` is about this menu.
    pub fn has(&self, path: &str) -> bool {
        !path.is_empty() && [&self.menubar, &self.app, &self.window, &self.unity].iter().any(|p| *p == path)
    }
}

type Item = HashMap<String, OwnedValue>;
/// (group, menu) -> its items
type Menus = HashMap<(u32, u32), Vec<Item>>;

struct Action {
    enabled: bool,
    state: Option<OwnedValue>,
}

/// What a row does, by the id its `MenuEntry` got.
#[derive(Debug)]
struct Does {
    /// the action with its prefix
    action: String,
    target: Option<OwnedValue>,
}

/// One window's menu as it was read last.
#[derive(Default)]
pub struct GtkMenu {
    /// a row keeps its id while the app changes the menu: (group, menu, place)
    ids: HashMap<(u32, u32, usize), i32>,
    does: HashMap<i32, Does>,
    /// the `submenu-action` of a row that opens a menu: the app fills the menu when this is set
    opens: HashMap<i32, String>,
    /// groups the app sends changes of
    started: HashSet<u32>,
}

fn unwrap<'a>(v: &'a Value<'a>) -> &'a Value<'a> {
    match v {
        Value::Value(inner) => unwrap(inner),
        v => v,
    }
}

fn text(i: &Item, key: &str) -> Option<String> {
    match unwrap(i.get(key)?) {
        Value::Str(s) => Some(s.to_string()),
        _ => None,
    }
}

fn link(i: &Item, key: &str) -> Option<(u32, u32)> {
    match unwrap(i.get(key)?) {
        Value::Structure(s) => match s.fields() {
            [Value::U32(g), Value::U32(m)] => Some((*g, *m)),
            _ => None,
        },
        _ => None,
    }
}

/// A GTK accelerator ("<Primary><Shift>t") as the menu shows it ("Ctrl+Shift+T").
fn accel(a: &str) -> String {
    let (mut names, mut rest) = (Vec::new(), a);
    while let Some((m, r)) = rest.strip_prefix('<').and_then(|r| r.split_once('>')) {
        names.push(match m.to_ascii_lowercase().as_str() {
            "primary" | "control" | "ctrl" | "ctl" => "Ctrl",
            "shift" | "shft" => "Shift",
            "alt" | "mod1" => "Alt",
            "super" | "meta" => "Super",
            _ => return String::new(),
        });
        rest = r;
    }
    let key = match rest {
        "" => return String::new(),
        "plus" | "KP_Add" => "+".to_string(),
        "minus" | "KP_Subtract" => "-".into(),
        "equal" => "=".into(),
        "comma" => ",".into(),
        "period" => ".".into(),
        "slash" => "/".into(),
        "question" => "?".into(),
        "Escape" => "Esc".into(),
        "Delete" => "Del".into(),
        "Return" => "Enter".into(),
        "Page_Up" => "PgUp".into(),
        "Page_Down" => "PgDn".into(),
        "space" => "Space".into(),
        k if k.chars().count() == 1 => k.to_uppercase(),
        k => k.replace('_', " "),
    };
    let mut out: Vec<&str> = names;
    // as the other menus show it: Ctrl, Alt, Shift, whatever order the app has
    out.sort_by_key(|n| ["Super", "Ctrl", "Alt", "Shift"].iter().position(|x| x == n));
    out.push(&key);
    out.join("+")
}

impl GtkMenu {
    fn id(&mut self, at: (u32, u32, usize)) -> i32 {
        let next = self.ids.len() as i32 + 1;
        *self.ids.entry(at).or_insert(next)
    }

    /// The items of the menu `at`, its sections one after the other with a line between them.
    fn entries(&mut self, menus: &Menus, actions: &HashMap<String, Action>, at: (u32, u32), depth: usize) -> Vec<MenuEntry> {
        let mut out: Vec<MenuEntry> = Vec::new();
        let Some(items) = menus.get(&at).filter(|_| depth < DEEPEST) else { return out };
        for (n, i) in items.iter().enumerate() {
            let id = self.id((at.0, at.1, n));
            if let Some(section) = link(i, ":section") {
                let rows = self.entries(menus, actions, section, depth + 1);
                // (the menu bar itself is sections of top-level menus: no lines there)
                if !rows.is_empty() && !out.is_empty() && depth > 0 {
                    out.push(line(id));
                }
                out.extend(rows);
                if depth > 0 && items.len() > n + 1 && link(&items[n + 1], ":section").is_none() && !out.is_empty() {
                    out.push(line(-id));
                }
                continue;
            }
            let Some(label) = text(i, "label").map(|l| crate::sni::clean_label(&l)).filter(|l| !l.is_empty()) else { continue };
            let name = text(i, "action");
            let action = name.as_ref().and_then(|a| actions.get(a));
            match text(i, "hidden-when").as_deref() {
                Some("action-missing") if action.is_none() => continue,
                Some("action-disabled") if !action.is_some_and(|a| a.enabled) => continue,
                Some("macos-menubar") => continue,
                _ => {}
            }
            if let Some(sub) = link(i, ":submenu") {
                if let Some(a) = text(i, "submenu-action") {
                    self.opens.insert(id, a);
                }
                let children = self.entries(menus, actions, sub, depth + 1);
                out.push(MenuEntry { id, label, enabled: true, kind: MenuKind::Normal, checked: false, icon_name: String::new(), shortcut: String::new(), submenu: true, children });
                continue;
            }
            let target = i.get("target").and_then(|t| t.try_clone().ok());
            let (mut kind, mut checked) = (MenuKind::Normal, false);
            if let Some(state) = action.and_then(|a| a.state.as_ref()) {
                match (unwrap(state), target.as_ref().map(|t| unwrap(t))) {
                    (Value::Bool(b), None) => (kind, checked) = (MenuKind::Check, *b),
                    (s, Some(t)) => (kind, checked) = (MenuKind::Radio, s == t),
                    _ => {}
                }
            }
            out.push(MenuEntry {
                id,
                label,
                enabled: action.is_some_and(|a| a.enabled),
                kind,
                checked,
                icon_name: String::new(),
                shortcut: text(i, "accel").map(|a| accel(&a)).unwrap_or_default(),
                submenu: false,
                children: vec![],
            });
            if let Some(action) = name {
                self.does.insert(id, Does { action, target });
            }
        }
        out
    }

    /// Read the menu at `at` of `bus`. None when the app does not answer.
    pub async fn read(&mut self, conn: &Connection, bus: &str, at: &Address) -> Option<Vec<MenuEntry>> {
        let before = std::mem::take(&mut self.started);
        let (mut menus, mut want) = (Menus::new(), vec![0u32]);
        while !want.is_empty() {
            let reply = call(conn, bus, &at.menubar, MENUS, "Start", &(&want,)).await?;
            let got: Vec<(u32, u32, Vec<Item>)> = reply.body().deserialize().ok()?;
            self.started.extend(want.drain(..));
            for (g, m, items) in got {
                for i in &items {
                    for (g, _) in [":section", ":submenu"].iter().filter_map(|k| link(i, k)) {
                        if !self.started.contains(&g) && !want.contains(&g) && self.started.len() + want.len() < MOST_GROUPS {
                            want.push(g);
                        }
                    }
                }
                menus.insert((g, m), items);
            }
        }
        // each Start counts: one is left of this read, none of the one before
        let before: Vec<u32> = before.into_iter().collect();
        if !before.is_empty() {
            let _ = call(conn, bus, &at.menubar, MENUS, "End", &(&before,)).await;
        }
        let mut actions = HashMap::new();
        for prefix in ["app", "win", "unity"] {
            let Some(path) = at.actions_at(prefix) else { continue };
            let Some(reply) = call(conn, bus, path, ACTIONS, "DescribeAll", &()).await else { continue };
            let body = reply.body();
            let Ok(all) = body.deserialize::<HashMap<String, (bool, zbus::zvariant::Signature<'_>, Vec<Value<'_>>)>>() else { continue };
            for (name, (enabled, _, state)) in all {
                let state = state.first().and_then(|s| OwnedValue::try_from(s).ok());
                actions.insert(format!("{prefix}.{name}"), Action { enabled, state });
            }
        }
        self.does.clear();
        self.opens.clear();
        Some(self.entries(&menus, &actions, (0, 0), 0))
    }

    /// The person chose the row `id`. False when it does nothing or the app did not take it.
    pub async fn click(&self, conn: &Connection, bus: &str, at: &Address, id: i32) -> bool {
        let Some(d) = self.does.get(&id) else { return false };
        let Some((path, name)) = d.action.split_once('.').and_then(|(p, n)| Some((at.actions_at(p)?, n))) else { return false };
        let target: Vec<&Value> = d.target.iter().map(|t| unwrap(t)).collect();
        call(conn, bus, path, ACTIONS, "Activate", &(name, target, HashMap::<&str, Value>::new())).await.is_some()
    }

    /// The person opened the menu `id`: the app may fill it now.
    pub async fn opened(&self, conn: &Connection, bus: &str, at: &Address, id: i32) {
        let Some((path, name)) = self.opens.get(&id).and_then(|a| a.split_once('.')).and_then(|(p, n)| Some((at.actions_at(p)?, n))) else { return };
        for on in [true, false] {
            let _ = call(conn, bus, path, ACTIONS, "SetState", &(name, Value::from(on), HashMap::<&str, Value>::new())).await;
        }
    }
}

fn line(id: i32) -> MenuEntry {
    MenuEntry { id, label: String::new(), enabled: false, kind: MenuKind::Separator, checked: false, icon_name: String::new(), shortcut: String::new(), submenu: false, children: vec![] }
}

/// As the registrar's: an app that hangs must not hold up the others' menus.
async fn call<B>(conn: &Connection, bus: &str, path: &str, interface: &str, method: &str, body: &B) -> Option<zbus::Message>
where
    B: serde::ser::Serialize + zbus::zvariant::DynamicType,
{
    tokio::time::timeout(std::time::Duration::from_secs(3), conn.call_method(Some(bus), path, Some(interface), method, body)).await.ok()?.ok()
}

/// appmenu-gtk-module's menus of the process `pid`: their bus name and addresses in the order of its windows. The module exports them here
/// whether or not it could name them to the compositor.
pub async fn of_module(conn: &Connection, pid: u32) -> Vec<(String, Address)> {
    const AT: &str = "/org/appmenu/gtk/window/menus/menubar";
    let dbus = "org.freedesktop.DBus";
    let mut out = Vec::new();
    let Some(names) = call(conn, dbus, "/org/freedesktop/DBus", dbus, "ListNames", &()).await.and_then(|r| r.body().deserialize::<Vec<String>>().ok()) else { return out };
    for bus in names.iter().filter(|n| n.starts_with(':')) {
        let owner = call(conn, dbus, "/org/freedesktop/DBus", dbus, "GetConnectionUnixProcessID", &(bus,)).await;
        if owner.and_then(|r| r.body().deserialize::<u32>().ok()) != Some(pid) {
            continue;
        }
        let Some(xml) = call(conn, bus, AT, "org.freedesktop.DBus.Introspectable", "Introspect", &()).await.and_then(|r| r.body().deserialize::<String>().ok()) else { continue };
        let mut n: Vec<u32> = xml.split("<node name=\"").skip(1).filter_map(|s| s.split('"').next()?.parse().ok()).collect();
        n.sort();
        out.extend(n.into_iter().map(|n| (bus.clone(), Address { menubar: format!("{AT}/{n}"), unity: format!("{AT}/{n}"), ..Default::default() })));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl9871_a_gtk_accelerator_reads_like_the_others() {
        for (a, b) in [("<Primary>s", "Ctrl+S"), ("<Shift><Control>t", "Ctrl+Shift+T"), ("F11", "F11"), ("<Alt>Left", "Alt+Left"), ("<Primary>plus", "Ctrl++"), ("", ""), ("<Hyper>x", ""), ("<Primary>Page_Down", "Ctrl+PgDn")] {
            assert_eq!(accel(a), b, "{a}");
        }
    }

    fn v<'a>(x: impl Into<Value<'a>>) -> OwnedValue {
        OwnedValue::try_from(x.into()).unwrap()
    }

    fn item(p: Vec<(&str, OwnedValue)>) -> Item {
        p.into_iter().map(|(k, x)| (k.to_string(), x)).collect()
    }

    #[test]
    fn bl9871_sections_submenus_and_states_become_rows() {
        let act = |enabled, state: Option<OwnedValue>| Action { enabled, state };
        let actions = HashMap::from([
            ("win.save".to_string(), act(false, None)),
            ("win.wrap".into(), act(true, Some(v(true)))),
            ("app.size".into(), act(true, Some(v("big")))),
            ("app.quit".into(), act(true, None)),
        ]);
        let menus: Menus = HashMap::from([
            ((0, 0), vec![item(vec![("label", v("_File")), (":submenu", v((1u32, 0u32)))]), item(vec![("label", v("_Loop")), (":submenu", v((0u32, 0u32)))])]),
            ((1, 0), vec![item(vec![(":section", v((1u32, 1u32)))]), item(vec![(":section", v((1u32, 2u32)))]), item(vec![(":section", v((9u32, 9u32)))])]),
            ((1, 1), vec![
                item(vec![("label", v("_Save")), ("action", v("win.save")), ("accel", v("<Primary>s"))]),
                item(vec![("label", v("Gone")), ("action", v("win.none")), ("hidden-when", v("action-missing"))]),
                item(vec![("label", v("Wrap")), ("action", v("win.wrap"))]),
            ]),
            ((1, 2), vec![
                item(vec![("label", v("Small")), ("action", v("app.size")), ("target", v("small"))]),
                item(vec![("label", v("Big")), ("action", v("app.size")), ("target", v("big"))]),
                item(vec![("label", v("Quit")), ("action", v("app.quit"))]),
            ]),
        ]);
        let mut g = GtkMenu::default();
        let e = g.entries(&menus, &actions, (0, 0), 0);
        assert_eq!(e[0].label, "File");
        let rows: Vec<_> = e[0].children.iter().map(|r| (r.label.as_str(), r.enabled, r.kind.clone(), r.checked)).collect();
        assert_eq!(rows, [
            ("Save", false, MenuKind::Normal, false),
            ("Wrap", true, MenuKind::Check, true),
            ("", false, MenuKind::Separator, false),
            ("Small", true, MenuKind::Radio, false),
            ("Big", true, MenuKind::Radio, true),
            ("Quit", true, MenuKind::Normal, false),
        ]);
        assert_eq!(e[0].children[0].shortcut, "Ctrl+S");
        let big = e[0].children[4].id;
        assert_eq!(g.does[&big].action, "app.size");
        assert_eq!(g.entries(&menus, &actions, (0, 0), 0), e, "the rows keep their ids; a menu linked into itself ends");
    }
}

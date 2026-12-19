//! A12: the status-notifier tray model: what each StatusNotifierItem shows (icon by theme name or by pixmap, title, status,
//! menu) and the shared state the bar reads. The D-Bus side (the org.kde.StatusNotifierWatcher service, the host and the
//! item and dbusmenu calls) is `sni_host`; this file is pure data and parsing, so it is tested without a bus.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::sync::{Arc, Mutex};

/// One tray entry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrayItem {
    /// Bus name of the item (unique or well-known).
    pub bus_name: String,
    /// Object path of the item (usually `/StatusNotifierItem`).
    pub object_path: String,
    /// The item's `Id` (stable per app, e.g. "slack").
    pub id: String,
    /// `IconName`: a name in the icon theme or an absolute path.
    pub icon_name: String,
    /// `IconPixmap` when the app draws its own icon: width, height and premultiplied RGBA (what tiny-skia stores).
    pub pixmap: Option<(u32, u32, Vec<u8>)>,
    /// BL9950: every `IconPixmap` the item offers, smallest first (premultiplied RGBA); the bar picks per output scale.
    pub pixmaps: Vec<(u32, u32, Vec<u8>)>,
    pub title: String,
    pub tooltip: String,
    /// "Passive" (may be hidden), "Active", "NeedsAttention".
    pub status: String,
    pub attention_icon_name: String,
    /// The item has no Activate of its own: a click opens its menu.
    pub item_is_menu: bool,
    /// dbusmenu object path (empty: no menu).
    pub menu_path: String,
    /// BL10043: the item's process, from its `DbusIDL` ("UnixProcess:<pid>": Electron and the KDE/Flutter
    /// implementations export it). 0 when the sender does not say: the item leaving the session bus then decides
    /// whether the app is gone.
    pub pid: u32,
    /// BL10043: the item's `DesktopIds` (joined with ';') — the installed app's desktop id ("com.slack.Slack")
    /// when the app tells us, so its bar icon can be matched to its installed entry.
    pub desktop_id: String,
}

impl TrayItem {
    /// The registry key: `bus/path`.
    pub fn key(&self) -> String {
        format!("{}{}", self.bus_name, self.object_path)
    }

    /// Shown in the bar (a Passive item is kept out of it).
    pub fn visible(&self) -> bool {
        self.status != "Passive"
    }

    /// The icon name to draw now: the attention icon while the item needs attention and has one.
    pub fn icon_to_draw(&self) -> &str {
        if self.status == "NeedsAttention" && !self.attention_icon_name.is_empty() {
            &self.attention_icon_name
        } else {
            &self.icon_name
        }
    }
}

/// What a menu entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    Normal,
    Separator,
    Check,
    Radio,
}

/// One com.canonical.dbusmenu node.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuEntry {
    pub id: i32,
    pub label: String,
    pub enabled: bool,
    pub kind: MenuKind,
    pub checked: bool,
    pub icon_name: String,
    /// the item's keyboard shortcut as the app exports it ("Ctrl+Shift+T"), or empty
    pub shortcut: String,
    /// the item opens a submenu; with no `children` the app fills it when it is told it is about to show (Electron)
    pub submenu: bool,
    pub children: Vec<MenuEntry>,
}

/// An opened menu.
#[derive(Clone, Debug, PartialEq)]
pub struct TrayMenu {
    pub bus_name: String,
    pub menu_path: String,
    pub entries: Vec<MenuEntry>,
}

/// A request from the bar to the host thread.
#[derive(Clone, Debug, PartialEq)]
pub enum TrayCmd {
    Activate { key: String, x: i32, y: i32 },
    SecondaryActivate { key: String, x: i32, y: i32 },
    ContextMenu { key: String, x: i32, y: i32 },
    Scroll { key: String, delta: i32, horizontal: bool },
    /// Fetch the item's dbusmenu layout into `TrayState::menu`.
    OpenMenu { key: String },
    /// Click menu entry `id` of an item's menu.
    MenuClick { key: String, id: i32 },
}

/// Shared tray state: written by the host thread, read by the bar.
#[derive(Clone, Default)]
pub struct TrayState {
    inner: Arc<Mutex<TrayInner>>,
}

#[derive(Default)]
struct TrayInner {
    items: Vec<TrayItem>,
    menu: Option<TrayMenu>,
    /// Bumped when a menu arrives, so the bar notices a new one even when it equals the last.
    menu_seq: u64,
    tx: Option<tokio::sync::mpsc::UnboundedSender<TrayCmd>>,
    /// The host is running and has a watcher (ours or another's).
    online: bool,
}

impl TrayState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn items(&self) -> Vec<TrayItem> {
        self.inner.lock().unwrap().items.clone()
    }

    pub fn set_items(&self, items: Vec<TrayItem>) {
        self.inner.lock().unwrap().items = items;
    }

    pub fn item(&self, key: &str) -> Option<TrayItem> {
        self.inner.lock().unwrap().items.iter().find(|i| i.key() == key).cloned()
    }

    pub fn menu(&self) -> Option<(u64, TrayMenu)> {
        let g = self.inner.lock().unwrap();
        g.menu.clone().map(|m| (g.menu_seq, m))
    }

    pub fn set_menu(&self, m: Option<TrayMenu>) {
        let mut g = self.inner.lock().unwrap();
        g.menu = m;
        g.menu_seq += 1;
    }

    pub fn set_sender(&self, tx: Option<tokio::sync::mpsc::UnboundedSender<TrayCmd>>) {
        self.inner.lock().unwrap().tx = tx;
    }

    pub fn set_online(&self, on: bool) {
        self.inner.lock().unwrap().online = on;
    }

    pub fn online(&self) -> bool {
        self.inner.lock().unwrap().online
    }

    /// Send a request to the host thread; false when it is not running.
    pub fn send(&self, cmd: TrayCmd) -> bool {
        self.inner.lock().unwrap().tx.as_ref().is_some_and(|tx| tx.send(cmd).is_ok())
    }
}

/// Start the host thread (the watcher service and the item and menu calls).
pub fn spawn_watcher(state: TrayState) {
    crate::sni_host::spawn(state);
}

// ---- pure parsing ----

/// The registry key for what an item passed to `RegisterStatusNotifierItem`: a bare bus name gets the default path; an object
/// path belongs to the sender; `bus/path` is already a key.
pub fn normalize_item(service: &str, sender: &str) -> String {
    if service.starts_with('/') {
        format!("{sender}{service}")
    } else if service.contains('/') {
        service.to_string()
    } else {
        format!("{service}/StatusNotifierItem")
    }
}

/// Split a key into (bus name, object path).
pub fn split_key(key: &str) -> (String, String) {
    match key.find('/') {
        Some(i) => (key[..i].to_string(), key[i..].to_string()),
        None => (key.to_string(), "/StatusNotifierItem".to_string()),
    }
}

/// SNI pixmaps are ARGB32 in network byte order (A, R, G, B per pixel); tiny-skia wants premultiplied RGBA.
pub fn argb_to_premul_rgba(w: u32, h: u32, argb: &[u8]) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || argb.len() < (w as usize) * (h as usize) * 4 {
        return None;
    }
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for p in argb.chunks_exact(4).take((w * h) as usize) {
        let (a, r, g, b) = (p[0] as u32, p[1] as u32, p[2] as u32, p[3] as u32);
        let m = |c: u32| ((c * a + 127) / 255) as u8;
        out.extend_from_slice(&[m(r), m(g), m(b), a as u8]);
    }
    Some(out)
}

/// Every pixmap an item offers with a whole buffer (BL9950: kept as a list; the bar picks per output scale).
pub fn valid_pixmaps(sizes: Vec<(u32, u32, Vec<u8>)>) -> Vec<(u32, u32, Vec<u8>)> {
    let mut sizes = sizes;
    sizes.retain(|(w, h, d)| *w > 0 && *h > 0 && d.len() >= (*w as usize) * (*h as usize) * 4);
    sizes.sort_by_key(|(w, _, _)| *w);
    sizes
}

/// The best of the pixmaps an item offers for a `want` px icon: the smallest that is at least that big, else the biggest.
pub fn pick_pixmap(mut sizes: Vec<(u32, u32, Vec<u8>)>, want: u32) -> Option<(u32, u32, Vec<u8>)> {
    sizes = valid_pixmaps(sizes);
    let i = sizes.iter().position(|(w, ..)| *w >= want).or(sizes.len().checked_sub(1))?;
    Some(sizes.swap_remove(i))
}

/// BL9950 (design review 15 Dec 9:03 PM on PC5: Slack's tray icon is blurry): the tray art an item offers at `target` logical px on a
/// `scale` output: the smallest pixmap whose width is at least the target in device px (the closest size >= target; a 16 px
/// pixmap for a 16 px target, a 22 or 32 px one for 2x), else the biggest one it has. A pixmap smaller than the target is
/// never chosen while a bigger one exists, so the bar never upscales a small pixmap when the item offered a bigger one.
pub fn pick_pixmap_for<'a>(target: f32, scale: f32, pixmaps: &'a [(u32, u32, Vec<u8>)]) -> Option<&'a (u32, u32, Vec<u8>)> {
    let want = (target * scale).ceil().max(1.0) as u32;
    // the smallest offered size >= the target (sizes ascending), else the biggest offered
    let sizes = |pixmaps: &'a [(u32, u32, Vec<u8>)]| {
        pixmaps.iter().filter(|(w, h, d)| *w > 0 && *h > 0 && d.len() >= (*w as usize) * (*h as usize) * 4)
    };
    sizes(pixmaps).filter(|(w, ..)| *w >= want).min_by_key(|(w, ..)| *w)
        .or_else(|| sizes(pixmaps).max_by_key(|(w, ..)| *w))
}

/// BL9950: what the bar shows of the items: it draws again when this changes. The pictures count by their pixels: an app's unread badge comes
/// as another picture of the same size.
pub fn items_signature(items: &[TrayItem]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut s = std::collections::hash_map::DefaultHasher::new();
    items.len().hash(&mut s);
    for i in items {
        (&i.bus_name, &i.icon_name, &i.title, &i.status, &i.pixmaps).hash(&mut s);
    }
    s.finish()
}

/// A dbusmenu label: `_` marks a mnemonic (`__` is a literal underscore).
pub fn clean_label(raw: &str) -> String {
    let mut out = String::new();
    let mut it = raw.chars().peekable();
    while let Some(c) = it.next() {
        if c == '_' {
            if it.peek() == Some(&'_') {
                out.push('_');
                it.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// One displayed row of a menu: a leaf, a separator, or a submenu header (its children follow, one level in).
#[derive(Clone, Debug, PartialEq)]
pub struct MenuRow {
    pub depth: usize,
    pub entry: MenuEntry,
    /// A submenu header: shown as a muted label, not chosen.
    pub header: bool,
}

impl MenuRow {
    /// Can be chosen: enabled, not a separator, not a header.
    pub fn selectable(&self) -> bool {
        self.entry.enabled && self.entry.kind != MenuKind::Separator && !self.header
    }
}

/// Flatten a menu for display.
pub fn menu_rows(entries: &[MenuEntry]) -> Vec<MenuRow> {
    fn walk(e: &[MenuEntry], depth: usize, out: &mut Vec<MenuRow>) {
        for x in e {
            let mut entry = x.clone();
            entry.children = Vec::new();
            out.push(MenuRow { depth, entry, header: !x.children.is_empty() });
            walk(&x.children, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    walk(entries, 0, &mut out);
    out
}

pub const MENU_W: f32 = 260.0;
pub const MENU_PAD: f32 = 8.0;
pub const MENU_ROW_H: f32 = 30.0;
pub const MENU_SEP_H: f32 = 9.0;
pub const OVERFLOW_W: f32 = 240.0;
pub const OVERFLOW_ROW_H: f32 = 34.0;

/// Where each row of a flattened menu sits, popup-local: (top, height), and the popover's height.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuLayout {
    pub rows: Vec<(f32, f32)>,
    pub height: f32,
}

/// Rows of 30 px, separators of 9 px, 8 px padding; no entries (still loading, or an empty menu) is one 30 px row.
pub fn menu_layout(flat: &[MenuRow]) -> MenuLayout {
    let mut y = MENU_PAD;
    let mut rows = Vec::new();
    for r in flat {
        let h = if r.entry.kind == MenuKind::Separator { MENU_SEP_H } else { MENU_ROW_H };
        rows.push((y, h));
        y += h;
    }
    if flat.is_empty() {
        y += MENU_ROW_H;
    }
    MenuLayout { rows, height: (y + MENU_PAD).ceil() }
}

/// BL1528: rows the hidden-apps popover shows at once; more than this scrolls (the window follows the selection).
pub const APP_OVERFLOW_VISIBLE_ROWS: usize = 12;

/// BL1528: index of the first visible row of the hidden-apps list when `selected` is the keyboard cursor.
pub fn app_overflow_first(selected: i32, total: usize) -> usize {
    let vis = APP_OVERFLOW_VISIBLE_ROWS;
    if total <= vis { return 0; }
    (selected.max(0) as usize + 1).saturating_sub(vis).min(total - vis)
}

/// BL1528: the keyboard cursor after one wheel / touchpad scroll event (`value` > 0 scrolls down, like Axis events), kept
/// inside the list. The visible window follows the cursor (`app_overflow_first`).
pub fn app_overflow_wheel(selected: i32, value: f64, total: usize) -> i32 {
    if total == 0 || value == 0.0 || !value.is_finite() { return selected; }
    (selected.max(0) + if value > 0.0 { 1 } else { -1 }).clamp(0, total as i32 - 1)
}

/// BL10043 (design review 17 Dec: "I closed Slack and it closed, but it should stay open"): an app that is still running with no
/// window of its own — a tray/background app like Slack, Claude, Discord, Teams — keeps its icon in the bar's app area,
/// where the app row is built from windows and pins alone. The running apps are the tray items whose process is still
/// alive; an item is matched to an installed desktop entry by its `DesktopIds`, then by its `Id`, then by its title.
///
/// One entry per running app, after the pinned and windowed apps are taken: an icon already in the row (by desktop id,
/// then by the same app-key comparison the bar uses for windows and pins) is not added again.
pub fn background_apps<'a>(
    items: &'a [TrayItem],
    installed: &[(String, String, String)],
    running: impl Fn(&str) -> bool,
    in_row: impl Fn(&str) -> bool,
) -> Vec<&'a TrayItem> {
    let mut out: Vec<&TrayItem> = Vec::new();
    for item in items {
        if !item.visible() || item.bus_name.is_empty() {
            continue;
        }
        if !alive(item.pid) || !running(&item.bus_name) {
            continue;
        }
        // an icon already in the row is not added again. Both spellings are tested: the installed entry's id
        // ("com.slack.Slack") and the item's own Id ("slack", which is what a window's app_id is for Electron).
        let desk = desktop_match(item, installed).map(|(id, ..)| id.to_string());
        let in_row_any = |id: &str| !id.is_empty() && in_row(id);
        if in_row_any(desk.as_deref().unwrap_or("")) || in_row_any(&item.id) {
            continue;
        }
        let key = || desk.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| item.id.clone());
        if !key().is_empty() && out.iter().any(|o| {
            let ok = desktop_match(o, installed).map(|(id, ..)| id.to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| o.id.clone());
            ok == key()
        }) {
            continue;
        }
        out.push(item);
    }
    out
}

/// The tray item's process: alive when its pid is known and still there, or when it is unknown and its bus name is still
/// registered (the host drops items whose bus name went away). `running` is the bus-name-alive check.
pub fn alive(pid: u32) -> bool {
    pid == 0 || process_alive(pid)
}

/// BL10043: is the process `pid` there, by /proc (the bar is a Linux process)?
pub fn process_alive(pid: u32) -> bool {
    std::path::Path::new(&format!("/proc/{pid}")).exists()
}

/// The installed entry (id, name, exec) the item `item` stands for: its `DesktopIds`, then its `Id`, then its title.
pub fn desktop_match<'a>(item: &TrayItem, installed: &'a [(String, String, String)]) -> Option<&'a (String, String, String)> {
    let eq = |s: &str| installed.iter().find(|(id, ..)| id.eq_ignore_ascii_case(s));
    item.desktop_id
        .split(|c: char| c == ';' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .find_map(|s| eq(s))
        .or_else(|| eq(&item.id))
        .or_else(|| eq(&item.title))
}

/// BL10043: the app name a background app's icon carries: the installed entry's name when it matches, else the tray
/// item's title (Electron sets it to the app's name), else its Id.
pub fn background_label(item: &TrayItem, installed: &[(String, String, String)]) -> String {
    desktop_match(item, installed)
        .map(|(_, name, _)| name.clone())
        .filter(|n| !n.is_empty())
        .or_else(|| (!item.title.is_empty()).then(|| item.title.clone()))
        .or_else(|| (!item.id.is_empty()).then(|| item.id.clone()))
        .unwrap_or_else(|| "App".to_string())
}

/// The overflow popover's height for `n` hidden icons.
pub fn overflow_height(n: usize) -> f32 {
    MENU_PAD * 2.0 + n.max(1) as f32 * OVERFLOW_ROW_H
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(bus: &str, title: &str) -> TrayItem {
        TrayItem { bus_name: bus.into(), object_path: "/SNI".into(), title: title.into(), ..Default::default() }
    }

    /// BL10043: a tray app that is still running with no window keeps its icon in the app row; a quit app's icon goes.
    #[test]
    fn bl10043_background_apps_keep_their_icon_while_running_and_lose_it_when_quit() {
        let installed = vec![
            ("com.slack.Slack".to_string(), "Slack".to_string(), "/opt/slack/slack %U".to_string()),
            ("com.anthropic.Claude".to_string(), "Claude".to_string(), "claude".to_string()),
            ("discord".to_string(), "Discord".to_string(), "discord".to_string()),
        ];
        let mut slack = item(":1.1037088", "Slack");
        slack.id = "slack".into();
        slack.desktop_id = "com.slack.Slack".into();
        slack.pid = std::process::id(); // this test's own process: alive
        let mut claude = item(":1.500", "Claude");
        claude.id = "Claude".into();
        claude.desktop_id = "com.anthropic.Claude".into();
        claude.pid = 4_000_000_000; // never a pid: not alive
        let mut gone = item(":1.700", "Ghost");
        gone.id = "ghost".into();
        gone.pid = std::process::id();
        gone.status = "Passive".into();
        let items = vec![slack.clone(), claude, gone];
        let running = |_bus: &str| -> bool { true };
        let none_in_row = |_id: &str| -> bool { false };
        let got: Vec<String> = background_apps(&items, &installed, running, none_in_row).iter().map(|i| i.id.clone()).collect();
        assert_eq!(got, vec!["slack".to_string()], "only the running, visible tray app is a background app");
        assert_eq!(background_label(&items[0], &installed), "Slack");
        // Quit: the process is gone, so no icon
        let mut quit = slack.clone();
        quit.pid = 0; // pid unknown -> the bus name decides, and the host has dropped it
        let got: Vec<String> = background_apps(&[quit], &installed, |_| false, none_in_row).iter().map(|i| i.id.clone()).collect();
        assert!(got.is_empty(), "an app whose tray item is gone has no background icon");
        // pinned or windowed apps are not repeated in the app row: by the installed entry's id, or by the item's
        // own Id (a window's app_id is the Id for Electron apps)
        let in_row = |id: &str| id == "com.slack.Slack";
        let got: Vec<String> = background_apps(&[slack.clone()], &installed, running, in_row).iter().map(|i| i.id.clone()).collect();
        assert!(got.is_empty(), "Slack is already in the row as a pinned or windowed app");
        let in_row = |id: &str| id == "slack";
        let got: Vec<String> = background_apps(&[slack.clone()], &installed, running, in_row).iter().map(|i| i.id.clone()).collect();
        assert!(got.is_empty(), "a windowed Slack (app_id slack) is the same app as its tray item");
        // two tray items of one app give one icon
        let mut twin = slack.clone();
        twin.bus_name = ":1.999".into();
        let got: Vec<String> = background_apps(&[slack, twin], &installed, running, none_in_row).iter().map(|i| i.id.clone()).collect();
        assert_eq!(got.len(), 1, "one icon per app: {got:?}");
        // an unmatched Id still matches by Id (the app-key comparison the bar uses everywhere)
        let mut bare = item(":1.3", "");
        bare.id = "DISCORD".into();
        let got: Vec<String> = background_apps(&[bare], &installed, running, none_in_row).iter().map(|i| i.desktop_id.clone()).collect();
        assert_eq!(got, vec![String::new()]);
        assert_eq!(background_label(&items[0], &[]), "Slack", "an app with no installed entry keeps its tray title");
        // BL10043: a pid is only trusted when it names a live process
        assert!(alive(0), "no pid: the bus name decides");
        assert!(alive(std::process::id()), "this process is alive");
        assert!(!alive(4_000_000_000), "a pid beyond the range is not alive");
        assert!(!process_alive(4_000_000_000));
    }

    /// BL10043: Electron exports its pid as the item's `DbusIDL` ("UnixProcess:<pid>"); anything else is unknown.
    #[test]
    fn bl10043_the_tray_item_carries_its_process_and_desktop_id() {
        let mut props = std::collections::HashMap::new();
        use zbus::zvariant::OwnedValue;
        props.insert("Id".to_string(), OwnedValue::try_from(zbus::zvariant::Value::from("slack".to_string())).unwrap());
        props.insert("DbusIDL".to_string(), OwnedValue::try_from(zbus::zvariant::Value::from(format!("UnixProcess:{}", std::process::id()))).unwrap());
        props.insert("DesktopId".to_string(), OwnedValue::try_from(zbus::zvariant::Value::from("com.slack.Slack".to_string())).unwrap());
        let t = crate::sni_host::parse_item(":1.10", "/StatusNotifierItem", &props);
        assert_eq!(t.pid, std::process::id());
        assert_eq!(t.desktop_id, "com.slack.Slack");
        props.insert("DbusIDL".to_string(), OwnedValue::try_from(zbus::zvariant::Value::from("something-else".to_string())).unwrap());
        assert_eq!(crate::sni_host::parse_item(":1.10", "/S", &props).pid, 0);
    }

    #[test]
    fn tray_state_starts_empty_and_replaces() {
        let state = TrayState::new();
        assert!(state.items().is_empty() && !state.online());
        state.set_items(vec![item(":1.1", "App A"), item(":1.2", "App B")]);
        assert_eq!(state.items().len(), 2);
        assert_eq!(state.item(":1.2/SNI").unwrap().title, "App B");
        state.set_items(Vec::new());
        assert!(state.items().is_empty());
        assert!(!state.send(TrayCmd::OpenMenu { key: "x".into() }), "no host thread: nothing to send to");
    }

    #[test]
    fn tray_state_clone_shares_data() {
        let state = TrayState::new();
        let clone = state.clone();
        state.set_items(vec![item(":1.1", "Shared")]);
        assert_eq!(clone.items()[0].title, "Shared");
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        clone.set_sender(Some(tx));
        assert!(state.send(TrayCmd::Activate { key: "k".into(), x: 1, y: 2 }));
        assert_eq!(rx.try_recv().unwrap(), TrayCmd::Activate { key: "k".into(), x: 1, y: 2 });
    }

    #[test]
    fn items_register_by_bus_name_object_path_or_key() {
        assert_eq!(normalize_item("org.example.App", ":1.5"), "org.example.App/StatusNotifierItem");
        assert_eq!(normalize_item("/org/ayatana/NotificationItem/dropbox", ":1.9"), ":1.9/org/ayatana/NotificationItem/dropbox");
        assert_eq!(normalize_item(":1.7/MyItem", ":1.7"), ":1.7/MyItem");
        assert_eq!(split_key(":1.9/org/ayatana/X"), (":1.9".to_string(), "/org/ayatana/X".to_string()));
        assert_eq!(split_key(":1.9"), (":1.9".to_string(), "/StatusNotifierItem".to_string()));
        let t = TrayItem { bus_name: ":1.9".into(), object_path: "/X".into(), ..Default::default() };
        assert_eq!(split_key(&t.key()), (":1.9".to_string(), "/X".to_string()));
    }

    #[test]
    fn status_decides_visibility_and_the_icon() {
        let mut t = TrayItem { icon_name: "net".into(), attention_icon_name: "net-alert".into(), status: "Active".into(), ..Default::default() };
        assert!(t.visible() && t.icon_to_draw() == "net");
        t.status = "NeedsAttention".into();
        assert_eq!(t.icon_to_draw(), "net-alert");
        t.attention_icon_name.clear();
        assert_eq!(t.icon_to_draw(), "net", "no attention icon: the normal one");
        t.status = "Passive".into();
        assert!(!t.visible());
    }

    #[test]
    fn argb_pixmaps_become_premultiplied_rgba() {
        // one opaque red, one half-transparent white, in A R G B order
        let rgba = argb_to_premul_rgba(2, 1, &[255, 255, 0, 0, 128, 255, 255, 255]).unwrap();
        assert_eq!(rgba[..4], [255, 0, 0, 255]);
        assert_eq!(rgba[4..], [128, 128, 128, 128], "premultiplied by the alpha");
        assert!(argb_to_premul_rgba(2, 2, &[0; 8]).is_none(), "too few bytes");
        assert!(argb_to_premul_rgba(0, 2, &[]).is_none());
    }

    #[test]
    fn the_best_pixmap_is_the_smallest_big_enough() {
        let px = |w: u32| (w, w, vec![0u8; (w * w * 4) as usize]);
        assert_eq!(pick_pixmap(vec![px(16), px(48), px(32)], 22).unwrap().0, 32);
        assert_eq!(pick_pixmap(vec![px(16), px(24)], 64).unwrap().0, 24, "none big enough: the biggest");
        assert!(pick_pixmap(vec![(8, 8, vec![0; 4])], 16).is_none(), "a short buffer is dropped");
        assert!(pick_pixmap(vec![], 16).is_none());
    }

    #[test]
    fn menu_labels_and_flattening() {
        assert_eq!(clean_label("_Open Slack"), "Open Slack");
        assert_eq!(clean_label("Save __as"), "Save _as");
        let leaf = |id, l: &str| MenuEntry { id, label: l.into(), enabled: true, kind: MenuKind::Normal, checked: false, icon_name: String::new(), shortcut: String::new(), submenu: false, children: vec![] };
        let tree = vec![leaf(1, "Open"), MenuEntry { children: vec![leaf(3, "Online"), leaf(4, "Away")], ..leaf(2, "Status") }];
        let rows = menu_rows(&tree);
        let shape: Vec<(usize, &str, bool)> = rows.iter().map(|r| (r.depth, r.entry.label.as_str(), r.header)).collect();
        assert_eq!(shape, vec![(0, "Open", false), (0, "Status", true), (1, "Online", false), (1, "Away", false)]);
        assert!(rows.iter().all(|r| r.entry.children.is_empty()));
    }

    #[test]
    fn menu_layout_sizes_to_the_rows_and_separators() {
        let leaf = |id, l: &str, k| MenuEntry { id, label: l.into(), enabled: true, kind: k, checked: false, icon_name: String::new(), shortcut: String::new(), submenu: false, children: vec![] };
        let flat = menu_rows(&[leaf(1, "Open", MenuKind::Normal), leaf(2, "", MenuKind::Separator), leaf(3, "Quit", MenuKind::Normal)]);
        let l = menu_layout(&flat);
        assert_eq!(l.rows, vec![(8.0, 30.0), (38.0, 9.0), (47.0, 30.0)]);
        assert_eq!(l.height, 85.0);
        assert_eq!(menu_layout(&[]).height, 46.0, "an empty or loading menu is one row");
        assert_eq!(overflow_height(3), 16.0 + 3.0 * 34.0);
    }

    #[test]
    fn only_enabled_leaf_rows_can_be_chosen() {
        let leaf = |id, l: &str, en, k| MenuEntry { id, label: l.into(), enabled: en, kind: k, checked: false, icon_name: String::new(), shortcut: String::new(), submenu: false, children: vec![] };
        let tree = vec![
            leaf(1, "Open", true, MenuKind::Normal),
            leaf(2, "", true, MenuKind::Separator),
            leaf(3, "Disabled", false, MenuKind::Normal),
            MenuEntry { children: vec![leaf(5, "Online", true, MenuKind::Radio)], ..leaf(4, "Status", true, MenuKind::Normal) },
        ];
        let ids: Vec<i32> = menu_rows(&tree).iter().filter(|r| r.selectable()).map(|r| r.entry.id).collect();
        assert_eq!(ids, vec![1, 5], "not the separator, the disabled row or the submenu header");
    }
}

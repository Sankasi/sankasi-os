//! A12: the StatusNotifier watcher and host on the session bus.
//!
//! The bar serves `org.kde.StatusNotifierWatcher` itself (when no other watcher owns the name; if one does, it is the host of
//! that one) and registers as a `StatusNotifierHost`, so apps like Slack, Discord, Dropbox, Steam and nm-applet that register
//! an `org.kde.StatusNotifierItem` appear in the bar. It reads each item's properties (icon by name or pixmap, title, status,
//! menu), forwards Activate / ContextMenu / Scroll, and fetches `com.canonical.dbusmenu` layouts for the menu popover.
//! Everything runs on one thread with its own single-threaded tokio runtime (the bar's loop is calloop).

use crate::sni::{argb_to_premul_rgba, clean_label, normalize_item, pick_pixmap, split_key, MenuEntry, MenuKind, TrayCmd, TrayItem, TrayMenu, TrayState};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use zbus::zvariant::{OwnedValue, Value};
use zbus::{interface, Connection, SignalContext};

const WATCHER_NAME: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM_IFACES: [&str; 2] = ["org.kde.StatusNotifierItem", "org.freedesktop.StatusNotifierItem"];
/// The icon size the bar draws (logical px); pixmaps closest to it (times the scale) are chosen.
const WANT_PX: u32 = 32;

#[derive(Clone, Default)]
struct WatcherShared {
    items: Arc<Mutex<Vec<String>>>,
    hosts: Arc<Mutex<Vec<String>>>,
    changed: Arc<tokio::sync::Notify>,
}

struct Watcher(WatcherShared);

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    async fn register_status_notifier_item(
        &self,
        service: &str,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(signal_context)] ctxt: SignalContext<'_>,
    ) -> zbus::fdo::Result<()> {
        let sender = header.sender().map(|s| s.to_string()).unwrap_or_default();
        let key = normalize_item(service, &sender);
        {
            let mut v = self.0.items.lock().unwrap();
            if v.contains(&key) {
                return Ok(());
            }
            v.push(key.clone());
        }
        Self::status_notifier_item_registered(&ctxt, &key).await?;
        self.0.changed.notify_one();
        Ok(())
    }

    async fn register_status_notifier_host(&self, service: &str, #[zbus(signal_context)] ctxt: SignalContext<'_>) -> zbus::fdo::Result<()> {
        {
            let mut v = self.0.hosts.lock().unwrap();
            if !v.iter().any(|h| h == service) {
                v.push(service.to_string());
            }
        }
        Self::status_notifier_host_registered(&ctxt).await?;
        Ok(())
    }

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.0.items.lock().unwrap().clone()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        !self.0.hosts.lock().unwrap().is_empty()
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(ctxt: &SignalContext<'_>, service: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(ctxt: &SignalContext<'_>, service: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(ctxt: &SignalContext<'_>) -> zbus::Result<()>;
}

/// Start the host thread.
pub fn spawn(state: TrayState) {
    let _ = std::thread::Builder::new().name("sni-host".into()).spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt,
            Err(e) => {
                log::warn!("sni-host: no runtime: {e}");
                return;
            }
        };
        if let Err(e) = rt.block_on(run(state)) {
            log::warn!("sni-host: stopped: {e}");
        }
    });
}

async fn run(state: TrayState) -> anyhow::Result<()> {
    use futures_util::StreamExt;
    let conn = Connection::session().await?;
    let shared = WatcherShared::default();
    // our own watcher, unless another one owns the name
    let own_watcher = {
        conn.object_server().at(WATCHER_PATH, Watcher(shared.clone())).await?;
        match conn.request_name_with_flags(WATCHER_NAME, zbus::fdo::RequestNameFlags::DoNotQueue.into()).await {
            Ok(_) => true,
            Err(_) => false,
        }
    };
    let host_name = format!("org.kde.StatusNotifierHost-{}", std::process::id());
    let _ = conn.request_name(host_name.as_str()).await;
    if own_watcher {
        shared.hosts.lock().unwrap().push(host_name.clone());
        let ctxt = SignalContext::new(&conn, WATCHER_PATH)?;
        let _ = Watcher::status_notifier_host_registered(&ctxt).await;
    } else {
        // someone else's watcher: register with it and read its list
        let _ = conn
            .call_method(Some(WATCHER_NAME), WATCHER_PATH, Some(WATCHER_NAME), "RegisterStatusNotifierHost", &(host_name.as_str(),))
            .await;
    }
    log::info!("sni-host: running (own watcher: {own_watcher})");
    state.set_online(true);

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<TrayCmd>();
    state.set_sender(Some(tx));

    let dbus = zbus::fdo::DBusProxy::new(&conn).await?;
    let mut owners = dbus.receive_name_owner_changed().await?;
    let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).interface("org.kde.StatusNotifierItem")?.build();
    let items_stream = zbus::MessageStream::for_match_rule(rule, &conn, None).await?;
    // BL9778: someone else's watcher announces items coming and going on its own interface
    let wrule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).interface(WATCHER_NAME)?.build();
    let watcher_stream = zbus::MessageStream::for_match_rule(wrule, &conn, None).await?;
    let mut item_signals = futures_util::stream::select(items_stream, watcher_stream);
    // BL9778: a fallback only; the watcher and the items' signals say when something changed
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(30));

    let mut keys: Vec<String> = Vec::new();
    let mut refresh = true;
    loop {
        // BL9778: the items are fetched again (icon pixmaps and all) only when something said they changed. Before, every
        // NameOwnerChanged on the session bus did it: on PC5 about 18 a second, 5 % CPU in this thread with the tray still.
        if !std::mem::take(&mut refresh) {
            refresh = next_event(&conn, &state, &shared, &mut rx, &mut item_signals, &mut owners, &mut tick, own_watcher, &keys).await?.unwrap_or(false);
            continue;
        }
        // the current list of item keys
        keys = list_keys(&conn, &shared, own_watcher).await.unwrap_or(keys);
        let mut items = Vec::new();
        let mut dead = Vec::new();
        for k in &keys {
            match fetch_item(&conn, k).await {
                Some(i) => items.push(i),
                None => dead.push(k.clone()),
            }
        }
        if own_watcher && !dead.is_empty() {
            let ctxt = SignalContext::new(&conn, WATCHER_PATH)?;
            for k in &dead {
                shared.items.lock().unwrap().retain(|x| x != k);
                let _ = Watcher::status_notifier_item_unregistered(&ctxt, k).await;
            }
        }
        state.set_items(items);

    }
}

/// BL9778: whether a bus event changed a name the tray shows (an item's bus name came or went).
pub(crate) fn owner_change_matters(name: &str, keys: &[String]) -> bool {
    keys.iter().any(|k| split_key(k).0 == name)
}

/// Wait for the next event; Some(true) when the tray items must be fetched again.
#[allow(clippy::too_many_arguments)]
async fn next_event(
    conn: &Connection,
    state: &TrayState,
    shared: &WatcherShared,
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<TrayCmd>,
    item_signals: &mut (impl futures_util::Stream<Item = zbus::Result<zbus::Message>> + Unpin),
    owners: &mut zbus::fdo::NameOwnerChangedStream<'_>,
    tick: &mut tokio::time::Interval,
    own_watcher: bool,
    keys: &[String],
) -> zbus::Result<Option<bool>> {
    use futures_util::StreamExt;
    Ok(Some(tokio::select! {
        Some(cmd) = rx.recv() => { handle_cmd(conn, state, cmd).await; true }
        _ = shared.changed.notified() => true,
        Some(_) = item_signals.next() => { tokio::time::sleep(std::time::Duration::from_millis(30)).await; true }
        Some(ev) = owners.next() => {
            let Ok(args) = ev.args() else { return Ok(Some(false)) };
            let name = args.name().to_string();
            if !owner_change_matters(&name, keys) {
                return Ok(Some(false));
            }
            if args.new_owner().is_none() && own_watcher {
                let ctxt = SignalContext::new(conn, WATCHER_PATH)?;
                let removed: Vec<String> = {
                    let mut v = shared.items.lock().unwrap();
                    let r: Vec<String> = v.iter().filter(|k| split_key(k).0 == name).cloned().collect();
                    v.retain(|k| split_key(k).0 != name);
                    r
                };
                for k in removed {
                    let _ = Watcher::status_notifier_item_unregistered(&ctxt, &k).await;
                }
            }
            true
        }
        _ = tick.tick() => true,
    }))
}

async fn list_keys(conn: &Connection, shared: &WatcherShared, own: bool) -> Option<Vec<String>> {
    if own {
        return Some(shared.items.lock().unwrap().clone());
    }
    let reply = conn
        .call_method(Some(WATCHER_NAME), WATCHER_PATH, Some("org.freedesktop.DBus.Properties"), "Get", &(WATCHER_NAME, "RegisteredStatusNotifierItems"))
        .await
        .ok()?;
    let v: OwnedValue = reply.body().deserialize().ok()?;
    let arr = match &*v {
        Value::Array(a) => a.iter().filter_map(|x| if let Value::Str(s) = x { Some(s.to_string()) } else { None }).collect(),
        _ => return None,
    };
    Some(arr)
}

/// Read an item's properties; None when it is gone or has neither interface.
async fn fetch_item(conn: &Connection, key: &str) -> Option<TrayItem> {
    let (bus, path) = split_key(key);
    for iface in ITEM_IFACES {
        let reply = conn
            .call_method(Some(bus.as_str()), path.as_str(), Some("org.freedesktop.DBus.Properties"), "GetAll", &(iface,))
            .await;
        if let Ok(r) = reply {
            if let Ok(props) = r.body().deserialize::<HashMap<String, OwnedValue>>() {
                return Some(parse_item(&bus, &path, &props));
            }
        }
    }
    None
}

fn as_str(props: &HashMap<String, OwnedValue>, k: &str) -> String {
    match props.get(k).map(|v| &**v) {
        Some(Value::Str(s)) => s.to_string(),
        Some(Value::ObjectPath(p)) => p.to_string(),
        _ => String::new(),
    }
}

/// Build a TrayItem from `GetAll` output (pure: tested with hand-made values).
pub fn parse_item(bus: &str, path: &str, props: &HashMap<String, OwnedValue>) -> TrayItem {
    let mut pix: Vec<(u32, u32, Vec<u8>)> = Vec::new();
    if let Some(Value::Array(a)) = props.get("IconPixmap").map(|v| &**v) {
        for e in a.iter() {
            if let Value::Structure(s) = e {
                if let [Value::I32(w), Value::I32(h), Value::Array(bytes)] = s.fields() {
                    let data: Vec<u8> = bytes.iter().filter_map(|b| if let Value::U8(x) = b { Some(*x) } else { None }).collect();
                    if *w > 0 && *h > 0 {
                        pix.push((*w as u32, *h as u32, data));
                    }
                }
            }
        }
    }
    // BL9950: every pixmap the item offers is kept; the bar picks the one closest to >= its target at its output scale
    let pixmap = pick_pixmap(pix.clone(), WANT_PX).and_then(|(w, h, d)| argb_to_premul_rgba(w, h, &d).map(|rgba| (w, h, rgba)));
    let all_pixmaps = crate::sni::valid_pixmaps(pix).into_iter()
        .filter_map(|(w, h, d)| argb_to_premul_rgba(w, h, &d).map(|rgba| (w, h, rgba))).collect();
    // ToolTip: (icon-name, icon-pixmaps, title, description)
    let tooltip = match props.get("ToolTip").map(|v| &**v) {
        Some(Value::Structure(s)) => match s.fields() {
            [_, _, Value::Str(t), Value::Str(d)] => {
                if d.is_empty() { t.to_string() } else if t.is_empty() { d.to_string() } else { format!("{t}: {d}") }
            }
            _ => String::new(),
        },
        _ => String::new(),
    };
    TrayItem {
        bus_name: bus.to_string(),
        object_path: path.to_string(),
        id: as_str(props, "Id"),
        icon_name: as_str(props, "IconName"),
        pixmap,
        pixmaps: all_pixmaps,
        title: { let t = as_str(props, "Title"); if t.is_empty() { as_str(props, "Id") } else { t } },
        tooltip,
        status: { let s = as_str(props, "Status"); if s.is_empty() { "Active".into() } else { s } },
        attention_icon_name: as_str(props, "AttentionIconName"),
        item_is_menu: matches!(props.get("ItemIsMenu").map(|v| &**v), Some(Value::Bool(true))),
        menu_path: as_str(props, "Menu"),
        pid: dbus_pid(props),
        desktop_id: desktop_ids(props),
    }
}

/// BL10043: the item's desktop id. The spec's `DesktopIds` is an array of strings (KDE, Flutter); some senders (and the
/// older draft) send a plain `DesktopId` string. Joined with ';' so `background_label`'s split reads either.
pub fn desktop_ids(props: &HashMap<String, OwnedValue>) -> String {
    if let Some(Value::Array(a)) = props.get("DesktopIds").map(|v| &**v) {
        let ids: Vec<String> = a.iter().filter_map(|v| match v {
            Value::Str(s) if !s.is_empty() => Some(s.to_string()),
            _ => None,
        }).collect();
        if !ids.is_empty() {
            return ids.join(";");
        }
    }
    as_str(props, "DesktopId")
}

/// BL10043: the process behind an SNI item. Its `DbusIDL` is "UnixProcess:<pid>" for Electron's StatusNotifierItem
/// and for the KDE/Flutter implementations; anything else reads as unknown (0), and then the bus name decides.
pub fn dbus_pid(props: &HashMap<String, OwnedValue>) -> u32 {
    let s = as_str(props, "DbusIDL");
    s.strip_prefix("UnixProcess:")
        .and_then(|p| p.trim().parse().ok())
        .filter(|p| *p > 1)
        .unwrap_or(0)
}

async fn handle_cmd(conn: &Connection, state: &TrayState, cmd: TrayCmd) {
    match cmd {
        TrayCmd::Activate { key, x, y } => item_call(conn, &key, "Activate", x, y).await,
        TrayCmd::SecondaryActivate { key, x, y } => item_call(conn, &key, "SecondaryActivate", x, y).await,
        TrayCmd::ContextMenu { key, x, y } => item_call(conn, &key, "ContextMenu", x, y).await,
        TrayCmd::Scroll { key, delta, horizontal } => {
            let (bus, path) = split_key(&key);
            let orient = if horizontal { "horizontal" } else { "vertical" };
            for iface in ITEM_IFACES {
                if conn.call_method(Some(bus.as_str()), path.as_str(), Some(iface), "Scroll", &(delta, orient)).await.is_ok() {
                    break;
                }
            }
        }
        TrayCmd::OpenMenu { key } => {
            let Some(item) = state.item(&key) else { return };
            if item.menu_path.is_empty() {
                return;
            }
            let entries = fetch_menu(conn, &item.bus_name, &item.menu_path).await.unwrap_or_default();
            log::info!("sni-host: menu of {key}: {} entries", entries.len());
            state.set_menu(Some(TrayMenu { bus_name: item.bus_name.clone(), menu_path: item.menu_path.clone(), entries }));
        }
        TrayCmd::MenuClick { key, id } => {
            let Some(item) = state.item(&key) else { return };
            let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as u32).unwrap_or(0);
            let _ = conn
                .call_method(Some(item.bus_name.as_str()), item.menu_path.as_str(), Some("com.canonical.dbusmenu"), "Event", &(id, "clicked", Value::from(0i32), ts))
                .await;
            log::info!("sni-host: menu click {id} on {key}");
        }
    }
}

/// Call `method(x, y)` on an item, on whichever of the two interface names it serves.
async fn item_call(conn: &Connection, key: &str, method: &str, x: i32, y: i32) {
    let (bus, path) = split_key(key);
    for iface in ITEM_IFACES {
        if conn.call_method(Some(bus.as_str()), path.as_str(), Some(iface), method, &(x, y)).await.is_ok() {
            log::info!("sni-host: {method} {key}");
            return;
        }
    }
}

async fn fetch_menu(conn: &Connection, bus: &str, path: &str) -> Option<Vec<MenuEntry>> {
    // some apps want AboutToShow(0) first
    let _ = conn.call_method(Some(bus), path, Some("com.canonical.dbusmenu"), "AboutToShow", &(0i32,)).await;
    let reply = conn
        .call_method(Some(bus), path, Some("com.canonical.dbusmenu"), "GetLayout", &(0i32, -1i32, Vec::<&str>::new()))
        .await
        .ok()?;
    let (_rev, (_id, _props, children)): (u32, (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>)) = reply.body().deserialize().ok()?;
    Some(children.iter().filter_map(|c| parse_menu_node(&c)).collect())
}

fn unvariant<'a>(v: &'a Value<'a>) -> &'a Value<'a> {
    match v {
        Value::Value(inner) => unvariant(inner),
        other => other,
    }
}

/// One `(ia{sv}av)` node (pure: tested with hand-made values).
pub fn parse_menu_node(v: &Value<'_>) -> Option<MenuEntry> {
    let Value::Structure(s) = unvariant(v) else { return None };
    let [Value::I32(id), Value::Dict(dict), Value::Array(kids)] = s.fields() else { return None };
    let mut label = String::new();
    let (mut enabled, mut visible) = (true, true);
    let mut kind = MenuKind::Normal;
    let mut checked = false;
    let mut icon_name = String::new();
    let (mut shortcut, mut submenu) = (String::new(), false);
    for (k, val) in dict.iter() {
        let Value::Str(key) = unvariant(k) else { continue };
        match (key.as_str(), unvariant(val)) {
            ("label", Value::Str(l)) => label = clean_label(l),
            ("enabled", Value::Bool(b)) => enabled = *b,
            ("visible", Value::Bool(b)) => visible = *b,
            ("type", Value::Str(t)) if t.as_str() == "separator" => kind = MenuKind::Separator,
            ("toggle-type", Value::Str(t)) => match t.as_str() {
                "checkmark" => kind = MenuKind::Check,
                "radio" => kind = MenuKind::Radio,
                _ => {}
            },
            ("toggle-state", Value::I32(n)) => checked = *n == 1,
            ("icon-name", Value::Str(n)) => icon_name = n.to_string(),
            ("children-display", Value::Str(s)) => submenu = s.as_str() == "submenu",
            ("shortcut", s) => shortcut = shortcut_text(s),
            _ => {}
        }
    }
    if !visible {
        return None;
    }
    let children: Vec<MenuEntry> = kids.iter().filter_map(parse_menu_node).collect();
    Some(MenuEntry { id: *id, label, enabled, kind, checked, icon_name, shortcut, submenu: submenu || !children.is_empty(), children })
}

/// BL9871: a dbusmenu `shortcut` (`aas`: the presses of a chord, each its modifiers and key) as the menu shows it: its first press,
/// "Ctrl+Shift+T".
fn shortcut_text(v: &Value<'_>) -> String {
    let Value::Array(presses) = v else { return String::new() };
    let Some(Value::Array(keys)) = presses.iter().next().map(unvariant) else { return String::new() };
    let mut names = Vec::new();
    for k in keys.iter() {
        let Value::Str(s) = unvariant(k) else { continue };
        names.push(match s.as_str() {
            "Control" => "Ctrl".to_string(),
            // Chrome names the keys that type nothing by their control character
            "\u{1b}" => "Esc".into(),
            "\u{7f}" => "Del".into(),
            "\u{8}" => "Backspace".into(),
            "\t" => "Tab".into(),
            "\r" | "\n" => "Enter".into(),
            // a key without a name: better no shortcut than half of one
            s if s.is_empty() || s.chars().any(char::is_control) => return String::new(),
            s if s.chars().count() == 1 => s.to_uppercase(),
            s => s.to_string(),
        });
    }
    names.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::{Array, Dict, Signature, StructureBuilder};

    fn sv(k: &str, v: Value<'static>) -> (Value<'static>, Value<'static>) {
        (Value::from(k.to_string()), Value::Value(Box::new(v)))
    }

    fn node(id: i32, props: Vec<(Value<'static>, Value<'static>)>, kids: Vec<Value<'static>>) -> Value<'static> {
        let mut d = Dict::new(Signature::try_from("s").unwrap(), Signature::try_from("v").unwrap());
        for (k, v) in props {
            d.append(k, v).unwrap();
        }
        let mut a = Array::new(Signature::try_from("v").unwrap());
        for k in kids {
            a.append(Value::Value(Box::new(k))).unwrap();
        }
        Value::Structure(StructureBuilder::new().add_field(id).append_field(Value::Dict(d)).append_field(Value::Array(a)).build())
    }

    #[test]
    fn a_dbusmenu_tree_parses_with_flags_and_children() {
        let tree = node(
            2,
            vec![sv("label", Value::from("_Status".to_string()))],
            vec![
                node(3, vec![sv("label", Value::from("Online".to_string())), sv("toggle-type", Value::from("radio".to_string())), sv("toggle-state", Value::from(1i32))], vec![]),
                node(4, vec![sv("type", Value::from("separator".to_string()))], vec![]),
                node(5, vec![sv("label", Value::from("Hidden".to_string())), sv("visible", Value::from(false))], vec![]),
                node(6, vec![sv("label", Value::from("Quit".to_string())), sv("enabled", Value::from(false))], vec![]),
            ],
        );
        let e = parse_menu_node(&tree).unwrap();
        assert_eq!((e.id, e.label.as_str()), (2, "Status"));
        assert_eq!(e.children.len(), 3, "the invisible one is dropped");
        assert_eq!((e.children[0].kind, e.children[0].checked), (MenuKind::Radio, true));
        assert_eq!(e.children[1].kind, MenuKind::Separator);
        assert!(!e.children[2].enabled && e.children[2].label == "Quit");
    }

    #[test]
    fn item_properties_become_a_tray_item() {
        let mut props: HashMap<String, OwnedValue> = HashMap::new();
        let mut put = |k: &str, v: Value<'static>| {
            props.insert(k.to_string(), v.try_into().unwrap());
        };
        put("Id", Value::from("slack".to_string()));
        put("Title", Value::from(String::new()));
        put("IconName", Value::from("slack-tray".to_string()));
        put("Status", Value::from("NeedsAttention".to_string()));
        put("AttentionIconName", Value::from("slack-unread".to_string()));
        put("ItemIsMenu", Value::from(true));
        put("Menu", Value::ObjectPath(zbus::zvariant::ObjectPath::try_from("/MenuBar").unwrap()));
        let t = parse_item(":1.42", "/StatusNotifierItem", &props);
        assert_eq!((t.id.as_str(), t.title.as_str()), ("slack", "slack"), "an empty Title falls back to the Id");
        assert_eq!(t.icon_to_draw(), "slack-unread");
        assert!(t.item_is_menu && t.menu_path == "/MenuBar" && t.visible());
        assert_eq!(t.key(), ":1.42/StatusNotifierItem");
        let none = parse_item(":1.1", "/X", &HashMap::new());
        assert_eq!(none.status, "Active", "no Status: Active");
    }
}

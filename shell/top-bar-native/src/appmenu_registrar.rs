//! BL9871: the bar owns `com.canonical.AppMenu.Registrar` on the session bus, so the apps that export their real menus over
//! `com.canonical.dbusmenu` (Chrome, Electron apps such as Claude and Slack, Qt) hand them to the bar. An exporter calls
//! `RegisterWindow(window_id, menu_path)` on its own connection (the caller IS the service: the interface has no argument for it);
//! the registrar fetches that menu's layout and keeps it for the bar, which shows the focused window's groups in the BL2965 app-menu
//! popup and sends `Event(clicked)` back when a row is chosen.
//!
//! Electron exports its submenus empty and fills each when it is told it is about to show, so the fetch asks for them. The layout
//! is read again when the app says it changed (`LayoutUpdated`, `ItemsPropertiesUpdated`) and forgotten when the app leaves the bus.
//!
//! Whose menu it is: an exporter registers its X11 window. Its WM_CLASS is the app id the compositor gives the window; of several
//! windows of one app the one with `_NET_WM_STATE_FOCUSED` counts. An id that is no X11 window (a Wayland client) goes by the
//! exporter's executable. A menu that is not provably the focused app's is not shown.

use crate::sni::{MenuEntry, MenuKind};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use zbus::zvariant::OwnedValue;
use zbus::{interface, Connection};

pub const REGISTRAR_NAME: &str = "com.canonical.AppMenu.Registrar";
pub const REGISTRAR_PATH: &str = "/com/canonical/AppMenu/Registrar";
/// The command prefix of a row that is an item of the app; `app_menu_run` sends `Event(clicked)` for it.
pub const CMD_PREFIX: &str = "dbusmenu:";

/// One registered exporter: the bus name and menu object path, the executable it came from (best effort: the bus name's owner
/// PID's `/proc/<pid>/exe`, else `/proc/<pid>/comm`) and the app it belongs to.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RegisteredMenu {
    pub bus: String,
    pub path: String,
    pub exe: String,
    /// the window id the app gave
    pub window: u32,
    /// the app id: the X11 window's WM_CLASS, else the executable's file name
    pub app: String,
    /// later registrations have higher numbers
    seq: u64,
}

/// The executable a bus name's owner runs: `/proc/<pid>/exe` (the real binary, Electron and Chrome included), else
/// `/proc/<pid>/comm`. Empty when the bus has no PID for it or `/proc` says nothing. Recorded with the registration
/// and logged.
pub async fn exe_of(conn: &Connection, name: &str) -> String {
    let pid: u32 = match conn
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "GetConnectionUnixProcessID",
            &(name,),
        )
        .await
        .and_then(|r| r.body().deserialize())
    {
        Ok(p) => p,
        Err(_) => return String::new(),
    };
    let link = std::fs::read_link(format!("/proc/{pid}/exe")).ok();
    let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok();
    link.map(|p| p.to_string_lossy().into_owned())
        .or_else(|| comm.map(|c| c.trim().to_string()))
        .unwrap_or_default()
}

#[derive(Default)]
struct Inner {
    /// key -> exporter. The key is the X11 window id; for an id that is no X11 window (Wayland clients count theirs from 1, each app
    /// for itself) the registration's number is in the high half.
    registered: HashMap<u64, RegisteredMenu>,
    /// fetched layouts per window (the root's children, i.e. the top-level menus)
    layouts: HashMap<u64, Vec<MenuEntry>>,
    /// the window of an app that has the focus, as far as the app has several
    focused: Option<(String, u64)>,
    seq: u64,
    tx: Option<tokio::sync::mpsc::UnboundedSender<Cmd>>,
}

impl Inner {
    /// The registration `window` means when an app or a tool names it: the caller's own, the latest of them.
    fn key_of(&self, window: u32, bus: Option<&str>) -> Option<u64> {
        self.registered
            .iter()
            .filter(|(_, m)| m.window == window && bus.is_none_or(|b| b == m.bus))
            .max_by_key(|(_, m)| m.seq)
            .map(|(k, _)| *k)
    }
}

#[derive(Default)]
pub struct AppMenuShared {
    inner: Mutex<Inner>,
    /// a registration came or went: the layouts are fetched again
    pub(crate) changed: tokio::sync::Notify,
    /// counts every change of what the bar would show
    version: std::sync::atomic::AtomicU64,
}

enum Cmd {
    Click { window: u64, id: i32 },
    /// the person opened the submenu `id`
    Opened { window: u64, id: i32 },
    /// the app `0` took the focus
    Focus(String),
}

impl AppMenuShared {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn bump(&self) {
        self.version.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn version(&self) -> u64 {
        self.version.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The registered menu of `window` (its key), if any.
    pub fn menu_for(&self, window: u64) -> Option<RegisteredMenu> {
        self.inner.lock().unwrap().registered.get(&window).cloned()
    }

    /// The fetched layout of `window` (root entries), once it has been read.
    pub fn layout_for(&self, window: u64) -> Option<Vec<MenuEntry>> {
        self.inner.lock().unwrap().layouts.get(&window).cloned()
    }

    /// The menu of the app `app_id`: of its focused window, else of the window it registered last. None when that window's menu
    /// has not been read, or the app exports none.
    pub fn of_app(&self, app_id: &str) -> Option<(u64, Vec<MenuEntry>)> {
        if app_id.trim().is_empty() {
            return None;
        }
        let g = self.inner.lock().unwrap();
        let mine = |m: &RegisteredMenu| !m.app.is_empty() && crate::bar::same_app(&m.app, app_id);
        let focused = g.focused.as_ref().filter(|(a, w)| a == app_id && g.registered.get(w).is_some_and(mine)).map(|(_, w)| *w);
        let key = focused.or_else(|| g.registered.iter().filter(|(_, m)| mine(m)).max_by_key(|(_, m)| m.seq).map(|(k, _)| *k))?;
        g.layouts.get(&key).filter(|l| !l.is_empty()).map(|l| (key, l.clone()))
    }

    fn send(&self, cmd: Cmd) -> bool {
        self.inner.lock().unwrap().tx.as_ref().is_some_and(|tx| tx.send(cmd).is_ok())
    }

    /// Send `Event(clicked, id)` to the menu registered for `window`; false when there is none or the worker is down.
    pub fn click(&self, window: u64, id: i32) -> bool {
        self.menu_for(window).is_some() && self.send(Cmd::Click { window, id })
    }

    /// The person opened the submenu `id` of `window`'s menu: the app may bring it up to date.
    pub fn opened(&self, window: u64, id: i32) {
        self.send(Cmd::Opened { window, id });
    }

    /// `app_id` took the focus: find out which of its windows has it.
    pub fn focus(&self, app_id: &str) {
        self.send(Cmd::Focus(app_id.to_string()));
    }

    #[cfg(test)]
    pub(crate) fn set_app_for_tests(&self, window: u64, app: &str) {
        if let Some(m) = self.inner.lock().unwrap().registered.get_mut(&window) {
            m.app = app.into();
        }
    }
}

/// What the X server says of `windows`: the app id (WM_CLASS's class, as the compositor names the window) and whether it has the
/// focus. A connection for this one question: the bar holds none, so it does not keep Xwayland from ending.
fn x11_windows(windows: &[u32]) -> HashMap<u32, (String, bool)> {
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    let mut out = HashMap::new();
    let Ok((conn, _)) = x11rb::connect(None) else { return out };
    let atom = |n: &[u8]| conn.intern_atom(false, n).ok().and_then(|c| c.reply().ok()).map(|r| r.atom);
    let (Some(state), Some(focused)) = (atom(b"_NET_WM_STATE"), atom(b"_NET_WM_STATE_FOCUSED")) else { return out };
    for w in windows {
        let class = conn.get_property(false, *w, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 1024).ok().and_then(|c| c.reply().ok());
        let Some(class) = class.map(|r| r.value).filter(|v| !v.is_empty()) else { continue };
        let app = class.split(|b| *b == 0).nth(1).map(|c| String::from_utf8_lossy(c).into_owned()).unwrap_or_default();
        let has = conn
            .get_property(false, *w, state, AtomEnum::ATOM, 0, 64)
            .ok()
            .and_then(|c| c.reply().ok())
            .is_some_and(|r| r.value32().is_some_and(|mut v| v.any(|a| a == focused)));
        out.insert(*w, (app, has));
    }
    out
}

/// The DBus service: one object at REGISTRAR_PATH owning REGISTRAR_NAME.
struct Registrar(Arc<AppMenuShared>);

#[interface(name = "com.canonical.AppMenu.Registrar")]
impl Registrar {
    async fn register_window(
        &self,
        window: u32,
        object_path: zbus::zvariant::ObjectPath<'_>,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] conn: &Connection,
        #[zbus(signal_context)] ctxt: zbus::SignalContext<'_>,
    ) -> zbus::fdo::Result<()> {
        let service = header.sender().map(|s| s.to_string()).ok_or_else(|| zbus::fdo::Error::Failed("no sender".into()))?;
        let exe = exe_of(conn, &service).await;
        let class = x11_windows(&[window]).remove(&window).map(|(c, _)| c).filter(|c| !c.is_empty());
        {
            let mut g = self.0.inner.lock().unwrap();
            // the same app registering the window again replaces its menu
            if let Some(old) = g.key_of(window, Some(&service)) {
                g.registered.remove(&old);
                g.layouts.remove(&old);
            }
            g.seq += 1;
            let seq = g.seq;
            let key = if class.is_some() { window as u64 } else { seq << 32 | window as u64 };
            let app = class.unwrap_or_else(|| exe.rsplit('/').next().unwrap_or_default().to_string());
            log::info!("BL9871: app menu registered: app={app:?} window={window} exe={exe}");
            g.registered.insert(key, RegisteredMenu { bus: service.clone(), path: object_path.to_string(), exe, window, app, seq });
            g.layouts.remove(&key);
        }
        Self::window_registered(&ctxt, window, &service, &object_path).await?;
        self.0.changed.notify_one();
        Ok(())
    }

    async fn unregister_window(
        &self,
        window: u32,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(signal_context)] ctxt: zbus::SignalContext<'_>,
    ) -> zbus::fdo::Result<()> {
        let sender = header.sender().map(|s| s.to_string()).unwrap_or_default();
        let gone = {
            let mut g = self.0.inner.lock().unwrap();
            let key = g.key_of(window, Some(&sender));
            key.map(|k| {
                g.registered.remove(&k);
                g.layouts.remove(&k);
            })
        };
        if gone.is_some() {
            self.0.bump();
            Self::window_unregistered(&ctxt, window).await?;
        }
        Ok(())
    }

    async fn get_menu_for_window(&self, window: u32) -> (String, zbus::zvariant::OwnedObjectPath) {
        let root = || zbus::zvariant::OwnedObjectPath::try_from("/").unwrap();
        let g = self.0.inner.lock().unwrap();
        match g.key_of(window, None).and_then(|k| g.registered.get(&k)) {
            Some(m) => (m.bus.clone(), zbus::zvariant::OwnedObjectPath::try_from(m.path.clone()).unwrap_or_else(|_| root())),
            None => (String::new(), root()),
        }
    }

    async fn get_menus(&self) -> Vec<(u32, String, zbus::zvariant::OwnedObjectPath)> {
        let g = self.0.inner.lock().unwrap();
        g.registered
            .values()
            .filter_map(|m| Some((m.window, m.bus.clone(), zbus::zvariant::OwnedObjectPath::try_from(m.path.clone()).ok()?)))
            .collect()
    }

    async fn is_menu_registered(&self, window: u32) -> bool {
        self.0.inner.lock().unwrap().key_of(window, None).is_some()
    }

    #[zbus(signal)]
    async fn window_registered(
        ctxt: &zbus::SignalContext<'_>,
        window: u32,
        service: &str,
        object_path: &zbus::zvariant::ObjectPath<'_>,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn window_unregistered(ctxt: &zbus::SignalContext<'_>, window: u32) -> zbus::Result<()>;
}

/// Start the registrar thread (same shape as the tray host's).
pub fn spawn(shared: Arc<AppMenuShared>) {
    let _ = std::thread::Builder::new().name("appmenu-registrar".into()).spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt,
            Err(e) => {
                log::warn!("appmenu-registrar: no runtime: {e}");
                return;
            }
        };
        if let Err(e) = rt.block_on(run(shared)) {
            log::warn!("appmenu-registrar: stopped: {e}");
        }
    });
}

async fn run(shared: Arc<AppMenuShared>) -> anyhow::Result<()> {
    serve(Connection::session().await?, shared).await
}

/// Own the registrar on `conn` and serve it until the connection drops. BL9871's tests run this on a private bus.
pub async fn serve(conn: Connection, shared: Arc<AppMenuShared>) -> anyhow::Result<()> {
    conn.object_server().at(REGISTRAR_PATH, Registrar(shared.clone())).await?;
    let owner = conn.clone();
    tokio::spawn(async move {
        // Until the name is ours, every RegisterWindow from an app fails with ServiceUnknown, so keep asking: the bus
        // may refuse while it is starting, or another service may hold the name and drop it.
        loop {
            match owner
                .request_name_with_flags(REGISTRAR_NAME, zbus::fdo::RequestNameFlags::DoNotQueue.into())
                .await
            {
                Ok(_) => {
                    log::info!("appmenu-registrar: owns {REGISTRAR_NAME}");
                    return;
                }
                Err(e) => {
                    log::warn!("appmenu-registrar: {REGISTRAR_NAME} not ours yet ({e}); retrying");
                    tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                }
            }
        }
    });
    log::info!("appmenu-registrar: serving {REGISTRAR_PATH}");

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Cmd>();
    shared.inner.lock().unwrap().tx = Some(tx);

    use futures_util::StreamExt;
    let signals = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).interface(DBUSMENU)?.build();
    let mut signals = zbus::MessageStream::for_match_rule(signals, &conn, None).await?;
    let mut owners = zbus::fdo::DBusProxy::new(&conn).await?.receive_name_owner_changed().await?;
    // the windows whose menu changed; read again once the app has been quiet for a moment (one change is several signals)
    let mut stale: std::collections::HashSet<u64> = Default::default();
    let mut due: Option<tokio::time::Instant> = None;
    // the submenus asked for already: an app that has nothing to put in one is not asked again for every change
    let mut asked: std::collections::HashSet<(u64, i32)> = Default::default();

    loop {
        let quiet = async {
            match due {
                Some(t) => tokio::time::sleep_until(t).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            _ = shared.changed.notified() => {
                let new: Vec<u64> = {
                    let g = shared.inner.lock().unwrap();
                    g.registered.keys().filter(|k| !g.layouts.contains_key(k)).copied().collect()
                };
                asked.retain(|(w, _)| !new.contains(w));
                for w in new {
                    refresh(&conn, &shared, w, &mut asked).await;
                }
            }
            Some(Ok(msg)) = signals.next() => {
                let h = msg.header();
                let (Some(from), Some(path)) = (h.sender(), h.path()) else { continue };
                let g = shared.inner.lock().unwrap();
                let hit: Vec<u64> = g.registered.iter().filter(|(_, m)| m.bus == from.as_str() && m.path == path.as_str()).map(|(k, _)| *k).collect();
                if !hit.is_empty() {
                    stale.extend(hit);
                    due = Some(tokio::time::Instant::now() + std::time::Duration::from_millis(120));
                }
            }
            _ = quiet => {
                due = None;
                for w in std::mem::take(&mut stale) {
                    refresh(&conn, &shared, w, &mut asked).await;
                }
            }
            Some(change) = owners.next() => {
                let Ok(a) = change.args() else { continue };
                if a.new_owner().is_none() {
                    let name = a.name().to_string();
                    let mut g = shared.inner.lock().unwrap();
                    let gone: Vec<u64> = g.registered.iter().filter(|(_, m)| m.bus == name).map(|(k, _)| *k).collect();
                    for k in &gone {
                        g.registered.remove(k);
                        g.layouts.remove(k);
                    }
                    drop(g);
                    if !gone.is_empty() {
                        asked.retain(|(w, _)| !gone.contains(w));
                        shared.bump();
                    }
                }
            }
            Some(cmd) = rx.recv() => match cmd {
                Cmd::Click { window, id } => {
                    let Some(m) = shared.menu_for(window) else { continue };
                    let ok = call(&conn, &m, "Event", &(id, "clicked", zbus::zvariant::Value::from(0i32), now())).await.is_some();
                    log::info!("BL9871: menu item {id} of {}: {}", m.app, if ok { "sent" } else { "not taken" });
                }
                Cmd::Opened { window, id } => {
                    let Some(m) = shared.menu_for(window) else { continue };
                    let _ = call(&conn, &m, "Event", &(id, "opened", zbus::zvariant::Value::from(0i32), now())).await;
                    let changed = call(&conn, &m, "AboutToShow", &(id,)).await.and_then(|r| r.body().deserialize::<bool>().ok());
                    if changed == Some(true) {
                        refresh(&conn, &shared, window, &mut asked).await;
                    }
                }
                Cmd::Focus(app) => find_focused(&shared, &app).await,
            },
        }
    }
}

const DBUSMENU: &str = "com.canonical.dbusmenu";

fn now() -> u32 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as u32).unwrap_or(0)
}

/// Call the exporter; None when it refuses, or does not answer within 3 s (an app that hangs must not hold up the others' menus).
async fn call<B>(conn: &Connection, m: &RegisteredMenu, method: &str, body: &B) -> Option<zbus::Message>
where
    B: serde::ser::Serialize + zbus::zvariant::DynamicType,
{
    let call = conn.call_method(Some(m.bus.as_str()), m.path.as_str(), Some(DBUSMENU), method, body);
    tokio::time::timeout(std::time::Duration::from_secs(3), call).await.ok()?.ok()
}

/// Which window of `app` has the focus, when it registered more than one. The compositor tells the bar and the X server of a focus
/// change at about the same time, so the X server is asked again for a moment.
async fn find_focused(shared: &AppMenuShared, app: &str) {
    for _ in 0..4 {
        let mine: Vec<(u64, u32)> = {
            let g = shared.inner.lock().unwrap();
            g.registered.iter().filter(|(_, m)| !m.app.is_empty() && crate::bar::same_app(&m.app, app)).map(|(k, m)| (*k, m.window)).collect()
        };
        if mine.len() < 2 {
            return;
        }
        let x = x11_windows(&mine.iter().map(|m| m.1).collect::<Vec<_>>());
        if let Some((key, _)) = mine.iter().find(|(_, w)| x.get(w).is_some_and(|s| s.1)) {
            let mut g = shared.inner.lock().unwrap();
            let found = Some((app.to_string(), *key));
            if g.focused != found {
                g.focused = found;
                drop(g);
                shared.bump();
            }
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

/// Read the layout of `window` again.
async fn refresh(conn: &Connection, shared: &AppMenuShared, window: u64, asked: &mut std::collections::HashSet<(u64, i32)>) {
    let Some(m) = shared.menu_for(window) else { return };
    let mut entries = fetch_layout(conn, &m).await.unwrap_or_default();
    // the submenus the app has left empty until somebody opens them, and theirs
    for _ in 0..4 {
        let mut empty = Vec::new();
        unfilled(&entries, &mut empty);
        empty.retain(|id| asked.insert((window, *id)));
        if empty.is_empty() {
            break;
        }
        for id in empty {
            let _ = call(conn, &m, "AboutToShow", &(id,)).await;
        }
        entries = fetch_layout(conn, &m).await.unwrap_or(entries);
    }
    let mut g = shared.inner.lock().unwrap();
    // it may have gone, or registered again, while it was asked
    if g.registered.get(&window).is_some_and(|r| r.seq == m.seq) && g.layouts.get(&window) != Some(&entries) {
        log::info!("BL9871: app menu of {}: {} menus, {} items", m.app, entries.len(), entries.iter().map(|e| e.children.len()).sum::<usize>());
        g.layouts.insert(window, entries);
        drop(g);
        shared.bump();
    }
}

fn unfilled(entries: &[MenuEntry], out: &mut Vec<i32>) {
    for e in entries {
        if e.submenu && e.children.is_empty() {
            out.push(e.id);
        }
        unfilled(&e.children, out);
    }
}

/// The root's children of a `com.canonical.dbusmenu` export.
async fn fetch_layout(conn: &Connection, m: &RegisteredMenu) -> Option<Vec<MenuEntry>> {
    let reply = call(conn, m, "GetLayout", &(0i32, -1i32, Vec::<&str>::new())).await?;
    let (_rev, (_id, _props, children)): (u32, (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>)) = reply.body().deserialize().ok()?;
    Some(children.iter().filter_map(|c| crate::sni_host::parse_menu_node(c)).collect())
}

/// One step into a menu the person took: into a submenu's items, or on to the items after the first `n`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Into(i32),
    From(usize),
}

/// What a row of an app's own menu does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Click(i32),
    /// open a page of the top-level menu `.0`
    Go(i32, Step),
    Back,
}

/// The most items one panel shows; the rest is behind a "More" row.
pub const PAGE: usize = 16;

/// What the command of a row says: `dbusmenu:<id>` (then `:check` or `:radio` when it is on), `dbusmenu-into:<menu>:<id>`,
/// `dbusmenu-from:<menu>:<n>`, `dbusmenu-back`.
pub fn row(command: &str) -> Option<Row> {
    if command == "dbusmenu-back" {
        return Some(Row::Back);
    }
    let mut p = command.split(':');
    let kind = p.next()?;
    let first: i32 = p.next()?.parse().ok()?;
    match kind {
        "dbusmenu" => Some(Row::Click(first)),
        "dbusmenu-into" => Some(Row::Go(first, Step::Into(p.next()?.parse().ok()?))),
        "dbusmenu-from" => Some(Row::Go(first, Step::From(p.next()?.parse().ok()?))),
        _ => None,
    }
}

/// `label` cut to what a submenu row of the widest panel holds beside its shortcut.
fn fit(label: &str, shortcut: &str) -> String {
    let room = (crate::app_menu::SUB_MAX - 8.0 - 24.0 - crate::app_menu::LABEL_X - if shortcut.is_empty() { 0.0 } else { 12.0 + shortcut.chars().count() as f32 * 6.4 }) / 7.2;
    let room = room as usize;
    if label.chars().count() <= room {
        return label.to_string();
    }
    format!("{}\u{2026}", label.chars().take(room.saturating_sub(1)).collect::<String>().trim_end())
}

/// The dbusmenu root entries as the app-menu `Model` the BL2965 popup renders: a top-level entry with a submenu is a group, a leaf
/// top-level entry a group of one. `at` is the page the open menu is on: the top-level entry's id and the steps taken into it. A menu
/// with nothing in it is left out.
pub fn dbus_to_model(entries: &[MenuEntry], at: Option<(i32, &[Step])>) -> sankasi_appmenu::Model {
    let groups = entries
        .iter()
        .filter(|e| e.kind != MenuKind::Separator)
        .map(|e| sankasi_appmenu::Group {
            title: e.label.clone(),
            items: if e.submenu || !e.children.is_empty() {
                page(e, at.filter(|(id, _)| *id == e.id).map_or(&[], |(_, steps)| steps))
            } else {
                vec![item(e.id, e)]
            },
        })
        .filter(|g| !g.items.is_empty() && !g.title.is_empty())
        .collect();
    sankasi_appmenu::Model { groups }
}

fn plain(label: &str, command: String, shortcut: Option<&str>) -> sankasi_appmenu::Item {
    sankasi_appmenu::Item { label: label.into(), command, shortcut: shortcut.map(String::from), separator: false, enabled: true }
}

fn line() -> sankasi_appmenu::Item {
    sankasi_appmenu::Item { label: String::new(), command: String::new(), shortcut: None, separator: true, enabled: false }
}

fn item(menu: i32, e: &MenuEntry) -> sankasi_appmenu::Item {
    if e.kind == MenuKind::Separator {
        return line();
    }
    if e.submenu || !e.children.is_empty() {
        let mut i = plain(&fit(&e.label, "\u{203a}"), format!("dbusmenu-into:{menu}:{}", e.id), Some("\u{203a}"));
        i.enabled = e.enabled && !e.children.is_empty();
        return i;
    }
    let on = match e.kind {
        MenuKind::Check if e.checked => ":check",
        MenuKind::Radio if e.checked => ":radio",
        _ => "",
    };
    let mut i = plain(&fit(&e.label, &e.shortcut), format!("{CMD_PREFIX}{}{on}", e.id), Some(e.shortcut.as_str()).filter(|s| !s.is_empty()));
    i.enabled = e.enabled;
    i
}

/// The rows of the page `steps` leads to in the top-level menu `top`. A step that leads nowhere any more (the app changed its menu)
/// ends the way there.
fn page(top: &MenuEntry, steps: &[Step]) -> Vec<sankasi_appmenu::Item> {
    let (mut list, mut from, mut deep) = (&top.children, 0, false);
    for s in steps {
        match s {
            Step::Into(id) => {
                let Some(e) = list.iter().find(|e| e.id == *id && !e.children.is_empty()) else { break };
                (list, from, deep) = (&e.children, 0, true);
            }
            Step::From(n) if *n < list.len() => (from, deep) = (*n, true),
            Step::From(_) => break,
        }
    }
    let rest = &list[from..];
    let shown = if rest.len() > PAGE + 1 { &rest[..PAGE] } else { rest };
    let mut rows: Vec<sankasi_appmenu::Item> = Vec::new();
    for e in shown {
        // an app hides items without their separators: one line between two items, none at the ends
        if e.kind != MenuKind::Separator || rows.last().is_some_and(|r| !r.separator) {
            rows.push(item(top.id, e));
        }
    }
    if rows.last().is_some_and(|r| r.separator) {
        rows.pop();
    }
    if shown.len() < rest.len() {
        rows.extend([line(), plain("More", format!("dbusmenu-from:{}:{}", top.id, from + PAGE), Some("\u{203a}"))]);
    }
    if deep {
        rows.splice(0..0, [plain("Back", "dbusmenu-back".into(), None), line()]);
    }
    rows
}

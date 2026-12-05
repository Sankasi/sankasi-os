//! The AT-SPI provider: an app's accessibility tree on the accessibility bus, so Orca and other assistive technology can read it.
//!
//! The protocol (at-spi2-core): the session bus's `org.a11y.Bus.GetAddress` names the accessibility bus; the app connects there,
//! serves `org.a11y.atspi.Accessible`, `Component`, `Action` (and `Application` on the root) on object paths of its own, and
//! calls `org.a11y.atspi.Socket.Embed` on the registry's root, which makes the app a child of the desktop. The tree is
//! `Application (root) > Window (frame) > controls`; a control's children, name, role, state, extents and its `click` action come
//! from the shared `Tree` the app hands to [`Provider::publish`] after each frame.
//!
//! Actions and `GrabFocus` come from another process, so they are queued as [`Request`]s for the app's own event loop
//! ([`Provider::take_requests`]); the provider never touches the app's state. Wayland gives a client no screen position, so every
//! extent is in window coordinates whatever coordinate type is asked.

use crate::{atspi_role, atspi_role_of, atspi_state, role_name, Tree};
use sankasi_toolkit::focus::Role;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use zbus::{Connection, ConnectionBuilder};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, Value};

const ROOT: &str = "/org/a11y/atspi/accessible/root";
const WINDOW: &str = "/org/a11y/atspi/accessible/window";
const NULL: &str = "/org/a11y/atspi/null";

/// What an assistive technology asked of the app (to be done on its own thread).
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// press the control with this key (`Action.DoAction`)
    Activate(String),
    /// move the keyboard focus to it (`Component.GrabFocus`)
    Focus(String),
    /// set a slider's value (`Value.CurrentValue`)
    SetValue(String, f64),
    /// move the text caret to this character offset (`Text.SetCaretOffset`)
    SetCaret(String, usize),
}

#[derive(Default)]
struct Shared {
    app: String,
    tree: Mutex<Tree>,
    requests: Mutex<Vec<Request>>,
    bus_name: OnceLock<String>,
    desktop: OnceLock<(String, String)>,
    /// written to when a request is queued, so the app's poll wakes (the other end is `Lazy`'s wake fd)
    wake: Mutex<Option<std::os::unix::net::UnixStream>>,
}

impl Shared {
    fn queue(&self, r: Request) {
        if let Ok(mut q) = self.requests.lock() {
            q.push(r);
        }
        self.wake_up();
    }

    fn wake_up(&self) {
        if let Ok(w) = self.wake.lock() {
            if let Some(w) = w.as_ref() {
                use std::io::Write;
                let _ = (&*w).write_all(&[1]);
            }
        }
    }
}

impl Default for Tree {
    fn default() -> Self {
        Tree { app_id: String::new(), window_title: String::new(), nodes: Vec::new(), meta: Default::default() }
    }
}

type Ref = (String, OwnedObjectPath);

fn path(p: &str) -> OwnedObjectPath {
    ObjectPath::try_from(p.to_string()).map(OwnedObjectPath::from).unwrap_or_else(|_| OwnedObjectPath::try_from(NULL).unwrap())
}

fn control_path(i: usize) -> String {
    format!("/org/a11y/atspi/accessible/c{i}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    Root,
    Window,
    Control(usize),
}

#[derive(Clone)]
struct Obj {
    sh: Arc<Shared>,
    which: Which,
}

macro_rules! wrapper {
    ($($t:ident),*) => {$(
        /// One AT-SPI interface of an object (zbus wants a type per interface).
        #[derive(Clone)]
        struct $t(Obj);
        impl std::ops::Deref for $t {
            type Target = Obj;
            fn deref(&self) -> &Obj {
                &self.0
            }
        }
    )*};
}
wrapper!(Accessible, Component, Action, Application, Cache, TextIf, ValueIf);

/// One cache entry as libatspi reads it: reference, application, parent, index in parent, child count, interfaces, name,
/// role, description, states.
type CacheItem = (Ref, Ref, Ref, i32, i32, Vec<String>, String, u32, String, Vec<u32>);

#[zbus::interface(name = "org.a11y.atspi.Cache")]
impl Cache {
    /// Every object of the app in one call (libatspi asks first thing, and again for each new object).
    fn get_items(&self) -> Vec<CacheItem> {
        let n = self.sh.tree.lock().map(|t| t.nodes.len()).unwrap_or(0);
        let mut v = Vec::with_capacity(n + 2);
        let mk = |which: Which, p: String| {
            let o = Obj { sh: self.sh.clone(), which };
            let acc = Accessible(o.clone());
            let parent = match which {
                Which::Root => acc.parent(),
                Which::Window => o.r(ROOT),
                Which::Control(_) => acc.parent(),
            };
            (
                o.r(&p),
                o.r(ROOT),
                parent,
                acc.get_index_in_parent(),
                o.count(),
                acc.get_interfaces(),
                acc.name(),
                acc.get_role(),
                String::new(),
                acc.get_state(),
            )
        };
        v.push(mk(Which::Root, ROOT.into()));
        v.push(mk(Which::Window, WINDOW.into()));
        for i in 0..n {
            v.push(mk(Which::Control(i), control_path(i)));
        }
        v
    }
}

/// Serve the interfaces `which` has at `p`.
async fn serve(server: &zbus::ObjectServer, p: &str, obj: &Obj) -> zbus::Result<()> {
    server.at(p, Accessible(obj.clone())).await?;
    match obj.which {
        Which::Root => {
            server.at(p, Application(obj.clone())).await?;
        }
        Which::Window => {
            server.at(p, Component(obj.clone())).await?;
        }
        Which::Control(_) => {
            server.at(p, Component(obj.clone())).await?;
            server.at(p, Action(obj.clone())).await?;
            server.at(p, TextIf(obj.clone())).await?;
            server.at(p, ValueIf(obj.clone())).await?;
        }
    }
    Ok(())
}

impl Obj {
    fn me(&self) -> String {
        self.sh.bus_name.get().cloned().unwrap_or_default()
    }

    fn r(&self, p: &str) -> Ref {
        (self.me(), path(p))
    }

    fn node(&self) -> Option<crate::Node> {
        match self.which {
            Which::Control(i) => self.sh.tree.lock().ok()?.nodes.get(i).cloned(),
            _ => None,
        }
    }

    fn defunct(&self) -> zbus::fdo::Error {
        zbus::fdo::Error::Failed("the control is gone".into())
    }

    fn children(&self) -> Vec<Ref> {
        if self.which == Which::Root { return vec![self.r(WINDOW)]; }
        let parent = match self.which { Which::Control(i) => Some(i), _ => None };
        self.sh.tree.lock().map(|t| t.children_of(parent).into_iter()
            .map(|i| self.r(&control_path(i))).collect()).unwrap_or_default()
    }

    fn count(&self) -> i32 { self.children().len() as i32 }
}

#[zbus::interface(name = "org.a11y.atspi.Accessible")]
impl Accessible {
    #[zbus(property)]
    fn name(&self) -> String {
        match self.which {
            Which::Root => self.sh.app.clone(),
            Which::Window => self.sh.tree.lock().map(|t| t.window_title.clone()).unwrap_or_default(),
            Which::Control(_) => self.node().map(|n| n.name).unwrap_or_default(),
        }
    }

    #[zbus(property)]
    fn description(&self) -> String {
        String::new()
    }

    #[zbus(property)]
    fn parent(&self) -> Ref {
        match self.which {
            Which::Root => {
                let (n, p) = self.sh.desktop.get().cloned().unwrap_or_default();
                (n, path(if p.is_empty() { NULL } else { &p }))
            }
            Which::Window => self.r(ROOT),
            Which::Control(i) => self.sh.tree.lock().ok().and_then(|t| t.parent_index(i))
                .map(|p| self.r(&control_path(p))).unwrap_or_else(|| self.r(WINDOW)),
        }
    }

    #[zbus(property)]
    fn child_count(&self) -> i32 {
        self.count()
    }

    #[zbus(property)]
    fn locale(&self) -> String {
        "en_US.UTF-8".into()
    }

    #[zbus(property)]
    fn accessible_id(&self) -> String {
        match self.which {
            Which::Root => self.sh.app.clone(),
            Which::Window => "window".into(),
            Which::Control(i) => self.node().map(|n| n.key).filter(|k| !k.is_empty()).unwrap_or_else(|| format!("c{i}")),
        }
    }

    // a tuple result is several out arguments in zbus; AT-SPI wants ONE struct `(so)`, so it is a one-element tuple
    fn get_child_at_index(&self, i: i32) -> zbus::fdo::Result<(Ref,)> {
        self.children().get(i as usize).cloned().map(|r| (r,))
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs("no such child".into()))
    }

    fn get_children(&self) -> Vec<Ref> { self.children() }

    fn get_index_in_parent(&self) -> i32 {
        match self.which {
            Which::Root => -1,
            Which::Window => 0,
            Which::Control(i) => self.sh.tree.lock().map(|t|
                t.children_of(t.parent_index(i)).iter().position(|&c| c == i)
                    .map(|p| p as i32).unwrap_or(-1)).unwrap_or(-1),
        }
    }

    fn get_relation_set(&self) -> Vec<(u32, Vec<Ref>)> {
        vec![]
    }

    fn get_role(&self) -> u32 {
        match self.which {
            Which::Root => atspi_role::APPLICATION,
            Which::Window => atspi_role::FRAME,
            Which::Control(_) => self.node().map(|n| atspi_role_of(n.role)).unwrap_or(atspi_role::UNKNOWN),
        }
    }

    fn get_role_name(&self) -> String {
        match self.which {
            Which::Root => "application".into(),
            Which::Window => "frame".into(),
            Which::Control(_) => self.node().map(|n| role_name(n.role).to_string()).unwrap_or_else(|| "unknown".into()),
        }
    }

    fn get_localized_role_name(&self) -> String {
        self.get_role_name()
    }

    fn get_state(&self) -> Vec<u32> {
        let m: u64 = match self.which {
            Which::Root => 1 << atspi_state::ENABLED,
            Which::Window => (1 << atspi_state::ENABLED) | (1 << atspi_state::ACTIVE) | (1 << atspi_state::VISIBLE) | (1 << atspi_state::SHOWING),
            Which::Control(_) => self.node().map(|n| n.state_mask()).unwrap_or(0),
        };
        vec![m as u32, (m >> 32) as u32]
    }

    fn get_attributes(&self) -> HashMap<String, String> {
        let mut m = HashMap::new();
        if let Which::Control(_) = self.which {
            if let Some(n) = self.node() {
                if !n.key.is_empty() {
                    m.insert("id".into(), n.key);
                }
            }
        }
        m.insert("toolkit".into(), "sankasi".into());
        m
    }

    fn get_application(&self) -> (Ref,) {
        (self.r(ROOT),)
    }

    fn get_interfaces(&self) -> Vec<String> {
        let mut v = vec!["org.a11y.atspi.Accessible".to_string()];
        match self.which {
            Which::Root => v.push("org.a11y.atspi.Application".into()),
            Which::Window => v.push("org.a11y.atspi.Component".into()),
            Which::Control(_) => {
                v.push("org.a11y.atspi.Component".into());
                if self.node().is_some_and(|n| !matches!(n.role, sankasi_toolkit::focus::Role::List | sankasi_toolkit::focus::Role::Table | sankasi_toolkit::focus::Role::Group | sankasi_toolkit::focus::Role::Label)) { v.push("org.a11y.atspi.Action".into()); }
                if let Some(n) = self.node() {
                    if n.text.is_some() {
                        v.push("org.a11y.atspi.Text".into());
                    }
                    if n.value.is_some() {
                        v.push("org.a11y.atspi.Value".into());
                    }
                }
            }
        }
        v
    }
}

#[zbus::interface(name = "org.a11y.atspi.Component")]
impl Component {
    fn contains(&self, x: i32, y: i32, coord_type: u32) -> bool {
        let (x, y) = self.to_window(x, y, coord_type);
        let (bx, by, bw, bh) = self.extents();
        x >= bx && x < bx + bw && y >= by && y < by + bh
    }

    fn get_accessible_at_point(&self, x: i32, y: i32, coord_type: u32) -> (Ref,) {
        let (x, y) = self.to_window(x, y, coord_type);
        if matches!(self.which, Which::Window | Which::Control(_)) {
            if let Ok(tree) = self.sh.tree.lock() {
                if let Some(i) = (0..tree.nodes.len()).rev().find(|&i| {
                    let descendant = match self.which {
                        Which::Window => true,
                        Which::Control(parent) => {
                            let mut ancestor = tree.parent_index(i);
                            while let Some(index) = ancestor {
                                if index == parent { break; }
                                ancestor = tree.parent_index(index);
                            }
                            ancestor == Some(parent)
                        }
                        _ => false,
                    };
                    let r = tree.nodes[i].bounds;
                    descendant && x >= r.x as i32 && x < (r.x + r.w) as i32
                        && y >= r.y as i32 && y < (r.y + r.h) as i32
                }) {
                    return (self.r(&control_path(i)),);
                }
            }
        }
        ((String::new(), path(NULL)),)
    }

    fn get_extents(&self, coord_type: u32) -> ((i32, i32, i32, i32),) {
        let (ox, oy) = self.origin(coord_type);
        let e = self.extents();
        ((e.0 + ox, e.1 + oy, e.2, e.3),)
    }

    fn get_position(&self, coord_type: u32) -> (i32, i32) {
        let (ox, oy) = self.origin(coord_type);
        let e = self.extents();
        (e.0 + ox, e.1 + oy)
    }

    fn get_size(&self) -> (i32, i32) {
        let e = self.extents();
        (e.2, e.3)
    }

    fn get_layer(&self) -> u32 {
        3 // ATSPI_LAYER_WIDGET
    }

    #[zbus(name = "GetMDIZOrder")]
    fn get_mdiz_order(&self) -> i16 {
        0
    }

    fn grab_focus(&self) -> bool {
        match self.node() {
            Some(n) if n.focusable() && !n.key.is_empty() => {
                self.sh.queue(Request::Focus(n.key));
                true
            }
            _ => false,
        }
    }

    fn get_alpha(&self) -> f64 {
        1.0
    }
}

impl Obj {
    /// The window's screen position for a SCREEN (0) coordinate request, from the compositor's window registry (`origins`); (0, 0) for window
    /// coordinates, and when the compositor has not said where the window is.
    fn origin(&self, coord_type: u32) -> (i32, i32) {
        if coord_type != 0 {
            return (0, 0);
        }
        let title = self.sh.tree.lock().map(|t| t.window_title.clone()).unwrap_or_default();
        crate::origins::origin_of(&self.sh.app, &title).unwrap_or((0, 0))
    }

    /// A point given in `coord_type` as a point in the window.
    fn to_window(&self, x: i32, y: i32, coord_type: u32) -> (i32, i32) {
        let (ox, oy) = self.origin(coord_type);
        (x - ox, y - oy)
    }

    fn extents(&self) -> (i32, i32, i32, i32) {
        match self.which {
            Which::Control(_) => self.node().map(|n| (n.bounds.x as i32, n.bounds.y as i32, n.bounds.w as i32, n.bounds.h as i32)).unwrap_or_default(),
            _ => (0, 0, 0, 0),
        }
    }
}

#[zbus::interface(name = "org.a11y.atspi.Action")]
impl Action {
    #[zbus(property)]
    fn n_actions(&self) -> i32 {
        1
    }

    fn get_description(&self, i: i32) -> String {
        if i == 0 { "Press".into() } else { String::new() }
    }

    fn get_name(&self, i: i32) -> String {
        if i == 0 { "click".into() } else { String::new() }
    }

    fn get_localized_name(&self, i: i32) -> String {
        self.get_name(i)
    }

    fn get_key_binding(&self, _i: i32) -> String {
        String::new()
    }

    fn get_actions(&self) -> Vec<(String, String, String)> {
        vec![("click".into(), "Press".into(), String::new())]
    }

    fn do_action(&self, i: i32) -> zbus::fdo::Result<bool> {
        let n = self.node().ok_or_else(|| self.defunct())?;
        if i != 0 || !n.focusable() || n.key.is_empty() {
            return Ok(false);
        }
        self.sh.queue(Request::Activate(n.key));
        Ok(true)
    }
}

impl Obj {
    fn content(&self) -> Option<crate::TextContent> {
        self.node().and_then(|n| n.text)
    }

    fn text_str(&self) -> String {
        self.content().map(|t| t.text).unwrap_or_default()
    }
}

#[zbus::interface(name = "org.a11y.atspi.Text")]
impl TextIf {
    #[zbus(property)]
    fn character_count(&self) -> i32 {
        crate::text::count(&self.text_str()) as i32
    }

    #[zbus(property)]
    fn caret_offset(&self) -> i32 {
        self.content().map(|t| t.caret as i32).unwrap_or(0)
    }

    fn get_caret_offset(&self) -> i32 {
        self.caret_offset()
    }

    fn set_caret_offset(&self, offset: i32) -> bool {
        match self.node() {
            Some(n) if n.text.is_some() && offset >= 0 && !n.key.is_empty() => {
                self.sh.queue(Request::SetCaret(n.key, offset as usize));
                true
            }
            _ => false,
        }
    }

    fn get_text(&self, start: i32, end: i32) -> String {
        crate::text::get_text(&self.text_str(), start, end)
    }

    fn get_text_at_offset(&self, offset: i32, boundary: u32) -> (String, i32, i32) {
        crate::text::text_at_offset(&self.text_str(), offset, boundary)
    }

    fn get_text_before_offset(&self, offset: i32, boundary: u32) -> (String, i32, i32) {
        crate::text::text_before_offset(&self.text_str(), offset, boundary)
    }

    fn get_text_after_offset(&self, offset: i32, boundary: u32) -> (String, i32, i32) {
        crate::text::text_after_offset(&self.text_str(), offset, boundary)
    }

    fn get_string_at_offset(&self, offset: i32, granularity: u32) -> (String, i32, i32) {
        crate::text::string_at_offset(&self.text_str(), offset, granularity)
    }

    fn get_character_at_offset(&self, offset: i32) -> i32 {
        crate::text::get_text(&self.text_str(), offset, offset + 1).chars().next().map(|c| c as i32).unwrap_or(0)
    }

    fn get_n_selections(&self) -> i32 {
        self.content().and_then(|t| t.selection).is_some() as i32
    }

    fn get_selection(&self, i: i32) -> zbus::fdo::Result<(i32, i32)> {
        match (i, self.content().and_then(|t| t.selection)) {
            (0, Some((a, b))) => Ok((a as i32, b as i32)),
            _ => Err(zbus::fdo::Error::InvalidArgs("no such selection".into())),
        }
    }

    fn get_attributes(&self, _offset: i32) -> (HashMap<String, String>, i32, i32) {
        (HashMap::new(), 0, crate::text::count(&self.text_str()) as i32)
    }

    fn get_default_attributes(&self) -> HashMap<String, String> {
        HashMap::new()
    }

    fn get_character_extents(&self, _offset: i32, _coord_type: u32) -> (i32, i32, i32, i32) {
        (0, 0, 0, 0)
    }

    fn get_offset_at_point(&self, _x: i32, _y: i32, _coord_type: u32) -> i32 {
        -1
    }

    fn get_range_extents(&self, _start: i32, _end: i32, _coord_type: u32) -> (i32, i32, i32, i32) {
        self.extents()
    }
}

#[zbus::interface(name = "org.a11y.atspi.Value")]
impl ValueIf {
    #[zbus(property)]
    fn minimum_value(&self) -> f64 {
        self.node().and_then(|n| n.value).map(|v| v.min).unwrap_or(0.0)
    }

    #[zbus(property)]
    fn maximum_value(&self) -> f64 {
        self.node().and_then(|n| n.value).map(|v| v.max).unwrap_or(0.0)
    }

    #[zbus(property)]
    fn minimum_increment(&self) -> f64 {
        self.node().and_then(|n| n.value).map(|v| v.step).unwrap_or(0.0)
    }

    #[zbus(property)]
    fn current_value(&self) -> f64 {
        self.node().and_then(|n| n.value).map(|v| v.current).unwrap_or(0.0)
    }

    #[zbus(property)]
    fn set_current_value(&mut self, v: f64) {
        if let Some(n) = self.node() {
            if let Some(r) = n.value {
                if !n.key.is_empty() && n.enabled {
                    self.sh.queue(Request::SetValue(n.key, v.clamp(r.min, r.max)));
                }
            }
        }
    }
}

#[zbus::interface(name = "org.a11y.atspi.Application")]
impl Application {
    #[zbus(property)]
    fn toolkit_name(&self) -> String {
        "sankasi-toolkit".into()
    }

    #[zbus(property)]
    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").into()
    }

    #[zbus(property)]
    fn atspi_version(&self) -> String {
        "2.1".into()
    }

    #[zbus(property)]
    fn id(&self) -> i32 {
        0
    }

    fn get_locale(&self, _lctype: u32) -> String {
        "en_US.UTF-8".into()
    }

    fn get_application_bus_address(&self) -> String {
        String::new()
    }
}

/// The running provider of one app.
pub struct Provider {
    conn: Connection,
    /// zbus may run on tokio (see Cargo.toml); the runtime lives as long as the connection (declared after it: dropped after it)
    rt: tokio::runtime::Runtime,
    sh: Arc<Shared>,
    registered: usize,
    last_focus: Option<String>,
    /// the tree as last published, to tell what changed
    last_tree: Tree,
    /// the window has been announced as active (screen readers ignore focus in a window they were never told is active)
    window_announced: bool,
}

/// Why the provider could not start (no accessibility bus in this session is the usual reason; apps then run without it).
#[derive(Debug)]
pub struct StartError(pub String);

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AT-SPI provider: {}", self.0)
    }
}

impl std::error::Error for StartError {}

fn err<E: std::fmt::Display>(e: E) -> StartError {
    StartError(e.to_string())
}

/// The accessibility bus address: `GetAddress` on the session bus (`org.a11y.Bus`), or `$AT_SPI_BUS_ADDRESS`.
pub fn bus_address() -> Result<String, StartError> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(err)?;
    rt.block_on(bus_address_async())
}

async fn bus_address_async() -> Result<String, StartError> {
    if let Ok(a) = std::env::var("AT_SPI_BUS_ADDRESS") {
        if !a.is_empty() {
            return Ok(a);
        }
    }
    let session = Connection::session().await.map_err(err)?;
    let reply = session
        .call_method(Some("org.a11y.Bus"), "/org/a11y/bus", Some("org.a11y.Bus"), "GetAddress", &())
        .await
        .map_err(err)?;
    reply.body().deserialize::<String>().map_err(err)
}

impl Provider {
    /// Connect to the accessibility bus as `app` and register with the registry. Runs its own threads.
    pub fn start(app: &str) -> Result<Provider, StartError> {
        Self::start_with_wake(app, None)
    }

    /// `start`, writing a byte to `wake` whenever a request is queued (a wake fd for the app's poll).
    pub fn start_with_wake(app: &str, wake: Option<std::os::unix::net::UnixStream>) -> Result<Provider, StartError> {
        // zbus on tokio (any crate of a workspace build can switch that feature on) needs a runtime that is driven: the
        // blocking API of zbus then spawns onto a current-thread runtime nobody drives. So the provider owns a runtime and
        // uses the async API on it.
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().thread_name("a11y-zbus").build().map_err(err)?;
        let sh = Arc::new(Shared { app: app.to_string(), wake: Mutex::new(wake), ..Default::default() });
        let sh2 = sh.clone();
        let conn = rt.block_on(async move {
            let addr = bus_address_async().await?;
            let conn = ConnectionBuilder::address(addr.as_str()).map_err(err)?.build().await.map_err(err)?;
            let name = conn.unique_name().map(|n| n.to_string()).unwrap_or_default();
            let _ = sh2.bus_name.set(name.clone());
            {
                let server = conn.object_server();
                for (p, which) in [(ROOT, Which::Root), (WINDOW, Which::Window)] {
                    serve(&server, p, &Obj { sh: sh2.clone(), which }).await.map_err(err)?;
                }
                server.at("/org/a11y/atspi/cache", Cache(Obj { sh: sh2.clone(), which: Which::Root })).await.map_err(err)?;
            }
            // the registry makes the app a child of the desktop and tells us the desktop's reference
            let me: Ref = (name, path(ROOT));
            let reply = conn
                .call_method(Some("org.a11y.atspi.Registry"), ROOT, Some("org.a11y.atspi.Socket"), "Embed", &(me,))
                .await
                .map_err(err)?;
            if let Ok((n, p)) = reply.body().deserialize::<(String, OwnedObjectPath)>() {
                let _ = sh2.desktop.set((n, p.to_string()));
            }
            Ok::<Connection, StartError>(conn)
        })?;
        sh.wake_up(); // the app publishes the tree it held back
        Ok(Provider { conn, rt, sh, registered: 0, last_focus: None, last_tree: Tree::default(), window_announced: false })
    }

    /// The bus name of the app on the accessibility bus.
    pub fn bus_name(&self) -> String {
        self.sh.bus_name.get().cloned().unwrap_or_default()
    }

    /// Hand over the tree as drawn now (after each frame; cheap when nothing changed). Moves of the keyboard focus are announced
    /// as `Object:StateChanged:focused`.
    pub fn publish(&mut self, tree: &Tree) {
        {
            let mut t = match self.sh.tree.lock() {
                Ok(t) => t,
                Err(e) => e.into_inner(),
            };
            if *t == *tree {
                return;
            }
            *t = tree.clone();
        }
        // objects for every control index seen so far (they stay; a control that is gone answers "defunct")
        for i in self.registered..tree.nodes.len() {
            let p = control_path(i);
            let obj = Obj { sh: self.sh.clone(), which: Which::Control(i) };
            let _ = self.rt.block_on(serve(&self.conn.object_server(), p.as_str(), &obj));
        }
        self.registered = self.registered.max(tree.nodes.len());
        // BL448: libatspi caches role/name/parent/state before an app's first
        // frame. Refresh the cache when that frame (or a new directory/pane)
        // arrives; serving updated properties alone leaves Orca reading the
        // old empty title and controls. AddAccessible also updates existing refs.
        let cache = Cache(Obj { sh: self.sh.clone(), which: Which::Root });
        for item in cache.get_items() {
            let _ = self.rt.block_on(self.conn.emit_signal(None::<&str>, "/org/a11y/atspi/cache",
                "org.a11y.atspi.Cache", "AddAccessible", &(item,)));
        }
        if self.last_tree.window_title != tree.window_title {
            self.emit(WINDOW, "PropertyChange", "accessible-name", 0, 0, Value::from(tree.window_title.as_str()));
        }

        let now = tree.focused().map(|n| n.key.clone()).filter(|k| !k.is_empty());
        if now != self.last_focus {
            if let Some(old) = self.last_focus.take() {
                if let Some(i) = tree.nodes.iter().position(|n| n.key == old) {
                    self.emit_focus(i, 0);
                }
            }
            if let Some(new) = &now {
                if let Some(i) = tree.nodes.iter().position(|n| &n.key == new) {
                    self.emit_focus(i, 1);
                }
            }
            self.last_focus = now;
        }
        if !self.window_announced && !tree.nodes.is_empty() {
            // Orca takes the active window from these two events; a focus event in a window it never saw activate is dropped
            let props: HashMap<&str, Value<'_>> = HashMap::new();
            let _ = self.rt.block_on(self.conn.emit_signal(None::<&str>, WINDOW, "org.a11y.atspi.Event.Window", "Activate", &("", 0i32, 0i32, Value::from(0i32), props)));
            self.emit(WINDOW, "StateChanged", "active", 1, 0, Value::from(0i32));
            self.window_announced = true;
            // and the focus the app already has
            if let Some(i) = tree.nodes.iter().position(|n| n.focused) {
                self.emit_focus(i, 1);
            }
        }
        self.emit_changes(tree);
        for i in tree.nodes.len()..self.last_tree.nodes.len() {
            let reference = (self.bus_name(), path(&control_path(i)));
            let _ = self.rt.block_on(self.conn.emit_signal(None::<&str>, "/org/a11y/atspi/cache",
                "org.a11y.atspi.Cache", "RemoveAccessible", &(reference,)));
        }
        self.last_tree = tree.clone();
    }

    /// `ChildrenChanged` for controls that came or went, `TextChanged` (what was removed, what was inserted) and
    /// `TextCaretMoved` for controls whose text changed (Orca speaks new terminal output from these).
    fn emit_changes(&self, tree: &Tree) {
        let old = &self.last_tree;
        let child_ref = |i: usize| {
            let me = self.bus_name();
            zbus::zvariant::StructureBuilder::new()
                .add_field(me)
                .add_field(ObjectPath::try_from(control_path(i)).unwrap_or_else(|_| ObjectPath::try_from(NULL).unwrap()))
                .build()
        };
        for i in old.nodes.len()..tree.nodes.len() {
            let parent = tree.parent_index(i);
            let p = parent.map(control_path).unwrap_or_else(|| WINDOW.into());
            let index = tree.children_of(parent).iter().position(|&c| c == i).unwrap() as i32;
            self.emit(&p, "ChildrenChanged", "add", index, 0, Value::Structure(child_ref(i)));
        }
        for i in (tree.nodes.len()..old.nodes.len()).rev() {
            let parent = old.parent_index(i);
            let p = parent.map(control_path).unwrap_or_else(|| WINDOW.into());
            let index = old.children_of(parent).iter().position(|&c| c == i).unwrap() as i32;
            self.emit(&p, "ChildrenChanged", "remove", index, 0, Value::Structure(child_ref(i)));
        }
        for (i, n) in tree.nodes.iter().enumerate() {
            if let Some(previous) = old.nodes.iter().find(|o| o.key == n.key) {
                // BL2420: a control whose name carries a live value (Wi-Fi strength, battery level, volume) says so when the name changes
                if previous.name != n.name {
                    self.emit(&control_path(i), "PropertyChange", "accessible-name", 0, 0, Value::from(n.name.as_str()));
                }
                for (name, bit) in [("selected", atspi_state::SELECTED), ("enabled", atspi_state::ENABLED), ("sensitive", atspi_state::SENSITIVE)] {
                    let mask = 1u64 << bit;
                    if (previous.state_mask() ^ n.state_mask()) & mask != 0 {
                        self.emit(&control_path(i), "StateChanged", name, i32::from(n.state_mask() & mask != 0), 0, Value::from(0i32));
                    }
                }
            }
            let Some(new_t) = &n.text else { continue };
            let old_t = old.nodes.iter().find(|o| !n.key.is_empty() && o.key == n.key).and_then(|o| o.text.as_ref());
            let p = control_path(i);
            let old_text = old_t.map(|t| t.text.as_str()).unwrap_or("");
            if old_text != new_t.text {
                let (pre, suf) = crate::text::changed_span(old_text, &new_t.text);
                let (oc, nc) = (crate::text::count(old_text), crate::text::count(&new_t.text));
                let removed = crate::text::get_text(old_text, pre as i32, (oc - suf) as i32);
                let added = crate::text::get_text(&new_t.text, pre as i32, (nc - suf) as i32);
                if !removed.is_empty() {
                    self.emit(&p, "TextChanged", "delete", pre as i32, crate::text::count(&removed) as i32, Value::from(removed));
                }
                if !added.is_empty() {
                    self.emit(&p, "TextChanged", "insert", pre as i32, crate::text::count(&added) as i32, Value::from(added));
                }
            }
            if old_t.map(|t| t.selection) != Some(new_t.selection) {
                self.emit(&p, "TextSelectionChanged", "", 0, 0, Value::from(0i32));
            }
            if old_t.map(|t| t.caret) != Some(new_t.caret) {
                self.emit(&p, "TextCaretMoved", "", new_t.caret as i32, 0, Value::from(0i32));
            }
        }
    }

    fn emit(&self, path: &str, member: &str, detail: &str, d1: i32, d2: i32, v: Value<'_>) {
        let props: HashMap<&str, Value<'_>> = HashMap::new();
        let _ = self.rt.block_on(self.conn.emit_signal(None::<&str>, path, "org.a11y.atspi.Event.Object", member, &(detail, d1, d2, v, props)));
    }

    fn emit_focus(&self, idx: usize, on: i32) {
        self.emit(&control_path(idx), "StateChanged", "focused", on, 0, Value::from(0i32));
    }

    /// What assistive technology asked since the last call: run these in the app's event loop.
    pub fn take_requests(&self) -> Vec<Request> {
        match self.sh.requests.lock() {
            Ok(mut q) => std::mem::take(&mut *q),
            Err(e) => std::mem::take(&mut *e.into_inner()),
        }
    }

    /// For tests: the accessible roles the provider would give `r`.
    pub fn role_number(r: Role) -> u32 {
        atspi_role_of(r)
    }
}

/// The provider as an app uses it: started on a thread (the accessibility bus may be absent or slow; the app never waits for
/// it), fed the tree after each frame, polled for requests through a wake fd that goes in the app's poll set. With no
/// accessibility bus (or `SANKASI_A11Y=0`) every call is a no-op.
pub struct Lazy {
    rx: Option<std::sync::mpsc::Receiver<Result<Provider, StartError>>>,
    provider: Option<Provider>,
    wake_r: std::os::unix::net::UnixStream,
    pending: Option<Tree>,
    /// BL4327: the writing end is gone (export switched off, the bus absent, or the provider failed to start): the read end then reports hang-up for ever, and a poll set that
    /// holds it returns at once, every time (the installer in the kiosk session spun at 99 % CPU, 500 000 loop passes a second). A closed wake fd is not given to poll.
    wake_closed: bool,
}

impl Lazy {
    pub fn new(app: &str) -> Lazy {
        Self::new_with(app, !std::env::var("SANKASI_A11Y").map(|v| v == "0").unwrap_or(false))
    }

    /// `new` with the export switched on or off explicitly (`SANKASI_A11Y=0` is off).
    pub fn new_with(app: &str, enabled: bool) -> Lazy {
        let (r, w) = std::os::unix::net::UnixStream::pair().expect("wake socketpair");
        let _ = r.set_nonblocking(true);
        let _ = w.set_nonblocking(true);
        let rx = if !enabled {
            None
        } else {
            let (tx, rx) = std::sync::mpsc::channel();
            let app = app.to_string();
            std::thread::spawn(move || {
                let _ = tx.send(Provider::start_with_wake(&app, Some(w)));
            });
            Some(rx)
        };
        Lazy { rx, provider: None, wake_r: r, pending: None, wake_closed: !enabled }
    }

    /// The fd to poll: readable when a request is waiting (or the provider just came up).
    pub fn wake_fd(&self) -> std::os::fd::RawFd {
        use std::os::fd::AsRawFd;
        if self.wake_closed {
            return -1;
        }
        self.wake_r.as_raw_fd()
    }

    /// A duplicate of the wake fd that an event loop (calloop) can own; reading either drains both.
    pub fn wake_owned(&self) -> std::io::Result<std::os::fd::OwnedFd> {
        self.wake_r.try_clone().map(std::os::fd::OwnedFd::from)
    }

    fn poll_start(&mut self) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Ok(p)) => {
                    self.provider = Some(p);
                    self.rx = None;
                }
                Ok(Err(e)) => {
                    self.wake_closed = true;
                    eprintln!("{e} (the app runs without accessibility export)");
                    self.rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(_) => self.rx = None,
            }
        }
    }

    /// Hand over the tree after a frame.
    pub fn publish(&mut self, tree: &Tree) {
        self.poll_start();
        match self.provider.as_mut() {
            Some(p) => {
                p.publish(tree);
                self.pending = None;
            }
            None if self.rx.is_some() => self.pending = Some(tree.clone()),
            None => {}
        }
    }

    /// Requests from assistive technology since the last call (and the tree held back while the provider was starting).
    pub fn take_requests(&mut self) -> Vec<Request> {
        use std::io::Read;
        let mut sink = [0u8; 64];
        loop {
            match (&self.wake_r).read(&mut sink) {
                Ok(0) => { self.wake_closed = true; break; } // end of file: nobody will ever write again
                Ok(_) => {}
                Err(_) => break,
            }
        }
        self.poll_start();
        if let (Some(p), Some(t)) = (self.provider.as_mut(), self.pending.take()) {
            p.publish(&t);
        }
        self.provider.as_ref().map(|p| p.take_requests()).unwrap_or_default()
    }

    /// Whether the provider is serving.
    pub fn running(&self) -> bool {
        self.provider.is_some()
    }
}


#[cfg(test)]
mod bl4327_tests {
    use super::*;

    /// BL4327: with the export off the wake descriptor is never handed to poll (its read end reports hang-up for ever: every wait returned at once).
    #[test]
    fn bl4327_a_closed_wake_fd_is_not_polled() {
        let mut lazy = Lazy::new_with("bl4327", false);
        assert!(lazy.wake_fd() < 0, "export off: no descriptor to poll");
        assert!(lazy.take_requests().is_empty());
        assert!(lazy.wake_fd() < 0);
    }

    /// The writer is gone after start-up (EOF on the read end): the first drain notices and the descriptor leaves the poll set.
    #[test]
    fn bl4327_an_end_of_file_on_the_wake_fd_takes_it_out_of_the_poll_set() {
        let mut lazy = Lazy::new_with("bl4327", false);
        lazy.wake_closed = false; // as if the export had started and its writer then went away (it was dropped inside new_with)
        assert!(lazy.wake_fd() >= 0);
        let mut p = [libc::pollfd { fd: lazy.wake_fd(), events: libc::POLLIN, revents: 0 }];
        // SAFETY: one pollfd we own.
        let n = unsafe { libc::poll(p.as_mut_ptr(), 1, 0) };
        assert_eq!(n, 1, "an end-of-file descriptor is ready at once: that is the spin");
        lazy.take_requests();
        assert!(lazy.wake_fd() < 0, "after the drain saw end of file it is not polled any more");
    }
}

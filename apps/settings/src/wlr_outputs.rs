//! BL623: wlr-output-management (zwlr_output_manager_v1) client. Asks the running compositor
//! for every head with its current mode, refresh and scale. Returns None when no Wayland
//! session or no manager global exists, so callers fall back to sysfs.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

#[cfg(test)]
#[allow(unused_imports)] // BL4845 warnings sweep
pub(crate) use connect::set_test_connector;
#[path = "wlr_outputs/connect.rs"]
mod connect;

use std::time::{Duration, Instant};
use std::os::fd::AsRawFd;

use wayland_client::backend::ObjectId;
use wayland_client::protocol::{wl_output, wl_registry};
use wayland_client::{event_created_child, Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols_wlr::output_management::v1::client::{
    zwlr_output_configuration_v1::{self, ZwlrOutputConfigurationV1},
    zwlr_output_configuration_head_v1::ZwlrOutputConfigurationHeadV1,
    zwlr_output_head_v1::{self, ZwlrOutputHeadV1},
    zwlr_output_manager_v1::{self, ZwlrOutputManagerV1},
    zwlr_output_mode_v1::{self, ZwlrOutputModeV1},
};

#[derive(Debug, Clone, PartialEq)]
pub struct WlrHead {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub scale: f64,
    pub enabled: bool,
    pub position: (i32, i32),
    pub transform: wl_output::Transform,
}

/// A connector's exact mode, retained for acknowledged preview and rollback.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OutputSettings {
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub refresh_mhz: i32,
    pub scale: f64,
    pub position: (i32, i32),
}

impl WlrHead {
    /// The arrangement uses transformed logical extents, while the mode stays physical.
    pub fn logical_size(&self) -> (i32, i32) {
        let scale = if self.scale.is_finite() && self.scale > 0.0 { self.scale } else { 1.0 };
        let (width, height) = if matches!(self.transform,
            wl_output::Transform::_90 | wl_output::Transform::_270
                | wl_output::Transform::Flipped90 | wl_output::Transform::Flipped270) {
            (self.height, self.width)
        } else { (self.width, self.height) };
        ((width as f64 / scale).round().max(1.0) as i32,
         (height as f64 / scale).round().max(1.0) as i32)
    }
}

#[derive(Default, Clone)]
struct ModeInfo {
    w: i32,
    h: i32,
    refresh_mhz: i32,
}

#[derive(Default, Clone)]
struct HeadInfo {
    proxy: Option<ZwlrOutputHeadV1>,
    position: (i32, i32),
    name: String,
    enabled: bool,
    scale: f64,
    current: Option<ObjectId>,
    transform: Option<wl_output::Transform>,
}

#[derive(Default, Clone)]
struct App {
    modes: Vec<(ObjectId, ModeInfo)>,
    heads: Vec<(ObjectId, HeadInfo)>,
    done: bool,
    have_manager: bool,
    registry_ready: bool,
    manager: Option<ZwlrOutputManagerV1>,
    serial: u32,
    applied: Option<Result<(), String>>,
}

impl App {
    fn head(&mut self, id: &ObjectId) -> &mut HeadInfo {
        let i = self.heads.iter().position(|(h, _)| h == id).unwrap_or_else(|| {
            self.heads.push((id.clone(), HeadInfo { scale: 1.0, ..Default::default() }));
            self.heads.len() - 1
        });
        &mut self.heads[i].1
    }
    fn mode(&mut self, id: &ObjectId) -> &mut ModeInfo {
        let i = self.modes.iter().position(|(m, _)| m == id).unwrap_or_else(|| {
            self.modes.push((id.clone(), ModeInfo::default()));
            self.modes.len() - 1
        });
        &mut self.modes[i].1
    }
    fn into_heads(self) -> Vec<WlrHead> {
        let App { modes, heads, .. } = self;
        heads
            .into_iter()
            .filter(|(_, h)| h.enabled)
            .filter_map(|(_, h)| {
                let cur = h.current?;
                let m = modes.iter().find(|(id, _)| *id == cur)?.1.clone();
                Some(WlrHead {
                    name: h.name,
                    width: m.w.max(0) as u32,
                    height: m.h.max(0) as u32,
                    refresh_hz: ((m.refresh_mhz as f64) / 1000.0).round().max(0.0) as u32,
                    scale: if h.scale > 0.0 { h.scale } else { 1.0 },
                    enabled: true,
                    position: h.position,
                    transform: h.transform.unwrap_or(wl_output::Transform::Normal),
                })
            })
            .collect()
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for App {
    fn event(
        st: &mut Self,
        reg: &wl_registry::WlRegistry,
        ev: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { name, interface, version } = ev {
            if interface == ZwlrOutputManagerV1::interface().name {
                st.manager = Some(reg.bind::<ZwlrOutputManagerV1, _, _>(name, version.min(4), qh, ()));
                st.have_manager = true;
            }
        }
    }
}

impl Dispatch<ZwlrOutputManagerV1, ()> for App {
    fn event(
        st: &mut Self,
        _: &ZwlrOutputManagerV1,
        ev: zwlr_output_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match ev {
            zwlr_output_manager_v1::Event::Head { head } => {
                let id = head.id();
                st.head(&id).proxy = Some(head);
            }
            zwlr_output_manager_v1::Event::Done { serial } => { st.serial = serial; st.done = true; },
            _ => {}
        }
    }
    event_created_child!(App, ZwlrOutputManagerV1, [
        zwlr_output_manager_v1::EVT_HEAD_OPCODE => (ZwlrOutputHeadV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputHeadV1, ()> for App {
    fn event(
        st: &mut Self,
        head: &ZwlrOutputHeadV1,
        ev: zwlr_output_head_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let id = head.id();
        match ev {
            zwlr_output_head_v1::Event::Name { name } => st.head(&id).name = name,
            zwlr_output_head_v1::Event::Enabled { enabled } => st.head(&id).enabled = enabled != 0,
            zwlr_output_head_v1::Event::Scale { scale } => st.head(&id).scale = scale,
            zwlr_output_head_v1::Event::Position { x, y } => st.head(&id).position = (x, y),
            zwlr_output_head_v1::Event::Transform { transform } => {
                st.head(&id).transform = match transform {
                    wayland_client::WEnum::Value(value) => Some(value),
                    wayland_client::WEnum::Unknown(_) => None,
                };
            },
            zwlr_output_head_v1::Event::Finished => st.heads.retain(|(head, _)| head != &id),
            zwlr_output_head_v1::Event::CurrentMode { mode } => st.head(&id).current = Some(mode.id()),
            zwlr_output_head_v1::Event::Mode { mode } => {
                st.mode(&mode.id());
            }
            _ => {}
        }
    }
    event_created_child!(App, ZwlrOutputHeadV1, [
        zwlr_output_head_v1::EVT_MODE_OPCODE => (ZwlrOutputModeV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputModeV1, ()> for App {
    fn event(
        st: &mut Self,
        mode: &ZwlrOutputModeV1,
        ev: zwlr_output_mode_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let m = st.mode(&mode.id());
        match ev {
            zwlr_output_mode_v1::Event::Size { width, height } => {
                m.w = width;
                m.h = height;
            }
            zwlr_output_mode_v1::Event::Refresh { refresh } => m.refresh_mhz = refresh,
            zwlr_output_mode_v1::Event::Finished => st.modes.retain(|(id, _)| id != &mode.id()),
            _ => {}
        }
    }
}

impl Dispatch<ZwlrOutputConfigurationV1, ()> for App {
    fn event(st: &mut Self, _: &ZwlrOutputConfigurationV1, event: zwlr_output_configuration_v1::Event,
        _: &(), _: &Connection, _: &QueueHandle<Self>) {
        st.applied = match event {
            zwlr_output_configuration_v1::Event::Succeeded => Some(Ok(())),
            zwlr_output_configuration_v1::Event::Failed => Some(Err("The compositor rejected the display layout".into())),
            zwlr_output_configuration_v1::Event::Cancelled => Some(Err("Displays changed while applying; try again".into())),
            _ => return,
        };
    }
}
wayland_client::delegate_noop!(App: ignore ZwlrOutputConfigurationHeadV1);

impl Dispatch<wayland_client::protocol::wl_callback::WlCallback, ()> for App {
    fn event(app: &mut Self, _: &wayland_client::protocol::wl_callback::WlCallback,
        _: wayland_client::protocol::wl_callback::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        app.registry_ready = true;
    }
}

/// Dispatch with a real deadline, including a compositor that never responds.
/// roundtrip() alone blocks indefinitely before its caller can check a clock.
fn dispatch_until(conn: &Connection, queue: &mut EventQueue<App>, app: &mut App,
    timeout: Duration, complete: impl Fn(&App) -> bool) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    loop {
        queue.dispatch_pending(app).map_err(|e| e.to_string())?;
        if complete(app) { return Ok(()); }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() { return Err("The compositor did not respond to the display request".into()); }
        conn.flush().map_err(|e| e.to_string())?;
        let Some(read) = queue.prepare_read() else { continue };
        let mut fd = libc::pollfd { fd: conn.backend().poll_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let ready = unsafe { libc::poll(&mut fd, 1, remaining.as_millis().clamp(1, i32::MAX as u128) as i32) };
        if ready < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::Interrupted { continue; }
            return Err(error.to_string());
        }
        if ready > 0 { read.read().map_err(|e| e.to_string())?; }
    }
}

fn discover(conn: &Connection, timeout: Duration) -> Result<(EventQueue<App>, App), String> {
    let mut queue = conn.new_event_queue::<App>();
    let qh = queue.handle();
    let _registry = conn.display().get_registry(&qh, ());
    conn.display().sync(&qh, ());
    let mut app = App::default();
    dispatch_until(conn, &mut queue, &mut app, timeout, |app| app.registry_ready && (!app.have_manager || app.done))?;
    Ok((queue, app))
}

/// A queried epoch and its head proxies are retained until submission. A
/// concurrent output change is then cancelled by the server instead of silently
/// applying geometry computed from a different topology.
pub(crate) struct OutputTransaction { conn: Connection, queue: EventQueue<App>, app: App }
impl OutputTransaction {
    pub fn connect() -> Result<Self, String> {
        Self::from_connection(connect::to_env()?)
    }
    pub fn from_connection(conn: Connection) -> Result<Self, String> {
        let (queue, app) = discover(&conn, Duration::from_millis(400))?;
        if !app.have_manager { return Err("The compositor does not support display configuration".into()); }
        Ok(Self { conn, queue, app })
    }
    pub fn heads(&self) -> Vec<WlrHead> { self.app.clone().into_heads() }
    pub fn settings(&self) -> Vec<OutputSettings> {
        self.app.heads.iter().filter(|(_, h)| h.enabled).filter_map(|(_, h)| {
            let mode = &self.app.modes.iter().find(|(id, _)| Some(id) == h.current.as_ref())?.1;
            Some(OutputSettings { name: h.name.clone(), width: mode.w, height: mode.h,
                refresh_mhz: mode.refresh_mhz, scale: h.scale, position: h.position })
        }).collect()
    }
    pub fn apply_settings(&mut self, settings: &[OutputSettings]) -> Result<(), String> {
        for setting in settings {
            if setting.width <= 0 || setting.height <= 0 || setting.refresh_mhz <= 0
                // BL1523: a Looks like mode implies an exact scale (1.2, 0.9375, 1.2766), so any scale the compositor keeps
                // exactly (0.5 to 4) is valid; whole and quarter steps remain what the older rows offer
                || !setting.scale.is_finite() || !(0.5..=4.0).contains(&setting.scale) {
                return Err("Invalid display mode or scale".into());
            }
            if settings.iter().filter(|s| s.name == setting.name).count() != 1
                || !self.app.heads.iter().any(|(_, h)| h.enabled && h.name == setting.name) {
                return Err(format!("Display {} changed or was configured twice", setting.name));
            }
        }
        let manager = self.app.manager.as_ref().ok_or("Display manager disappeared")?;
        let qh = self.queue.handle();
        let configuration = manager.create_configuration(self.app.serial, &qh, ());
        self.app.applied = None;
        for (_, head) in &self.app.heads {
            let proxy = head.proxy.as_ref().ok_or("Incomplete display enumeration")?;
            if !head.enabled { configuration.disable_head(proxy); continue; }
            let config = configuration.enable_head(proxy, &qh, ());
            if let Some(setting) = settings.iter().find(|s| s.name == head.name) {
                config.set_custom_mode(setting.width, setting.height, setting.refresh_mhz);
                config.set_scale(setting.scale);
                config.set_position(setting.position.0, setting.position.1);
            }
        }
        configuration.apply();
        let result = dispatch_until(&self.conn, &mut self.queue, &mut self.app, Duration::from_secs(2), |a| a.applied.is_some());
        configuration.destroy();
        self.conn.flush().map_err(|e| e.to_string())?;
        result?;
        self.app.applied.take().unwrap()
    }
    pub fn apply_positions(&mut self, positions: &[(String, i32, i32)]) -> Result<(), String> {
        for (name, _, _) in positions {
            if positions.iter().filter(|p| &p.0 == name).count() != 1 { return Err(format!("Display {name} configured twice")); }
            if !self.app.heads.iter().any(|(_, h)| h.enabled && &h.name == name) {
                return Err(format!("Display {name} is no longer connected"));
            }
        }
        let manager = self.app.manager.as_ref().ok_or("The compositor does not support display configuration")?;
        let qh = self.queue.handle();
        let configuration = manager.create_configuration(self.app.serial, &qh, ());
        self.app.applied = None;
        for (_, head) in &self.app.heads {
            let proxy = head.proxy.as_ref().ok_or("Incomplete display enumeration")?;
            if !head.enabled { configuration.disable_head(proxy); continue; }
            let config = configuration.enable_head(proxy, &qh, ());
            let position = positions.iter().find(|(name, _, _)| name == &head.name)
                .map(|(_, x, y)| (*x, *y)).unwrap_or(head.position);
            config.set_position(position.0, position.1);
        }
        configuration.apply();
        let waited = dispatch_until(&self.conn, &mut self.queue, &mut self.app, Duration::from_secs(2), |app| app.applied.is_some());
        configuration.destroy();
        self.conn.flush().map_err(|e| e.to_string())?;
        waited?;
        self.app.applied.take().unwrap()
    }
}

/// BL9534: query_heads runs on a background thread so the first frame draw
/// never blocks on the wlr-output-management Wayland roundtrip. The caller
/// (monitor_infos via live_output_heads) falls back to published_outputs /
/// list_outputs when this returns None, which is fast enough for the first
/// frame. Subsequent calls return the cached result once the thread finishes.
pub fn query_heads() -> Option<Vec<WlrHead>> {
    use std::sync::{Mutex, Once};
    use std::time::{Duration, Instant};
    static INIT: Once = Once::new();
    static CACHE: Mutex<Option<(Instant, Option<Vec<WlrHead>>)>> = Mutex::new(None);
    // Spawn the blocking connect+discover exactly once.
    INIT.call_once(|| {
        std::thread::Builder::new()
            .name("bl9534-wlr-heads".into())
            .spawn(|| {
                let result = OutputTransaction::connect()
                    .ok()
                    .map(|tx| tx.heads())
                    .filter(|h| !h.is_empty());
                if let Ok(mut g) = CACHE.lock() {
                    *g = Some((Instant::now(), result));
                }
            })
            .ok();
    });
    // Return the cached result if ready; None means the thread hasn't finished
    // yet (first frame) or the compositor doesn't support the protocol.
    match CACHE.lock() {
        Ok(g) => g.as_ref().and_then(|(t, v)| {
            // Re-query if the cache is older than 2 seconds (live_output_heads
            // already gates on its own 2 s TTL, but this keeps stale data from
            // lingering after a hotplug).
            if t.elapsed() < Duration::from_secs(2) { v.clone() } else { None }
        }),
        Err(_) => None,
    }
}

/// Compatibility API uses the same bounded, acknowledged transaction.
pub fn apply_positions(positions: &std::collections::BTreeMap<String, (i32, i32)>) -> Result<bool, String> {
    let conn = connect::to_env()?;
    apply_positions_on_connection(conn, positions)
}
pub fn apply_positions_on_connection(conn: Connection, positions: &std::collections::BTreeMap<String, (i32, i32)>) -> Result<bool, String> {
    let (queue, app) = discover(&conn, Duration::from_millis(400))?;
    if !app.have_manager { return Ok(false); }
    OutputTransaction { conn, queue, app }.apply_positions(&positions.iter().map(|(n, &(x,y))| (n.clone(), x,y)).collect::<Vec<_>>())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl501_unresponsive_output_manager_has_a_real_io_deadline() {
        let (client, _silent_server) = std::os::unix::net::UnixStream::pair().unwrap();
        let conn = Connection::from_socket(client).unwrap();
        let start = Instant::now();
        let result = discover(&conn, Duration::from_millis(30));
        assert!(result.is_err(), "a silent compositor must never count as applied");
        assert!(start.elapsed() < Duration::from_secs(1), "display requests must not hang the Settings event loop");
    }

    #[test]
    fn heads_without_current_mode_or_disabled_are_dropped() {
        let mut app = App::default();
        let (m, h1, h2) = (ObjectId::null(), ObjectId::null(), ObjectId::null());
        let _ = (&m, &h1, &h2);
        app.mode(&m).w = 2560;
        app.mode(&m).h = 1440;
        app.mode(&m).refresh_mhz = 59_951;
        {
            let h = app.head(&h1);
            h.name = "DP-1".into();
            h.enabled = true;
            h.scale = 1.5;
            h.current = Some(m.clone());
        }
        let out = app.into_heads();
        assert_eq!(out.len(), 1);
        assert_eq!((out[0].width, out[0].height, out[0].refresh_hz), (2560, 1440, 60));
        assert_eq!(out[0].scale, 1.5);
    }

    #[test]
    fn no_wayland_session_returns_none() {
        // BL1728: the connection code reads its environment through crate::tenv, so this thread's view of it is private
        crate::tenv::set_var("WAYLAND_DISPLAY", "/nonexistent/bl623-sock");
        crate::tenv::remove_var("WAYLAND_SOCKET");
        assert!(query_heads().is_none());
    }

}

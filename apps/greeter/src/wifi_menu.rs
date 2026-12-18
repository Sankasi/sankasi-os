//! BL4408 (owner on the test laptop, 4 Dec: "why wifi connection is not available in login screen"): the login screen's top-right status is a Wi-Fi
//! menu, as on macOS: it lists the networks, joins one (asking for its password when it is secured) and shows the connected state. Drawn
//! to the design team's spec (design-review/greeter-wifi-0700/spec.md).
//!
//! A network joined here is a system connection of NetworkManager: no per-user permissions, its secret stored with it (psk-flags 0), set
//! to connect by itself, so Wi-Fi comes up at boot before anyone logs in (ssh and time sync work at the login screen too). The greeter
//! runs as `_greetd`; image/polkit/rules.d/49-sankasi-greeter-wifi.rules lets that one user scan, add a system connection and activate
//! it, nothing else.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::{Rgb, Theme};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

pub type Rect = (i32, i32, u32, u32);

/// One network in range.
#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub ssid: String,
    /// 0..100
    pub signal: u8,
    pub secured: bool,
    /// this machine is connected to it
    pub in_use: bool,
}

/// The Wi-Fi radio as NetworkManager reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Radio {
    /// not asked yet
    Unknown,
    On,
    Off,
    /// no Wi-Fi device at all
    NoAdapter,
    /// BL10054: no Wi-Fi device, and connected by cable (the VM said "No Wi-Fi Adapter" while it was online)
    Wired,
}

/// BL10054: what `nmcli -t -f TYPE,STATE device` says about the radio: None when there is a Wi-Fi device (ask it), else wired
/// when a cable is connected, or no adapter.
pub fn radio_from_devices(devices: &str) -> Option<Radio> {
    let rows: Vec<(&str, &str)> = devices.lines().map(|l| l.trim().split_once(':').unwrap_or((l.trim(), ""))).collect();
    if rows.iter().any(|(t, _)| *t == "wifi") {
        return None;
    }
    Some(if rows.iter().any(|(t, s)| *t == "ethernet" && s.starts_with("connected")) { Radio::Wired } else { Radio::NoAdapter })
}

/// Why a join failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JoinError {
    WrongPassword,
    Failed(String),
}

/// The system's Wi-Fi: NetworkManager in the greeter, a fake in the tests.
pub trait Backend: Send + Sync {
    fn scan(&self) -> Result<(Radio, Vec<Network>), String>;
    fn join(&self, ssid: &str, psk: Option<&str>) -> Result<(), JoinError>;
    fn set_radio(&self, on: bool) -> Result<(), String>;
}

/// The joining area under the list: the secured network picked, its password, and how the join is going.
#[derive(Clone, Debug, PartialEq)]
pub struct Join {
    pub ssid: String,
    pub password: String,
    pub show: bool,
    pub phase: JoinPhase,
}

#[derive(Clone, Debug, PartialEq)]
pub enum JoinPhase {
    Editing,
    Connecting,
    Failed(JoinError),
}

/// What a point of the menu is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Trigger,
    Switch,
    Row(usize),
    Rescan,
    Field,
    ShowHide,
    Cancel,
    Join,
    Retry,
    Panel,
}

enum Reply {
    Scan(Result<(Radio, Vec<Network>), String>),
    Join(String, Result<(), JoinError>),
    Radio(Result<(), String>),
}

/// the design team's measures (logical px).
pub const INSET: i32 = 24;
pub const TRIGGER_H: u32 = 32;
pub const PANEL_W: u32 = 320;
pub const PAD: i32 = 12;
pub const ROW_H: i32 = 40;
pub const MAX_ROWS: usize = 6;
pub const SHARED_NOTE: &str = "This network is shared with every account on this computer.";

pub struct WifiMenu {
    pub open: bool,
    pub radio: Radio,
    pub scanning: bool,
    pub networks: Vec<Network>,
    pub scroll: usize,
    pub join: Option<Join>,
    pub error: Option<String>,
    pub hover: Option<Hit>,
    backend: Arc<dyn Backend>,
    rx: Option<Receiver<Reply>>,
    /// where the trigger and the panel's parts were last drawn (hit testing reads these)
    trigger: Cell<Rect>,
    parts: std::cell::RefCell<Vec<(Rect, Hit)>>,
}

/// NetworkManager's networks, strongest first, the connected one on top; one row per name (its strongest access point).
pub fn order(mut nets: Vec<Network>) -> Vec<Network> {
    let mut best: HashMap<String, Network> = HashMap::new();
    for n in nets.drain(..) {
        if n.ssid.is_empty() {
            continue;
        }
        match best.get_mut(&n.ssid) {
            Some(b) => {
                let in_use = b.in_use || n.in_use;
                if n.signal > b.signal {
                    *b = n;
                }
                b.in_use = in_use;
            }
            None => {
                best.insert(n.ssid.clone(), n);
            }
        }
    }
    let mut v: Vec<Network> = best.into_values().collect();
    v.sort_by(|a, b| b.in_use.cmp(&a.in_use).then(b.signal.cmp(&a.signal)).then(a.ssid.to_lowercase().cmp(&b.ssid.to_lowercase())));
    v
}

/// `nmcli -t -f IN-USE,SSID,SIGNAL,SECURITY device wifi list`: fields split at unescaped ':' ("\:" is a colon in a name).
pub fn parse_scan(out: &str) -> Vec<Network> {
    let mut v = Vec::new();
    for line in out.lines() {
        let mut fields = Vec::new();
        let mut cur = String::new();
        let mut esc = false;
        for c in line.chars() {
            if esc {
                cur.push(c);
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == ':' {
                fields.push(std::mem::take(&mut cur));
            } else {
                cur.push(c);
            }
        }
        fields.push(cur);
        if fields.len() < 4 {
            continue;
        }
        let security = fields[3].trim();
        v.push(Network {
            in_use: fields[0].trim() == "*",
            ssid: fields[1].clone(),
            signal: fields[2].trim().parse().unwrap_or(0),
            secured: !security.is_empty() && security != "--",
        });
    }
    v
}

/// The NetworkManager settings of a network joined at the login screen: a system connection (an empty permissions list: every account,
/// and the login screen itself, may use it), connecting by itself, its secret kept with it (psk-flags 0: not in anyone's keyring), so it
/// comes up at boot before anyone logs in. (section, key) -> value, the shape AddConnection takes.
pub fn system_connection(ssid: &str, psk: Option<&str>, uuid: &str) -> Vec<(&'static str, &'static str, Setting)> {
    let mut v = vec![
        ("connection", "id", Setting::Str(ssid.to_string())),
        ("connection", "uuid", Setting::Str(uuid.to_string())),
        ("connection", "type", Setting::Str("802-11-wireless".into())),
        ("connection", "autoconnect", Setting::Bool(true)),
        ("connection", "permissions", Setting::StrList(Vec::new())),
        ("802-11-wireless", "ssid", Setting::Bytes(ssid.as_bytes().to_vec())),
        ("802-11-wireless", "mode", Setting::Str("infrastructure".into())),
        ("ipv4", "method", Setting::Str("auto".into())),
        ("ipv6", "method", Setting::Str("auto".into())),
    ];
    if let Some(p) = psk {
        v.push(("802-11-wireless-security", "key-mgmt", Setting::Str("wpa-psk".into())));
        v.push(("802-11-wireless-security", "psk", Setting::Str(p.to_string())));
        v.push(("802-11-wireless-security", "psk-flags", Setting::U32(0)));
    }
    v
}

/// A setting's value.
#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    Str(String),
    Bool(bool),
    U32(u32),
    Bytes(Vec<u8>),
    StrList(Vec<String>),
}

impl WifiMenu {
    pub fn new(backend: Arc<dyn Backend>) -> WifiMenu {
        WifiMenu {
            open: false,
            radio: Radio::Unknown,
            scanning: false,
            networks: Vec::new(),
            scroll: 0,
            join: None,
            error: None,
            hover: None,
            backend,
            rx: None,
            trigger: Cell::new((0, 0, 0, 0)),
            parts: std::cell::RefCell::new(Vec::new()),
        }
    }

    /// Where the trigger is (the status text drawn by the greeter before NetworkManager has answered).
    pub fn set_trigger(&self, r: Rect) {
        self.trigger.set(r);
    }

    pub fn trigger_rect(&self) -> Rect {
        self.trigger.get()
    }

    /// The network this machine is connected to.
    pub fn connected(&self) -> Option<&str> {
        self.networks.iter().find(|n| n.in_use).map(|n| n.ssid.as_str())
    }

    /// A background job is running (the window wakes often to collect it).
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }

    fn spawn(&mut self, job: impl FnOnce(&dyn Backend) -> Reply + Send + 'static) {
        let (tx, rx) = channel();
        let b = self.backend.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job(&*b));
        });
        self.rx = Some(rx);
    }

    /// Look for networks (in the background).
    pub fn start_scan(&mut self) {
        if self.busy() {
            return;
        }
        self.scanning = true;
        self.spawn(|b| Reply::Scan(b.scan()));
    }

    fn start_join(&mut self, ssid: String, psk: Option<String>) {
        self.error = None;
        match self.join.as_mut() {
            Some(j) if j.ssid == ssid => j.phase = JoinPhase::Connecting,
            _ => self.join = Some(Join { ssid: ssid.clone(), password: psk.clone().unwrap_or_default(), show: false, phase: JoinPhase::Connecting }),
        }
        self.spawn(move |b| Reply::Join(ssid.clone(), b.join(&ssid, psk.as_deref())));
    }

    /// Collect what a background job finished. True when the menu changed.
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else { return false };
        let reply = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                self.rx = None;
                self.scanning = false;
                return true;
            }
        };
        self.rx = None;
        match reply {
            Reply::Scan(r) => {
                self.scanning = false;
                match r {
                    Ok((radio, nets)) => {
                        self.radio = radio;
                        self.networks = order(nets);
                        self.error = None;
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            Reply::Join(ssid, r) => match r {
                Ok(()) => {
                    for n in self.networks.iter_mut() {
                        n.in_use = n.ssid == ssid;
                    }
                    self.networks = order(std::mem::take(&mut self.networks));
                    self.join = None;
                }
                Err(e) => {
                    if let Some(j) = self.join.as_mut() {
                        j.phase = JoinPhase::Failed(e);
                    }
                }
            },
            Reply::Radio(r) => {
                if let Err(e) = r {
                    self.error = Some(e);
                }
                self.start_scan();
            }
        }
        true
    }

    /// The trigger's words: the network, "Not Connected", "Wi-Fi Off" or "No Wi-Fi Adapter"; before NetworkManager has answered,
    /// `fallback` (the sysfs status).
    pub fn label(&self, fallback: &str) -> String {
        match self.radio {
            Radio::Unknown => fallback.to_string(),
            Radio::NoAdapter => "No Wi-Fi Adapter".into(),
            Radio::Wired => "Ethernet".into(),
            Radio::Off => "Wi-Fi Off".into(),
            Radio::On => self.connected().map(str::to_string).unwrap_or_else(|| "Not Connected".into()),
        }
    }

    /// What is at the point (x, y) of the last drawn frame.
    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        let inside = |r: &Rect| x >= r.0 && y >= r.1 && x < r.0 + r.2 as i32 && y < r.1 + r.3 as i32;
        if inside(&self.trigger.get()) {
            return Some(Hit::Trigger);
        }
        if !self.open {
            return None;
        }
        self.parts.borrow().iter().rev().find(|(r, _)| inside(r)).map(|(_, h)| *h)
    }

    /// The pointer moved. True when the hover changed.
    pub fn pointer(&mut self, x: i32, y: i32) -> bool {
        let h = self.hit(x, y);
        let changed = h != self.hover;
        self.hover = h;
        changed
    }

    /// A click at (x, y). Some(true): the menu took it (redraw); Some(false): it took it, nothing changed; None: not the menu's.
    pub fn click(&mut self, x: i32, y: i32) -> Option<bool> {
        let h = self.hit(x, y);
        if !self.open {
            if h == Some(Hit::Trigger) {
                self.open = true;
                self.start_scan();
                return Some(true);
            }
            return None;
        }
        match h {
            None => {
                // a click outside closes the menu (and is not passed on)
                self.close();
            }
            Some(Hit::Trigger) => self.close(),
            Some(Hit::Panel) | Some(Hit::Field) => return Some(false),
            Some(Hit::Switch) => {
                if self.radio == Radio::On || self.radio == Radio::Off {
                    let on = self.radio == Radio::Off;
                    self.radio = if on { Radio::On } else { Radio::Off };
                    self.spawn(move |b| Reply::Radio(b.set_radio(on)));
                }
            }
            Some(Hit::Rescan) => self.start_scan(),
            Some(Hit::Row(i)) => {
                let Some(n) = self.networks.get(i).cloned() else { return Some(false) };
                if n.in_use {
                    return Some(false);
                }
                if n.secured {
                    self.join = Some(Join { ssid: n.ssid, password: String::new(), show: false, phase: JoinPhase::Editing });
                } else {
                    self.start_join(n.ssid, None);
                }
            }
            Some(Hit::ShowHide) => {
                if let Some(j) = self.join.as_mut() {
                    j.show = !j.show;
                }
            }
            Some(Hit::Cancel) => self.join = None,
            Some(Hit::Join) | Some(Hit::Retry) => self.submit(),
        }
        Some(true)
    }

    fn submit(&mut self) {
        if let Some(j) = self.join.clone() {
            if j.phase != JoinPhase::Connecting && !j.password.is_empty() {
                self.start_join(j.ssid, Some(j.password));
            }
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.join = None;
        self.hover = None;
    }

    /// Keys go to the menu while it is open.
    pub fn wants_keys(&self) -> bool {
        self.open
    }

    /// Typed text: the password of the network being joined.
    pub fn text(&mut self, s: &str) -> bool {
        match self.join.as_mut() {
            Some(j) if j.phase != JoinPhase::Connecting => {
                j.password.extend(s.chars().filter(|c| !c.is_control()));
                if matches!(j.phase, JoinPhase::Failed(_)) {
                    j.phase = JoinPhase::Editing;
                }
                true
            }
            _ => false,
        }
    }

    /// A key (evdev code): Enter joins, Backspace deletes, Escape cancels the join or closes the menu.
    pub fn key(&mut self, code: u32) -> bool {
        const KEY_ESC: u32 = 1;
        const KEY_BACKSPACE: u32 = 14;
        const KEY_ENTER: u32 = 28;
        const KEY_KPENTER: u32 = 96;
        match code {
            KEY_ESC => {
                if self.join.is_some() {
                    self.join = None;
                } else {
                    self.close();
                }
                true
            }
            KEY_BACKSPACE => match self.join.as_mut() {
                Some(j) if j.phase != JoinPhase::Connecting => j.password.pop().is_some(),
                _ => false,
            },
            KEY_ENTER | KEY_KPENTER => {
                self.submit();
                true
            }
            _ => false,
        }
    }

    // ---- drawing (design, design-review/greeter-wifi-0700/spec.md) ---------------------------------------------------------------

    /// The trigger at the top right of a `w` wide screen and, when open, the menu under it. `label_fallback`: the sysfs status.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, w: i32, headline: &mut FontCache, body: &mut FontCache, caption: &mut FontCache, label_fallback: &str, ink: Rgb) {
        let tok = |n: &str, d: Rgb| theme.token(n).unwrap_or(d);
        let label = self.label(label_fallback);
        self.parts.borrow_mut().clear();
        if label.is_empty() {
            self.trigger.set((0, 0, 0, 0));
            return;
        }
        // the trigger: a 16 px Wi-Fi glyph and the words, 32 px high, radius 6
        let shown = fit(body, &label, 160.0);
        let tw = body.measure(&shown).ceil() as i32;
        let with_glyph = !matches!(self.radio, Radio::Unknown | Radio::Wired);
        let trig_w = 8 + if with_glyph { 16 + 6 } else { 0 } + tw + 8;
        let tr: Rect = (w - INSET - trig_w, INSET - 8, trig_w as u32, TRIGGER_H);
        self.trigger.set(tr);
        if self.open {
            fill(buf, tr, 6.0, tok("selected", [44, 50, 60]));
        } else if self.hover == Some(Hit::Trigger) {
            fill(buf, tr, 6.0, tok("hover", [37, 42, 50]));
        }
        let mut x = tr.0 + 8;
        if with_glyph {
            let level = match self.radio {
                Radio::On => self.networks.iter().find(|n| n.in_use).map(|n| bars(n.signal)),
                _ => None,
            };
            wifi_glyph(buf, x, tr.1 + 8, level, self.radio == Radio::On, ink);
            x += 22;
        }
        text(buf, body, &shown, x, tr.1 + (TRIGGER_H as i32 - body.line_height().ceil() as i32) / 2, ink);
        if !self.open {
            return;
        }
        // the panel: 320 wide, right-aligned under the trigger, 8 px gap, opaque popover, 1 px border, radius 14, padding 12
        let px = tr.0 + tr.2 as i32 - PANEL_W as i32;
        let py = tr.1 + TRIGGER_H as i32 + 8;
        let iw = PANEL_W as i32 - 2 * PAD;
        let rows_shown = self.networks.len().min(MAX_ROWS) as i32;
        let state_line = self.state_line().is_some();
        let join_h = self.join.as_ref().map_or(0, |j| 20 + 32 + 8 + 32 + if matches!(j.phase, JoinPhase::Editing) { 0 } else { 24 } + 8);
        let note_lines = wrap(caption, SHARED_NOTE, iw as f32);
        let ph = PAD + 28 + if state_line { 32 } else { 0 } + if self.radio == Radio::On { rows_shown * ROW_H } else { 0 } + join_h + 8 + note_lines.len() as i32 * 16 + PAD;
        let panel: Rect = (px, py, PANEL_W, ph as u32);
        let popover = tok("popover", tok("surface", [28, 31, 37]));
        let border = tok("border", [60, 66, 76]);
        let primary = tok("text_primary", theme.fg);
        let secondary = tok("text_secondary", [180, 186, 196]);
        let muted = tok("text_muted", [146, 156, 168]);
        crate::glass::fill_rr(buf, (px as f32, py as f32 + 2.0, PANEL_W as f32, ph as f32), 14.0, [0, 0, 0], 0.22);
        crate::glass::fill_rr(buf, (px as f32, py as f32, PANEL_W as f32, ph as f32), 14.0, border, 1.0);
        crate::glass::fill_rr(buf, (px as f32 + 1.0, py as f32 + 1.0, PANEL_W as f32 - 2.0, ph as f32 - 2.0), 13.0, popover, 1.0);
        self.parts.borrow_mut().push((panel, Hit::Panel));
        // header: "Wi-Fi" and its switch (disabled without an adapter)
        let mut y = py + PAD;
        text(buf, headline, "Wi-Fi", px + PAD, y + (28 - headline.line_height().ceil() as i32) / 2, primary);
        let sw = sankasi_toolkit::controls::SWITCH_W as i32;
        let sh = sankasi_toolkit::controls::SWITCH_H as i32;
        let (sx, sy) = (px + PANEL_W as i32 - PAD - sw, y + (28 - sh) / 2);
        if matches!(self.radio, Radio::On | Radio::Off) {
            sankasi_toolkit::controls::draw_switch(buf, theme, sx, sy, if self.radio == Radio::On { 1.0 } else { 0.0 }, false);
            self.parts.borrow_mut().push(((sx, sy, sw as u32, sh as u32), Hit::Switch));
        } else {
            sankasi_toolkit::controls::draw_switch_disabled(buf, theme, sx, sy, false);
        }
        y += 28;
        // the state line: scanning, no networks (Rescan), no adapter, off
        if let Some((words, rescan)) = self.state_line() {
            y += 4;
            let mut tx = px + PAD;
            if self.scanning {
                spinner(buf, tx + 8, y + 12, secondary);
                tx += 22;
            }
            text(buf, body, words, tx, y + (24 - body.line_height().ceil() as i32) / 2, secondary);
            if rescan {
                let rw = body.measure("Rescan").ceil() as i32 + 16;
                let rr: Rect = (px + PANEL_W as i32 - PAD - rw, y, rw as u32, 24);
                if self.hover == Some(Hit::Rescan) {
                    fill(buf, rr, 6.0, tok("hover", [37, 42, 50]));
                }
                text(buf, body, "Rescan", rr.0 + 8, y + (24 - body.line_height().ceil() as i32) / 2, tok("accent", [53, 105, 189]));
                self.parts.borrow_mut().push((rr, Hit::Rescan));
            }
            y += 28;
        }
        // the networks: 40 px rows, check slot, the name, lock and signal at the right
        if self.radio == Radio::On {
            for (i, n) in self.networks.iter().enumerate().skip(self.scroll).take(MAX_ROWS) {
                let r: Rect = (px + PAD, y, iw as u32, ROW_H as u32);
                let picked = self.join.as_ref().is_some_and(|j| j.ssid == n.ssid);
                if picked {
                    fill(buf, r, 6.0, tok("selected", [44, 50, 60]));
                } else if self.hover == Some(Hit::Row(i)) {
                    fill(buf, r, 6.0, tok("hover", [37, 42, 50]));
                }
                if n.in_use {
                    check(buf, r.0 + 8, y + 12, tok("accent", [53, 105, 189]));
                }
                let right = r.0 + iw - 8;
                signal_glyph(buf, right - 16, y + 12, bars(n.signal), secondary);
                let mut name_right = right - 16 - 6;
                if n.secured {
                    lock_glyph(buf, name_right - 16, y + 12, secondary);
                    name_right -= 22;
                }
                let nx = r.0 + 8 + 16 + 6;
                let sub = if n.in_use { Some("Connected") } else { None };
                let sub_w = sub.map_or(0, |s| caption.measure(s).ceil() as i32 + 8);
                let name = fit(body, &n.ssid, (name_right - nx - sub_w) as f32);
                text(buf, body, &name, nx, y + (ROW_H - body.line_height().ceil() as i32) / 2, primary);
                if let Some(s) = sub {
                    let x2 = nx + body.measure(&name).ceil() as i32 + 8;
                    text(buf, caption, s, x2, y + (ROW_H - caption.line_height().ceil() as i32) / 2, secondary);
                }
                self.parts.borrow_mut().push((r, Hit::Row(i)));
                y += ROW_H;
            }
        }
        // the joining area: the network's name, the password field (Show/Hide), Cancel and Join, then connecting or the error
        if let Some(j) = &self.join {
            y += 4;
            text(buf, caption, &format!("Join \u{201c}{}\u{201d}", fit(caption, &j.ssid, (iw - 60) as f32)), px + PAD, y, secondary);
            y += 20;
            let field: Rect = (px + PAD, y, iw as u32, 32);
            sankasi_toolkit::controls::draw_field_body(buf, theme, field.0, field.1, field.2 as i32, field.3 as i32, true);
            self.parts.borrow_mut().push((field, Hit::Field));
            let sh_label = if j.show { "Hide" } else { "Show" };
            let shw = caption.measure(sh_label).ceil() as i32 + 12;
            let shr: Rect = (field.0 + iw - shw - 4, y + 4, shw as u32, 24);
            text(buf, caption, sh_label, shr.0 + 6, y + (32 - caption.line_height().ceil() as i32) / 2, tok("accent", [53, 105, 189]));
            self.parts.borrow_mut().push((shr, Hit::ShowHide));
            let shown_pw = if j.password.is_empty() { None } else if j.show { Some(j.password.clone()) } else { Some("\u{2022}".repeat(j.password.chars().count())) };
            match shown_pw {
                Some(p) => text(buf, body, &fit(body, &p, (iw - shw - 20) as f32), field.0 + 10, y + (32 - body.line_height().ceil() as i32) / 2, primary),
                None => text(buf, body, "Password", field.0 + 10, y + (32 - body.line_height().ceil() as i32) / 2, muted),
            }
            y += 32 + 8;
            let bw = 84;
            let join_r: Rect = (px + PANEL_W as i32 - PAD - bw, y, bw as u32, 32);
            let cancel_r: Rect = (join_r.0 - 8 - bw, y, bw as u32, 32);
            sankasi_toolkit::controls::draw_button_body(buf, theme, cancel_r.0, cancel_r.1, cancel_r.2 as i32, cancel_r.3 as i32);
            center(buf, headline, "Cancel", cancel_r, primary);
            self.parts.borrow_mut().push((cancel_r, Hit::Cancel));
            sankasi_toolkit::controls::draw_button_primary(buf, theme, join_r.0, join_r.1, join_r.2 as i32, join_r.3 as i32);
            center(buf, headline, "Join", join_r, tok("accent_fg", [255, 255, 255]));
            self.parts.borrow_mut().push((join_r, Hit::Join));
            y += 32;
            match &j.phase {
                JoinPhase::Editing => {}
                JoinPhase::Connecting => {
                    y += 4;
                    spinner(buf, px + PAD + 8, y + 10, secondary);
                    text(buf, body, &format!("Connecting to {}\u{2026}", fit(body, &j.ssid, (iw - 140) as f32)), px + PAD + 22, y + (20 - body.line_height().ceil() as i32) / 2, secondary);
                    y += 20;
                }
                JoinPhase::Failed(e) => {
                    y += 4;
                    let words = match e {
                        JoinError::WrongPassword => "Incorrect password",
                        JoinError::Failed(_) => "Couldn\u{2019}t connect",
                    };
                    text(buf, body, words, px + PAD, y + (20 - body.line_height().ceil() as i32) / 2, tok("danger", [229, 83, 75]));
                    let rw = body.measure("Retry").ceil() as i32 + 16;
                    let rr: Rect = (px + PANEL_W as i32 - PAD - rw, y - 2, rw as u32, 24);
                    text(buf, body, "Retry", rr.0 + 8, y + (20 - body.line_height().ceil() as i32) / 2, tok("accent", [53, 105, 189]));
                    self.parts.borrow_mut().push((rr, Hit::Retry));
                    y += 20;
                }
            }
            y += 8;
        }
        // the note: the network is the computer's, not one account's
        y += 8;
        for l in &note_lines {
            text(buf, caption, l, px + PAD, y, muted);
            y += 16;
        }
    }

    /// The words under the header, and whether Rescan goes with them.
    fn state_line(&self) -> Option<(&'static str, bool)> {
        match self.radio {
            Radio::NoAdapter => Some(("No Wi-Fi adapter", false)),
            Radio::Wired => Some(("Connected by Ethernet", false)),
            Radio::Off => Some(("Wi-Fi is off", false)),
            _ if self.scanning => Some(("Scanning\u{2026}", false)),
            _ if self.error.is_some() => Some(("Couldn\u{2019}t look for networks", true)),
            Radio::On if self.networks.is_empty() => Some(("No networks found", true)),
            Radio::Unknown => Some(("Scanning\u{2026}", false)),
            _ => None,
        }
    }
}

/// BL4408: a Wi-Fi profile NetworkManager already has.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedProfile {
    pub uuid: String,
    pub name: String,
    pub ssid: String,
}

/// The Wi-Fi profiles of `nmcli -t -f UUID,TYPE,NAME connection show`: (uuid, name).
pub fn parse_profiles(out: &str) -> Vec<(String, String)> {
    out.lines()
        .filter_map(|l| {
            let mut it = l.splitn(3, ':');
            let (uuid, ty, name) = (it.next()?, it.next()?, it.next().unwrap_or(""));
            (ty == "802-11-wireless").then(|| (uuid.to_string(), name.replace("\\:", ":")))
        })
        .collect()
}

/// BL4408: the profile a join of `ssid` reuses: the one for that network named after it, else any for that network.
pub fn find_profile<'a>(saved: &'a [SavedProfile], ssid: &str) -> Option<&'a SavedProfile> {
    saved.iter().find(|p| p.ssid == ssid && p.name == ssid).or_else(|| saved.iter().find(|p| p.ssid == ssid))
}

// ---- NetworkManager -------------------------------------------------------------------------------------------------------------

/// The greeter's NetworkManager: nmcli to look, D-Bus to add and activate (the password never appears on a command line).
pub struct NetworkManager;

fn nmcli(args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new("nmcli").args(args).output().map_err(|e| format!("nmcli: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

impl Backend for NetworkManager {
    fn scan(&self) -> Result<(Radio, Vec<Network>), String> {
        if let Some(radio) = radio_from_devices(&nmcli(&["-t", "-f", "TYPE,STATE", "device"])?) {
            return Ok((radio, Vec::new()));
        }
        if nmcli(&["-t", "-f", "WIFI", "radio"])?.trim() != "enabled" {
            return Ok((Radio::Off, Vec::new()));
        }
        let list = nmcli(&["-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "device", "wifi", "list", "--rescan", "yes"])?;
        Ok((Radio::On, parse_scan(&list)))
    }

    fn join(&self, ssid: &str, psk: Option<&str>) -> Result<(), JoinError> {
        use zbus::zvariant::{ObjectPath, OwnedObjectPath, Value};
        let fail = |e: zbus::Error| JoinError::Failed(e.to_string());
        // BL4408: a network this machine already knows keeps its one profile (its password is updated), it never gets a second
        let saved: Vec<SavedProfile> = nmcli(&["-t", "-f", "UUID,TYPE,NAME", "connection", "show"])
            .map(|out| parse_profiles(&out))
            .unwrap_or_default()
            .into_iter()
            .map(|(uuid, name)| {
                let ssid = nmcli(&["-g", "802-11-wireless.ssid", "connection", "show", "uuid", &uuid]).map(|s| s.trim_end_matches('\n').to_string()).unwrap_or_default();
                SavedProfile { uuid, name, ssid }
            })
            .collect();
        let existing = find_profile(&saved, ssid).cloned();
        let uuid = match &existing {
            Some(p) => p.uuid.clone(),
            None => std::fs::read_to_string("/proc/sys/kernel/random/uuid").map(|s| s.trim().to_string()).map_err(|e| JoinError::Failed(e.to_string()))?,
        };
        let mut map: HashMap<&str, HashMap<&str, Value>> = HashMap::new();
        for (section, key, val) in system_connection(ssid, psk, &uuid) {
            let val = match (&existing, section, key) {
                // the profile keeps its own name
                (Some(p), "connection", "id") => Setting::Str(p.name.clone()),
                _ => val,
            };
            let v = match val {
                Setting::Str(s) => Value::from(s),
                Setting::Bool(b) => Value::from(b),
                Setting::U32(n) => Value::from(n),
                Setting::Bytes(b) => Value::from(b),
                Setting::StrList(l) => Value::from(l),
            };
            map.entry(section).or_default().insert(key, v);
        }
        let conn = zbus::blocking::Connection::system().map_err(fail)?;
        let settings = zbus::blocking::Proxy::new(&conn, "org.freedesktop.NetworkManager", "/org/freedesktop/NetworkManager/Settings", "org.freedesktop.NetworkManager.Settings").map_err(fail)?;
        let path: OwnedObjectPath = match &existing {
            Some(p) => {
                let path: OwnedObjectPath = settings.call("GetConnectionByUuid", &(p.uuid.as_str(),)).map_err(fail)?;
                {
                    let c = zbus::blocking::Proxy::new(&conn, "org.freedesktop.NetworkManager", path.as_str().to_string(), "org.freedesktop.NetworkManager.Settings.Connection").map_err(fail)?;
                    // the whole profile as a system connection again, with the password just typed
                    let _: () = c.call("Update", &(map,)).map_err(fail)?;
                }
                path
            }
            None => settings.call("AddConnection", &(map,)).map_err(fail)?,
        };
        let created = existing.is_none();
        let nm = zbus::blocking::Proxy::new(&conn, "org.freedesktop.NetworkManager", "/org/freedesktop/NetworkManager", "org.freedesktop.NetworkManager").map_err(fail)?;
        let root = ObjectPath::try_from("/").map_err(|e| JoinError::Failed(e.to_string()))?;
        // a failed join takes back a profile it added (a profile that was there stays)
        let remove = |conn: &zbus::blocking::Connection| {
            if !created {
                return;
            }
            if let Ok(p) = zbus::blocking::Proxy::new(conn, "org.freedesktop.NetworkManager", path.as_str(), "org.freedesktop.NetworkManager.Settings.Connection") {
                let _: Result<(), _> = p.call("Delete", &());
            }
        };
        let active: OwnedObjectPath = match nm.call("ActivateConnection", &(&path, &root, &root)) {
            Ok(a) => a,
            Err(e) => {
                remove(&conn);
                return Err(fail(e));
            }
        };
        // NM_ACTIVE_CONNECTION_STATE: 1 activating, 2 activated, 3 deactivating, 4 deactivated
        // read through Properties.Get each time: a proxy's cached property never changed here (QEMU check: NM had the network up in 12 s
        // while the cached State still said activating, and the join gave up and removed it)
        let props = zbus::blocking::Proxy::new(&conn, "org.freedesktop.NetworkManager", active.as_str(), "org.freedesktop.DBus.Properties").map_err(fail)?;
        let t0 = std::time::Instant::now();
        loop {
            let state: u32 = props
                .call::<_, _, zbus::zvariant::OwnedValue>("Get", &("org.freedesktop.NetworkManager.Connection.Active", "State"))
                .ok()
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(4);
            if state == 2 {
                return Ok(());
            }
            if state >= 3 || t0.elapsed() > std::time::Duration::from_secs(60) {
                remove(&conn);
                return Err(if psk.is_some() { JoinError::WrongPassword } else { JoinError::Failed("the network did not answer".into()) });
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }

    fn set_radio(&self, on: bool) -> Result<(), String> {
        nmcli(&["radio", "wifi", if on { "on" } else { "off" }]).map(|_| ())
    }
}

// ---- small drawing helpers ------------------------------------------------------------------------------------------------------

fn fill(buf: &mut Renderer, r: Rect, rad: f32, c: Rgb) {
    crate::glass::fill_rr(buf, (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32), rad, c, 1.0);
}

fn text(buf: &mut Renderer, font: &mut FontCache, s: &str, x: i32, y: i32, c: Rgb) {
    let asc = font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, y + asc, s, c);
}

fn center(buf: &mut Renderer, font: &mut FontCache, s: &str, r: Rect, c: Rgb) {
    let w = font.measure(s).ceil() as i32;
    text(buf, font, s, r.0 + (r.2 as i32 - w) / 2, r.1 + (r.3 as i32 - font.line_height().ceil() as i32) / 2, c);
}

fn fit(font: &FontCache, s: &str, max: f32) -> String {
    if font.measure(s) <= max {
        return s.to_string();
    }
    let mut out: String = s.to_string();
    while !out.is_empty() && font.measure(&format!("{out}\u{2026}")) > max {
        out.pop();
    }
    format!("{out}\u{2026}")
}

fn wrap(font: &FontCache, s: &str, max: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let next = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if font.measure(&next) > max && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        } else {
            cur = next;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// 0..=3 bars for a 0..100 signal.
pub fn bars(signal: u8) -> u8 {
    match signal {
        0..=29 => 1,
        30..=54 => 2,
        _ => 3,
    }
}

/// The signal-strength glyph: three rising bars, the lit ones in `c`, the others faint (16 x 16 at (x, y)).
fn signal_glyph(buf: &mut Renderer, x: i32, y: i32, lit: u8, c: Rgb) {
    for i in 0..3u8 {
        let h = 5 + i as i32 * 4;
        let r = (x + 1 + i as i32 * 5, y + 15 - h, 3u32, h as u32);
        crate::glass::fill_rr(buf, (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32), 1.0, c, if i < lit { 1.0 } else { 0.3 });
    }
}

/// The trigger's Wi-Fi glyph: three arcs and a dot; `level` lights that many arcs (None: a slash, not connected).
fn wifi_glyph(buf: &mut Renderer, x: i32, y: i32, level: Option<u8>, radio_on: bool, c: Rgb) {
    let (cx, cy) = (x as f32 + 8.0, y as f32 + 13.0);
    for (i, rad) in [5.0f32, 9.0, 13.0].iter().enumerate() {
        let alpha = match level {
            Some(l) if (i as u8) < l => 1.0,
            _ => 0.35,
        };
        arc(buf, cx, cy, *rad, c, alpha);
    }
    crate::glass::fill_rr(buf, (cx - 1.5, cy - 1.5, 3.0, 3.0), 1.5, c, 1.0);
    if level.is_none() || !radio_on {
        // not connected: a diagonal stroke over the arcs
        for t in 0..14 {
            buf.fill_rect_alpha(x + 1 + t, y + 1 + t, 2, 2, c, 230);
        }
    }
}

fn arc(buf: &mut Renderer, cx: f32, cy: f32, r: f32, c: Rgb, alpha: f32) {
    // the upper quarter-circle band, 2 px thick
    let steps = (r * 3.0) as i32;
    for s in 0..=steps {
        let a = std::f32::consts::FRAC_PI_4 + (std::f32::consts::FRAC_PI_2) * s as f32 / steps as f32;
        let (px, py) = (cx + r * a.cos(), cy - r * a.sin());
        buf.fill_rect_alpha(px.round() as i32 - 1, py.round() as i32 - 1, 2, 2, c, (alpha * 255.0) as u8);
    }
}

fn lock_glyph(buf: &mut Renderer, x: i32, y: i32, c: Rgb) {
    crate::glass::stroke_rr(buf, (x as f32 + 5.0, y as f32 + 2.0, 6.0, 8.0), 3.0, 1.5, c, 1.0);
    crate::glass::fill_rr(buf, (x as f32 + 3.0, y as f32 + 7.0, 10.0, 8.0), 2.0, c, 1.0);
}

fn check(buf: &mut Renderer, x: i32, y: i32, c: Rgb) {
    for t in 0..5 {
        buf.fill_rect_alpha(x + 2 + t, y + 8 + t, 2, 2, c, 255);
    }
    for t in 0..9 {
        buf.fill_rect_alpha(x + 6 + t, y + 12 - t, 2, 2, c, 255);
    }
}

fn spinner(buf: &mut Renderer, cx: i32, cy: i32, c: Rgb) {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let start = (ms % 1000) as f32 / 1000.0 * std::f32::consts::TAU;
    for s in 0..18 {
        let a = start + s as f32 * 0.25;
        let (px, py) = (cx as f32 + 6.0 * a.cos(), cy as f32 + 6.0 * a.sin());
        buf.fill_rect_alpha(px.round() as i32 - 1, py.round() as i32 - 1, 2, 2, c, (60 + s * 10).min(255) as u8);
    }
}

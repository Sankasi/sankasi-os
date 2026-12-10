//! BL1590 (settings-host.md 9.1): the consent review panes of Privacy & Security.
//!
//! Two lists, both read from the Permission Broker and never kept here: what each app was granted (a capability list,
//! held and not only used), and the per-item approvals other surfaces minted (a picker, drop or open-with choice), each
//! reversible. The host brokers; the Permission Broker stores the decision. Settings holds neither capability: it asks
//! the broker for the lists, and asks it to revoke one entry.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use serde_json::{json, Value};
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// The broker's host door.
pub const DEFAULT_SOCKET: &str = "/run/sankasi/permissions.sock";

/// One decision in force, as the broker lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub signer: String,
    pub app_id: String,
    pub name: String,
    /// The broker's grant text (`files.read`, `files.habc.read`): what a revoke names.
    pub what: String,
    pub how_long: Value,
}

impl Entry {
    fn from_json(v: &Value) -> Option<Entry> {
        Some(Entry {
            signer: v["signer"].as_str()?.into(),
            app_id: v["app_id"].as_str()?.into(),
            name: v["name"].as_str().unwrap_or_else(|| v["app_id"].as_str().unwrap_or("")).into(),
            what: v["what"].as_str()?.into(),
            how_long: v["how_long"].clone(),
        })
    }

    /// "Read your files", "Change your contacts", or "Open one chosen item" for a per-item approval.
    pub fn capability_words(&self) -> String {
        let (object, access) = self.what.rsplit_once('.').unwrap_or((self.what.as_str(), "read"));
        let verb = if access == "write" { "Change" } else { "Read" };
        if object.starts_with("files.h") {
            return if access == "write" { "Change one chosen item".into() } else { "Open one chosen item".into() };
        }
        format!("{verb} your {}", object.replace('.', " "))
    }

    /// How long it holds, in the broker's prompt words.
    pub fn how_long_words(&self) -> &'static str {
        match self.how_long["kind"].as_str() {
            Some("once") => "just once",
            Some("session") => "until you sign out",
            Some("until") => "for a limited time",
            _ => "until you turn it off",
        }
    }
}

/// One use of a grant, from the broker's usage log: who used what, and when (unix seconds).
#[derive(Clone, Debug, PartialEq)]
pub struct Usage {
    pub app_id: String,
    pub what: String,
    pub at: i64,
}

/// BL1902: how far back "used" looks.
pub const USED_WINDOW_DAYS: i64 = 30;

/// One line of the capability list: what a component was granted and, apart from it, whether it used it in the window.
#[derive(Clone, Debug, PartialEq)]
pub struct CapabilityRow {
    pub name: String,
    pub capability: String,
    /// The grant column: how long it holds.
    pub granted: String,
    /// The usage column: the day it was last used, or `None` for an unused grant.
    pub last_used: Option<String>,
}

/// "12 Nov" for unix seconds `t` (UTC).
pub fn day_label(t: i64) -> String {
    let z = t.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    const NAMES: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{day} {}", NAMES[(month - 1) as usize])
}

/// BL1833: one installed app under one live device, and what is decided for it.
#[derive(Clone, Debug, PartialEq)]
pub struct AppRow {
    pub signer: String,
    pub app_id: String,
    pub name: String,
    /// `allowed`, `denied` or `unset` (it will ask).
    pub state: String,
    /// BL2840-BL2844: what was decided: `precise` or `approximate` (location), `window` or `entire` (screen), the folder scopes (files)
    pub detail: String,
}

impl AppRow {
    /// The toggle shows on only while the app is allowed.
    pub fn on(&self) -> bool {
        self.state == "allowed"
    }
}

/// BL1833: camera, microphone, location or screen capture, with the apps that could use it.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    /// The broker's object name (`microphone`); a decision on it is `<object>.read`.
    pub object: String,
    pub apps: Vec<AppRow>,
    /// F05: camera, microphone and screen capture are decided for the session only
    pub session_only: bool,
}

impl Device {
    pub fn title(&self) -> &'static str {
        match self.object.as_str() {
            "camera" => "Camera",
            "microphone" => "Microphone",
            "location" => "Location",
            "screen" => "Screen capture",
            "files" => "Files and folders",
            _ => "Device",
        }
    }
    pub fn what(&self) -> String {
        format!("{}.read", self.object)
    }
}

/// The note under the lists: a revocation is a refusal at the next request, not a stop of what is running.
pub const REVOCATION_NOTE: &str = "A change applies the next time the app asks; something already in use keeps running until it stops.";

/// What the panes show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Review {
    pub devices: Vec<Device>,
    pub grants: Vec<Entry>,
    pub overrides: Vec<Entry>,
    /// The broker's usage log (BL1902): each time a granted capability was used.
    pub usage: Vec<Usage>,
    /// Why the lists could not be read (the broker is not running), shown in place of them.
    pub unavailable: Option<String>,
}

impl Review {
    /// BL1902: the capability list as two columns: what each component was granted, and separately when it last used it within
    /// the last 30 days (an unused grant is visible as such).
    pub fn capability_rows(&self, now: i64) -> Vec<CapabilityRow> {
        self.grants
            .iter()
            .map(|g| {
                let last = self
                    .usage
                    .iter()
                    .filter(|u| u.app_id == g.app_id && u.what == g.what && u.at <= now && now - u.at <= USED_WINDOW_DAYS * 86_400)
                    .map(|u| u.at)
                    .max();
                CapabilityRow { name: g.name.clone(), capability: g.capability_words(), granted: g.how_long_words().to_string(), last_used: last.map(day_label) }
            })
            .collect()
    }
}

thread_local! {
    static NOW_OVERRIDE: RefCell<Option<i64>> = const { RefCell::new(None) };
}

/// Test hook: the clock the capability list reads (unix seconds), None for the real one.
pub fn set_now_for_test(now: Option<i64>) {
    NOW_OVERRIDE.with(|n| *n.borrow_mut() = now);
}

pub fn now_secs() -> i64 {
    NOW_OVERRIDE.with(|n| *n.borrow()).unwrap_or_else(|| {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
    })
}

/// The broker, as far as these panes need it.
pub trait Broker {
    fn review(&self) -> Result<Value, String>;
    fn revoke(&self, signer: &str, app_id: &str, what: &str) -> Result<(), String>;
    /// BL1833: the live devices and the apps that could use each.
    fn permissions(&self) -> Result<Value, String>;
    /// BL1833: the person turns `what` on (`grant`) or off (`deny`) for an app.
    fn set_permission(&self, signer: &str, app_id: &str, what: &str, on: bool) -> Result<(), String>;
    /// BL2840-BL2844: take back everything decided for one kind (`camera`, `microphone`, `location`, `files`, `screen`) for an app.
    fn revoke_kind(&self, signer: &str, app_id: &str, kind: &str) -> Result<(), String>;
}

/// The broker over its socket, one request per connection.
pub struct SocketBroker(pub std::path::PathBuf);

impl SocketBroker {
    fn call(&self, req: &Value) -> Result<Value, String> {
        let mut s = UnixStream::connect(&self.0).map_err(|e| format!("the Permission Broker is not reachable: {e}"))?;
        let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
        let _ = s.set_write_timeout(Some(Duration::from_secs(3)));
        writeln!(s, "{req}").map_err(|e| e.to_string())?;
        let mut line = String::new();
        BufReader::new(s).read_line(&mut line).map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        if v["ok"] == true {
            Ok(v)
        } else {
            Err(v["error"].as_str().unwrap_or("the Permission Broker refused").to_string())
        }
    }
}

impl Broker for SocketBroker {
    fn review(&self) -> Result<Value, String> {
        self.call(&json!({"method": "review"}))
    }
    fn revoke(&self, signer: &str, app_id: &str, what: &str) -> Result<(), String> {
        self.call(&json!({"method": "revoke", "signer": signer, "app_id": app_id, "what": what})).map(|_| ())
    }
    fn permissions(&self) -> Result<Value, String> {
        self.call(&json!({"method": "permissions"}))
    }
    fn revoke_kind(&self, signer: &str, app_id: &str, kind: &str) -> Result<(), String> {
        self.call(&json!({"method": "revoke_kind", "signer": signer, "app_id": app_id, "kind": kind})).map(|_| ())
    }
    fn set_permission(&self, signer: &str, app_id: &str, what: &str, on: bool) -> Result<(), String> {
        let method = if on { "grant" } else { "deny" };
        self.call(&json!({"method": method, "signer": signer, "app_id": app_id, "what": what, "how_long": {"kind": "until_revoked"}}))
            .map(|_| ())
    }
}

/// The broker this process talks to: `SANKASI_PERMISSIONS_SOCKET`, else the system one.
pub fn broker() -> SocketBroker {
    let path = crate::tenv::var("SANKASI_PERMISSIONS_SOCKET").unwrap_or_else(|_| DEFAULT_SOCKET.into());
    SocketBroker(path.into())
}

thread_local! {
    static CURRENT: RefCell<Review> = RefCell::new(Review::default());
}

/// The lists as last read, for drawing (drawing never waits on the broker).
pub fn current() -> Review {
    CURRENT.with(|c| c.borrow().clone())
}

/// Read both lists from `b`.
pub fn load(b: &dyn Broker) -> Review {
    match b.review() {
        Ok(v) => {
            let rows = |k: &str| -> Vec<Entry> {
                v[k].as_array().map(|a| a.iter().filter_map(Entry::from_json).collect()).unwrap_or_default()
            };
            let usage = v["usage"]
                .as_array()
                .map(|a| a.iter().filter_map(|u| Some(Usage { app_id: u["app_id"].as_str()?.into(), what: u["what"].as_str()?.into(), at: u["at"].as_i64()? })).collect())
                .unwrap_or_default();
            // a broker without the device lists (older) still shows the two reviews
            let devices = b.permissions().ok().map(|d| parse_devices(&d)).unwrap_or_default();
            Review { devices, grants: rows("grants"), overrides: rows("overrides"), usage, unavailable: None }
        }
        Err(e) => Review { unavailable: Some(e), ..Review::default() },
    }
}

/// Read the lists from the real broker into the pane's copy (when Privacy & Security opens, and after a reversal).
pub fn refresh() {
    let r = load(&broker());
    CURRENT.with(|c| *c.borrow_mut() = r);
}

/// Reverse the `index`th per-item approval as drawn. The broker removes it; the pane then re-reads.
pub fn reverse(index: usize) -> Result<String, String> {
    let e = current().overrides.get(index).cloned().ok_or("that approval is no longer listed")?;
    broker().revoke(&e.signer, &e.app_id, &e.what)?;
    refresh();
    Ok(format!("reversed {} for {}", e.what, e.app_id))
}

/// BL1833: the broker's `permissions` answer as rows.
pub fn parse_devices(v: &Value) -> Vec<Device> {
    v["devices"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|d| {
                    let apps = d["apps"]
                        .as_array()?
                        .iter()
                        .filter_map(|r| {
                            Some(AppRow {
                                signer: r["signer"].as_str()?.into(),
                                app_id: r["app_id"].as_str()?.into(),
                                name: r["name"].as_str().unwrap_or_else(|| r["app_id"].as_str().unwrap_or("")).into(),
                                state: r["state"].as_str().unwrap_or("unset").into(),
                                detail: r["detail"].as_str().unwrap_or("").into(),
                            })
                        })
                        .collect();
                    Some(Device { object: d["object"].as_str()?.into(), apps, session_only: d["session_only"].as_bool().unwrap_or(false) })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Flip the `app`th app's toggle under the `device`th device: on becomes a denial (it applies at the next request), anything
/// else becomes a grant. The broker stores the decision; the pane then re-reads.
pub fn toggle(device: usize, app: usize) -> Result<String, String> {
    let r = current();
    let d = r.devices.get(device).ok_or("that device is no longer listed")?;
    let a = d.apps.get(app).ok_or("that app is no longer listed")?;
    let on = !a.on();
    broker().set_permission(&a.signer, &a.app_id, &d.what(), on)?;
    refresh();
    Ok(format!("{} {} for {}", d.title(), if on { "allowed" } else { "turned off" }, a.name))
}

/// Reset all: withdraw every decision on the four devices, so each app asks again.
pub fn reset_all() -> Result<String, String> {
    let r = current();
    let b = broker();
    let mut n = 0;
    for d in &r.devices {
        for a in d.apps.iter().filter(|a| a.state != "unset") {
            b.revoke(&a.signer, &a.app_id, &d.what())?;
            n += 1;
        }
    }
    refresh();
    Ok(format!("reset {n} permission decisions"))
}

/// BL3252: revoke must complete within the instant token (80 ms, look-and-feel.md §9).
pub const REVOKE_DEADLINE_MS: u64 = 80;

/// BL2844: "Revoke now": everything decided for this kind of device for the `app`th app, taken back at once. A running capture ends
/// (the service tells the compositor); the next use asks again.
/// BL3252: the operation must complete within `REVOKE_DEADLINE_MS` (instant token).
pub fn revoke_now(device: usize, app: usize) -> Result<String, String> {
    let t0 = std::time::Instant::now();
    let r = current();
    let d = r.devices.get(device).ok_or("that device is no longer listed")?;
    let a = d.apps.get(app).ok_or("that app is no longer listed")?;
    broker().revoke_kind(&a.signer, &a.app_id, &d.object)?;
    refresh();
    let elapsed = t0.elapsed().as_millis() as u64;
    if elapsed > REVOKE_DEADLINE_MS {
        log::warn!("BL3252: revoke took {elapsed} ms, exceeds instant token {REVOKE_DEADLINE_MS} ms");
    }
    Ok(format!("{} taken back from {}", d.title(), a.name))
}

/// The choices of the location dropdown, in the order shown (docs/design/permission-prompts.md 7.3).
pub const LOCATION_CHOICES: [&str; 3] = ["Precise", "Approximate", "Denied"];

/// Which choice an app is on now (undecided shows as Precise, the first).
pub fn location_choice(detail: &str, state: &str) -> usize {
    match (state, detail) {
        ("allowed", "approximate") => 1,
        ("allowed", _) => 0,
        ("denied", _) => 2,
        _ => 0,
    }
}

/// BL2842, BL2962: set the `app`th app's location precision to choice `choice` (an index of `LOCATION_CHOICES`): takes effect at once, no
/// confirmation. The old decision is taken back, then the new one is made (a precise or approximate grant, or a denial).
pub fn location_set(device: usize, app: usize, choice: usize) -> Result<String, String> {
    let r = current();
    let d = r.devices.get(device).ok_or("that device is no longer listed")?;
    let a = d.apps.get(app).ok_or("that app is no longer listed")?;
    let b = broker();
    b.revoke_kind(&a.signer, &a.app_id, "location")?;
    match choice {
        0 => b.set_permission(&a.signer, &a.app_id, "location.precise.read", true)?,
        1 => b.set_permission(&a.signer, &a.app_id, "location.approximate.read", true)?,
        _ => b.set_permission(&a.signer, &a.app_id, "location.read", false)?,
    }
    refresh();
    Ok(format!("location for {}: {}", a.name, LOCATION_CHOICES[choice.min(2)].to_lowercase()))
}

/// Tests: the pane's copy of the lists.
#[cfg(test)]
pub fn set_review_for_test(r: Review) {
    CURRENT.with(|c| *c.borrow_mut() = r);
}

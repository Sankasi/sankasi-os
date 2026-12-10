//! BL1913: managed offline policy. Files cached under a managed offline policy carry a Managed badge with the policy name; a
//! remote wipe request removes only that managed cached content, leaves personal files untouched and reports how many were
//! removed. The policy service keeps `managed.json`; visuals are design-pending.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManagedFile {
    pub path: PathBuf,
    pub policy: String,
}

/// BL2268: a file held under an immutable retention or litigation hold policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldFile {
    pub path: PathBuf,
    /// "retention" or "litigation-hold".
    pub kind: String,
    /// The human-readable policy name shown in the locked indicator.
    pub policy: String,
    /// ISO-8601 end date (e.g. "2027-06-30") shown in the indicator text.
    pub end_date: String,
}

/// BL2075: a managed rule: a policy forbids an action, with its reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub policy: String,
    /// "copy-to-removable" or "move-to-removable".
    pub forbid: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub policy: String,
    pub reason: String,
}

/// The action in words, for the dialog.
pub fn action_words(forbid: &str) -> &'static str {
    match forbid {
        "copy-to-removable" => "copying to removable media",
        "move-to-removable" => "moving to removable media",
        _ => "this action",
    }
}

/// The policy that forbids `action` now, if any.
pub fn blocking(action: &str) -> Option<Block> {
    provider().rules().into_iter().find(|r| r.forbid == action).map(|r| Block { policy: r.policy, reason: r.reason })
}

pub trait PolicyProvider {
    /// The rules the managed policies set (none by default).
    fn rules(&self) -> Vec<Rule> {
        Vec::new()
    }
    /// The cached files held under a managed offline policy.
    fn managed(&self) -> Vec<ManagedFile>;
    /// BL2268: files held under an immutable retention or litigation hold (none by default).
    fn held(&self) -> Vec<HeldFile> {
        Vec::new()
    }
    /// Whether a remote wipe has been requested.
    fn wipe_requested(&self) -> bool;
    /// The wipe was carried out.
    fn wipe_done(&self);
}

/// BL2268: if `path` is held under a retention or litigation hold, returns the refusal reason naming the policy kind, name and end date.
pub fn retention_block(path: &Path) -> Option<String> {
    CACHE_HELD.with(|c| {
        let mut c = c.borrow_mut();
        let map = c.get_or_insert_with(|| provider().held().into_iter().map(|h| (h.path.clone(), h)).collect());
        map.get(path).map(|h| format!("This file is under {} ({} until {}). It cannot be deleted, renamed or overwritten.", h.kind, h.policy, h.end_date))
    })
}

/// BL2268: "🔒 <policy> · <end_date>" for a file held under retention or litigation hold.
pub fn retention_badge_for(path: &Path) -> Option<String> {
    CACHE_HELD.with(|c| {
        let mut c = c.borrow_mut();
        let map = c.get_or_insert_with(|| provider().held().into_iter().map(|h| (h.path.clone(), h)).collect());
        map.get(path).map(|h| format!("\u{1f512} {} \u{b7} {}", h.policy, h.end_date))
    })
}

/// BL2042: the managed.json schema version this Files understands.
pub const SUPPORTED_VERSION: u64 = 1;

#[derive(Debug, PartialEq, Eq)]
pub enum PolicyError {
    /// The file was written by a newer version: it is left as it is and its policies are ignored.
    UnsupportedVersion(u64),
}

impl std::fmt::Display for PolicyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PolicyError::UnsupportedVersion(v) => write!(f, "The managed policy file is version {v}, newer than this Files understands (version {SUPPORTED_VERSION}). Its policies are ignored and the file is untouched."),
        }
    }
}

/// Whether the managed policy file can be understood.
pub fn status() -> Result<(), PolicyError> {
    JsonPolicy(JsonPolicy::default_path()).check_version()
}

/// `$XDG_CONFIG_HOME/sankasi/files/managed.json`: `{"policies":[{"name":..,"files":[..]}],"wipe_requested":false}`.
pub struct JsonPolicy(pub PathBuf);

impl JsonPolicy {
    pub fn default_path() -> PathBuf {
        let base = crate::tenv::var("XDG_CONFIG_HOME").ok().filter(|v| Path::new(v).is_absolute()).map(PathBuf::from).or_else(|| crate::tenv::var("HOME").ok().map(|h| PathBuf::from(h).join(".config"))).unwrap_or_else(|| PathBuf::from("/tmp/.config"));
        base.join("sankasi/files/managed.json")
    }
    fn read(&self) -> serde_json::Value {
        let v: serde_json::Value = std::fs::read_to_string(&self.0).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::Value::Null);
        // BL2042: a newer schema is not guessed at
        if v["version"].as_u64().is_some_and(|n| n > SUPPORTED_VERSION) {
            return serde_json::Value::Null;
        }
        v
    }

    /// BL2042: a version newer than this Files understands is a named error (a file without a version is the old schema).
    pub fn check_version(&self) -> Result<(), PolicyError> {
        let v: serde_json::Value = std::fs::read_to_string(&self.0).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::Value::Null);
        match v["version"].as_u64() {
            Some(n) if n > SUPPORTED_VERSION => Err(PolicyError::UnsupportedVersion(n)),
            _ => Ok(()),
        }
    }
}

impl PolicyProvider for JsonPolicy {
    fn managed(&self) -> Vec<ManagedFile> {
        let v = self.read();
        v["policies"].as_array().map(|ps| {
            ps.iter().flat_map(|p| {
                let name = p["name"].as_str().unwrap_or("Managed").to_string();
                p["files"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(|f| ManagedFile { path: PathBuf::from(f), policy: name.clone() })).collect::<Vec<_>>()
            }).collect()
        }).unwrap_or_default()
    }
    fn wipe_requested(&self) -> bool {
        self.read()["wipe_requested"].as_bool().unwrap_or(false)
    }
    fn rules(&self) -> Vec<Rule> {
        let v = self.read();
        v["policies"].as_array().map(|ps| {
            ps.iter().flat_map(|p| {
                let name = p["name"].as_str().unwrap_or("Managed").to_string();
                p["rules"].as_array().into_iter().flatten().filter_map(|r| Some(Rule { policy: name.clone(), forbid: r["forbid"].as_str()?.to_string(), reason: r["reason"].as_str().unwrap_or("").to_string() })).collect::<Vec<_>>()
            }).collect()
        }).unwrap_or_default()
    }
    fn wipe_done(&self) {
        let mut v = self.read();
        if let Some(o) = v.as_object_mut() {
            o.insert("wipe_requested".into(), serde_json::Value::Bool(false));
            let _ = std::fs::write(&self.0, serde_json::to_string_pretty(&v).unwrap_or_default());
        }
    }
}

thread_local! {
    static PROVIDER: std::cell::RefCell<Option<std::rc::Rc<dyn PolicyProvider>>> = const { std::cell::RefCell::new(None) };
    static CACHE: std::cell::RefCell<Option<HashMap<PathBuf, String>>> = const { std::cell::RefCell::new(None) };
    /// BL2268: cached held-file map, cleared on refresh().
    static CACHE_HELD: std::cell::RefCell<Option<HashMap<PathBuf, HeldFile>>> = const { std::cell::RefCell::new(None) };
}

pub fn set_provider(p: Option<std::rc::Rc<dyn PolicyProvider>>) {
    PROVIDER.with(|c| *c.borrow_mut() = p);
    refresh();
}

pub fn provider() -> std::rc::Rc<dyn PolicyProvider> {
    PROVIDER.with(|c| c.borrow().clone()).unwrap_or_else(|| std::rc::Rc::new(JsonPolicy(JsonPolicy::default_path())))
}

/// Re-read the managed set at the next paint.
pub fn refresh() {
    CACHE.with(|c| *c.borrow_mut() = None);
    CACHE_HELD.with(|c| *c.borrow_mut() = None);
}

/// "Managed \u{b7} <policy>" for a file held under a managed offline policy.
pub fn badge_for(path: &Path) -> Option<String> {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        let map = c.get_or_insert_with(|| provider().managed().into_iter().map(|m| (m.path, m.policy)).collect());
        map.get(path).map(|p| format!("Managed \u{b7} {p}"))
    })
}

#[derive(Debug, PartialEq, Eq)]
pub struct WipeReport {
    pub removed: usize,
    pub failed: usize,
}

impl WipeReport {
    pub fn summary(&self) -> String {
        if self.failed == 0 { format!("Remote wipe removed {} managed files", self.removed) } else { format!("Remote wipe removed {} managed files; {} could not be removed", self.removed, self.failed) }
    }
}

/// Remove exactly the managed cached files the provider lists. Anything else is never touched.
pub fn wipe(p: &dyn PolicyProvider) -> WipeReport {
    let (mut removed, mut failed) = (0, 0);
    for m in p.managed() {
        if !m.path.exists() { continue; }
        match crate::safefs::remove_path_strict(&m.path) {
            Ok(()) => removed += 1,
            Err(_) => failed += 1,
        }
    }
    p.wipe_done();
    refresh();
    WipeReport { removed, failed }
}

/// Draw the badge at `x` in a row of height `row_h` at `y`; returns the x after it.
pub fn draw_badge(buf: &mut sankasi_toolkit::render::Renderer, theme: &sankasi_ui::theme::Theme, font: &mut sankasi_toolkit::text::FontCache, text: &str, x: i32, y: i32, row_h: i32) -> i32 {
    let w = font.measure(text).ceil() as i32 + 16;
    let h = 18;
    let by = y + (row_h - h) / 2;
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    buf.fill_rounded_rect(x, by, w as u32, h as u32, 9, sankasi_toolkit::anim::mix(theme.bg, accent, 0.20));
    let base = sankasi_toolkit::text::baseline_for_row(font, by, h as u32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + 8, base, text, accent);
    x + w + 4
}

pub fn badge_width(font: &sankasi_toolkit::text::FontCache, text: &str) -> i32 {
    font.measure(text).ceil() as i32 + 16
}

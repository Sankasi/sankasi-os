//! BL1912: the Shared links view (Enterprise): each link's scope, expiry, receiving identity and state, and Revoke, which
//! takes effect at once and is written to the audit log with the actor and the link id. The links come from the share
//! provider (the share service keeps `shares.json`); visuals are design-pending.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::dialogs::{PanelDialog, PanelLine, Tone};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    View,
    Edit,
}

impl Scope {
    fn label(self) -> &'static str {
        match self { Scope::View => "can view", Scope::Edit => "can edit" }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub id: String,
    /// What is shared (a path or a title).
    pub name: String,
    pub scope: Scope,
    /// Unix seconds; None never expires.
    pub expires: Option<u64>,
    /// The identity that receives it.
    pub receiver: String,
    pub revoked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Active,
    Expired,
    Revoked,
}

impl Link {
    pub fn state(&self, now: u64) -> State {
        if self.revoked {
            State::Revoked
        } else if self.expires.is_some_and(|e| e <= now) {
            State::Expired
        } else {
            State::Active
        }
    }
}

pub trait ShareProvider {
    fn links(&self) -> Vec<Link>;
    /// Revoke at the provider: effective immediately.
    fn revoke(&self, id: &str) -> Result<(), String>;
}

/// The share service's own file: `$XDG_CONFIG_HOME/sankasi/files/shares.json`.
pub struct JsonShares(pub PathBuf);

impl JsonShares {
    pub fn default_path() -> PathBuf {
        let base = crate::tenv::var("XDG_CONFIG_HOME").ok().filter(|v| std::path::Path::new(v).is_absolute()).map(PathBuf::from).or_else(|| crate::tenv::var("HOME").ok().map(|h| PathBuf::from(h).join(".config"))).unwrap_or_else(|| PathBuf::from("/tmp/.config"));
        base.join("sankasi/files/shares.json")
    }
    fn read(&self) -> serde_json::Value {
        std::fs::read_to_string(&self.0).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::json!({"links": []}))
    }
}

impl ShareProvider for JsonShares {
    fn links(&self) -> Vec<Link> {
        self.read()["links"].as_array().map(|a| {
            a.iter().filter_map(|l| Some(Link {
                id: l["id"].as_str()?.to_string(),
                name: l["name"].as_str().unwrap_or("").to_string(),
                scope: if l["scope"].as_str() == Some("edit") { Scope::Edit } else { Scope::View },
                // BL2003: the service marks a link expired when its time has passed; a marked link reads as expired
                expires: match (l["expires"].as_u64(), l["expired"].as_bool().unwrap_or(false)) { (Some(e), true) => Some(e.min(now())), (e, _) => e },
                receiver: l["receiver"].as_str().unwrap_or("anyone with the link").to_string(),
                revoked: l["revoked"].as_bool().unwrap_or(false),
            })).collect()
        }).unwrap_or_default()
    }

    fn revoke(&self, id: &str) -> Result<(), String> {
        let mut v = self.read();
        let mut found = false;
        if let Some(a) = v["links"].as_array_mut() {
            for l in a.iter_mut().filter(|l| l["id"].as_str() == Some(id)) {
                l["revoked"] = serde_json::Value::Bool(true);
                found = true;
            }
        }
        if !found {
            return Err(format!("No shared link {id}"));
        }
        std::fs::write(&self.0, serde_json::to_string_pretty(&v).unwrap_or_default()).map_err(|e| e.to_string())
    }
}

thread_local! {
    static PROVIDER: std::cell::RefCell<Option<std::rc::Rc<dyn ShareProvider>>> = const { std::cell::RefCell::new(None) };
}

/// Use `p` instead of the share service's file (tests, an enterprise provider).
pub fn set_provider(p: Option<std::rc::Rc<dyn ShareProvider>>) {
    PROVIDER.with(|c| *c.borrow_mut() = p);
}

pub fn provider() -> std::rc::Rc<dyn ShareProvider> {
    PROVIDER.with(|c| c.borrow().clone()).unwrap_or_else(|| std::rc::Rc::new(JsonShares(JsonShares::default_path())))
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn date(secs: u64) -> String {
    crate::view::format_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs))
}

/// The line of one link.
pub fn line_of(l: &Link, now: u64) -> String {
    let expiry = match (l.state(now), l.expires) {
        (State::Expired, Some(e)) => format!("expired {}", date(e)),
        (_, Some(e)) => format!("expires {}", date(e)),
        (_, None) => "never expires".to_string(),
    };
    let state = match l.state(now) { State::Active => "Active", State::Expired => "Expired", State::Revoked => "Revoked" };
    format!("{} \u{b7} {} \u{b7} {} \u{b7} {} \u{b7} {state}", l.name, l.scope.label(), l.receiver, expiry)
}

/// The Shared links view.
pub fn panel(p: &dyn ShareProvider, now: u64) -> PanelDialog {
    let links = p.links();
    let mut lines = Vec::new();
    if links.is_empty() {
        lines.push(PanelLine { text: "Nothing is shared by link.".into(), tone: Tone::Muted, action: None });
    }
    for l in &links {
        let st = l.state(now);
        lines.push(PanelLine {
            text: line_of(l, now),
            tone: if st == State::Active { Tone::Normal } else { Tone::Muted },
            action: (st == State::Active).then(|| ("Revoke".to_string(), crate::controls::Act::ShareRevoke(l.id.clone()))),
        });
    }
    PanelDialog { title: "Shared links".into(), lines, footer: vec![] }
}

/// Revoke `id` now and write the audit entry (actor and link id). Returns the link's state afterwards.
pub fn revoke(p: &dyn ShareProvider, id: &str, now: u64) -> Result<State, String> {
    p.revoke(id)?;
    let actor = crate::tenv::var("USER").or_else(|_| crate::tenv::var("LOGNAME")).unwrap_or_else(|_| "unknown".into());
    crate::provenance::audit_fields("share-revoke", &[("actor", &actor), ("link", id)]);
    Ok(p.links().iter().find(|l| l.id == id).map(|l| l.state(now)).unwrap_or(State::Revoked))
}

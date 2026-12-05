//! BL1909: Reopen sessions. The tabs, their folders and sorts, and the active tab's selection are kept as they change. On the
//! next launch Files offers "Reopen last session" in a strip under the toolbar; nothing is restored until the person accepts,
//! unless they chose Always reopen. Kept in `$XDG_CONFIG_HOME/sankasi/files/session.json`.

use crate::model::{FileModel, SortKey};
use std::path::{Path, PathBuf};

/// BL2510: serialised view mode name for tab persistence.
fn view_mode_name(m: &str) -> &'static str {
    match m {
        "grid" => "grid",
        "column" => "column",
        "tree" => "tree",
        "gallery" => "gallery",
        "timeline" => "timeline",
        "details" => "details",
        "developer" => "developer",
        _ => "list",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TabSession {
    pub path: PathBuf,
    pub sort: SortKey,
    pub reversed: bool,
    /// BL2510: the view mode this tab was using (serialised name).
    pub view_mode: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Session {
    pub tabs: Vec<TabSession>,
    pub active: usize,
    /// The active tab's selected entry (by name).
    pub selected: Option<String>,
}

fn file() -> PathBuf {
    let base = crate::tenv::var("XDG_CONFIG_HOME").ok().filter(|v| Path::new(v).is_absolute()).map(PathBuf::from).or_else(|| crate::tenv::var("HOME").ok().map(|h| PathBuf::from(h).join(".config"))).unwrap_or_else(|| PathBuf::from("/tmp/.config"));
    base.join("sankasi/files/session.json")
}

fn key_name(k: SortKey) -> &'static str {
    match k { SortKey::Name => "name", SortKey::Date => "date", SortKey::Size => "size", SortKey::Type => "type" }
}

fn key_from(s: &str) -> SortKey {
    match s { "date" => SortKey::Date, "size" => SortKey::Size, "type" => SortKey::Type, _ => SortKey::Name }
}

/// The saved session and whether the person chose to always reopen it.
pub fn load() -> (Option<Session>, bool) {
    let Ok(text) = std::fs::read_to_string(file()) else { return (None, false) };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return (None, false) };
    let always = v.get("always_restore").and_then(|b| b.as_bool()).unwrap_or(false);
    let tabs: Vec<TabSession> = v.get("tabs").and_then(|t| t.as_array()).map(|a| {
        a.iter().filter_map(|t| Some(TabSession { path: PathBuf::from(t.get("path")?.as_str()?), sort: key_from(t.get("sort").and_then(|s| s.as_str()).unwrap_or("name")), reversed: t.get("reversed").and_then(|b| b.as_bool()).unwrap_or(false), view_mode: t.get("view_mode").and_then(|s| s.as_str()).unwrap_or("list").to_string() })).collect()
    }).unwrap_or_default();
    if tabs.is_empty() {
        return (None, always);
    }
    let active = (v.get("active").and_then(|n| n.as_u64()).unwrap_or(0) as usize).min(tabs.len() - 1);
    (Some(Session { tabs, active, selected: v.get("selected").and_then(|s| s.as_str()).map(String::from) }), always)
}

fn write(s: &Session, always: bool) -> std::io::Result<()> {
    let path = file();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let body = serde_json::json!({
        "always_restore": always,
        "active": s.active,
        "selected": s.selected,
        "tabs": s.tabs.iter().map(|t| serde_json::json!({"path": t.path.to_string_lossy(), "sort": key_name(t.sort), "reversed": t.reversed, "view_mode": view_mode_name(&t.view_mode)})).collect::<Vec<_>>(),
    });
    std::fs::write(path, serde_json::to_string_pretty(&body).unwrap_or_default())
}

pub fn save(s: &Session) -> std::io::Result<()> {
    write(s, load().1)
}

/// The Always reopen setting.
pub fn set_always(on: bool) -> std::io::Result<()> {
    let (s, _) = load();
    write(&s.unwrap_or_default(), on)
}

/// The window's tabs now.
pub fn capture(model: &FileModel) -> Session {
    Session {
        tabs: model.tab_snapshot().into_iter().map(|(path, sort, reversed, vm)| TabSession { path, sort, reversed, view_mode: vm }).collect(),
        active: model.active_tab_index(),
        selected: model.selected_name(),
    }
}

/// Whether a saved session is worth offering: more than the one tab the window opens with, or another folder.
pub fn worth_offering(s: &Session, current: &Path) -> bool {
    s.tabs.len() > 1 || s.tabs.first().is_some_and(|t| t.path != current)
}

/// Keeps the saved session current: writes when the tabs changed, and never while an offer is waiting (the saved session is
/// the one on offer, not this window's start).
#[derive(Default)]
pub struct Tracker {
    last: Option<Session>,
}

impl Tracker {
    pub fn sync(&mut self, model: &FileModel) -> bool {
        if model.session_offer.is_some() {
            return false;
        }
        let now = capture(model);
        if self.last.as_ref() == Some(&now) {
            return false;
        }
        let ok = save(&now).is_ok();
        self.last = Some(now);
        ok
    }
}

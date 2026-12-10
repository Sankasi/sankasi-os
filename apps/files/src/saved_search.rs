//! BL1596: saved searches (files-browser-ux.txt p.06, p.03 Collections: Saved searches). A search is saved with its
//! text, type, modified window and location; it is listed in the sidebar (as `sankasi://search/<id>`) and a click
//! reruns it. Only machine-independent fields are stored: the location is "All" or a home-relative path.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::model::Entry;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const SCHEME: &str = "sankasi://search/";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Location {
    /// Everywhere the person can see (the home folder tree).
    All,
    /// A folder below home, stored without the home prefix.
    Home(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchQuery {
    pub text: String,
    /// "Type": a file kind such as "PDF" (extension or MIME subtype, case-insensitive); None = any.
    pub kind: Option<String>,
    /// "Modified": within the last N days; None = any time.
    pub modified_days: Option<u32>,
    pub location: Location,
}

impl SearchQuery {
    pub fn matches(&self, e: &Entry, now: SystemTime) -> bool {
        if e.is_dir {
            return false;
        }
        let t = self.text.to_lowercase();
        if !t.is_empty() && !e.name.to_lowercase().contains(&t) {
            return false;
        }
        if let Some(k) = &self.kind {
            let k = k.to_lowercase();
            let ext = e.path.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ext != k && e.mime.rsplit('/').next().map(|s| s.to_lowercase()) != Some(k) {
                return false;
            }
        }
        if let Some(d) = self.modified_days {
            let age = now.duration_since(e.modified).unwrap_or(Duration::ZERO);
            if age > Duration::from_secs(d as u64 * 86_400) {
                return false;
            }
        }
        true
    }

    /// The folder this search runs in on this machine.
    pub fn root(&self, home: &Path) -> PathBuf {
        match &self.location {
            Location::All => home.to_path_buf(),
            Location::Home(rel) => home.join(rel),
        }
    }

    /// Store a location as "All" or home-relative; paths outside home are not machine independent, so they become All.
    pub fn location_for(path: Option<&Path>, home: &Path) -> Location {
        match path.and_then(|p| p.strip_prefix(home).ok()) {
            Some(rel) if !rel.as_os_str().is_empty() => Location::Home(rel.to_string_lossy().into_owned()),
            _ => Location::All,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSearch {
    pub id: String,
    pub name: String,
    pub query: SearchQuery,
    /// BL1597: a live smart collection rather than a one-shot saved search.
    #[serde(default)]
    pub smart: bool,
}

impl SavedSearch {
    pub fn path(&self) -> String {
        format!("{SCHEME}{}", self.id)
    }
}

fn file() -> PathBuf {
    let cfg = crate::tenv::var("XDG_CONFIG_HOME").ok().map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| {
        PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(".config")
    });
    cfg.join("sankasi/files/saved-searches.json")
}

pub fn load() -> Vec<SavedSearch> {
    load_from(&file())
}

pub fn load_from(path: &Path) -> Vec<SavedSearch> {
    std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save_to(path: &Path, all: &[SavedSearch]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(all).map_err(std::io::Error::other)?)
}

fn slug(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    s.trim_matches('-').to_string()
}

/// Save (or replace the same-named) search in `path`; returns it.
pub fn add_to(path: &Path, name: &str, query: SearchQuery, smart: bool) -> std::io::Result<SavedSearch> {
    let mut all = load_from(path);
    let mut id = slug(name);
    if id.is_empty() {
        id = "search".into();
    }
    let item = SavedSearch { id: id.clone(), name: name.trim().to_string(), query, smart };
    match all.iter_mut().find(|s| s.id == id) {
        Some(old) => *old = item.clone(),
        None => all.push(item.clone()),
    }
    save_to(path, &all)?;
    Ok(item)
}

pub fn add(name: &str, query: SearchQuery, smart: bool) -> std::io::Result<SavedSearch> {
    add_to(&file(), name, query, smart)
}

pub fn remove_from(path: &Path, id: &str) -> std::io::Result<()> {
    let mut all = load_from(path);
    all.retain(|s| s.id != id);
    save_to(path, &all)
}

pub fn find(path_str: &str) -> Option<SavedSearch> {
    let id = path_str.strip_prefix(SCHEME)?;
    load().into_iter().find(|s| s.id == id)
}

/// Rerun a saved search: go to its location and apply its text and filters.
pub fn rerun(s: &SavedSearch, model: &mut crate::model::FileModel) {
    let home = PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/".into()));
    model.navigate_to(&s.query.root(&home).to_string_lossy());
    let q = s.query.clone();
    let now = SystemTime::now();
    let needs_filter = q.kind.is_some() || q.modified_days.is_some();
    model.set_entry_filter(needs_filter.then(|| -> Box<dyn Fn(&Entry) -> bool> { Box::new(move |e| q.matches(e, now)) }), crate::model::FilterMode::Hide);
    model.set_search(&s.query.text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn invoice() -> SearchQuery {
        SearchQuery { text: "invoice".into(), kind: Some("PDF".into()), modified_days: Some(90), location: Location::All }
    }

    #[test]
    fn invoice_from_last_90_days_round_trips_through_the_config_file() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("saved-searches.json");
        let saved = add_to(&f, "Invoices, last 90 days", invoice(), false).unwrap();
        assert_eq!(saved.path(), "sankasi://search/invoices--last-90-days");
        let back = load_from(&f);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].query, invoice(), "same SearchQuery after reload");
        assert_eq!(back[0].name, "Invoices, last 90 days");
        // same name replaces, another name appends, remove drops
        add_to(&f, "Invoices, last 90 days", SearchQuery { modified_days: Some(30), ..invoice() }, false).unwrap();
        add_to(&f, "Photos", SearchQuery { text: String::new(), kind: Some("jpeg".into()), modified_days: None, location: Location::Home("Pictures".into()) }, false).unwrap();
        assert_eq!(load_from(&f).len(), 2);
        assert_eq!(load_from(&f)[0].query.modified_days, Some(30));
        remove_from(&f, "photos").unwrap();
        assert_eq!(load_from(&f).len(), 1);
    }

    #[test]
    fn only_machine_independent_fields_are_stored() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("s.json");
        let home = Path::new("/home/alice");
        let loc = SearchQuery::location_for(Some(Path::new("/home/alice/Documents/Tax")), home);
        assert_eq!(loc, Location::Home("Documents/Tax".into()));
        assert_eq!(SearchQuery::location_for(Some(Path::new("/mnt/usb")), home), Location::All);
        add_to(&f, "t", SearchQuery { location: loc, ..invoice() }, false).unwrap();
        let raw = std::fs::read_to_string(&f).unwrap();
        assert!(!raw.contains("/home/alice"), "no absolute home path stored: {raw}");
        assert_eq!(load_from(&f)[0].query.root(Path::new("/home/bob")), Path::new("/home/bob/Documents/Tax"));
    }

    #[test]
    fn matching_applies_text_type_and_age() {
        let now = UNIX_EPOCH + Duration::from_secs(200 * 86_400);
        let e = |name: &str, mime: &str, age_days: u64| Entry {
            name: name.into(),
            path: PathBuf::from(format!("/x/{name}")),
            is_dir: false,
            size: 1,
            modified: now - Duration::from_secs(age_days * 86_400),
            mime: mime.into(),
        };
        let q = invoice();
        assert!(q.matches(&e("Invoice-May.pdf", "application/pdf", 10), now));
        assert!(!q.matches(&e("Invoice-May.pdf", "application/pdf", 120), now), "too old");
        assert!(!q.matches(&e("Invoice-May.txt", "text/plain", 10), now), "wrong type");
        assert!(!q.matches(&e("Receipt.pdf", "application/pdf", 10), now), "wrong text");
    }

    #[test]
    fn sidebar_lists_the_saved_search_and_a_click_reruns_it() {
        #[allow(deprecated)] // BL4845 warnings sweep
        crate::tenv::set_var("XDG_CONFIG_HOME", &tempfile::tempdir().unwrap().into_path());
        add("Invoices", invoice(), false).unwrap();
        let sb = crate::sidebar::Sidebar::new();
        assert!(sb.saved_search_rows().iter().any(|(label, path)| label == "Invoices" && path == "sankasi://search/invoices"));
        // the row is painted and registered as a control under Saved searches
        crate::controls::clear();
        let mut frame = sankasi_toolkit::render::Renderer::new_scaled_f(260, 900, 1.0);
        frame.clear(sankasi_ui::theme::Theme::dark().bg);
        sb.draw(&mut frame, &sankasi_ui::theme::Theme::dark(), &mut sankasi_toolkit::text::FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 260, None);
        assert!(crate::controls::all().iter().any(|h| h.act == crate::controls::Act::Place("sankasi://search/invoices".into(), "Invoices".into())), "sidebar paints a clickable Invoices row");
        // rerun: location All = home; set the home to a temp tree
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join("invoice-1.pdf"), "x").unwrap();
        std::fs::write(home.path().join("invoice-2.txt"), "x").unwrap();
        std::fs::write(home.path().join("other.pdf"), "x").unwrap();
        crate::tenv::set_var("HOME", home.path());
        let mut m = crate::model::FileModel::new();
        rerun(&find("sankasi://search/invoices").unwrap(), &mut m);
        assert_eq!(m.entries().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["invoice-1.pdf"]);
        crate::tenv::remove_var("XDG_CONFIG_HOME");
    }
}

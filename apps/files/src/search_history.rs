//! BL2632: the searches the person ran in Files (newest last, at most 50), kept so the Preferences sheet can clear them
//! ("Clear search history", Privacy). A query that extends the one just before it (typing on) replaces it instead of adding another.

use std::path::PathBuf;

const MAX: usize = 50;

fn path() -> Option<PathBuf> {
    Some(PathBuf::from(crate::tenv::var("HOME").ok()?).join(".config/sankasi/files-search-history.json"))
}

pub fn load() -> Vec<String> {
    path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok()).unwrap_or_default()
}

fn store(list: &[String]) {
    let Some(p) = path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(p, serde_json::to_string(list).unwrap_or_default());
}

/// Remember a search (empty and one-letter queries are not kept).
pub fn record(query: &str) {
    let q = query.trim();
    if q.chars().count() < 2 {
        return;
    }
    let mut list = load();
    if list.last().is_some_and(|last| q.starts_with(last.as_str())) {
        list.pop();
    }
    list.retain(|x| x != q);
    list.push(q.to_string());
    if list.len() > MAX {
        list.drain(..list.len() - MAX);
    }
    store(&list);
}

/// Forget every search.
pub fn clear() {
    if let Some(p) = path() {
        let _ = std::fs::remove_file(p);
    }
}

//! BL1668: find large files. A search preset: a size threshold, a source scope (this folder, volume, home) and a result list
//! sortable by size, age and path. It runs through the index planner when the index is ready and walks the folders otherwise;
//! excluded folders are left out either way.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_files_index::query::{Filters, FulltextMode, Order, SearchQuery};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    ThisFolder(PathBuf),
    Volume(PathBuf),
    Home(PathBuf),
}

impl Scope {
    pub fn root(&self) -> &Path {
        match self {
            Scope::ThisFolder(p) | Scope::Volume(p) | Scope::Home(p) => p,
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            Scope::ThisFolder(_) => "This folder",
            Scope::Volume(_) => "Volume",
            Scope::Home(_) => "Home",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LargeQuery {
    pub threshold: u64,
    pub scope: Scope,
    pub excluded: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LargeFile {
    pub path: PathBuf,
    pub size: u64,
    pub modified: SystemTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Size,
    /// Oldest first.
    Age,
    Path,
}

impl LargeQuery {
    /// The index planner's query for this preset: files over the threshold under the scope, largest first.
    pub fn to_search_query(&self) -> SearchQuery {
        let mut q = SearchQuery::new("");
        q.scope = vec![self.scope.root().to_path_buf()];
        q.filters = Filters { min_size: Some(self.threshold), ..Filters::default() };
        q.fulltext_mode = FulltextMode::Off;
        q.ordering = Order::Size;
        q.limit = 1000;
        q
    }

    fn is_excluded(&self, p: &Path) -> bool {
        self.excluded.iter().any(|e| p.starts_with(e))
    }

    /// Run through an index store.
    pub fn run_index(&self, store: &sankasi_files_index::store::Store) -> Vec<LargeFile> {
        let Ok(page) = sankasi_files_index::query::search(store, &self.to_search_query()) else { return Vec::new() };
        let mut v: Vec<LargeFile> = page
            .hits
            .into_iter()
            .filter(|h| !h.is_dir && !self.is_excluded(&h.path))
            .map(|h| LargeFile { path: h.path, size: h.size, modified: SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(h.mtime.max(0) as u64) })
            .collect();
        sort(&mut v, SortKey::Size);
        v
    }

    /// Run by walking the scope's folders (no index needed). Stays on the scope's filesystem for Volume.
    pub fn run_walk(&self) -> Vec<LargeFile> {
        let mut out = Vec::new();
        let root = self.scope.root();
        let dev = std::fs::metadata(root).map(|m| std::os::unix::fs::MetadataExt::dev(&m)).unwrap_or(0);
        let mut stack = vec![root.to_path_buf()];
        while let Some(d) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if self.is_excluded(&p) {
                    continue;
                }
                let Ok(m) = e.metadata() else { continue };
                if m.is_dir() {
                    if std::os::unix::fs::MetadataExt::dev(&m) == dev {
                        stack.push(p);
                    }
                } else if m.is_file() && m.len() >= self.threshold {
                    out.push(LargeFile { path: p, size: m.len(), modified: m.modified().unwrap_or(SystemTime::UNIX_EPOCH) });
                }
            }
        }
        sort(&mut out, SortKey::Size);
        out
    }
}

pub fn sort(v: &mut [LargeFile], key: SortKey) {
    match key {
        SortKey::Size => v.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path))),
        SortKey::Age => v.sort_by(|a, b| a.modified.cmp(&b.modified).then_with(|| a.path.cmp(&b.path))),
        SortKey::Path => v.sort_by(|a, b| a.path.cmp(&b.path)),
    }
}

/// "3 d", "5 mo", "2 y": how old the file is.
pub fn age_text(modified: SystemTime, now: SystemTime) -> String {
    let secs = now.duration_since(modified).map(|d| d.as_secs()).unwrap_or(0);
    match secs {
        0..=3599 => format!("{} min", secs / 60),
        3600..=86399 => format!("{} h", secs / 3600),
        86400..=5_183_999 => format!("{} d", secs / 86400),
        5_184_000..=63_071_999 => format!("{} mo", secs / 2_592_000),
        _ => format!("{} y", secs / 31_536_000),
    }
}

pub fn row_text(f: &LargeFile, now: SystemTime) -> String {
    format!("{:>9}  {:>6}  {}", crate::view::format_size(f.size), age_text(f.modified, now), f.path.display())
}

//! Query planner (docs/design/files-browser-ux.txt p.17, p.26). A `SearchQuery` is planned in stages:
//! filename matches first, then the filters, then full-text matches with bm25 scoring. Results are
//! scoped to what the user can read right now, and each hit carries its real path and a preview with
//! the matched words highlighted as `[word]`.
use crate::scan::can_read;
use crate::store::{fts_expr, Store};
use crate::Result;
use rusqlite::types::Value;
use std::collections::HashSet;
use std::path::PathBuf;

/// Upper bound on candidate rows examined per stage.
const MAX_CANDIDATES: usize = 50_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FulltextMode {
    /// Names, paths and tags only.
    Off,
    /// Also search file contents (matches rank after filename matches).
    On,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Filename hits first (best bm25 first), then content hits.
    Relevance,
    Name,
    /// Newest first.
    Modified,
    /// Largest first.
    Size,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filters {
    /// Lower-case extensions without the dot (Type: PDF is `["pdf"]`). Empty means any.
    pub exts: Vec<String>,
    pub modified_after: Option<i64>,
    pub modified_before: Option<i64>,
    pub min_size: Option<u64>,
    pub max_size: Option<u64>,
    pub owner: Option<u32>,
    /// Every listed tag must be present.
    pub tags: Vec<String>,
}

/// Opaque position in an ordered result list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor(pub usize);

#[derive(Clone, Debug)]
pub struct SearchQuery {
    /// Only entries under one of these directories (empty means everywhere indexed).
    pub scope: Vec<PathBuf>,
    pub keyword: String,
    pub filters: Filters,
    pub fulltext_mode: FulltextMode,
    pub ordering: Order,
    pub limit: usize,
    pub cursor: Option<Cursor>,
}

impl SearchQuery {
    pub fn new(keyword: &str) -> Self {
        SearchQuery {
            scope: vec![],
            keyword: keyword.to_string(),
            filters: Filters::default(),
            fulltext_mode: FulltextMode::On,
            ordering: Order::Relevance,
            limit: 50,
            cursor: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchKind {
    /// Keyword matched the name, path or tags (or there was no keyword).
    Filename,
    /// Keyword matched only the file contents.
    Content,
}

#[derive(Clone, Debug)]
pub struct Hit {
    /// Real source path of the file.
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub mtime: i64,
    pub is_dir: bool,
    pub kind: MatchKind,
    /// bm25 score (lower is better).
    pub score: f64,
    /// Preview text with matches highlighted as `[word]`.
    pub preview: String,
}

#[derive(Debug)]
pub struct Page {
    pub hits: Vec<Hit>,
    pub next: Option<Cursor>,
    /// Readable matches across all pages.
    pub total: usize,
}

fn filter_sql(q: &SearchQuery, params: &mut Vec<Value>) -> String {
    let mut sql = String::new();
    let f = &q.filters;
    if !f.exts.is_empty() {
        let marks = vec!["?"; f.exts.len()].join(",");
        sql += &format!(" AND f.ext IN ({marks})");
        params.extend(f.exts.iter().map(|e| Value::Text(e.to_lowercase())));
    }
    if let Some(t) = f.modified_after {
        sql += " AND f.mtime >= ?";
        params.push(Value::Integer(t));
    }
    if let Some(t) = f.modified_before {
        sql += " AND f.mtime <= ?";
        params.push(Value::Integer(t));
    }
    if let Some(s) = f.min_size {
        sql += " AND f.size >= ?";
        params.push(Value::Integer(s as i64));
    }
    if let Some(s) = f.max_size {
        sql += " AND f.size <= ?";
        params.push(Value::Integer(s as i64));
    }
    if let Some(u) = f.owner {
        sql += " AND f.uid = ?";
        params.push(Value::Integer(u as i64));
    }
    for t in &f.tags {
        sql += " AND (' ' || f.tags || ' ') LIKE ?";
        params.push(Value::Text(format!("% {} %", t.to_lowercase())));
    }
    if !q.scope.is_empty() {
        let one = "(f.path = ? OR (f.path >= ? || '/' AND f.path < ? || '0'))";
        sql += &format!(" AND ({})", vec![one; q.scope.len()].join(" OR "));
        for s in &q.scope {
            let p = s.to_string_lossy().into_owned();
            params.extend([Value::Text(p.clone()), Value::Text(p.clone()), Value::Text(p)]);
        }
    }
    sql
}

struct Row {
    hit: Hit,
}

fn run_stage(store: &Store, q: &SearchQuery, column_expr: Option<String>, kind: MatchKind, snippet_col: i32, seen: &HashSet<String>) -> Result<Vec<Row>> {
    let mut params: Vec<Value> = vec![];
    let (select, from, order) = match &column_expr {
        Some(expr) => {
            params.push(Value::Text(expr.clone()));
            (
                format!("f.path,f.name,f.size,f.mtime,f.is_dir,bm25(files_fts),snippet(files_fts,{snippet_col},'[',']','…',10)"),
                "files_fts JOIN files f ON f.id=files_fts.rowid WHERE files_fts MATCH ?".to_string(),
                "bm25(files_fts), f.path",
            )
        }
        None => (
            "f.path,f.name,f.size,f.mtime,f.is_dir,0.0,f.name".to_string(),
            "files f WHERE 1=1".to_string(),
            "f.path",
        ),
    };
    let sql = format!("SELECT {select} FROM {from}{} ORDER BY {order} LIMIT {MAX_CANDIDATES}", filter_sql(q, &mut params));
    let mut st = store.conn.prepare(&sql)?;
    let rows = st.query_map(rusqlite::params_from_iter(params), |r| {
        Ok(Hit {
            path: PathBuf::from(r.get::<_, String>(0)?),
            name: r.get(1)?,
            size: r.get::<_, i64>(2)? as u64,
            mtime: r.get(3)?,
            is_dir: r.get::<_, i64>(4)? != 0,
            kind,
            score: r.get(5)?,
            preview: r.get(6)?,
        })
    })?;
    let mut out = vec![];
    for h in rows {
        let h = h?;
        if seen.contains(h.path.to_string_lossy().as_ref()) {
            continue;
        }
        // Scoped to what the user can read right now (files may have changed since indexing).
        let Ok(meta) = std::fs::symlink_metadata(&h.path) else { continue };
        if !can_read(&h.path, &meta) {
            continue;
        }
        out.push(Row { hit: h });
    }
    Ok(out)
}

/// As `search`, abandoning the work when `cancel` is set (the SQLite statement is interrupted). `None` when cancelled.
pub fn search_cancellable(store: &Store, q: &SearchQuery, cancel: &std::sync::atomic::AtomicBool) -> Option<Page> {
    use std::sync::atomic::Ordering;
    let handle = store.conn.get_interrupt_handle();
    let done = std::sync::atomic::AtomicBool::new(false);
    let page = std::thread::scope(|s| {
        s.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                if cancel.load(Ordering::Relaxed) {
                    handle.interrupt();
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        });
        let r = search(store, q).ok();
        done.store(true, Ordering::Relaxed);
        r
    });
    if cancel.load(Ordering::Relaxed) { None } else { page }
}

/// Plan and run `q`: filename matches, then filters, then full-text matches with scoring.
pub fn search(store: &Store, q: &SearchQuery) -> Result<Page> {
    let keyword = fts_expr(&q.keyword, None);
    let mut rows: Vec<Row> = vec![];
    let mut seen: HashSet<String> = HashSet::new();
    match &keyword {
        None => rows = run_stage(store, q, None, MatchKind::Filename, 0, &seen)?,
        Some(_) => {
            // Stage 1: keyword against file name, path and tags.
            let name_expr = fts_expr(&q.keyword, None).map(|e| format!("{{name path tags}} : ({e})"));
            rows = run_stage(store, q, name_expr, MatchKind::Filename, 0, &seen)?;
            seen.extend(rows.iter().map(|r| r.hit.path.to_string_lossy().into_owned()));
            // Stage 3: full text, excluding what stage 1 already returned.
            if q.fulltext_mode == FulltextMode::On {
                let body_expr = fts_expr(&q.keyword, Some("body"));
                rows.extend(run_stage(store, q, body_expr, MatchKind::Content, 3, &seen)?);
            }
        }
    }
    match q.ordering {
        Order::Relevance => {} // stage order is the relevance order
        Order::Name => rows.sort_by(|a, b| a.hit.name.to_lowercase().cmp(&b.hit.name.to_lowercase()).then_with(|| a.hit.path.cmp(&b.hit.path))),
        Order::Modified => rows.sort_by(|a, b| b.hit.mtime.cmp(&a.hit.mtime).then_with(|| a.hit.path.cmp(&b.hit.path))),
        Order::Size => rows.sort_by(|a, b| b.hit.size.cmp(&a.hit.size).then_with(|| a.hit.path.cmp(&b.hit.path))),
    }
    let total = rows.len();
    let start = q.cursor.map(|c| c.0).unwrap_or(0).min(total);
    let end = (start + q.limit.max(1)).min(total);
    let hits = rows.drain(start..end).map(|r| r.hit).collect();
    Ok(Page { hits, next: (end < total).then_some(Cursor(end)), total })
}

// BL1854: a pluggable search backend so the launcher (and tests) can query the index without depending on the Files app.
use std::sync::{Arc, RwLock};
use std::sync::atomic::AtomicBool;

/// A search backend the launcher and other consumers can use without knowing about the Files app's IndexService.
pub trait SearchBackend: Send + Sync {
    fn ready(&self) -> bool;
    /// Run `q`; stop early and return `None` when `cancel` is set.
    fn search(&self, q: &SearchQuery, cancel: &AtomicBool) -> Option<Page>;
}

static BACKEND_OVERRIDE: RwLock<Option<Arc<dyn SearchBackend>>> = RwLock::new(None);
/// BL2450: the service the app installed (what "restores the installed service" restores). BL1854 moved the backend here and lost this:
/// `backend()` only ever saw the override, so the search field and the launcher found nothing from the index in the running app.
static BACKEND_INSTALLED: RwLock<Option<Arc<dyn SearchBackend>>> = RwLock::new(None);

/// Install the app's own backend (the Files index service).
pub fn set_installed_backend(b: Option<Arc<dyn SearchBackend>>) {
    if let Ok(mut g) = BACKEND_INSTALLED.write() {
        *g = b;
    }
}

/// Replace the backend (tests); `None` restores the installed service.
pub fn set_backend_override(b: Option<Arc<dyn SearchBackend>>) {
    if let Ok(mut g) = BACKEND_OVERRIDE.write() {
        *g = b;
    }
}

/// The backend the launcher should use right now, if any.
pub fn backend() -> Option<Arc<dyn SearchBackend>> {
    BACKEND_OVERRIDE.read().ok().and_then(|g| g.clone()).or_else(|| BACKEND_INSTALLED.read().ok().and_then(|g| g.clone()))
}

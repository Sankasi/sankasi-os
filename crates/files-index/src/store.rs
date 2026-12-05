//! SQLite store: a `files` table for attributes plus an FTS5 table over name, path, tags and body.
use crate::Result;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct FileRecord {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub mtime: i64,
    pub is_dir: bool,
    pub ext: String,
    pub uid: u32,
    /// Volume root this entry was scanned under.
    pub root: String,
    /// Extracted text for full-text search (empty when not indexed).
    pub body: String,
}

pub struct Store {
    pub(crate) conn: Connection,
    writes: Arc<AtomicU64>,
}

/// Turn free text into an FTS5 prefix query over alphanumeric tokens, optionally limited to one column.
pub fn fts_expr(text: &str, column: Option<&str>) -> Option<String> {
    let toks: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{}\"*", t.to_lowercase()))
        .collect();
    if toks.is_empty() {
        return None;
    }
    let joined = toks.join(" ");
    Some(match column {
        Some(c) => format!("{c} : ({joined})"),
        None => joined,
    })
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let s = Store { conn: Connection::open(path)?, writes: Arc::default() };
        s.conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")?;
        s.init()?;
        Ok(s)
    }

    /// Read-only connection to an existing store (searches; runs beside the writer thanks to WAL).
    pub fn open_readonly(path: &Path) -> Result<Self> {
        let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
        Ok(Store { conn: Connection::open_with_flags(path, flags)?, writes: Arc::default() })
    }

    pub fn open_memory() -> Result<Self> {
        let s = Store { conn: Connection::open_in_memory()?, writes: Arc::default() };
        s.init()?;
        Ok(s)
    }

    fn init(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS files(
                id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, name TEXT NOT NULL,
                size INTEGER NOT NULL, mtime INTEGER NOT NULL, is_dir INTEGER NOT NULL,
                ext TEXT NOT NULL, uid INTEGER NOT NULL, root TEXT NOT NULL,
                tags TEXT NOT NULL DEFAULT '', body TEXT NOT NULL DEFAULT '', gen INTEGER NOT NULL DEFAULT 0,
                extract TEXT NOT NULL DEFAULT '');
             CREATE INDEX IF NOT EXISTS files_root ON files(root, gen);
             CREATE VIRTUAL TABLE IF NOT EXISTS files_fts USING fts5(name, path, tags, body, tokenize='unicode61');",
        )?;
        // Stores created before the extractor pool have no `extract` column.
        let has: i64 = self.conn.query_row("SELECT COUNT(*) FROM pragma_table_info('files') WHERE name='extract'", [], |r| r.get(0))?;
        if has == 0 {
            self.conn.execute_batch("ALTER TABLE files ADD COLUMN extract TEXT NOT NULL DEFAULT ''")?;
        }
        Ok(())
    }

    /// Number of write operations (upsert, remove, purge, tag change) since this store was opened.
    /// Shared so a supervisor can watch it from another thread.
    pub fn write_counter(&self) -> Arc<AtomicU64> {
        self.writes.clone()
    }

    /// Count writes in `counter` (shared with a supervisor) from now on.
    pub fn share_write_counter(&mut self, counter: Arc<AtomicU64>) {
        self.writes = counter;
    }

    /// Entries stored under volume root `root`.
    pub fn count_root(&self, root: &str) -> Result<usize> {
        Ok(self.conn.query_row("SELECT COUNT(*) FROM files WHERE root=?1", [root], |r| r.get::<_, i64>(0))? as usize)
    }

    pub fn begin(&self) -> Result<()> {
        self.conn.execute_batch("BEGIN")?;
        Ok(())
    }
    pub fn commit(&self) -> Result<()> {
        self.conn.execute_batch("COMMIT")?;
        Ok(())
    }

    pub fn next_gen(&self) -> Result<i64> {
        Ok(self.conn.query_row("SELECT COALESCE(MAX(gen),0)+1 FROM files", [], |r| r.get(0))?)
    }

    /// Insert or update one entry; tags are kept across updates.
    /// BL3216: enforces MAX_INDEX_ENTRIES cap — new inserts beyond the limit are silently skipped.
    pub fn upsert(&self, rec: &FileRecord, gen: i64) -> Result<()> {
        self.writes.fetch_add(1, Ordering::Relaxed);
        // BL3216: enforce max entries cap for new inserts (updates to existing paths are always allowed).
        let path_str = rec.path.to_string_lossy();
        let exists: bool = self.conn.query_row(
            "SELECT COUNT(*) FROM files WHERE path=?1",
            [&path_str],
            |r| r.get::<_, i64>(0),
        )? > 0;
        if !exists {
            let current_count: i64 = self.conn.query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))?;
            if current_count as usize >= crate::MAX_INDEX_ENTRIES {
                return Ok(()); // silently skip: index is at capacity
            }
        }
        let path = rec.path.to_string_lossy();
        let id: i64 = self.conn.query_row(
            "INSERT INTO files(path,name,size,mtime,is_dir,ext,uid,root,body,gen) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(path) DO UPDATE SET name=?2,size=?3,mtime=?4,is_dir=?5,ext=?6,uid=?7,root=?8,gen=?10,
               body=CASE WHEN extract<>'' AND mtime=?4 AND size=?3 THEN body ELSE ?9 END,
               extract=CASE WHEN mtime=?4 AND size=?3 THEN extract ELSE '' END
             RETURNING id",
            params![path, rec.name, rec.size as i64, rec.mtime, rec.is_dir, rec.ext, rec.uid, rec.root, rec.body, gen],
            |r| r.get(0),
        )?;
        self.refresh_fts(id)
    }

    fn refresh_fts(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM files_fts WHERE rowid=?1", [id])?;
        self.conn.execute(
            "INSERT INTO files_fts(rowid,name,path,tags,body) SELECT id,name,path,tags,body FROM files WHERE id=?1",
            [id],
        )?;
        Ok(())
    }

    /// Files the extractor pool has not looked at yet.
    pub fn extraction_candidates(&self, limit: usize) -> Result<Vec<PathBuf>> {
        let exts = crate::extract::EXTENSIONS.iter().map(|e| format!("'{e}'")).collect::<Vec<_>>().join(",");
        let mut st = self.conn.prepare(&format!("SELECT path FROM files WHERE extract='' AND is_dir=0 AND ext IN ({exts}) ORDER BY id LIMIT ?1"))?;
        let rows = st.query_map([limit as i64], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<std::result::Result<Vec<String>, _>>()?.into_iter().map(PathBuf::from).collect())
    }

    /// Record the outcome of extraction: state ("ok" or "not extracted: why") and the text for full-text search.
    pub fn set_extraction(&self, path: &Path, state: &str, text: &str) -> Result<()> {
        self.writes.fetch_add(1, Ordering::Relaxed);
        let p = path.to_string_lossy();
        self.conn.execute("UPDATE files SET extract=?2, body=CASE WHEN ?3='' AND ?2<>'ok' THEN body ELSE ?3 END WHERE path=?1", params![p, state, text])?;
        if let Ok(id) = self.conn.query_row("SELECT id FROM files WHERE path=?1", [&*p], |r| r.get::<_, i64>(0)) {
            self.refresh_fts(id)?;
        }
        Ok(())
    }

    pub fn extraction_state(&self, path: &Path) -> Result<Option<String>> {
        match self.conn.query_row("SELECT extract FROM files WHERE path=?1", [path.to_string_lossy()], |r| r.get::<_, String>(0)) {
            Ok(s) => Ok(Some(s)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn set_tags(&self, path: &Path, tags: &str) -> Result<()> {
        self.writes.fetch_add(1, Ordering::Relaxed);
        let p = path.to_string_lossy();
        self.conn.execute("UPDATE files SET tags=?2 WHERE path=?1", params![p, tags])?;
        if let Ok(id) = self.conn.query_row("SELECT id FROM files WHERE path=?1", [&*p], |r| r.get::<_, i64>(0)) {
            self.refresh_fts(id)?;
        }
        Ok(())
    }

    /// Remove a path and everything below it. Returns rows removed.
    pub fn remove_path(&self, path: &Path) -> Result<usize> {
        self.writes.fetch_add(1, Ordering::Relaxed);
        let p = path.to_string_lossy();
        // "/" + 1 is "0": the range covers exactly the descendants of p.
        let cond = "path = ?1 OR (path >= ?1 || '/' AND path < ?1 || '0')";
        self.conn.execute(&format!("DELETE FROM files_fts WHERE rowid IN (SELECT id FROM files WHERE {cond})"), [&*p])?;
        Ok(self.conn.execute(&format!("DELETE FROM files WHERE {cond}"), [&*p])?)
    }

    /// Delete entries of `root` not touched by generation `gen` (they vanished from disk).
    pub fn purge_stale(&self, root: &str, gen: i64) -> Result<usize> {
        self.writes.fetch_add(1, Ordering::Relaxed);
        self.conn.execute(
            "DELETE FROM files_fts WHERE rowid IN (SELECT id FROM files WHERE root=?1 AND gen<>?2)",
            params![root, gen],
        )?;
        Ok(self.conn.execute("DELETE FROM files WHERE root=?1 AND gen<>?2", params![root, gen])?)
    }

    pub fn count(&self) -> Result<usize> {
        Ok(self.conn.query_row("SELECT COUNT(*) FROM files", [], |r| r.get::<_, i64>(0))? as usize)
    }

    pub fn contains(&self, path: &Path) -> Result<bool> {
        Ok(self.conn.query_row("SELECT COUNT(*) FROM files WHERE path=?1", [path.to_string_lossy()], |r| r.get::<_, i64>(0))? > 0)
    }

    pub fn all_paths(&self) -> Result<Vec<String>> {
        let mut st = self.conn.prepare("SELECT path FROM files ORDER BY path")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Optimize the FTS5 index after bulk insert. Without this, the first query
    /// on a freshly-built index is orders of magnitude slower because FTS5 must
    /// merge pending segments inline.
    pub fn optimize_fts(&self) -> Result<()> {
        self.conn
            .execute_batch("INSERT INTO files_fts(files_fts) VALUES('optimize');")?;
        Ok(())
    }

    /// Paths whose file name matches `word` (prefix, case-insensitive).
    pub fn search_names(&self, word: &str) -> Result<Vec<String>> {
        let Some(expr) = fts_expr(word, Some("name")) else { return Ok(vec![]) };
        let mut st = self
            .conn
            .prepare("SELECT f.path FROM files_fts JOIN files f ON f.id=files_fts.rowid WHERE files_fts MATCH ?1 ORDER BY f.path")?;
        let rows = st.query_map([expr], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// BL3216: enforce the maximum entry count by evicting the oldest entries
    /// (lowest mtime) when the cap is exceeded. Returns how many were evicted.
    pub fn enforce_cap(&self) -> Result<usize> {
        let current = self.count()?;
        if current <= MAX_ENTRIES {
            return Ok(0);
        }
        let excess = current - MAX_ENTRIES;
        // Evict the oldest entries by mtime (least recently modified).
        let evicted = self.conn.execute(
            "DELETE FROM files WHERE id IN (SELECT id FROM files ORDER BY mtime ASC LIMIT ?1)",
            params![excess as i64],
        )?;
        // Also remove from FTS index.
        self.conn.execute_batch(
            "DELETE FROM files_fts WHERE rowid NOT IN (SELECT id FROM files);",
        )?;
        self.writes.fetch_add(evicted as u64, Ordering::Relaxed);
        Ok(evicted)
    }
}

/// BL3216: maximum number of entries in the search index.
pub const MAX_ENTRIES: usize = 500_000;

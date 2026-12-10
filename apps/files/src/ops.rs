//! FX9 / FX10: reliable file operations. Before anything is touched the operation is planned and validated (can the
//! destination be written, is there room for what will be copied, can the sources be read); what goes wrong is named in
//! plain words by kind (permission, no space, gone, read-only, not responding); and what happened is reported afterwards
//! (copied, skipped, failed). Nothing here deletes or overwrites.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Permission,
    NoSpace,
    /// The file or folder is not there (moved, deleted, or its drive was removed).
    Gone,
    ReadOnly,
    /// A network or removable location that stopped answering.
    NotResponding,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpError {
    pub kind: Kind,
    /// What the operation was working on (shown by name).
    pub path: PathBuf,
    /// Extra words for `Kind::Other` and `Kind::NoSpace` (needs / has).
    pub detail: String,
    /// BL1614: the Linux error number behind this, when there was one.
    pub errno: Option<i32>,
}

/// BL1621: "File name too long (os error 36)" becomes "File name too long": the number is for the diagnostics only.
fn strip_os_error(detail: &str) -> String {
    match detail.rfind(" (os error ") {
        Some(i) if detail.ends_with(')') => detail[..i].to_string(),
        _ => detail.to_string(),
    }
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| p.to_string_lossy().to_string())
}

impl OpError {
    pub fn new(kind: Kind, path: &Path, detail: impl Into<String>) -> Self {
        Self { kind, path: path.to_path_buf(), detail: detail.into(), errno: None }
    }

    /// BL1915: the Linux error behind a failure found by a check (validation) rather than by a system call.
    pub fn with_errno(mut self, errno: i32) -> Self {
        self.errno = Some(errno);
        self
    }

    /// Classify an I/O error that happened on `path`.
    pub fn from_io(e: &std::io::Error, path: &Path) -> Self {
        let kind = match e.kind() {
            ErrorKind::PermissionDenied => Kind::Permission,
            ErrorKind::NotFound => Kind::Gone,
            ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::NotConnected | ErrorKind::TimedOut | ErrorKind::HostUnreachable | ErrorKind::NetworkUnreachable | ErrorKind::NetworkDown => Kind::NotResponding,
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Kind::NoSpace,
            ErrorKind::ReadOnlyFilesystem => Kind::ReadOnly,
            _ => match e.raw_os_error() {
                Some(libc::ENOSPC) | Some(libc::EDQUOT) => Kind::NoSpace,
                Some(libc::EROFS) => Kind::ReadOnly,
                Some(libc::EACCES) | Some(libc::EPERM) => Kind::Permission,
                Some(libc::ENOENT) => Kind::Gone,
                Some(libc::EIO) | Some(libc::ESTALE) | Some(libc::EHOSTDOWN) => Kind::NotResponding,
                _ => Kind::Other,
            },
        };
        Self { kind, path: path.to_path_buf(), detail: e.to_string(), errno: e.raw_os_error() }
    }

    /// The sentence shown to the person.
    pub fn message(&self) -> String {
        let n = name_of(&self.path);
        match self.kind {
            Kind::Permission => format!("You don't have permission to change \u{201c}{n}\u{201d}."),
            Kind::NoSpace => format!("Not enough space on \u{201c}{n}\u{201d}: {}", self.detail),
            Kind::Gone => format!("\u{201c}{n}\u{201d} is no longer there (moved, deleted, or its drive was removed)."),
            Kind::ReadOnly => format!("\u{201c}{n}\u{201d} is read-only, so nothing can be written there."),
            Kind::NotResponding => format!("\u{201c}{n}\u{201d} is not responding. Check the connection or the drive and try again."),
            Kind::Other if self.errno == Some(libc::ELOOP) => format!("\u{201c}{n}\u{201d} was replaced by a link while Files was working, so the operation stopped. Nothing outside the chosen folder was touched."),
            Kind::Other if self.errno == Some(libc::ENAMETOOLONG) => format!("\u{201c}{n}\u{201d} could not get that name: it is too long. Choose a shorter name (most disks allow 255 bytes)."),
            Kind::Other => format!("Couldn't finish with \u{201c}{n}\u{201d}: {}", strip_os_error(&self.detail)),
        }
    }
}

thread_local! {
    /// BL1979: a test (or a quota service) stands in for the free space of a destination.
    static FREE_OVERRIDE: std::cell::RefCell<Option<Box<dyn Fn(&Path) -> Option<u64>>>> = const { std::cell::RefCell::new(None) };
}

pub fn set_free_space_override(f: Option<Box<dyn Fn(&Path) -> Option<u64>>>) {
    FREE_OVERRIDE.with(|o| *o.borrow_mut() = f);
}

/// Free bytes on the filesystem holding `path` (None when it cannot be read).
pub fn free_space(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    if let Some(v) = FREE_OVERRIDE.with(|o| o.borrow().as_ref().and_then(|f| f(path))) {
        return Some(v);
    }
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    Some(st.f_bavail as u64 * st.f_frsize as u64)
}

fn dev_of(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|m| m.dev())
}

/// Whether the filesystem holding `path` is mounted read-only.
fn fs_read_only(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return false };
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    unsafe { libc::statvfs(c.as_ptr(), &mut st) == 0 && (st.f_flag & libc::ST_RDONLY) != 0 }
}

fn writable(dir: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(dir.as_os_str().as_bytes()).map(|c| unsafe { libc::access(c.as_ptr(), libc::W_OK) } == 0).unwrap_or(false)
}

fn readable(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    // BL1621: a link (even a broken one) is copied or moved as a link: only the link itself has to be there
    if std::fs::symlink_metadata(p).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
        return true;
    }
    std::ffi::CString::new(p.as_os_str().as_bytes()).map(|c| unsafe { libc::access(c.as_ptr(), libc::R_OK) } == 0).unwrap_or(false)
}

/// Validate copying (`copy` true) or moving `sources` into `dest_dir` carrying `bytes` in total, before anything is done:
/// the folder must exist and be writable, every source must still be there and readable, and a copy (or a move to another
/// drive) must fit in the free space. The first problem found is returned.
pub fn validate(sources: &[PathBuf], dest_dir: &Path, bytes: u64, copy: bool) -> Result<(), OpError> {
    if !dest_dir.is_dir() {
        return Err(OpError::new(Kind::Gone, dest_dir, "").with_errno(libc::ENOENT));
    }
    if !writable(dest_dir) {
        // a read-only mount (not just a folder without write bits) is its own kind
        let ro = fs_read_only(dest_dir);
        return Err(OpError::new(if ro { Kind::ReadOnly } else { Kind::Permission }, dest_dir, "").with_errno(if ro { libc::EROFS } else { libc::EACCES }));
    }
    for s in sources {
        if std::fs::symlink_metadata(s).is_err() {
            return Err(OpError::new(Kind::Gone, s, "").with_errno(libc::ENOENT));
        }
        if !readable(s) {
            return Err(OpError::new(Kind::Permission, s, "").with_errno(libc::EACCES));
        }
    }
    let crosses = sources.first().map(|s| dev_of(s) != dev_of(dest_dir)).unwrap_or(false);
    if copy || crosses {
        if let Some(free) = free_space(dest_dir) {
            if bytes > free {
                return Err(OpError::new(
                    Kind::NoSpace,
                    dest_dir,
                    format!("this needs {} and only {} is free.", crate::view::format_size(bytes), crate::view::format_size(free)),
                ));
            }
        }
    }
    Ok(())
}

/// What an operation did: counts and what failed, for the summary line.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub verb: &'static str,
    pub done: usize,
    pub skipped: usize,
    pub failed: Vec<OpError>,
    pub bytes: u64,
    /// BL1614: items never attempted because the operation stopped at a failure.
    pub not_started: usize,
    /// BL1915: which operation this report belongs to (shown in copied diagnostics).
    pub op_id: u64,
}

impl Report {
    pub fn new(verb: &'static str) -> Self {
        Self { verb, op_id: NEXT_OP_ID.fetch_add(1, Ordering::SeqCst), ..Default::default() }
    }

    /// BL1915: the text behind an error dialog's Copy diagnostics: every failure with the operation id, the provider, the
    /// Linux error and the item, secrets removed.
    pub fn diagnostics(&self) -> String {
        let mut out = String::new();
        for e in self.failed.iter().take(5) {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&e.diagnostics_with(self.op_id));
        }
        if self.failed.len() > 5 {
            out.push_str(&format!("\n(and {} more failures)\n", self.failed.len() - 5));
        }
        out
    }

    /// "Copied 3 items (1.2 MB). 1 skipped. 1 failed: ..."
    pub fn summary(&self) -> String {
        let items = |n: usize| if n == 1 { "1 item".to_string() } else { format!("{n} items") };
        let mut s = format!("{} {}", self.verb, items(self.done));
        if self.bytes > 0 {
            s.push_str(&format!(" ({})", crate::view::format_size(self.bytes)));
        }
        s.push('.');
        if self.skipped > 0 {
            s.push_str(&format!(" {} skipped.", self.skipped));
        }
        if let Some(first) = self.failed.first() {
            s.push_str(&format!(" {} failed: {}", self.failed.len(), first.message()));
        }
        if self.not_started > 0 {
            s.push_str(&format!(" {} not started.", self.not_started));
        }
        s
    }

    pub fn is_clean(&self) -> bool {
        self.failed.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Error, ErrorKind};

    #[test]
    fn io_errors_are_classified_by_kind_with_plain_messages() {
        let p = Path::new("/x/report.pdf");
        let k = |e: Error| OpError::from_io(&e, p).kind;
        assert_eq!(k(Error::from(ErrorKind::PermissionDenied)), Kind::Permission);
        assert_eq!(k(Error::from(ErrorKind::NotFound)), Kind::Gone);
        assert_eq!(k(Error::from_raw_os_error(libc::ENOSPC)), Kind::NoSpace);
        assert_eq!(k(Error::from_raw_os_error(libc::EROFS)), Kind::ReadOnly);
        assert_eq!(k(Error::from(ErrorKind::TimedOut)), Kind::NotResponding);
        assert_eq!(k(Error::from_raw_os_error(libc::EIO)), Kind::NotResponding);
        assert_eq!(k(Error::other("weird")), Kind::Other);
        assert_eq!(OpError::new(Kind::Permission, p, "").message(), "You don't have permission to change \u{201c}report.pdf\u{201d}.");
        assert!(OpError::new(Kind::Gone, p, "").message().contains("no longer there"));
        assert!(OpError::new(Kind::NotResponding, p, "").message().contains("not responding"));
    }

    #[test]
    fn validation_catches_a_missing_destination_and_a_missing_source() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.txt");
        std::fs::write(&f, "x").unwrap();
        assert!(validate(&[f.clone()], d.path(), 1, true).is_ok());
        assert_eq!(validate(&[f.clone()], &d.path().join("nope"), 1, true).unwrap_err().kind, Kind::Gone);
        assert_eq!(validate(&[d.path().join("missing")], d.path(), 1, true).unwrap_err().kind, Kind::Gone);
    }

    #[test]
    fn validation_refuses_a_copy_that_cannot_fit() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.txt");
        std::fs::write(&f, "x").unwrap();
        let err = validate(&[f.clone()], d.path(), u64::MAX / 2, true).unwrap_err();
        assert_eq!(err.kind, Kind::NoSpace);
        assert!(err.message().contains("only"), "{}", err.message());
        // a same-drive move needs no room
        assert!(validate(&[f], d.path(), u64::MAX / 2, false).is_ok());
    }

    #[test]
    fn a_read_only_folder_is_a_permission_problem_before_anything_is_copied() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.txt");
        std::fs::write(&f, "x").unwrap();
        let ro = d.path().join("ro");
        std::fs::create_dir(&ro).unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
        let r = validate(&[f], &ro, 1, true);
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
        if unsafe { libc::geteuid() } != 0 {
            assert_eq!(r.unwrap_err().kind, Kind::Permission);
        }
    }

    #[test]
    fn the_report_summarises_done_skipped_and_failed() {
        let mut r = Report::new("Copied");
        r.done = 3;
        r.bytes = 1536;
        assert_eq!(r.summary(), "Copied 3 items (2 KB).");
        r.done = 1;
        r.bytes = 0;
        r.skipped = 2;
        r.failed.push(OpError::new(Kind::Permission, Path::new("/x/a.txt"), ""));
        assert_eq!(r.summary(), "Copied 1 item. 2 skipped. 1 failed: You don't have permission to change \u{201c}a.txt\u{201d}.");
        assert!(!r.is_clean());
    }
}

// ---------------------------------------------------------------------------
// BL1610: operation state machine (PLAN, VALIDATE, EXECUTE, VERIFY, COMMIT, RECOVER)
// ---------------------------------------------------------------------------

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpKind {
    Copy,
    Move,
    Rename,
    Import,
    Restore,
    Delete,
}

impl OpKind {
    pub fn verb(self) -> &'static str {
        match self {
            OpKind::Copy => "Copied",
            OpKind::Move => "Moved",
            OpKind::Rename => "Renamed",
            OpKind::Import => "Imported",
            OpKind::Restore => "Restored",
            OpKind::Delete => "Deleted",
        }
    }
    /// Copy and import leave the sources alone; the rest take them away.
    fn leaves_source(self) -> bool {
        matches!(self, OpKind::Copy | OpKind::Import)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpState {
    Plan,
    Validate,
    Execute,
    Verify,
    Commit,
    Recover,
}

impl OpState {
    /// The only legal moves: forward one step, or into RECOVER from anywhere before the index is final.
    pub fn can_go(self, to: OpState) -> bool {
        use OpState::*;
        matches!(
            (self, to),
            (Plan, Validate)
                | (Validate, Execute)
                | (Execute, Verify)
                | (Verify, Commit)
                | (Plan, Recover)
                | (Validate, Recover)
                | (Execute, Recover)
                | (Verify, Recover)
                | (Commit, Recover)
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IllegalTransition {
    pub from: OpState,
    pub to: OpState,
}

/// What to do when the destination name is already taken. `Ask` never overwrites: the item is reported as needing a decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictPolicy {
    Ask,
    KeepBoth,
    Skip,
    Replace,
}

/// Pause / cancel switches shared with the thread that owns the buttons.
#[derive(Clone, Default)]
pub struct OpControl {
    paused: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
}

impl OpControl {
    pub fn pause(&self) {
        self.paused.store(true, Ordering::SeqCst);
    }
    pub fn resume(&self) {
        self.paused.store(false, Ordering::SeqCst);
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunStatus {
    Paused,
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How {
    Copied,
    Renamed,
    /// Copied across drives; the source goes only at COMMIT.
    CopiedRemoveSource,
    /// Folder contents added into an existing folder; `created` lists exactly what was added.
    Merged,
}

#[derive(Clone, Debug)]
struct Planned {
    source: PathBuf,
    dest: PathBuf,
    items: usize,
    bytes: u64,
    replace: bool,
}

#[derive(Clone, Debug)]
struct Placed {
    index: usize,
    how: How,
    backup: Option<PathBuf>,
    created: Vec<PathBuf>,
}

static NEXT_OP_ID: AtomicU64 = AtomicU64::new(1);

/// BL1930: an audit id for a plan whose operations will all carry it.
pub fn fresh_audit_id() -> u64 {
    NEXT_OP_ID.fetch_add(1, Ordering::SeqCst).wrapping_mul(0x9E37_79B9) ^ 0xA0D1_7000
}

/// A tracked file operation. Completion is reported only after the filesystem result was verified, and the index
/// callback runs only at COMMIT.
pub struct FileOperation {
    pub id: u64,
    pub kind: OpKind,
    pub sources: Vec<PathBuf>,
    /// The destination folder (the new full path for a rename; the holding folder for a delete).
    pub target: PathBuf,
    pub conflict_policy: ConflictPolicy,
    pub state: OpState,
    pub bytes: u64,
    pub audit_id: u64,
    pub control: OpControl,
    /// Every state entered, in order.
    pub history: Vec<OpState>,
    pub report: Report,
    pub failure: Option<OpError>,
    /// Called on entering each state, before that state's work.
    pub on_enter: Option<Box<dyn FnMut(OpState)>>,
    /// Called after each item finished in EXECUTE (index of the item).
    pub on_item: Option<Box<dyn FnMut(usize)>>,
    /// BL1613: answers remembered for this operation only.
    pub batch: ConflictBatch,
    /// BL1612: after the copy, read both sides back and compare bytes (the review dialog turns this on by default).
    pub verify_content: bool,
    /// BL1614: stop at the first failed item, keep what finished and report the rest as not started.
    pub stop_on_error: bool,
    /// BL1764: what the target place can do; a move without an atomic move runs as copy, verify, delete.
    pub caps: crate::capabilities::CapabilitySet,
    planned: Vec<Planned>,
    placed: Vec<Placed>,
    /// What COMMIT put in place (source, destination): the undo plan reads it after the operation is over.
    done_pairs: Vec<(PathBuf, PathBuf)>,
    cursor: usize,
    finished: bool,
    verified: bool,
}

impl FileOperation {
    pub fn new(kind: OpKind, sources: Vec<PathBuf>, target: PathBuf, conflict_policy: ConflictPolicy) -> Self {
        let caps = crate::capabilities::capabilities_for(&if kind == OpKind::Rename { target.parent().map(Path::to_path_buf).unwrap_or_default() } else { target.clone() });
        let id = NEXT_OP_ID.fetch_add(1, Ordering::SeqCst);
        Self {
            id,
            kind,
            sources,
            target,
            conflict_policy,
            state: OpState::Plan,
            bytes: 0,
            audit_id: id.wrapping_mul(0x9E37_79B9) ^ 0xA0D1_7000,
            control: OpControl::default(),
            history: vec![OpState::Plan],
            report: { let mut r = Report::new(kind.verb()); r.op_id = id; r },
            failure: None,
            on_enter: None,
            on_item: None,
            batch: ConflictBatch::new(),
            verify_content: false,
            stop_on_error: false,
            caps,
            planned: Vec::new(),
            placed: Vec::new(),
            done_pairs: Vec::new(),
            cursor: 0,
            finished: false,
            verified: false,
        }
    }

    /// BL1764: the steps this operation will take, shown before it starts.
    pub fn plan_steps(&self) -> Vec<String> {
        let name = self.target.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| self.target.to_string_lossy().to_string());
        match self.kind {
            OpKind::Move => crate::capabilities::move_plan(self.sources.len(), &name, &self.caps),
            OpKind::Copy | OpKind::Import => {
                let n = self.sources.len();
                let mut v = vec![format!("Copy {} to {name}", if n == 1 { "1 item".to_string() } else { format!("{n} items") })];
                if self.verify_content {
                    v.push("Verify the copies".to_string());
                }
                v
            }
            _ => vec![format!("{} {} item(s)", self.kind.verb().trim_end_matches("ed"), self.sources.len())],
        }
    }

    /// (source, destination) of every item this operation put in place, in the order it did.
    pub fn placed_pairs(&self) -> Vec<(PathBuf, PathBuf)> {
        if self.finished && self.state == OpState::Commit {
            return self.done_pairs.clone();
        }
        self.placed.iter().map(|pl| (self.planned[pl.index].source.clone(), self.planned[pl.index].dest.clone())).collect()
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    pub fn transition(&mut self, to: OpState) -> Result<(), IllegalTransition> {
        if !self.state.can_go(to) {
            return Err(IllegalTransition { from: self.state, to });
        }
        self.state = to;
        self.history.push(to);
        if let Some(mut hook) = self.on_enter.take() {
            hook(to);
            self.on_enter = Some(hook);
        }
        Ok(())
    }

    /// The success toast: only after the destination entries were confirmed and the operation committed.
    pub fn toast(&self) -> Option<String> {
        (self.finished && self.verified && self.state == OpState::Commit).then(|| self.report.summary())
    }

    /// What the person is told when the operation was rolled back.
    pub fn recovery_message(&self) -> Option<String> {
        if self.state != OpState::Recover || !self.finished {
            return None;
        }
        Some(match &self.failure {
            Some(e) => format!("Nothing was changed. {}", e.message()),
            None => "Cancelled. Nothing was changed.".to_string(),
        })
    }

    fn go(&mut self, to: OpState) {
        self.transition(to).expect("the state machine only takes legal steps");
    }

    fn fail(&mut self, e: OpError) {
        self.failure = Some(e);
        self.go(OpState::Recover);
    }

    fn dest_for(&self, source: &Path) -> PathBuf {
        match self.kind {
            OpKind::Rename => self.target.clone(),
            _ => self.target.join(source.file_name().unwrap_or_default()),
        }
    }

    fn plan(&mut self) -> Result<(), OpError> {
        if self.kind == OpKind::Rename && self.sources.len() != 1 {
            return Err(OpError::new(Kind::Other, &self.target, "a rename takes exactly one item"));
        }
        let mut planned = Vec::new();
        let mut bytes = 0;
        for s in &self.sources {
            let (items, b) = tree_stats(s).map_err(|e| OpError::from_io(&e, s))?;
            bytes += b;
            planned.push(Planned { source: s.clone(), dest: self.dest_for(s), items, bytes: b, replace: false });
        }
        self.bytes = bytes;
        self.planned = planned;
        Ok(())
    }

    fn validate(&self) -> Result<(), OpError> {
        let dir = if self.kind == OpKind::Rename { self.target.parent().unwrap_or(Path::new(".")).to_path_buf() } else { self.target.clone() };
        validate(&self.sources, &dir, self.bytes, self.kind.leaves_source())
    }

    /// Drive the operation as far as it goes. Returns `Paused` when the pause switch is on between items
    /// (call again after `control.resume()`), `Finished` once COMMIT or RECOVER completed.
    pub fn run(&mut self, index: &mut dyn FnMut(&[PathBuf])) -> RunStatus {
        loop {
            if self.finished {
                return RunStatus::Finished;
            }
            match self.state {
                OpState::Plan => {
                    if self.control.is_cancelled() {
                        self.go(OpState::Recover);
                    } else {
                        match self.plan() {
                            Ok(()) => self.go(OpState::Validate),
                            Err(e) => self.fail(e),
                        }
                    }
                }
                OpState::Validate => match self.validate() {
                    Ok(()) if !self.control.is_cancelled() => self.go(OpState::Execute),
                    Ok(()) => self.go(OpState::Recover),
                    Err(e) => self.fail(e),
                },
                OpState::Execute => {
                    while self.cursor < self.planned.len() {
                        if self.control.is_cancelled() {
                            self.go(OpState::Recover);
                            break;
                        }
                        if self.control.is_paused() {
                            return RunStatus::Paused;
                        }
                        let i = self.cursor;
                        let failed_before = self.report.failed.len();
                        self.execute_item(i);
                        self.cursor += 1;
                        if let Some(mut hook) = self.on_item.take() {
                            hook(i);
                            self.on_item = Some(hook);
                        }
                        if self.stop_on_error && self.report.failed.len() > failed_before {
                            self.report.not_started = self.planned.len() - self.cursor;
                            self.cursor = self.planned.len();
                            break;
                        }
                    }
                    if self.state == OpState::Execute {
                        self.go(OpState::Verify);
                    }
                }
                OpState::Verify => match self.verify() {
                    Ok(()) => {
                        self.verified = true;
                        self.go(OpState::Commit);
                    }
                    Err(e) => self.fail(e),
                },
                OpState::Commit => {
                    self.commit(index);
                    self.finished = true;
                }
                OpState::Recover => {
                    self.recover();
                    self.finished = true;
                }
            }
        }
    }

    fn execute_item(&mut self, i: usize) {
        let mut p = self.planned[i].clone();
        let mut backup = None;
        let mut merge = false;
        if std::fs::symlink_metadata(&p.dest).is_ok() {
            let mut policy = self.conflict_policy;
            let mut keep: Option<PathBuf> = None;
            if policy == ConflictPolicy::Ask {
                let (sd, dd) = (p.source.is_dir(), p.dest.is_dir());
                // a remembered answer for this batch (or a per-file override) settles it; otherwise Ask stays Ask
                match self.batch.decide(&p.dest, sd, dd, &|c| std::fs::symlink_metadata(c).is_ok()) {
                    Some(Resolution::Skip) => policy = ConflictPolicy::Skip,
                    Some(Resolution::Replace) => policy = ConflictPolicy::Replace,
                    Some(Resolution::KeepBoth(path)) => keep = Some(path),
                    Some(Resolution::Merge) if self.kind.leaves_source() => merge = true,
                    Some(Resolution::Merge) => policy = ConflictPolicy::Skip,
                    None => {}
                }
            }
            if merge {
                // folders only: existing files are never overwritten, only missing ones are added
            } else if let Some(path) = keep {
                p.dest = path;
                self.planned[i].dest = p.dest.clone();
            } else {
                match policy {
                    ConflictPolicy::Ask => {
                        self.report.failed.push(OpError::new(Kind::Other, &p.dest, "that name is already taken; choose Keep both, Skip or Replace"));
                        return;
                    }
                    ConflictPolicy::Skip => {
                        self.report.skipped += 1;
                        return;
                    }
                    ConflictPolicy::KeepBoth => {
                        p.dest = keep_both_path(&p.dest, &|c| std::fs::symlink_metadata(c).is_ok());
                        self.planned[i].dest = p.dest.clone();
                    }
                    ConflictPolicy::Replace => {
                        let b = p.dest.with_file_name(format!(".{}.sankasi-bak-{}", name_of(&p.dest), self.id));
                        if let Err(e) = crate::safefs::rename_noreplace_path(&p.dest, &b) {
                            self.report.failed.push(OpError::from_io(&e, &p.dest));
                            return;
                        }
                        p.replace = true;
                        backup = Some(b);
                    }
                }
            }
        }
        if merge {
            let mut created = Vec::new();
            match merge_tree(&p.source, &p.dest, &mut created) {
                Ok(()) => self.placed.push(Placed { index: i, how: How::Merged, backup: None, created }),
                Err(e) => {
                    for c in created.iter().rev() {
                        let _ = remove_any(c);
                    }
                    self.report.failed.push(OpError::from_io(&e, &p.source));
                }
            }
            return;
        }
        let via_copy = self.kind == OpKind::Move && !self.caps.atomic_move;
        let how = if self.kind.leaves_source() {
            copy_tree(&p.source, &p.dest).map(|_| How::Copied)
        } else if via_copy {
            copy_tree(&p.source, &p.dest).map(|_| How::CopiedRemoveSource)
        } else {
            match crate::safefs::rename_noreplace_path(&p.source, &p.dest) {
                Ok(()) => Ok(How::Renamed),
                Err(e) if e.raw_os_error() == Some(libc::EXDEV) => copy_tree(&p.source, &p.dest).map(|_| How::CopiedRemoveSource),
                Err(e) => Err(e),
            }
        };
        match how {
            Ok(how) => {
                self.placed.push(Placed { index: i, how, backup, created: Vec::new() });
            }
            Err(e) => {
                let _ = remove_any(&p.dest);
                if let Some(b) = backup {
                    let _ = crate::safefs::rename_noreplace_path(&b, &p.dest);
                }
                self.report.failed.push(OpError::from_io(&e, &p.source));
            }
        }
    }

    /// Check what is really on disk against the plan; a mismatch sends the operation to RECOVER.
    fn verify(&self) -> Result<(), OpError> {
        let verify_content = self.verify_content || (self.kind == OpKind::Move && !self.caps.atomic_move);
        for pl in &self.placed {
            let p = &self.planned[pl.index];
            if pl.how == How::Merged {
                if let Some(missing) = pl.created.iter().find(|c| std::fs::symlink_metadata(c).is_err()) {
                    return Err(OpError::new(Kind::Gone, missing, ""));
                }
                continue;
            }
            let got = tree_stats(&p.dest).map_err(|e| OpError::from_io(&e, &p.dest))?;
            if got != (p.items, p.bytes) {
                return Err(OpError::new(Kind::Other, &p.dest, "the result on disk does not match what was planned"));
            }
            if verify_content && matches!(pl.how, How::Copied | How::CopiedRemoveSource) {
                match same_content(&p.source, &p.dest) {
                    Ok(true) => {}
                    Ok(false) => return Err(OpError::new(Kind::Other, &p.dest, "the copy does not match the original")),
                    Err(e) => return Err(OpError::from_io(&e, &p.dest)),
                }
            }
            if pl.how == How::Renamed && std::fs::symlink_metadata(&p.source).is_ok() {
                return Err(OpError::new(Kind::Other, &p.source, "the original is still there after a move"));
            }
        }
        Ok(())
    }

    fn commit(&mut self, index: &mut dyn FnMut(&[PathBuf])) {
        let mut dests = Vec::new();
        for pl in std::mem::take(&mut self.placed) {
            let p = &self.planned[pl.index];
            if pl.how == How::CopiedRemoveSource {
                if let Err(e) = remove_any(&p.source) {
                    self.report.failed.push(OpError::from_io(&e, &p.source));
                    continue;
                }
            }
            if let Some(b) = &pl.backup {
                let _ = remove_any(b);
            }
            self.report.done += 1;
            self.report.bytes += p.bytes;
            dests.push(p.dest.clone());
            self.done_pairs.push((p.source.clone(), p.dest.clone()));
        }
        // The index hears about it only now that the result is established.
        index(&dests);
    }

    /// Put things back: remove what this operation created, restore what it moved aside or renamed.
    fn recover(&mut self) {
        for pl in std::mem::take(&mut self.placed).into_iter().rev() {
            let p = &self.planned[pl.index];
            match pl.how {
                How::Renamed => {
                    if std::fs::symlink_metadata(&p.source).is_err() {
                        let _ = crate::safefs::rename_noreplace_path(&p.dest, &p.source);
                    }
                }
                How::Copied | How::CopiedRemoveSource => {
                    let _ = remove_any(&p.dest);
                }
                How::Merged => {
                    for c in pl.created.iter().rev() {
                        let _ = remove_any(c);
                    }
                }
            }
            if let Some(b) = pl.backup {
                let _ = crate::safefs::rename_noreplace_path(&b, &p.dest);
            }
        }
    }
}

/// BL1763: removal anchored on the parent folder; a link is removed itself, never followed.
fn remove_any(p: &Path) -> std::io::Result<()> {
    crate::safefs::remove_path(p)
}

/// (items, bytes) under `p`, the item itself included; symlinks count as one item of 0 bytes.
pub fn tree_stats(p: &Path) -> std::io::Result<(usize, u64)> {
    let m = std::fs::symlink_metadata(p)?;
    if m.is_dir() {
        let (mut items, mut bytes) = (1, 0);
        for e in std::fs::read_dir(p)? {
            let (i, b) = tree_stats(&e?.path())?;
            items += i;
            bytes += b;
        }
        Ok((items, bytes))
    } else if m.file_type().is_symlink() {
        Ok((1, 0))
    } else {
        Ok((1, m.len()))
    }
}

/// BL1763: every step relative to an opened folder; a folder swapped for a link mid-copy stops the copy.
fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    crate::safefs::copy_path(src, dst, &mut |_, _| Ok(()))
}

/// BL1610/BL1613: "name.ext" taken -> "name (2).ext", then "name (3).ext". Deterministic: the same set of taken names
/// always gives the same answer.
pub fn keep_both_path(target: &Path, taken: &dyn Fn(&Path) -> bool) -> PathBuf {
    let mut n = 2;
    loop {
        let mut name = target.file_stem().unwrap_or_default().to_os_string();
        name.push(format!(" ({n})"));
        if let Some(ext) = target.extension() {
            name.push(".");
            name.push(ext);
        }
        let candidate = target.with_file_name(name);
        if !taken(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

// ---------------------------------------------------------------------------
// BL1613: conflict-resolution policy (remembered for the current batch only)
// ---------------------------------------------------------------------------

/// What the person can pick for a collision. `Compare` only opens the side-by-side view and is never a final answer;
/// `Merge` exists only where both sides are folders.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConflictChoice {
    KeepBoth,
    Skip,
    Replace,
    Compare,
    Merge,
}

impl ConflictChoice {
    /// The choices offered for a collision, in dialog order.
    pub fn offered(source_is_dir: bool, dest_is_dir: bool) -> Vec<ConflictChoice> {
        let mut v = vec![ConflictChoice::KeepBoth, ConflictChoice::Skip, ConflictChoice::Replace, ConflictChoice::Compare];
        if source_is_dir && dest_is_dir {
            v.push(ConflictChoice::Merge);
        }
        v
    }
    pub fn label(self) -> &'static str {
        match self {
            ConflictChoice::KeepBoth => "Keep both",
            ConflictChoice::Skip => "Skip",
            ConflictChoice::Replace => "Replace",
            ConflictChoice::Compare => "Compare",
            ConflictChoice::Merge => "Merge",
        }
    }
    /// A final answer that can be remembered for the batch.
    pub fn is_final(self) -> bool {
        self != ConflictChoice::Compare
    }
}

/// What the operation does with one collision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolution {
    Skip,
    Replace,
    Merge,
    KeepBoth(PathBuf),
}

/// The note shown beside Replace. Overwrite is never described as recoverable unless a snapshot or version exists.
pub fn replace_note(has_snapshot_or_version: bool) -> &'static str {
    if has_snapshot_or_version {
        "Replace overwrites the existing item. An earlier version is kept and can be restored."
    } else {
        "Replace overwrites the existing item and cannot be undone: there is no snapshot or earlier version."
    }
}

/// Choices for ONE batch (one paste, drop or transfer). A new batch starts empty, so it asks again.
#[derive(Clone, Debug, Default)]
pub struct ConflictBatch {
    batch_choice: Option<ConflictChoice>,
    overrides: std::collections::HashMap<PathBuf, ConflictChoice>,
    reserved: std::collections::HashSet<PathBuf>,
    log: Vec<(PathBuf, Resolution)>,
}

impl ConflictBatch {
    pub fn new() -> Self {
        Self::default()
    }

    /// "Apply to all" for the rest of this batch. Compare is not remembered.
    pub fn apply_to_all(&mut self, choice: ConflictChoice) {
        if choice.is_final() {
            self.batch_choice = Some(choice);
        }
    }

    /// A per-file override; it beats the batch choice.
    pub fn override_for(&mut self, dest: &Path, choice: ConflictChoice) {
        if choice.is_final() {
            self.overrides.insert(dest.to_path_buf(), choice);
        }
    }

    /// The remembered answer for `dest`, or None when the person must be asked.
    pub fn choice_for(&self, dest: &Path) -> Option<ConflictChoice> {
        self.overrides.get(dest).copied().or(self.batch_choice)
    }

    /// Turn a choice into an action. Keep both gets a stable suffix: (2), then (3)... counting names already used by
    /// earlier collisions in this batch even when they are not on disk yet.
    pub fn resolve(&mut self, dest: &Path, choice: ConflictChoice, source_is_dir: bool, dest_is_dir: bool, exists: &dyn Fn(&Path) -> bool) -> Resolution {
        let r = match choice {
            ConflictChoice::Skip | ConflictChoice::Compare => Resolution::Skip,
            ConflictChoice::Replace => Resolution::Replace,
            ConflictChoice::Merge if source_is_dir && dest_is_dir => Resolution::Merge,
            // Merge is not offered for files: fall back to the safe answer, never an overwrite.
            ConflictChoice::Merge => Resolution::Skip,
            ConflictChoice::KeepBoth => {
                let reserved = &self.reserved;
                let p = keep_both_path(dest, &|c| exists(c) || reserved.contains(c));
                self.reserved.insert(p.clone());
                Resolution::KeepBoth(p)
            }
        };
        self.log.push((dest.to_path_buf(), r.clone()));
        r
    }

    /// Decide a collision from what is remembered; None means ask.
    pub fn decide(&mut self, dest: &Path, source_is_dir: bool, dest_is_dir: bool, exists: &dyn Fn(&Path) -> bool) -> Option<Resolution> {
        let c = self.choice_for(dest)?;
        Some(self.resolve(dest, c, source_is_dir, dest_is_dir, exists))
    }

    pub fn is_empty(&self) -> bool {
        self.log.is_empty()
    }

    /// The review summary shown before commit, e.g. "2 kept both, 1 skipped, 1 replaced".
    pub fn review_summary(&self) -> String {
        let (mut both, mut skip, mut rep, mut merge) = (0, 0, 0, 0);
        for (_, r) in &self.log {
            match r {
                Resolution::KeepBoth(_) => both += 1,
                Resolution::Skip => skip += 1,
                Resolution::Replace => rep += 1,
                Resolution::Merge => merge += 1,
            }
        }
        let mut parts = Vec::new();
        if both > 0 {
            parts.push(format!("{both} kept both"));
        }
        if skip > 0 {
            parts.push(format!("{skip} skipped"));
        }
        if rep > 0 {
            parts.push(format!("{rep} replaced"));
        }
        if merge > 0 {
            parts.push(format!("{merge} merged"));
        }
        if parts.is_empty() {
            "No conflicts.".to_string()
        } else {
            format!("{}.", parts.join(", "))
        }
    }
}

/// Copy the contents of folder `src` into the existing folder `dst`: files that already exist are left alone, only
/// missing ones are added. Everything added is listed in `created` so it can be rolled back.
fn merge_tree(src: &Path, dst: &Path, created: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let (sd, dd) = (crate::safefs::Dir::open_path(src)?, crate::safefs::Dir::open_path(dst)?);
    merge_dirs(&sd, &dd, dst, created)
}

fn merge_dirs(sd: &crate::safefs::Dir, dd: &crate::safefs::Dir, dst: &Path, created: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for n in sd.names()? {
        let from_dir = crate::safefs::is_dir(&sd.stat(&n)?);
        match dd.stat(&n) {
            Ok(m) if crate::safefs::is_dir(&m) && from_dir => merge_dirs(&sd.open_dir(&n)?, &dd.open_dir(&n)?, &dst.join(&n), created)?,
            Ok(_) => {} // never overwritten
            Err(_) => {
                crate::safefs::copy_tree(sd, &n, dd, &n, &mut |_, _| Ok(()))?;
                created.push(dst.join(&n));
            }
        }
    }
    Ok(())
}

/// Whether two trees hold the same bytes (symlinks compare by target).
pub fn same_content(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    let (ma, mb) = (std::fs::symlink_metadata(a)?, std::fs::symlink_metadata(b)?);
    if ma.is_dir() != mb.is_dir() || ma.file_type().is_symlink() != mb.file_type().is_symlink() {
        return Ok(false);
    }
    if ma.is_dir() {
        let mut names: Vec<_> = std::fs::read_dir(a)?.map(|e| e.map(|e| e.file_name())).collect::<Result<_, _>>()?;
        let mut other: Vec<_> = std::fs::read_dir(b)?.map(|e| e.map(|e| e.file_name())).collect::<Result<_, _>>()?;
        names.sort();
        other.sort();
        if names != other {
            return Ok(false);
        }
        for n in names {
            if !same_content(&a.join(&n), &b.join(&n))? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    if ma.file_type().is_symlink() {
        return Ok(std::fs::read_link(a)? == std::fs::read_link(b)?);
    }
    if ma.len() != mb.len() {
        return Ok(false);
    }
    let (mut fa, mut fb) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
    let (mut ba, mut bb) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
    loop {
        let n = fa.read(&mut ba)?;
        if n == 0 {
            return Ok(true);
        }
        fb.read_exact(&mut bb[..n])?;
        if ba[..n] != bb[..n] {
            return Ok(false);
        }
    }
}

// ---------------------------------------------------------------------------
// BL1614: error model (classes, human wording, copyable diagnostics without secrets)
// ---------------------------------------------------------------------------

/// What went wrong, in the four ways the person has to react differently, plus the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorClass {
    PermissionDenied,
    /// The network or the other machine cannot be reached.
    Offline,
    QuotaExceeded,
    /// The data or the device is damaged or unreadable (input/output error).
    Corrupt,
    NoSpace,
    ReadOnly,
    Missing,
    /// A folder was swapped for a link while Files worked: the operation stopped before following it.
    LinkRedirect,
    Other,
}

fn errno_name(n: i32) -> &'static str {
    match n {
        libc::EACCES => "EACCES",
        libc::EPERM => "EPERM",
        libc::ENETUNREACH => "ENETUNREACH",
        libc::EHOSTUNREACH => "EHOSTUNREACH",
        libc::ENETDOWN => "ENETDOWN",
        libc::ECONNREFUSED => "ECONNREFUSED",
        libc::ETIMEDOUT => "ETIMEDOUT",
        libc::EDQUOT => "EDQUOT",
        libc::EIO => "EIO",
        libc::ELOOP => "ELOOP",
        libc::EBADMSG => "EBADMSG",
        libc::EUCLEAN => "EUCLEAN",
        libc::ENOSPC => "ENOSPC",
        libc::EROFS => "EROFS",
        libc::ENOENT => "ENOENT",
        libc::ESTALE => "ESTALE",
        _ => "E?",
    }
}

impl OpError {
    pub fn class(&self) -> ErrorClass {
        match self.errno {
            Some(libc::EACCES) | Some(libc::EPERM) => return ErrorClass::PermissionDenied,
            Some(libc::ENETUNREACH) | Some(libc::EHOSTUNREACH) | Some(libc::ENETDOWN) | Some(libc::ECONNREFUSED) | Some(libc::ETIMEDOUT) | Some(libc::ENOTCONN) => return ErrorClass::Offline,
            Some(libc::EDQUOT) => return ErrorClass::QuotaExceeded,
            Some(libc::ELOOP) => return ErrorClass::LinkRedirect,
            Some(libc::EIO) | Some(libc::EBADMSG) | Some(libc::EUCLEAN) => return ErrorClass::Corrupt,
            _ => {}
        }
        match self.kind {
            Kind::Permission => ErrorClass::PermissionDenied,
            Kind::NoSpace => ErrorClass::NoSpace,
            Kind::Gone => ErrorClass::Missing,
            Kind::ReadOnly => ErrorClass::ReadOnly,
            Kind::NotResponding => ErrorClass::Offline,
            Kind::Other => ErrorClass::Other,
        }
    }

    /// The sentence shown to the person: what happened and what to do, with the item named (secrets removed).
    pub fn human_message(&self) -> String {
        let n = redact(&name_of(&self.path));
        match self.class() {
            ErrorClass::PermissionDenied => format!("\u{201c}{n}\u{201d} could not be changed: you do not have permission. Ask the owner or check its permissions."),
            ErrorClass::Offline => format!("\u{201c}{n}\u{201d} could not be reached: the network or the other computer is offline. Check the connection and try again."),
            ErrorClass::QuotaExceeded => format!("\u{201c}{n}\u{201d} could not be saved: your storage quota is used up. Free some space or ask for more."),
            ErrorClass::Corrupt => format!("\u{201c}{n}\u{201d} could not be read or written: the data or the drive looks damaged. Copy what you can elsewhere and check the drive."),
            ErrorClass::LinkRedirect => format!("\u{201c}{n}\u{201d} was replaced by a link while Files was working, so the operation stopped. Nothing outside the chosen folder was touched."),
            ErrorClass::NoSpace | ErrorClass::ReadOnly | ErrorClass::Missing | ErrorClass::Other => redact(&self.message()),
        }
    }

    /// BL1915: `diagnostics` with the operation id and the name of the provider serving the item.
    pub fn diagnostics_with(&self, op_id: u64) -> String {
        let d = self.diagnostics();
        let (head, rest) = d.split_once('\n').unwrap_or((&d, ""));
        format!("{head}\noperation id: op-{op_id}\nprovider: {}\n{rest}", crate::capabilities::provider_name(&self.path))
    }

    /// Text the person can copy into a bug report: the class, the real Linux error and the redacted item.
    pub fn diagnostics(&self) -> String {
        let mut s = String::from("Sankasi Files diagnostics\n");
        s.push_str(&format!("class: {:?}\n", self.class()));
        match self.errno {
            Some(n) => s.push_str(&format!("system error: {} ({}): {}\n", errno_name(n), n, std::io::Error::from_raw_os_error(n).to_string().split(" (os error").next().unwrap_or(""))),
            None => s.push_str("system error: none\n"),
        }
        s.push_str(&format!("item: {}\n", redact(&self.path.to_string_lossy())));
        if !self.detail.is_empty() {
            s.push_str(&format!("detail: {}\n", redact(&self.detail)));
        }
        s
    }
}

const SECRET_KEYS: [&str; 17] = ["password", "passwd", "pwd", "pass", "token", "access_token", "secret", "api_key", "apikey", "auth", "sig", "signature", "x-amz-signature", "x-amz-credential", "credential", "session", "key"];
const CREDENTIAL_PARTS: [&str; 10] = [".ssh", ".gnupg", ".netrc", ".aws", "credentials", "id_rsa", "id_ed25519", "id_ecdsa", ".pem", ".kdbx"];

/// Remove secrets from text meant to be copied: passwords in URLs, secret-looking query values and key=value pairs,
/// and the paths of credential files.
pub fn redact(text: &str) -> String {
    text.split_inclusive(char::is_whitespace).map(redact_token).collect()
}

fn redact_token(tok: &str) -> String {
    let trailing: String = tok.chars().rev().take_while(|c| c.is_whitespace()).collect::<Vec<_>>().into_iter().rev().collect();
    let core = &tok[..tok.len() - trailing.len()];
    let mut out = core.to_string();
    // scheme://user:password@host -> scheme://user@host
    if let Some(i) = out.find("://") {
        let rest = &out[i + 3..];
        let end = rest.find('/').unwrap_or(rest.len());
        if let Some(at) = rest[..end].rfind('@') {
            if let Some(colon) = rest[..at].find(':') {
                out = format!("{}{}{}", &out[..i + 3], &rest[..colon], &rest[at..]);
            }
        }
    }
    // password=hunter2, ?token=abc&x=1
    for key in SECRET_KEYS {
        let needle = format!("{key}=");
        let mut from = 0;
        loop {
            let lower = out.to_ascii_lowercase();
            let Some(pos) = lower[from..].find(&needle) else { break };
            let start = from + pos;
            let vstart = start + needle.len();
            from = vstart;
            let boundary = start == 0 || !lower.as_bytes()[start - 1].is_ascii_alphanumeric();
            if !boundary || out[vstart..].starts_with("[redacted]") {
                continue;
            }
            let vend = out[vstart..].find(['&', ';', ',']).map(|e| vstart + e).unwrap_or(out.len());
            out = format!("{}[redacted]{}", &out[..vstart], &out[vend..]);
        }
    }
    let low = out.to_ascii_lowercase();
    if CREDENTIAL_PARTS.iter().any(|p| low.contains(p)) && (out.contains('/') || out.starts_with('.')) {
        out = "[credential path]".to_string();
    }
    out + &trailing
}

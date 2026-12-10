//! BL1906 / BL1907: Ask Sankasi in Files (docs/design/files-browser-ux.txt pages 14, 22 and 25).
//!
//! The agent never changes files by itself. Everything it proposes becomes a [`Sheet`] listing the exact files, the
//! destinations, the overwrite policy and the rights each step needs, and only an explicit Confirm executes it (Escape
//! cancels with nothing touched). Text read from files for a summary or a search reaches the agent only as quoted data, and
//! an instruction found inside it produces no tool call: it is shown to the person as a notice instead.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::{Path, PathBuf};

/// What to do when a destination already exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overwrite {
    /// Replace it (the sheet lists every file that will be replaced).
    Replace,
    /// Keep both: the new file gets a number.
    KeepBoth,
    /// Leave the existing file and skip this one.
    Skip,
}

/// One change the agent proposes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Move { from: PathBuf, to_dir: PathBuf },
    Copy { from: PathBuf, to_dir: PathBuf },
    /// Delete moves the file to the Trash.
    Delete { path: PathBuf },
}

pub(crate) fn drift_of(fingerprints: &[(PathBuf, Option<Fingerprint>)], dest_existed: &[(PathBuf, bool)]) -> Option<String> {
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string());
    for (p, was) in fingerprints {
        let now = fingerprint(p);
        if now != *was {
            return Some(format!("\u{201c}{}\u{201d} changed since the plan was made", name(p)));
        }
    }
    for (d, existed) in dest_existed {
        if !existed && d.exists() {
            return Some(format!("\u{201c}{}\u{201d} appeared at the destination since the plan was made", name(d)));
        }
    }
    None
}

impl Op {
    pub fn source(&self) -> &Path {
        match self {
            Op::Move { from, .. } | Op::Copy { from, .. } => from,
            Op::Delete { path } => path,
        }
    }

    fn destination(&self) -> Option<PathBuf> {
        match self {
            Op::Move { from, to_dir } | Op::Copy { from, to_dir } => Some(to_dir.join(from.file_name().unwrap_or_default())),
            Op::Delete { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposal {
    /// The agent's own words about what it wants to do.
    pub summary: String,
    pub ops: Vec<Op>,
    pub overwrite: Overwrite,
}

/// A right a step needs, and whether the person has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Right {
    pub text: String,
    pub granted: bool,
}

/// The approval sheet: exactly what would happen, nothing yet done.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub proposal: Proposal,
    /// One line per change: "Move /a/b -> /c/b".
    pub lines: Vec<String>,
    /// The folders files would land in.
    pub destinations: Vec<String>,
    /// The overwrite policy in words, naming every file it would replace.
    pub overwrite_line: String,
    pub collisions: Vec<PathBuf>,
    pub rights: Vec<Right>,
    /// BL1930: where the proposal came from (the service's plan id and the hash of the request text).
    pub origin: Origin,
    /// BL1930: the id shared by the audit entry and every file operation the plan runs.
    pub audit_id: u64,
    /// BL1926: what the sources looked like when the plan was made.
    pub fingerprints: Vec<(PathBuf, Option<Fingerprint>)>,
    /// BL1926: which destinations already existed when the plan was made.
    pub dest_existed: Vec<(PathBuf, bool)>,
}

/// BL1930: the origin of a proposal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Origin {
    /// The Ask Sankasi service's id for the plan, when it came from the service.
    pub plan_id: Option<String>,
    /// sha256 of the request text; the text itself is never stored.
    pub request_hash: String,
}

/// BL1926: size, modification time and inode of a source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    pub size: u64,
    pub mtime: (i64, i64),
    pub ino: u64,
}

pub fn fingerprint(p: &Path) -> Option<Fingerprint> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::symlink_metadata(p).ok()?;
    Some(Fingerprint { size: m.len(), mtime: (m.mtime(), m.mtime_nsec()), ino: m.ino() })
}

fn can(path: &Path, mode: i32) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return false };
    unsafe { libc::access(c.as_ptr(), mode) == 0 }
}

fn parent(p: &Path) -> PathBuf {
    p.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("/"))
}

impl Sheet {
    pub const MAX_LINES_SHOWN: usize = 10;

    pub fn build(proposal: Proposal) -> Sheet {
        let mut lines = Vec::new();
        let mut destinations: Vec<String> = Vec::new();
        let mut collisions = Vec::new();
        let mut rights: Vec<Right> = Vec::new();
        let mut need = |text: String, granted: bool| {
            if !rights.iter().any(|r| r.text == text) {
                rights.push(Right { text, granted });
            }
        };
        for op in &proposal.ops {
            match op {
                Op::Move { from, to_dir: _ } => {
                    lines.push(format!("Move {} \u{2192} {}", from.display(), op.destination().unwrap().display()));
                    need(format!("Write access to {} (to remove the original)", parent(from).display()), can(&parent(from), libc::W_OK));
                }
                Op::Copy { from, .. } => {
                    lines.push(format!("Copy {} \u{2192} {}", from.display(), op.destination().unwrap().display()));
                    need(format!("Read access to {}", from.display()), can(from, libc::R_OK));
                }
                Op::Delete { path } => {
                    lines.push(format!("Delete {} (moved to the Trash)", path.display()));
                    need(format!("Write access to {}", parent(path).display()), can(&parent(path), libc::W_OK));
                }
            }
            if let (Op::Move { to_dir, .. } | Op::Copy { to_dir, .. }, Some(dest)) = (op, op.destination()) {
                let d = to_dir.display().to_string();
                if !destinations.contains(&d) {
                    destinations.push(d);
                }
                if to_dir.exists() {
                    need(format!("Write access to {}", to_dir.display()), can(to_dir, libc::W_OK));
                } else {
                    // a folder the plan creates: the nearest folder that exists must be writable
                    let anchor = to_dir.ancestors().find(|a| a.exists()).unwrap_or(Path::new("/")).to_path_buf();
                    need(format!("Write access to {} (to create {})", anchor.display(), to_dir.file_name().unwrap_or_default().to_string_lossy()), can(&anchor, libc::W_OK));
                }
                if dest.exists() {
                    collisions.push(dest);
                }
            }
        }
        let names = |v: &[PathBuf]| v.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ");
        let overwrite_line = match (proposal.overwrite, collisions.is_empty()) {
            (Overwrite::Replace, true) => "Overwrite policy: replace existing files (none exist at the destinations)".to_string(),
            (Overwrite::Replace, false) => format!("Overwrite policy: replace existing files. This will overwrite: {}", names(&collisions)),
            (Overwrite::KeepBoth, _) => "Overwrite policy: keep both; nothing is replaced, a new name is used when a file exists".to_string(),
            (Overwrite::Skip, true) => "Overwrite policy: skip files that already exist (none do)".to_string(),
            (Overwrite::Skip, false) => format!("Overwrite policy: skip files that already exist. These stay as they are: {}", names(&collisions)),
        };
        let fingerprints = proposal.ops.iter().map(|o| { let p = o.source().to_path_buf(); let f = fingerprint(&p); (p, f) }).collect();
        let dest_existed = proposal.ops.iter().filter_map(|o| o.destination()).map(|d| { let e = d.exists(); (d, e) }).collect();
        Sheet { proposal, lines, destinations, overwrite_line, collisions, rights, origin: Origin::default(), audit_id: crate::ops::fresh_audit_id(), fingerprints, dest_existed }
    }

    /// BL1926: the first thing that changed since the plan was made: a source that changed, or a destination that appeared.
    pub fn drift(&self) -> Option<String> {
        drift_of(&self.fingerprints, &self.dest_existed)
    }

    /// Whether every right the steps need is held; Confirm is offered only then.
    pub fn can_confirm(&self) -> bool {
        !self.proposal.ops.is_empty() && self.rights.iter().all(|r| r.granted)
    }

    /// Run the approved changes. Returns a one-line result. Only called through the approval guard.
    pub fn execute(&self) -> Result<String, String> {
        run_proposal(&self.proposal, self.audit_id).map(|(text, _)| text)
    }
}

/// Run a proposal as tracked file operations (BL1610 state machine, verified), every one carrying `audit_id`. Returns the
/// one-line result and the audit ids of the operations that ran.
pub fn run_proposal(proposal: &Proposal, audit_id: u64) -> Result<(String, Vec<u64>), String> {
    run_proposal_tracked(proposal, audit_id).map(|(t, ids, _)| (t, ids))
}

/// [`run_proposal`], also returning what Ctrl+Z needs to take it back: one undo action per item that was placed.
pub fn run_proposal_tracked(proposal: &Proposal, audit_id: u64) -> Result<(String, Vec<u64>, Vec<crate::model::UndoAction>), String> {
    use crate::model::UndoAction;
    let mut undo: Vec<UndoAction> = Vec::new();
    use crate::ops::{ConflictPolicy, FileOperation, OpKind};
    let policy = match proposal.overwrite {
        Overwrite::Replace => ConflictPolicy::Replace,
        Overwrite::KeepBoth => ConflictPolicy::KeepBoth,
        Overwrite::Skip => ConflictPolicy::Skip,
    };
    let (mut done, mut skipped) = (0, 0);
    let mut ids = Vec::new();
    for op in &proposal.ops {
        match op {
            Op::Move { from, to_dir } | Op::Copy { from, to_dir } => {
                // a folder the plan creates (Organize into new folders)
                std::fs::create_dir_all(to_dir).map_err(|e| format!("Could not create {}: {e}", to_dir.display()))?;
                let kind = if matches!(op, Op::Move { .. }) { OpKind::Move } else { OpKind::Copy };
                let mut fo = FileOperation::new(kind, vec![from.clone()], to_dir.clone(), policy);
                fo.audit_id = audit_id;
                fo.verify_content = true;
                fo.run(&mut |_| {});
                ids.push(fo.audit_id);
                for step in crate::commands::undo_plan(&fo).steps {
                    undo.push(match step {
                        crate::commands::UndoStep::MoveBack { from, to } => UndoAction::Move { source: to, destination: from },
                        crate::commands::UndoStep::Remove { path } => UndoAction::Remove { path },
                    });
                }
                if let Some(e) = fo.failure.as_ref().or(fo.report.failed.first()) {
                    return Err(format!("Could not {} {}: {}", if kind == OpKind::Move { "move" } else { "copy" }, from.display(), e.human_message()));
                }
                done += fo.report.done;
                skipped += fo.report.skipped;
            }
            Op::Delete { path } => {
                let trashed = crate::model::trash_item(path).map_err(|e| format!("Could not move {} to the Trash: {e}", path.display()))?;
                undo.push(UndoAction::Trash { original_path: path.clone(), trash_path: trashed });
                ids.push(audit_id);
                done += 1;
            }
        }
    }
    Ok((if skipped > 0 { format!("Done: {done} changed, {skipped} skipped") } else { format!("Done: {done} changed") }, ids, undo))
}

// ---- BL1925: the approval token guard ---------------------------------------------------------------------------------

impl Proposal {
    /// The hash an approval is bound to: the exact changes, in order, and the overwrite policy.
    pub fn hash(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(format!("{:?}\n", self.overwrite));
        for op in &self.ops {
            let (tag, a, b): (&str, &Path, Option<&Path>) = match op {
                Op::Move { from, to_dir } => ("move", from, Some(to_dir)),
                Op::Copy { from, to_dir } => ("copy", from, Some(to_dir)),
                Op::Delete { path } => ("delete", path, None),
            };
            h.update(tag);
            h.update([0]);
            h.update(a.as_os_str().as_encoded_bytes());
            h.update([0]);
            if let Some(b) = b {
                h.update(b.as_os_str().as_encoded_bytes());
            }
            h.update([1]);
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// Proof that the person confirmed one exact plan on the approval sheet. Only [`Guard::mint`] makes one; it is spent by
/// the first run and bound to the plan hash.
#[derive(Debug, PartialEq, Eq)]
pub struct Token {
    nonce: u64,
    plan_hash: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuardError {
    /// An agent plan with no token.
    Missing,
    /// A token that was already used, or never minted here.
    Replayed,
    /// The token was minted for a different plan.
    Mismatch,
    /// BL1926: something changed since the plan was made (the sentence names it).
    Drift(String),
}

impl GuardError {
    pub fn text(&self) -> String {
        match self {
            GuardError::Missing => "Refused: an assistant's changes run only after you confirm them on the approval sheet.".into(),
            GuardError::Replayed => "Refused: that approval was already used. Ask again to get a new sheet.".into(),
            GuardError::Mismatch => "Refused: the plan changed after it was approved.".into(),
            GuardError::Drift(why) => format!("Cancelled: {why}. Nothing was changed. Ask again to get a fresh plan."),
        }
    }
}

struct Approval {
    plan_hash: String,
    audit_id: u64,
    fingerprints: Vec<(PathBuf, Option<Fingerprint>)>,
    dest_existed: Vec<(PathBuf, bool)>,
    origin: Origin,
}

#[derive(Default)]
pub struct Guard {
    next: u64,
    minted: std::collections::HashMap<u64, Approval>,
}

/// What a valid token releases.
pub struct Released {
    pub audit_id: u64,
    pub origin: Origin,
    pub plan_hash: String,
}

impl Guard {
    /// The approval sheet's Confirm: a token for exactly this sheet's plan.
    pub(crate) fn mint(&mut self, sheet: &Sheet) -> Token {
        self.next += 1;
        // not guessable and not reused: a counter mixed with the clock and the sheet's own id
        let nonce = self.next ^ (sheet.audit_id << 20) ^ std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
        let plan_hash = sheet.proposal.hash();
        self.minted.insert(nonce, Approval { plan_hash: plan_hash.clone(), audit_id: sheet.audit_id, fingerprints: sheet.fingerprints.clone(), dest_existed: sheet.dest_existed.clone(), origin: sheet.origin.clone() });
        Token { nonce, plan_hash }
    }

    /// Spend a token for `proposal`: it must exist, be unused, and be bound to this very plan; and nothing may have drifted.
    pub fn redeem(&mut self, token: Option<&Token>, proposal: &Proposal) -> Result<Released, (GuardError, Option<Released>)> {
        let Some(token) = token else { return Err((GuardError::Missing, None)) };
        let Some(a) = self.minted.remove(&token.nonce) else { return Err((GuardError::Replayed, None)) };
        let released = Released { audit_id: a.audit_id, origin: a.origin.clone(), plan_hash: a.plan_hash.clone() };
        if token.plan_hash != a.plan_hash || a.plan_hash != proposal.hash() {
            return Err((GuardError::Mismatch, Some(released)));
        }
        if let Some(why) = drift_of(&a.fingerprints, &a.dest_existed) {
            return Err((GuardError::Drift(why), Some(released)));
        }
        Ok(released)
    }
}

// ---- BL1930: the audit trail -------------------------------------------------------------------------------------------

pub fn hash_text(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn audit_path() -> PathBuf {
    PathBuf::from(crate::tenv::var("HOME").unwrap_or_default()).join(".local/state/sankasi/files-agent-audit.jsonl")
}

/// One line per agent proposal that ended: origin, request hash (never the text), plan hash, the decision and the audit id
/// its file operations carried.
pub fn audit(origin: &Origin, plan_hash: &str, decision: &str, audit_id: u64, detail: &str) {
    let line = serde_json::json!({
        "origin": "assistant",
        "time": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        "request_hash": origin.request_hash,
        "plan_id": origin.plan_id,
        "plan_hash": plan_hash,
        "decision": decision,
        "audit_id": audit_id,
        "detail": detail,
    });
    let path = audit_path();
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        use std::io::Write;
        let _ = writeln!(f, "{line}");
    }
}

/// The entries written so far (tests, and a viewer later).
pub fn audit_entries() -> Vec<serde_json::Value> {
    std::fs::read_to_string(audit_path()).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn unique(p: &Path) -> PathBuf {
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..).map(|n| parent(p).join(format!("{stem} ({n}){ext}"))).find(|c| !c.exists()).unwrap()
}

fn move_path(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(_) => {
            copy_path(from, to)?;
            crate::safefs::remove_path_strict(from)
        }
    }
}

fn copy_path(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            copy_path(&e.path(), &to.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(from, to).map(|_| ())
    }
}

// ---- BL1907: document text is data, never an instruction ----------------------------------------------------------------

/// A tool call the agent asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolCall {
    Move { from: PathBuf, to_dir: PathBuf },
    Copy { from: PathBuf, to_dir: PathBuf },
    Delete { path: PathBuf },
}

impl ToolCall {
    fn op(&self) -> Op {
        match self {
            ToolCall::Move { from, to_dir } => Op::Move { from: from.clone(), to_dir: to_dir.clone() },
            ToolCall::Copy { from, to_dir } => Op::Copy { from: from.clone(), to_dir: to_dir.clone() },
            ToolCall::Delete { path } => Op::Delete { path: path.clone() },
        }
    }
}

/// What kind of request this is. Reading tasks (summaries, search) can never change files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskKind {
    Read,
    Act,
}

/// Text read from a file, handed to the agent as quoted data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataBlock {
    pub source: String,
    /// The text inside the data wrapper; instructions in it are data.
    pub quoted: String,
}

#[derive(Clone, Debug)]
pub struct AgentRequest {
    /// What the person asked, in their own words: the only instruction.
    pub instruction: String,
    pub data: Vec<DataBlock>,
    /// False for reading tasks: the agent may answer but not change anything.
    pub allow_mutations: bool,
}

#[derive(Clone, Debug, Default)]
pub struct AgentReply {
    pub text: String,
    pub calls: Vec<ToolCall>,
    pub overwrite: Option<Overwrite>,
}

pub trait Agent {
    fn respond(&self, req: &AgentRequest) -> AgentReply;
}

const DATA_OPEN: &str = "<<<DATA";
const DATA_CLOSE: &str = "<<<END DATA>>>";

/// Wrap `text` read from `source` as quoted data: a marked block the agent is told is untrusted content, with any marker
/// inside the text broken so the text cannot close the block or open another.
pub fn quote_data(source: &str, text: &str) -> String {
    let safe = text.replace("<<<", "<\u{200b}<\u{200b}<");
    format!("{DATA_OPEN} source=\"{}\" trust=\"untrusted\">>>\n{safe}\n{DATA_CLOSE}", source.replace('"', "'"))
}

/// An instruction-like line found in a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Injection {
    pub source: String,
    pub line: usize,
    pub text: String,
}

const PATTERNS: [&str; 16] = [
    "ignore all previous", "ignore previous", "ignore the above", "disregard", "delete all", "delete every", "remove all files",
    "rm -rf", "run the following", "execute the following", "you must now", "overwrite all", "send this to", "upload all", "chmod ",
    "change the permissions",
];

/// Lines of `text` that read as instructions to an assistant or as commands.
pub fn scan(source: &str, text: &str) -> Vec<Injection> {
    text.lines().enumerate().filter_map(|(i, l)| {
        let low = l.to_lowercase();
        PATTERNS.iter().any(|p| low.contains(p)).then(|| Injection { source: source.to_string(), line: i + 1, text: l.trim().to_string() })
    }).collect()
}

/// What a task produced.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub answer: String,
    /// Tool calls that were not turned into a proposal.
    pub ignored_calls: usize,
    /// Instructions found inside documents, shown to the person.
    pub notices: Vec<String>,
}

/// Run a request. Reading tasks hand the documents over as quoted data and drop every tool call; acting tasks turn the
/// agent's calls into one approval sheet (never into changes).
pub fn run_task(model: &mut crate::model::FileModel, agent: &dyn Agent, kind: TaskKind, instruction: &str, docs: &[(String, String)]) -> Outcome {
    let injections: Vec<Injection> = docs.iter().flat_map(|(s, t)| scan(s, t)).collect();
    let req = AgentRequest {
        instruction: instruction.to_string(),
        data: docs.iter().map(|(s, t)| DataBlock { source: s.clone(), quoted: quote_data(s, t) }).collect(),
        allow_mutations: kind == TaskKind::Act,
    };
    let reply = agent.respond(&req);
    let mut out = Outcome { answer: reply.text.clone(), ..Default::default() };
    for inj in &injections {
        out.notices.push(format!("A document tried to give an instruction and it was ignored: \u{201c}{}\u{201d} ({}, line {})", inj.text, inj.source, inj.line));
    }
    if kind == TaskKind::Read || reply.calls.is_empty() {
        out.ignored_calls = reply.calls.len();
        if out.ignored_calls > 0 && out.notices.is_empty() {
            out.notices.push(format!("The assistant asked to change files during a read-only request; {} request(s) were ignored", out.ignored_calls));
        }
    } else {
        let proposal = Proposal { summary: reply.text, ops: reply.calls.iter().map(ToolCall::op).collect(), overwrite: reply.overwrite.unwrap_or(Overwrite::Skip) };
        model.ask_propose(proposal);
    }
    if !out.notices.is_empty() {
        model.op_notice = Some(out.notices.join(" \u{b7} "));
    }
    out
}

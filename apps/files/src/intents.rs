//! BL1927-BL1929 and BL1979-BL1981: the Ask Sankasi intents in Files. A request goes to a [`Planner`] (the Ask Sankasi service; a
//! deterministic fake in tests, no model calls) that answers with a typed [`Plan`]; Files turns the plan into something the
//! person can see and approve: filter chips (Find), an explanation built from system facts (Explain), a summary of permitted
//! content only (Summarize), the ordinary transfer review (Transfer), a destination preview (Organize) and a read-only diff
//! (Compare). Nothing here changes a file; changes go through the approval sheet or the review. The planner trait is the local
//! stand-in for the service's typed OperationPlan until its D-Bus API (BL1923) is the source. Visuals are design-pending.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::ask::{Op, Overwrite, Proposal};
use crate::dialogs::{ActiveDialog, PanelDialog, PanelLine, Tone};
use crate::model::FileModel;
use crate::search_chips::ParsedQuery;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct AskRequest {
    pub text: String,
    pub selection: Vec<PathBuf>,
    pub location: PathBuf,
}

#[derive(Clone, Debug)]
pub enum Plan {
    /// A typed search: keyword, type, modified range, size, scope.
    Find(ParsedQuery),
    Explain { path: PathBuf },
    Summarize { files: Vec<PathBuf> },
    Transfer { sources: Vec<PathBuf>, target: PathBuf },
    Organize { groups: Vec<(PathBuf, Vec<PathBuf>)> },
    Compare { a: PathBuf, b: PathBuf },
}

pub trait Planner {
    fn plan(&self, req: &AskRequest) -> Result<Plan, String>;
}

/// A scripted planner: the first script whose phrase the request contains answers it.
#[derive(Default)]
pub struct FakePlanner {
    scripts: Vec<(String, Plan)>,
    calls: std::cell::Cell<usize>,
    last: std::cell::RefCell<Option<AskRequest>>,
}

impl FakePlanner {
    pub fn new() -> Self { Self::default() }
    pub fn with(mut self, phrase: &str, plan: Plan) -> Self {
        self.scripts.push((phrase.to_lowercase(), plan));
        self
    }
    pub fn calls(&self) -> usize { self.calls.get() }
    pub fn last_request(&self) -> Option<AskRequest> { self.last.borrow().clone() }
}

impl Planner for FakePlanner {
    fn plan(&self, req: &AskRequest) -> Result<Plan, String> {
        self.calls.set(self.calls.get() + 1);
        *self.last.borrow_mut() = Some(req.clone());
        let low = req.text.to_lowercase();
        self.scripts.iter().find(|(p, _)| low.contains(p)).map(|(_, plan)| plan.clone()).ok_or_else(|| "The assistant had no plan for that request.".to_string())
    }
}

/// Send the request (text, selection, location) to the planner and show what comes back. Nothing is executed here.
pub fn run(model: &mut FileModel, planner: &dyn Planner, text: &str) -> Result<(), String> {
    let req = AskRequest { text: text.to_string(), selection: model.selected_entries().iter().map(|e| e.path.clone()).collect(), location: PathBuf::from(model.current_path_str()) };
    let plan = planner.plan(&req).inspect_err(|e| model.error_message = Some(e.clone()))?;
    match plan {
        Plan::Find(q) => model.search_live(&q.text()),
        Plan::Explain { path } => {
            let e = explain(&path, &crate::perms::Who::current(), &crate::mountinfo::Mounts::live(), &has_handler);
            model.active_dialog = Some(ActiveDialog::Panel(e.panel(&path)));
        }
        Plan::Summarize { files } => {
            let _ = files; // summaries go through `summarize` with the person's backend; the plan only names the files
        }
        Plan::Transfer { sources, target } => model.ask_transfer(sources, target),
        Plan::Organize { groups } => model.organize_preview(OrganizePlan::build(groups)),
        Plan::Compare { a, b } => model.ask_compare(&a, &b),
    }
    Ok(())
}

// ---- BL1928: Explain from system facts ---------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Missing,
    NotReadable,
    ReadOnlyMount,
    NoHandler,
    Openable,
}

impl Cause {
    pub fn name(self) -> &'static str {
        match self {
            Cause::Missing => "The file is not there",
            Cause::NotReadable => "You do not have permission to read it",
            Cause::ReadOnlyMount => "It is on a read-only mount",
            Cause::NoHandler => "No application opens this type",
            Cause::Openable => "Nothing is stopping it from opening",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Explanation {
    pub cause: Cause,
    pub errno: Option<i32>,
    /// The operating system's own words for the error ("Permission denied (os error 13)").
    pub errno_text: String,
    pub lines: Vec<String>,
}

fn has_handler(mime: &str) -> bool {
    crate::open_with::default_app_for_mime(mime).is_some() || !crate::open_with::apps_for_mime(mime).is_empty()
}

/// Why `path` cannot be opened, from what the system says: the permission bits and owner, the mount's options and the handler
/// lookup. Never from a model's guess, and no file content is read.
pub fn explain(path: &Path, who: &crate::perms::Who, mounts: &crate::mountinfo::Mounts, handler: &dyn Fn(&str) -> bool) -> Explanation {
    let err_text = |code: i32| std::io::Error::from_raw_os_error(code).to_string();
    let md = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) => {
            let code = e.raw_os_error().unwrap_or(libc::ENOENT);
            return Explanation { cause: Cause::Missing, errno: Some(code), errno_text: err_text(code), lines: vec![format!("{} cannot be read: {}.", path.display(), e)] };
        }
    };
    let mut lines = Vec::new();
    if let Ok(v) = crate::perms::view(path, who) {
        lines.push(format!("Permissions {} ({}).", crate::perms::mode_string(v.mode), v.access.sentence(v.is_dir)));
        if !v.access.read {
            let code = libc::EACCES;
            lines.push(format!("Opening it fails with {}.", err_text(code)));
            return Explanation { cause: Cause::NotReadable, errno: Some(code), errno_text: err_text(code), lines };
        }
    }
    if let Some(m) = mounts.mount_for(path) {
        if m.read_only() {
            let code = libc::EROFS;
            lines.push(format!("It is on {} ({}), mounted read-only.", m.mount_point.display(), m.fstype));
            lines.push(format!("Opening it for editing fails with {}.", err_text(code)));
            return Explanation { cause: Cause::ReadOnlyMount, errno: Some(code), errno_text: err_text(code), lines };
        }
    }
    let mime = crate::mime_sniff::effective_mime(path);
    if !md.is_dir() && !handler(&mime) {
        lines.push(format!("Its type is {mime}, and no installed application is registered for it."));
        return Explanation { cause: Cause::NoHandler, errno: None, errno_text: format!("no error code: nothing failed, there is no application for {mime}"), lines };
    }
    Explanation { cause: Cause::Openable, errno: None, errno_text: "no error".into(), lines }
}

impl Explanation {
    pub fn panel(&self, path: &Path) -> PanelDialog {
        let mut lines = vec![PanelLine { text: format!("{}: {}", path.file_name().unwrap_or_default().to_string_lossy(), self.cause.name()), tone: Tone::Normal, action: None }];
        lines.extend(self.lines.iter().map(|l| PanelLine { text: l.clone(), tone: Tone::Muted, action: None }));
        lines.push(PanelLine { text: format!("System error: {}", self.errno_text), tone: Tone::Muted, action: None });
        PanelDialog { title: "Why this file will not open".into(), lines, footer: vec![] }
    }
}

/// What would go to the service for an Explain request: facts about the file, never its content.
pub fn facts_payload(path: &Path, who: &crate::perms::Who, mounts: &crate::mountinfo::Mounts, handler: &dyn Fn(&str) -> bool) -> String {
    let e = explain(path, who, mounts, handler);
    let md = std::fs::metadata(path).ok();
    use std::os::unix::fs::MetadataExt;
    serde_json::json!({
        "name": path.file_name().map(|n| n.to_string_lossy().into_owned()),
        "cause": e.cause.name(),
        "errno": e.errno,
        "mode": md.as_ref().map(|m| format!("{:o}", m.mode() & 0o7777)),
        "uid": md.as_ref().map(|m| m.uid()),
        "mount": mounts.mount_for(path).map(|m| serde_json::json!({"at": m.mount_point.display().to_string(), "read_only": m.read_only()})),
    })
    .to_string()
}

// ---- BL1929: Summarize reads only permitted content ----------------------------------------------------------------

pub const SNIPPET_BYTES: usize = 4000;

#[derive(Clone, Debug)]
pub struct Snippet {
    pub source: String,
    /// The approved text, as quoted data (BL1907).
    pub quoted: String,
}

pub trait SummaryBackend {
    fn summarize(&self, snippets: &[Snippet]) -> String;
}

#[derive(Debug, Default)]
pub struct SummaryOutcome {
    pub text: String,
    pub sent: Vec<PathBuf>,
    /// Files that were not sent, and why.
    pub skipped: Vec<(PathBuf, String)>,
}

/// Whether the index excludes `path` (the person's excluded folders).
pub fn index_excluded(path: &Path) -> bool {
    crate::index_service::excluded_now().iter().any(|e| path.starts_with(e))
}

/// Summarize the selected files. A file that is unreadable, excluded from indexing, a folder or not text is never sent; the
/// result says which were skipped and why. Only the selection is ever considered.
pub fn summarize(selection: &[PathBuf], backend: &dyn SummaryBackend, excluded: &dyn Fn(&Path) -> bool) -> SummaryOutcome {
    use std::io::Read;
    let mut out = SummaryOutcome::default();
    let mut snippets = Vec::new();
    for p in selection {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if p.is_dir() {
            out.skipped.push((p.clone(), "it is a folder".into()));
            continue;
        }
        if excluded(p) {
            out.skipped.push((p.clone(), "it is in a folder excluded from indexing".into()));
            continue;
        }
        let mut f = match std::fs::File::open(p) {
            Ok(f) => f,
            Err(e) => {
                out.skipped.push((p.clone(), format!("it is not readable ({e})")));
                continue;
            }
        };
        let mut buf = vec![0u8; SNIPPET_BYTES];
        let n = f.read(&mut buf).unwrap_or(0);
        buf.truncate(n);
        if buf.contains(&0) || std::str::from_utf8(&buf).is_err() && String::from_utf8_lossy(&buf).chars().filter(|c| *c == '\u{fffd}').count() > 3 {
            out.skipped.push((p.clone(), "it is not a text file".into()));
            continue;
        }
        snippets.push(Snippet { source: name.clone(), quoted: crate::ask::quote_data(&name, &String::from_utf8_lossy(&buf)) });
        out.sent.push(p.clone());
    }
    out.text = if snippets.is_empty() { String::new() } else { backend.summarize(&snippets) };
    out
}

impl SummaryOutcome {
    pub fn panel(&self) -> PanelDialog {
        let mut lines: Vec<PanelLine> = self.text.lines().map(|l| PanelLine { text: l.to_string(), tone: Tone::Normal, action: None }).collect();
        if self.text.is_empty() {
            lines.push(PanelLine { text: "Nothing could be summarized.".into(), tone: Tone::Muted, action: None });
        }
        if !self.skipped.is_empty() {
            lines.push(PanelLine { text: "Not read:".into(), tone: Tone::Muted, action: None });
            for (p, why) in &self.skipped {
                lines.push(PanelLine { text: format!("   {}: {why}", p.file_name().unwrap_or_default().to_string_lossy()), tone: Tone::Warn, action: None });
            }
        }
        PanelDialog { title: "Summary".into(), lines, footer: vec![] }
    }
}

// ---- BL1979: Transfer reuses the transfer review -----------------------------------------------------------------------

pub fn transfer_proposal(sources: &[PathBuf], target: &Path, policy: Option<Overwrite>) -> Proposal {
    Proposal { summary: "Copy to the chosen place".into(), ops: sources.iter().map(|s| Op::Copy { from: s.clone(), to_dir: target.to_path_buf() }).collect(), overwrite: policy.unwrap_or(Overwrite::Skip) }
}

// ---- BL1980: Organize previews destinations ----------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClashKind {
    /// The destination already holds a file with this name.
    Exists,
    /// Two of the files going to this folder share a name.
    SameName,
}

#[derive(Clone, Debug)]
pub struct Clash {
    pub file: PathBuf,
    pub dest: PathBuf,
    pub kind: ClashKind,
    /// The same bytes as the file it clashes with.
    pub duplicate: bool,
    pub resolved: Option<Overwrite>,
}

#[derive(Clone, Debug, Default)]
pub struct OrganizePlan {
    pub groups: Vec<(PathBuf, Vec<PathBuf>)>,
    pub clashes: Vec<Clash>,
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) if x.len() == y.len() => std::fs::read(a).ok() == std::fs::read(b).ok(),
        _ => false,
    }
}

impl OrganizePlan {
    pub fn build(groups: Vec<(PathBuf, Vec<PathBuf>)>) -> OrganizePlan {
        let mut clashes = Vec::new();
        for (dest, files) in &groups {
            let mut seen: Vec<(&std::ffi::OsStr, &PathBuf)> = Vec::new();
            for f in files {
                let name = f.file_name().unwrap_or_default();
                let target = dest.join(name);
                if target.exists() {
                    clashes.push(Clash { file: f.clone(), dest: dest.clone(), kind: ClashKind::Exists, duplicate: same_bytes(f, &target), resolved: None });
                } else if let Some((_, first)) = seen.iter().find(|(n, _)| *n == name) {
                    clashes.push(Clash { file: f.clone(), dest: dest.clone(), kind: ClashKind::SameName, duplicate: same_bytes(f, first), resolved: None });
                }
                seen.push((name, f));
            }
        }
        OrganizePlan { groups, clashes }
    }

    pub fn approvable(&self) -> bool {
        self.clashes.iter().all(|c| c.resolved.is_some())
    }

    pub fn panel(&self) -> PanelDialog {
        let mut lines = Vec::new();
        for (dest, files) in &self.groups {
            lines.push(PanelLine { text: format!("{} \u{b7} {} file{}", dest.display(), files.len(), if files.len() == 1 { "" } else { "s" }), tone: Tone::Normal, action: None });
            for f in files {
                lines.push(PanelLine { text: format!("   {}", f.file_name().unwrap_or_default().to_string_lossy()), tone: Tone::Muted, action: None });
            }
        }
        for (i, c) in self.clashes.iter().enumerate() {
            let what = match (&c.kind, c.duplicate) {
                (ClashKind::Exists, true) => "already exists there with the same content (a duplicate)",
                (ClashKind::Exists, false) => "already exists there with different content",
                (ClashKind::SameName, true) => "has the same name and content as another file going there (a duplicate)",
                (ClashKind::SameName, false) => "has the same name as another file going there",
            };
            let name = c.file.file_name().unwrap_or_default().to_string_lossy().into_owned();
            match c.resolved {
                None => {
                    lines.push(PanelLine { text: format!("Collision: {name} {what}"), tone: Tone::Warn, action: Some(("Keep both".into(), crate::controls::Act::OrganizeResolve(i, Overwrite::KeepBoth))) });
                    lines.push(PanelLine { text: "   or leave the existing file and skip this one".into(), tone: Tone::Muted, action: Some(("Skip".into(), crate::controls::Act::OrganizeResolve(i, Overwrite::Skip))) });
                }
                Some(p) => lines.push(PanelLine { text: format!("Collision: {name}: {}", if p == Overwrite::KeepBoth { "keep both" } else { "skip" }), tone: Tone::Muted, action: None }),
            }
        }
        let mut footer = Vec::new();
        if self.approvable() {
            footer.push(("Approve".to_string(), crate::controls::Act::OrganizeApprove));
        } else {
            lines.push(PanelLine { text: "Approval needs every collision resolved.".into(), tone: Tone::Warn, action: None });
        }
        PanelDialog { title: "Organize: where the files would go".into(), lines, footer }
    }

    /// The move the approval sheet then shows: files the person skipped are left out.
    pub fn proposal(&self) -> Proposal {
        let skipped = |f: &PathBuf| self.clashes.iter().any(|c| &c.file == f && c.resolved == Some(Overwrite::Skip));
        let keep_both = self.clashes.iter().any(|c| c.resolved == Some(Overwrite::KeepBoth));
        let ops = self.groups.iter().flat_map(|(d, fs)| fs.iter().filter(|f| !skipped(f)).map(move |f| Op::Move { from: f.clone(), to_dir: d.clone() })).collect();
        Proposal { summary: "Group the files into these folders".into(), ops, overwrite: if keep_both { Overwrite::KeepBoth } else { Overwrite::Skip } }
    }
}

// ---- BL1981: Compare ------------------------------------------------------------------------------------------------------

/// The comparison view of two files: both paths and modified times, then the diff or the checksum verdict. Read only.
pub fn compare_panel(a: &Path, b: &Path) -> PanelDialog {
    let when = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).map(crate::view::format_modified).unwrap_or_else(|_| "unknown".into());
    let mut lines = vec![
        PanelLine { text: format!("A: {} \u{b7} modified {}", a.display(), when(a)), tone: Tone::Normal, action: None },
        PanelLine { text: format!("B: {} \u{b7} modified {}", b.display(), when(b)), tone: Tone::Normal, action: None },
    ];
    match crate::compare::compare_files(a, b) {
        Ok(o) => lines.extend(o.lines().into_iter().map(|l| PanelLine { tone: if l.starts_with('+') || l.contains(" +") { Tone::Normal } else { Tone::Muted }, text: l, action: None })),
        Err(e) => lines.push(PanelLine { text: format!("Could not compare: {e}"), tone: Tone::Warn, action: None }),
    }
    PanelDialog { title: "Compare".into(), lines, footer: vec![] }
}

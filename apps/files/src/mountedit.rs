//! BL1998 to BL2001: the Mount configuration text editor. It shows `/etc/fstab` (or a chosen mount unit) in a monospace text
//! area that is read-only until Edit is pressed, with line numbers, a dirty marker, undo and redo. `findmnt --verify` output
//! is parsed into errors shown against their lines, and Save stays off while any remains. Save shows a diff of old against
//! new, asks polkit for the exact write, writes a timestamped backup before replacing the file, tries the mount, and offers
//! Roll back. Ctrl+S saves, Escape with unsaved changes asks first, Ctrl+F searches, and an error line is announced with its
//! number. The look is design-pending; this is the state, the keys and the flows.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::mountcfg::{self, EditError, Mounter, Verifier, ACTION};
use crate::perms::{AuthDecision, Authorizer};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Fstab,
    /// A unit under /etc/systemd/system, e.g. "data.mount".
    Unit(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineError {
    /// 1-based.
    pub line: usize,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Same,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub text: String,
}

/// Where the editor stands in the save flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Editing,
    /// The diff is on screen; Confirm writes it.
    ReviewingDiff(Vec<DiffLine>),
    /// Escape was pressed with unsaved changes.
    ConfirmDiscard,
    /// Closed (nothing to ask).
    Closed,
}

#[derive(Clone, Debug)]
pub struct Editor {
    pub root: PathBuf,
    pub target: Target,
    original: String,
    lines: Vec<String>,
    read_only: bool,
    undo: Vec<Vec<String>>,
    redo: Vec<Vec<String>>,
    /// The cursor: line index (0-based) and column in characters.
    pub cursor: (usize, usize),
    pub errors: Vec<LineError>,
    pub stage: Stage,
    pub search: Option<String>,
    pub searching: bool,
    /// The search text changed since the last jump: the next jump may stay on the current line.
    search_fresh: bool,
    /// The timestamped backup the last save made (what Roll back restores).
    pub backup: Option<PathBuf>,
    pub notice: Option<String>,
    /// What was last announced to assistive technology.
    pub announced: Vec<String>,
}

fn split_lines(text: &str) -> Vec<String> {
    let mut v: Vec<String> = text.split('\n').map(String::from).collect();
    if v.len() > 1 && v.last().is_some_and(|l| l.is_empty()) {
        v.pop(); // the final newline is not an empty line
    }
    v
}

fn join_lines(lines: &[String]) -> String {
    let mut t = lines.join("\n");
    t.push('\n');
    t
}

impl Editor {
    pub fn open(root: &Path, target: Target) -> std::io::Result<Editor> {
        let text = std::fs::read_to_string(Self::file_of(root, &target))?;
        Ok(Editor::with_text(root, target, &text))
    }

    pub fn with_text(root: &Path, target: Target, text: &str) -> Editor {
        Editor { root: root.to_path_buf(), target, original: text.to_string(), lines: split_lines(text), read_only: true, undo: Vec::new(), redo: Vec::new(), cursor: (0, 0), errors: Vec::new(), stage: Stage::Editing, search: None, searching: false, search_fresh: false, backup: None, notice: None, announced: Vec::new() }
    }

    pub fn file_of(root: &Path, target: &Target) -> PathBuf {
        match target {
            Target::Fstab => mountcfg::fstab_path(root),
            Target::Unit(n) => root.join("etc/systemd/system").join(n),
        }
    }

    pub fn file(&self) -> PathBuf {
        Self::file_of(&self.root, &self.target)
    }

    // ---- BL1998: buffer state ----

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// The Edit button.
    pub fn begin_edit(&mut self) {
        self.read_only = false;
    }

    pub fn text(&self) -> String {
        join_lines(&self.lines)
    }

    pub fn is_dirty(&self) -> bool {
        self.text() != self.original
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// The numbers shown beside the lines: 1 to the number of lines.
    pub fn line_numbers(&self) -> Vec<usize> {
        (1..=self.lines.len()).collect()
    }

    pub fn line(&self, i: usize) -> Option<&str> {
        self.lines.get(i).map(String::as_str)
    }

    fn checkpoint(&mut self) {
        self.undo.push(self.lines.clone());
        self.redo.clear();
        self.errors.clear(); // what was checked is not what is there now
        self.notice = None;
    }

    /// Typed text goes in at the cursor; nothing happens while the buffer is read-only.
    pub fn type_text(&mut self, text: &str) {
        if self.read_only || self.stage != Stage::Editing {
            return;
        }
        if self.searching {
            self.search.get_or_insert_with(String::new).push_str(text);
            self.search_fresh = true;
            return;
        }
        self.checkpoint();
        for ch in text.chars().filter(|c| !c.is_control()) {
            let (l, c) = self.cursor;
            let byte = self.lines[l].char_indices().nth(c).map(|(b, _)| b).unwrap_or(self.lines[l].len());
            self.lines[l].insert(byte, ch);
            self.cursor.1 += 1;
        }
    }

    pub fn newline(&mut self) {
        if self.read_only || self.stage != Stage::Editing || self.searching {
            return;
        }
        self.checkpoint();
        let (l, c) = self.cursor;
        let byte = self.lines[l].char_indices().nth(c).map(|(b, _)| b).unwrap_or(self.lines[l].len());
        let rest = self.lines[l].split_off(byte);
        self.lines.insert(l + 1, rest);
        self.cursor = (l + 1, 0);
    }

    pub fn backspace(&mut self) {
        if self.read_only || self.stage != Stage::Editing {
            return;
        }
        if self.searching {
            if let Some(s) = self.search.as_mut() {
                s.pop();
                self.search_fresh = true;
            }
            return;
        }
        let (l, c) = self.cursor;
        if c == 0 && l == 0 {
            return;
        }
        self.checkpoint();
        if c > 0 {
            let byte = self.lines[l].char_indices().nth(c - 1).map(|(b, _)| b).unwrap();
            self.lines[l].remove(byte);
            self.cursor.1 -= 1;
        } else {
            let tail = self.lines.remove(l);
            let prev_len = self.lines[l - 1].chars().count();
            self.lines[l - 1].push_str(&tail);
            self.cursor = (l - 1, prev_len);
        }
    }

    pub fn move_cursor(&mut self, dline: i32, dcol: i32) {
        let l = (self.cursor.0 as i32 + dline).clamp(0, self.lines.len() as i32 - 1) as usize;
        let len = self.lines[l].chars().count() as i32;
        let c = if dline != 0 { (self.cursor.1 as i32).min(len) } else { (self.cursor.1 as i32 + dcol).clamp(0, len) };
        self.cursor = (l, c as usize);
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(prev) => {
                self.redo.push(std::mem::replace(&mut self.lines, prev));
                self.errors.clear();
                self.fix_cursor();
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(&mut self.lines, next));
                self.errors.clear();
                self.fix_cursor();
                true
            }
            None => false,
        }
    }

    fn fix_cursor(&mut self) {
        let l = self.cursor.0.min(self.lines.len() - 1);
        self.cursor = (l, self.cursor.1.min(self.lines[l].chars().count()));
    }

    // ---- BL1999: validation ----

    /// Run the verifier over the buffer and put its errors against their lines; announces each one.
    pub fn validate(&mut self, verifier: &dyn Verifier) -> &[LineError] {
        let tmp = self.file().with_extension("sankasi-check");
        self.errors = match std::fs::write(&tmp, self.text()) {
            Ok(()) => {
                let r = verifier.verify(&tmp);
                let _ = std::fs::remove_file(&tmp);
                match r {
                    Ok(()) => Vec::new(),
                    Err(out) => parse_verify(&out, &self.lines),
                }
            }
            Err(e) => vec![LineError { line: 1, message: format!("could not check the text: {e}") }],
        };
        self.announced = self.errors.iter().map(|e| format!("Error on line {}: {}", e.line, e.message)).collect();
        &self.errors
    }

    pub fn error_on(&self, line: usize) -> Option<&LineError> {
        self.errors.iter().find(|e| e.line == line)
    }

    /// Save is on only when there is a change and no error is left.
    pub fn can_save(&self) -> bool {
        !self.read_only && self.is_dirty() && self.errors.is_empty() && self.stage == Stage::Editing
    }

    // ---- BL2000: the save flow ----

    /// Save: check the text; if it is clean, show the diff (nothing is written yet).
    pub fn begin_save(&mut self, verifier: &dyn Verifier) -> bool {
        if self.read_only || !self.is_dirty() {
            return false;
        }
        if self.validate(verifier).is_empty() {
            self.stage = Stage::ReviewingDiff(diff(&self.original, &self.text()));
            true
        } else {
            false
        }
    }

    pub fn cancel_diff(&mut self) {
        if matches!(self.stage, Stage::ReviewingDiff(_)) {
            self.stage = Stage::Editing;
        }
    }

    /// Confirm in the diff: polkit for the exact write, a timestamped backup, the write, the mount check.
    pub fn confirm_save(&mut self, auth: &dyn Authorizer, verifier: &dyn Verifier, mounter: &dyn Mounter, stamp: &str) -> Result<(), EditError> {
        if !matches!(self.stage, Stage::ReviewingDiff(_)) {
            return Err(EditError::Io("there is no reviewed change to save".into()));
        }
        let file = self.file();
        let new_text = self.text();
        let details = vec![("file".to_string(), file.display().to_string()), ("operation".to_string(), "edit mount configuration".to_string())];
        match auth.decide(ACTION, &details) {
            AuthDecision::Yes => {}
            AuthDecision::No => {
                self.stage = Stage::Editing;
                return Err(EditError::Denied);
            }
            AuthDecision::Cancelled => {
                self.stage = Stage::Editing;
                return Err(EditError::Cancelled);
            }
        }
        let io = |e: std::io::Error| EditError::Io(e.to_string());
        let candidate = file.with_extension("sankasi-candidate");
        std::fs::write(&candidate, &new_text).map_err(io)?;
        if let Err(why) = verifier.verify(&candidate) {
            let _ = std::fs::remove_file(&candidate);
            self.stage = Stage::Editing;
            return Err(EditError::Invalid(why));
        }
        let backup = PathBuf::from(format!("{}.sankasi-backup-{stamp}", file.display()));
        std::fs::copy(&file, &backup).map_err(io)?;
        std::fs::rename(&candidate, &file).map_err(io)?;
        if self.target == Target::Fstab {
            if let Err(why) = mounter.mount(&file) {
                std::fs::copy(&backup, &file).map_err(io)?;
                let _ = std::fs::remove_file(&backup);
                self.stage = Stage::Editing;
                return Err(EditError::MountFailed(why));
            }
        }
        self.original = new_text;
        self.backup = Some(backup);
        self.stage = Stage::Editing;
        self.notice = Some("Saved. Roll back restores the previous version.".into());
        Ok(())
    }

    /// Roll back: restore the backup, authorised like the write.
    pub fn roll_back(&mut self, auth: &dyn Authorizer) -> Result<(), EditError> {
        let Some(backup) = self.backup.clone() else { return Err(EditError::Io("there is nothing to roll back".into())) };
        let file = self.file();
        let details = vec![("file".to_string(), file.display().to_string()), ("operation".to_string(), "roll back mount configuration".to_string())];
        match auth.decide(ACTION, &details) {
            AuthDecision::Yes => {}
            AuthDecision::No => return Err(EditError::Denied),
            AuthDecision::Cancelled => return Err(EditError::Cancelled),
        }
        std::fs::copy(&backup, &file).map_err(|e| EditError::Io(e.to_string()))?;
        let text = std::fs::read_to_string(&file).map_err(|e| EditError::Io(e.to_string()))?;
        self.original = text.clone();
        self.lines = split_lines(&text);
        self.undo.clear();
        self.redo.clear();
        self.errors.clear();
        self.fix_cursor();
        self.backup = None;
        self.notice = Some("Rolled back to the previous version.".into());
        Ok(())
    }

    // ---- BL2001: search and leaving ----

    /// Ctrl+F: start (or restart) a search.
    pub fn start_search(&mut self) {
        self.searching = true;
        self.search = Some(String::new());
    }

    /// The next line at or after the cursor that contains the search text; the cursor moves to it.
    pub fn search_next(&mut self) -> Option<usize> {
        let q = self.search.clone().filter(|q| !q.is_empty())?.to_lowercase();
        let n = self.lines.len();
        let from = if std::mem::take(&mut self.search_fresh) { self.cursor.0 } else { self.cursor.0 + 1 };
        for k in 0..n {
            let i = (from + k) % n;
            if let Some(b) = self.lines[i].to_lowercase().find(&q) {
                self.cursor = (i, self.lines[i][..b].chars().count());
                return Some(i + 1);
            }
        }
        None
    }

    /// Escape: close the search first; then leave, asking when there are unsaved changes.
    pub fn escape(&mut self) -> bool {
        if self.searching {
            self.searching = false;
            return false;
        }
        match self.stage {
            Stage::ReviewingDiff(_) => {
                self.stage = Stage::Editing;
                false
            }
            Stage::ConfirmDiscard => {
                self.stage = Stage::Editing; // keep editing
                false
            }
            _ if self.is_dirty() => {
                self.stage = Stage::ConfirmDiscard;
                false
            }
            _ => {
                self.stage = Stage::Closed;
                true
            }
        }
    }

    /// Discard in the prompt.
    pub fn discard(&mut self) {
        self.stage = Stage::Closed;
    }
}

/// `findmnt --verify` output to errors by line. It names a line directly ("parse error at line 3") or an entry by its mount
/// point ("/data   [E] ..."), which is looked up in the buffer.
pub fn parse_verify(out: &str, lines: &[String]) -> Vec<LineError> {
    let mut v: Vec<LineError> = Vec::new();
    for raw in out.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with("Success") || l.to_lowercase().contains("0 parse errors, 0 errors") {
            continue;
        }
        if let Some(i) = l.find("line ") {
            let digits: String = l[i + 5..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<usize>() {
                let msg = l.split("--").nth(1).map(|m| m.trim().to_string()).unwrap_or_else(|| l.to_string());
                if !v.iter().any(|e| e.line == n) {
                    v.push(LineError { line: n, message: msg });
                }
                continue;
            }
        }
        if l.contains("[E]") {
            let target = l.split_whitespace().next().unwrap_or("");
            let msg = l.split("[E]").nth(1).map(|m| m.trim().to_string()).unwrap_or_else(|| l.to_string());
            let at = lines.iter().position(|b| !b.trim_start().starts_with('#') && b.split_whitespace().nth(1) == Some(target) || b.split_whitespace().next() == Some(target));
            let n = at.map(|i| i + 1).unwrap_or(1);
            if !v.iter().any(|e| e.line == n) {
                v.push(LineError { line: n, message: msg });
            }
        }
    }
    v
}

/// A line diff, old against new (longest common subsequence).
pub fn diff(old: &str, new: &str) -> Vec<DiffLine> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let mut t = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            t[i][j] = if a[i] == b[j] { t[i + 1][j + 1] + 1 } else { t[i + 1][j].max(t[i][j + 1]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push(DiffLine { kind: DiffKind::Same, text: a[i].to_string() });
            i += 1;
            j += 1;
        } else if t[i + 1][j] >= t[i][j + 1] {
            out.push(DiffLine { kind: DiffKind::Removed, text: a[i].to_string() });
            i += 1;
        } else {
            out.push(DiffLine { kind: DiffKind::Added, text: b[j].to_string() });
            j += 1;
        }
    }
    out.extend(a[i..].iter().map(|t| DiffLine { kind: DiffKind::Removed, text: t.to_string() }));
    out.extend(b[j..].iter().map(|t| DiffLine { kind: DiffKind::Added, text: t.to_string() }));
    out
}

/// The Verifier for a unit file: a mount unit needs [Mount] with What= and Where=.
pub struct UnitCheck;
impl Verifier for UnitCheck {
    fn verify(&self, file: &Path) -> Result<(), String> {
        let t = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
        let mut errs = Vec::new();
        if !t.lines().any(|l| l.trim() == "[Mount]") {
            errs.push("line 1 -- a mount unit needs a [Mount] section".to_string());
        }
        for key in ["What=", "Where="] {
            if !t.lines().any(|l| l.trim_start().starts_with(key)) {
                errs.push(format!("line 1 -- {key} is missing"));
            }
        }
        if errs.is_empty() { Ok(()) } else { Err(errs.join("\n")) }
    }
}

// ---- the window's glue ------------------------------------------------------------------------------------------------------

use crate::dialogs::ActiveDialog;
use crate::model::FileModel;
use std::rc::Rc;

/// What the editor runs against: the real system, or (tests) a temporary root with a fake polkit, findmnt and mount.
#[derive(Clone)]
pub struct MountEnv {
    pub root: PathBuf,
    pub auth: Rc<dyn Authorizer>,
    pub verifier: Rc<dyn Verifier>,
    pub unit_verifier: Rc<dyn Verifier>,
    pub mounter: Rc<dyn Mounter>,
}

impl MountEnv {
    pub fn system() -> MountEnv {
        MountEnv { root: PathBuf::from("/"), auth: Rc::new(crate::perms::PolkitAuthorizer::default()), verifier: Rc::new(mountcfg::Findmnt), unit_verifier: Rc::new(UnitCheck), mounter: Rc::new(mountcfg::FakeMount) }
    }
}

fn stamp() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    format!("{t}")
}

impl FileModel {
    fn mount_env(&self) -> MountEnv {
        self.mount_env.clone().unwrap_or_else(MountEnv::system)
    }

    pub fn open_mount_editor(&mut self, target: Target) {
        if !mountcfg::is_admin() && self.mount_env.is_none() {
            self.error_message = Some("Mount configuration is for administrators.".into());
            return;
        }
        let env = self.mount_env();
        match Editor::open(&env.root, target) {
            Ok(e) => self.active_dialog = Some(ActiveDialog::MountEditor(Box::new(e))),
            Err(e) => self.error_message = Some(format!("Could not read the mount configuration: {e}")),
        }
    }

    pub fn mount_editor(&mut self) -> Option<&mut Editor> {
        match self.active_dialog.as_mut() {
            Some(ActiveDialog::MountEditor(e)) => Some(e),
            _ => None,
        }
    }

    fn verifier_for(&self, t: &Target) -> Rc<dyn Verifier> {
        let env = self.mount_env();
        if *t == Target::Fstab { env.verifier } else { env.unit_verifier }
    }

    fn announce_errors(&mut self) {
        let lines: Vec<String> = self.mount_editor().map(|e| e.announced.clone()).unwrap_or_default();
        for l in lines {
            crate::announce::AtSink::announce(&mut self.status_line, &l, std::time::Instant::now());
        }
    }

    pub fn mount_editor_validate(&mut self) {
        let Some(t) = self.mount_editor().map(|e| e.target.clone()) else { return };
        let v = self.verifier_for(&t);
        if let Some(e) = self.mount_editor() {
            e.validate(&*v);
        }
        self.announce_errors();
    }

    /// Ctrl+S / Save: check, then show the diff.
    pub fn mount_editor_save(&mut self) {
        let Some(t) = self.mount_editor().map(|e| e.target.clone()) else { return };
        let v = self.verifier_for(&t);
        if let Some(e) = self.mount_editor() {
            e.begin_save(&*v);
        }
        self.announce_errors();
    }

    pub fn mount_editor_confirm(&mut self) {
        let env = self.mount_env();
        let Some(t) = self.mount_editor().map(|e| e.target.clone()) else { return };
        let v = self.verifier_for(&t);
        let result = match self.mount_editor() {
            Some(e) => e.confirm_save(&*env.auth, &*v, &*env.mounter, &stamp()),
            None => return,
        };
        match result {
            Ok(()) => self.op_notice = Some("Mount configuration saved.".into()),
            Err(EditError::Denied) => self.error_message = Some("Administrator access was not authorised. Nothing was changed.".into()),
            Err(EditError::Cancelled) => {}
            Err(EditError::Invalid(why)) => self.error_message = Some(format!("The change did not pass the check: {why}")),
            Err(EditError::MountFailed(why)) => self.error_message = Some(format!("The change did not mount, so the old version was put back: {why}")),
            Err(EditError::Io(e)) => self.error_message = Some(format!("Could not save: {e}")),
        }
    }

    pub fn mount_editor_roll_back(&mut self) {
        let env = self.mount_env();
        let result = match self.mount_editor() {
            Some(e) => e.roll_back(&*env.auth),
            None => return,
        };
        match result {
            Ok(()) => self.op_notice = Some("Rolled back to the previous version.".into()),
            Err(EditError::Denied) => self.error_message = Some("Administrator access was not authorised. Nothing was changed.".into()),
            Err(EditError::Cancelled) => {}
            Err(e) => self.error_message = Some(format!("Could not roll back: {e:?}")),
        }
    }
}

/// The editor's keys. Returns whether the editor took the key.
pub fn key(model: &mut FileModel, key: u32, ctrl: bool) -> bool {
    let Some(e) = model.mount_editor() else { return false };
    if key == 15 {
        return false; // Tab is the focus ring's
    }
    match (key, ctrl) {
        (31, true) => model.mount_editor_save(),  // Ctrl+S
        (33, true) => e.start_search(),           // Ctrl+F
        (44, true) => { e.undo(); }               // Ctrl+Z
        (21, true) => { e.redo(); }               // Ctrl+Y
        (1, _) => {
            if e.escape() {
                model.close_dialog();
            }
        }
        (28, _) => match e.stage {
            Stage::ReviewingDiff(_) => model.mount_editor_confirm(),
            Stage::ConfirmDiscard => {
                e.discard();
                model.close_dialog();
            }
            _ if e.searching => {
                e.search_next();
            }
            _ => e.newline(),
        },
        (14, _) => e.backspace(),
        (103, _) => e.move_cursor(-1, 0),
        (108, _) => e.move_cursor(1, 0),
        (105, _) => e.move_cursor(0, -1),
        (106, _) => e.move_cursor(0, 1),
        _ => {}
    }
    true
}

pub fn text(model: &mut FileModel, text: &str) -> bool {
    match model.mount_editor() {
        Some(e) => {
            e.type_text(text);
            true
        }
        None => false,
    }
}

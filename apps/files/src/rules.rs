#![allow(deprecated)] // filetime::set_file_mtime: std::fs::set_times is still unstable (rust #147455)
//! BL1673: automation rules with a dry run (files-browser-ux.txt p.23, Automation: "Sort Downloads with dry-run
//! preview", "Archive completed invoices"). A rule is trigger + filter + plan + safety + outcome. Creating or editing
//! one needs a dry run that lists every planned change, then an explicit first approval; an approved rule runs as normal
//! tracked operations (the transfer queue of BL1610/BL1611, so progress, verification and conflicts behave as for any
//! move) and ends with a report of the changed files. A rule that is not approved, or was edited after its approval,
//! never executes.

use crate::transfer::{FileState, JobId, JobState, TransferQueue};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    /// Weekday 0 = Monday .. 6 = Sunday, local time.
    Weekly { weekday: u8, hour: u8, minute: u8 },
    Daily { hour: u8, minute: u8 },
    /// Whenever files appear in the rule's folder (the Files background service reports it).
    FolderEvent,
}

impl Trigger {
    pub fn describe(&self) -> String {
        const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
        match self {
            Trigger::Weekly { weekday, hour, minute } => format!("every {} {:02}:{:02}", DAYS[(*weekday as usize).min(6)], hour, minute),
            Trigger::Daily { hour, minute } => format!("every day {:02}:{:02}", hour, minute),
            Trigger::FolderEvent => "when files arrive".into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filter {
    /// Modified within the last N days.
    pub modified_within_days: Option<u32>,
    /// Modified more than N days ago.
    pub modified_before_days: Option<u32>,
    /// Lower-case extensions without the dot; empty = any.
    pub extensions: Vec<String>,
    pub name_contains: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Plan {
    /// Move each file into `YYYY/MM` (or another pattern of YYYY, MM, DD) folders below the rule's folder.
    MoveToDateFolders { pattern: String },
    /// Move each file into one folder (relative to the rule's folder, or absolute).
    MoveTo { folder: PathBuf },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Safety {
    /// Never replace a file that is already at the target (it is skipped and reported).
    pub never_overwrite: bool,
    pub skip_hidden: bool,
    /// A run may not touch more than this many files.
    pub max_files: usize,
}

impl Default for Safety {
    fn default() -> Self {
        Self { never_overwrite: true, skip_hidden: true, max_files: 500 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub trigger: Trigger,
    pub folder: PathBuf,
    pub filter: Filter,
    pub plan: Plan,
    pub safety: Safety,
    #[serde(default)]
    pub paused: bool,
    /// The fingerprint of the definition the person approved after a dry run.
    #[serde(default)]
    pub approval: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub from: PathBuf,
    pub to: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DryRun {
    /// The fingerprint of the rule definition this dry run was made for.
    pub fingerprint: String,
    pub changes: Vec<Change>,
    /// Matching files that will be left alone, with the reason.
    pub skipped: Vec<(PathBuf, String)>,
}

impl DryRun {
    /// The listing shown for approval: one line per planned change.
    pub fn lines(&self) -> Vec<String> {
        let mut v: Vec<String> = self.changes.iter().map(|c| format!("Move {} \u{2192} {}", c.from.display(), c.to.display())).collect();
        v.extend(self.skipped.iter().map(|(p, why)| format!("Leave {} ({})", p.display(), why)));
        v
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RunError {
    NotApproved,
    Paused,
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::NotApproved => write!(f, "This rule has not been approved since it was last changed. Run its dry run and approve it first."),
            RunError::Paused => write!(f, "This rule is paused."),
        }
    }
}

impl Rule {
    /// Identifies the definition: any edit to the trigger, folder, filter, plan or safety changes it.
    pub fn fingerprint(&self) -> String {
        let def = serde_json::json!({"t": self.trigger, "f": self.folder, "fi": self.filter, "p": self.plan, "s": self.safety});
        let mut h: u64 = 0xcbf29ce484222325;
        for b in def.to_string().bytes() {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
        format!("{h:016x}")
    }

    pub fn is_approved(&self) -> bool {
        self.approval.as_deref() == Some(self.fingerprint().as_str())
    }

    /// Explicit first approval: only a dry run of this exact definition can be approved.
    pub fn approve(&mut self, dry: &DryRun) -> bool {
        if dry.fingerprint != self.fingerprint() {
            return false;
        }
        self.approval = Some(dry.fingerprint.clone());
        true
    }

    pub fn status(&self) -> &'static str {
        if self.paused {
            "paused"
        } else if self.is_approved() {
            "approved"
        } else {
            "needs a dry run and approval"
        }
    }

    fn matches(&self, name: &str, modified: SystemTime, now: SystemTime) -> bool {
        let f = &self.filter;
        let age = now.duration_since(modified).unwrap_or(Duration::ZERO);
        let days = |d: u32| Duration::from_secs(d as u64 * 86_400);
        if f.modified_within_days.is_some_and(|d| age > days(d)) || f.modified_before_days.is_some_and(|d| age <= days(d)) {
            return false;
        }
        if !f.extensions.is_empty() {
            let ext = Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !f.extensions.iter().any(|e| *e == ext) {
                return false;
            }
        }
        f.name_contains.as_deref().map_or(true, |n| name.to_lowercase().contains(&n.to_lowercase()))
    }

    fn target_dir(&self, modified: SystemTime) -> PathBuf {
        match &self.plan {
            Plan::MoveTo { folder } => if folder.is_absolute() { folder.clone() } else { self.folder.join(folder) },
            Plan::MoveToDateFolders { pattern } => {
                let day = crate::timeline::day_of(modified);
                let (y, m, d) = crate::timeline::civil(day);
                let rel = pattern.replace("YYYY", &format!("{y:04}")).replace("MM", &format!("{m:02}")).replace("DD", &format!("{d:02}"));
                self.folder.join(rel)
            }
        }
    }

    /// Plan every change without touching anything.
    pub fn dry_run(&self, now: SystemTime) -> DryRun {
        let mut files: Vec<(String, PathBuf, SystemTime)> = std::fs::read_dir(&self.folder)
            .map(|rd| rd.flatten().filter_map(|e| {
                let meta = e.metadata().ok()?;
                (meta.is_file()).then(|| (e.file_name().to_string_lossy().into_owned(), e.path(), meta.modified().unwrap_or(UNIX_EPOCH)))
            }).collect())
            .unwrap_or_default();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let mut changes = Vec::new();
        let mut skipped = Vec::new();
        for (name, path, modified) in files {
            if self.safety.skip_hidden && name.starts_with('.') {
                continue;
            }
            if !self.matches(&name, modified, now) {
                continue;
            }
            let to = self.target_dir(modified).join(&name);
            if to == path {
                continue;
            }
            if changes.len() >= self.safety.max_files {
                skipped.push((path, format!("more than {} files in one run", self.safety.max_files)));
            } else if self.safety.never_overwrite && to.exists() {
                skipped.push((path, "a file with that name is already there".into()));
            } else {
                changes.push(Change { from: path, to });
            }
        }
        DryRun { fingerprint: self.fingerprint(), changes, skipped }
    }
}

/// What a finished run did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub rule: String,
    pub changed: Vec<Change>,
    pub skipped: Vec<(PathBuf, String)>,
    pub errors: Vec<String>,
}

impl Report {
    /// The human-readable report.
    pub fn text(&self) -> String {
        let mut s = format!("Rule: {}\n{} file{} moved", self.rule, self.changed.len(), if self.changed.len() == 1 { "" } else { "s" });
        if !self.errors.is_empty() {
            s.push_str(&format!(", {} problem{}", self.errors.len(), if self.errors.len() == 1 { "" } else { "s" }));
        }
        s.push('\n');
        for c in &self.changed {
            s.push_str(&format!("  moved {} -> {}\n", c.from.display(), c.to.display()));
        }
        for (p, why) in &self.skipped {
            s.push_str(&format!("  left {} ({})\n", p.display(), why));
        }
        for e in &self.errors {
            s.push_str(&format!("  error: {e}\n"));
        }
        s
    }
    pub fn headline(&self) -> String {
        format!("{}: {} moved{}", self.rule, self.changed.len(), if self.errors.is_empty() { String::new() } else { format!(", {} error(s)", self.errors.len()) })
    }
}

/// A run in flight on a transfer queue.
pub struct Run {
    rule: String,
    planned: Vec<(Change, JobId)>,
    skipped: Vec<(PathBuf, String)>,
}

/// Start an approved rule on `queue` (one tracked move job per target folder).
pub fn start(rule: &Rule, now: SystemTime, queue: &mut TransferQueue) -> Result<Run, RunError> {
    if rule.paused {
        return Err(RunError::Paused);
    }
    if !rule.is_approved() {
        return Err(RunError::NotApproved);
    }
    let dry = rule.dry_run(now);
    let mut by_dir: Vec<(PathBuf, Vec<Change>)> = Vec::new();
    for c in dry.changes {
        let dir = c.to.parent().unwrap().to_path_buf();
        match by_dir.iter_mut().find(|(d, _)| *d == dir) {
            Some((_, v)) => v.push(c),
            None => by_dir.push((dir, vec![c])),
        }
    }
    let mut planned = Vec::new();
    for (dir, changes) in by_dir {
        let _ = std::fs::create_dir_all(&dir);
        let id = queue.enqueue(changes.iter().map(|c| c.from.clone()).collect(), dir, true);
        planned.extend(changes.into_iter().map(|c| (c, id)));
    }
    Ok(Run { rule: rule.name.clone(), planned, skipped: dry.skipped })
}

/// The report of a run whose jobs have all finished (changes are counted only when the file really arrived).
pub fn finish(run: Run, queue: &TransferQueue) -> Report {
    let mut changed = Vec::new();
    let mut errors = Vec::new();
    for (c, id) in run.planned {
        let state = queue.job(id).map(|j| (j.state, j.files.iter().find(|f| f.source == c.from).map(|f| f.state.clone())));
        match state {
            Some((_, Some(FileState::Failed(e)))) => errors.push(format!("{}: {e}", c.from.display())),
            Some((JobState::Done, _)) if c.to.exists() && !c.from.exists() => changed.push(c),
            Some((JobState::Failed | JobState::Cancelled, _)) => errors.push(format!("{}: the move did not finish", c.from.display())),
            _ if c.to.exists() && !c.from.exists() => changed.push(c),
            _ => errors.push(format!("{}: the move was not confirmed", c.from.display())),
        }
    }
    Report { rule: run.rule, changed, skipped: run.skipped, errors }
}

/// Run an approved rule to completion on a private queue (used by the background service and its tests).
pub fn run_blocking(rule: &Rule, now: SystemTime, timeout: Duration) -> Result<Report, RunError> {
    let mut q = TransferQueue::new();
    let run = start(rule, now, &mut q)?;
    let end = Instant::now() + timeout;
    while !q.is_idle() && Instant::now() < end {
        q.poll(Instant::now());
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(finish(run, &q))
}

// ---- storage ------------------------------------------------------------------------------------------------------

fn store_file() -> PathBuf {
    let cfg = crate::tenv::var("XDG_CONFIG_HOME").ok().map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| {
        PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(".config")
    });
    cfg.join("sankasi/files/rules.json")
}

pub fn load() -> Vec<Rule> {
    std::fs::read_to_string(store_file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save(rules: &[Rule]) -> std::io::Result<()> {
    let f = store_file();
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(f, serde_json::to_string_pretty(rules).map_err(std::io::Error::other)?)
}

/// Add a rule or replace the one with the same id. An edit that changes the definition drops its approval.
pub fn upsert(rule: Rule) -> std::io::Result<()> {
    let mut all = load();
    match all.iter_mut().find(|r| r.id == rule.id) {
        Some(old) => *old = rule,
        None => all.push(rule),
    }
    save(&all)
}

/// The two rules the spec names, as starting points (never active until approved).
pub fn sort_downloads_template(downloads: &Path) -> Rule {
    Rule {
        id: "sort-downloads".into(),
        name: "Sort Downloads".into(),
        trigger: Trigger::Weekly { weekday: 4, hour: 18, minute: 0 },
        folder: downloads.to_path_buf(),
        filter: Filter { modified_within_days: Some(30), ..Default::default() },
        plan: Plan::MoveToDateFolders { pattern: "YYYY/MM".into() },
        safety: Safety::default(),
        paused: false,
        approval: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn set_mtime(p: &Path, days_ago: u64, now: SystemTime) {
        let t = now - Duration::from_secs(days_ago * 86_400);
        filetime::set_file_mtime(p, filetime::FileTime::from_system_time(t)).unwrap();
    }

    /// Ten files in Invoices: six recent PDFs/others, two old, two hidden/odd.
    fn invoices(now: SystemTime) -> (tempfile::TempDir, PathBuf, Rule) {
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("Invoices");
        std::fs::create_dir(&folder).unwrap();
        for (i, (name, age)) in [("a.pdf", 3u64), ("b.pdf", 10), ("c.pdf", 25), ("d.txt", 2), ("e.pdf", 29), ("f.pdf", 40), ("g.pdf", 90), (".hidden.pdf", 1), ("h.csv", 5), ("i.pdf", 12)].iter().enumerate() {
            let p = folder.join(name);
            std::fs::write(&p, format!("file {i}")).unwrap();
            set_mtime(&p, *age, now);
        }
        std::fs::create_dir(folder.join("subdir")).unwrap();
        let rule = Rule {
            id: "inv".into(),
            name: "Archive completed invoices".into(),
            trigger: Trigger::Weekly { weekday: 4, hour: 18, minute: 0 },
            folder: folder.clone(),
            filter: Filter { modified_within_days: Some(30), extensions: vec!["pdf".into()], ..Default::default() },
            plan: Plan::MoveToDateFolders { pattern: "YYYY/MM".into() },
            safety: Safety::default(),
            paused: false,
            approval: None,
        };
        (d, folder, rule)
    }

    fn listing(dir: &Path) -> BTreeSet<String> {
        walkdir::WalkDir::new(dir).min_depth(1).into_iter().flatten().filter(|e| e.file_type().is_file()).map(|e| e.path().strip_prefix(dir).unwrap().to_string_lossy().into_owned()).collect()
    }

    fn ymd(now: SystemTime, days_ago: u64) -> String {
        let (y, m, _) = crate::timeline::civil(crate::timeline::day_of(now - Duration::from_secs(days_ago * 86_400)));
        format!("{y:04}/{m:02}")
    }

    #[test]
    fn the_dry_run_lists_exactly_the_planned_moves_and_changes_nothing() {
        let now = SystemTime::now();
        let (_d, folder, rule) = invoices(now);
        let before = listing(&folder);
        let dry = rule.dry_run(now);
        // pdf, modified within 30 days, not hidden, not a folder: a, b, c, e, i
        let names: BTreeSet<String> = dry.changes.iter().map(|c| c.from.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, BTreeSet::from(["a.pdf", "b.pdf", "c.pdf", "e.pdf", "i.pdf"].map(String::from)));
        for c in &dry.changes {
            let age = match c.from.file_name().unwrap().to_str().unwrap() { "a.pdf" => 3, "b.pdf" => 10, "c.pdf" => 25, "e.pdf" => 29, _ => 12 };
            assert_eq!(c.to, folder.join(ymd(now, age)).join(c.from.file_name().unwrap()), "YYYY/MM folder of the modified date");
        }
        assert_eq!(dry.lines().len(), 5);
        assert!(dry.lines()[0].starts_with("Move "));
        assert_eq!(listing(&folder), before, "a dry run changes nothing");
        assert!(!folder.join(ymd(now, 3)).exists(), "not even the target folders");
    }

    #[test]
    fn approval_executes_the_moves_as_tracked_jobs_and_a_second_run_is_a_no_op() {
        let now = SystemTime::now();
        let (_d, folder, mut rule) = invoices(now);
        // without approval nothing executes
        let mut q = TransferQueue::new();
        assert!(matches!(start(&rule, now, &mut q), Err(RunError::NotApproved)));
        assert_eq!(rule.status(), "needs a dry run and approval");
        // a dry run of a different definition cannot be approved
        let mut other = rule.clone();
        other.filter.modified_within_days = Some(5);
        assert!(!rule.approve(&other.dry_run(now)));
        assert!(!rule.is_approved());
        let before = listing(&folder);
        let dry = rule.dry_run(now);
        assert!(rule.approve(&dry));
        assert_eq!(rule.status(), "approved");
        let report = run_blocking(&rule, now, Duration::from_secs(10)).unwrap();
        assert_eq!(report.changed.len(), 5, "{}", report.text());
        assert!(report.errors.is_empty());
        let after = listing(&folder);
        for c in &dry.changes {
            assert!(c.to.exists() && !c.from.exists());
            assert_eq!(std::fs::read_to_string(&c.to).unwrap().starts_with("file"), true);
        }
        // untouched: too old, wrong type, hidden
        for keep in ["f.pdf", "g.pdf", "d.txt", "h.csv", ".hidden.pdf"] {
            assert!(after.contains(keep), "{keep}");
        }
        assert_eq!(after.len(), before.len(), "nothing lost");
        // the report names every changed file
        let text = report.text();
        assert!(text.contains("5 files moved") && text.contains("a.pdf"), "{text}");
        // the second run finds nothing to do
        assert!(rule.dry_run(now).changes.is_empty());
        let again = run_blocking(&rule, now, Duration::from_secs(10)).unwrap();
        assert!(again.changed.is_empty());
        assert_eq!(listing(&folder), after);
    }

    #[test]
    fn editing_a_rule_drops_its_approval_and_an_unapproved_or_paused_rule_never_executes() {
        let now = SystemTime::now();
        let (_d, folder, mut rule) = invoices(now);
        let dry = rule.dry_run(now);
        assert!(rule.approve(&dry));
        let before = listing(&folder);
        rule.filter.extensions.push("csv".into()); // an edit
        assert!(!rule.is_approved(), "the edit invalidates the approval");
        assert_eq!(run_blocking(&rule, now, Duration::from_secs(5)).unwrap_err(), RunError::NotApproved);
        assert_eq!(listing(&folder), before, "nothing moved");
        assert!(rule.approve(&rule.dry_run(now)));
        rule.paused = true;
        assert_eq!(run_blocking(&rule, now, Duration::from_secs(5)).unwrap_err(), RunError::Paused);
        assert_eq!(listing(&folder), before);
        // renaming the rule is not a change of what it does
        rule.paused = false;
        rule.name = "Renamed".into();
        assert!(rule.is_approved());
    }

    #[test]
    fn safety_never_overwrites_and_caps_a_run_and_the_store_round_trips() {
        let now = SystemTime::now();
        let (_d, folder, mut rule) = invoices(now);
        // a file already at a target is skipped and reported, never replaced
        let (y_m, target) = (ymd(now, 3), folder.join(ymd(now, 3)));
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("a.pdf"), "precious").unwrap();
        let dry = rule.dry_run(now);
        assert!(dry.skipped.iter().any(|(p, why)| p.ends_with("a.pdf") && why.contains("already there")), "{y_m}");
        assert!(!dry.changes.iter().any(|c| c.from.ends_with("a.pdf")));
        rule.safety.max_files = 2;
        let dry = rule.dry_run(now);
        assert_eq!(dry.changes.len(), 2);
        assert!(dry.skipped.iter().any(|(_, why)| why.contains("more than 2")));
        // storage: upsert, reload, same fingerprint keeps approval
        let cfg = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", cfg.path());
        assert!(rule.approve(&rule.dry_run(now)));
        upsert(rule.clone()).unwrap();
        upsert(sort_downloads_template(Path::new("/home/x/Downloads"))).unwrap();
        let back = load();
        assert_eq!(back.len(), 2);
        assert_eq!(back[0], rule);
        assert!(back[0].is_approved() && !back[1].is_approved());
        assert_eq!(back[1].trigger.describe(), "every Friday 18:00");
    }
    #[test]
    fn the_automation_view_drives_dry_run_approval_and_run_through_real_key_presses() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let dl = home.join("Downloads");
        std::fs::create_dir_all(&dl).unwrap();
        crate::tenv::set_var("HOME", &home);
        crate::tenv::set_var("XDG_CONFIG_HOME", d.path().join("cfg"));
        let now = SystemTime::now();
        for (n, age) in [("one.pdf", 2u64), ("two.png", 5), ("three.zip", 9), ("old.pdf", 80)] {
            std::fs::write(dl.join(n), n).unwrap();
            set_mtime(&dl.join(n), age, now);
        }
        let mut model = crate::model::FileModel::new();
        let mut view = crate::view::ContentView::new();
        let mut tb = crate::toolbar::Toolbar::new();
        // the way in (BL1961): the sidebar's Automation entry
        model.show_home();
        {
            use crate::controls::{self, Act};
            controls::clear();
            let theme = sankasi_ui::theme::Theme::dark();
            let mut f = sankasi_toolkit::render::Renderer::new_scaled_f(260, 900, 1.0);
            f.clear(theme.bg);
            crate::sidebar::Sidebar::new().draw(&mut f, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 260, None);
            let link = Act::Place("sankasi://rules".into(), "Automation".into());
            assert!(controls::all().iter().any(|h| h.act == link), "the sidebar links to the automation rules");
            controls::perform(&link, &mut model, &mut tb, &mut view);
        }
        assert_eq!(model.current_path_str(), "sankasi://rules");
        let key = |m: &mut crate::model::FileModel, v: &mut crate::view::ContentView, t: &mut crate::toolbar::Toolbar, k: u32| crate::handle_key(m, v, t, k, true, true, false);
        // Ctrl+Alt+N opens the rule editor; the Sort Downloads example is filled in, previewed and saved with real key presses
        key(&mut model, &mut view, &mut tb, 49);
        assert!(matches!(model.active_dialog, Some(crate::dialogs::ActiveDialog::RuleEditor(_))));
        for _ in 0..8 {
            crate::handle_key(&mut model, &mut view, &mut tb, 14, false, false, false); // Backspace over "New rule"
        }
        crate::handle_text(&mut model, "Sort Downloads");
        crate::handle_key(&mut model, &mut view, &mut tb, 31, false, true, false); // Ctrl+S before any preview
        assert!(model.rule_editor_mut().unwrap().message.as_deref().unwrap().contains("Preview the changes first"));
        assert!(crate::rules::load().is_empty(), "nothing saved without a dry run");
        crate::handle_key(&mut model, &mut view, &mut tb, 28, false, false, false); // Enter = preview
        assert!(model.rule_editor_mut().unwrap().preview.as_ref().unwrap().1.len() == 3);
        crate::handle_key(&mut model, &mut view, &mut tb, 31, false, true, false); // Ctrl+S
        assert!(model.active_dialog.is_none());
        assert_eq!(model.entries().len(), 1);
        assert!(model.entries()[0].name.contains("Sort Downloads") && model.entries()[0].name.contains("every Friday 18:00") && model.entries()[0].name.contains("needs a dry run and approval"), "{}", model.entries()[0].name);
        model.select_index(0);
        let top = |dir: &Path| -> BTreeSet<String> { std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect() };
        let before = top(&dl);
        // approve before any dry run, and run before approval: both refused, nothing moves
        key(&mut model, &mut view, &mut tb, 30);
        assert!(model.op_notice.as_deref().unwrap().contains("Run the dry run first"));
        key(&mut model, &mut view, &mut tb, 19);
        assert!(model.op_notice.as_deref().unwrap().contains("not been approved"), "{:?}", model.op_notice);
        assert_eq!(top(&dl), before);
        // dry run: the view lists every planned change; the files stay where they are
        key(&mut model, &mut view, &mut tb, 32);
        let lines: Vec<String> = model.entries().iter().map(|e| e.name.clone()).collect();
        assert!(lines[0].contains("3 planned changes") && lines[0].contains("nothing has been moved"), "{lines:?}");
        assert_eq!(lines.iter().filter(|l| l.starts_with("Move ")).count(), 3, "one line per planned move (the 80-day-old file is out of the 30 day window)");
        assert_eq!(top(&dl), before);
        // approval, then Run now
        key(&mut model, &mut view, &mut tb, 30);
        assert!(model.op_notice.as_deref().unwrap().contains("approved"));
        assert!(crate::rules::load()[0].is_approved());
        model.select_index(0);
        key(&mut model, &mut view, &mut tb, 19);
        assert!(model.op_notice.as_deref().unwrap().contains("3 moved"), "{:?}", model.op_notice);
        let after = top(&dl);
        assert!(after.contains("old.pdf") && !after.contains("one.pdf"), "{after:?}");
        // a second run moves nothing
        model.select_index(0);
        key(&mut model, &mut view, &mut tb, 19);
        assert!(model.op_notice.as_deref().unwrap().contains("0 moved"));
        assert_eq!(top(&dl), after);
        // pause
        model.select_index(0);
        key(&mut model, &mut view, &mut tb, 25);
        assert!(crate::rules::load()[0].paused);
    }

    #[test]
    fn the_rule_editor_adds_edits_and_removes_rules_with_a_required_preview_and_working_controls() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let inbox = home.join("Inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        crate::tenv::set_var("HOME", &home);
        crate::tenv::set_var("XDG_CONFIG_HOME", d.path().join("cfg"));
        let now = SystemTime::now();
        for (n, age) in [("a.pdf", 1u64), ("b.txt", 2), ("c.pdf", 3)] {
            std::fs::write(inbox.join(n), n).unwrap();
            set_mtime(&inbox.join(n), age, now);
        }
        let mut model = crate::model::FileModel::new();
        let mut view = crate::view::ContentView::new();
        let mut tb = crate::toolbar::Toolbar::new();
        model.show_rules();
        let key = |m: &mut crate::model::FileModel, v: &mut crate::view::ContentView, t: &mut crate::toolbar::Toolbar, k: u32, ctrl: bool, alt: bool| crate::handle_key(m, v, t, k, alt, ctrl, false);
        // add: a daily rule for PDFs into one folder, edited field by field
        key(&mut model, &mut view, &mut tb, 49, true, true);
        {
            let ed = model.rule_editor_mut().unwrap();
            ed.name = "PDFs to Docs".into();
            ed.folder = inbox.to_string_lossy().into_owned();
            ed.trigger = 7; // every day
            ed.time = "06:30".into();
            ed.types = "pdf".into();
            ed.days = String::new();
            ed.action = 1;
            ed.target = "Docs".into();
        }
        // the dialog is drawn with its controls (fields, preview, save, approve, cancel) and each is a real hit target
        let theme = sankasi_ui::theme::Theme::dark();
        let paint = |m: &crate::model::FileModel| {
            crate::controls::clear();
            let mut f = sankasi_toolkit::render::Renderer::new_scaled_f(900, 760, 1.0);
            f.clear(theme.bg);
            crate::view::draw_active_dialog(&mut f, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), m.active_dialog.as_ref().unwrap(), 900, 760);
        };
        paint(&model);
        let acts: Vec<crate::controls::Act> = crate::controls::all().into_iter().map(|h| h.act).collect();
        for a in [crate::controls::Act::RuleEdPreview, crate::controls::Act::RuleEdSave(false), crate::controls::Act::RuleEdSave(true), crate::controls::Act::RuleEdCancel, crate::controls::Act::RuleEdField(7)] {
            assert!(acts.contains(&a), "{a:?}");
        }
        // clicking Save before the preview is refused; clicking Preview lists the two planned moves
        crate::controls::perform(&crate::controls::Act::RuleEdSave(false), &mut model, &mut tb, &mut view);
        assert!(model.rule_editor_mut().is_some() && crate::rules::load().is_empty());
        crate::controls::perform(&crate::controls::Act::RuleEdPreview, &mut model, &mut tb, &mut view);
        assert_eq!(model.rule_editor_mut().unwrap().preview.as_ref().unwrap().1.len(), 2);
        assert!(std::fs::read_dir(&inbox).unwrap().count() == 3, "the preview moved nothing");
        // editing a field after the preview makes it stale again
        crate::controls::perform(&crate::controls::Act::RuleEdField(4), &mut model, &mut tb, &mut view);
        crate::handle_text(&mut model, ",txt");
        crate::controls::perform(&crate::controls::Act::RuleEdSave(false), &mut model, &mut tb, &mut view);
        assert!(model.rule_editor_mut().is_some(), "a changed definition needs a fresh preview");
        crate::controls::perform(&crate::controls::Act::RuleEdPreview, &mut model, &mut tb, &mut view);
        assert_eq!(model.rule_editor_mut().unwrap().preview.as_ref().unwrap().1.len(), 3);
        // save and approve in one go
        crate::controls::perform(&crate::controls::Act::RuleEdSave(true), &mut model, &mut tb, &mut view);
        assert!(model.active_dialog.is_none());
        let rules = crate::rules::load();
        assert_eq!(rules.len(), 1);
        assert!(rules[0].is_approved() && rules[0].filter.extensions == ["pdf", "txt"] && rules[0].trigger == Trigger::Daily { hour: 6, minute: 30 });
        assert_eq!(model.entries().len(), 1);
        assert!(model.entries()[0].name.contains("PDFs to Docs") && model.entries()[0].name.contains("every day 06:30") && model.entries()[0].name.contains("approved"));
        // edit (Ctrl+Alt+E): changing the time drops the approval until it is approved again
        model.select_index(0);
        key(&mut model, &mut view, &mut tb, 18, true, true);
        assert_eq!(model.rule_editor_mut().unwrap().name, "PDFs to Docs");
        model.rule_editor_mut().unwrap().time = "07:00".into();
        crate::controls::perform(&crate::controls::Act::RuleEdPreview, &mut model, &mut tb, &mut view);
        crate::controls::perform(&crate::controls::Act::RuleEdSave(false), &mut model, &mut tb, &mut view);
        let rules = crate::rules::load();
        assert_eq!(rules.len(), 1, "an edit replaces the rule");
        assert_eq!(rules[0].trigger, Trigger::Daily { hour: 7, minute: 0 });
        assert!(!rules[0].is_approved(), "the edited rule needs approval again");
        // a bad field is reported, not saved
        model.select_index(0);
        key(&mut model, &mut view, &mut tb, 18, true, true);
        model.rule_editor_mut().unwrap().time = "25:99".into();
        crate::controls::perform(&crate::controls::Act::RuleEdPreview, &mut model, &mut tb, &mut view);
        assert_eq!(model.rule_editor_mut().unwrap().message.as_deref(), Some("Time must look like 18:00."));
        crate::controls::perform(&crate::controls::Act::RuleEdCancel, &mut model, &mut tb, &mut view);
        assert!(model.active_dialog.is_none());
        assert_eq!(crate::rules::load()[0].trigger, Trigger::Daily { hour: 7, minute: 0 }, "cancel leaves the rule as it was");
        // remove (Ctrl+Alt+X)
        model.select_index(0);
        key(&mut model, &mut view, &mut tb, 45, true, true);
        assert!(crate::rules::load().is_empty());
        assert!(model.entries().is_empty());
        assert!(model.op_notice.as_deref().unwrap().contains("was removed"));
    }
}

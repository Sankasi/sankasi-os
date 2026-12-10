#![allow(deprecated)] // filetime::set_file_mtime: std::fs::set_times is still unstable (rust #147455)
//! BL1674: the automation scheduler (files-browser-ux.txt p.23). Approved rules run on their trigger from the Files
//! background service (a worker thread of the running app, started by `tick_in_background`): a weekly or daily time
//! (local time), or files arriving in the rule's folder. A run that was missed because the computer was off or
//! asleep happens once when Files is next running (catch-up on login or resume). Every run writes a human-readable
//! report (changed files, errors) and raises a notification with an "Open report" action. Rules can be paused one by
//! one or all at once.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::rules::{Report, Rule, Trigger};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
#[cfg(test)]
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub trait Clock {
    /// Seconds since the Unix epoch (UTC).
    fn now(&self) -> i64;
    /// Local time minus UTC, in seconds, at `at`.
    fn utc_offset(&self, at: i64) -> i64;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> i64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
    }
    fn utc_offset(&self, at: i64) -> i64 {
        unsafe {
            let t = at as libc::time_t;
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&t, &mut tm);
            tm.tm_gmtoff as i64
        }
    }
}

/// The latest scheduled time (UTC seconds) at or before `now`, for time triggers.
pub fn latest_occurrence(trigger: &Trigger, now: i64, offset: i64) -> Option<i64> {
    let local = now + offset;
    let day = local.div_euclid(86_400);
    let (h, m, step_days, want_wd) = match trigger {
        Trigger::Weekly { weekday, hour, minute } => (*hour as i64, *minute as i64, 7, Some(*weekday as i64)),
        Trigger::Daily { hour, minute } => (*hour as i64, *minute as i64, 1, None),
        Trigger::FolderEvent => return None,
    };
    let mut d = day;
    if let Some(wd) = want_wd {
        let today_wd = (day + 3).rem_euclid(7); // 1970-01-01 was a Thursday; Monday = 0
        d = day - (today_wd - wd).rem_euclid(7);
    }
    let mut at = d * 86_400 + h * 3600 + m * 60;
    if at > local {
        at -= step_days * 86_400;
    }
    Some(at - offset)
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    /// The occurrence each rule last ran (or was skipped) for.
    last: BTreeMap<String, i64>,
    paused_all: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub title: String,
    pub body: String,
    /// The "Open report" action opens this file.
    pub action_label: &'static str,
    pub report_path: PathBuf,
}

pub trait Notifier {
    fn notify(&self, n: &Notification);
}

/// Desktop notification through `notify-send` with an "Open report" action.
pub struct SystemNotifier;

impl Notifier for SystemNotifier {
    fn notify(&self, n: &Notification) {
        let (title, body, path) = (n.title.clone(), n.body.clone(), n.report_path.clone());
        let label = format!("open={}", n.action_label);
        std::thread::spawn(move || {
            let out = std::process::Command::new("notify-send").args(["-A", &label, "-w", "-a", "Files", &title, &body]).output();
            if let Ok(o) = out {
                if String::from_utf8_lossy(&o.stdout).trim() == "open" {
                    let _ = std::process::Command::new("xdg-open").arg(&path).spawn();
                }
            }
        });
    }
}

#[derive(Debug)]
pub struct Outcome {
    pub rule_id: String,
    pub report: Report,
    pub report_path: PathBuf,
    pub notification: Notification,
}

pub struct Scheduler {
    state_file: PathBuf,
    reports_dir: PathBuf,
}

impl Scheduler {
    pub fn new() -> Self {
        let home = PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into()));
        let cfg = crate::tenv::var("XDG_CONFIG_HOME").ok().map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".config"));
        let data = crate::tenv::var("XDG_DATA_HOME").ok().map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".local/share"));
        Self { state_file: cfg.join("sankasi/files/scheduler.json"), reports_dir: data.join("sankasi/files/reports") }
    }

    pub fn at(state_file: PathBuf, reports_dir: PathBuf) -> Self {
        Self { state_file, reports_dir }
    }

    fn load(&self) -> State {
        std::fs::read_to_string(&self.state_file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    fn save(&self, s: &State) {
        if let Some(d) = self.state_file.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(t) = serde_json::to_string(s) {
            let _ = std::fs::write(&self.state_file, t);
        }
    }

    /// Pause (or resume) every rule at once.
    pub fn set_paused_all(&self, paused: bool) {
        let mut s = self.load();
        s.paused_all = paused;
        self.save(&s);
    }

    pub fn paused_all(&self) -> bool {
        self.load().paused_all
    }

    fn execute(&self, rule: &Rule, clock: &dyn Clock) -> Option<Outcome> {
        let report = crate::rules::run_blocking(rule, UNIX_EPOCH + Duration::from_secs(clock.now().max(0) as u64), Duration::from_secs(120)).ok()?;
        let _ = std::fs::create_dir_all(&self.reports_dir);
        let stamp = {
            let t = clock.now() + clock.utc_offset(clock.now());
            let (y, mo, d) = crate::timeline::civil(t.div_euclid(86_400));
            let s = t.rem_euclid(86_400);
            format!("{y:04}{mo:02}{d:02}-{:02}{:02}{:02}", s / 3600, s % 3600 / 60, s % 60)
        };
        let report_path = self.reports_dir.join(format!("{}-{stamp}.txt", rule.id));
        let _ = std::fs::write(&report_path, format!("Automation report, {stamp}\n{}", report.text()));
        let notification = Notification {
            title: if report.errors.is_empty() { format!("{} ran", rule.name) } else { format!("{} ran with problems", rule.name) },
            body: report.headline(),
            action_label: "Open report",
            report_path: report_path.clone(),
        };
        Some(Outcome { rule_id: rule.id.clone(), report, report_path, notification })
    }

    /// Run every rule that is due at the clock's time; a run missed while off or asleep happens once now.
    pub fn tick(&self, rules: &[Rule], clock: &dyn Clock) -> Vec<Outcome> {
        let mut st = self.load();
        let now = clock.now();
        let mut out = Vec::new();
        for r in rules {
            let Some(occ) = latest_occurrence(&r.trigger, now, clock.utc_offset(now)) else { continue };
            // a rule seen for the first time is armed at the latest time that has already passed: it does not fire for it
            let Some(&last) = st.last.get(&r.id) else {
                st.last.insert(r.id.clone(), occ);
                continue;
            };
            if occ <= last {
                continue;
            }
            st.last.insert(r.id.clone(), occ);
            if st.paused_all || r.paused || !r.is_approved() {
                continue; // skipped for good: resuming later does not replay it
            }
            if let Some(o) = self.execute(r, clock) {
                out.push(o);
            }
        }
        self.save(&st);
        out
    }

    /// Files arrived in `folders` (reported by the index's inotify watcher): run those folders' folder-event rules.
    pub fn folder_events(&self, rules: &[Rule], folders: &[PathBuf], clock: &dyn Clock) -> Vec<Outcome> {
        if self.load().paused_all {
            return vec![];
        }
        rules
            .iter()
            .filter(|r| r.trigger == Trigger::FolderEvent && folders.iter().any(|f| *f == r.folder) && !r.paused && r.is_approved())
            .filter_map(|r| self.execute(r, clock))
            .collect()
    }
}

/// One pass of the background service: load the rules, run what is due, notify. Returns the outcomes for the UI.
pub fn tick_and_notify(sched: &Scheduler, clock: &dyn Clock, notifier: &dyn Notifier) -> Vec<Outcome> {
    let rules = crate::rules::load();
    let mut outcomes = sched.tick(&rules, clock);
    outcomes.extend(sched.folder_events(&rules, &crate::index_service::take_new_file_folders(), clock));
    for o in &outcomes {
        notifier.notify(&o.notification);
    }
    outcomes
}

/// Start the background pass on a worker thread; the result arrives on the returned channel.
pub fn tick_in_background() -> std::sync::mpsc::Receiver<Vec<Outcome>> {
    let (tx, rx) = std::sync::mpsc::channel();
    // the worker reads the same per-user files; HOME-relative paths are resolved on this thread
    let sched = Scheduler::new();
    std::thread::spawn(move || {
        let _ = tx.send(tick_and_notify(&sched, &SystemClock, &SystemNotifier));
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{Filter, Plan, Safety};
    use std::cell::Cell;

    struct Fake {
        t: Cell<i64>,
    }
    impl Clock for Fake {
        fn now(&self) -> i64 {
            self.t.get()
        }
        fn utc_offset(&self, _: i64) -> i64 {
            0
        }
    }

    struct Rec(std::cell::RefCell<Vec<Notification>>);
    impl Notifier for Rec {
        fn notify(&self, n: &Notification) {
            self.0.borrow_mut().push(n.clone());
        }
    }

    fn epoch(y: i64, m: i64, d: i64, h: i64, mi: i64) -> i64 {
        // days from civil
        let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
        let era = y2.div_euclid(400);
        let yoe = y2 - era * 400;
        let doy = (153 * m2 + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        (era * 146_097 + doe - 719_468) * 86_400 + h * 3600 + mi * 60
    }

    fn rule(folder: &Path) -> Rule {
        let mut r = Rule {
            id: "weekly".into(),
            name: "Friday sort".into(),
            trigger: Trigger::Weekly { weekday: 4, hour: 18, minute: 0 },
            folder: folder.to_path_buf(),
            filter: Filter::default(),
            plan: Plan::MoveToDateFolders { pattern: "YYYY/MM".into() },
            safety: Safety::default(),
            paused: false,
            approval: None,
        };
        let dry = r.dry_run(SystemTime::now());
        assert!(r.approve(&dry));
        r
    }

    fn files(folder: &Path, names: &[&str], at: i64) {
        for n in names {
            let p = folder.join(n);
            std::fs::write(&p, n).unwrap();
            filetime::set_file_mtime(&p, filetime::FileTime::from_unix_time(at.max(0) as i64, 0)).unwrap();
        }
    }

    fn top_files(folder: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(folder).unwrap().flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    fn sched(root: &Path) -> Scheduler {
        Scheduler::at(root.join("state.json"), root.join("reports"))
    }

    #[test]
    fn occurrences_follow_the_weekday_and_local_offset() {
        let fri = Trigger::Weekly { weekday: 4, hour: 18, minute: 0 };
        let friday_18 = epoch(2026, 11, 27, 18, 0);
        assert_eq!(latest_occurrence(&fri, friday_18, 0), Some(friday_18));
        assert_eq!(latest_occurrence(&fri, friday_18 - 60, 0), Some(friday_18 - 7 * 86_400));
        assert_eq!(latest_occurrence(&fri, epoch(2026, 11, 30, 3, 0), 0), Some(friday_18), "Monday morning: last Friday");
        // UTC+2: 18:00 local is 16:00 UTC
        assert_eq!(latest_occurrence(&fri, epoch(2026, 11, 27, 16, 5), 7200), Some(epoch(2026, 11, 27, 16, 0)));
        let daily = Trigger::Daily { hour: 6, minute: 30 };
        assert_eq!(latest_occurrence(&daily, epoch(2026, 11, 27, 6, 29), 0), Some(epoch(2026, 11, 26, 6, 30)));
        assert_eq!(latest_occurrence(&Trigger::FolderEvent, 5, 0), None);
    }

    #[test]
    fn a_weekly_rule_fires_on_time_catches_up_after_suspend_writes_the_report_and_notifies() {
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("Invoices");
        std::fs::create_dir(&folder).unwrap();
        let r = rule(&folder);
        let s = sched(d.path());
        let clock = Fake { t: Cell::new(epoch(2026, 11, 27, 17, 0)) };
        let rec = Rec(Default::default());
        let may = epoch(2026, 5, 10, 12, 0);
        files(&folder, &["a.pdf", "b.pdf"], may);
        // before 18:00 on Friday: nothing (the rule is armed, it does not fire for a Friday that already passed)
        assert!(s.tick(&[r.clone()], &clock).is_empty());
        clock.t.set(epoch(2026, 11, 27, 17, 59));
        assert!(s.tick(&[r.clone()], &clock).is_empty());
        assert_eq!(top_files(&folder), ["a.pdf", "b.pdf"], "untouched");
        // 18:01: it fires once
        clock.t.set(epoch(2026, 11, 27, 18, 1));
        let out = s.tick(&[r.clone()], &clock);
        assert_eq!(out.len(), 1);
        assert_eq!(top_files(&folder), Vec::<String>::new(), "both files moved into YYYY/MM");
        assert!(folder.join("2026/05/a.pdf").exists() && folder.join("2026/05/b.pdf").exists());
        // the report matches the filesystem changes
        let text = std::fs::read_to_string(&out[0].report_path).unwrap();
        assert!(text.contains("Automation report, 20261127-180100") && text.contains("2 files moved"), "{text}");
        for c in &out[0].report.changed {
            assert!(text.contains(&c.to.display().to_string()) && c.to.exists() && !c.from.exists());
        }
        assert_eq!(out[0].report.changed.len(), 2);
        // the notification carries the headline and an Open report action pointing at that file
        let n = &out[0].notification;
        assert_eq!((n.action_label, &n.report_path), ("Open report", &out[0].report_path));
        assert_eq!(n.body, "Friday sort: 2 moved");
        // 18:30 the same day: not again
        clock.t.set(epoch(2026, 11, 27, 18, 30));
        files(&folder, &["late.pdf"], may);
        assert!(s.tick(&[r.clone()], &clock).is_empty());
        // the computer is off over the next two Fridays and comes back on Monday: one catch-up run, not two
        clock.t.set(epoch(2026, 12, 14, 9, 0));
        let out = s.tick(&[r.clone()], &clock);
        assert_eq!(out.len(), 1, "missed runs happen once");
        assert!(folder.join("2026/05/late.pdf").exists());
        assert!(s.tick(&[r.clone()], &clock).is_empty());
        // tick_and_notify is what the background service calls: it sends the notifications
        crate::tenv::set_var("XDG_CONFIG_HOME", d.path().join("cfg"));
        crate::tenv::set_var("HOME", d.path());
        crate::rules::upsert(r.clone()).unwrap();
        let s2 = sched(&d.path().join("s2"));
        clock.t.set(epoch(2026, 12, 25, 17, 0));
        assert!(tick_and_notify(&s2, &clock, &rec).is_empty());
        files(&folder, &["x.pdf"], may);
        clock.t.set(epoch(2026, 12, 25, 18, 2));
        let out = tick_and_notify(&s2, &clock, &rec);
        assert_eq!(out.len(), 1);
        assert_eq!(rec.0.borrow().len(), 1);
        assert_eq!(rec.0.borrow()[0].title, "Friday sort ran");
    }

    #[test]
    fn pausing_stops_execution_and_resuming_does_not_replay_missed_runs() {
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("Inbox");
        std::fs::create_dir(&folder).unwrap();
        let mut r = rule(&folder);
        let s = sched(d.path());
        let clock = Fake { t: Cell::new(epoch(2026, 11, 26, 12, 0)) };
        files(&folder, &["one.txt"], epoch(2026, 3, 3, 0, 0));
        assert!(s.tick(&[r.clone()], &clock).is_empty());
        // paused rule at its time: nothing runs
        r.paused = true;
        clock.t.set(epoch(2026, 11, 27, 18, 5));
        assert!(s.tick(&[r.clone()], &clock).is_empty());
        assert_eq!(top_files(&folder), ["one.txt"]);
        // resuming mid-week does not fire the Friday it slept through
        r.paused = false;
        clock.t.set(epoch(2026, 11, 29, 10, 0));
        assert!(s.tick(&[r.clone()], &clock).is_empty());
        assert_eq!(top_files(&folder), ["one.txt"]);
        // next Friday it runs again
        clock.t.set(epoch(2026, 12, 4, 18, 1));
        assert_eq!(s.tick(&[r.clone()], &clock).len(), 1);
        // pause everything
        files(&folder, &["two.txt"], epoch(2026, 3, 3, 0, 0));
        s.set_paused_all(true);
        assert!(s.paused_all());
        clock.t.set(epoch(2026, 12, 11, 18, 1));
        assert!(s.tick(&[r.clone()], &clock).is_empty());
        assert_eq!(top_files(&folder), ["two.txt"]);
        // an unapproved (edited) rule never runs on a schedule either
        s.set_paused_all(false);
        r.name = "same".into();
        r.filter.name_contains = Some("two".into());
        clock.t.set(epoch(2026, 12, 18, 18, 1));
        assert!(s.tick(&[r.clone()], &clock).is_empty(), "the edit dropped the approval");
        assert_eq!(top_files(&folder), ["two.txt"]);
    }

    #[test]
    fn folder_event_rules_are_driven_by_the_inotify_watcher_not_polling() {
        use sankasi_files_index::scan::{ScanConfig, Volume};
        use sankasi_files_index::store::Store;
        use sankasi_files_index::watch::Watcher;
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("Downloads");
        std::fs::create_dir(&folder).unwrap();
        let mut r = rule(&folder);
        r.trigger = Trigger::FolderEvent;
        let dry = r.dry_run(SystemTime::now());
        assert!(r.approve(&dry));
        let s = sched(d.path());
        let clock = Fake { t: Cell::new(epoch(2026, 11, 27, 9, 0)) };
        // the real watcher of crates/files-index with the hook the app installs
        let store = Store::open_memory().unwrap();
        let mut w = Watcher::new(&store, vec![Volume::local(d.path())], ScanConfig::default(), 4096).unwrap();
        w.set_new_file_hook(crate::index_service::new_file_hook(None));
        let _ = crate::index_service::take_new_file_folders();
        // nothing arrives: the service has nothing to run, whatever the clock says
        w.pump(&store).unwrap();
        assert!(s.folder_events(&[r.clone()], &crate::index_service::take_new_file_folders(), &clock).is_empty());
        // a file lands in the folder: inotify reports it, the hook records the folder, the rule runs
        files(&folder, &["new.pdf"], epoch(2026, 10, 1, 0, 0));
        w.pump(&store).unwrap();
        let folders = crate::index_service::take_new_file_folders();
        assert!(folders.contains(&folder), "the watcher reported {folders:?}");
        let out = s.folder_events(&[r.clone()], &folders, &clock);
        assert_eq!(out.len(), 1);
        assert!(folder.join("2026/10/new.pdf").exists());
        // the rule's own move lands in a subfolder: it does not trigger the rule again
        w.pump(&store).unwrap();
        let again = crate::index_service::take_new_file_folders();
        assert!(!again.contains(&folder), "{again:?}");
        assert!(s.folder_events(&[r.clone()], &again, &clock).is_empty());
        // another folder's files and a clock tick do nothing; pausing everything stops it
        assert!(s.folder_events(&[r.clone()], &[d.path().join("elsewhere")], &clock).is_empty());
        assert!(s.tick(&[r.clone()], &clock).is_empty(), "a folder-event rule has no clock schedule");
        files(&folder, &["later.pdf"], epoch(2026, 10, 2, 0, 0));
        w.pump(&store).unwrap();
        let later = crate::index_service::take_new_file_folders();
        s.set_paused_all(true);
        assert!(s.folder_events(&[r], &later, &clock).is_empty());
        assert!(folder.join("later.pdf").exists());
    }
}

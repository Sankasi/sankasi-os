//! BL1673 (gap): a minimal rule editor for the Automation view: add, edit and remove a rule with its trigger,
//! condition (file types, age) and action (move into date folders or into one folder), and a dry-run preview. A rule
//! cannot be saved before its changes have been previewed, and an edited rule loses its approval until it is approved
//! again from a preview of the new definition. Text fields take typed text; Tab moves between fields, Up/Down or
//! Left/Right change the two choice fields, Enter previews, Ctrl+S saves, Ctrl+Enter saves and approves.

use crate::rules::{Filter, Plan, Rule, Safety, Trigger};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const TRIGGERS: [&str; 9] = ["Every Monday", "Every Tuesday", "Every Wednesday", "Every Thursday", "Every Friday", "Every Saturday", "Every Sunday", "Every day", "When files arrive"];
pub const ACTIONS: [&str; 2] = ["Move into date folders", "Move into one folder"];
pub const LABELS: [&str; 8] = ["Name", "Folder to watch", "Trigger", "At time (HH:MM)", "File types (extensions, comma separated; empty = any)", "Modified within (days; empty = any age)", "Action", "Move into (YYYY/MM style pattern, or a folder)"];
pub const F_NAME: usize = 0;
pub const F_FOLDER: usize = 1;
pub const F_TRIGGER: usize = 2;
pub const F_TIME: usize = 3;
pub const F_TYPES: usize = 4;
pub const F_DAYS: usize = 5;
pub const F_ACTION: usize = 6;
pub const F_TARGET: usize = 7;

#[derive(Clone, Debug)]
pub struct RuleEditor {
    /// The rule being edited (None for a new one).
    pub original: Option<Rule>,
    pub name: String,
    pub folder: String,
    pub trigger: usize,
    pub time: String,
    pub types: String,
    pub days: String,
    pub action: usize,
    pub target: String,
    pub field: usize,
    /// The preview shown: (fingerprint of the rule it was made for, one line per planned change).
    pub preview: Option<(String, Vec<String>)>,
    pub message: Option<String>,
}

fn slug(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "rule".into() } else { s }
}

impl RuleEditor {
    /// A new rule, started from the "Sort Downloads" example.
    pub fn new_rule(downloads: &Path) -> Self {
        let t = crate::rules::sort_downloads_template(downloads);
        let mut e = Self::from_rule(&t);
        e.original = None;
        e.name = "New rule".into();
        e
    }

    pub fn from_rule(r: &Rule) -> Self {
        let (trigger, time) = match &r.trigger {
            Trigger::Weekly { weekday, hour, minute } => (*weekday as usize % 7, format!("{hour:02}:{minute:02}")),
            Trigger::Daily { hour, minute } => (7, format!("{hour:02}:{minute:02}")),
            Trigger::FolderEvent => (8, "18:00".into()),
        };
        let (action, target) = match &r.plan {
            Plan::MoveToDateFolders { pattern } => (0, pattern.clone()),
            Plan::MoveTo { folder } => (1, folder.to_string_lossy().into_owned()),
        };
        Self {
            original: Some(r.clone()),
            name: r.name.clone(),
            folder: r.folder.to_string_lossy().into_owned(),
            trigger,
            time,
            types: r.filter.extensions.join(", "),
            days: r.filter.modified_within_days.map(|d| d.to_string()).unwrap_or_default(),
            action,
            target,
            field: 0,
            preview: None,
            message: None,
        }
    }

    fn text_mut(&mut self) -> Option<&mut String> {
        match self.field {
            F_NAME => Some(&mut self.name),
            F_FOLDER => Some(&mut self.folder),
            F_TIME => Some(&mut self.time),
            F_TYPES => Some(&mut self.types),
            F_DAYS => Some(&mut self.days),
            F_TARGET => Some(&mut self.target),
            _ => None,
        }
    }

    pub fn type_char(&mut self, c: char) {
        if c.is_control() {
            return;
        }
        if let Some(t) = self.text_mut() {
            t.push(c);
            self.edited();
        }
    }

    pub fn backspace(&mut self) {
        if let Some(t) = self.text_mut() {
            t.pop();
            self.edited();
        }
    }

    fn edited(&mut self) {
        self.message = None;
    }

    pub fn next_field(&mut self, back: bool) {
        self.field = if back { (self.field + FIELDS - 1) % FIELDS } else { (self.field + 1) % FIELDS };
    }

    /// Change the focused choice field.
    pub fn cycle(&mut self, delta: i32) {
        let step = |v: usize, n: usize| (v as i32 + delta).rem_euclid(n as i32) as usize;
        match self.field {
            F_TRIGGER => self.trigger = step(self.trigger, TRIGGERS.len()),
            F_ACTION => {
                self.action = step(self.action, ACTIONS.len());
                self.target = if self.action == 0 { "YYYY/MM".into() } else { "Sorted".into() };
            }
            _ => return,
        }
        self.edited();
    }

    pub fn is_choice(&self, field: usize) -> bool {
        matches!(field, F_TRIGGER | F_ACTION)
    }

    /// The rule these fields describe, or what is wrong with them.
    pub fn to_rule(&self) -> Result<Rule, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("Give the rule a name.".into());
        }
        let folder = PathBuf::from(self.folder.trim());
        if !folder.is_dir() {
            return Err(format!("The folder \u{201c}{}\u{201d} does not exist.", folder.display()));
        }
        let trigger = if self.trigger == 8 {
            Trigger::FolderEvent
        } else {
            let (h, m) = self.time.trim().split_once(':').and_then(|(h, m)| Some((h.parse::<u8>().ok()?, m.parse::<u8>().ok()?))).filter(|(h, m)| *h < 24 && *m < 60).ok_or("Time must look like 18:00.")?;
            if self.trigger == 7 { Trigger::Daily { hour: h, minute: m } } else { Trigger::Weekly { weekday: self.trigger as u8, hour: h, minute: m } }
        };
        let within = match self.days.trim() {
            "" => None,
            d => Some(d.parse::<u32>().map_err(|_| "\u{201c}Modified within\u{201d} must be a number of days.".to_string())?),
        };
        let extensions: Vec<String> = self.types.split(',').map(|e| e.trim().trim_start_matches('.').to_lowercase()).filter(|e| !e.is_empty()).collect();
        let target = self.target.trim();
        if target.is_empty() {
            return Err("Say where the files go.".into());
        }
        let plan = if self.action == 0 { Plan::MoveToDateFolders { pattern: target.to_string() } } else { Plan::MoveTo { folder: PathBuf::from(target) } };
        let (id, paused, approval) = match &self.original {
            Some(o) => (o.id.clone(), o.paused, o.approval.clone()),
            None => (slug(name), false, None),
        };
        let safety = self.original.as_ref().map(|o| o.safety.clone()).unwrap_or_else(Safety::default);
        Ok(Rule { id, name: name.to_string(), trigger, folder, filter: Filter { modified_within_days: within, extensions, ..self.original.as_ref().map(|o| o.filter.clone()).unwrap_or_default() }, plan, safety, paused, approval })
    }

    /// Dry run of the rule as typed: lists every planned change.
    pub fn run_preview(&mut self, now: SystemTime) {
        match self.to_rule() {
            Err(e) => self.message = Some(e),
            Ok(r) => {
                let dry = r.dry_run(now);
                let mut lines = dry.lines();
                if lines.is_empty() {
                    lines.push("Nothing matches right now: no files would move.".into());
                }
                self.message = Some(format!("{} planned change{}. Nothing has been moved.", dry.changes.len(), if dry.changes.len() == 1 { "" } else { "s" }));
                self.preview = Some((dry.fingerprint, lines));
            }
        }
    }

    /// Save (and with `approve`, approve) the rule. Needs a preview of exactly this definition.
    pub fn save(&mut self, approve: bool, now: SystemTime) -> Result<Rule, String> {
        let mut r = self.to_rule()?;
        if self.original.is_none() {
            while crate::rules::load().iter().any(|x| x.id == r.id) {
                r.id.push_str("-2");
            }
        }
        match &self.preview {
            Some((fp, _)) if *fp == r.fingerprint() => {}
            _ => return Err("Preview the changes first (Enter): a rule is saved only after its dry run was listed.".into()),
        }
        // the saved definition keeps its approval only when it is the one that was approved
        if !r.is_approved() {
            r.approval = None;
        }
        if approve {
            let dry = r.dry_run(now);
            r.approve(&dry);
        }
        crate::rules::upsert(r.clone()).map_err(|e| format!("The rule could not be saved: {e}"))?;
        Ok(r)
    }
}

pub const FIELDS: usize = 8;

/// Remove a rule from the store.
pub fn remove(id: &str) -> std::io::Result<()> {
    let mut all = crate::rules::load();
    all.retain(|r| r.id != id);
    crate::rules::save(&all)
}

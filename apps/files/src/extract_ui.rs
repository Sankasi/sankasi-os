//! BL2635 (docs/design/files-ql-trash-props-archive.md sections 4.4 to 4.6): extracting an archive. Extract opens a confirmation dialog
//! with the archive's file list (disclosure triangles, a checkbox per row, 28 px rows, 360 px wide, at most 240 px high); an encrypted archive asks
//! for its password first (360 x 200, an 18 px eye toggle with a 28 x 28 hit target, Extract disabled while the field is empty); names
//! that already exist ask what to do, one by one or for all (400 x 280: Skip, Replace in the danger colour, Keep Both, "Apply to all
//! conflicts"). The job itself is `archive_job::extract_plan`, shown in the status bar like a compression.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::archive_job::{self, Entry, ListError, Listing, Plan, Resolution};
use crate::controls::{self, Act};
use crate::dialogs::ActiveDialog;
use crate::model::FileModel;
use sankasi_toolkit::controls::{aa_round_rect, aa_round_rect_a};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const ROW_H: i32 = 28;
pub const LIST_MAX_H: i32 = 240;
pub const LIST_W: i32 = 360;
pub const LIST_DIALOG_W: i32 = 400;
pub const INDENT: i32 = 16;
pub const TRIANGLE: i32 = 12;
pub const BOX: i32 = 16;
pub const PASSWORD_W: i32 = 360;
pub const PASSWORD_H: i32 = 200;
pub const EYE: i32 = 18;
pub const EYE_HIT: i32 = 28;
pub const CONFLICT_W: i32 = 400;
pub const CONFLICT_H: i32 = 280;
pub const BUTTON_H: i32 = 28;
pub const RADIUS: f32 = 20.0;
const PAD: i32 = 20;

// ---- the file list -----------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub path: String,
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
    /// a file's size; a folder's is the sum of what is below it
    pub size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    None,
    Some,
    All,
}

/// The extract confirmation dialog.
#[derive(Clone, Debug)]
pub struct ExtractDialog {
    pub archive: PathBuf,
    pub here: bool,
    pub password: Option<String>,
    pub listing: Listing,
    pub nodes: Vec<Node>,
    pub expanded: HashSet<String>,
    /// the files that will be extracted (all of them at first)
    pub checked: HashSet<String>,
    pub scroll: usize,
}

fn build_nodes(entries: &[Entry]) -> Vec<Node> {
    // children by parent path, in the order the archive lists them
    let mut kids: HashMap<String, Vec<String>> = HashMap::new();
    let mut info: HashMap<String, (bool, u64)> = HashMap::new();
    for e in entries {
        let parts: Vec<&str> = e.name.split('/').filter(|p| !p.is_empty()).collect();
        let mut path = String::new();
        for (i, part) in parts.iter().enumerate() {
            let parent = path.clone();
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(part);
            let last = i + 1 == parts.len();
            let dir = !last || e.is_dir;
            if !info.contains_key(&path) {
                info.insert(path.clone(), (dir, 0));
                kids.entry(parent).or_default().push(path.clone());
            }
            if last && !e.is_dir {
                info.insert(path.clone(), (false, e.size));
            }
        }
    }
    fn walk(path: &str, depth: usize, kids: &HashMap<String, Vec<String>>, info: &HashMap<String, (bool, u64)>, out: &mut Vec<Node>) -> u64 {
        let mut total = 0;
        for k in kids.get(path).map(|v| v.as_slice()).unwrap_or(&[]) {
            let (dir, size) = info[k];
            let at = out.len();
            out.push(Node { path: k.clone(), name: k.rsplit('/').next().unwrap_or(k).to_string(), depth, is_dir: dir, size });
            let s = if dir { walk(k, depth + 1, kids, info, out) } else { size };
            out[at].size = s;
            total += s;
        }
        total
    }
    let mut out = Vec::new();
    walk("", 0, &kids, &info, &mut out);
    out
}

impl ExtractDialog {
    pub fn new(archive: PathBuf, listing: Listing, password: Option<String>) -> Self {
        let nodes = build_nodes(&listing.entries);
        let checked = nodes.iter().filter(|n| !n.is_dir).map(|n| n.path.clone()).collect();
        Self { archive, here: false, password, listing, nodes, expanded: HashSet::new(), checked, scroll: 0 }
    }

    /// The rows on screen: every node whose folders are all open.
    pub fn visible(&self) -> Vec<usize> {
        let mut out = Vec::new();
        let mut hidden_below: Option<usize> = None;
        for (i, n) in self.nodes.iter().enumerate() {
            if let Some(d) = hidden_below {
                if n.depth > d {
                    continue;
                }
                hidden_below = None;
            }
            out.push(i);
            if n.is_dir && !self.expanded.contains(&n.path) {
                hidden_below = Some(n.depth);
            }
        }
        out
    }

    pub fn toggle_open(&mut self, node: usize) {
        let Some(n) = self.nodes.get(node).filter(|n| n.is_dir) else { return };
        if !self.expanded.remove(&n.path) {
            self.expanded.insert(n.path.clone());
        }
    }

    fn files_below(&self, node: usize) -> Vec<&Node> {
        let n = &self.nodes[node];
        if !n.is_dir {
            return vec![n];
        }
        let prefix = format!("{}/", n.path);
        self.nodes.iter().filter(|m| !m.is_dir && m.path.starts_with(&prefix)).collect()
    }

    pub fn tick(&self, node: usize) -> Tick {
        let files = self.files_below(node);
        let on = files.iter().filter(|f| self.checked.contains(&f.path)).count();
        if files.is_empty() || on == 0 {
            Tick::None
        } else if on == files.len() {
            Tick::All
        } else {
            Tick::Some
        }
    }

    /// A click on a row's box: a file flips; a folder checks everything below it (or clears it when it was all checked).
    pub fn toggle_check(&mut self, node: usize) {
        let all = self.tick(node) == Tick::All;
        let paths: Vec<String> = self.files_below(node).iter().map(|f| f.path.clone()).collect();
        for p in paths {
            if all {
                self.checked.remove(&p);
            } else {
                self.checked.insert(p);
            }
        }
    }

    pub fn all_checked(&self) -> bool {
        self.nodes.iter().filter(|n| !n.is_dir).all(|n| self.checked.contains(&n.path))
    }

    pub fn nothing_checked(&self) -> bool {
        self.checked.is_empty()
    }

    /// The plan for what is checked: everything (so empty folders come too) or only the ticked files.
    pub fn plan(&self, resolution: Resolution) -> Plan {
        Plan { resolution, per_file: HashMap::new(), only: if self.all_checked() { None } else { Some(self.checked.clone()) } }
    }

    /// The listing reduced to what is checked (for the conflict check).
    pub fn selected_listing(&self) -> Listing {
        Listing { entries: self.listing.entries.iter().filter(|e| e.is_dir || self.checked.contains(e.name.trim_end_matches('/'))).cloned().collect(), encrypted: self.listing.encrypted }
    }

    pub fn destination(&self) -> PathBuf {
        archive_job::destination(&self.archive, self.here)
    }

    pub fn scroll_by(&mut self, delta: i32) {
        let max = self.visible().len().saturating_sub(self.rows_shown());
        self.scroll = (self.scroll as i32 + delta).clamp(0, max as i32) as usize;
    }

    /// How many rows the list shows at once (all of them up to the 240 px of the spec).
    pub fn rows_shown(&self) -> usize {
        let n = self.visible().len();
        (n.max(2) as i32 * ROW_H).min(LIST_MAX_H) as usize / ROW_H as usize
    }

    fn list_h(&self) -> i32 {
        self.rows_shown() as i32 * ROW_H
    }

    /// The dialog's size in a window: 400 wide, tall enough for the list.
    pub fn size(&self) -> (i32, i32) {
        (LIST_DIALOG_W, PAD + 24 + 18 + 12 + self.list_h() + 12 + 18 + 16 + BUTTON_H + PAD)
    }
}

// ---- the password ------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct PasswordDialog {
    pub archive: PathBuf,
    pub text: String,
    pub visible: bool,
    pub error: Option<String>,
}

impl PasswordDialog {
    pub fn new(archive: PathBuf) -> Self {
        Self { archive, text: String::new(), visible: false, error: None }
    }
    pub fn can_extract(&self) -> bool {
        !self.text.is_empty()
    }
}

// ---- the conflicts -----------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct ConflictState {
    pub dialog: ExtractDialog,
    pub names: Vec<String>,
    pub at: usize,
    pub apply_all: bool,
    pub answers: HashMap<String, Resolution>,
}

impl ConflictState {
    pub fn current(&self) -> &str {
        self.names.get(self.at).map(|s| s.as_str()).unwrap_or("")
    }
}

// ---- geometry ----------------------------------------------------------------------------------------------------------------------

fn origin(w: u32, h: u32, size: (i32, i32)) -> (i32, i32) {
    (((w as i32 - size.0) / 2).max(0), ((h as i32 - size.1) / 2).max(0))
}

/// Rectangles of the list dialog in window coordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListLayout {
    pub dialog: (i32, i32, i32, i32),
    pub list: (i32, i32, i32, i32),
    pub destination_y: i32,
    pub here_link: (i32, i32, i32, i32),
    pub cancel: (i32, i32, i32, i32),
    pub extract: (i32, i32, i32, i32),
}

pub fn list_layout(d: &ExtractDialog, w: u32, h: u32) -> ListLayout {
    let size = d.size();
    let (dx, dy) = origin(w, h, size);
    let list_y = dy + PAD + 24 + 18 + 12;
    let dest_y = list_y + d.list_h() + 12;
    let by = dy + size.1 - PAD - BUTTON_H;
    let right = dx + size.0 - PAD;
    ListLayout {
        dialog: (dx, dy, size.0, size.1),
        list: (dx + PAD, list_y, LIST_W, d.list_h()),
        destination_y: dest_y,
        here_link: (right - 120, dest_y, 120, 18),
        cancel: (right - 80 - 8 - 72, by, 72, BUTTON_H),
        extract: (right - 80, by, 80, BUTTON_H),
    }
}

/// The row at index `k` of the shown part of the list: (row rect, triangle rect, box rect, text x).
pub fn row_rects(l: &ListLayout, depth: usize, k: usize) -> ((i32, i32, i32, i32), (i32, i32, i32, i32), (i32, i32, i32, i32), i32) {
    let (lx, ly, lw, _) = l.list;
    let y = ly + k as i32 * ROW_H;
    let x = lx + 4 + depth as i32 * INDENT;
    let tri = (x, y, TRIANGLE + 8, ROW_H);
    let bx = x + TRIANGLE + 8;
    ((lx, y, lw, ROW_H), tri, (bx, y + (ROW_H - BOX) / 2, BOX, BOX), bx + BOX + 8)
}

pub fn password_layout(w: u32, h: u32) -> PasswordLayout {
    let (dx, dy) = origin(w, h, (PASSWORD_W, PASSWORD_H));
    let right = dx + PASSWORD_W - PAD;
    let by = dy + PASSWORD_H - PAD - BUTTON_H;
    let field = (dx + PAD, dy + 84, PASSWORD_W - 2 * PAD, 28);
    PasswordLayout {
        dialog: (dx, dy, PASSWORD_W, PASSWORD_H),
        label_y: dy + 64,
        field,
        // 18 px icon, 8 px from the field's right edge; the hit target is 28 x 28 around it
        eye: (field.0 + field.2 - 8 - EYE, field.1 + (28 - EYE) / 2, EYE, EYE),
        eye_hit: (field.0 + field.2 - 8 - EYE / 2 - EYE_HIT / 2, field.1, EYE_HIT, EYE_HIT),
        error_y: field.1 + 32,
        cancel: (right - 80 - 8 - 72, by, 72, BUTTON_H),
        extract: (right - 80, by, 80, BUTTON_H),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PasswordLayout {
    pub dialog: (i32, i32, i32, i32),
    pub label_y: i32,
    pub field: (i32, i32, i32, i32),
    pub eye: (i32, i32, i32, i32),
    pub eye_hit: (i32, i32, i32, i32),
    pub error_y: i32,
    pub cancel: (i32, i32, i32, i32),
    pub extract: (i32, i32, i32, i32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictLayout {
    pub dialog: (i32, i32, i32, i32),
    pub body_y: i32,
    pub columns_y: i32,
    pub skip: (i32, i32, i32, i32),
    pub replace: (i32, i32, i32, i32),
    pub keep: (i32, i32, i32, i32),
    pub apply_all: (i32, i32, i32, i32),
}

pub fn conflict_layout(w: u32, h: u32) -> ConflictLayout {
    let (dx, dy) = origin(w, h, (CONFLICT_W, CONFLICT_H));
    let right = dx + CONFLICT_W - PAD;
    let by = dy + CONFLICT_H - PAD - 16 - 12 - BUTTON_H;
    let keep = (right - 96, by, 96, BUTTON_H);
    let replace = (keep.0 - 8 - 80, by, 80, BUTTON_H);
    let skip = (replace.0 - 8 - 64, by, 64, BUTTON_H);
    ConflictLayout { dialog: (dx, dy, CONFLICT_W, CONFLICT_H), body_y: dy + 62, columns_y: dy + 100, skip, replace, keep, apply_all: (dx + PAD, dy + CONFLICT_H - PAD - 16, 200, 16) }
}

// ---- the model ---------------------------------------------------------------------------------------------------------------------

impl FileModel {
    fn extract_error(&mut self, message: String) {
        self.active_dialog = Some(ActiveDialog::Error(crate::dialogs::ErrorDialog::plain("Extraction failed", message)));
    }

    /// Extract on the selected archive (the menu, Ctrl+Shift+X): the sandbox's size gate, then the password if the archive wants one, then
    /// the file list. Nothing is written until Extract is pressed in the list.
    pub fn begin_extract(&mut self, here: bool) {
        if self.root_read_only() {
            return self.extract_error("Administrator browsing is read-only.".into());
        }
        let Some(entry) = self.selected_entry().cloned() else { return self.extract_error("no entry selected".into()) };
        let archive = PathBuf::from(self.current_path_str()).join(&entry.name);
        if !archive_job::can_read(&archive) && Self::archive_format(&archive).is_none() {
            return self.extract_error(format!("unsupported archive format: {}", entry.name));
        }
        // BL1676: the gate refuses unsafe archives; a size-only refusal is confirmed by extracting the same archive again
        let confirmed = self.pending_large_archive.as_deref() == Some(archive.as_path());
        if let Err(e) = crate::sandbox::gate_archive_confirmed(&archive, confirmed) {
            self.pending_large_archive = if e.contains("Extract again to confirm") { Some(archive.clone()) } else { None };
            return self.extract_error(e);
        }
        self.pending_large_archive = None;
        match archive_job::list(&archive, None) {
            Ok(l) => {
                let mut d = ExtractDialog::new(archive, l, None);
                d.here = here;
                self.active_dialog = Some(ActiveDialog::ExtractList(d));
            }
            Err(ListError::Password) => self.active_dialog = Some(ActiveDialog::ExtractPassword(PasswordDialog::new(archive))),
            Err(ListError::Other(e)) => self.extract_error(e),
        }
    }

    /// Extract in the password dialog: a wrong password stays in the dialog; the right one goes on to the file list.
    pub fn extract_password_submit(&mut self) {
        let Some(ActiveDialog::ExtractPassword(p)) = &mut self.active_dialog else { return };
        if !p.can_extract() {
            return;
        }
        match archive_job::list(&p.archive, Some(&p.text)) {
            Ok(l) => {
                let d = ExtractDialog::new(p.archive.clone(), l, Some(p.text.clone()));
                self.active_dialog = Some(ActiveDialog::ExtractList(d));
            }
            Err(ListError::Password) => {
                p.error = Some("That password does not work".into());
            }
            Err(ListError::Other(e)) => self.extract_error(e),
        }
    }

    /// Extract in the list: names that exist ask first; otherwise the job starts.
    pub fn extract_confirm(&mut self) {
        let Some(ActiveDialog::ExtractList(d)) = &self.active_dialog else { return };
        if d.nothing_checked() {
            return;
        }
        let names = archive_job::conflicts(&d.selected_listing(), &d.destination());
        if names.is_empty() {
            let d = d.clone();
            self.start_extract_job(&d, d.plan(Resolution::Rename));
        } else {
            let st = ConflictState { dialog: d.clone(), names, at: 0, apply_all: false, answers: HashMap::new() };
            self.active_dialog = Some(ActiveDialog::ExtractConflict(st));
        }
    }

    /// Skip, Replace or Keep Both in the conflict dialog: for this name, or for all that are left when "Apply to all conflicts" is on.
    pub fn extract_conflict_answer(&mut self, res: Resolution) {
        let Some(ActiveDialog::ExtractConflict(st)) = &mut self.active_dialog else { return };
        let name = st.current().to_string();
        st.answers.insert(name, res);
        st.at += 1;
        if st.apply_all || st.at >= st.names.len() {
            let st = st.clone();
            let mut plan = st.dialog.plan(res);
            plan.per_file = st.answers.clone();
            self.start_extract_job(&st.dialog, plan);
        }
    }

    pub fn extract_conflict_toggle_all(&mut self) {
        if let Some(ActiveDialog::ExtractConflict(st)) = &mut self.active_dialog {
            st.apply_all = !st.apply_all;
        }
    }

    fn start_extract_job(&mut self, d: &ExtractDialog, plan: Plan) {
        self.active_dialog = None;
        if self.archive_run.is_some() {
            return self.extract_error("Another archive is still being made".into());
        }
        let dest = d.destination();
        match archive_job::extract_plan(&d.archive, &dest, d.password.clone(), plan) {
            Ok(job) => {
                let label = d.archive.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.archive_run = Some(crate::archive_ui::ArchiveRun { job, kind: crate::archive_ui::RunKind::Extract, label, started: std::time::Instant::now(), format: None });
            }
            Err(e) => self.extract_error(e),
        }
    }
}

// ---- drawing -----------------------------------------------------------------------------------------------------------------------

fn ink(theme: &Theme, name: &str) -> [u8; 3] {
    theme.token(name).unwrap_or(match name {
        "text_secondary" | "text_muted" => theme.token("mut").unwrap_or(theme.mut_),
        "text_action" => theme.token("accent").unwrap_or(theme.accent),
        "danger" => [220, 80, 80],
        _ => theme.fg,
    })
}

fn text_at(buf: &mut Renderer, font: &mut FontCache, s: &str, x: i32, y: i32, h: i32, c: [u8; 3]) {
    let base = sankasi_toolkit::text::baseline_for_row(font, y, h as u32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, base, s, c);
}

fn contains(r: (i32, i32, i32, i32), p: (i32, i32)) -> bool {
    p.0 >= r.0 && p.0 < r.0 + r.2 && p.1 >= r.1 && p.1 < r.1 + r.3
}

fn shell(buf: &mut Renderer, theme: &Theme, w: u32, h: u32, rect: (i32, i32, i32, i32)) {
    let surface = theme.token("surface").unwrap_or(theme.panel);
    buf.fill_rect_alpha(0, 0, w, h, surface, ((if theme.dark { 0.6f32 } else { 0.5 }) * 255.0) as u8);
    controls::clear();
    sankasi_toolkit::elevation::shadow(buf, theme, 4, rect.0, rect.1, rect.2, rect.3, RADIUS, 1.0);
    aa_round_rect_a(buf, rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32, RADIUS, surface, 1.0);
    controls::add(rect.0, rect.1, rect.2 as u32, rect.3 as u32, Act::ExtInside);
}

fn title(buf: &mut Renderer, theme: &Theme, text: &str, x: i32, y: i32) {
    sankasi_toolkit::text::with_semibold(18.0, |f| text_at(buf, f, text, x, y, 24, ink(theme, "text_primary")));
}

fn button(buf: &mut Renderer, theme: &Theme, rect: (i32, i32, i32, i32), label: &str, style: Style, pointer: (i32, i32), act: Option<Act>) {
    let (x, y, w, h) = rect;
    let mut head = FontCache::for_role(sankasi_toolkit::typography::Role::Headline);
    let lw = head.measure(label).ceil() as i32;
    let colour = match style {
        Style::Ghost(c) => {
            if contains(rect, pointer) {
                aa_round_rect(buf, x as f32, y as f32, w as f32, h as f32, 10.0, theme.token("hover").unwrap_or(theme.hover));
            }
            c
        }
        // BL9045 (files-suite triage): the primary button is the ACCENT fill its white label (accent_fg) is made for; BL5155's grey glass body left a white
        // label on grey (bl2635 Keep Both / Extract). It stays a full capsule, like every control.
        Style::Primary => {
            sankasi_toolkit::controls::draw_button_primary(buf, theme, x, y, w, h);
            theme.token("accent_fg").unwrap_or([255, 255, 255])
        }
        Style::Disabled => {
            sankasi_toolkit::controls::draw_button_disabled(buf, theme, x, y, w, h);
            ink(theme, "text_muted")
        }
    };
    text_at(buf, &mut head, label, x + (w - lw) / 2, y, h, colour);
    if let Some(a) = act {
        controls::add(x, y, w as u32, h as u32, a);
    }
}

#[derive(Clone, Copy)]
enum Style {
    Ghost([u8; 3]),
    Primary,
    Disabled,
}

fn draw_triangle(buf: &mut Renderer, x: i32, y: i32, open: bool, c: [u8; 3]) {
    // 12 x 12: points right when closed, down when open (rotated 90 degrees)
    for i in 0..6 {
        if open {
            buf.fill_rect(x + 1 + i, y + 3 + i, (11 - 2 * i).max(1) as u32, 1, c);
        } else {
            buf.fill_rect(x + 3 + i, y + 1 + i, 1, (11 - 2 * i).max(1) as u32, c);
        }
    }
}

pub fn draw_list(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, d: &ExtractDialog, w: u32, h: u32, pointer: (i32, i32)) {
    let l = list_layout(d, w, h);
    shell(buf, theme, w, h, l.dialog);
    let (dx, dy, _, _) = l.dialog;
    let primary = ink(theme, "text_primary");
    let muted = ink(theme, "text_muted");
    let secondary = ink(theme, "text_secondary");
    let action = ink(theme, "text_action");
    let accent = theme.token("accent").unwrap_or(theme.accent);
    title(buf, theme, "Extract", dx + PAD, dy + PAD);
    let mut cap = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
    let name = d.archive.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name_fit = crate::view::fit_cell_text(&mut cap, &name, LIST_W);
    text_at(buf, &mut cap, &name_fit, dx + PAD, dy + PAD + 24, 18, secondary);
    // the list
    let rows = d.visible();
    let shown = d.rows_shown();
    let (lx, ly, lw, lh) = l.list;
    let border = theme.token("border").unwrap_or(theme.line);
    aa_round_rect(buf, lx as f32 - 1.0, ly as f32 - 1.0, lw as f32 + 2.0, lh as f32 + 2.0, 6.0, border);
    aa_round_rect(buf, lx as f32, ly as f32, lw as f32, lh as f32, 5.0, theme.token("surface").unwrap_or(theme.panel));
    for (k, &ni) in rows.iter().skip(d.scroll).take(shown).enumerate() {
        let n = &d.nodes[ni];
        let (row, tri, bx, tx) = row_rects(&l, n.depth, k);
        if contains(row, pointer) {
            buf.fill_rect_alpha(row.0, row.1, row.2 as u32, row.3 as u32, theme.token("hover").unwrap_or(theme.hover), 120);
        }
        if n.is_dir {
            draw_triangle(buf, tri.0, tri.1 + (ROW_H - TRIANGLE) / 2, d.expanded.contains(&n.path), if contains(tri, pointer) { primary } else { muted });
            controls::add(tri.0, tri.1, tri.2 as u32, tri.3 as u32, Act::ExtOpen(ni));
        }
        let tick = d.tick(ni);
        sankasi_toolkit::controls::draw_checkbox(buf, theme, bx.0, bx.1, tick == Tick::All, false);
        if tick == Tick::Some {
            buf.fill_rect(bx.0 + 4, bx.1 + BOX / 2 - 1, (BOX - 8) as u32, 2, accent);
        }
        controls::add(bx.0 - 2, bx.1 - 4, (BOX + 4) as u32, (BOX + 8) as u32, Act::ExtCheck(ni));
        let size = crate::view::format_size(n.size);
        let sw = cap.measure(&size).ceil() as i32;
        text_at(buf, &mut cap, &size, row.0 + row.2 - 8 - sw, row.1, ROW_H, muted);
        text_at(buf, font, &crate::view::fit_cell_text(font, &n.name, row.0 + row.2 - 8 - sw - 12 - tx), tx, row.1, ROW_H, primary);
    }
    // where it goes
    let dest = d.destination();
    let shown_dest = format!("Extract to {}", dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    let dest_fit = crate::view::fit_cell_text(&mut cap, &shown_dest, LIST_W - 130);
    text_at(buf, &mut cap, &dest_fit, dx + PAD, l.destination_y, 18, secondary);
    let link = if d.here { "Extract in a new folder" } else { "Extract here instead" };
    let lw2 = cap.measure(link).ceil() as i32;
    text_at(buf, &mut cap, link, l.here_link.0 + l.here_link.2 - lw2, l.destination_y, 18, action);
    controls::add(l.here_link.0, l.here_link.1 - 2, l.here_link.2 as u32, 22, Act::ExtHere);
    button(buf, theme, l.cancel, "Cancel", Style::Ghost(secondary), pointer, Some(Act::ExtCancel));
    if d.nothing_checked() {
        button(buf, theme, l.extract, "Extract", Style::Disabled, pointer, None);
    } else {
        button(buf, theme, l.extract, "Extract", Style::Primary, pointer, Some(Act::ExtStart));
    }
}

fn draw_eye(buf: &mut Renderer, rect: (i32, i32, i32, i32), shown: bool, c: [u8; 3]) {
    // an 18 x 18 eye: a lens outline, a pupil, and a slash while the text is hidden
    let (x, y, w, h) = rect;
    let (cx, cy) = (x + w / 2, y + h / 2);
    aa_round_rect(buf, x as f32, (cy - 5) as f32, w as f32, 10.0, 5.0, c);
    aa_round_rect(buf, (x + 2) as f32, (cy - 3) as f32, (w - 4) as f32, 6.0, 3.0, [0, 0, 0]);
    buf.fill_circle(cx, cy, 3, c);
    if !shown {
        for i in 0..w {
            buf.fill_rect(x + i, y + h - 1 - i, 1, 2, c);
        }
    }
}

pub fn draw_password(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, p: &PasswordDialog, w: u32, h: u32, pointer: (i32, i32)) {
    let l = password_layout(w, h);
    shell(buf, theme, w, h, l.dialog);
    let (dx, dy, _, _) = l.dialog;
    let primary = ink(theme, "text_primary");
    let muted = ink(theme, "text_muted");
    let secondary = ink(theme, "text_secondary");
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let _border = theme.token("border").unwrap_or(theme.line);
    title(buf, theme, "Enter Password", dx + PAD, dy + PAD);
    let mut cap = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
    text_at(buf, &mut cap, "Password", dx + PAD, l.label_y, 16, secondary);
    let (fx, fy, fw, fh) = l.field;
    let fill = theme.token("input").unwrap_or(theme.bg);
    aa_round_rect(buf, fx as f32, fy as f32, fw as f32, fh as f32, 10.0, if p.error.is_some() { ink(theme, "danger") } else { accent });
    aa_round_rect(buf, fx as f32 + 1.0, fy as f32 + 1.0, fw as f32 - 2.0, fh as f32 - 2.0, 9.0, fill);
    sankasi_toolkit::controls::draw_focus_ring_for(buf, theme, fx, fy, fw, fh, "field");
    let mut mono = FontCache::for_role(sankasi_toolkit::typography::Role::Mono);
    let shown = if p.visible { p.text.clone() } else { "\u{2022}".repeat(p.text.chars().count()) };
    let max_w = fw - 20 - EYE - 12;
    let mut clip = shown.clone();
    while mono.measure(&clip).ceil() as i32 > max_w && clip.chars().count() > 1 {
        clip.remove(0);
    }
    text_at(buf, &mut mono, &clip, fx + 10, fy, fh, primary);
    let caret = fx + 10 + mono.measure(&clip).ceil() as i32;
    buf.fill_rect(caret, fy + 6, 1, (fh - 12) as u32, primary);
    draw_eye(buf, l.eye, p.visible, if contains(l.eye_hit, pointer) { primary } else { muted });
    controls::add(l.eye_hit.0, l.eye_hit.1, l.eye_hit.2 as u32, l.eye_hit.3 as u32, Act::PwEye);
    if let Some(e) = &p.error {
        text_at(buf, &mut cap, e, fx, l.error_y, 16, ink(theme, "danger"));
    }
    button(buf, theme, l.cancel, "Cancel", Style::Ghost(secondary), pointer, Some(Act::ExtCancel));
    if p.can_extract() {
        button(buf, theme, l.extract, "Extract", Style::Primary, pointer, Some(Act::PwSubmit));
    } else {
        button(buf, theme, l.extract, "Extract", Style::Disabled, pointer, None);
    }
    let _ = font;
}

pub fn draw_conflict(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, st: &ConflictState, w: u32, h: u32, pointer: (i32, i32)) {
    let l = conflict_layout(w, h);
    shell(buf, theme, w, h, l.dialog);
    let (dx, dy, _, _) = l.dialog;
    let primary = ink(theme, "text_primary");
    let muted = ink(theme, "text_muted");
    let secondary = ink(theme, "text_secondary");
    title(buf, theme, "File Already Exists", dx + PAD, dy + PAD);
    let name = st.current().to_string();
    let base = name.rsplit('/').next().unwrap_or(&name).to_string();
    let line = format!("The file \u{201c}{base}\u{201d} already exists in this location.");
    text_at(buf, font, &crate::view::fit_cell_text(font, &line, CONFLICT_W - 2 * PAD), dx + PAD, l.body_y, 20, primary);
    // two columns: what is there, and what is in the archive
    let mut cap = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
    let existing = st.dialog.destination().join(&name);
    let (esize, edate) = match std::fs::metadata(&existing) {
        Ok(m) => (crate::view::format_size(m.len()), crate::dialogs::iso8601(m.modified().ok())),
        Err(_) => (String::new(), String::new()),
    };
    let nsize = st.dialog.nodes.iter().find(|n| n.path == name).map(|n| crate::view::format_size(n.size)).unwrap_or_default();
    let (c1, c2) = (dx + PAD, dx + CONFLICT_W / 2 + 10);
    for (x, head, lines) in [(c1, "Existing file", [esize, edate]), (c2, "New file (in the archive)", [nsize, "-".to_string()])] {
        text_at(buf, &mut cap, head, x, l.columns_y, 16, secondary);
        for (i, t) in lines.iter().enumerate() {
            let fit = crate::view::fit_cell_text(&mut cap, t, CONFLICT_W / 2 - 30);
            text_at(buf, &mut cap, &fit, x, l.columns_y + 20 + i as i32 * 18, 16, muted);
        }
    }
    button(buf, theme, l.skip, "Skip", Style::Ghost(ink(theme, "text_action")), pointer, Some(Act::ConfSkip));
    button(buf, theme, l.replace, "Replace", Style::Ghost(ink(theme, "danger")), pointer, Some(Act::ConfReplace));
    button(buf, theme, l.keep, "Keep Both", Style::Primary, pointer, Some(Act::ConfKeep));
    let (ax, ay, aw, ah) = l.apply_all;
    sankasi_toolkit::controls::draw_checkbox(buf, theme, ax, ay, st.apply_all, false);
    text_at(buf, &mut cap, "Apply to all conflicts", ax + BOX + 8, ay, ah, secondary);
    controls::add(ax - 2, ay - 4, aw as u32, (ah + 8) as u32, Act::ConfAll);
}

/// The file the dialogs are about (for tests and the screen reader).
pub fn archive_of(d: &ActiveDialog) -> Option<&Path> {
    match d {
        ActiveDialog::ExtractList(d) => Some(&d.archive),
        ActiveDialog::ExtractPassword(p) => Some(&p.archive),
        ActiveDialog::ExtractConflict(c) => Some(&c.dialog.archive),
        _ => None,
    }
}

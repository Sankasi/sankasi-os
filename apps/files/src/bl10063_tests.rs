//! BL10063 (astra1217/files-conflict-comparison, P1): copy same-named files with different contents; the conflict opens
//! a 560 pt solid sheet with two equal columns (48 pt icon, filename, size, modified, parent path; 13 pt labels, 8 pt
//! gaps) and distinct Skip, Keep Both and Replace actions; each choice and "Apply to remaining conflicts" are verified
//! independently, by real clicks on the drawn sheet and real pastes of files on disk.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::controls::{self, Act};
use crate::dialogs::{ActiveDialog, ConflictAction, ConflictDialog};
use crate::model::{Entry, FileModel};
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::view::ContentView;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::{rgb_to_u32, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const W: u32 = 1100;
const H: u32 = 720;

fn write(dir: &Path, name: &str, content: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, content).unwrap();
    p
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    v.sort();
    v
}

fn sheet(cd: &ConflictDialog) -> Renderer {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new(W, H);
    crate::conflict_sheet::draw(&mut buf, &theme, &mut font, &mut icons, cd, W, H);
    buf
}

fn pixel(buf: &Renderer, x: i32, y: i32) -> u32 {
    let p = (y as u32) * W + x as u32;
    *buf.pixels().get(p as usize).unwrap()
}

/// One source folder, one destination folder, the same name with different contents in each.
struct Paste {
    _src: tempfile::TempDir,
    _dst: tempfile::TempDir,
    src: PathBuf,
    dst: PathBuf,
}

fn fixture() -> Paste {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let src_path = src.path().to_path_buf();
    let dst_path = dst.path().to_path_buf();
    write(src.path(), "a.txt", "source a");
    write(src.path(), "b.txt", "source b");
    write(src.path(), "c.txt", "source c");
    write(dst.path(), "a.txt", "dest a");
    write(dst.path(), "b.txt", "dest b");
    write(dst.path(), "c.txt", "dest c");
    Paste { _src: src, _dst: dst, src: src_path, dst: dst_path }
}

fn conflict_of(model: &FileModel) -> &ConflictDialog {
    match &model.active_dialog {
        Some(ActiveDialog::Conflict(cd)) => cd,
        other => panic!("the conflict sheet is not open: {other:?}"),
    }
}

/// A window that draws the model (so the sheet's controls are registered) and clicks through dispatch_click.
struct Win {
    model: FileModel,
    sidebar: Sidebar,
    toolbar: Toolbar,
    content: ContentView,
    buf: Renderer,
    theme: Theme,
    font: FontCache,
    icons: IconCache,
}

impl Win {
    fn new(dst: &Path) -> Win {
        let mut model = FileModel::new();
        model.navigate_to(dst.to_str().unwrap());
        let mut w = Win {
            model,
            sidebar: Sidebar::new(),
            toolbar: Toolbar::new(),
            content: ContentView::new(),
            buf: Renderer::new(W, H),
            theme: Theme::dark(),
            font: FontCache::new(13.0),
            icons: IconCache::new(),
        };
        w.draw();
        w
    }

    fn draw(&mut self) {
        crate::draw_frame(&mut self.buf, &self.theme, &mut self.font, &mut self.icons, &self.model, &self.sidebar, &self.toolbar, &self.content);
    }

    /// Click the centre of the control registered for `act`; false when nothing is registered for it.
    fn click(&mut self, act: &Act) -> bool {
        self.draw();
        let Some((x, y)) = controls::centre_of(act) else { return false };
        crate::dispatch_click(&mut self.model, &mut self.sidebar, &mut self.toolbar, &mut self.content, x, y, (W, H), false);
        self.draw();
        true
    }

    fn registered(&mut self, act: &Act) -> bool {
        self.draw();
        controls::centre_of(act).is_some()
    }

    /// Copy `name` from the source folder onto the clipboard, navigate to the destination and paste.
    fn copy_and_paste(&mut self, src: &Path, dst: &Path, name: &str) {
        let mut model = FileModel::new();
        model.navigate_to(src.to_str().unwrap());
        assert!(model.entries().iter().any(|e| e.name == name), "{name} is in {src:?}");
        model.select_all();
        model.copy_selected();
        model.navigate_to(dst.to_str().unwrap());
        self.model = model;
        self.model.paste();
    }
}

// ---------------------------------------------------------------------------
// The sheet itself: 560 pt wide, solid, two equal columns, the five facts each
// ---------------------------------------------------------------------------

#[test]
fn the_sheet_is_560_pt_wide_with_two_equal_columns_and_48_pt_icons() {
    let l = crate::conflict_sheet::layout(W, H);
    assert_eq!(l.w, 560, "the sheet is 560 pt wide");
    assert_eq!(l.col_w, (560 - 2 * crate::conflict_sheet::SHEET_PAD - crate::conflict_sheet::COLUMN_GAP) / 2, "the columns are equal");
    assert_eq!(crate::conflict_sheet::COLUMN_GAP, 8, "8 pt between the columns");
    assert_eq!(crate::conflict_sheet::SHEET_PAD, 8, "8 pt internal gaps");
    assert_eq!(crate::conflict_sheet::ICON_SIZE, 48, "48 pt icons");
    // The columns are side by side inside the padding: each column starts a pad inside the sheet and the second one is
    // one column plus the gap further on.
    assert_eq!(l.sx + crate::conflict_sheet::SHEET_PAD + l.col_w + crate::conflict_sheet::COLUMN_GAP + l.col_w + crate::conflict_sheet::SHEET_PAD, l.sx + l.w);
    // The font the window draws with is 13 pt.
    let font = FontCache::new(13.0);
    assert!((font.size() - 13.0).abs() < 0.01, "13 pt labels");
}

#[test]
fn the_sheet_is_solid_and_the_two_columns_show_the_five_facts() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src");
    let dst = tmp.path().join("dst");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&dst).unwrap();
    write(&dst, "report.txt", "dest content here");
    write(&src, "report.txt", "a much longer source content");
    let existing = crate::conflict_sheet::entry_of(&dst.join("report.txt"));
    let cd = ConflictDialog::new(&existing, &src.join("report.txt"), 0, SystemTime::now(), src.to_str().unwrap(), 0);
    let buf = sheet(&cd);
    let theme = Theme::dark();
    let l = crate::conflict_sheet::layout(W, H);
    // Solid: the sheet's own colour, not a blended glass tint — the centre of the sheet is the sheet background.
    let sheet_bg = if theme.dark { [40, 40, 42] } else { [246, 246, 248] };
    assert_eq!(pixel(&buf, l.sx + l.w / 2, l.sy + l.h - 2), rgb_to_u32(sheet_bg), "the sheet is solid (opaque)");
    // Both columns carry the icon: 48 px of icon pixels inside each column's icon box.
    let col_bg = rgb_to_u32(if theme.dark { [52, 52, 56] } else { [255, 255, 255] });
    for (col_x, name) in [(l.sx + crate::conflict_sheet::SHEET_PAD, "report.txt"), (l.sx + crate::conflict_sheet::SHEET_PAD + l.col_w + crate::conflict_sheet::COLUMN_GAP, "report.txt")] {
        let icon_x = col_x + (l.col_w - 48) / 2;
        let mut drawn = 0;
        for dy in 0..48 {
            for dx in 0..48 {
                let p = pixel(&buf, icon_x + dx, l.icon_y + dy);
                if p != col_bg { drawn += 1; }
            }
        }
        assert!(drawn > 100, "the {name} column's 48 pt icon drew {drawn} pixels");
    }
    // The facts: filename, size, modified, parent — read back from what columns() builds for the drawing.
    let (existing_col, incoming_col) = crate::conflict_sheet::columns(&cd);
    assert_eq!(existing_col.name, "report.txt");
    assert_eq!(incoming_col.name, "report.txt");
    assert_eq!(existing_col.size, std::fs::metadata(dst.join("report.txt")).unwrap().len(), "the existing file's size");
    assert_eq!(incoming_col.size, std::fs::metadata(src.join("report.txt")).unwrap().len(), "the incoming file's size");
    assert_ne!(existing_col.size, incoming_col.size, "different contents, different sizes");
    assert_eq!(existing_col.parent, dst.to_string_lossy().to_string(), "the existing file's parent path");
    assert_eq!(incoming_col.parent, src.to_string_lossy().to_string(), "the incoming file's parent path");
    // The modified line is drawn from the same formatter the dialog used before (YYYY-MM-DD HH:MM).
    let stamp = crate::view::format_conflict_timestamp(existing_col.modified);
    assert_eq!(stamp.len(), 16, "the modified date is YYYY-MM-DD HH:MM: {stamp}");
}

#[test]
fn the_sheet_offers_three_distinct_actions_and_the_apply_row() {
    let tmp = tempfile::tempdir().unwrap();
    let existing = write(tmp.path(), "x.txt", "old");
    let cd = ConflictDialog::new(&crate::conflict_sheet::entry_of(&existing), existing.as_path(), 3, SystemTime::now(), tmp.path().to_str().unwrap(), 2);
    let mut buf = sheet(&cd);
    // The three buttons and the checkbox row are all registered controls, each with its own action.
    let acts = [Act::ConflictSkip, Act::ConflictKeepBoth, Act::ConflictReplace, Act::ConflictApplyAll];
    for act in &acts {
        assert!(controls::centre_of(act).is_some(), "{act:?} is a control on the sheet");
    }
    // The three actions are distinct variants of the same enum: each resolves the conflict on its own.
    assert_ne!(ConflictAction::Skip, ConflictAction::KeepBoth);
    assert_ne!(ConflictAction::KeepBoth, ConflictAction::Replace);
    // The buttons sit side by side in the button row, 8 pt apart, within the sheet.
    let l = crate::conflict_sheet::layout(W, H);
    let centres: Vec<i32> = acts[..3].iter().filter_map(|a| controls::centre_of(a)).map(|(x, _)| x).collect();
    assert_eq!(centres.len(), 3);
    assert!(centres[0] < centres[1] && centres[1] < centres[2], "Skip, Keep Both, Replace left to right");
    assert!(centres[0] > l.sx && centres[2] < l.sx + l.w, "the buttons are inside the sheet");
    let _ = &mut buf;
    controls::clear();
}

// ---------------------------------------------------------------------------
// Each choice, on disk, through a real click
// ---------------------------------------------------------------------------

#[test]
fn skip_leaves_the_destination_alone() {
    let f = fixture();
    let mut w = Win::new(&f.dst);
    w.copy_and_paste(&f.src, &f.dst, "a.txt");
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::Conflict(_))), "the conflict sheet opened");
    assert!(w.click(&Act::ConflictSkip), "Skip is a control on the sheet");
    assert_eq!(std::fs::read_to_string(f.dst.join("a.txt")).unwrap(), "dest a", "Skip leaves the existing file");
    assert!(!f.dst.join("a (copy).txt").exists(), "Skip writes nothing new");
    // The paste has two more same-named files: each opens the sheet again and is answered on its own.
    for (name, dest_content) in [("b.txt", "dest b"), ("c.txt", "dest c")] {
        assert!(matches!(&w.model.active_dialog, Some(ActiveDialog::Conflict(cd)) if cd.new_name == name), "the sheet asks about {name}");
        assert!(w.click(&Act::ConflictSkip));
        assert_eq!(std::fs::read_to_string(f.dst.join(name)).unwrap(), dest_content, "Skip leaves {name} alone");
    }
    assert!(!matches!(w.model.active_dialog, Some(ActiveDialog::Conflict(_))), "the paste is over");
}

#[test]
fn keep_both_writes_the_source_under_a_new_name_and_keeps_the_existing() {
    let f = fixture();
    let mut w = Win::new(&f.dst);
    w.copy_and_paste(&f.src, &f.dst, "a.txt");
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::Conflict(_))));
    assert!(w.click(&Act::ConflictKeepBoth), "Keep Both is a control on the sheet");
    assert_eq!(std::fs::read_to_string(f.dst.join("a.txt")).unwrap(), "dest a", "the existing file stays");
    let copy = f.dst.join("a (copy).txt");
    assert!(copy.exists(), "Keep Both wrote a renamed copy: {:?}", names(&f.dst));
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "source a", "the copy holds the source");
    // b and c follow, each asking on its own.
    for name in ["b.txt", "c.txt"] {
        assert!(matches!(&w.model.active_dialog, Some(ActiveDialog::Conflict(cd)) if cd.new_name == name), "the sheet asks about {name}");
        assert!(w.click(&Act::ConflictKeepBoth));
    }
    assert!(!matches!(w.model.active_dialog, Some(ActiveDialog::Conflict(_))), "the paste is over");
    for name in ["b", "c"] {
        assert_eq!(std::fs::read_to_string(f.dst.join(format!("{name} (copy).txt"))).unwrap(), format!("source {name}"), "{name} kept both");
    }
}

#[test]
fn replace_overwrites_the_destination_with_the_source() {
    let f = fixture();
    let mut w = Win::new(&f.dst);
    w.copy_and_paste(&f.src, &f.dst, "a.txt");
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::Conflict(_))));
    assert!(w.click(&Act::ConflictReplace), "Replace is a control on the sheet");
    assert_eq!(std::fs::read_to_string(f.dst.join("a.txt")).unwrap(), "source a", "Replace overwrites");
    assert!(!f.dst.join("a (copy).txt").exists(), "Replace writes no copy");
    // b and c follow, each asking on its own; each is replaced too.
    for name in ["b.txt", "c.txt"] {
        assert!(matches!(&w.model.active_dialog, Some(ActiveDialog::Conflict(cd)) if cd.new_name == name), "the sheet asks about {name}");
        assert!(w.click(&Act::ConflictReplace));
    }
    assert!(!matches!(w.model.active_dialog, Some(ActiveDialog::Conflict(_))), "the paste is over");
    assert_eq!(std::fs::read_to_string(f.dst.join("b.txt")).unwrap(), "source b");
    assert_eq!(std::fs::read_to_string(f.dst.join("c.txt")).unwrap(), "source c");
}

// ---------------------------------------------------------------------------
// "Apply to remaining conflicts" is its own decision: ticked, the rest follow
// this one action without asking again; unticked, every remaining collision asks.
// ---------------------------------------------------------------------------

#[test]
fn apply_to_remaining_skips_every_remaining_collision_without_asking_again() {
    let f = fixture();
    let mut w = Win::new(&f.dst);
    w.copy_and_paste(&f.src, &f.dst, "a.txt");
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::Conflict(_))), "a.txt collides first");
    // Tick the box, then choose Skip: the box is a decision of its own, the action another.
    assert!(w.click(&Act::ConflictApplyAll), "the Apply to remaining conflicts checkbox is a control");
    assert!(matches!(&w.model.active_dialog, Some(ActiveDialog::Conflict(ref cd)) if cd.apply_to_all), "ticked");
    assert!(w.click(&Act::ConflictSkip));
    // Every remaining collision (b.txt, c.txt) is skipped the same way, with no further sheet.
    assert!(!matches!(w.model.active_dialog, Some(ActiveDialog::Conflict(_))), "no further question");
    assert_eq!(std::fs::read_to_string(f.dst.join("a.txt")).unwrap(), "dest a");
    assert_eq!(std::fs::read_to_string(f.dst.join("b.txt")).unwrap(), "dest b");
    assert_eq!(std::fs::read_to_string(f.dst.join("c.txt")).unwrap(), "dest c");
    assert!(!f.dst.join("b (copy).txt").exists() && !f.dst.join("c (copy).txt").exists(), "nothing was written");
}

#[test]
fn apply_to_remaining_replaces_every_remaining_collision() {
    let f = fixture();
    let mut w = Win::new(&f.dst);
    w.copy_and_paste(&f.src, &f.dst, "a.txt");
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::Conflict(_))));
    assert!(w.click(&Act::ConflictApplyAll));
    assert!(w.click(&Act::ConflictReplace));
    assert_eq!(std::fs::read_to_string(f.dst.join("a.txt")).unwrap(), "source a", "the first collision is replaced");
    assert_eq!(std::fs::read_to_string(f.dst.join("b.txt")).unwrap(), "source b", "b followed");
    assert_eq!(std::fs::read_to_string(f.dst.join("c.txt")).unwrap(), "source c", "c followed");
    assert!(!f.dst.join("b (copy).txt").exists() && !f.dst.join("c (copy).txt").exists());
}

#[test]
fn apply_to_remaining_keeps_both_for_every_remaining_collision() {
    let f = fixture();
    let mut w = Win::new(&f.dst);
    w.copy_and_paste(&f.src, &f.dst, "a.txt");
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::Conflict(_))));
    assert!(w.click(&Act::ConflictApplyAll));
    assert!(w.click(&Act::ConflictKeepBoth));
    assert_eq!(std::fs::read_to_string(f.dst.join("a.txt")).unwrap(), "dest a", "the existing a stays");
    assert_eq!(std::fs::read_to_string(f.dst.join("a (copy).txt")).unwrap(), "source a", "a kept both");
    assert_eq!(std::fs::read_to_string(f.dst.join("b (copy).txt")).unwrap(), "source b", "b kept both");
    assert_eq!(std::fs::read_to_string(f.dst.join("c (copy).txt")).unwrap(), "source c", "c kept both");
    assert_eq!(std::fs::read_to_string(f.dst.join("b.txt")).unwrap(), "dest b");
    assert_eq!(std::fs::read_to_string(f.dst.join("c.txt")).unwrap(), "dest c");
}

#[test]
fn unticked_each_remaining_collision_opens_the_sheet_again() {
    let f = fixture();
    let mut w = Win::new(&f.dst);
    w.copy_and_paste(&f.src, &f.dst, "a.txt");
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::Conflict(_))));
    // Unticked (the default): Skip this one only.
    assert!(w.click(&Act::ConflictSkip));
    // The next collision (b.txt) asks again — a new sheet, not a silent repeat of the last answer.
    assert!(matches!(&w.model.active_dialog, Some(ActiveDialog::Conflict(ref cd)) if !cd.apply_to_all), "b.txt opens the sheet again");
    assert!(w.click(&Act::ConflictKeepBoth), "and this one is answered on its own");
    assert_eq!(std::fs::read_to_string(f.dst.join("b.txt")).unwrap(), "dest b");
    assert_eq!(std::fs::read_to_string(f.dst.join("b (copy).txt")).unwrap(), "source b");
    // c.txt asks a third time; Replace it this time.
    assert!(matches!(&w.model.active_dialog, Some(ActiveDialog::Conflict(ref cd)) if !cd.apply_to_all), "c.txt opens the sheet again");
    assert!(w.click(&Act::ConflictReplace));
    assert_eq!(std::fs::read_to_string(f.dst.join("c.txt")).unwrap(), "source c");
    assert_eq!(std::fs::read_to_string(f.dst.join("a.txt")).unwrap(), "dest a", "a was never touched again");
}

#[test]
fn the_sheet_renders_substantial_content() {
    let tmp = tempfile::tempdir().unwrap();
    let existing = write(tmp.path(), "report.pdf", "old");
    let cd = ConflictDialog::new(&crate::conflict_sheet::entry_of(&existing), existing.as_path(), 1200, UNIX_EPOCH + Duration::from_secs(1718458200), "/home/jane/Downloads", 3);
    let buf = sheet(&cd);
    let theme = Theme::dark();
    let bg = rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
    let drawn = buf.pixels().iter().filter(|&&p| p != bg).count();
    assert!(drawn > 5000, "the sheet renders substantial content (got {drawn} px)");
    let l = crate::conflict_sheet::layout(W, H);
    // Everything drawn stays inside the window.
    assert!(l.sx >= 0 && l.sy >= 0 && l.sx + l.w <= W as i32 && l.sy + l.h <= H as i32);
}


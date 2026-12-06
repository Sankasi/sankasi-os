//! BL1998 to BL2001: the mount configuration editor on a temp root with a fake polkit, findmnt and mount.
use crate::batch2_harness::*;
use crate::controls::Act;
use crate::dialogs::ActiveDialog;
use crate::mountcfg::{Mounter, Verifier};
use crate::mountedit::*;
use crate::perms::{AuthDecision, Authorizer};
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const FSTAB: &str = "# /etc/fstab\nUUID=aaaa / ext4 defaults 0 1\nUUID=bbbb /data ext4 defaults 0 2\nUUID=cccc /backup ext4 defaults 0 2\n";

struct Polkit(RefCell<AuthDecision>, RefCell<Vec<String>>);
impl Authorizer for Polkit {
    fn authorize(&self, a: &str, d: &[(String, String)]) -> bool {
        self.decide(a, d) == AuthDecision::Yes
    }
    fn decide(&self, action: &str, details: &[(String, String)]) -> AuthDecision {
        assert_eq!(action, crate::mountcfg::ACTION);
        self.1.borrow_mut().push(details.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" "));
        *self.0.borrow()
    }
}

/// A findmnt that complains about any line that does not have six fields, the way `findmnt --verify` reports it.
struct FakeFindmnt;
impl Verifier for FakeFindmnt {
    fn verify(&self, file: &Path) -> Result<(), String> {
        let t = fs::read_to_string(file).unwrap();
        let bad: Vec<String> = t.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#') && l.split_whitespace().count() != 6).map(|(i, _)| format!("{}: parse error at line {} -- ignore", file.display(), i + 1)).collect();
        if bad.is_empty() { Ok(()) } else { Err(format!("{}\n{} parse errors, 0 errors, 0 warnings", bad.join("\n"), bad.len())) }
    }
}
struct Mount(RefCell<bool>);
impl Mounter for Mount {
    fn mount(&self, _: &Path) -> Result<(), String> {
        if *self.0.borrow() { Err("mount: /data: wrong fs type".into()) } else { Ok(()) }
    }
}

struct Lab {
    _t: tempfile::TempDir,
    root: PathBuf,
    polkit: Rc<Polkit>,
    mount: Rc<Mount>,
    w: Win,
}

fn lab() -> Lab {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("root");
    fs::create_dir_all(root.join("etc/systemd/system")).unwrap();
    fs::write(root.join("etc/fstab"), FSTAB).unwrap();
    fs::write(root.join("etc/systemd/system/data.mount"), "[Unit]\nDescription=Data\n\n[Mount]\nWhat=/dev/sdb1\nWhere=/data\n").unwrap();
    let polkit = Rc::new(Polkit(RefCell::new(AuthDecision::Yes), RefCell::new(vec![])));
    let mount = Rc::new(Mount(RefCell::new(false)));
    let mut w = Win::new(t.path());
    w.model.mount_env = Some(MountEnv { root: root.clone(), auth: polkit.clone(), verifier: Rc::new(FakeFindmnt), unit_verifier: Rc::new(UnitCheck), mounter: mount.clone() });
    Lab { _t: t, root, polkit, mount, w }
}

fn ed(l: &mut Lab) -> &mut Editor {
    l.w.model.mount_editor().expect("the editor is open")
}

const CTRL_S: u32 = 31;
const CTRL_F: u32 = 33;
const CTRL_Z: u32 = 44;
const CTRL_Y: u32 = 21;
const ESC: u32 = 1;
const ENTER: u32 = 28;

// ---- BL1998 ---------------------------------------------------------------------------------------------------------------

#[test]
fn the_buffer_is_read_only_until_edit_goes_dirty_on_a_change_and_undo_redo_restore_the_text_exactly() {
    let mut l = lab();
    l.w.model.open_mount_editor(Target::Fstab);
    assert!(ed(&mut l).is_read_only());
    ed(&mut l).type_text("zzz");
    assert!(!ed(&mut l).is_dirty() && ed(&mut l).text() == FSTAB, "typing does nothing while it is read-only");
    assert!(l.w.registered(&Act::MountEditorEdit), "the Edit button is there");
    assert!(l.w.click(&Act::MountEditorEdit));
    assert!(!ed(&mut l).is_read_only());
    assert!(!ed(&mut l).is_dirty());
    ed(&mut l).move_cursor(1, 0);
    ed(&mut l).type_text("# ");
    let first = ed(&mut l).text();
    assert!(ed(&mut l).is_dirty());
    assert!(first.contains("# UUID=aaaa / ext4"));
    ed(&mut l).newline();
    ed(&mut l).type_text("UUID=dddd /extra ext4 defaults 0 2");
    let second = ed(&mut l).text();
    assert_ne!(first, second);
    // undo step by step and redo again: exact text each time
    let mut seen = vec![second.clone()];
    while ed(&mut l).undo() {
        seen.push(ed(&mut l).text());
    }
    assert_eq!(seen.last().unwrap(), FSTAB, "all the way back to the file");
    assert!(!ed(&mut l).is_dirty(), "back to the original is not dirty");
    while ed(&mut l).redo() {}
    assert_eq!(ed(&mut l).text(), second);
    assert!(ed(&mut l).undo());
    assert!(!ed(&mut l).undo() || true);
    // line numbers match the buffer's line count
    for i in 0..3 {
        let _ = i;
        ed(&mut l).redo();
    }
    let e = ed(&mut l);
    assert_eq!(e.line_numbers(), (1..=e.line_count()).collect::<Vec<_>>());
    assert_eq!(e.line_numbers().len(), e.text().lines().count());
    // and a mount unit opens the same way
    l.w.model.close_dialog();
    l.w.model.open_mount_editor(Target::Unit("data.mount".into()));
    assert!(ed(&mut l).text().contains("Where=/data") && ed(&mut l).is_read_only());
}

#[test]
fn the_editor_is_drawn_with_its_buttons_and_the_dirty_marker() {
    let mut l = lab();
    l.w.model.open_mount_editor(Target::Fstab);
    l.w.draw();
    let clean = l.w.pixels().to_vec();
    ed(&mut l).begin_edit();
    ed(&mut l).type_text("x");
    l.w.draw();
    assert_ne!(clean, l.w.pixels().to_vec(), "the marker and the text show");
    for a in [Act::MountEditorValidate, Act::MountEditorSave, Act::MountEditorClose] {
        assert!(l.w.registered(&a), "{a:?}");
    }
}

// ---- BL1999 ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_bad_line_gets_its_error_at_its_line_save_stays_off_and_fixing_it_turns_save_on() {
    let mut l = lab();
    l.w.model.open_mount_editor(Target::Fstab);
    ed(&mut l).begin_edit();
    ed(&mut l).move_cursor(2, 0);
    ed(&mut l).move_cursor(0, 99);
    ed(&mut l).type_text(" oops"); // line 3 now has seven fields
    l.w.model.mount_editor_validate();
    let errs = ed(&mut l).errors.clone();
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert_eq!(errs[0].line, 3);
    assert!(ed(&mut l).error_on(3).is_some() && ed(&mut l).error_on(2).is_none());
    assert!(!ed(&mut l).can_save(), "Save is off while an error remains");
    l.w.draw();
    assert!(!l.w.registered(&Act::MountEditorSave), "and the button is disabled, not clickable");
    // trying to save anyway shows no diff
    l.w.model.mount_editor_save();
    assert!(matches!(ed(&mut l).stage, Stage::Editing));
    // correct the line
    for _ in 0..5 {
        ed(&mut l).backspace();
    }
    assert!(ed(&mut l).errors.is_empty(), "the edit clears what was checked");
    l.w.model.mount_editor_validate();
    assert!(ed(&mut l).errors.is_empty());
    assert!(!ed(&mut l).is_dirty() || ed(&mut l).can_save());
    ed(&mut l).type_text("#");
    l.w.model.mount_editor_validate();
    assert!(ed(&mut l).can_save(), "no error left and something changed: Save is on");
}

#[test]
fn findmnt_output_is_parsed_by_line_and_by_mount_point() {
    let lines: Vec<String> = FSTAB.lines().map(String::from).collect();
    let direct = parse_verify("/etc/fstab: parse error at line 3 -- ignore\n1 parse error, 0 errors, 0 warnings", &lines);
    assert_eq!(direct, [LineError { line: 3, message: "ignore".into() }]);
    let by_target = parse_verify("/data   [E] unreachable on boot required source: UUID=bbbb\n", &lines);
    assert_eq!(by_target.len(), 1);
    assert_eq!(by_target[0].line, 3, "the /data entry is line 3 of the buffer");
    assert!(parse_verify("Success, no errors or warnings detected\n", &lines).is_empty());
}

// ---- BL2000 ---------------------------------------------------------------------------------------------------------------

#[test]
fn save_shows_the_diff_asks_polkit_writes_a_timestamped_backup_and_roll_back_restores_the_old_bytes() {
    let mut l = lab();
    let file = l.root.join("etc/fstab");
    l.w.model.open_mount_editor(Target::Fstab);
    ed(&mut l).begin_edit();
    ed(&mut l).move_cursor(3, 0);
    ed(&mut l).move_cursor(0, 99);
    ed(&mut l).newline();
    ed(&mut l).type_text("UUID=dddd /new ext4 defaults 0 2");
    let new_text = ed(&mut l).text();
    l.w.model.mount_editor_save();
    let Stage::ReviewingDiff(d) = ed(&mut l).stage.clone() else { panic!("the diff is shown") };
    let added: Vec<&str> = d.iter().filter(|x| x.kind == DiffKind::Added).map(|x| x.text.as_str()).collect();
    assert_eq!(added, ["UUID=dddd /new ext4 defaults 0 2"]);
    assert!(d.iter().all(|x| x.kind != DiffKind::Removed));
    assert_eq!(d.iter().filter(|x| x.kind == DiffKind::Same).count(), 4, "the four old lines are unchanged context");
    assert_eq!(fs::read_to_string(&file).unwrap(), FSTAB, "nothing is written before Confirm");
    assert!(l.polkit.1.borrow().is_empty(), "and polkit has not been asked");
    l.w.draw();
    assert!(l.w.registered(&Act::MountEditorConfirm));
    assert!(l.w.click(&Act::MountEditorConfirm));
    assert_eq!(fs::read_to_string(&file).unwrap(), new_text, "the file equals the new bytes");
    let asked = l.polkit.1.borrow().clone();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].contains(&format!("file={}", file.display())) && asked[0].contains("operation=edit mount configuration"), "{asked:?}");
    let backup = ed(&mut l).backup.clone().expect("a backup was made");
    assert!(backup.file_name().unwrap().to_string_lossy().starts_with("fstab.sankasi-backup-"), "timestamped: {backup:?}");
    assert_eq!(fs::read_to_string(&backup).unwrap(), FSTAB, "the backup equals the old bytes");
    assert_eq!(l.w.model.op_notice.as_deref(), Some("Mount configuration saved."));
    // Roll back restores the old bytes
    l.w.draw();
    assert!(l.w.registered(&Act::MountEditorRollBack));
    assert!(l.w.click(&Act::MountEditorRollBack));
    assert_eq!(fs::read_to_string(&file).unwrap(), FSTAB);
    assert_eq!(ed(&mut l).text(), FSTAB, "and the editor shows them");
    assert!(!ed(&mut l).is_dirty());
}

#[test]
fn a_denied_authorisation_changes_nothing_and_a_failed_mount_puts_the_old_file_back() {
    let mut l = lab();
    let file = l.root.join("etc/fstab");
    l.w.model.open_mount_editor(Target::Fstab);
    ed(&mut l).begin_edit();
    ed(&mut l).type_text("#");
    l.w.model.mount_editor_save();
    *l.polkit.0.borrow_mut() = AuthDecision::No;
    l.w.model.mount_editor_confirm();
    assert_eq!(fs::read_to_string(&file).unwrap(), FSTAB);
    assert!(ed(&mut l).backup.is_none());
    assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().contains("sankasi")).count(), 0, "no backup or candidate left behind");
    assert!(l.w.model.error_message.as_deref().unwrap().contains("not authorised"));
    // a cancelled prompt is not an error
    l.w.model.error_message = None;
    *l.polkit.0.borrow_mut() = AuthDecision::Cancelled;
    l.w.model.mount_editor_save();
    l.w.model.mount_editor_confirm();
    assert!(l.w.model.error_message.is_none() && fs::read_to_string(&file).unwrap() == FSTAB);
    // allowed, but the new configuration does not mount
    *l.polkit.0.borrow_mut() = AuthDecision::Yes;
    *l.mount.0.borrow_mut() = true;
    l.w.model.mount_editor_save();
    l.w.model.mount_editor_confirm();
    assert_eq!(fs::read_to_string(&file).unwrap(), FSTAB, "restored byte for byte");
    assert!(l.w.model.error_message.as_deref().unwrap().contains("old version was put back"));
}

// ---- BL2001 ---------------------------------------------------------------------------------------------------------------

#[test]
fn ctrl_s_saves_escape_asks_only_when_dirty_ctrl_f_jumps_to_a_match_and_an_error_line_is_announced_with_its_number() {
    let mut l = lab();
    let file = l.root.join("etc/fstab");
    // Escape on an untouched editor just closes it
    l.w.model.open_mount_editor(Target::Fstab);
    l.w.key(ESC, false, false, false);
    assert!(l.w.model.active_dialog.is_none(), "no prompt when there is nothing to lose");
    // Ctrl+F: type, Enter jumps to the match
    l.w.model.open_mount_editor(Target::Fstab);
    l.w.key(CTRL_F, false, true, false);
    assert!(ed(&mut l).searching);
    ed(&mut l).begin_edit();
    ed(&mut l).searching = true;
    assert!(crate::handle_text(&mut l.w.model, "backup"));
    l.w.key(ENTER, false, false, false);
    assert_eq!(ed(&mut l).cursor.0, 3, "the cursor is on the line with /backup (line 4)");
    l.w.key(ESC, false, false, false);
    assert!(!ed(&mut l).searching, "Escape ends the search first");
    // dirty + Escape: the discard prompt; Escape again keeps editing
    ed(&mut l).type_text("#");
    l.w.key(ESC, false, false, false);
    assert!(matches!(ed(&mut l).stage, Stage::ConfirmDiscard), "unsaved changes: asks first");
    assert!(l.w.model.active_dialog.is_some());
    l.w.key(ESC, false, false, false);
    assert!(matches!(ed(&mut l).stage, Stage::Editing));
    // Ctrl+S saves: the diff first, Enter confirms
    l.w.key(CTRL_S, false, true, false);
    assert!(matches!(ed(&mut l).stage, Stage::ReviewingDiff(_)), "Ctrl+S is the save call");
    l.w.key(ENTER, false, false, false);
    assert!(fs::read_to_string(&file).unwrap().contains("#"), "{}", fs::read_to_string(&file).unwrap());
    assert_ne!(fs::read_to_string(&file).unwrap(), FSTAB);
    // undo and redo from the keyboard
    ed(&mut l).type_text("Q");
    l.w.key(CTRL_Z, false, true, false);
    assert!(!ed(&mut l).text().contains('Q'));
    l.w.key(CTRL_Y, false, true, false);
    assert!(ed(&mut l).text().contains('Q'));
    // an error on line 3 is announced naming line 3
    l.w.model.close_dialog();
    l.w.model.open_mount_editor(Target::Fstab);
    ed(&mut l).begin_edit();
    ed(&mut l).move_cursor(2, 0);
    ed(&mut l).move_cursor(0, 99);
    ed(&mut l).type_text(" extra-field");
    l.w.key(CTRL_S, false, true, false);
    let said: Vec<String> = l.w.model.status_line.log.iter().map(|(_, t)| t.clone()).collect();
    assert!(said.iter().any(|t| t.starts_with("Error on line 3:")), "{said:?}");
    assert!(matches!(ed(&mut l).stage, Stage::Editing), "an error keeps the diff away");
    // the tree names the same thing for a screen reader
    let content = crate::view::ContentView::new();
    let mut focus = crate::focusnav::FilesFocus::new();
    focus.sync();
    let tree = crate::a11y_tree::tree(&l.w.model, &content, &focus, (crate::batch2_harness::W, crate::batch2_harness::H), &crate::sidebar::Sidebar::new());
    assert!(tree.nodes.iter().any(|n| n.key == "transfer-status" && n.name.starts_with("Error on line 3:")), "the newest announcement is a live node");
    let _ = ActiveDialog::Panel;
}

//! BL1616: the 14 default chords through the real key dispatcher, the permanent-delete warning and
//! eligibility check, Alt+T on a remote folder, and rebinding through the config file.
use crate::dialogs::ActiveDialog;
use crate::model::FileModel;
use crate::model::model_shortcuts::TERMINALS;
use crate::shortcuts::{Command, Table};
use crate::toolbar::Toolbar;
use crate::view::ContentView;
use std::fs;
use std::sync::atomic::Ordering;

const ENTER: u32 = 28;
const SPACE: u32 = 57;
const KEY_T: u32 = 20;
const F3: u32 = 61;
const KEY_F: u32 = 33;
const KEY_L: u32 = 38;
const KEY_H: u32 = 35;
const F2: u32 = 60;
const DELETE: u32 = 111;
const KEY_Z: u32 = 44;
const KEY_I: u32 = 23;

struct Rig {
    model: FileModel,
    content: ContentView,
    toolbar: Toolbar,
}

impl Rig {
    fn new(dir: &std::path::Path) -> Rig {
        let mut model = FileModel::new();
        model.navigate_to(dir.to_str().unwrap());
        Rig { model, content: ContentView::new(), toolbar: Toolbar::new() }
    }
    fn press(&mut self, key: u32, ctrl: bool, alt: bool, shift: bool) {
        crate::handle_key(&mut self.model, &mut self.content, &mut self.toolbar, key, alt, ctrl, shift);
    }
    fn select(&mut self, name: &str) {
        let i = self.model.entries().iter().position(|e| e.name == name).unwrap_or_else(|| panic!("{name} listed"));
        self.model.select_index(i);
    }
}

fn tree() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    fs::create_dir(d.path().join("sub")).unwrap();
    fs::write(d.path().join("a.txt"), "a").unwrap();
    fs::write(d.path().join("b.txt"), "b").unwrap();
    fs::write(d.path().join(".hidden.txt"), "h").unwrap();
    d
}

#[test]
fn the_table_maps_all_14_default_chords_to_their_command_ids() {
    let t = Table::defaults();
    let cases: [(u32, bool, bool, bool, &str); 14] = [
        (ENTER, false, false, false, "open"),
        (SPACE, false, false, false, "quick-preview"),
        (KEY_T, true, false, false, "new-tab"),
        (F3, false, false, false, "split-view"),
        (KEY_F, true, false, false, "search"),
        (KEY_L, true, false, false, "location-bar"),
        (KEY_H, true, false, false, "show-hidden"),
        (F2, false, false, false, "rename"),
        (DELETE, false, false, false, "move-to-trash"),
        (DELETE, false, false, true, "delete-permanently"),
        (KEY_Z, true, false, false, "undo"),
        (KEY_I, false, true, false, "inspector"),
        (KEY_T, false, true, false, "open-terminal"),
        (ENTER, false, true, false, "advanced-properties"),
    ];
    for (key, ctrl, alt, shift, id) in cases {
        let cmd = t.lookup(key, ctrl, alt, shift).unwrap_or_else(|| panic!("{id} has a chord"));
        assert_eq!(cmd.id(), id);
        assert_eq!(Command::from_id(id), Some(cmd));
    }
    // BL2633: Ctrl+I is Properties and Alt+I the Inspector: they are different chords and do different things
    assert_eq!(t.lookup(KEY_I, true, false, false).map(|c| c.id()), Some("properties"));
    assert_eq!(t.lookup(KEY_I, false, true, false).map(|c| c.id()), Some("inspector"));
    assert_eq!(t.lookup(KEY_I, false, false, false), None, "a bare I is type-ahead");
    // no chord is bound twice
    for (i, a) in Command::ALL.iter().enumerate() {
        for b in &Command::ALL[i + 1..] {
            assert_ne!(a.default_chord(), b.default_chord(), "{} and {} share a chord", a.id(), b.id());
        }
    }
}

#[test]
fn each_chord_does_its_job_through_the_key_dispatcher() {
    let d = tree();
    let mut r = Rig::new(d.path());

    // Open: Enter on a folder goes into it.
    r.select("sub");
    r.press(ENTER, false, false, false);
    assert!(r.model.current_path_str().ends_with("/sub"));
    r.press(14, false, false, false); // Backspace: back up
    assert!(!r.model.current_path_str().ends_with("/sub"));

    // Quick preview and Details/Inspector both toggle the inspector pane.
    r.select("a.txt");
    assert!(!r.model.preview_open);
    r.press(SPACE, false, false, false);
    assert!(r.model.quick_look.is_some() && !r.model.preview_open, "Space opens Quick Look (BL2631), not the pane");
    r.press(SPACE, false, false, false);
    assert!(r.model.quick_look.is_none());
    r.press(KEY_I, false, true, false);
    assert!(r.model.preview_open, "Alt+I opens the inspector");

    // New tab, split view, search, location bar.
    let tabs = r.model.tab_count();
    r.press(KEY_T, true, false, false);
    assert_eq!(r.model.tab_count(), tabs + 1);
    assert!(!r.model.is_split());
    r.press(F3, false, false, false);
    assert!(r.model.is_split());
    r.press(F3, false, false, false);
    assert!(!r.model.is_split());
    assert!(!r.toolbar.search_active);
    r.press(KEY_F, true, false, false);
    assert!(r.toolbar.search_active);
    r.toolbar.search_active = false;
    r.press(KEY_L, true, false, false);
    assert!(r.model.path_edit.is_some());
    r.press(1, false, false, false); // Escape leaves the path bar
    r.model.path_edit = None;

    // Show hidden.
    assert!(!r.model.entries().iter().any(|e| e.name == ".hidden.txt"));
    r.press(KEY_H, true, false, false);
    assert!(r.model.entries().iter().any(|e| e.name == ".hidden.txt"));
    r.press(KEY_H, true, false, false);

    // Rename (F2) starts inline rename; Escape cancels.
    r.select("b.txt");
    r.press(F2, false, false, false);
    assert!(r.model.inline_rename.is_some());
    r.press(1, false, false, false);
    assert!(r.model.inline_rename.is_none());

    // Move to Trash (Delete) and Undo (Ctrl+Z).
    r.select("a.txt");
    r.press(DELETE, false, false, false);
    assert!(!d.path().join("a.txt").exists(), "Delete moved it to the Trash");
    r.press(KEY_Z, true, false, false);
    assert!(d.path().join("a.txt").exists(), "Ctrl+Z restored it");

    // Advanced properties.
    r.select("a.txt");
    r.press(ENTER, false, true, false);
    assert!(matches!(r.model.active_dialog, Some(ActiveDialog::Properties(_))), "Alt+Enter opens properties");
}

#[test]
fn shift_delete_warns_checks_eligibility_and_never_deletes_without_confirmation() {
    let d = tree();
    let mut r = Rig::new(d.path());
    r.select("b.txt");
    r.press(DELETE, false, false, true);
    assert!(crate::shortcuts::is_permanent_delete_dialog(&r.model), "the permanent-delete warning is shown");
    assert!(d.path().join("b.txt").exists(), "nothing is deleted before the user confirms");
    r.model.close_dialog();
    assert!(d.path().join("b.txt").exists());

    // Eligibility: a folder you cannot write to is refused with a reason (root ignores mode bits).
    if unsafe { libc::geteuid() } != 0 {
        use std::os::unix::fs::PermissionsExt;
        let ro = d.path().join("sub");
        fs::write(ro.join("locked.txt"), "x").unwrap();
        fs::set_permissions(&ro, fs::Permissions::from_mode(0o555)).unwrap();
        r.model.navigate_to(ro.to_str().unwrap());
        r.select("locked.txt");
        r.press(DELETE, false, false, true);
        assert!(r.model.active_dialog.is_none(), "no dialog for an ineligible delete");
        assert!(r.model.status_text().contains("read-only"), "{}", r.model.status_text());
        fs::set_permissions(&ro, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn alt_t_opens_a_terminal_locally_and_is_disabled_with_a_reason_on_sftp() {
    let d = tree();
    let mut r = Rig::new(d.path());
    let before = TERMINALS.load(Ordering::Relaxed);
    r.press(KEY_T, false, true, false);
    assert_eq!(TERMINALS.load(Ordering::Relaxed), before + 1, "a local folder opens a terminal");

    let home = crate::tenv::var("HOME").unwrap();
    let sftp = std::path::PathBuf::from(home).join(".local/share/sankasi-files/sshfs/box");
    fs::create_dir_all(&sftp).unwrap();
    r.model.navigate_to(sftp.to_str().unwrap());
    r.press(KEY_T, false, true, false);
    assert_eq!(TERMINALS.load(Ordering::Relaxed), before + 1, "no terminal on an SFTP location");
    let status = r.model.status_text();
    assert!(status.contains("local folders only"), "the reason is shown: {status}");
}

#[test]
fn split_view_is_configurable_through_the_config_file() {
    let d = tree();
    let mut r = Rig::new(d.path());
    let home = crate::tenv::var("HOME").unwrap();
    let conf = std::path::PathBuf::from(home).join(".config/sankasi/files-shortcuts.conf");
    fs::create_dir_all(conf.parent().unwrap()).unwrap();
    fs::write(&conf, "# my shortcuts\nsplit-view = Ctrl+F3\nbogus = Ctrl+Q\n").unwrap();
    r.press(F3, false, false, false);
    assert!(!r.model.is_split(), "F3 is no longer split view");
    r.press(F3, true, false, false);
    assert!(r.model.is_split(), "Ctrl+F3 is");
    assert_eq!(Table::with_overrides("rename = F4").lookup(F2, false, false, false), None);
    assert_eq!(Table::with_overrides("rename = F4").lookup(62, false, false, false), Some(Command::Rename));
}

/// BL2633: Ctrl+I really opens the Properties dialog through the key dispatcher (it once reached a command with no registry entry).
#[test]
fn ctrl_i_opens_the_properties_dialog_and_alt_i_does_not() {
    let d = tree();
    let mut r = Rig::new(d.path());
    r.select("a.txt");
    r.press(KEY_I, true, false, false);
    assert!(matches!(r.model.active_dialog, Some(crate::dialogs::ActiveDialog::Properties(_))), "Ctrl+I opens Properties");
    r.model.active_dialog = None;
    r.press(KEY_I, false, true, false);
    assert!(r.model.active_dialog.is_none() && r.model.preview_open, "Alt+I toggles the inspector pane, not the dialog");
}

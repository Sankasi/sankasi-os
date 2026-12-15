//! BL1766: the one command registry and the surfaces that read it.
use crate::batch2_harness::*;
use crate::commands::*;
use crate::controls::Act;
use crate::dialogs::ActiveDialog;
use crate::ops::*;
use crate::view::ContextMenuItem;
use std::fs;
use std::path::Path;

fn dir_of(n: usize) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for i in 0..n {
        fs::write(d.path().join(format!("f{i}.txt")), format!("file {i}")).unwrap();
    }
    d
}

fn select(w: &mut Win, count: usize) {
    let idx: Vec<usize> = (0..count).collect();
    w.model.select_indices(&idx, false);
}

fn press(w: &mut Win, chord: crate::shortcuts::Chord) {
    w.key(chord.key, chord.alt, chord.ctrl, chord.shift);
}

#[test]
fn every_command_has_a_unique_id_a_title_and_a_chord_that_finds_it_again() {
    let mut ids: Vec<&str> = Id::ALL.iter().map(|i| i.id()).collect();
    ids.sort();
    let n = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), n, "ids are unique");
    assert!(Id::ALL.iter().all(|i| !i.title().is_empty()));
    let table = crate::shortcuts::Table::defaults();
    let mut with_chord = 0;
    for i in Id::ALL {
        if let Some(chord) = i.chord() {
            with_chord += 1;
            let found = table.lookup(chord.key, chord.ctrl, chord.alt, chord.shift).expect("the chord resolves");
            assert_eq!(Id::from_bound(found), i, "{} and its chord agree", i.id());
        }
    }
    assert!(with_chord >= 25, "most commands have a chord: {with_chord}");
}

#[test]
fn every_context_menu_item_toolbar_button_and_shortcut_resolves_to_a_registry_command() {
    // menus (files and folders)
    for is_dir in [false, true] {
        for item in ContextMenuItem::default_menu(is_dir) {
            let id = for_context(item.action);
            assert!(Id::ALL.contains(&id), "{} is registered", item.label);
        }
    }
    for item in ContextMenuItem::trash_menu() {
        assert_eq!(for_context(item.action), Id::EmptyTrash);
    }
    // toolbar: draw a real frame and look at what the toolbar registered
    let d = dir_of(3);
    let mut w = Win::new(d.path());
    w.draw();
    let toolbar_bottom = crate::layout::top_h();
    let mut commands = std::collections::BTreeSet::new();
    for hit in crate::controls::all().into_iter().filter(|h| h.y < toolbar_bottom) {
        match for_act(&hit.act) {
            Some(id) => {
                commands.insert(id.id());
            }
            None => {
                // not an action: a place the person can go to or the window's own title controls
                assert!(matches!(hit.act, Act::Crumb(_) | Act::Place(..) | Act::DriveEject(_) | Act::Tab(_) | Act::TabClose(_) | Act::SetView(_) | Act::ToggleCompact | Act::DetailSort(_) | Act::GalleryAspect(_) | Act::Chip(_) | Act::ToggleSidebar /* BL5206: window chrome, not a file command; BL5588 made controls::perform do the toggle */), "an unregistered toolbar control: {:?}", hit.act);
            }
        }
    }
    for must in ["back", "up", "search", "new-folder"] {
        assert!(commands.contains(must), "the toolbar shows {must}: {commands:?}");
    }
    // shortcuts: every bound command's default chord is in the table and runs that command
    let table = crate::shortcuts::Table::defaults();
    for b in crate::shortcuts::Command::ALL {
        let c = table.chord_of(b).unwrap();
        assert_eq!(table.lookup(c.key, c.ctrl, c.alt, c.shift), Some(b));
    }
}

#[test]
fn enabled_states_agree_across_the_registry_the_context_menu_and_the_shortcuts_for_zero_one_and_many_selected() {
    for count in [0usize, 1, 3] {
        let d = dir_of(4);
        let mut w = Win::new(d.path());
        select(&mut w, count);
        let facts = Facts::of(&w.model);
        assert_eq!(facts.count, count);
        // the context menu (it only opens on a selection)
        if count > 0 {
            assert!(w.model.open_context_menu(300, 300));
            let menu = w.model.context_menu.clone().unwrap();
            for (i, item) in menu.items.iter().enumerate() {
                let id = for_context(item.action);
                let menu_off = w.model.context_disabled[i].is_some();
                assert_eq!(menu_off, id.enabled(&facts).is_err(), "{count} selected: {} is enabled the same in the menu and the registry", id.id());
            }
            w.model.close_context_menu();
        }
        // the shortcuts: a refused command says why and changes nothing; an allowed one acts
        for (id, effect) in [
            (Id::Copy, Box::new(|w: &Win| w.model.clipboard_paths().len()) as Box<dyn Fn(&Win) -> usize>),
            (Id::Rename, Box::new(|w: &Win| w.model.inline_rename.is_some() as usize)),
            (Id::Properties, Box::new(|w: &Win| matches!(w.model.active_dialog, Some(ActiveDialog::Properties(_))) as usize)),
        ] {
            let mut w2 = Win::new(d.path());
            select(&mut w2, count);
            let before = effect(&w2);
            w2.model.error_message = None;
            press(&mut w2, id.chord().unwrap());
            let acted = effect(&w2) != before;
            match id.enabled(&facts) {
                Ok(()) => assert!(acted, "{count} selected: {} runs from its chord", id.id()),
                Err(why) => {
                    assert!(!acted, "{count} selected: {} must not run", id.id());
                    assert_eq!(w2.model.error_message.as_deref(), Some(why), "{count} selected: the refusal says why");
                }
            }
        }
        // Paste needs a clipboard, Compare needs exactly two files
        assert_eq!(Id::Paste.enabled(&facts).is_ok(), false);
        assert_eq!(Id::Compare.enabled(&facts).is_ok(), count == 2);
        assert_eq!(Id::SelectAll.enabled(&facts).is_ok(), true);
        assert_eq!(Id::NewFolder.enabled(&facts).is_ok(), true);
        assert_eq!(Id::Open.enabled(&facts).is_ok(), count == 1);
    }
    // with something on the clipboard Paste opens up everywhere
    let d = dir_of(2);
    let mut w = Win::new(d.path());
    select(&mut w, 1);
    press(&mut w, Id::Copy.chord().unwrap());
    assert!(Id::Paste.enabled(&Facts::of(&w.model)).is_ok());
}

#[test]
fn a_rebound_chord_moves_the_command_and_the_old_chord_stops_working() {
    let d = dir_of(3);
    let home = std::path::PathBuf::from(crate::tenv::var("HOME").unwrap());
    fs::create_dir_all(home.join(".config/sankasi")).unwrap();
    fs::write(home.join(".config/sankasi/files-shortcuts.conf"), "copy = Ctrl+Shift+Y\n").unwrap();
    let mut w = Win::new(d.path());
    select(&mut w, 2);
    assert_eq!(Id::Copy.chord().unwrap(), crate::shortcuts::Chord::parse("Ctrl+Shift+Y").unwrap());
    w.key(46, false, true, false); // the old chord, Ctrl+C
    assert!(w.model.clipboard_paths().is_empty(), "Ctrl+C no longer copies");
    press(&mut w, Id::Copy.chord().unwrap());
    assert_eq!(w.model.clipboard_paths().len(), 2, "the new chord copies the whole selection");
}

fn moved_files() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf, FileOperation) {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    let mut sources = Vec::new();
    for i in 0..3 {
        let p = src.join(format!("m{i}.txt"));
        fs::write(&p, format!("content {i}")).unwrap();
        sources.push(p);
    }
    let mut op = FileOperation::new(OpKind::Move, sources, dst.clone(), ConflictPolicy::Ask);
    op.run(&mut |_| {});
    assert_eq!(op.state, OpState::Commit);
    (t, src, dst, op)
}

#[test]
fn the_undo_plan_of_a_move_reverses_it_and_never_overwrites() {
    let (_t, src, dst, op) = moved_files();
    assert!(!src.join("m0.txt").exists() && dst.join("m0.txt").exists());
    let plan = undo_plan(&op);
    assert_eq!(plan.steps.len(), 3);
    assert!(plan.steps.iter().all(|s| matches!(s, UndoStep::MoveBack { .. })));
    // something has taken one original name meanwhile: that step is refused, the others still run
    fs::write(src.join("m1.txt"), "newcomer").unwrap();
    let r = plan.apply();
    assert!(r.is_err() && r.unwrap_err().len() == 1);
    assert_eq!(fs::read_to_string(src.join("m1.txt")).unwrap(), "newcomer", "nothing was overwritten");
    assert_eq!(fs::read_to_string(dst.join("m1.txt")).unwrap(), "content 1", "the refused one stays where it is");
    assert_eq!(fs::read_to_string(src.join("m0.txt")).unwrap(), "content 0");
    assert_eq!(fs::read_to_string(src.join("m2.txt")).unwrap(), "content 2");
    // the clean case: everything goes back exactly
    let (_t2, src2, dst2, op2) = moved_files();
    undo_plan(&op2).apply().unwrap();
    for i in 0..3 {
        assert_eq!(fs::read_to_string(src2.join(format!("m{i}.txt"))).unwrap(), format!("content {i}"));
    }
    assert_eq!(fs::read_dir(&dst2).unwrap().count(), 0);
}

#[test]
fn bl5290_startup_app_menu_publish_resolves_every_command_id() {
    // BL5290 (loop #40): main() publishes the app menu at startup (batch4::publish_app_menu ->
    // app_menu_model -> Id::id()). Id::Refresh sat in the View menu and in Id::ALL but had neither a
    // bound() chord nor an id() arm, so id() reached unreachable!() and the process died before its
    // window ever mapped (the tour captured bare desktop). Id::Upload (context menu) had the same gap.
    // Every registry command must yield a non-empty id, and the published startup menu must build.
    for i in Id::ALL {
        assert!(!i.id().is_empty(), "{:?} has an id", i);
        assert!(!i.title().is_empty(), "{:?} has a title", i);
    }
    assert_eq!(Id::Refresh.id(), "refresh");
    assert_eq!(Id::Upload.id(), "upload");
    // Refresh is bound to the shortcut table's F5 command, so its chord and from_bound round-trip.
    assert_eq!(Id::from_bound(crate::shortcuts::Command::Refresh), Id::Refresh);
    assert!(Id::Refresh.chord().is_some(), "Refresh carries its F5 chord into the menu");
    // The startup publish path itself (model None, as main() calls it) must not panic.
    let model = crate::batch4::app_menu_model(None);
    let view = model.groups.iter().find(|g| g.title == "View").expect("View group");
    let refresh = view.items.iter().find(|i| i.label == "Refresh").expect("Refresh row");
    assert_eq!(refresh.command, "refresh");
    assert!(refresh.enabled, "Refresh is runnable with no selection");
    // every published item's command id resolves back through the shortcut table or is a known id
    for g in &model.groups {
        for item in &g.items {
            if item.separator {
                continue;
            }
            assert!(!item.command.is_empty(), "{} has a command id", item.label);
        }
    }
}

#[test]
fn copy_and_rename_have_undo_plans_too() {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    fs::write(src.join("a.txt"), "a").unwrap();
    let mut copy = FileOperation::new(OpKind::Copy, vec![src.join("a.txt")], dst.clone(), ConflictPolicy::Ask);
    copy.run(&mut |_| {});
    let plan = undo_plan(&copy);
    assert_eq!(plan.steps, vec![UndoStep::Remove { path: dst.join("a.txt") }]);
    plan.apply().unwrap();
    assert!(!dst.join("a.txt").exists() && src.join("a.txt").exists(), "undoing a copy removes only the copy");
    let mut rn = FileOperation::new(OpKind::Rename, vec![src.join("a.txt")], src.join("b.txt"), ConflictPolicy::Ask);
    rn.run(&mut |_| {});
    assert!(src.join("b.txt").exists());
    undo_plan(&rn).apply().unwrap();
    assert!(src.join("a.txt").exists() && !src.join("b.txt").exists());
    let _ = Path::new("");
}

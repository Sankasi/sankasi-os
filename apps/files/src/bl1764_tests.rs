//! BL1764: provider capabilities gate the UI and the planner. Fake providers stand in for a share or an SFTP host.
use crate::batch2_harness::*;
use crate::capabilities::*;
use crate::controls::Act;
use crate::dialogs::{ActiveDialog, PermBit, PermScope};
use crate::view::ContextAction;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// A folder `remote` that is served by a provider with these capabilities; everything else stays local.
fn fake(remote: &Path, caps: CapabilitySet) {
    let r = remote.to_path_buf();
    set_override(Some(Box::new(move |p: &Path| p.starts_with(&r).then_some(caps))));
}

fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let (local, remote) = (t.path().join("local"), t.path().join("remote"));
    fs::create_dir(&local).unwrap();
    fs::create_dir(&remote).unwrap();
    for n in ["a.txt", "b.txt", "c.txt"] {
        fs::write(local.join(n), format!("local {n}")).unwrap();
        fs::write(remote.join(n), format!("remote {n}")).unwrap();
    }
    (t, local, remote)
}

fn select_names(w: &mut Win, names: &[&str]) {
    let idx: Vec<usize> = names.iter().map(|n| w.model.entries().iter().position(|e| e.name == *n).unwrap()).collect();
    w.model.select_indices(&idx, false);
}

#[test]
fn every_provider_adapter_states_its_capabilities() {
    let local = provider_of(ProviderKind::Local).capabilities();
    assert!(local.read && local.write && local.rename && local.atomic_move && local.trash && local.acl && local.checksum);
    for kind in [ProviderKind::Smb, ProviderKind::Sftp] {
        let c = provider_of(kind).capabilities();
        assert!(c.read && c.write && c.rename, "{kind:?}");
        assert!(!c.trash && !c.atomic_move && !c.acl && !c.versions, "{kind:?} is not a local disk");
    }
    let usb = provider_of(ProviderKind::Removable).capabilities();
    assert!(usb.atomic_move && usb.trash && !usb.acl);
    assert_eq!(provider_of(ProviderKind::Sftp).kind(), ProviderKind::Sftp);
    // which adapter serves a place
    assert_eq!(detect(Path::new("/run/user/1000/gvfs/sftp:host=nas/home")), ProviderKind::Sftp);
    assert_eq!(detect(Path::new("/run/user/1000/gvfs/smb-share:server=nas,share=docs")), ProviderKind::Smb);
    assert_eq!(detect(Path::new("/media/me/USB")), ProviderKind::Removable);
    assert_eq!(detect(Path::new("/")), ProviderKind::Local);
}

#[test]
fn delete_without_a_trash_says_permanently_delete_lists_the_files_and_really_deletes() {
    let (_t, local, remote) = setup();
    let trash = tempfile::tempdir().unwrap();
    crate::model::set_test_trash_base(trash.path().join("Trash"));
    fake(&remote, ProviderKind::Sftp.capabilities());
    // a place with a Trash still trashes at once
    let mut w = Win::new(&local);
    select_names(&mut w, &["a.txt"]);
    w.key(111, false, false, false); // Delete
    assert!(w.model.active_dialog.is_none() && !local.join("a.txt").exists(), "a local Delete goes to the Trash");
    // the provider without one asks, and says so
    let mut w = Win::new(&remote);
    select_names(&mut w, &["a.txt", "b.txt"]);
    w.key(111, false, false, false);
    let Some(ActiveDialog::PermanentDelete { dc, reason }) = &w.model.active_dialog else { panic!("a permanent-delete dialog was expected") };
    assert_eq!(dc.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["a.txt", "b.txt"], "the file list is shown");
    assert!(dc.permanent && reason.contains("no Trash") && reason.contains("cannot be recovered"), "{reason}");
    assert_eq!(crate::view::permanent_delete_title(2), "Permanently delete 2 items?");
    assert_eq!(crate::view::permanent_delete_title(1), "Permanently delete 1 item?");
    assert!(w.registered(&Act::DeleteConfirm) && w.registered(&Act::DeleteCancel));
    assert!(!w.registered(&Act::DeletePermanent), "there is no trash/permanent choice here");
    assert!(w.click(&Act::DeleteCancel));
    assert!(remote.join("a.txt").exists(), "Cancel deletes nothing");
    // the same through the context menu: the item is relabelled and leads to the same dialog
    select_names(&mut w, &["a.txt", "b.txt"]);
    assert!(w.model.open_context_menu(300, 300));
    let menu = w.model.context_menu.as_ref().unwrap();
    let i = menu.items.iter().position(|m| m.action == ContextAction::MoveToTrash).unwrap();
    assert!(menu.items[i].label.starts_with("Permanently Delete"), "{}", menu.items[i].label);
    w.model.close_context_menu();
    w.key(111, false, false, false);
    assert!(w.click(&Act::DeleteConfirm));
    assert!(!remote.join("a.txt").exists() && !remote.join("b.txt").exists() && remote.join("c.txt").exists());
    let in_trash = fs::read_dir(trash.path().join("Trash/files")).map(|d| d.count()).unwrap_or(0);
    assert_eq!(in_trash, 1, "only the earlier local delete is in the Trash");
    set_override(None);
}

#[test]
fn a_move_to_a_place_without_atomic_move_shows_copy_verify_delete_and_runs_that_way() {
    let (_t, local, remote) = setup();
    fake(&remote, ProviderKind::Sftp.capabilities());
    let inode_before = fs::metadata(local.join("a.txt")).unwrap().ino();
    let mut w = Win::new(&local);
    w.model.enable_background_transfers();
    select_names(&mut w, &["a.txt"]);
    w.key(45, false, true, false); // Ctrl+X
    w.model.navigate_to(remote.join("sub-not-there").to_str().unwrap_or("")); // a no-op: the folder does not exist
    fs::create_dir(remote.join("inbox")).unwrap();
    w.model.navigate_to(remote.join("inbox").to_str().unwrap());
    w.key(47, false, true, false); // Ctrl+V: one item, yet the plan is shown
    let Some(ActiveDialog::Review(rd)) = &w.model.active_dialog else { panic!("the plan must be shown first") };
    let lines = rd.lines();
    assert!(lines.iter().any(|l| l.starts_with("Step 1: Copy 1 item to inbox")), "{lines:?}");
    assert!(lines.iter().any(|l| l == "Step 2: Verify the copies"), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("Step 3: Delete the originals")), "{lines:?}");
    assert!(local.join("a.txt").exists() && !remote.join("inbox/a.txt").exists(), "nothing happens before Start");
    assert!(w.click(&Act::ReviewStart));
    let t0 = std::time::Instant::now();
    while w.model.transfer_fd().is_some() {
        w.model.poll_transfer();
        assert!(t0.elapsed().as_secs() < 10);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(!local.join("a.txt").exists(), "the original is gone after the copy was verified");
    assert_eq!(fs::read_to_string(remote.join("inbox/a.txt")).unwrap(), "local a.txt");
    assert_ne!(fs::metadata(remote.join("inbox/a.txt")).unwrap().ino(), inode_before, "it was copied, not renamed");
    set_override(None);

    // the same move to a place that can move atomically is a plain rename with no plan
    let mut w = Win::new(&local);
    select_names(&mut w, &["b.txt"]);
    let _inode = fs::metadata(local.join("b.txt")).unwrap().ino();
    w.key(45, false, true, false);
    fs::create_dir(local.join("dest")).unwrap();
    w.model.navigate_to(local.join("dest").to_str().unwrap());
    w.key(47, false, true, false);
    assert!(!matches!(w.model.active_dialog, Some(ActiveDialog::Review(_))), "a local move needs no plan");
}

#[test]
fn the_operation_planner_follows_the_capability_set_and_verifies_before_deleting() {
    use crate::ops::*;
    let (_t, local, remote) = setup();
    fake(&remote, CapabilitySet { atomic_move: false, ..ProviderKind::Local.capabilities() });
    let mut op = FileOperation::new(OpKind::Move, vec![local.join("a.txt")], remote.join("inbox"), ConflictPolicy::Ask);
    fs::create_dir(remote.join("inbox")).unwrap();
    assert_eq!(op.plan_steps().len(), 3);
    assert!(op.plan_steps()[2].contains("only after every copy is verified"));
    // a copy that goes wrong at VERIFY keeps the original: nothing was deleted yet
    let victim = remote.join("inbox/a.txt");
    op.on_enter = Some(Box::new(move |s| {
        if s == OpState::Verify {
            fs::write(&victim, "damaged in transit!!").unwrap();
        }
    }));
    op.run(&mut |_| panic!("must not commit"));
    assert_eq!(op.state, OpState::Recover);
    assert_eq!(fs::read_to_string(local.join("a.txt")).unwrap(), "local a.txt", "the original survives a bad copy");
    assert!(!remote.join("inbox/a.txt").exists());
    // an atomic place plans one step
    let simple = FileOperation::new(OpKind::Move, vec![local.join("b.txt")], local.clone(), ConflictPolicy::Ask);
    assert_eq!(simple.plan_steps().len(), 1);
    set_override(None);
}

#[test]
fn actions_a_place_cannot_do_are_disabled_with_the_reason() {
    let (_t, _local, remote) = setup();
    fake(&remote, CapabilitySet { rename: false, acl: false, ..ProviderKind::Sftp.capabilities() });
    let mut w = Win::new(&remote);
    select_names(&mut w, &["a.txt"]);
    assert!(w.model.open_context_menu(300, 300));
    let menu = w.model.context_menu.clone().unwrap();
    let rename = menu.items.iter().position(|m| m.action == ContextAction::Rename).unwrap();
    let copy = menu.items.iter().position(|m| m.action == ContextAction::Copy).unwrap();
    assert!(w.model.context_disabled[rename].as_deref().unwrap().contains("Renaming is not supported"), "{:?}", w.model.context_disabled);
    assert!(w.model.context_disabled[copy].is_none(), "Copy still works");
    w.draw(); // the menu is painted with the item dimmed and a lock glyph
    // choosing it explains instead of acting
    w.model.context_menu.as_mut().unwrap().selected = rename;
    assert!(w.model.context_menu_activate().is_none());
    assert!(w.model.inline_rename.is_none(), "no rename started");
    assert!(w.model.error_message.as_deref().unwrap().contains("not supported"));
    // permissions: the editor refuses and says why, and the file is untouched
    let mode_before = fs::metadata(remote.join("a.txt")).unwrap().permissions().mode();
    w.model.error_message = None;
    w.model.open_properties();
    let Some(ActiveDialog::Properties(_)) = &w.model.active_dialog else { panic!() };
    // (BL2633: the permission boxes are on the General tab)
    assert!(w.click(&Act::PropPerm(PermScope::Other, PermBit::Write)));
    assert!(w.model.error_message.as_deref().unwrap().contains("Permissions cannot be changed"), "{:?}", w.model.error_message);
    assert_eq!(fs::metadata(remote.join("a.txt")).unwrap().permissions().mode(), mode_before);
    set_override(None);
}

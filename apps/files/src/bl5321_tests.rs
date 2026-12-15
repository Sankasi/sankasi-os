//! BL5321 (defect/44-snap-preview, P0): the snap-preview capture needs a live Files window to drag.
//! Loop 99's frames showed the bare desktop on the test machine and the test laptop because Files panicked on startup:
//! `publish_app_menu` -> `app_menu_model` calls `Id::id()` for every menu row, and the View menu's
//! Refresh row (BL9621) had neither an `id()` arm nor a `bound()` mapping, so it reached the
//! `unreachable!` in commands.rs and the process died before mapping a window. Upload (context
//! menu only, BL9319) had the same hole and was missing from `Id::ALL`. With no window there is
//! nothing to drag into an edge zone and the snap preview can never appear in a capture.
//! These tests drive the shipped startup menu path, the registry round-trip and the F5 dispatcher.
use crate::batch2_harness::Win;
use crate::commands::Id;

#[test]
fn bl5321_startup_app_menu_model_builds_with_refresh_registered() {
    // exactly what main.rs's publish_app_menu calls at startup, before any window exists
    let menu = crate::batch4::app_menu_model(None);
    let view = menu.groups.iter().find(|g| g.title == "View").expect("View group");
    let refresh = view.items.iter().find(|i| i.label == "Refresh").expect("Refresh row");
    assert_eq!(refresh.command, "refresh", "the menu row carries the shortcut table's id");
    assert!(refresh.enabled, "Refresh runs with nothing selected");
    assert_eq!(refresh.shortcut.as_deref(), Some("F5"), "the row lists the chord the table binds");
    // and with a live model: the republish_app_menu path taken on every selection change
    let m = crate::model::FileModel::new();
    let menu = crate::batch4::app_menu_model(Some(&m));
    assert!(menu.groups.iter().flat_map(|g| &g.items).all(|i| i.separator || !i.command.is_empty()));
}

#[test]
fn bl5321_every_registry_command_has_a_stable_id_and_round_trips() {
    for i in Id::ALL {
        let s = i.id();
        assert!(!s.is_empty(), "{i:?} must have an id, not reach unreachable!()");
        if let Some(b) = i.bound() {
            assert_eq!(crate::shortcuts::Command::from_id(s), Some(b), "{s} resolves in the shortcut table");
            assert_eq!(Id::from_bound(b), i, "the chord's command is this registry entry");
        }
    }
    // context-menu-only commands are registry commands too: the context menu's a11y ids read them
    assert!(Id::ALL.contains(&Id::Upload), "Upload is registered");
    assert_eq!(crate::commands::for_context(crate::view::ContextAction::UploadFiles).id(), "upload");
}

#[test]
fn bl5321_f5_refresh_runs_through_the_shipped_key_dispatcher() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("a.txt"), "a").unwrap();
    let mut w = Win::new(d.path());
    let chord = Id::Refresh.chord().expect("Refresh lists its F5 chord");
    // handle_key -> shortcuts::run -> Id::from_bound(Refresh): the path that panicked on F5
    w.key(chord.key, chord.alt, chord.ctrl, chord.shift);
    assert!(w.model.refresh_start.is_some(), "F5 reached model.refresh() through the registry");
}

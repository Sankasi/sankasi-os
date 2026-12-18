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

// ---------------------------------------------------------------------------
// BL5321 reopened by the 2026-12-16-2145 review (2/5, loop #66): "Filesystem tooltip covers the
// footer and should disappear during dragging." The frame it scored showed the root filesystem's
// summary ("/dev/nvme0n1p2 · ext4 · mounted at / · read-write") sitting in the footer capsule long
// after the pointer had left the sidebar and the window had been dragged to the left edge: the hover
// tip was written into `op_notice`, which had no branch to take it back. The tip is now the pointer's
// own (`Model::hover_notice`), recomputed on every motion and dropped when a drag begins.
// ---------------------------------------------------------------------------

#[test]
fn bl5321_the_hover_notice_is_the_pointers_and_dies_with_it() {
    let mut m = crate::model::FileModel::new();
    // resting on the sidebar's storage row puts its volume summary in the footer
    assert!(m.set_hover_notice(Some("/dev/nvme0n1p2 · ext4 · mounted at / · read-write".into())));
    assert_eq!(
        m.status_text(),
        "/dev/nvme0n1p2 · ext4 · mounted at / · read-write",
        "the tip stands in for the status line while the pointer rests on its source"
    );
    // the same motion returning the same tip does not ask for a redraw
    assert!(!m.set_hover_notice(Some("/dev/nvme0n1p2 · ext4 · mounted at / · read-write".into())));
    // motion off the sidebar: the tip is gone and the footer is back to its own line
    assert!(m.set_hover_notice(None), "motion away from the tip's source clears it");
    assert_eq!(m.status_text(), "0 items · 0 folders, 0 files", "the footer shows its own line again");
    assert!(m.hover_notice.is_none());
}

#[test]
fn bl5321_a_window_move_or_a_file_drag_drops_the_hover_notice() {
    let mut m = crate::model::FileModel::new();
    m.set_hover_notice(Some("/dev/nvme0n1p2 · ext4 · mounted at / · read-write".into()));
    // what main.rs calls when the title-row press turns into a window move, and when a row is dragged out
    assert!(m.drop_hover_notice(), "the tip is there to be dropped");
    assert_eq!(m.status_text(), "0 items · 0 folders, 0 files", "the footer is clean for the duration of the drag");
    assert!(!m.drop_hover_notice(), "and a second drag has nothing left to clear");
}

#[test]
fn bl5321_hovering_no_longer_eats_the_operation_notice() {
    let mut m = crate::model::FileModel::new();
    m.op_notice = Some("Copied 3 items (1 MB).".into());
    // the hover tip stands in for the status line, and the operation's own line comes back afterwards
    m.set_hover_notice(Some("Home · 1.2 TB available".into()));
    assert_eq!(m.status_text(), "Home · 1.2 TB available");
    m.set_hover_notice(None);
    assert_eq!(m.status_text(), "Copied 3 items (1 MB).", "BL1671's tip no longer overwrites the operation's outcome");
}

// ---------------------------------------------------------------------------
// The same review, 2026-12-16-2145: "Modified is absent at this width, consistent with graceful
// column removal." That is BL1362's designed hide, not a regression: the loop's mid-drag frame is the
// window at its floating width, where Size + Type are what fit, and the settled frame is the same
// window snapped to the left half, which is wider and shows Modified. These pin both widths so the
// reviewer's comparison is provable rather than a matter of opinion.
// ---------------------------------------------------------------------------

#[test]
fn bl5321_modified_is_hidden_at_the_floating_width_and_shown_once_snapped() {
    use crate::view::{list_columns, NAME_META_GAP};
    // the floating frame: 800 px window, the icon-strip sidebar under 1000 px and no inspector
    crate::layout::set_window_w(800);
    let floating = 800 - crate::layout::sidebar_w() as i32 - crate::layout::inspector_w() as i32 + NAME_META_GAP;
    // the settled frame: the same window snapped to the left half of a 1920 px output
    crate::layout::set_window_w(960);
    let snapped = 960 - crate::layout::sidebar_w() as i32 - crate::layout::inspector_w() as i32 + NAME_META_GAP;
    crate::layout::set_window_w(0);

    let (_, _, _, mod_x, end) = list_columns(0, floating);
    assert_eq!(mod_x, end, "at the floating width ({floating} px of list) Modified is gracefully hidden, as BL1362 designs");
    let (_, _, _, mod_x2, end2) = list_columns(0, snapped);
    assert!(mod_x2 < end2, "once snapped to the half ({snapped} px of list) the Modified column is back");
}

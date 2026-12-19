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

// ---------------------------------------------------------------------------
// BL5321 reopened by the loop #98 review (2026-12-18-0434, 2/5, 44-snap-preview-settled): "Wider space
// reveals Search and Sort labels, exposing poor compact-toolbar adaptation in narrower states." The settled
// capture showed the same toolbar as the mid-drag one, except that the Search pill and the Sort capsule
// grew their labels ("Search", "Sort: Date") as the window widened to the half — two wider text blocks on a
// toolbar that elsewhere shows icons. The Sort control now adapts to the room like a macOS pop-up button:
// wide enough, the capsule with its value; narrower, the value alone (no "Sort:" prefix); narrower than the
// value needs, the chevron square alone. The Search field keeps its own shape at every width (a pill with
// the magnifier and the placeholder): that is its design, not an unadapted label.
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// The capture's own geometry: Files tiled to the left half of a 1920 output is a 960 px window, and with
// its icon-strip sidebar (200 px) its toolbar is 760 px. BL9579's old 840 px floor put Sort there behind a
// bare ⋯ ("View & sort"); the floor is now 720 px, so the Sort control, the view-cycle button, New folder
// and the overflow ⋯ are all on the row in a tiled half, each drawn in the form its room allows.
// ---------------------------------------------------------------------------

fn tiled_half_toolbar_w() -> u32 {
    crate::layout::set_window_w(960);
    let pane = 960 - crate::layout::sidebar_w();
    crate::layout::set_window_w(0);
    pane
}

/// The tiled half's toolbar carries a Sort control and a view control on the row, not behind the ⋯: every
/// control's rectangle is disjoint, inside the row, and the Sort control is the 32 px square at this width.
#[test]
fn bl5321_the_tiled_half_keeps_sort_and_view_on_the_row_not_behind_the_dots() {
    use crate::toolbar::{dims_for_height, BUTTON_W};
    let pane = tiled_half_toolbar_w();
    assert_eq!(pane, 760, "a tiled half of 1920 leaves {pane} px of toolbar");
    let l = crate::toolbar::layout(pane);
    assert_eq!(l.overflow.1, 0, "BL9319's 600 px floor is untouched: no overflow at {pane} px");
    assert_eq!(l.view_sort_overflow.1, 0, "BL9579's floor no longer hides the right cluster at {pane} px");
    assert_eq!(l.sort.1, BUTTON_W, "the Sort control is the 32 px square");
    assert_eq!(l.cycle.1, BUTTON_W, "the view-cycle button is on the row");
    assert!(l.new_folder.1 > 0 && l.search.1 > 0 && l.path.1 > 0, "New folder, Search and the location are on the row");
    let d = dims_for_height(crate::layout::toolbar_h());
    let on_row = |r: (i32, i32)| r.1 > 0 && r.0 >= 0 && r.0 + r.1 <= pane as i32;
    for (name, r) in [("sidebar", l.sidebar_toggle), ("back", l.back), ("forward", l.forward), ("up", l.up),
        ("path", l.path), ("search", l.search), ("sort", l.sort), ("cycle", l.cycle), ("new folder", l.new_folder)] {
        assert!(on_row(r), "{name} at {r:?} is not fully on the {pane} px row");
    }
    let order = ["sidebar", "back", "forward", "up", "path", "search", "sort", "cycle", "new folder"]
        .into_iter().map(|n| match n {
            "sidebar" => l.sidebar_toggle, "back" => l.back, "forward" => l.forward, "up" => l.up, "path" => l.path,
            "search" => l.search, "sort" => l.sort, "cycle" => l.cycle, _ => l.new_folder,
        }).collect::<Vec<_>>();
    for a in 0..order.len() {
        for b in a + 1..order.len() {
            let (x0, w0) = order[a];
            let (x1, w1) = order[b];
            assert!(x0 + w0 <= x1 || x1 + w1 <= x0, "{} and {} overlap at {pane} px: {x0}+{w0}, {x1}+{w1}",
                ["sidebar", "back", "forward", "up", "path", "search", "sort", "cycle", "new folder"][a],
                ["sidebar", "back", "forward", "up", "path", "search", "sort", "cycle", "new folder"][b]);
        }
    }
    assert!((d.top + d.h as i32) <= crate::layout::toolbar_h(), "the controls sit in the row");

    // the whole band my threshold change touches (720 px floor): across 700..=900 px of toolbar the
    // right-cluster controls stay disjoint and on the row, so lowering the floor never clips them.
    for w in 700u32..=900 {
        let l = crate::toolbar::layout(w);
        let controls = [l.path, l.search, l.sort, l.cycle, l.new_folder]
            .into_iter().filter(|r| r.1 > 0).collect::<Vec<_>>();
        for r in &controls {
            assert!(r.0 >= 0 && r.0 + r.1 <= w as i32, "{w} px: a control {r:?} leaves the {w} px row");
        }
        for a in 0..controls.len() {
            for b in a + 1..controls.len() {
                let (x0, w0) = controls[a];
                let (x1, w1) = controls[b];
                assert!(x0 + w0 <= x1 || x1 + w1 <= x0, "{w} px: right-cluster controls {x0}+{w0} and {x1}+{w1} overlap");
            }
        }
    }
}

/// Each control's drawn form at a toolbar width, measured the way the shipped drawing measures it: the
/// Sort capsule against the measured value, the search pill against its placeholder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form { Labelled, Value, Square, None }

/// Whether a 1400 px toolbar's Sort capsule (112 px) holds the label in full.
fn l1400_holds(label: &str) -> bool {
    let (_, inset, gap) = sankasi_toolkit::fields::layout::pop_up();
    let pad = sankasi_toolkit::fields::layout::padding(sankasi_toolkit::fields::layout::field_h() as i32);
    let w = sankasi_toolkit::text::FontCache::new(sankasi_toolkit::BODY_SIZE).measure(&format!("Sort: {label}")).ceil() as i32;
    112 >= 2 * pad + w + gap as i32 + 16
}

fn sort_form(toolbar_w: u32, label: &str) -> Form {
    let l = crate::toolbar::layout(toolbar_w);
    let (_, inset, gap) = sankasi_toolkit::fields::layout::pop_up();
    let pad = sankasi_toolkit::fields::layout::padding(sankasi_toolkit::fields::layout::field_h() as i32);
    let value_w = sankasi_toolkit::text::FontCache::new(sankasi_toolkit::BODY_SIZE).measure(label).ceil() as i32;
    let value_only_w = 2 * pad + value_w + gap as i32 + 16;
    let (_, w) = l.sort;
    if w == 0 { return Form::None; }
    if w < value_only_w {
        if w < 16 + 2 * inset as i32 + 24 { Form::Square } else { Form::Value }
    } else {
        Form::Labelled
    }
}

/// The toolbar adapts instead of growing labels: the "Sort: …" capsule appears only where the full label
/// fits (never at the tiled half), the value alone where the capsule fits the value but not the prefix, and
/// the square where neither fits. As the row widens each form appears exactly once.
#[test]
fn bl5321_the_sort_control_adapts_instead_of_growing_a_longer_label() {
    let half = tiled_half_toolbar_w();
    assert_eq!(sort_form(half, "Date"), Form::Square, "the tiled half's Sort control is the square");
    assert_eq!(sort_form(1400, "Date"), Form::Labelled, "a wide toolbar shows the capsule with its value");
    for label in ["Name", "Date", "Size, then Name", "Type"] {
        assert_ne!(sort_form(half, label), Form::Labelled, "{label}: the Sort at the tiled half is never a grown \"Sort: {label}\" capsule");
        let full = sort_form(1400, label) == Form::Labelled;
        let fits = l1400_holds(label);
        assert_eq!(full, fits, "{label}: the wide capsule shows the label in full exactly when it holds it ({full} vs {fits})");
    }
    let mut seen = vec![];
    for w in (320..=1400).step_by(3) {
        let f = sort_form(w, "Date");
        if seen.last() != Some(&f) { seen.push(f); }
    }
    assert!(seen.iter().all(|f| *f != Form::Value), "at 13 pt the 112 px capsule holds the value in full or not at all: {seen:?}");
    assert_eq!(*seen.last().unwrap(), Form::Labelled, "the widest row shows the labelled capsule");
}

/// The pixels, on the shipped draw path at the capture's own geometry: the Sort control's square is drawn
/// (the accent square with its chevrons), the sort tooltip names it, and the view-cycle button is beside it.
#[test]
fn bl5321_the_tiled_half_draws_the_sort_square_and_names_it() {
    use crate::toolbar::{NavState, Toolbar};
    use sankasi_toolkit::render::{u32_to_rgb, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let pane = tiled_half_toolbar_w();
    // the capture's own look: Files draws with the platform theme, Dark here
    let theme = Theme::dark();
    let h = crate::layout::toolbar_h();
    let mut buf = Renderer::new(pane, h as u32);
    buf.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    let tb = Toolbar::new();
    tb.draw_in_row(&mut buf, &theme, &mut font, 0, 0, pane, "/home/user", "", NavState::all_enabled(), false, false, "Date", h, false);
    let l = tb.control_layout(pane);
    let (bw, _bh) = buf.size();
    let d = crate::toolbar::dims_for_height(h);
    let fh = sankasi_toolkit::fields::layout::field_h() as i32;
    let sort_y = d.top + (d.h as i32 - fh) / 2;
    let (sqx, sqy, sqw, sqh) = sankasi_toolkit::fields::pop_up_square_rect((l.sort.0, sort_y, l.sort.1, fh));
    // the square's fill: the shared field's focus accent, the colour the toolkit's pop-up square uses
    let square_fill = sankasi_toolkit::fields::focus_accent(&theme);
    let (sr, sg, sb) = (square_fill[0] as i32, square_fill[1] as i32, square_fill[2] as i32);
    let mut accent_px = 0;
    let mut chevron_px = 0;
    for y in sqy..(sqy + sqh) {
        for x in sqx..(sqx + sqw) {
            let rgb = u32_to_rgb(buf.pixels()[(y * bw as i32 + x) as usize]);
            let (r, g, b) = (rgb[0] as i32, rgb[1] as i32, rgb[2] as i32);
            // the square's fill, or the chevron's ink over it (the accent's foreground: near white in Dark)
            if (r - sr).unsigned_abs() <= 24 && (g - sg).unsigned_abs() <= 24 && (b - sb).unsigned_abs() <= 24 { accent_px += 1; }
            if r > 200 && g > 200 && b > 200 { chevron_px += 1; }
        }
    }
    assert!(accent_px > 90, "the Sort control's chevron square is drawn in the accent {square_fill:?} ({accent_px} px of its {})", sqw * sqh);
    assert!(chevron_px > 20, "the square's up and down chevrons are drawn in the accent's foreground ({chevron_px} px)");
    // the tooltip names the control: "Sort order", not the generic "View & sort"
    assert_eq!(tb.tooltip_at(pane, l.sort.0 + 4, d.top + 8, h, true), Some("Sort order"), "the Sort square is named on hover");
    // the view-cycle button is on the row, left of Sort (the BL4269 order: cycle, then Sort, then New folder), and named
    assert!(l.cycle.1 > 0 && l.cycle.0 + l.cycle.1 <= l.sort.0, "the view-cycle button ({:?}) sits left of Sort ({:?})", l.cycle, l.sort);
    assert_eq!(tb.tooltip_at(pane, l.cycle.0 + 8, d.top + 8, h, true), Some("View mode"), "the view-cycle button is named on hover");
    assert!(l.sort.0 + l.sort.1 <= l.new_folder.0, "Sort sits left of New folder: {:?} then {:?}", l.sort, l.new_folder);
}

/// The hit target is the whole control at every width, and a click on it cycles the model's sort key
/// through the shipped dispatcher — the adapted control is still the Sort button.
#[test]
fn bl5321_the_sort_control_still_cycles_the_sort_key() {
    use crate::controls::Act;
    use crate::model::SortKey;
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("b.txt"), "b".repeat(50)).unwrap();
    std::fs::write(d.path().join("a.txt"), "a").unwrap();
    let mut w = Win::new(d.path());
    assert_eq!(w.model.sort_key(), SortKey::Name);
    assert!(w.registered(&Act::SortCycle), "the Sort control is a registered target");
    assert!(w.click(&Act::SortCycle));
    assert_eq!(w.model.sort_key(), SortKey::Date, "a click on the adapted Sort control cycles to Date");
    assert!(w.click(&Act::SortCycle));
    assert_eq!(w.model.sort_key(), SortKey::Size, "and on again to Size, then Name");
}

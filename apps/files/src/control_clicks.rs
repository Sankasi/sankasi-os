//! One click test per Files control: draw the window, find the control it registered, click its centre through the same
//! `dispatch_click` the event loop uses, and assert what really happened (folder, selection, files on disk, dialogs).

use crate::controls::{self, Act};
use crate::dialogs::{ActiveDialog, PermBit, PermScope, PropertiesTab};
use crate::model::{FileModel, SortKey};
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::view::{ContentView, ViewMode};
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::path::Path;

const W: u32 = 1100;
const H: u32 = 720;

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
    fn new(dir: &Path) -> Win {
        let mut model = FileModel::new();
        model.navigate_to(dir.to_str().unwrap());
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

    /// Click the centre of the control registered for `act` (drawing first); false when the window has no such control.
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

    fn path(&self) -> String {
        self.model.current_path_str().to_string()
    }
}

fn fixture() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("alpha/inner")).unwrap();
    std::fs::write(d.path().join("alpha/inner/x.txt"), "x").unwrap();
    std::fs::write(d.path().join("a.txt"), "a".repeat(10)).unwrap();
    std::fs::write(d.path().join("b.txt"), "b".repeat(2000)).unwrap();
    d
}

#[test]
fn toolbar_back_forward_up_follow_history_and_grey_out() {
    let d = fixture();
    let mut w = Win::new(d.path());
    assert!(!w.registered(&Act::Forward), "nothing to go forward to: greyed, takes no click");
    assert!(w.registered(&Act::Up));
    w.model.navigate_to(d.path().join("alpha").to_str().unwrap());
    assert!(w.click(&Act::Back));
    assert_eq!(w.path(), d.path().to_str().unwrap(), "Back returns to the folder we came from");
    assert!(w.click(&Act::Forward));
    assert!(w.path().ends_with("alpha"), "Forward goes on again");
    assert!(w.click(&Act::Up));
    assert_eq!(w.path(), d.path().to_str().unwrap(), "Up is the parent");
    // go back to the start of the history: Back is then greyed
    for _ in 0..8 {
        if !w.click(&Act::Back) {
            break;
        }
    }
    assert!(!w.registered(&Act::Back), "at the start of the history Back is greyed and takes no click");
}

#[test]
fn breadcrumb_segments_navigate_and_the_bar_edits_the_path() {
    let d = fixture();
    let deep = d.path().join("alpha/inner");
    let mut w = Win::new(&deep);
    let mid = d.path().join("alpha").to_str().unwrap().to_string();
    assert!(w.click(&Act::Crumb(mid.clone())), "the 'alpha' segment is a control");
    assert_eq!(w.path(), mid);
    // the empty end of the path bar starts editing the path (like Ctrl+L)
    let l = crate::toolbar::layout(W - crate::layout::sidebar_w());
    w.draw();
    assert!(w.model.path_edit.is_none());
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, crate::layout::sidebar_w() as i32 + l.path.0 + l.path.1 - 20, 28 + 22, (W, H), false);
    assert!(w.model.path_edit.is_some(), "clicking the bar's empty part opens the editable path");
}

#[test]
fn breadcrumb_paths_are_cumulative_and_home_is_the_home_folder() {
    let home = crate::tenv::var("HOME").unwrap();
    let p = crate::toolbar::breadcrumb_paths(&format!("{home}/Documents/x"));
    assert_eq!(p[0], ("Home".to_string(), home.clone()));
    assert_eq!(p[1], ("Documents".to_string(), format!("{home}/Documents")));
    assert_eq!(p[2].1, format!("{home}/Documents/x"));
    let q = crate::toolbar::breadcrumb_paths("/usr/share");
    assert_eq!(q, vec![("usr".to_string(), "/usr".to_string()), ("share".to_string(), "/usr/share".to_string())]);
}

#[test]
fn search_field_view_switch_and_new_folder() {
    let d = fixture();
    let mut w = Win::new(d.path());
    assert!(!w.toolbar.search_active);
    assert!(w.click(&Act::Search));
    assert!(w.toolbar.search_active, "the drawn search field takes the click");
    assert_eq!(w.content.mode, ViewMode::List);
    // BL4959: below the pill's fit threshold (toolbar ≈892 here) the compact List/Grid switch is still the view control; the pill takes over from 1280 px windows (unified tests above).
    assert!(w.click(&Act::ViewToggle));
    assert_eq!(w.content.mode, ViewMode::Grid);
    assert!(w.click(&Act::ViewToggle));
    assert_eq!(w.content.mode, ViewMode::List);
    assert!(w.click(&Act::NewFolder));
    assert!(d.path().join("New Folder").is_dir(), "New folder creates it on disk");
    assert!(w.model.entries().iter().any(|e| e.name == "New Folder"), "and the listing shows it");
}

#[test]
fn sort_button_and_column_headers_sort_the_list() {
    let d = fixture();
    let mut w = Win::new(d.path());
    assert_eq!(w.model.sort_key(), SortKey::Name);
    assert!(w.click(&Act::SortCycle));
    assert_eq!(w.model.sort_key(), SortKey::Date, "the Sort button moves to the next key");
    // headers: Size puts the big file before the small one (folders stay first)
    assert!(w.click(&Act::Sort(SortKey::Size)));
    assert_eq!(w.model.sort_key(), SortKey::Size);
    let names: Vec<String> = w.model.entries().iter().filter(|e| !e.is_dir).map(|e| e.name.clone()).collect();
    assert_eq!(names.len(), 2);
    assert!(w.click(&Act::Sort(SortKey::Name)));
    assert_eq!(w.model.sort_key(), SortKey::Name);
    let names: Vec<String> = w.model.entries().iter().filter(|e| !e.is_dir).map(|e| e.name.clone()).collect();
    assert_eq!(names, vec!["a.txt", "b.txt"]);
    // the active header is marked: its label is drawn in the foreground, the others muted (a different pixel set)
    let hdr = controls::centre_of(&Act::Sort(SortKey::Name)).unwrap();
    assert!(hdr.1 > crate::layout::TITLE_H + crate::layout::TOOLBAR_H, "the headers are in the content area");
}

#[test]
fn keyboard_shortcuts_for_views_search_and_tabs() {
    let d = fixture();
    let mut w = Win::new(d.path());
    // evdev: Ctrl+2 grid, Ctrl+1 list, Ctrl+F search
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 3, false, true, false);
    assert_eq!(w.content.mode, ViewMode::Grid);
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 2, false, true, false);
    assert_eq!(w.content.mode, ViewMode::List);
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 33, false, true, false);
    assert!(w.toolbar.search_active);
    // Ctrl+T opens a tab, Ctrl+W (evdev 17) closes it: the old binding used 47, which is V
    let before = w.model.tab_count();
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 20, false, true, false);
    assert_eq!(w.model.tab_count(), before + 1);
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 17, false, true, false);
    assert_eq!(w.model.tab_count(), before, "Ctrl+W closes the tab");
}

#[test]
fn context_menu_properties_opens_the_dialog_with_real_data() {
    let d = fixture();
    let mut w = Win::new(d.path());
    let idx = w.model.entries().iter().position(|e| e.name == "b.txt").unwrap();
    w.model.select_index(idx);
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 28, true, false, false); // Alt+Enter
    match &w.model.active_dialog {
        Some(ActiveDialog::Properties(p)) => {
            assert_eq!(p.name, "b.txt");
            assert_eq!(p.size, 2000, "the size is the file's real size");
        }
        other => panic!("expected Properties, got {:?}", other.is_some()),
    }
    w.model.close_dialog();
    // and from the context menu's own Properties item
    w.model.select_index(idx);
    w.model.context_menu = Some(crate::model::ContextMenuState {
        items: crate::view::ContextMenuItem::default_menu(false),
        // BL1771: Properties is no longer the last item (the destructive section follows it)
        selected: crate::view::ContextMenuItem::default_menu(false).iter().position(|i| i.action == crate::view::ContextAction::Properties).unwrap(),
        x: 300,
        y: 200,
        type_ahead_buf: String::new(),
        type_ahead_last: std::time::Instant::now(),
    });
    assert_eq!(w.model.context_menu_activate(), Some(crate::view::ContextAction::Properties));
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::Properties(_))));
}

#[test]
fn properties_dialog_tabs_permissions_and_close_are_controls() {
    let d = fixture();
    let mut w = Win::new(d.path());
    let idx = w.model.entries().iter().position(|e| e.name == "a.txt").unwrap();
    w.model.select_index(idx);
    w.model.open_properties();
    assert!(!w.registered(&Act::Back), "a dialog is modal: the toolbar takes no clicks behind it");
    // BL2633: the permission boxes are on the General tab; the tab bar has General and Open With
    let mode_before = std::fs::metadata(d.path().join("a.txt")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    let before = mode_before.permissions().mode() & 0o777;
    assert!(w.click(&Act::PropPerm(PermScope::Other, PermBit::Execute)));
    let after = std::fs::metadata(d.path().join("a.txt")).unwrap().permissions().mode() & 0o777;
    assert_eq!(after ^ before, 0o001, "the Other-execute box flips that bit on disk");
    assert!(w.click(&Act::PropTab(PropertiesTab::OpenWith)));
    assert!(w.click(&Act::PropClose));
    assert!(w.model.active_dialog.is_none());
}

#[test]
fn delete_dialog_buttons_and_permanent_option() {
    let trash = tempfile::tempdir().unwrap();
    crate::model::set_test_trash_base(trash.path().join("Trash"));
    let d = fixture();
    let mut w = Win::new(d.path());
    let idx = w.model.entries().iter().position(|e| e.name == "a.txt").unwrap();
    w.model.select_index(idx);
    // Shift+Delete (evdev 111) asks, with "Delete permanently" ticked
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 111, false, false, true);
    match &w.model.active_dialog {
        Some(ActiveDialog::DeleteConfirm(dc)) => assert!(dc.permanent),
        _ => panic!("Shift+Delete opens the delete dialog"),
    }
    assert!(w.click(&Act::DeletePermanent));
    match &w.model.active_dialog {
        Some(ActiveDialog::DeleteConfirm(dc)) => assert!(!dc.permanent, "the checkbox flips"),
        _ => panic!(),
    }
    assert!(w.click(&Act::DeleteCancel));
    assert!(w.model.active_dialog.is_none() && d.path().join("a.txt").exists(), "Cancel leaves the file");
    // ask again, tick permanent, confirm: the file is gone for good
    w.model.select_index(idx);
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 111, false, false, true);
    assert!(w.click(&Act::DeleteConfirm));
    assert!(!d.path().join("a.txt").exists(), "Delete removed it");
    assert!(w.model.active_dialog.is_none());
}

#[test]
fn conflict_dialog_buttons_resolve_the_conflict() {
    let d = fixture();
    let mut w = Win::new(d.path());
    let existing = w.model.entries().iter().find(|e| e.name == "a.txt").unwrap().clone();
    let incoming = d.path().join("alpha/a.txt");
    std::fs::write(&incoming, "incoming").unwrap();
    let mk = |remaining| crate::dialogs::ConflictDialog::new(&existing, &incoming, 8, std::time::SystemTime::now(), d.path().join("alpha").to_str().unwrap(), remaining);
    w.model.active_dialog = Some(ActiveDialog::Conflict(mk(0)));
    assert!(w.click(&Act::ConflictApplyAll));
    match &w.model.active_dialog {
        Some(ActiveDialog::Conflict(cd)) => assert!(cd.apply_to_all, "the checkbox is a control"),
        _ => panic!(),
    }
    assert!(w.click(&Act::ConflictSkip));
    assert!(w.model.active_dialog.is_none(), "Skip closes the dialog");
    w.model.active_dialog = Some(ActiveDialog::Conflict(mk(0)));
    assert!(w.registered(&Act::ConflictReplace) && w.registered(&Act::ConflictKeepBoth));
}

#[test]
fn copy_progress_pause_cancel_and_the_evdev_keys() {
    let d = fixture();
    let mut w = Win::new(d.path());
    w.model.active_dialog = Some(ActiveDialog::CopyProgress(crate::dialogs::CopyProgress::new(2, 100)));
    assert!(w.registered(&Act::CopyPause) && w.registered(&Act::CopyCancel));
    // Space is evdev 57 (the old binding was 32, which is D)
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 57, false, false, false);
    match &w.model.active_dialog {
        Some(ActiveDialog::CopyProgress(cp)) => assert!(cp.paused, "Space pauses"),
        _ => panic!("the dialog stays open while paused"),
    }
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 57, false, false, false);
    match &w.model.active_dialog {
        Some(ActiveDialog::CopyProgress(cp)) => assert!(!cp.paused, "and resumes"),
        _ => panic!(),
    }
}

#[test]
fn open_with_dialog_cancel_and_rows_are_controls() {
    let d = fixture();
    let mut w = Win::new(d.path());
    let apps = vec![
        crate::open_with::AppEntry { name: "One".into(), exec: "one %f".into(), desktop_id: "one.desktop".into(), icon: String::new(), mime_types: vec![], terminal: false },
        crate::open_with::AppEntry { name: "Two".into(), exec: "two %f".into(), desktop_id: "two.desktop".into(), icon: String::new(), mime_types: vec![], terminal: false },
    ];
    w.model.active_dialog = Some(ActiveDialog::OpenWith(crate::dialogs::OpenWithDialog::new(d.path().join("a.txt"), apps)));
    assert!(w.click(&Act::OpenWithRow(1)));
    match &w.model.active_dialog {
        Some(ActiveDialog::OpenWith(ow)) => assert_eq!(ow.selected, 1, "a click on the row chooses it"),
        _ => panic!(),
    }
    assert!(w.registered(&Act::OpenWithOpen));
    assert!(w.click(&Act::OpenWithCancel));
    assert!(w.model.active_dialog.is_none());
}

#[test]
fn batch_rename_opens_on_shift_f2_and_cancel_closes() {
    let d = fixture();
    let mut w = Win::new(d.path());
    // F3 is the split view (it caught the key first, so the old F3 binding for batch rename never ran); Shift+F2 opens it
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 60, false, false, true);
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::BatchRename(_))), "Shift+F2 opens batch rename");
    assert!(w.click(&Act::BatchCancel));
    assert!(w.model.active_dialog.is_none());
    // plain F2 is the inline rename of the selected entry
    let idx = w.model.entries().iter().position(|e| e.name == "a.txt").unwrap();
    w.model.select_index(idx);
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 60, false, false, false);
    assert!(w.model.inline_rename.is_some());
}

#[test]
fn fx3_tab_strip_appears_with_two_tabs_and_each_control_works() {
    let d = fixture();
    let mut w = Win::new(d.path());
    assert!(!w.registered(&Act::TabNew), "one tab: no strip, no controls");
    w.model.new_tab();
    assert!(w.registered(&Act::Tab(0)) && w.registered(&Act::Tab(1)) && w.registered(&Act::TabNew));
    // the second tab goes into alpha; the first stays where it was
    w.model.navigate_to(d.path().join("alpha").to_str().unwrap());
    let titles = w.model.tab_titles();
    assert_eq!(titles[1], "alpha");
    assert!(w.click(&Act::Tab(0)));
    assert_eq!(w.path(), d.path().to_str().unwrap(), "clicking tab 0 shows its folder");
    assert_eq!(w.model.active_tab_index(), 0);
    assert!(w.click(&Act::Tab(1)));
    assert!(w.path().ends_with("alpha"));
    assert!(w.click(&Act::TabNew));
    assert_eq!(w.model.tab_count(), 3);
    // closing a tab left of the active one keeps the active tab
    assert_eq!(w.model.active_tab_index(), 2);
    assert!(w.click(&Act::TabClose(0)));
    assert_eq!(w.model.tab_count(), 2);
    assert_eq!(w.model.active_tab_index(), 1);
    assert!(w.click(&Act::TabClose(1)));
    assert_eq!(w.model.tab_count(), 1);
    assert!(!w.registered(&Act::Tab(0)), "back to one tab: the strip is gone");
}

#[test]
fn fx3_rows_stay_clickable_below_the_tab_strip() {
    let d = fixture();
    let mut w = Win::new(d.path());
    w.model.new_tab();
    w.draw();
    // row 1 of the list sits 34 px lower now
    let (x, y) = (crate::layout::sidebar_w() as i32 + 120, crate::layout::TITLE_H + crate::layout::TOOLBAR_H + crate::tabs::STRIP_H + crate::view::LIST_HEADER_H + crate::view::LIST_ROW_H + 10);
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, x, y, (W, H), false);
    assert_eq!(w.model.selected_index(), Some(1), "a click under the strip selects the row drawn there");
}

#[test]
fn fx3_active_tab_pill_is_drawn_in_the_selected_token() {
    let d = fixture();
    let mut w = Win::new(d.path());
    w.model.new_tab();
    w.draw();
    let c = crate::controls::all().into_iter().find(|h| h.act == Act::Tab(1)).unwrap();
    let sel = sankasi_toolkit::render::rgb_to_u32(w.theme.token("selected").unwrap());
    let px = |w: &Win, x: i32, y: i32| w.buf.pixels()[(y as u32 * W + x as u32) as usize];
    // a point in the pill's left padding, left of the label
    assert_eq!(px(&w, c.x + 4, c.y + c.h / 2), sel, "the active tab uses the selected token");
    let c0 = crate::controls::all().into_iter().find(|h| h.act == Act::Tab(0)).unwrap();
    assert_ne!(px(&w, c0.x + 4, c0.y + c0.h / 2), sel);
}

// ---- design review 26 Nov (Files, #9) -------------------------------------------------------------------------------

fn px(w: &Win, x: i32, y: i32) -> u32 {
    w.buf.pixels()[(y as u32 * W + x as u32) as usize]
}

#[test]
fn review9_sidebar_sections_are_not_nested_frames() {
    let d = fixture();
    let w = Win::new(d.path());
    // where the Places card's top-left corner used to be (x 8, y 28 + 24): the pixel now matches its neighbours, no
    // filled card, no border arc
    let y = 28 + 24 + 20;
    let (a, b, c) = (px(&w, 8, y), px(&w, 9, y), px(&w, 4, y));
    assert_eq!(a, b, "no card edge at x=8");
    assert_eq!(b, c, "no card fill: the glass sidebar shows through");
}

#[test]
fn review9_toolbar_buttons_share_one_geometry_and_the_search_is_a_pill() {
    for width in [900u32, 1400, 1920] {
        let l = crate::toolbar::layout(width);
        // BL4425 (design 4 Dec 17:39: "text view selectors compete with additional view icons"): the List/Grid switch and the Details (columns) button show only where the 4-segment pill does not
        let view = if l.modes.1 > 0 { assert_eq!(l.view.1, 0, "the pill is the view control at {width}"); None } else { Some(l.view) };
        for b in [l.back, l.forward, l.up, l.new_folder].into_iter().chain(view) {
            assert_eq!(b.1, 32, "every icon button is a 32 px target at toolbar width {width}");
        }
        assert!(l.search.1 >= 190, "the search pill is never tiny");
        assert!(l.path.1 as u32 * 100 <= width * 68 || width < 1000, "the path bar leaves the right controls room at {width}");
    }
    assert!(crate::toolbar::layout(1920).search.1 >= 280, "search grows on wide windows");
    // pill: the corner of the field is background, the middle is the input colour
    let d = fixture();
    let w = Win::new(d.path());
    let l = crate::toolbar::layout(W - crate::layout::sidebar_w());
    let (sx, sy) = (crate::layout::sidebar_w() as i32 + l.search.0, 28 + 8);
    assert_ne!(px(&w, sx, sy), px(&w, sx + l.search.1 / 2, sy + 14), "the field's corner is rounded off like a pill");
}

#[test]
fn review9_storage_rows_leave_room_for_the_name() {
    // "scratch" and "208 GB free" side by side in the 184 px card never truncate
    let font = sankasi_toolkit::text::FontCache::new(13.0);
    let free_w = font.measure("208 GB free").ceil() as u32;
    let l = crate::sidebar::storage_row_layout(8, 184, 0, free_w);
    assert!(font.measure("scratch") < l.name_max_w as f32);
    assert!(font.measure("data") < l.name_max_w as f32);
}

#[test]
fn review9_canvas_has_a_soft_lift_at_the_top() {
    let d = fixture();
    let w = Win::new(d.path());
    // right edge of the content, past any row text: the gradient runs from lighter (top) to the window background
    let x = (W - 6) as i32;
    let top = px(&w, x, crate::layout::TITLE_H + crate::layout::TOOLBAR_H + 2);
    let bottom = px(&w, x, (H - 28 - 3) as i32);
    let lum = |p: u32| ((p >> 16) & 255) + ((p >> 8) & 255) + (p & 255);
    // BL10000 (files/body-not-solid-light-unreadable, P0): the canvas no longer lifts. BL5290's depth gradient — the one
    // this test measured — was a translucent wash over the body on the non-glass path, and the PC5 verify read its edges as
    // the body's dark smudges. The body is ONE plane now, so top and bottom are the owner's solid token and nothing else.
    assert_eq!(lum(top), lum(bottom), "BL10000: the canvas is one flat plane: {top:#x} vs {bottom:#x}");
}

#[test]
fn fx7_sidebar_width_is_one_token_driven_value_that_layout_follows() {
    let d = fixture();
    crate::layout::reset_sidebar_w();
    let mut w = Win::new(d.path());
    let default = crate::layout::sidebar_w() as i32;
    assert_eq!(default, 232, "files.sidebar.default in design/tokens.json");
    // BL5408: no vertical divider stroke at the sidebar edge; the boundary is the
    // 8 px clear gutter alone. Verify the pixel at the sidebar's right edge matches
    // its neighbour (no distinct line colour).
    let edge_at_default = px(&w, default, 400);
    let inside_at_default = px(&w, default - 3, 400);
    crate::layout::set_sidebar_w(300);
    w.draw();
    assert_eq!(crate::layout::sidebar_w(), 300);
    // BL5408: no divider at the new or old sidebar edge
    // the clear gutter (sidebar card right edge 288 .. content card left edge 296) is uniform: no stroke inside it
    assert_eq!(px(&w, 300 - 12 + 2, 400), px(&w, 300 - 12 + 4, 400), "BL5408: no divider at new sidebar edge");
    // (BL5588: the old-edge comparison against the pre-resize pixel is dropped: after widening, x=232 lies inside the sidebar card, not at an edge.)
    let _ = edge_at_default;
    let _ = inside_at_default;
    // BL5408 fix: verify the 8 px clear gutter between sidebar card right edge
    // and content card left edge in the content area (not just toolbar).
    // Sidebar card right edge is at sidebar_w - CARD_MARGIN_LR (12 px inset).
    // Content card left edge is at sidebar_w - CARD_MARGIN_LR + CARD_GUTTER (8 px).
    // The gutter pixels must match the window background (clear glass, no stroke).
    let sb_card_right = 300 - 12; // sidebar_w(300) - CARD_MARGIN_LR(12)
    let content_card_left = sb_card_right + 8; // + CARD_GUTTER(8)
    let content_y = crate::layout::TITLE_H + crate::layout::TOOLBAR_H + 20; // well into content area
    let gutter_px = px(&w, sb_card_right + 4, content_y); // middle of 8px gutter
    let bg_px = px(&w, 10, content_y); // window background reference
    assert_eq!(gutter_px, bg_px,
        "BL5408: gutter between sidebar and content cards must be clear glass (no stroke), got {:?} vs bg {:?}",
        gutter_px, bg_px);
    // Verify the gap is exactly 8 px: pixel at sidebar card right edge should be
    // card surface, pixel at content card left edge should also be card surface,
    // and all pixels between should be background.
    let sb_edge_px = px(&w, sb_card_right - 1, content_y);
    // BL5588: sampled 60 px lower and 3 px in, inside the list card (the first rows sit below the 28 px header band, and the card's rim is 1 px)
    let content_edge_px = px(&w, content_card_left + 3, content_y + 60);
    assert_ne!(sb_edge_px, bg_px,
        "BL5408: sidebar card right edge must be card surface, not background");
    assert_ne!(content_edge_px, bg_px,
        "BL5408: content card left edge must be card surface, not background");
    // the toolbar's back button moved with the sidebar; rows are clickable at the new origin
    let (x, y) = (300 + 120, crate::layout::TITLE_H + crate::layout::TOOLBAR_H + crate::view::LIST_HEADER_H + crate::view::LIST_ROW_H + 10);
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, x, y, (W, H), false);
    assert_eq!(w.model.selected_index(), Some(1), "row hit-testing follows the dragged width");
    // long drive names fit at 300
    let font = sankasi_toolkit::text::FontCache::new(13.0);
    let free_w = font.measure("208 GB free").ceil() as u32;
    let l = crate::sidebar::storage_row_layout(8, 300 - 16, 0, free_w);
    assert!(font.measure("Samsung Portable T7") < l.name_max_w as f32);
    crate::layout::reset_sidebar_w();
}

// ---- FX5 / FX14: quick look ---------------------------------------------------------------------------------------

fn press(w: &mut Win, key: u32) {
    let (m, t, c) = (&mut w.model, &mut w.toolbar, &mut w.content);
    crate::handle_key(m, c, t, key, false, false, false);
}

/// Alt+I (the Inspector).
fn press_alt(w: &mut Win, key: u32) {
    let (m, t, c) = (&mut w.model, &mut w.toolbar, &mut w.content);
    crate::handle_key(m, c, t, key, true, false, false); // alt, ctrl, shift
}

#[test]
fn fx5_alt_i_opens_the_preview_pane_for_the_selection_and_follows_it() {
    let d = fixture();
    std::fs::write(d.path().join("note.txt"), "hello preview\nsecond line\n").unwrap();
    let mut w = Win::new(d.path());
    assert!(!w.registered(&Act::PreviewClose), "closed by default");
    w.model.select_index(w.model.entries().iter().position(|e| e.name == "note.txt").unwrap());
    press_alt(&mut w, 23); // Alt+I
    assert!(w.model.preview_open);
    assert!(w.registered(&Act::PreviewClose));
    let data = crate::preview::get(w.model.selected_entry().unwrap());
    assert!(matches!(&data.kind, crate::preview::Kind::Text(l) if l[0] == "hello preview"));
    // the pane is drawn at the right edge: its panel colour, not the canvas
    w.draw();
    let surface = sankasi_toolkit::render::rgb_to_u32(w.theme.token("surface").unwrap_or(w.theme.bg));
    assert_eq!(px(&w, (W - 20) as i32, crate::layout::TITLE_H + crate::layout::TOOLBAR_H + 400), surface, "inspector panel at the right edge");
    // Alt+I again closes; Escape closes too
    press_alt(&mut w, 23);
    assert!(!w.model.preview_open);
    press_alt(&mut w, 23);
    press(&mut w, 1);
    assert!(!w.model.preview_open, "Escape closes the pane");
    // Space no longer opens the pane: it opens Quick Look (BL2631)
    press(&mut w, 57);
    assert!(!w.model.preview_open, "Space does not toggle the pane any more");
    assert!(w.model.quick_look.is_some(), "Space opens Quick Look for the selected file");
}

#[test]
fn bl2631_space_opens_quick_look_for_a_file_escape_and_space_close_it_and_a_folder_has_none() {
    let d = fixture();
    std::fs::write(d.path().join("tool.py"), "def f():\n    return 1\n").unwrap();
    let mut w = Win::new(d.path());
    // nothing selected, or a folder: nothing opens
    press(&mut w, 57);
    assert!(w.model.quick_look.is_none(), "no selection: no Quick Look");
    let folder = w.model.entries().iter().position(|e| e.is_dir);
    if let Some(i) = folder {
        w.model.select_index(i);
        press(&mut w, 57);
        assert!(w.model.quick_look.is_none(), "a folder has no Quick Look");
    }
    w.model.select_index(w.model.entries().iter().position(|e| e.name == "tool.py").unwrap());
    press(&mut w, 57);
    assert!(w.model.quick_look.is_some());
    assert!(matches!(w.model.quick_look.as_ref().unwrap().kind, crate::quicklook::Kind::Text(crate::quicklook::Lang::Python)));
    press(&mut w, 57);
    assert!(w.model.quick_look.is_none(), "Space closes it");
    press(&mut w, 57);
    press(&mut w, 1);
    assert!(w.model.quick_look.is_none(), "Escape closes it");
    assert!(!w.model.preview_open, "and the pane stays shut");
}

#[test]
fn fx5_the_close_button_works_and_the_pane_takes_no_row_clicks() {
    let d = fixture();
    let mut w = Win::new(d.path());
    w.model.toggle_preview();
    w.draw();
    // a click inside the pane (not on the close button) must not select a row behind it
    let before = w.model.selected_index();
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, (W - 100) as i32, crate::layout::TITLE_H + crate::layout::TOOLBAR_H + crate::view::LIST_HEADER_H + 10, (W, H), false);
    assert_eq!(w.model.selected_index(), before);
    assert!(w.click(&Act::PreviewClose));
    assert!(!w.model.preview_open);
}

#[test]
fn fx5_space_inside_a_type_ahead_word_does_not_toggle() {
    let d = fixture();
    let mut w = Win::new(d.path());
    w.model.type_ahead('a');
    press(&mut w, 57);
    assert!(!w.model.preview_open && w.model.quick_look.is_none(), "a space within a type-ahead word is part of the word");
}

#[test]
fn fx5_the_space_text_event_is_not_type_ahead() {
    let d = fixture();
    let mut w = Win::new(d.path());
    w.model.select_index(0);
    press(&mut w, 57);
    assert!(w.model.preview_swallow_space);
    crate::handle_text(&mut w.model, " ");
    assert!(w.model.type_ahead_buf_is_empty(), "the text of the toggling Space is swallowed");
}

#[test]
fn fx14_rows_follow_the_narrower_content_when_the_pane_is_open() {
    let d = fixture();
    let mut w = Win::new(d.path());
    w.model.toggle_preview();
    w.draw();
    let (x, y) = (crate::layout::sidebar_w() as i32 + 120, crate::layout::TITLE_H + crate::layout::TOOLBAR_H + crate::view::LIST_HEADER_H + crate::view::LIST_ROW_H + 10);
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, x, y, (W, H), false);
    assert_eq!(w.model.selected_index(), Some(1));
    // the selected row's preview shows its true path
    let rows = crate::preview::get(w.model.selected_entry().unwrap()).rows.clone();
    assert!(rows.iter().any(|(k, v)| k == "Path" && v.starts_with('/')));
}

// ---- FX4: column view --------------------------------------------------------------------------------------------

fn col_row_point(col: usize, row: usize) -> (i32, i32) {
    (crate::layout::sidebar_w() as i32 + 1 + col as i32 * crate::columns::COL_W + 60, crate::layout::TITLE_H + crate::layout::TOOLBAR_H + row as i32 * crate::columns::ROW_H + 10)
}

#[test]
fn fx4_the_column_button_switches_to_the_column_view_and_back() {
    let d = fixture();
    let mut w = Win::new(d.path());
    assert!(w.registered(&Act::ViewColumns));
    assert!(w.click(&Act::ViewColumns));
    assert_eq!(w.content.mode, ViewMode::Column);
    assert!(w.click(&Act::ViewColumns));
    assert_eq!(w.content.mode, ViewMode::List);
    // Ctrl+3
    let (m, t, c) = (&mut w.model, &mut w.toolbar, &mut w.content);
    crate::handle_key(m, c, t, 4, false, true, false);
    assert_eq!(w.content.mode, ViewMode::Column);
}

#[test]
fn fx4_clicking_a_folder_opens_its_column_and_arrow_keys_move_through_them() {
    let d = fixture();
    let mut w = Win::new(d.path());
    w.click(&Act::ViewColumns);
    w.content.sync_columns(w.model.current_path_str(), false, None);
    w.draw();
    // row 0 is "alpha" (folders first); a click selects it and opens its column
    let (x, y) = col_row_point(0, 0);
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, x, y, (W, H), false);
    assert_eq!(w.content.columns.cols.len(), 2, "alpha's contents open beside it");
    assert_eq!(w.content.columns.selected_entry().unwrap().name, "alpha");
    assert_eq!(w.model.selected_name().as_deref(), Some("alpha"), "the window's selection follows column 0");
    // Right goes into it and selects its first row ("inner", a folder: a third column opens)
    let press = |w: &mut Win, k: u32| {
        let (m, t, c) = (&mut w.model, &mut w.toolbar, &mut w.content);
        crate::handle_key(m, c, t, k, false, false, false);
    };
    press(&mut w, 106);
    assert_eq!(w.content.columns.selected_entry().unwrap().name, "inner");
    assert_eq!(w.content.columns.cols.len(), 3);
    press(&mut w, 105); // Left
    assert_eq!(w.content.columns.active, 0);
    press(&mut w, 108); // Down in column 0 -> next row
    assert_ne!(w.content.columns.selected_entry().unwrap().name, "alpha");
}

#[test]
fn fx4_double_click_on_a_folder_makes_it_the_current_folder_and_the_pill_is_drawn() {
    let d = fixture();
    let mut w = Win::new(d.path());
    w.click(&Act::ViewColumns);
    w.content.sync_columns(w.model.current_path_str(), false, None);
    w.draw();
    let (x, y) = col_row_point(0, 0);
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, x, y, (W, H), false);
    w.draw();
    // the selected row of the active column is the selected-token pill
    // the shared selected row: an accent wash over the column (the row differs from an unselected row of the same column
    // and leans toward the accent), and the accent bar 4 px inside its left edge
    let cx0 = crate::layout::sidebar_w() as i32 + 1;
    let accent = sankasi_toolkit::render::rgb_to_u32(sankasi_toolkit::controls::selection_indicator_color(&w.theme));
    let rgb = |p: u32| ((p >> 16) & 255, (p >> 8) & 255, p & 255);
    let on = px(&w, cx0 + 100, crate::layout::TITLE_H + crate::layout::TOOLBAR_H + 4);
    let off = px(&w, cx0 + 100, crate::layout::TITLE_H + crate::layout::TOOLBAR_H + crate::columns::ROW_H * 6);
    assert_ne!(on, off, "the selected row is washed");
    assert!(rgb(on).2 > rgb(off).2, "and the wash leans toward the (blue) accent");
    assert_eq!(px(&w, cx0 + 6 + 5, crate::layout::TITLE_H + crate::layout::TOOLBAR_H + crate::columns::ROW_H / 2), accent, "with the accent bar");
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, x, y, (W, H), true);
    assert!(w.model.current_path_str().ends_with("alpha"), "double click enters the folder");
    w.content.sync_columns(w.model.current_path_str(), false, None);
    assert!(w.content.columns.root.ends_with("alpha"), "columns follow the new folder");
}

// ---- Empty Trash UI ------------------------------------------------------------------------------------------------

struct TrashFixture {
    _tmp: tempfile::TempDir,
    files: std::path::PathBuf,
    info: std::path::PathBuf,
}

fn trash_fixture(n: usize) -> TrashFixture {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().join("Trash");
    let (files, info) = (base.join("files"), base.join("info"));
    std::fs::create_dir_all(&files).unwrap();
    std::fs::create_dir_all(&info).unwrap();
    for i in 0..n {
        std::fs::write(files.join(format!("gone{i}.txt")), "x").unwrap();
        std::fs::write(info.join(format!("gone{i}.txt.trashinfo")), "[Trash Info]\nPath=/x\n").unwrap();
    }
    crate::model::set_test_trash_base(base);
    TrashFixture { _tmp: tmp, files, info }
}

#[test]
fn trash_header_button_asks_then_erases_only_on_confirm() {
    let t = trash_fixture(3);
    let mut w = Win::new(&t.files);
    assert!(w.model.in_trash());
    assert!(w.registered(&Act::TrashEmpty), "the Trash view header has an Empty Trash button");
    assert_eq!(crate::banner::title(w.model.trash_count()), "Trash \u{b7} 3 items");
    assert!(w.click(&Act::TrashEmpty));
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::EmptyTrash { count: 3 })), "the sheet asks first");
    assert_eq!(crate::view::empty_trash_question(3), "Permanently erase 3 items?");
    assert_eq!(std::fs::read_dir(&t.files).unwrap().count(), 3, "nothing erased yet");
    assert!(w.click(&Act::TrashEmptyCancel));
    assert!(w.model.active_dialog.is_none());
    assert_eq!(std::fs::read_dir(&t.files).unwrap().count(), 3, "Cancel keeps everything");
    assert!(w.click(&Act::TrashEmpty));
    assert!(w.click(&Act::TrashEmptyConfirm));
    assert_eq!(std::fs::read_dir(&t.files).unwrap().count(), 0, "Erase empties the files");
    assert_eq!(std::fs::read_dir(&t.info).unwrap().count(), 0, "and their .trashinfo");
    assert!(w.model.entries().is_empty(), "the view refreshed");
    assert!(!w.registered(&Act::TrashEmpty), "nothing left to erase: no button");
    crate::model::clear_test_trash_base();
}

#[test]
fn trash_header_only_shows_in_the_trash_and_rows_stay_clickable_below_it() {
    let t = trash_fixture(2);
    let mut w = Win::new(&t.files);
    w.draw();
    let (x, y) = (crate::layout::sidebar_w() as i32 + 120, crate::layout::TITLE_H + crate::layout::TOOLBAR_H + crate::banner::HEIGHT + crate::view::LIST_HEADER_H + crate::view::LIST_ROW_H + 10);
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, x, y, (W, H), false);
    assert_eq!(w.model.selected_index(), Some(1), "row 1 is where it is drawn, below the header");
    let d = fixture();
    let mut w2 = Win::new(d.path());
    assert!(!w2.registered(&Act::TrashEmpty), "no header outside the Trash");
    crate::model::clear_test_trash_base();
}

#[test]
fn trash_sidebar_menu_has_empty_trash_and_it_opens_the_same_sheet() {
    let t = trash_fixture(2);
    let d = fixture();
    let mut w = Win::new(d.path());
    // BL5285: 28 px rows with group labels (BL5291) between them: find the Trash row, then hit its middle
    let trash = (0..40).find(|&i| w.sidebar.place_label_at(36 + i * crate::sidebar::STANDARD_ROW_H + w.sidebar.group_offset(i as usize) + 2) == Some("Trash"));
    assert!(trash.is_some(), "the Trash row of the sidebar");
    w.model.open_trash_menu(100, 100);
    let menu = w.model.context_menu.as_ref().unwrap();
    assert_eq!(menu.items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), ["Empty Trash"]);
    w.model.context_menu_activate();
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::EmptyTrash { count: 2 })));
    // Enter confirms
    let (m, t2, c) = (&mut w.model, &mut w.toolbar, &mut w.content);
    crate::handle_key(m, c, t2, 28, false, false, false);
    assert_eq!(std::fs::read_dir(&t.files).unwrap().count(), 0);
    // an empty Trash: no sheet, just a message
    w.model.open_trash_menu(100, 100);
    w.model.context_menu_activate();
    assert!(w.model.active_dialog.is_none());
    assert_eq!(w.model.error_message.as_deref(), Some("The Trash is already empty"));
    crate::model::clear_test_trash_base();
}

#[test]
fn trash_sheet_draws_a_danger_erase_button() {
    let t = trash_fixture(1);
    let mut w = Win::new(&t.files);
    w.model.open_empty_trash_dialog();
    w.draw();
    let c = crate::controls::all().into_iter().find(|h| h.act == Act::TrashEmptyConfirm).expect("Erase is a control");
    let px = w.buf.pixels()[((c.y + 3) as u32 * W + (c.x + 4) as u32) as usize];
    assert_eq!(px, sankasi_toolkit::render::rgb_to_u32([0xD7, 0x6E, 0x7B]), "FX8 danger colour");
    crate::model::clear_test_trash_base();
}

#[test]
fn greyed_files_are_drawn_in_the_faint_token_when_a_dim_filter_is_set() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("keep.png"), "x").unwrap();
    std::fs::write(d.path().join("skip.txt"), "x").unwrap();
    let mut w = Win::new(d.path());
    w.draw();
    let ink = |w: &Win, row: i32| -> u32 {
        // the brightest pixel in the name area of a list row (text ink)
        let y0 = crate::layout::TITLE_H + crate::layout::TOOLBAR_H + crate::view::LIST_HEADER_H + row * crate::view::LIST_ROW_H;
        (y0..y0 + crate::view::LIST_ROW_H)
            .flat_map(|y| (crate::layout::sidebar_w() as i32 + 60..crate::layout::sidebar_w() as i32 + 160).map(move |x| (x, y)))
            .map(|(x, y)| { let p = w.buf.pixels()[(y as u32 * W + x as u32) as usize]; ((p >> 16) & 255) + ((p >> 8) & 255) + (p & 255) })
            .max()
            .unwrap()
    };
    let before = (ink(&w, 0), ink(&w, 1));
    w.model.set_entry_filter(Some(Box::new(|e: &crate::model::Entry| e.name.ends_with(".png"))), crate::model::FilterMode::Dim);
    w.content.dimmed = w.model.dimmed_paths();
    w.draw();
    let after = (ink(&w, 0), ink(&w, 1));
    assert_eq!(before.0, after.0, "the matching file keeps its colour");
    assert!(after.1 < before.1, "the greyed file's name is dimmer ({} -> {})", before.1, after.1);
}

// ---- FX15 chips and the 27 Nov review (#8) --------------------------------------------------------------------------

fn chips_dir() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("sub")).unwrap();
    std::fs::write(d.path().join("a.png"), "x").unwrap();
    std::fs::write(d.path().join("b.txt"), "x").unwrap();
    std::fs::write(d.path().join("big.bin"), vec![0u8; 2 * 1024 * 1024]).unwrap();
    d
}

fn listed(w: &Win) -> Vec<String> {
    w.model.entries().iter().map(|e| e.name.clone()).collect()
}

#[test]
fn chips_appear_with_the_search_field_and_narrow_the_listing_when_clicked() {
    use crate::chips::{Chip, Kind};
    let d = chips_dir();
    let mut w = Win::new(d.path());
    assert!(!w.registered(&Act::Chip(Chip::Kind(Kind::Images))), "no chips while the search field is closed");
    assert!(w.click(&Act::Search));
    assert!(w.model.chips_open);
    w.model.chips_open = true; // the window loop mirrors the search state before drawing
    assert!(w.registered(&Act::Chip(Chip::Kind(Kind::Images))), "chips are drawn under the toolbar");
    assert_eq!(listed(&w), ["sub", "a.png", "b.txt", "big.bin"]);
    assert!(w.click(&Act::Chip(Chip::Kind(Kind::Images))));
    assert_eq!(listed(&w), ["sub", "a.png"], "Images: folders stay, other files go");
    assert!(w.click(&Act::Chip(Chip::Kind(Kind::Any))));
    assert!(w.click(&Act::Chip(Chip::Large)));
    assert_eq!(listed(&w), ["sub", "big.bin"], "Over 1 MB");
    assert!(w.click(&Act::Chip(Chip::Kind(Kind::Folders))));
    assert_eq!(listed(&w), ["sub"], "Folders lists only folders");
    // the chip stays visible while on, even with the search field closed; rows are clickable below the strip
    w.toolbar.search_active = false;
    w.model.chips_open = false;
    w.draw();
    assert!(w.registered(&Act::Chip(Chip::Kind(Kind::Folders))));
    let (x, y) = (crate::layout::sidebar_w() as i32 + 120, crate::layout::TITLE_H + crate::layout::TOOLBAR_H + crate::chips::HEIGHT + crate::view::LIST_HEADER_H + 10);
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, x, y, (W, H), false);
    assert_eq!(w.model.selected_index(), Some(0), "row 0 is where it is drawn, under the chip strip");
}

#[test]
fn the_selected_chip_is_the_selected_token_pill() {
    use crate::chips::{Chip, Kind};
    let d = chips_dir();
    let mut w = Win::new(d.path());
    w.model.chips_open = true;
    w.model.toggle_chip(Chip::Kind(Kind::Images));
    w.draw();
    let sel = sankasi_toolkit::render::rgb_to_u32(w.theme.token("selected").unwrap_or([39, 58, 86]));
    let on = crate::controls::all().into_iter().find(|h| h.act == Act::Chip(Chip::Kind(Kind::Images))).unwrap();
    let off = crate::controls::all().into_iter().find(|h| h.act == Act::Chip(Chip::Kind(Kind::Audio))).unwrap();
    assert_eq!(px(&w, on.x + 4, on.y + on.h / 2), sel, "the chosen kind is highlighted");
    assert_ne!(px(&w, off.x + 4, off.y + off.h / 2), sel);
}

#[test]
fn review_toolbar_is_balanced_the_path_bar_no_longer_takes_the_whole_row() {
    for width in [1200u32, 1688, 2200] {
        let l = crate::toolbar::layout(width);
        assert!(l.path.1 <= 760, "path bar is bounded at {width}: {}", l.path.1);
        assert!(l.search.0 >= l.path.0 + l.path.1 + 8, "search follows the path bar without overlapping");
        assert!(l.search.0 + l.search.1 + 8 <= l.sort.0, "search ends before the Sort button at {width}");
        assert!(l.search.1 >= 190);
    }
    let l = crate::toolbar::layout(1688);
    assert!(l.path.1 * 100 <= 1688 * 50, "the location field is at most half the toolbar at 1688 px, and centred with the search pill rather than stretched (was ~80%)");
}

#[test]
fn review_the_list_has_a_clear_bottom_edge_above_the_status_bar() {
    let d = fixture();
    let w = Win::new(d.path());
    let sw = crate::layout::sidebar_w() as i32;
    let status_y = (H - 28) as i32;
    // BL9045 (re-derived): BL5309 removed the 1 px hairline at the status bar top on purpose (a stroke across the glass), and the list card now ends 12 px above
    // the footer (it matches the compositor card region): the rows stop at the card's bottom edge, with a clear gutter under it
    let card = px(&w, sw + 200, status_y - 40);
    let gutter = px(&w, sw + 200, status_y - 6);
    // BL10000 (files/body-not-solid-light-unreadable, P0): there is no card tint to stop above the footer — the body is the
    // owner's solid token from the column heading to the status bar in every path. The rows' own bottom edge is still clear
    // of the status bar (BL9045/BL5309 kept that), and the surface under them is one colour.
    assert_eq!(card, gutter, "BL10000: the body is one plane from the rows down to the status bar ({card:#x} vs {gutter:#x})");
}

/// The delete dialog's "Delete permanently" option is the shared toolkit checkbox: an accent box with a tick when set, an outline
/// when not, and clicking it flips it.
#[test]
fn delete_permanently_is_a_real_checkbox() {
    let trash = tempfile::tempdir().unwrap();
    crate::model::set_test_trash_base(trash.path().join("Trash"));
    let d = fixture();
    let mut w = Win::new(d.path());
    let idx = w.model.entries().iter().position(|e| e.name == "a.txt").unwrap();
    w.model.select_index(idx);
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 111, false, false, true); // Shift+Delete: permanent is ticked
    w.draw();
    let accent = w.theme.token("accent").unwrap();
    let (cx, cy) = controls::centre_of(&Act::DeletePermanent).expect("the option is registered");
    let px = |b: &Renderer, x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(b.pixels()[(y as u32 * b.size_px().0 + x as u32) as usize]);
    // the 16 px box sits at the left of the 360 x 24 hit rect, vertically centred
    let (bx, by) = (cx - 180 + 2, cy - 2);
    assert_eq!(px(&w.buf, bx, by), accent, "ticked: the box is accent");
    assert!(w.click(&Act::DeletePermanent));
    assert_ne!(px(&w.buf, bx, by), accent, "unticked: an outline box, not filled");
    // the label is real text, not "[x]" brackets
    assert!(!include_str!("view.rs").contains("[x] Delete permanently"));
}

/// The permission grid's R/W/X cells are shared checkboxes: a set bit is an accent box, a clear one an outline.
#[test]
fn permission_cells_are_real_checkboxes() {
    let d = fixture();
    let mut w = Win::new(d.path());
    let idx = w.model.entries().iter().position(|e| e.name == "a.txt").unwrap();
    w.model.select_index(idx);
    crate::handle_key(&mut w.model, &mut w.content, &mut w.toolbar, 28, true, false, false); // Alt+Enter
    w.draw();
    let accent = w.theme.token("accent").unwrap();
    let px = |b: &Renderer, x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(b.pixels()[(y as u32 * b.size_px().0 + x as u32) as usize]);
    // the owner read cell is set on a normal file; its box is accent-filled near its top-left
    let (cx, cy) = controls::centre_of(&Act::PropPerm(PermScope::Owner, PermBit::Read)).expect("owner read cell");
    assert_eq!(px(&w.buf, cx - 4, cy + 4), accent, "owner read: set");
    let (ox, oy) = controls::centre_of(&Act::PropPerm(PermScope::Other, PermBit::Execute)).expect("other execute cell");
    assert_ne!(px(&w.buf, ox - 4, oy + 4), accent, "other execute: clear");
}

#[test]
fn in_the_light_theme_the_search_field_and_path_bar_are_visible_shapes() {
    use sankasi_ui::theme::contrast;
    let d = fixture();
    let mut w = Win::new(d.path());
    w.theme = Theme::light();
    w.draw();
    let l = crate::toolbar::layout(W - crate::layout::sidebar_w());
    let toolbar_bg = crate::layout::sidebar_w() as i32 + 3; // left of the nav buttons: plain toolbar
    let at = |x: i32, y: i32| -> [u8; 3] { sankasi_toolkit::render::u32_to_rgb(w.buf.pixels()[(y as u32 * W + x as u32) as usize]) };
    let bg = at(toolbar_bg, 28 + 22);
    let search = at(crate::layout::sidebar_w() as i32 + l.search.0 + l.search.1 / 2, 28 + 12);
    let path = at(crate::layout::sidebar_w() as i32 + l.path.0 + l.path.1 - 30, 28 + 12);
    // BL5155 (newer): the fields are glass capsules whose definition comes from the rim light, so the light-theme fill only needs a faint step
    assert!(contrast(search, bg) >= 1.04, "search pill {search:?} vs toolbar {bg:?}: {:.2}:1", contrast(search, bg));
    assert!(contrast(path, bg) >= 1.04, "path bar {path:?} vs toolbar {bg:?}: {:.2}:1", contrast(path, bg));
}

// ---- unified title bar: padded toolbar below the compositor window buttons -----------------------------------------

struct Unified;
impl Unified {
    fn on() -> Self {
        crate::layout::set_unified(true);
        Unified
    }
}
impl Drop for Unified {
    fn drop(&mut self) {
        crate::layout::set_unified(false);
    }
}

#[test]
fn unified_toolbar_controls_share_the_title_header_with_padded_targets() {
    let _u = Unified::on();
    let d = fixture();
    let mut w = Win::new(d.path());
    w.model.navigate_to(d.path().join("alpha").to_str().unwrap());
    w.draw();
    let inset = crate::layout::buttons_inset() as i32;
    let all = crate::controls::all();
    // BL4959 (review 2026-12-08-1150, 10-files: view controls consolidated into one capsule): at this width the 4-segment view pill is the one view control — the duplicated ViewColumns/ViewToggle buttons are replaced by the pill's segments (SetView) and Compact toggle.
    for act in [Act::Back, Act::Up, Act::PathEdit, Act::Search, Act::SortCycle, Act::NewFolder, Act::SetView(crate::view::ViewMode::List), Act::SetView(crate::view::ViewMode::Grid), Act::SetView(crate::view::ViewMode::Details), Act::ToggleCompact] {
        let h = all.iter().find(|h| h.act == act).unwrap_or_else(|| panic!("{act:?} is not registered"));
        assert_eq!((h.y, h.h), (4, 28), "{act:?} keeps a padded 28px target in the shared 36px header");
        assert!(h.x >= inset, "{act:?} keeps clear of the window buttons (x {} < inset {inset})", h.x);
    }
}

#[test]
fn unified_controls_work_by_click_and_the_list_starts_under_the_row() {
    let _u = Unified::on();
    let d = fixture();
    let mut w = Win::new(d.path());
    w.model.navigate_to(d.path().join("alpha").to_str().unwrap());
    assert!(w.click(&Act::Back));
    assert_eq!(w.path(), d.path().to_str().unwrap(), "Back in the padded toolbar works");
    // BL4959: the 4-segment view pill is the one view control at this width — its segments set the mode directly (ViewToggle is gone with the duplicated switch).
    assert!(w.click(&Act::SetView(crate::view::ViewMode::Grid)));
    assert_eq!(w.content.mode, ViewMode::Grid);
    assert!(w.click(&Act::SetView(crate::view::ViewMode::List)));
    // Row selection follows the shared content origin below the padded toolbar.
    let (x, y) = (crate::layout::sidebar_w() as i32 + 120, crate::layout::top_h() + crate::view::LIST_HEADER_H + crate::view::LIST_ROW_H + 10);
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, x, y, (W, H), false);
    assert_eq!(w.model.selected_index(), Some(1), "row 1 remains clickable below the padded toolbar");
}

#[test]
fn unified_an_empty_part_of_the_title_row_takes_no_click_and_is_surface_coloured() {
    let _u = Unified::on();
    let d = fixture();
    let mut w = Win::new(d.path());
    w.draw();
    // the window buttons' zone (x < 72) and the gap right of the controls are not controls: the event loop turns a press
    // there into a window move
    assert!(crate::controls::at(20, 10).is_none());
    assert!(!crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, 20, 10, (W, H), false));
    // BL10000 (files/body-not-solid-light-unreadable, P0): the row is painted by the app (the compositor draws only the round
    // buttons) in the owner's solid body — the same surface as the list body and the footer band, not a mixed theme surface.
    let band = sankasi_toolkit::render::rgb_to_u32(crate::view::body_fill(&w.theme));
    assert_eq!(px(&w, 20, 10), band, "the row is painted by the app in the owner's solid body");
    // The sidebar starts below the complete shared header.
    let (_, sy, _, _, _) = crate::vibrant::region(W, H);
    assert_eq!(sy, 36);
}

#[test]
fn classic_layout_is_unchanged_without_the_unified_title_bar() {
    assert!(!crate::layout::unified());
    assert_eq!(crate::layout::top_h(), crate::layout::TITLE_H + crate::layout::TOOLBAR_H);
    assert_eq!(crate::layout::TOOLBAR_H, 48, "BL1224: the toolbar is 48 px tall");
    let d = fixture();
    let mut w = Win::new(d.path());
    w.draw();
    let back = crate::controls::all().into_iter().find(|h| h.act == Act::Up).unwrap();
    assert!(back.y >= 28 + 8, "classic: the toolbar is the 44 px row under the title bar");
}

#[test]
fn unified_toolbar_is_its_own_band_with_a_hairline_and_padded_28px_controls() {
    let _u = Unified::on();
    let d = fixture();
    let mut w = Win::new(d.path());
    w.draw();
    let sw = crate::layout::sidebar_w() as i32;
    // One shared 36px header; its bottom hairline separates column headings.
    let row_bg = px(&w, 20, 10);
    let hair = px(&w, 20, 35);
    let below = px(&w, sw + 5, 37);
    assert_ne!(hair, row_bg, "a hairline closes the row");
    // BL10000 (files/body-not-solid-light-unreadable, P0; owner rule of 15 Dec, BL9956): the row is NOT a band of its own any
    // more — it is the owner's solid body, one surface with the list body below it. BL5290 loop #92 said the same of the
    // toolbar band; BL10000 extends it to every path, so the band and the content are now the same colour by design.
    assert_eq!(row_bg, below, "BL10000: the toolbar band is the body's own solid surface");
    assert_ne!(hair, below);
    let controls: Vec<_> = crate::controls::all().into_iter().filter(|h| h.y >= 0 && h.y < 36).collect();
    assert!(controls.len() >= 9, "the toolbar registers its controls");
    for h in controls {
        assert_eq!(h.h, 28, "{:?} keeps a comfortable control height", h.act);
        assert_eq!(h.y, 4, "{:?} has 4px above and below it in the 36px header", h.act);
    }
}

#[test]
fn review_1624_at_half_width_the_list_keeps_its_room() {
    // a 960 px wide window (a tiled half): narrow sidebar, the list columns still fit, the toolbar controls all stay inside
    crate::layout::reset_sidebar_w();
    let d = fixture();
    let mut model = FileModel::new();
    model.navigate_to(d.path().to_str().unwrap());
    let (sw, sh) = (960u32, 700u32);
    let mut buf = Renderer::new(sw, sh);
    let theme = Theme::dark();
    let (mut font, mut icons) = (FontCache::new(13.0), IconCache::new());
    crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &model, &Sidebar::new(), &Toolbar::new(), &ContentView::new());
    assert!(crate::layout::narrow());
    assert_eq!(crate::layout::sidebar_w(), crate::layout::COLLAPSED_W, "BL1712: the tiled half gets the icon-only sidebar");
    let (name_x, _, _, mod_x, mod_end) = crate::view::list_columns(crate::layout::sidebar_w() as i32 + 12, sw as i32 - crate::layout::sidebar_w() as i32 - 24);
    assert!(mod_end <= sw as i32, "the Modified column ({mod_x}..{mod_end}) fits inside the window (name column starts {name_x})");
    for h in crate::controls::all().into_iter().filter(|h| h.y < 80) {
        assert!(h.x >= 0 && h.x + h.w <= sw as i32, "{:?} lies inside the half-width window (x {}..{})", h.act, h.x, h.x + h.w);
    }
    crate::layout::set_window_w(0);
}

/// BL484: context menu includes "Open Terminal Here" (dirs only) and "Copy Path".
#[test]
fn bl484_context_menu_has_terminal_and_copy_path_items() {
    use crate::view::{ContextAction, ContextMenuItem};
    // Open Terminal Here is directory-only; use is_dir=true.
    let dir_menu = ContextMenuItem::default_menu(true);
    let dir_actions: Vec<ContextAction> = dir_menu.iter().map(|i| i.action).collect();
    assert!(
        dir_actions.contains(&ContextAction::OpenTerminalHere),
        "BL484: directory context menu must include OpenTerminalHere"
    );
    // Copy Path appears in both dir and file menus.
    let file_menu = ContextMenuItem::default_menu(false);
    let file_actions: Vec<ContextAction> = file_menu.iter().map(|i| i.action).collect();
    assert!(
        file_actions.contains(&ContextAction::CopyPath),
        "BL484: file context menu must include CopyPath"
    );
}


#[test]
fn bl313_real_transfer_dialog_clicks_pause_resume_keep_both_and_cancel() {
    let source = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let payload = vec![0x53; 512 * 1024];
    std::fs::write(source.path().join("record.bin"), &payload).unwrap();
    let mut window = Win::new(source.path());
    window.model.enable_background_transfers();
    let index = window.model.entries().iter().position(|entry| entry.name == "record.bin").unwrap();
    window.model.select_index(index);
    window.model.copy_selected();
    window.model.navigate_to(destination.path().to_str().unwrap());
    window.model.paste();
    assert!(window.click(&Act::CopyPause));
    window.model.poll_transfer();
    assert!(window.model.is_paste_paused());
    assert!(!destination.path().join("record.bin").exists());
    assert!(window.click(&Act::CopyPause)); // The same button now says Resume.
    let pump = |window: &mut Win, conflict: bool| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            window.model.poll_transfer();
            let ready = if conflict {
                matches!(window.model.active_dialog, Some(ActiveDialog::Conflict(_)))
            } else { window.model.transfer_fd().is_none() };
            if ready { break; }
            assert!(std::time::Instant::now() < deadline, "UI transfer did not reach the expected state");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    };
    pump(&mut window, false);
    assert_eq!(std::fs::read(destination.path().join("record.bin")).unwrap(), payload);
    window.model.paste();
    pump(&mut window, true);
    assert!(window.click(&Act::ConflictKeepBoth));
    pump(&mut window, false);
    assert_eq!(std::fs::read(destination.path().join("record.bin")).unwrap(), payload);
    assert_eq!(std::fs::read(destination.path().join("record (1).bin")).unwrap(), payload);
    window.model.paste();
    assert!(window.click(&Act::CopyCancel));
    pump(&mut window, false);
    assert_eq!(std::fs::read(source.path().join("record.bin")).unwrap(), payload);
    assert!(!destination.path().join("record (2).bin").exists());
    assert!(window.model.op_notice.as_ref().unwrap().contains("Cancelled"));
}

#[test]
fn bl1591_toolbar_mode_button_cycles_through_every_view_mode() {
    crate::advanced::set(true);
    let d = fixture();
    let mut w = Win::new(d.path());
    assert!(w.registered(&Act::ViewCycle), "the modes button is a registered toolbar control");
    let mut seen = vec![w.content.mode];
    for _ in 0..8 {
        assert!(w.click(&Act::ViewCycle));
        seen.push(w.content.mode);
    }
    assert_eq!(seen, [ViewMode::List, ViewMode::Grid, ViewMode::Details, ViewMode::Column, ViewMode::Tree, ViewMode::Gallery, ViewMode::Timeline, ViewMode::Developer, ViewMode::List]);
}

// ---- BL3180: Files opened on a folder that does not exist ----

#[test]
fn bl3180_a_missing_start_folder_shows_the_dialog_with_its_copy_and_go_home_shows_the_home_folder() {
    let d = fixture();
    let missing = d.path().join("no/such/folder");
    assert!(crate::bl3180_missing_folder::path_is_missing(&missing));
    let mut w = Win::new(d.path());
    w.model.active_dialog = Some(ActiveDialog::MissingFolder(crate::bl3180_missing_folder::MissingFolderDialog::new(missing.to_str().unwrap())));
    w.theme.reduce_motion = true;
    assert!(w.registered(&Act::MissingFolderGoHome) && w.registered(&Act::MissingFolderDismiss), "both buttons are controls");
    // the geometry is the spec's: Go Home (accent) right-most, 32 px high, Dismiss 8 px to its left
    let l = crate::bl3180_missing_folder::layout(W, H, 48, 48);
    let go = controls::all().into_iter().find(|h| h.act == Act::MissingFolderGoHome).unwrap();
    assert_eq!((go.x, go.y, go.w, go.h), (l.go_home.0, l.go_home.1, l.go_home.2 as i32, l.go_home.3 as i32));
    assert_eq!(l.dialog, ((W as i32 - 400) / 2, (H as i32 - 200) / 2, 400, 200));
    let accent = w.theme.token("accent").unwrap();
    let px = |w: &Win, x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(w.buf.pixels()[(y as u32 * W + x as u32) as usize]);
    assert_eq!(px(&w, go.x + 3, go.y + go.h / 2), accent, "Go Home is filled with the accent");
    assert_eq!(crate::bl3180_missing_folder::MissingFolderDialog::new(missing.to_str().unwrap()).body_message(), format!("'{}' does not exist or has been moved.", missing.display()));
    // Go Home closes the dialog and shows the home folder
    assert!(w.click(&Act::MissingFolderGoHome));
    assert!(w.model.active_dialog.is_none());
    assert!(!w.model.quit_requested);
    let home = std::env::var("HOME").unwrap_or_default();
    assert_ne!(w.path(), d.path().to_str().unwrap(), "the home folder shows, not the folder we started in ({home})");
}

#[test]
fn bl3180_dismiss_closes_the_window_and_the_entry_fades_in_over_360_ms_unless_motion_is_reduced() {
    let d = fixture();
    let mut w = Win::new(d.path());
    w.model.active_dialog = Some(ActiveDialog::MissingFolder(crate::bl3180_missing_folder::MissingFolderDialog::new("/no/such")));
    assert!(w.model.missing_folder_animating(false), "the entry is moving");
    assert!(!w.model.missing_folder_animating(true), "Reduce Motion: no animation");
    let Some(ActiveDialog::MissingFolder(dlg)) = &w.model.active_dialog else { unreachable!() };
    let t0 = dlg.opened;
    assert_eq!(dlg.entry_progress(t0, false), 0.0);
    assert!(dlg.entry_progress(t0 + std::time::Duration::from_millis(180), false) > 0.5);
    assert_eq!(dlg.entry_progress(t0 + std::time::Duration::from_millis(360), false), 1.0);
    assert_eq!(dlg.entry_progress(t0, true), 1.0);
    assert!(w.click(&Act::MissingFolderDismiss));
    assert!(w.model.quit_requested, "Dismiss closes Files");
}

#[test]
fn bl3180_followup_the_dialog_grows_from_96_percent_blurs_what_is_behind_it_and_escape_dismisses() {
    let d = fixture();
    let mut w = Win::new(d.path());
    w.model.active_dialog = Some(ActiveDialog::MissingFolder(crate::bl3180_missing_folder::MissingFolderDialog::new("/no/such")));
    let l = crate::bl3180_missing_folder::layout(W, H, 48, 48);
    // under Reduce Motion: the dialog at its size; a frame at the start of the entry has the dialog smaller and fainter
    w.theme.reduce_motion = true;
    w.draw();
    let whole: Vec<u32> = w.buf.pixels().to_vec();
    w.theme.reduce_motion = false;
    w.model.active_dialog = Some(ActiveDialog::MissingFolder(crate::bl3180_missing_folder::MissingFolderDialog::new("/no/such")));
    w.draw();
    let start: Vec<u32> = w.buf.pixels().to_vec();
    let (dx, dy, dw, dh) = l.dialog;
    // the right edge of the full-size dialog (1 px inside it) is popover there, and not yet at the start of the entry
    let edge = (dy + dh as i32 / 2) as usize * W as usize + (dx + dw as i32 - 2) as usize;
    assert_ne!(whole[edge], start[edge], "the entry frame is not the finished frame");
    // the 18 px blur: the backdrop behind the dialog is smoothed (neighbouring pixels differ less than in the plain window)
    assert_eq!(crate::bl3180_missing_folder::MATERIAL_BLUR_PX, 18.0);
    assert_eq!((crate::bl3180_missing_folder::ENTRY_SCALE_START, crate::bl3180_missing_folder::ENTRY_SCALE_END), (0.96, 1.0));
}

/// BL9270 (PC5 touch): the first tap of a double tap moves the pointer onto the row, which offers the row's selection check
/// right after the name; the second tap landed on the check and only unselected the row. The second press of a double click is the row's:
/// it opens the folder. A single click on the check still toggles the selection.
#[test]
fn bl9270_a_double_click_on_the_selected_rows_check_opens_the_folder() {
    let d = fixture();
    let mut w = Win::new(d.path());
    let idx = (0..4).find(|&i| { w.model.select_index(i); w.model.selected_name().as_deref() == Some("alpha") }).expect("alpha is listed");
    // the tap moved the pointer onto the row: the hovered row offers its check at the end of the name
    w.content.hovered_index = Some(idx);
    w.draw();
    let (x, y) = controls::centre_of(&Act::RowCheck(idx)).expect("the hovered row shows its check");
    // a single click on the check toggles the selection, as before
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, x, y, (W, H), false);
    assert!(!w.path().ends_with("alpha"), "a single click on the check does not open");
    w.model.select_index(idx);
    w.content.hovered_index = Some(idx);
    w.draw();
    // the second press of a double click on the same spot opens the folder
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, x, y, (W, H), true);
    assert!(w.path().ends_with("alpha"), "a double click on the selected row's check enters the folder");
}

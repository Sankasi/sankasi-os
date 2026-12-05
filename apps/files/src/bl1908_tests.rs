//! BL1908: Quick access: up to eight pinned folders, added from the context menu, reordered with Alt+Up/Down, removed from the
//! row's menu, saved per user.
use crate::controls::Act;
use crate::dialogs::ActiveDialog;
use crate::model::FileModel;
use crate::sidebar::Sidebar;
use crate::view::ContextAction;
use sankasi_toolkit::focus::KEY_TAB;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn add_via_menu(m: &mut FileModel, name: &str) {
    let i = m.entries().iter().position(|e| e.name == name).unwrap();
    m.select_index(i);
    assert!(m.open_context_menu(10, 10));
    let at = m.context_menu.as_ref().unwrap().items.iter().position(|it| it.action == ContextAction::AddQuickAccess).expect("folders offer Add to Quick access");
    m.context_menu_move(at as i32);
    m.context_menu_activate();
}

#[test]
fn bl1908_nine_folders_the_ninth_is_refused_reorder_by_key_remove_and_reload_from_disk() {
    let cfg = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", cfg.path());
    let base = tempfile::tempdir().unwrap();
    for i in 1..=9 {
        std::fs::create_dir(base.path().join(format!("f{i}"))).unwrap();
    }
    std::fs::write(base.path().join("file.txt"), "x").unwrap();
    let mut m = FileModel::new();
    m.navigate_to(base.path().to_str().unwrap());

    // a file's menu has no such item
    let i = m.entries().iter().position(|e| e.name == "file.txt").unwrap();
    m.select_index(i);
    m.open_context_menu(10, 10);
    assert!(!m.context_menu.as_ref().unwrap().items.iter().any(|it| it.action == ContextAction::AddQuickAccess));
    m.close_context_menu();

    for i in 1..=8 {
        add_via_menu(&mut m, &format!("f{i}"));
        assert!(m.error_message.is_none(), "{:?}", m.error_message);
    }
    assert_eq!(crate::quick_access::load().len(), 8);
    add_via_menu(&mut m, "f9");
    let msg = m.error_message.clone().expect("the ninth is refused with a message");
    assert!(msg.contains("holds 8 folders"), "{msg}");
    assert_eq!(crate::quick_access::load().len(), 8, "nothing was added");
    assert!(!crate::quick_access::load().contains(&base.path().join("f9")));

    // the sidebar lists them in order, as places
    let mut sb = Sidebar::new();
    let order: Vec<_> = (1..=8).map(|i| base.path().join(format!("f{i}"))).collect();
    assert_eq!(sb.quick_paths(), order);

    // Alt+Up on the focused f3 moves it above f2
    let theme = Theme::dark();
    let mut ff = crate::focusnav::FilesFocus::new();
    let draw = |sb: &Sidebar, ff: &mut crate::focusnav::FilesFocus| {
        let mut buf = sankasi_toolkit::render::Renderer::new(1200, 1000);
        crate::draw_frame(&mut buf, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), &FileModel::new(), sb, &crate::toolbar::Toolbar::new(), &crate::view::ContentView::new());
        ff.sync();
    };
    draw(&sb, &mut ff);
    let mods = sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false };
    let target = base.path().join("f3").to_string_lossy().into_owned();
    let mut found = false;
    for _ in 0..200 {
        ff.key(KEY_TAB, &mods);
        if let Some((Act::Place(p, _), _)) = ff.focused_visible_act() {
            if p == target { found = true; break; }
        }
    }
    assert!(found, "f3 is reachable by keyboard");
    assert!(crate::quick_reorder_key(&mut sb, &ff, 103), "Alt+Up moves the focused Quick access row");
    let mut want = order.clone();
    want.swap(1, 2);
    assert_eq!(sb.quick_paths(), want);
    assert_eq!(crate::quick_access::load(), want, "and the order is saved");
    assert!(crate::quick_reorder_key(&mut sb, &ff, 108), "Alt+Down moves it back");
    assert_eq!(sb.quick_paths(), order);
    // the first row cannot move up
    let first = order[0].to_string_lossy().into_owned();
    draw(&sb, &mut ff);
    let mut ff2 = crate::focusnav::FilesFocus::new();
    draw(&sb, &mut ff2);
    for _ in 0..200 {
        ff2.key(KEY_TAB, &mods);
        if matches!(ff2.focused_visible_act(), Some((Act::Place(p, _), _)) if p == first) { break; }
    }
    assert!(!crate::quick_reorder_key(&mut sb, &ff2, 103), "the top row stays");

    // remove one from its own menu
    let victim = base.path().join("f5");
    m.open_quick_menu(victim.clone(), 20, 20);
    let items = &m.context_menu.as_ref().unwrap().items;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].action, ContextAction::RemoveQuickAccess);
    m.context_menu_activate();
    assert!(m.quick_dirty, "the sidebar is told to reload");
    sb.refresh_bookmarks();
    assert_eq!(sb.quick_paths().len(), 7);
    assert!(!sb.quick_paths().contains(&victim));

    // a fresh sidebar reloads the saved order from disk
    let again = Sidebar::new();
    let expect: Vec<_> = order.iter().filter(|p| **p != victim).cloned().collect();
    assert_eq!(again.quick_paths(), expect);
    // and with room again, the ninth folder can be added
    add_via_menu(&mut m, "f9");
    assert_eq!(crate::quick_access::load().last(), Some(&base.path().join("f9")));
    let _ = ActiveDialog::EmptyTrash { count: 0 };
}

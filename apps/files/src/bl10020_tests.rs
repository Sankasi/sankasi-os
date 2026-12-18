//! BL10020 (owner/files-row-magnifier): a hovered row has nothing at its end; Quick Look is Space and the context menu.

use crate::controls::{self, Act};
use crate::model::FileModel;
use crate::view::{list_columns, ContentView, ContextAction, ContextMenuItem, LIST_HEADER_H, LIST_ROW_H};
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn folder_of_files() -> (tempfile::TempDir, FileModel) {
    let d = tempfile::tempdir().unwrap();
    for n in ["a.txt", "b.txt", "c.txt"] {
        std::fs::write(d.path().join(n), n).unwrap();
    }
    let mut m = FileModel::new();
    m.navigate_to(d.path().to_str().unwrap());
    (d, m)
}

#[test]
fn a_hovered_row_paints_no_trailing_icon() {
    let (d, m) = folder_of_files();
    let (w, h) = (1200i32, 400i32);
    for theme in [Theme::dark(), Theme::light()] {
        let mut v = ContentView::new();
        v.hovered_index = Some(1);
        let mut b = Renderer::new(w as u32, h as u32);
        b.clear(theme.panel);
        controls::clear();
        v.draw(&mut b, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, w as u32, h as u32, m.entries(), "", d.path().to_str().unwrap(), None, None);
        let ry = LIST_HEADER_H + LIST_ROW_H;
        // the row's last 48 px, inside its rounded end: one flat hover colour
        let mut colours = std::collections::BTreeSet::new();
        for y in ry + 5..ry + LIST_ROW_H - 5 {
            for x in w - 64..w - 16 {
                colours.insert(b.pixels()[(y * w + x) as usize]);
            }
        }
        assert_eq!(colours.len(), 1, "dark {}: something is drawn at the end of the hovered row: {colours:x?}", theme.dark);
        let in_row: Vec<_> = controls::all().into_iter().filter(|c| c.y >= ry - 4 && c.y < ry + LIST_ROW_H).collect();
        assert!(in_row.iter().all(|c| matches!(c.act, Act::RowCheck(1)) && c.x < list_columns(0, w).0), "the only hover control is the leading checkbox");
    }
}

#[test]
fn quick_look_stays_in_the_context_menu_for_files() {
    let (_d, mut m) = folder_of_files();
    let items = ContextMenuItem::default_menu(false);
    let at = items.iter().position(|i| i.label == "Quick Look").expect("Quick Look is in a file's menu");
    assert!(!ContextMenuItem::default_menu(true).iter().any(|i| i.action == ContextAction::QuickLook), "a folder has no Quick Look");
    m.select_index(1);
    assert!(m.open_context_menu(300, 200));
    let menu = m.context_menu.as_mut().unwrap();
    menu.selected = menu.items.iter().position(|i| i.action == items[at].action).expect("in the real menu too");
    assert_eq!(m.context_menu_activate(), Some(ContextAction::QuickLook));
    assert!(m.quick_look.is_some(), "it opens Quick Look on the file");
}

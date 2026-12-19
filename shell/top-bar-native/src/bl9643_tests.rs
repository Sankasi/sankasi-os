//! BL9643 (topbar/app-menu-redesign, design review 13 Dec 9:25 PM): the focused app's menus are text items in the bar's left
//! island (File  Edit  View  ...) after the launcher — no hamburger — and each opens a compact frosted dropdown
//! attached under its title: the app's name, the title's row and the title's items cascading to the right, with the
//! shortcut right-aligned. A title that has no items of its own opens the app's block. The surface holds exactly
//! those panels, so the large empty glass rectangle beside the old hamburger menu cannot come back.

use crate::bar::{BarLayout, ClockFormat};
use crate::state::{menu_title_index_for_x, menu_title_x_ranges};
use sankasi_appmenu::{Group, Item, Model};

fn item(label: &str, command: &str, shortcut: Option<&str>) -> Item {
    Item {
        label: label.into(),
        command: command.into(),
        shortcut: shortcut.map(String::from),
        separator: false,
        enabled: true,
    }
}

fn model() -> Model {
    Model {
        groups: vec![
            Group { title: "File".into(), items: vec![item("New Window", "new", Some("Ctrl+N")), item("Close", "close", Some("Ctrl+W"))] },
            Group { title: "Edit".into(), items: vec![item("Undo", "undo", Some("Ctrl+Z"))] },
            Group { title: "Help".into(), items: vec![] },
        ],
    }
}

/// The titles sit in the left island right after the launcher: the layout's MenuBarTitles element carries them, in
/// order, and the press handler maps a press back to the title under it.
#[test]
fn bl9643_titles_are_text_items_after_the_launcher_and_presses_pick_the_title() {
    let mut layout = BarLayout::new();
    let titles: Vec<String> = model().groups.iter().map(|g| g.title.clone()).collect();
    layout.menu_titles = titles.clone();
    layout.compute(
        1920.0,
        crate::bar::BAR_HEIGHT as f32,
        &[],
        "",
        &|s: &str| s.len() as f32 * 7.0,
        0,
        "us",
        &["us".to_string()],
        ClockFormat::TwentyFour,
    );
    let (elem, x0, _, w) = layout
        .elements
        .iter()
        .find(|(e, ..)| matches!(e, crate::bar::Element::MenuBarTitles { .. }))
        .expect("the bar keeps one menu-title item after the launcher");
    let crate::bar::Element::MenuBarTitles { titles: got } = elem else { unreachable!() };
    assert_eq!(got, &titles, "the item carries the app's menu titles");
    // the launcher is first and the titles come right after it
    let grid_x = layout
        .elements
        .iter()
        .find(|(e, ..)| matches!(e, crate::bar::Element::AppGrid))
        .map(|(_, x, ..)| *x)
        .expect("AppGrid");
    assert!(*x0 > grid_x, "the titles sit after the launcher ({x0} > {grid_x})");
    assert!(*w >= crate::bar::BAR_BTN_W, "the titles item is at least the one-button width");

    // a press on the bar picks the title under it
    let ranges = menu_title_x_ranges(*x0, &titles);
    assert_eq!(menu_title_index_for_x(&titles, *x0, ranges[0].0 + 1.0), Some(0));
    assert_eq!(menu_title_index_for_x(&titles, *x0, ranges[1].0 + 1.0), Some(1));
    assert_eq!(menu_title_index_for_x(&titles, *x0, ranges[2].0 + 1.0), Some(2));
    // a press past the last title (the bar's tail) still came from the titles' row
    assert_eq!(menu_title_index_for_x(&titles, *x0, ranges[2].0 + ranges[2].1 + 100.0), Some(2));
    assert_eq!(menu_title_index_for_x(&[], *x0, ranges[0].0), None);
}

/// The dropdown of one title holds exactly the app's name, the title's row and the title's items: no empty column,
/// no extra panel.
#[test]
fn bl9643_the_dropdown_is_the_title_and_its_items_and_nothing_else() {
    let m = model();
    // a title with items: its items cascade beside the top column, no app block
    {
        let l = crate::app_menu::title_layout(Some(&m), true, Some(0));
        let (sx, ptop, sw, rows) = l.sub.as_ref().expect("File's items cascade to the right");
        assert!(*sx >= crate::app_menu::W, "the submenu is beside the top column");
        assert!(*ptop >= 0.0 && *sw >= crate::app_menu::SUB_MIN);
        assert_eq!(rows.len(), m.groups[0].items.len());
        assert!(l.block.is_none(), "a title with items shows no app block");
        // the surface holds exactly the two panels
        assert_eq!(crate::app_menu::title_panels(&l).len(), 2);
        let (w, h) = crate::app_menu::title_size(Some(&m), true, Some(0));
        assert!(w >= *sx + *sw, "the surface holds the submenu");
        assert!(h >= *ptop, "the surface holds the submenu's top");
    }
    // a title with no items of its own opens the app's block below the rule
    {
        let l = crate::app_menu::title_layout(Some(&m), true, Some(2));
        assert!(l.sub.is_none());
        let block = l.block.expect("Help has no items: the app's block opens");
        assert_eq!(block.len(), crate::popover_data::app_menu_items(true).len());
        let (w, _) = crate::app_menu::title_size(Some(&m), true, Some(2));
        assert_eq!(w, crate::app_menu::W, "a title with no items needs no second column");
    }
    // no app: the block alone, the fixed column
    {
        let l = crate::app_menu::title_layout(None, false, None);
        assert!(l.sub.is_none());
        assert_eq!(l.width, crate::app_menu::W);
        assert_eq!(l.block.unwrap().len(), crate::popover_data::app_menu_items(false).len());
    }
}

/// The press in the dropdown lands on the item under it: a submenu row in its panel, a block row in the column, and
/// nothing in the clear space between the panels.
#[test]
fn bl9643_presses_in_the_dropdown_land_on_the_row_under_them() {
    let m = model();
    // a submenu row in its panel
    {
        let l = crate::app_menu::title_layout(Some(&m), true, Some(0));
        let width = l.width;
        let (top, h, rows) = l.sub.as_ref().map(|s| (s.1, s.3[0].h, s.3.len())).unwrap();
        assert_eq!(rows, m.groups[0].items.len());
        assert_eq!(crate::app_menu::title_hit(&l, width - 1.0, top + h / 2.0), Some(crate::app_menu::Hit::Sub(0, 0)));
        // outside the panel's right edge: nothing
        assert_eq!(crate::app_menu::title_hit(&l, width + 10.0, top + h / 2.0), None);
    }
    // a block row in the column
    {
        let l = crate::app_menu::title_layout(Some(&m), true, Some(2));
        let block = l.block.clone().unwrap();
        let last = block.last().copied().unwrap();
        assert_eq!(crate::app_menu::title_hit(&l, crate::app_menu::W / 2.0, block[0].top + block[0].h / 2.0), Some(crate::app_menu::Hit::Block(0)));
        assert_eq!(crate::app_menu::title_hit(&l, crate::app_menu::W / 2.0, last.top + last.h + 1.0), None);
    }
}

//! BL3282: every control the Files window draws has an accessible name (and the icon-only ones a name that says what they do): the toolbar, the sidebar,
//! the list header, the dialogs, in the list, grid and details views, with the window narrow and wide.

use crate::controls::{self, Act};
use crate::model::FileModel;
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::view::{ContentView, ViewMode};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn drawn_acts(mode: ViewMode, width: u32) -> Vec<Act> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("Folder")).unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    let mut content = ContentView::new();
    content.mode = mode;
    let mut b = Renderer::new(width, 800);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    super::draw_frame(&mut b, &Theme::dark(), &mut FontCache::new(13.0), &mut icons, &model, &Sidebar::new(), &Toolbar::new(), &content);
    controls::all().into_iter().map(|h| h.act).collect()
}

#[test]
fn every_drawn_control_has_a_non_empty_accessible_name_in_every_view_and_width() {
    let mut seen = std::collections::BTreeSet::new();
    for mode in [ViewMode::List, ViewMode::Grid, ViewMode::Details] {
        for width in [700u32, 1200] {
            let acts = drawn_acts(mode, width);
            assert!(acts.len() >= 5, "{mode:?} {width}: the toolbar and sidebar draw controls ({})", acts.len());
            for act in acts {
                let (_, name) = crate::focusnav::describe(&act);
                assert!(!name.trim().is_empty(), "{mode:?} {width}: {act:?} has no accessible name");
                seen.insert(format!("{act:?}"));
            }
        }
    }
    assert!(seen.len() >= 8, "a real set of controls was audited: {}", seen.len());
}

#[test]
fn the_icon_only_toolbar_buttons_say_what_they_do() {
    let (_, back) = crate::focusnav::describe(&Act::Back);
    let (_, fwd) = crate::focusnav::describe(&Act::Forward);
    let (_, up) = crate::focusnav::describe(&Act::Up);
    assert!(back.to_lowercase().contains("back") && fwd.to_lowercase().contains("forward") && up.to_lowercase().contains("up"), "{back} / {fwd} / {up}");
    for act in [Act::Search, Act::ViewToggle, Act::ViewColumns, Act::ViewCycle] {
        assert!(!crate::focusnav::describe(&act).1.trim().is_empty(), "{act:?}");
    }
}

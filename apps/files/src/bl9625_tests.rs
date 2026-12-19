//! BL9625 (astra58/files-typeahead-discovery): typing over the listing moves the selection to the first name under the
//! prefix and stepping the same letter again moves it to the next one, wrapping at the end — while the listing keeps its
//! row count — and the active prefix is drawn as a 28 px capsule of its own width for the second it stays active.
//!
//! The selection is driven through `FileModel::type_ahead` (the model's own entry, the one main.rs's text handler calls)
//! and the capsule is read off the frame `draw_frame` presents.

use crate::model::FileModel;
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::typeahead;
use crate::view::ContentView;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::path::{Path, PathBuf};

const W: u32 = 1200;
const H: u32 = 800;
/// The names typed over: three under "a", one under "b".
const NAMES: [&str; 4] = ["apple", "apricot", "avocado", "banana"];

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
    fn new() -> Win {
        Win {
            model: FileModel::new(),
            sidebar: Sidebar::new(),
            toolbar: Toolbar::new(),
            content: ContentView::new(),
            buf: Renderer::new(W, H),
            theme: Theme::dark(),
            font: FontCache::new(13.0),
            icons: IconCache::new(),
        }
    }

    /// The window at `dir`: navigate there and draw the frame the event loop presents.
    fn at(dir: &Path) -> Win {
        let mut w = Win::new();
        w.model.navigate_to(dir.to_str().unwrap());
        w.draw();
        w
    }

    fn draw(&mut self) {
        crate::draw_frame(
            &mut self.buf,
            &self.theme,
            &mut self.font,
            &mut self.icons,
            &self.model,
            &self.sidebar,
            &self.toolbar,
            &self.content,
        );
    }

    /// Type `ch` the way the window's text handler does.
    fn type_ahead(&mut self, ch: char) -> bool {
        let changed = self.model.type_ahead(ch);
        self.draw();
        changed
    }

    /// The name of the selected entry.
    fn selected_name(&self) -> Option<String> {
        self.model.selected_index().map(|i| self.model.entries()[i].name.clone())
    }

    /// The rows the listing shows.
    fn rows(&self) -> usize {
        self.model.entries().len()
    }

    /// The capsule's rectangle as the drawn frame placed it, in window coordinates.
    fn capsule(&self) -> Option<(i32, i32, i32, i32)> {
        let body_w = W as i32 - crate::layout::sidebar_w() as i32;
        let content_y = crate::content_top(&self.model);
        typeahead::rect(&self.model, &self.content, &self.font, crate::layout::sidebar_w() as i32, content_y, body_w)
    }
}

/// A directory of the four names under the test thread's HOME (`crate::tenv`), removed with it.
fn listing() -> PathBuf {
    let home = crate::tenv::var("HOME").expect("the test harness points HOME at a directory");
    let dir = PathBuf::from(&home).join("bl9625-listing");
    std::fs::create_dir_all(&dir).expect("the listing directory can be made under HOME");
    for name in NAMES {
        std::fs::write(dir.join(format!("{name}.txt")), name).expect("a file per name");
    }
    dir
}

/// BL9625: typing a known prefix selects the first name under it; repeating the letter steps to the next name under the
/// same prefix and wraps at the end, while the listing keeps its rows and is never filtered.
#[test]
fn bl9625_a_repeated_letter_steps_through_the_matches_without_filtering() {
    let dir = listing();
    let mut w = Win::at(&dir);
    let rows = w.rows();
    assert_eq!(rows, NAMES.len(), "the directory holds the {} names", NAMES.len());
    let under_a: Vec<&str> = w
        .model
        .entries()
        .iter()
        .map(|e| e.name.as_str())
        .filter(|n| n.to_ascii_lowercase().starts_with('a'))
        .collect();
    assert_eq!(under_a.len(), 3, "three names start with 'a': {under_a:?}");

    // the first letter: the first name under it
    assert!(w.type_ahead('a'), "the first 'a' moves the selection");
    let first = w.selected_name().expect("a name is selected");
    assert!(first.to_ascii_lowercase().starts_with('a'), "'a' selects {first}, a name under the prefix");
    assert_eq!(w.rows(), rows, "type-ahead did not filter the listing");

    // the same letter again: the next name under the prefix, one step on
    assert!(w.type_ahead('a'), "the repeated 'a' steps to the next match");
    let second = w.selected_name().expect("a name is selected");
    assert_ne!(second, first, "the repeated letter moved the selection off {first}");
    assert!(second.to_ascii_lowercase().starts_with('a'), "the step stayed under the prefix: {second}");
    assert_eq!(w.rows(), rows, "the repeated letter did not filter the listing");
    assert_eq!(
        w.model.search_query_text(),
        "",
        "type-ahead is not a search: the query stays empty"
    );

    // and once more: the third name under the prefix
    assert!(w.type_ahead('a'), "the third 'a' steps again");
    let third = w.selected_name().expect("a name is selected");
    assert_ne!(third, second, "the third press moved the selection off {second}");
    assert_eq!(w.rows(), rows, "the listing still holds every row");

    // and once the matches run out: the walk wraps to the first name under the prefix
    assert!(w.type_ahead('a'), "the fourth 'a' wraps");
    assert_eq!(
        w.selected_name().as_deref(),
        Some(first.as_str()),
        "the walk wrapped back to the first name under the prefix"
    );
    assert_eq!(w.rows(), rows, "the listing still holds every row");
}

/// BL9625: the active prefix is drawn as a capsule of its own measured width, 28 px high, over the listing; a longer
/// prefix widens it, and once the prefix goes quiet there is no capsule.
#[test]
fn bl9625_the_active_prefix_is_a_28_px_capsule_of_its_own_width() {
    let dir = listing();
    let mut w = Win::at(&dir);

    // nothing typed: no capsule, and the listing is drawn bare
    assert!(w.capsule().is_none(), "a quiet listing draws no capsule");
    let bare = w.buf.pixels().to_vec();

    // one letter: a capsule of the prefix's own width, 28 px high, inside the content area
    w.type_ahead('a');
    let (x, y, cw, ch) = w.capsule().expect("the typed prefix has a capsule");
    assert_eq!(ch, typeahead::CAPSULE_H, "the capsule is {} px high", typeahead::CAPSULE_H);
    assert_eq!(ch, 28, "the capsule is 28 px high");
    let text = w.font.measure("a").ceil() as i32;
    assert_eq!(cw, text + 2 * typeahead::PAD_X, "the capsule is measured to its own prefix");
    assert!(cw >= typeahead::MIN_W, "the capsule is never narrower than the {} px target", typeahead::MIN_W);
    assert_eq!(x, crate::layout::sidebar_w() as i32 + typeahead::GUTTER, "the capsule sits inside the content area");
    assert!(y > 0 && x + cw <= W as i32, "the capsule ({x}, {y}, {cw}, {ch}) is inside the window");

    // the frame really carries it: the pixels inside the capsule are no longer the bare listing's
    let changed = (0..ch)
        .filter(|dy| {
            let row = (y + dy) as u32 * W;
            let px = |x: u32| w.buf.pixels()[(row + x) as usize];
            (0..cw as u32).any(|dx| px(x as u32 + dx) != bare[(row + x as u32 + dx) as usize])
        })
        .count();
    assert!(changed > 0, "the drawn frame shows the capsule: no pixel inside it changed");

    // a longer prefix widens the same capsule
    w.type_ahead('p');
    let (_, _, wider, _) = w.capsule().expect("the longer prefix has a capsule");
    assert!(wider > cw, "'ap' ({wider} px) is wider than 'a' ({cw} px)");

    // and it goes quiet with the prefix: after the second has passed there is no capsule again
    std::thread::sleep(std::time::Duration::from_millis(1100));
    assert_eq!(w.model.type_ahead_prefix(), "", "the prefix has gone quiet");
    assert!(w.capsule().is_none(), "a quiet prefix draws no capsule");
    assert_eq!(w.rows(), NAMES.len(), "the listing was never filtered");
}

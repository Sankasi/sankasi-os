//! BL9622 (astra58/files-ancestor-navigation): the ancestor path of a nested location is a row of capsules — each one
//! measured to its own label, 28 px high, 8 px apart — and the middle ancestors collapse into one 28 px overflow target
//! when the location bar cannot show them all.
//!
//! Everything here runs on the shipped path: the window is drawn by `draw_frame` (the frame the event loop presents),
//! every click goes through `dispatch_click` (the event loop's own entry) and the move happens in `controls::perform`.

use crate::controls::{self, Act};
use crate::model::FileModel;
use crate::sidebar::Sidebar;
use crate::toolbar::{self, Toolbar, CRUMB_GAP, CRUMB_H, CRUMB_MIN_LABEL, CRUMB_PAD_X};
use crate::view::ContentView;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::path::{Path, PathBuf};

/// The overflow target's label.
const ELLIPSIS: &str = "\u{2026}";

/// A window wide enough for the whole path: every ancestor gets a capsule of its own.
const WIDE: u32 = 1920;
/// A window whose location bar is too narrow for the whole path: the middle ancestors collapse.
const NARROW: u32 = 800;
const H: u32 = 900;

/// Four nested directories under the test thread's HOME, so the location bar reads "Home / l1 / l2 / l3 / l4".
struct Levels {
    home: String,
    l1: PathBuf,
    l2: PathBuf,
    l3: PathBuf,
    l4: PathBuf,
}

impl Levels {
    /// The five places the bar names for the deepest level: HOME itself is the first capsule ("Home").
    fn shown(&self) -> Vec<String> {
        vec![
            self.home.clone(),
            self.l1.to_str().unwrap().to_string(),
            self.l2.to_str().unwrap().to_string(),
            self.l3.to_str().unwrap().to_string(),
            self.l4.to_str().unwrap().to_string(),
        ]
    }
}

/// A fresh tree of four nested directories under the test thread's HOME (`crate::tenv`), removed with it. Every test
/// thread has its own HOME, so the four levels never collide.
fn tree() -> Levels {
    let home = crate::tenv::var("HOME").expect("the test harness points HOME at a directory");
    let l1 = PathBuf::from(&home).join("l1");
    let l2 = l1.join("l2");
    let l3 = l2.join("l3");
    let l4 = l3.join("l4");
    std::fs::create_dir_all(&l4).expect("the tree can be made under HOME");
    std::fs::write(l4.join("x.txt"), "x").expect("a file in the deepest level");
    Levels { home, l1, l2, l3, l4 }
}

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

/// One capsule of the location bar as it was drawn: the path it opens and its hit rectangle.
#[derive(Clone, Debug)]
struct Drawn {
    path: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Win {
    fn new(width: u32) -> Win {
        Win {
            model: FileModel::new(),
            sidebar: Sidebar::new(),
            toolbar: Toolbar::new(),
            content: ContentView::new(),
            buf: Renderer::new(width, H),
            theme: Theme::dark(),
            font: FontCache::new(13.0),
            icons: IconCache::new(),
        }
    }

    /// The window at `dir`: navigate there and draw the frame the event loop presents.
    fn at(dir: &Path, width: u32) -> Win {
        let mut w = Win::new(width);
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

    /// The location bar's capsules, left to right.
    fn bar(&self) -> Vec<Drawn> {
        controls::all()
            .into_iter()
            .filter_map(|h| match h.act {
                Act::Crumb(path) => Some(Drawn { path, x: h.x, y: h.y, w: h.w, h: h.h }),
                _ => None,
            })
            .collect()
    }

    /// The directory the model is in.
    fn here(&self) -> String {
        self.model.current_path_str().to_string()
    }

    /// Click the capsule that opens `path`, through the event loop's own entry, and redraw.
    fn click_path(&mut self, path: &str) {
        let hit = controls::all()
            .into_iter()
            .find(|h| matches!(h.act, Act::Crumb(ref p) if p == path))
            .unwrap_or_else(|| panic!("no capsule opens {path}; the bar shows {:?}", self.bar()));
        let (x, y) = (hit.x + hit.w / 2, hit.y + hit.h / 2);
        let (bw, bh) = self.buf.size();
        assert!(
            crate::dispatch_click(&mut self.model, &mut self.sidebar, &mut self.toolbar, &mut self.content, x, y, (bw, bh), false),
            "the click on {path} reached no control"
        );
        self.draw();
    }
}

/// BL9622: four levels deep, every ancestor is a capsule of its own; activating each one shows that directory, and the
/// bar that is redrawn afterwards agrees with it.
#[test]
fn bl9622_four_levels_deep_each_ancestor_capsule_opens_it_and_the_bar_agrees() {
    let t = tree();
    let shown = t.shown();
    let mut w = Win::at(&t.l4, WIDE);

    // four levels deep under Home: one capsule per ancestor, the place itself last
    let bar = w.bar();
    let got: Vec<&str> = bar.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(got, shown.iter().map(|s| s.as_str()).collect::<Vec<_>>()[..], "every ancestor of the four levels has a capsule");
    assert_eq!(bar.last().unwrap().path, t.l4.to_str().unwrap(), "the place the window is in is the last capsule");

    // each ancestor, from the deepest level: activate it, and the directory and the breadcrumb agree
    for (level, ancestor) in [(1, &t.l1), (2, &t.l2), (3, &t.l3)] {
        let want = ancestor.to_str().unwrap().to_string();
        let mut w = Win::at(&t.l4, WIDE);
        w.click_path(&want);
        assert_eq!(w.here(), want, "activating the capsule of level {level} shows that directory");
        let bar = w.bar();
        assert_eq!(
            bar.last().map(|c| c.path.as_str()),
            Some(want.as_str()),
            "the bar redrawn there ends in the directory the window is in"
        );
        assert!(
            bar.iter().take(bar.len() - 1).any(|c| shown[..shown.len() - 1].contains(&c.path)),
            "the ancestors above it are still capsules: {:?}",
            bar.iter().map(|c| c.path.clone()).collect::<Vec<_>>()
        );
    }
}

/// BL9622: the capsules are measured to their own label, 28 px high and 8 px apart, on the shipped draw path.
#[test]
fn bl9622_capsules_are_measured_28_px_high_and_8_px_apart() {
    let t = tree();
    let mut w = Win::at(&t.l4, WIDE);
    let bar = w.bar();
    // at this width the whole path is drawn, so the capsules and the path's segments are the same list, in order
    let labels: Vec<String> = toolbar::breadcrumb_paths(&w.here()).into_iter().map(|(l, _)| l).collect();
    assert_eq!(bar.len(), labels.len(), "the whole path is shown at {WIDE} px: {labels:?}");
    for (i, (c, label)) in bar.iter().zip(&labels).enumerate() {
        assert_eq!(c.h, CRUMB_H, "{label}: the capsule is {} px high", CRUMB_H);
        assert!(c.h >= 28, "{label}: at least the 28 px target the shared hit map asks of a control");
        assert_eq!(c.w, toolbar::crumb_width(&w.font, label), "{label}: the capsule is measured to its own label");
        assert!(
            c.w >= CRUMB_MIN_LABEL + 2 * CRUMB_PAD_X,
            "{label}: {} px wide at least",
            CRUMB_MIN_LABEL + 2 * CRUMB_PAD_X
        );
        if i > 0 {
            let gap = c.x - (bar[i - 1].x + bar[i - 1].w);
            assert_eq!(gap, CRUMB_GAP, "the capsules are {} px apart (between {label} and {})", CRUMB_GAP, labels[i - 1]);
        }
    }
}

/// BL9622: a location bar too narrow for the whole path collapses the middle ancestors into ONE overflow target, 28 px
/// high, which opens the parent of the place the window is in.
#[test]
fn bl9622_a_narrow_bar_collapses_the_middle_ancestors_into_one_target() {
    let t = tree();
    let shown = t.shown();
    let parent = t.l3.to_str().unwrap().to_string();

    // the layout: the first ancestor, one target for the middle ones and the place itself
    let font = FontCache::new(13.0);
    let segments: Vec<(String, String)> = toolbar::breadcrumb_paths(&shown[4]).into_iter().collect();
    let room = 164; // the location bar of an 800 px window
    let placed = toolbar::place_breadcrumbs(&font, &segments, room);
    let labels: Vec<&str> = placed.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["Home", ELLIPSIS, "l4"], "the middle ancestors collapse into one target");
    assert_eq!(placed[1].path, parent, "the target opens the parent of the place the window is in");
    for c in &placed {
        assert_eq!(c.w, toolbar::crumb_width(&font, &c.label), "{}: measured to its label", c.label);
    }
    for pair in placed.windows(2) {
        assert_eq!(pair[1].x - (pair[0].x + pair[0].w), CRUMB_GAP, "the capsules are {} px apart", CRUMB_GAP);
    }

    // and on the shipped path: the target is drawn 28 px high between the two ends, and activating it steps up
    let mut w = Win::at(&t.l4, NARROW);
    let bar = w.bar();
    assert!(bar.len() < shown.len(), "the {NARROW} px bar cannot show all five: {bar:?}");
    assert_eq!(bar.len(), 3, "the first ancestor, the one overflow target and the place itself: {bar:?}");
    assert_eq!(bar[0].path, shown[0], "the first ancestor is still a capsule");
    assert_eq!(bar[2].path, shown[4], "the place the window is in is still a capsule");
    let target = &bar[1];
    assert_eq!(target.h, CRUMB_H, "the overflow target is {} px high", CRUMB_H);
    assert_eq!(target.path, parent, "the target stands in for the middle ancestors and opens their parent");
    w.click_path(&target.path.clone());
    assert_eq!(w.here(), parent, "the overflow target steps up to the parent");
    assert_eq!(w.bar().last().map(|c| c.path.clone()), Some(parent), "the bar agrees with the directory the window is in");
}

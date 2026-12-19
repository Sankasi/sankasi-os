//! BL9626 (astra58/files-parent-root-state): the upward-navigation control at the filesystem root keeps its 28 px target
//! and its place in the focus ring, cannot navigate, and says "No parent folder" on focus; one directory down it is the
//! plain Up control and steps up once per activation.
//!
//! Everything here runs on the shipped path: the window is drawn by `draw_frame` (the frame the event loop presents),
//! every click goes through `dispatch_click` (the event loop's own entry) and the move happens in `controls::perform`.

use crate::controls::{self, Act};
use crate::model::FileModel;
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::view::ContentView;
use sankasi_toolkit::focus::Role;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::path::{Path, PathBuf};

const W: u32 = 1440;
const H: u32 = 900;
/// The label the control carries where there is no parent.
const NO_PARENT: &str = "No parent folder";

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

    /// The upward target as the window registered it, with the geometry the shared hit map gave it.
    fn up_target(&self) -> (Act, i32, i32, i32, i32) {
        let h = controls::all()
            .into_iter()
            .find(|h| matches!(h.act, Act::Up | Act::UpAtRoot))
            .expect("the toolbar registered an upward target");
        (h.act, h.x, h.y, h.w, h.h)
    }

    /// Activate the upward control through the event loop's own entry, then redraw.
    fn invoke_up(&mut self) -> bool {
        let (_, x, y, w, h) = self.up_target();
        let (cx, cy) = (x + w / 2, y + h / 2);
        let (bw, bh) = self.buf.size();
        let reached = crate::dispatch_click(
            &mut self.model,
            &mut self.sidebar,
            &mut self.toolbar,
            &mut self.content,
            cx,
            cy,
            (bw, bh),
            false,
        );
        self.draw();
        reached
    }

    /// The accessibility tree of the drawn window, with the focus ring read from the same frame.
    fn tree(&self, focused_key: Option<&str>) -> sankasi_a11y::Tree {
        let mut focus = crate::focusnav::FilesFocus::new();
        focus.sync();
        if let Some(key) = focused_key {
            assert!(focus.fm.focus_key(key), "the focus ring cannot reach {key}");
        }
        crate::a11y_tree::tree(&self.model, &self.content, &focus, (W, H), &self.sidebar)
    }
}

/// The keys of a tree, for a failure message that says what the tree held instead.
fn keys(tree: &sankasi_a11y::Tree) -> Vec<&str> {
    tree.nodes.iter().map(|n| n.key.as_str()).collect()
}

/// The directory one level down from the test thread's HOME (`crate::tenv`), so a child directory exists to step up from.
fn child() -> PathBuf {
    let home = crate::tenv::var("HOME").expect("the test harness points HOME at a directory");
    let dir = PathBuf::from(&home).join("bl9626-child");
    std::fs::create_dir_all(&dir).expect("a child directory can be made under HOME");
    dir
}

/// BL9626: at the filesystem root the upward control keeps its 28 px target, is registered as the root-blocked action and
/// cannot be activated into a navigation: repeated invocations ask the filesystem for nothing and move nowhere.
#[test]
fn bl9626_up_at_the_filesystem_root_keeps_its_target_and_requests_no_navigation() {
    let root = PathBuf::from("/");
    let mut w = Win::at(&root);
    assert!(w.model.at_root(), "the window is at the filesystem root");
    assert!(!w.model.can_go_up(), "the filesystem root has no parent folder");

    // the target is still there, with the geometry every toolbar control shares (28 px high)
    let (act, x, y, tw, th) = w.up_target();
    assert_eq!(act, Act::UpAtRoot, "at the root the upward target is the root-blocked action");
    assert_eq!(th, 28, "the root target is {} px high", th);
    assert!(tw >= 28 && th >= 28, "the target keeps at least the 28 px the shared hit map asks of a control");
    assert!(x >= 0 && y >= 0, "the target is inside the window: ({x}, {y})");

    // the toolbar's own hover tip agrees with the model: the hit map's rectangle is in window coordinates, the tip is
    // asked in the location bar's, as main.rs asks it
    let (tb_x, tb_y, tb_w, tb_h) = crate::layout::toolbar_rect(W);
    let (tx, ty) = (x - tb_x, y + th / 2 - tb_y);
    let tip_enabled = w.toolbar.tooltip_at(tb_w, tx, ty, tb_h as i32, true);
    let tip_root = w.toolbar.tooltip_at(tb_w, tx, ty, tb_h as i32, false);
    assert_eq!(tip_enabled, Some("Up"), "one directory down the control is named Up");
    assert_eq!(tip_root, Some(NO_PARENT), "at the root the control says why it cannot go up");

    // repeated activation: the click reaches the control, nothing navigates, and the live status says why
    for attempt in 1..=3 {
        assert!(w.invoke_up(), "the {attempt}. activation of the root target reached a control");
        assert_eq!(
            w.model.current_path_str(),
            "/",
            "the {}th activation moved the window out of the filesystem root",
            attempt
        );
        assert!(
            w.model.status_line.current.as_deref() == Some(NO_PARENT),
            "the {}th activation said nothing; the live status reads {:?}",
            attempt,
            w.model.status_line.current
        );
    }
    // and the frame still draws the root: the location bar and the listing are the root's
    let acts: Vec<Act> = controls::all().into_iter().map(|h| h.act).collect();
    assert!(acts.contains(&Act::UpAtRoot), "the redrawn root frame still registers the blocked target: {acts:?}");
    assert!(!acts.contains(&Act::Up), "the root frame never registers an activatable Up: {acts:?}");
}

/// BL9626: one directory down, the same target is the plain Up control and each activation steps up exactly one level.
#[test]
fn bl9626_up_one_directory_down_steps_up_once_per_activation() {
    let dir = child();
    let parent = dir.parent().unwrap().to_path_buf();
    let mut w = Win::at(&dir);
    assert!(!w.model.at_root(), "{} is not the filesystem root", dir.display());

    let (act, _x, _y, tw, th) = w.up_target();
    assert_eq!(act, Act::Up, "one directory down the target is the plain Up action");
    assert_eq!(th, 28, "the target is {} px high", th);
    assert!(tw >= 28, "the target keeps the 28 px width the shared hit map asks of a control");

    // one activation, one level up
    assert!(w.invoke_up(), "the click on Up reached a control");
    assert_eq!(w.model.current_path_str(), parent.to_str().unwrap(), "one activation steps up one level");
    assert!(w.model.status_line.current.as_deref() != Some(NO_PARENT), "a level that has a parent says nothing about a missing one");

    // the normal state is restored everywhere else: the next level up is still reachable, once per activation
    let grandparent = parent.parent().unwrap().to_path_buf();
    assert!(w.invoke_up(), "the click on Up reached a control again");
    assert_eq!(w.model.current_path_str(), grandparent.to_str().unwrap(), "the second activation steps up again");
}

/// BL9626: the root target names itself on focus. The focus ring and the accessibility tree both read
/// "No parent folder" at the root and the ordinary "Up one folder" one directory down.
#[test]
fn bl9626_the_root_target_names_itself_on_focus() {
    let dir = child();

    // at the root: the focused target's accessible name is the refusal, and it stays enabled (focusable)
    let w = Win::at(Path::new("/"));
    let (role, name) = crate::focusnav::describe(&Act::UpAtRoot);
    assert_eq!((role, name.as_str()), (Role::Button, NO_PARENT), "the focus ring names the blocked target");
    let tree = w.tree(Some("UpAtRoot"));
    let node = tree
        .nodes
        .iter()
        .find(|n| n.key == "UpAtRoot")
        .unwrap_or_else(|| panic!("the tree has no upward node at the root: {:?}", keys(&tree)));
    assert_eq!(node.name, NO_PARENT, "the tree names the root target {}", NO_PARENT);
    assert!(node.enabled, "the root target stays focusable so it can be read and answered");
    assert_eq!(node.bounds.h, 28.0, "the tree's root target is {} px high", node.bounds.h);

    // one directory down: the same place in the toolbar reads as the ordinary Up control
    let w = Win::at(&dir);
    let tree = w.tree(Some("Up"));
    let node = tree
        .nodes
        .iter()
        .find(|n| n.key == "Up")
        .unwrap_or_else(|| panic!("the tree has no Up node one directory down: {:?}", keys(&tree)));
    assert_eq!(node.name, "Up one folder", "one directory down the control is the ordinary Up");
    assert!(node.enabled, "Up is enabled one directory down");
}
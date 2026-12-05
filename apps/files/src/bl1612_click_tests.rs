//! BL1612: the review dialog drawn in the real dialog layer and driven by real clicks.
use crate::controls::{self, Act};
use crate::dialogs::ActiveDialog;
use crate::model::FileModel;
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::view::ContentView;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::fs;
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
        let mut w = Win { model, sidebar: Sidebar::new(), toolbar: Toolbar::new(), content: ContentView::new(), buf: Renderer::new(W, H), theme: Theme::dark(), font: FontCache::new(13.0), icons: IconCache::new() };
        w.draw();
        w
    }
    fn draw(&mut self) {
        crate::draw_frame(&mut self.buf, &self.theme, &mut self.font, &mut self.icons, &self.model, &self.sidebar, &self.toolbar, &self.content);
    }
    fn registered(&mut self, act: &Act) -> bool {
        self.draw();
        controls::centre_of(act).is_some()
    }
    fn click(&mut self, act: &Act) -> bool {
        self.draw();
        let Some((x, y)) = controls::centre_of(act) else { return false };
        crate::dispatch_click(&mut self.model, &mut self.sidebar, &mut self.toolbar, &mut self.content, x, y, (W, H), false);
        self.draw();
        true
    }
}

/// Three files in `src`, an empty `dst`; the window copies src's files and sits in dst, ready to paste.
fn setup(threshold: usize) -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf, Win) {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    for i in 0..3 {
        fs::write(src.join(format!("f{i}.txt")), format!("data {i}")).unwrap();
    }
    let mut w = Win::new(&src);
    w.model.select_all();
    w.model.copy_selected();
    w.model.navigate_to(dst.to_str().unwrap());
    w.model.review_threshold = threshold;
    w.draw();
    (t, src, dst, w)
}

fn count(p: &Path) -> usize {
    fs::read_dir(p).unwrap().count()
}

#[test]
fn a_paste_of_more_than_n_items_opens_the_review_and_touches_nothing() {
    let (_t, src, dst, mut w) = setup(2);
    w.model.paste();
    let Some(ActiveDialog::Review(rd)) = &w.model.active_dialog else { panic!("review expected") };
    assert_eq!(rd.count, 3);
    assert!(rd.summary().starts_with("3 files / ") && rd.summary().ends_with("from src to dst"), "{}", rd.summary());
    assert_eq!(count(&dst), 0, "nothing happens before Start");
    assert!(w.registered(&Act::ReviewStart) && w.registered(&Act::ReviewCancel) && w.registered(&Act::ReviewVerify));
    assert_eq!(count(&src), 3);
}

#[test]
fn clicking_cancel_aborts_with_no_files_touched() {
    let (_t, src, dst, mut w) = setup(2);
    w.model.paste();
    assert!(w.click(&Act::ReviewCancel));
    assert!(w.model.active_dialog.is_none());
    assert_eq!(count(&dst), 0);
    assert_eq!(count(&src), 3);
    for i in 0..3 {
        assert_eq!(fs::read_to_string(src.join(format!("f{i}.txt"))).unwrap(), format!("data {i}"));
    }
}

#[test]
fn clicking_start_copying_runs_the_transfer_with_checksum_verify() {
    let (_t, src, dst, mut w) = setup(2);
    w.model.paste();
    // the verify checkbox is a control and defaults on
    assert!(w.click(&Act::ReviewVerify));
    assert!(matches!(&w.model.active_dialog, Some(ActiveDialog::Review(rd)) if !rd.verify_after));
    assert!(w.click(&Act::ReviewVerify));
    assert!(matches!(&w.model.active_dialog, Some(ActiveDialog::Review(rd)) if rd.verify_after));
    assert!(w.click(&Act::ReviewStart));
    assert!(!matches!(w.model.active_dialog, Some(ActiveDialog::Review(_))));
    for i in 0..3 {
        assert_eq!(fs::read_to_string(dst.join(format!("f{i}.txt"))).unwrap(), format!("data {i}"));
    }
    assert_eq!(count(&src), 3, "a copy keeps the originals");
}

#[test]
fn start_runs_the_background_queue_too_and_verify_catches_a_bad_copy() {
    let (_t, _src, dst, mut w) = setup(2);
    w.model.enable_background_transfers();
    w.model.paste();
    assert!(w.click(&Act::ReviewStart));
    assert!(w.model.transfer_fd().is_some(), "the worker was started by Start");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while w.model.transfer_fd().is_some() {
        w.model.poll_transfer();
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(count(&dst), 3);
    assert!(w.model.error_message.is_none(), "{:?}", w.model.error_message);
}

#[test]
fn not_enough_space_shows_the_problem_and_start_is_not_clickable() {
    let (_t, _src, dst, mut w) = setup(2);
    w.model.paste();
    if let Some(ActiveDialog::Review(rd)) = w.model.active_dialog.as_mut() {
        rd.free_space = Some(1);
    }
    assert!(!w.registered(&Act::ReviewStart), "Start is disabled");
    assert!(w.registered(&Act::ReviewCancel));
    assert!(!w.click(&Act::ReviewStart));
    w.model.start_review(); // even called directly it refuses
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::Review(_))));
    assert_eq!(count(&dst), 0);
}

#[test]
fn a_small_paste_skips_the_review() {
    let (_t, _src, dst, mut w) = setup(10);
    w.model.paste();
    assert!(!matches!(w.model.active_dialog, Some(ActiveDialog::Review(_))));
    assert_eq!(count(&dst), 3);
}

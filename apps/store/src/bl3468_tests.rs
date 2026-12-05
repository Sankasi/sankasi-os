//! BL3468: the Store side of the update notification: `--update-all` without a window, and `--tab updates` with the 220 ms `base` entry.
use crate::state::{StoreState, Tab};
use crate::store_core::packagekit::{FakePackageKit, PkError};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::Theme;
use std::cell::RefCell;
use std::time::{Duration, Instant};

fn args(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_flags_are_read() {
    assert!(crate::headless::wanted(&args(&["sankasi-store", "--update-all"])));
    assert!(!crate::headless::wanted(&args(&["sankasi-store"])));
    assert_eq!(crate::tab_arg::argument(&args(&["sankasi-store", "--tab", "updates"])), Some(Tab::Updates));
    assert_eq!(crate::tab_arg::argument(&args(&["sankasi-store", "--tab", "nonsense"])), None);
    assert_eq!(crate::tab_arg::argument(&args(&["sankasi-store"])), None);
}

#[test]
fn update_all_without_a_window_updates_every_package_and_posts_how_it_went() {
    let pk = FakePackageKit::new();
    for n in ["a", "b", "c"] {
        pk.set_installed(n, "1");
        pk.add_update(n, "2");
    }
    pk.fail_package("b", PkError::TransactionFailed("broken".into()));
    let posted = RefCell::new(Vec::new());
    let names: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let out = rt.block_on(crate::headless::update_all(&pk, &names, &|t, b| posted.borrow_mut().push((t.to_string(), b.to_string())))).unwrap();
    assert_eq!(out.updated, ["a", "c"]);
    assert_eq!(*posted.borrow(), [("Updates finished".to_string(), "2 updated, 1 failed".to_string())]);
    assert_eq!(pk.installed_packages()["c"], "2");
}

#[test]
fn nothing_pending_says_so_and_touches_nothing() {
    let pk = FakePackageKit::new();
    let posted = RefCell::new(Vec::new());
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(crate::headless::update_all(&pk, &[], &|t, _| posted.borrow_mut().push(t.to_string()))).unwrap();
    assert_eq!(*posted.borrow(), ["Everything is up to date"]);
    assert!(pk.operations().is_empty());
}

#[test]
fn the_store_opens_on_updates_and_the_page_fades_in_over_220ms() {
    let mut s = StoreState::new();
    let t0 = Instant::now();
    s.open_tab_at_launch(Tab::Updates, t0);
    assert_eq!(s.active_tab, Tab::Updates, "on the Updates tab from the first frame");
    assert_eq!(crate::tab_arg::BASE_MS, 220, "base");
    let cover = |ms: u64| s.tab_enter_cover(t0 + Duration::from_millis(ms));
    assert_eq!(cover(0), 1.0);
    assert!(cover(110) > 0.0 && cover(110) < 1.0);
    assert_eq!(cover(220), 0.0, "clear at 220 ms");
    assert!(cover(100) > cover(150), "it only clears");
    assert!(s.is_animating(t0 + Duration::from_millis(100), false));
    assert!(!s.is_animating(t0 + Duration::from_millis(230), false));
    // BL3801 (Store): under Reduce Motion the window focus ease is not an animation either (the app sets it from the theme before drawing)
    sankasi_toolkit::window_focus::set_reduce_motion(true);
    assert!(!s.is_animating(t0 + Duration::from_millis(100), true), "Reduce Motion: no animation");
}

#[test]
fn the_cover_is_drawn_over_the_page_and_gone_when_the_time_is_up() {
    let mut s = StoreState::new();
    let t0 = Instant::now();
    s.open_tab_at_launch(Tab::Updates, t0);
    let frame = |at: Instant, reduce: bool| {
        let mut theme = Theme::dark();
        theme.reduce_motion = reduce;
        let mut buf = Renderer::new(1200, 828);
        let mut font = FontCache::new(13.0);
        crate::draw_frame_at(&mut buf, &theme, &mut font, &s, at);
        buf
    };
    let (start, mid, end, reduced) = (frame(t0, false), frame(t0 + Duration::from_millis(110), false), frame(t0 + Duration::from_millis(230), false), frame(t0, true));
    assert!(start.pixels() != mid.pixels() && mid.pixels() != end.pixels(), "it is part way at 110 ms");
    assert!(reduced.pixels() == end.pixels(), "Reduce Motion: the finished page at once");
}

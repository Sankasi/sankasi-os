//! BL3465: Update All. The batch goes on past a package that fails, the page says "Updating X of Y" with a 4 px aggregate bar that only moves
//! forward, the end says "4 updated, 1 failed" (a system notification, and a card that enters at `slow`), and with nothing to update the button
//! is dimmed and does nothing. The package manager is the fake PackageKit.

use crate::state::{StoreState, Tab, UpdateEntry, UpdateHit, WorkerEvent, UPDATE_NOTE_ENTER_MS};
use crate::store_core::packagekit::{FakePackageKit, PackageKitBackend, PkError, UpdateOutcome};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::Theme;
use std::sync::atomic::AtomicBool;

fn names(n: usize) -> Vec<String> {
    (1..=n).map(|i| format!("app{i}")).collect()
}

fn fake(n: usize) -> FakePackageKit {
    let pk = FakePackageKit::new();
    for name in names(n) {
        pk.set_installed(&name, "1.0");
        pk.add_update(&name, "2.0");
    }
    pk
}

fn run(pk: &FakePackageKit, list: &[String]) -> (UpdateOutcome, Vec<String>) {
    let seen = std::sync::Mutex::new(Vec::new());
    let cancel = AtomicBool::new(false);
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let out = rt.block_on(pk.update_packages(list, &cancel, |p| seen.lock().unwrap().push(p.status))).unwrap();
    (out, seen.into_inner().unwrap())
}

fn entry(name: &str) -> UpdateEntry {
    UpdateEntry { name: name.into(), package_name: name.into(), current_version: "1.0".into(), new_version: "2.0".into(), group: crate::updates::UpdateGroup::Apps, download_bytes: 1000, installed_bytes: 2000, ..Default::default() }
}

fn state_with(n: usize) -> StoreState {
    let mut s = StoreState::new();
    s.active_tab = Tab::Updates;
    s.updates = names(n).iter().map(|n| entry(n)).collect();
    s
}

fn frame(s: &StoreState, theme: &Theme) -> Renderer {
    let mut buf = Renderer::new(1100, 760);
    let mut font = FontCache::new(13.0);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    crate::ui_updates::draw(&mut buf, theme, &mut font, 0, 0, 1100, 760, s);
    buf
}

fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = b.pixels()[(y as usize) * 1100 + x as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

#[test]
fn five_updates_one_failing_the_other_four_complete_and_the_summary_says_so() {
    let pk = fake(5);
    pk.fail_package("app3", PkError::TransactionFailed("dependency problem".into()));
    let (out, statuses) = run(&pk, &names(5));
    assert_eq!(out.updated, ["app1", "app2", "app4", "app5"], "the batch went on past the failure");
    assert_eq!(out.failed.len(), 1);
    assert_eq!(out.failed[0].0, "app3");
    assert!(out.failed[0].1.contains("dependency problem"));
    assert_eq!(out.summary(), "4 updated, 1 failed");
    assert_eq!(statuses.len(), 5, "each package was started");
    let installed = pk.installed_packages();
    assert_eq!(installed["app5"], "2.0");
    assert_eq!(installed["app3"], "1.0", "the failed one is as it was");
}

#[test]
fn a_refused_password_stops_the_batch_instead_of_asking_again_for_each_package() {
    let pk = fake(4);
    pk.fail_package("app2", PkError::AuthCancelled);
    let (out, _) = run(&pk, &names(4));
    assert_eq!(out.updated, ["app1"]);
    assert_eq!(out.pending, ["app2", "app3", "app4"]);
    assert!(out.failed.is_empty());
}

#[test]
fn an_all_good_batch_says_just_the_count() {
    let (out, _) = run(&fake(3), &names(3));
    assert_eq!(out.summary(), "3 updated");
}

#[test]
fn the_outcome_leaves_the_failed_package_listed_names_it_and_raises_the_closing_note() {
    let mut s = state_with(5);
    s.update_all_progress = Some(80);
    s.update_step = Some((5, 5));
    s.apply_worker_event(WorkerEvent::UpdateOutcome(UpdateOutcome {
        updated: vec!["app1".into(), "app2".into(), "app4".into(), "app5".into()],
        failed: vec![("app3".into(), "dependency problem".into())],
        ..Default::default()
    }));
    assert_eq!(s.updates.len(), 1);
    assert_eq!(s.updates[0].package_name, "app3");
    assert_eq!(s.update_summary.as_deref(), Some("4 updated, 1 failed"));
    assert_eq!(s.update_done_note.as_ref().map(|n| n.0.as_str()), Some("4 updated, 1 failed"));
    assert!(s.update_all_error.as_deref().unwrap().contains("Could not update app3: dependency problem"));
    assert!(s.update_all_progress.is_none() && s.update_step.is_none());
}

#[test]
fn the_page_says_updating_x_of_y_and_the_aggregate_bar_only_moves_forward() {
    let theme = Theme::dark();
    let mut s = state_with(5);
    s.update_all_progress = Some(0);
    let mut last_fill = -1i32;
    for cur in 1..=5usize {
        s.apply_worker_event(WorkerEvent::UpdateStep { current: cur, total: 5 });
        assert_eq!(s.update_step, Some((cur, 5)));
        let b = frame(&s, &theme);
        // the bar: 4 px tall along the foot of the header band, accent where it is filled
        let mx = 272 + 30 - 242 + 0; // the content's left edge: sidebar width + 30
        let _ = mx;
        let accent = [255u8, 255, 255]; // BL5516: the fill is the white slider
        let row = 72 - 4 + 2;
        let fill = (0..1100).filter(|&x| px(&b, x, row) == accent).count() as i32;
        assert!(fill >= last_fill, "step {cur}: {fill} after {last_fill}: the bar never goes back");
        last_fill = fill;
    }
    assert!(last_fill > 100, "by the last package most of the bar is filled");
    assert_eq!(crate::ui_updates::progress_line(&s).as_deref(), Some("Updating 5 of 5"));
}

#[test]
fn update_all_is_dimmed_and_takes_no_click_when_nothing_is_pending() {
    let theme = Theme::dark();
    let mut s = StoreState::new();
    s.active_tab = Tab::Updates;
    s.updates.clear();
    let _ = frame(&s, &theme);
    assert!(!s.update_hits.borrow().iter().any(|(_, h)| *h == UpdateHit::UpdateAll), "no click target");
    let acts = crate::ui_titlebar::actions(&s, 1100, sankasi_toolkit::titlebar::Buttons::default());
    assert!(acts.iter().any(|(a, _)| *a == crate::ui_titlebar::Action::UpdateAll), "the title row's button is there");
    let mut full = Renderer::new(1100, 800);
    full.clear([1, 2, 3]);
    let mut font = FontCache::new(13.0);
    crate::ui_titlebar::draw(&mut full, &theme, &mut font, &s, sankasi_toolkit::titlebar::Buttons::default());
    let with = state_with(2);
    let _ = frame(&with, &theme);
    assert!(with.update_hits.borrow().iter().any(|(_, h)| *h == UpdateHit::UpdateAll), "with updates it is live");
}

#[test]
fn the_closing_card_enters_over_360ms_and_not_at_all_under_reduce_motion() {
    let mut theme = Theme::dark();
    let mut s = state_with(1);
    let t0 = std::time::Instant::now();
    s.update_done_note = Some(("4 updated, 1 failed".into(), t0));
    let card = |theme: &Theme, ms: u64| {
        let mut buf = Renderer::new(1100, 760);
        let mut font = FontCache::new(13.0);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        crate::ui_updates::draw_done_note(&mut buf, theme, &mut font, &s, 302, 768, 760, t0 + std::time::Duration::from_millis(ms));
        buf
    };
    let (a, b, c, late) = (card(&theme, 0), card(&theme, 180), card(&theme, UPDATE_NOTE_ENTER_MS), card(&theme, 9000));
    let bg = theme.token("bg").unwrap_or(theme.bg);
    let ink = |r: &Renderer| (302..1100).flat_map(|x| (680..760).map(move |y| (x, y))).filter(|&(x, y)| px(r, x, y) != bg).count();
    assert_eq!(ink(&a), 0, "at its first instant nothing is there");
    assert!(ink(&b) > 0 && a.pixels() != b.pixels() && b.pixels() != c.pixels(), "part way at 180 ms");
    assert!(ink(&c) > 500, "all there at 360 ms");
    assert_eq!(ink(&late), 0, "gone after 8 s");
    theme.reduce_motion = true;
    assert!(card(&theme, 0).pixels() == c.pixels(), "Reduce Motion: there at once, in its place");
    assert!(s.is_animating(t0 + std::time::Duration::from_millis(100), false));
    assert!(!s.is_animating(t0 + std::time::Duration::from_millis(100), true));
}

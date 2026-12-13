//! BL3255: the install queue. A second and third install while one runs wait their turn in the order they were asked for; each waiting app's
//! card shows the empty bar, "Queued" right-aligned where the percentage goes, and a Cancel button that takes it out; the next one starts
//! when the running one ends (also when it failed); the bar follows the percentage over `base` (220 ms).

use crate::state::{ClickAction, StoreState, TxOp, WorkerEvent};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn frame(s: &StoreState, theme: &Theme) -> Renderer {
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1200, 800);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    s.queue_cancel_rects.borrow_mut().clear();
    crate::ui_browse::draw(std::time::Instant::now(), &mut buf, theme, &mut font, 0, 0, 1200, 772, s);
    buf
}

fn plain_apps(s: &StoreState, n: usize) -> Vec<crate::store_core::AppInfo> {
    // apps with no declared permissions: the install starts without the review dialog
    s.browse_apps().into_iter().filter(|a| crate::permissions::normalize(&a.permissions).is_empty() && a.source != crate::store_core::AppSource::Flatpak).take(n).cloned().collect()
}

fn done(s: &mut StoreState, pkg: &str, ok: bool) {
    s.apply_worker_event(WorkerEvent::Done { op: TxOp::Install, pkg: pkg.into(), result: if ok { Ok(()) } else { Err("boom".into()) } });
}

#[test]
fn three_installs_run_one_after_another_in_order_a_failure_does_not_stop_the_rest_and_cancel_takes_one_out() {
    let mut s = StoreState::new_for_test();
    let apps = plain_apps(&s, 4);
    assert!(apps.len() >= 4, "the fixture has enough plain apps");
    let p: Vec<String> = apps.iter().map(|a| a.package_name.clone()).collect();
    assert_eq!(s.request_install(&apps[0]), ClickAction::Install(p[0].clone()), "the first starts");
    assert_eq!(s.request_install(&apps[1]), ClickAction::Redraw, "the second waits");
    assert_eq!(s.request_install(&apps[2]), ClickAction::Redraw);
    assert_eq!(s.request_install(&apps[3]), ClickAction::Redraw);
    assert_eq!(s.queued.iter().cloned().collect::<Vec<_>>(), vec![p[1].clone(), p[2].clone(), p[3].clone()]);
    assert_eq!(s.app_button_state(&apps[1]), ("Queued", false), "a queued app is not installable again");
    assert_eq!(s.request_install(&apps[1]), ClickAction::None);
    assert_eq!(s.queued.len(), 3, "asking twice does not queue twice");
    assert_eq!(s.take_next_install(), None, "one at a time: the first is still running");
    // the person cancels the last one from the queue
    assert!(s.cancel_queued(&p[3]));
    assert!(!s.cancel_queued(&p[3]));
    // the first finishes: the second starts; it fails: the third starts anyway
    done(&mut s, &p[0], true);
    assert_eq!(s.take_next_install(), Some(p[1].clone()));
    assert_eq!(s.installing.as_ref().map(|(p, _, _)| p.clone()), Some(p[1].clone()));
    assert_eq!(s.take_next_install(), None);
    done(&mut s, &p[1], false);
    assert!(s.tx_error.is_some());
    assert_eq!(s.take_next_install(), Some(p[2].clone()), "a failure does not stop the queue");
    done(&mut s, &p[2], true);
    assert_eq!(s.take_next_install(), None, "the queue is empty");
    assert!(s.queued.is_empty() && s.installing.is_none());
}

#[test]
fn a_waiting_apps_card_shows_the_empty_bar_queued_and_a_cancel_that_removes_it() {
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let mut s = StoreState::new_for_test();
    let all = s.browse_apps();
    let (running, waiting) = (all[1].package_name.clone(), all[0].package_name.clone());
    s.installing = Some((running, 50, "Downloading".into()));
    s.progress_anim.set(Some(50), std::time::Instant::now() - std::time::Duration::from_secs(2), false);
    s.queued.push_back(waiting.clone());
    let b = frame(&s, &theme);
    let rects = s.queue_cancel_rects.borrow().clone();
    assert_eq!(rects.len(), 1, "one Cancel, on the waiting card");
    assert_eq!(rects[0].1, waiting);
    let (px, py, pw, ph) = crate::browse_model::card_progress_rect_t(0, 1200, crate::browse_model::grid_top(true));
    let rgb = |x: i32, y: i32| {
        let p = b.pixels()[(y as u32 * b.size_px().0 + x as u32) as usize];
        [(p >> 16) as u8, (p >> 8) as u8, p as u8]
    };
    assert!(!(px..px + pw).any(|x| rgb(x, py + ph / 2) == [255, 255, 255]), "the bar of a waiting app is empty: 0 % (BL5516: the fill is the white slider)");
    // "Queued" is right-aligned above the bar, where the percentage goes
    let raised = sankasi_toolkit::controls::raised(&theme);
    let ink = ((px + pw - 60)..(px + pw)).flat_map(|x| ((py - 18)..(py - 2)).map(move |y| (x, y))).filter(|&(x, y)| rgb(x, y) != raised).count();
    assert!(ink > 20, "the label is drawn at the bar's right end: {ink}");
    // the running app's bar is filled to its 50 %
    let (qx, qy, qw, qh) = crate::browse_model::card_progress_rect_t(1, 1200, crate::browse_model::grid_top(true));
    let fill = (qx..qx + qw).filter(|&x| rgb(x, qy + qh / 2) == [255, 255, 255]).count() as i32;
    assert!(fill > qw * 40 / 100 && fill < qw * 60 / 100, "the running one shows its percentage: {fill} of {qw}");
    // Cancel
    let (cr, _) = (rects[0].0, ());
    assert_eq!(s.handle_click(cr.0 + cr.2 / 2, cr.1 + cr.3 / 2, 1200), ClickAction::Redraw);
    assert!(!s.is_queued(&waiting), "cancelled: out of the queue");
    let _ = frame(&s, &theme);
    assert!(s.queue_cancel_rects.borrow().is_empty());
}

#[test]
fn the_bar_follows_the_percentage_over_the_base_token_220_ms() {
    use crate::design::{ProgressAnim, PROGRESS_GLIDE_MS};
    assert_eq!(PROGRESS_GLIDE_MS, 220.0, "look-and-feel.md section 9 base");
    let t = std::time::Instant::now();
    let mut p = ProgressAnim::default();
    p.set(Some(50), t, false);
    assert!(p.value(t + std::time::Duration::from_millis(219)) < 0.5);
    assert!(p.animating(t + std::time::Duration::from_millis(219)));
    assert_eq!(p.value(t + std::time::Duration::from_millis(220)), 0.5);
    assert!(!p.animating(t + std::time::Duration::from_millis(220)));
}

/// BL3253 (the part that does not need a new page layout): a screenshot fades in over `light.fade` (120 ms, ease-out) the first time it is
/// shown, in a slot that does not change size, and the page is redrawn while it fades; up to eight are shown.
#[test]
fn bl3253_screenshots_fade_in_over_light_fade_without_moving_anything_and_up_to_eight_are_shown() {
    let mut s = StoreState::new_for_test();
    assert_eq!(StoreState::shot_fade_ms(), 120.0, "the light.fade token");
    let t = std::time::Instant::now();
    assert_eq!(s.shot_opacity("https://x/cached.png", t), 1.0, "an image there from the first frame shows at once");
    s.mark_shot_waiting("https://x/1.png");
    assert_eq!(s.shot_opacity("https://x/1.png", t), 0.0, "an image replacing a placeholder starts invisible");
    let mid = s.shot_opacity("https://x/1.png", t + std::time::Duration::from_millis(60));
    assert!(mid > 0.6 && mid < 0.95, "ease-out: well on the way at half the time: {mid}");
    assert_eq!(s.shot_opacity("https://x/1.png", t + std::time::Duration::from_millis(120)), 1.0);
    assert_eq!(s.shot_opacity("https://x/1.png", t + std::time::Duration::from_secs(5)), 1.0, "and stays");
    s.active_tab = crate::state::Tab::AppPage;
    assert!(s.shots_fading(t + std::time::Duration::from_millis(50)));
    assert!(!s.shots_fading(t + std::time::Duration::from_millis(121)));
    assert_eq!(crate::store_core::appstream::MAX_GALLERY_SCREENSHOTS, 8);
}

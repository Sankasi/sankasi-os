//! BL3469: graceful offline mode: the cached catalogue under a 36 px "Offline" banner (warning_surface) that says how old it is, install and update
//! disabled with "Connect to install", and the reconnect restoring everything within `fast` (140 ms).
use crate::offline_banner::{age_label, BANNER_H};
use crate::state::{StoreState, Tab};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::Theme;
use std::time::{Duration, Instant, SystemTime};

fn offline_state(age_secs: u64) -> StoreState {
    let mut s = StoreState::new();
    s.catalog_status.fetched_at = Some(SystemTime::now() - Duration::from_secs(age_secs));
    s.catalog_status.refresh_error = Some("network unreachable".into());
    s
}

fn go_online(s: &mut StoreState) {
    s.catalog_status.refresh_error = None;
}

fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = b.pixels()[(y as usize) * b.size_px().0 as usize + x as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

fn banner(theme: &Theme, age: Option<u64>, alpha: f32) -> Renderer {
    let mut buf = Renderer::new(1200, 300);
    let mut font = FontCache::new(13.0);
    buf.clear(theme.token("panel").unwrap_or(theme.panel));
    crate::offline_banner::draw(&mut buf, theme, &mut font, 200, 1200, age, alpha);
    buf
}

#[test]
fn the_banner_is_36px_in_the_warning_surface_and_says_offline_and_how_old_the_cache_is() {
    assert_eq!(BANNER_H, 36);
    let theme = Theme::dark();
    let b = banner(&theme, Some(2 * 3600), 1.0);
    let want = crate::offline_banner::surface_colour(&theme);
    assert_eq!(px(&b, 900, 10), want, "the banner is the warning surface");
    assert_eq!(px(&b, 900, 35 - 1), want);
    assert_ne!(px(&b, 900, 36), want, "and ends at 36 px");
    let ink = (210..700).flat_map(|x| (0..36).map(move |y| (x, y))).filter(|&(x, y)| px(&b, x, y) != want).count();
    assert!(ink > 300, "the words are drawn ({ink})");
    assert_eq!(age_label(Some(2 * 3600)), "Last updated: 2 h ago");
    assert_eq!(age_label(Some(30)), "Last updated: just now");
    assert_eq!(age_label(Some(5 * 60)), "Last updated: 5 min ago");
    assert_eq!(age_label(Some(3 * 86400)), "Last updated: 3 d ago");
    assert_eq!(age_label(None), "Last updated: unknown");
}

#[test]
fn the_banner_fades_with_its_alpha() {
    let theme = Theme::dark();
    let (full, half, none) = (banner(&theme, Some(60), 1.0), banner(&theme, Some(60), 0.5), banner(&theme, Some(60), 0.0));
    let page = theme.token("panel").unwrap_or(theme.panel);
    assert_eq!(px(&none, 900, 10), page, "alpha 0: nothing");
    assert_ne!(px(&half, 900, 10), px(&full, 900, 10));
    assert_ne!(px(&half, 900, 10), page);
}

fn app_page(s: &mut StoreState) {
    let app = s.catalog.all_by_name().first().map(|a| (*a).clone()).unwrap();
    s.selected_app = Some(app);
    s.active_tab = Tab::AppPage;
}

fn page_frame(s: &StoreState, theme: &Theme) -> Renderer {
    let mut buf = Renderer::new(1100, 760);
    let mut font = FontCache::new(13.0);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    crate::ui_app_page::draw(&mut buf, theme, &mut font, 0, 0, 1100, 760, s);
    buf
}

#[test]
fn install_is_disabled_offline_and_hovering_it_says_connect_to_install() {
    let theme = Theme::dark();
    let mut s = offline_state(7200);
    app_page(&mut s);
    let app = s.selected_app.clone().unwrap();
    assert_eq!(s.app_button_state(&app), ("Install", false), "disabled offline");
    let (bx, by, bw, bh) = crate::browse_model::page_button_rect(1100);
    s.pointer.set((10, 10));
    let away = page_frame(&s, &theme);
    s.pointer.set((bx + bw / 2, by + bh / 2));
    let over = page_frame(&s, &theme);
    let diff = away.pixels().iter().zip(over.pixels()).filter(|(a, b)| a != b).count();
    assert!(diff > 300, "a tooltip appears over the disabled button ({diff})");
    assert_eq!(crate::state::CONNECT_TO_INSTALL, "Connect to install");
}

#[test]
fn update_all_and_the_row_updates_are_disabled_offline_and_ignore_clicks() {
    let theme = Theme::dark();
    let mut s = offline_state(60);
    s.active_tab = Tab::Updates;
    s.updates = vec![crate::state::UpdateEntry { name: "a".into(), package_name: "a".into(), current_version: "1".into(), new_version: "2".into(), ..Default::default() }];
    let mut buf = Renderer::new(1100, 760);
    let mut font = FontCache::new(13.0);
    crate::ui_updates::draw(&mut buf, &theme, &mut font, 0, 0, 1100, 760, &s);
    let r = s.update_hits.borrow().iter().find(|(_, h)| *h == crate::state::UpdateHit::UpdateAll).map(|(r, _)| *r).expect("the button is still drawn");
    assert_eq!(s.handle_click(r.0 + 4, r.1 + 4, 1100), crate::state::ClickAction::None, "no update starts offline");
    assert!(s.update_all_progress.is_none());
    go_online(&mut s);
    crate::ui_updates::draw(&mut buf, &theme, &mut font, 0, 0, 1100, 760, &s);
    assert_eq!(s.handle_click(r.0 + 4, r.1 + 4, 1100), crate::state::ClickAction::UpdateAll, "back online it works");
}

#[test]
fn reconnect_clears_the_banner_over_140ms_and_enables_the_buttons_at_once() {
    let mut s = offline_state(7200);
    app_page(&mut s);
    let app = s.selected_app.clone().unwrap();
    let t0 = Instant::now();
    s.observe_offline(t0);
    assert_eq!(s.offline_banner_alpha(t0), 1.0, "offline from the start: the banner is there");
    go_online(&mut s);
    let t1 = t0 + Duration::from_secs(5);
    s.observe_offline(t1);
    assert_eq!(s.app_button_state(&app), ("Install", true), "Install works the moment the link is back");
    let a = |ms: u64| s.offline_banner_alpha(t1 + Duration::from_millis(ms));
    assert_eq!(a(0), 1.0);
    assert!(a(70) > 0.3 && a(70) < 0.7, "half way at 70 ms: {}", a(70));
    assert_eq!(a(140), 0.0, "gone at 140 ms (fast)");
    assert!(s.is_animating(t1 + Duration::from_millis(100), false));
    assert!(!s.is_animating(t1 + Duration::from_millis(160), false));
    // and the banner comes back the same way when the link goes
    s.catalog_status.refresh_error = Some("network unreachable".into());
    let t2 = t1 + Duration::from_secs(5);
    s.observe_offline(t2);
    assert_eq!(s.offline_banner_alpha(t2), 0.0);
    assert_eq!(s.offline_banner_alpha(t2 + Duration::from_millis(140)), 1.0);
}

#[test]
fn the_cache_age_is_what_the_catalogue_says() {
    let s = offline_state(7200);
    let age = s.cached_age_secs().unwrap();
    assert!((7200..7210).contains(&age), "{age}");
}

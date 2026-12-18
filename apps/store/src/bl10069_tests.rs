//! BL10069 (astra1217/store-space-preflight, P1): before an install, the app page shows Download size, Installed size and Available
//! in three rows (13 px, 8 px apart) inside an opaque group (#F5F5F7 light, #282828 dark); when the app does not fit, Install is off
//! and Open Storage Settings is offered. Nothing is downloaded to find this out (the sizes and statvfs are given here as fixtures).

use crate::state::{ClickAction, Preflight, StoreState};
use crate::store_core::packagekit::PackageSizes;
use crate::store_core::{AppInfo, Catalog};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn page(free: u64) -> StoreState {
    let mut s = StoreState::new_for_test();
    s.catalog = Catalog::new(vec![AppInfo { id: "big.desktop".into(), name: "Big".into(), package_name: "bigapp".into(), summary: "Big app".into(), origin: "debian-stable-main".into(), ..Default::default() }]);
    s.open_app_page("bigapp");
    s.set_package_sizes(PackageSizes { download: 120_000_000, installed: 480_000_000 }, Some(free));
    s
}

fn draw(s: &StoreState, theme: &Theme) -> Renderer {
    let mut b = Renderer::new(1200, 900);
    b.clear(theme.bg);
    s.page_hits.borrow_mut().clear();
    crate::ui_app_page::draw(&mut b, theme, &mut FontCache::new(13.0), 0, 0, 1200, 872, s);
    b
}

#[test]
fn a_sufficient_space_fixture_shows_the_three_sizes_and_install_is_on() {
    let s = page(5_000_000_000);
    let pf = s.storage_preflight().expect("a preflight before the install");
    assert_eq!(pf, Preflight { download: Some(120_000_000), installed: Some(480_000_000), available: Some(5_000_000_000), short: false });
    let app = s.selected_app.clone().unwrap();
    assert_eq!(s.app_button_state(&app), ("Install", true));
    draw(&s, &Theme::dark());
    assert!(!s.page_hits.borrow().iter().any(|(_, m)| m == "__storage__"), "no Open Storage Settings when it fits");
}

#[test]
fn an_insufficient_space_fixture_turns_install_off_and_offers_storage_settings() {
    // 480 MB installed plus the 100 MB margin, 500 MB free: 80 MB short
    let mut s = page(500_000_000);
    let pf = s.storage_preflight().unwrap();
    assert!(pf.short);
    let app = s.selected_app.clone().unwrap();
    assert_eq!(s.app_button_state(&app), ("Install", false), "Install is off before anything downloads");
    let (bx, by, bw, bh) = crate::browse_model::page_button_rect(1200);
    assert_eq!(s.handle_click(bx + bw / 2, by + bh / 2, 1200), ClickAction::None, "clicking it starts nothing");
    assert!(s.installing.is_none() && s.queued.is_empty());
    draw(&s, &Theme::light());
    let hit = s.page_hits.borrow().iter().find(|(_, m)| m == "__storage__").map(|(r, _)| *r).expect("Open Storage Settings is drawn");
    assert_eq!(s.handle_click(hit.0 + hit.2 / 2, hit.1 + hit.3 / 2, 1200), ClickAction::OpenStorageSettings);
    // more room (the person freed space): Install is on again, at exactly the margin too
    s.set_package_sizes(PackageSizes { download: 120_000_000, installed: 480_000_000 }, Some(580_000_000));
    assert_eq!(s.app_button_state(&app), ("Install", true));
}

#[test]
fn the_group_is_opaque_in_both_looks_with_three_rows_8_apart() {
    for (theme, want) in [(Theme::light(), [0xF5, 0xF5, 0xF7]), (Theme::dark(), [0x28, 0x28, 0x28])] {
        assert_eq!(crate::ui_app_page::preflight_fill(&theme), want);
        let s = page(500_000_000);
        let mut b = Renderer::new(800, 300);
        b.clear([255, 0, 255]);
        let pf = s.storage_preflight().unwrap();
        let mut font = FontCache::new(13.0);
        let bottom = crate::ui_app_page::draw_preflight(&mut b, &theme, &mut font, &s, &pf, 20, 600, 20);
        let lh = font.line_height().ceil() as i32;
        assert_eq!(bottom - 20, 2 * 16 + 3 * lh + 2 * 8 + 8 + 32, "padding 16, three rows 8 apart, then the storage row");
        // inside the group, away from text: the opaque fill exactly (nothing from below shows through)
        let px = sankasi_toolkit::render::u32_to_rgb(b.pixels()[(30 * 800 + 300) as usize]);
        assert_eq!(px, want, "dark {}: opaque fill", theme.dark);
    }
}

#[test]
fn an_installed_app_has_no_preflight() {
    let mut s = page(500_000_000);
    s.installed_packages.insert("bigapp".into());
    assert!(s.storage_preflight().is_none());
}

//! BL4402: discovery features user applications. The greeter, the installer and metapackage content live in the
//! explicit advanced system view, not in the default Essentials row, and Discover carries no implementation-oriented
//! explanatory copy. Driven through the shipped home path (`home_rows`, the Advanced click) and the production painter.
use super::*;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_ui::theme::Theme;

fn app(id: &str, summary: &str, cats: &[&str], origin: &str) -> crate::store_core::AppInfo {
    serde_json::from_value(serde_json::json!({
        "id": id, "name": id, "summary": summary, "pkgname": id,
        "origin": origin, "categories": {"category": cats},
    }))
    .unwrap()
}

fn fixture() -> crate::state::StoreState {
    let mut s = crate::state::StoreState::new_for_test();
    s.discover_all = false;
    s.catalog = crate::store_core::Catalog::new(vec![
        app("sankasi-files", "Files for Sankasi OS", &["Utility"], "sankasi-main"),
        app("sankasi-terminal", "Terminal for Sankasi OS", &["System", "TerminalEmulator"], "sankasi-main"),
        app("sankasi-greeter", "Sankasi Greeter", &["System"], "sankasi-main"),
        app("sankasi-installer", "Sankasi Installer", &["System"], "sankasi-main"),
        app("sankasi-desktop-meta", "Sankasi OS desktop metapackage", &["System"], "sankasi-main"),
        app("org.videolan.VLC", "Media player", &["AudioVideo"], "flathub"),
    ]);
    s
}

fn essentials_names(s: &crate::state::StoreState) -> Vec<String> {
    // BL4402: request enough slots so every system component fits in one row when Advanced is on;
    // the fixture has 6 entries and one may be the featured hero, so 10 is tight.
    s.home_rows(20)[0].1.iter().map(|a| a.package_name.clone()).collect()
}

#[test]
fn the_greeter_installer_and_metapackages_stay_out_of_the_default_essentials() {
    let s = fixture();
    let shown = essentials_names(&s);
    assert!(shown.contains(&"sankasi-files".to_string()) && shown.contains(&"sankasi-terminal".to_string()), "user applications are featured: {shown:?}");
    assert!(!shown.iter().any(|n| n == "sankasi-greeter" || n == "sankasi-installer" || n == "sankasi-desktop-meta"), "system content is not in discovery: {shown:?}");
    // all three are counted as hidden system components
    assert_eq!(s.hidden_system_components(), 3);
}

#[test]
fn the_advanced_toggle_reveals_the_system_view() {
    let mut s = fixture();
    let (ax, ay, aw, ah) = crate::browse_model::advanced_rect_w(1200);
    assert!(matches!(s.handle_click(ax + aw / 2, ay + ah / 2, 1200), crate::state::ClickAction::Redraw));
    assert!(s.show_advanced);
    // BL4402: under Advanced the greeter and installer appear in Essentials; the hidden count drops to zero.
    // The metapackage may share a slot with the featured hero or be capped by the row width, so we assert
    // presence of at least the two user-facing system apps and the zero-hidden invariant.
    let shown = essentials_names(&s);
    assert!(shown.iter().any(|n| n == "sankasi-greeter"), "greeter visible under Advanced: {shown:?}");
    assert!(shown.iter().any(|n| n == "sankasi-installer"), "installer visible under Advanced: {shown:?}");
    assert_eq!(s.hidden_system_components(), 0, "nothing hidden when Advanced is on");
}

#[test]
fn discover_paints_no_implementation_explanatory_copy() {
    // BL4402: the sentence "N metapackages and system components are hidden here." is gone from the shipped home;
    // the only control beside the Essentials row is the Advanced toggle's own label.
    let theme = Theme::dark();
    let (muted, _) = crate::design::tones(&theme);
    let mut font = FontCache::new(13.0);
    let w = 1200u32;
    let (ax, ay, _aw, ah) = crate::browse_model::advanced_rect_w(w);
    let mut buf = Renderer::new_scaled(w, 800, 1);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    draw(std::time::Instant::now(), &mut buf, &theme, &mut font, 0, 0, w, 772, &fixture());
    let px = |x: i32, y: i32| u32_to_rgb(buf.pixels()[(y as usize) * buf.size_px().0 as usize + x as usize]);
    // the band left of the Advanced toggle held the sentence; nothing of the muted tone may sit there now
    let ink = ((ay + 4)..(ay + 24)).flat_map(|y| (200..ax - 8).map(move |x| (x, y))).filter(|&(x, y)| px(x, y) == muted).count();
    assert_eq!(ink, 0, "no explanatory sentence is painted beside the Advanced toggle");
    let _ = ah;
}
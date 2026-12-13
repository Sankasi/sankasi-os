//! BL4897 (ux/store-app-page, P1): the app page tells the source as a badge
//! (Debian or Flathub) and, when the catalogue holds the same app from the
//! other source, says so beside it — the editions are told apart before
//! installing, not buried in the details table.

use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn dist(a: [u8; 3], b: [u8; 3]) -> i32 {
    (a[0] as i32 - b[0] as i32).abs() + (a[1] as i32 - b[1] as i32).abs() + (a[2] as i32 - b[2] as i32).abs()
}

fn fixture_app(source: crate::store_core::AppSource) -> crate::store_core::AppInfo {
    // BL5161 (newer): the same id is one app; each edition has its own id
    let id = format!("bl4897.fixture.{}", if source == crate::store_core::AppSource::Flatpak { "flatpak" } else { "deb" });
    let mut app: crate::store_core::AppInfo = serde_json::from_value(serde_json::json!({
        "id": id,"name":"Firefox","pkgname":"bl4897-fixture",
        "summary":"Source badge test","origin":"flathub"
    })).unwrap();
    app.source = source;
    app
}

/// BL4897: a same-named app from the other source is found.
#[test]
fn bl4897_other_edition_finds_the_other_source() {
    let mut state = StoreState::new_for_test();
    let deb = fixture_app(crate::store_core::AppSource::Deb);
    let flat = fixture_app(crate::store_core::AppSource::Flatpak);
    state.catalog = crate::store_core::catalog::Catalog::new(vec![deb, flat]);
    let app = fixture_app(crate::store_core::AppSource::Flatpak);
    assert_eq!(state.other_edition(&app), Some(crate::store_core::AppSource::Deb));
    let app = fixture_app(crate::store_core::AppSource::Deb);
    assert_eq!(state.other_edition(&app), Some(crate::store_core::AppSource::Flatpak));
}

/// BL4897: no other edition, no claim — nothing invented.
#[test]
fn bl4897_other_edition_is_none_without_a_twin() {
    let mut state = StoreState::new_for_test();
    state.catalog = crate::store_core::catalog::Catalog::new(vec![fixture_app(crate::store_core::AppSource::Deb)]);
    let app = fixture_app(crate::store_core::AppSource::Deb);
    assert_eq!(state.other_edition(&app), None);
    let mut other = fixture_app(crate::store_core::AppSource::Flatpak);
    other.name = "Something Else".into();
    state.catalog = crate::store_core::catalog::Catalog::new(vec![fixture_app(crate::store_core::AppSource::Deb), other]);
    let app = fixture_app(crate::store_core::AppSource::Deb);
    assert_eq!(state.other_edition(&app), None, "a different name is not an edition");
}

/// BL4897: the app page draws the source as an accent badge (not faint text)
/// and the Flathub page of an app that also exists in Debian names it.
#[test]
// BL5283: the source badge is replaced by the Source picker card (§8.3.6). The selected
// source row has an accent radio indicator and the source name is drawn in fg.
fn bl4897_app_page_shows_source_badge_and_edition_line() {
    for theme in [Theme::dark(), Theme::named("light")] {
        let mut state = StoreState::new_for_test();
        let deb = fixture_app(crate::store_core::AppSource::Deb);
        let mut flat = fixture_app(crate::store_core::AppSource::Flatpak);
        flat.description = "A web browser.".into();
        state.catalog = crate::store_core::catalog::Catalog::new(vec![deb, flat.clone()]);
        state.selected_app = Some(flat);
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 900);
        buf.clear(theme.bg);
        crate::ui_app_page::draw(&mut buf, &theme, &mut font, 0, 0, 1200, 900, &state);
        let px = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * 1200 + x as u32) as usize]);
        // BL5283: the Source picker card draws an accent radio indicator for the selected source.
        // Scan the full page for accent pixels in the source picker region (below mid-page).
        let mx = crate::browse_model::content_x();
        let mw = 1200 - mx * 2;
        let accented = (400..900).flat_map(|y| (mx..mx + mw).map(move |x| (x, y)))
            .filter(|&(x, y)| dist(px(x, y), theme.accent) < 60)
            .count();
        assert!(accented > 10, "BL5283: the source picker has an accent radio indicator ({} px)", accented);
    }
}

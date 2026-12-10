//! BL5089 (loop22/store-copy, review 2026-12-09-1544): the Store's cards read as plain
//! user-facing copy - duplicate AbiWord-style listings from two sources are one card,
//! known implementation words ("Wayland desktop", "Linux", "metapackage") never leak
//! into a card summary, the Flathub source badge is not faint, the Essentials row is
//! filled while apps remain, and the catalogue count states its scope.

use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn app(id: &str, name: &str, origin: &str, flatpak: bool, summary: &str) -> crate::store_core::appstream::AppInfo {
    crate::store_core::appstream::AppInfo {
        id: id.into(),
        name: name.into(),
        summary: summary.into(),
        package_name: id.into(),
        origin: origin.into(),
        source: if flatpak { crate::store_core::AppSource::Flatpak } else { crate::store_core::AppSource::Deb },
        ..Default::default()
    }
}

/// BL5089: the same app from two sources (Debian's AbiWord and the Sankasi repo's) is
/// one card in Discover - the preferred origin's entry, not two unexplained listings.
#[test]
fn bl5089_duplicate_source_apps_group_into_one_card() {
    let mut s = crate::state::StoreState::new_for_test();
    s.catalog = crate::store_core::Catalog::new(vec![
        app("abiword", "AbiWord", "debian", false, "A word processor"),
        app("abiword-sankasi", "AbiWord", "sankasi-main", false, "A word processor"),
        app("files", "Files", "sankasi-main", false, "The file manager"),
    ]);
    let shown: Vec<&str> = s.browse_apps().iter().map(|a| a.package_name.as_str()).collect();
    let abi = shown.iter().filter(|p| p.starts_with("abiword")).count();
    assert_eq!(abi, 1, "BL5089: one AbiWord card, not two unexplained listings: {shown:?}");
    // the preferred origin's entry wins
    assert_eq!(shown.iter().find(|p| p.starts_with("abiword")).copied(), Some("abiword-sankasi"), "the Sankasi OS edition is the card");
    // a different app is never merged
    assert!(shown.contains(&"files"));
    // the app page's edition comparison still finds the other source (BL4886 keeps working)
    let shown_apps = s.browse_apps();
    let card = shown_apps.iter().find(|a| a.package_name == "abiword-sankasi").unwrap();
    assert!(!s.other_editions(card).is_empty(), "the other edition is still reachable from the app page");
}

/// BL5089: implementation words never leak into the card's summary; plain copy stays.
#[test]
fn bl5089_card_summary_is_plain_user_facing_copy() {
    let leaky = "command-line utility to make screenshots of Wayland desktops";
    let cleaned = crate::ui_browse::plain_summary(leaky);
    assert!(!cleaned.to_lowercase().contains("wayland"), "BL5089: 'Wayland' never reaches a card summary: {cleaned}");
    let meta = crate::ui_browse::plain_summary("A lightweight desktop metapackage bundling apps");
    assert!(!meta.to_lowercase().contains("metapackage"), "'metapackage' is dropped: {meta}");
    assert!(!crate::ui_browse::plain_summary("Editor for the Linux desktop").to_lowercase().contains("linux"), "'Linux' is dropped");
    // a summary with nothing implementation-flavoured is kept verbatim
    assert_eq!(crate::ui_browse::plain_summary("A word processor"), "A word processor.");
}

/// BL5089: the Flathub source badge is not faint - the pill fill is stronger than
/// the faint 0.22 the review flagged, at full-contrast ink.
#[test]
fn bl5089_flathub_badge_contrast_is_raised() {
    let theme = Theme::dark();
    let mut s = crate::state::StoreState::new_for_test();
    s.catalog = crate::store_core::Catalog::new(vec![
        app("org.test.flat", "Flat App", "flathub", true, "A flatpak app"),
    ]);
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1200, 800);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    crate::ui_browse::draw(std::time::Instant::now(), &mut buf, &theme, &mut font, 0, 0, 1200, 772, &s);
    let rgb = |x: i32, y: i32| u32_to_rgb(buf.pixels()[(y as u32 * 1200 + x as u32) as usize]);
    let (cx, cy, _cw, _ch) = crate::browse_model::card_rect_w(0, 1200);
    // the badge band (cy + 28..cy + 46 at the publisher column) carries a visible
    // accent-tinted pill, not a barely-off-card tint
    let bg = theme.token("bg").unwrap_or(theme.bg);
    let (tint, alpha) = crate::design::card_tint(&theme);
    let plain = sankasi_toolkit::anim::mix(bg, tint, alpha);
    let accent = theme.accent;
    let distinct = (cx + 76..cx + 160).filter(|&x| (cy + 28..cy + 46).any(|y| {
        let c = rgb(x, y);
        c != bg && c != plain && c != [0, 0, 0]
    })).count();
    assert!(distinct > 20, "BL5089: the Flathub badge pill has visible fill ({distinct} px)");
    // the fill carries the accent at the raised strength: an accent-mixed pixel, not the old 0.22 wash
    let mixed = (cx + 76..cx + 160).any(|x| (cy + 28..cy + 46).any(|y| {
        let c = rgb(x, y);
        (0..3).any(|ch| (c[ch] as i32 - accent[ch] as i32).abs() < 60) && c != plain
    }));
    assert!(mixed, "BL5089: the badge fill is the accent-tinted pill");
}

/// BL5089: Essentials never stops short while apps remain - a row built for four
/// cards is filled to four.
#[test]
fn bl5089_essentials_is_filled_while_apps_remain() {
    let mut s = crate::state::StoreState::new_for_test();
    s.discover_all = false;
    let mut apps = Vec::new();
    // one sankasi app, then seven user apps from other sources
    apps.push(app("sankasi-files", "Files", "sankasi-main", false, "The file manager"));
    apps.push(app("sankasi-calc", "Calculator", "sankasi-main", false, "A calculator"));
    apps.push(app("sankasi-notes", "Notes", "sankasi-main", false, "A notes app"));
    for i in 0..7 {
        apps.push(app(&format!("app{i}"), &format!("App {i}"), "debian", false, "A test app"));
    }
    s.catalog = crate::store_core::Catalog::new(apps);
    let cols = crate::browse_model::home_cols(1200);
    let rows = s.home_rows(cols);
    assert_eq!(rows[0].1.len(), cols.min(4), "BL5089: the Essentials row is filled to the row's width, not 1 card");
}

/// BL5089: the catalogue count states its scope, so the number cannot read as
/// everything the system offers or drift between captures without a visible reason.
#[test]
fn bl5089_catalogue_count_states_its_scope() {
    assert_eq!(
        crate::ui_browse::browse_status(true, 5275, 0, 1),
        "5275 apps from the configured repositories",
        "BL5089: the home count names its scope"
    );
    let mid = char::from_u32(183).unwrap().to_string();
    assert_eq!(crate::ui_browse::browse_status(false, 5275, 2, 7), format!("5275 apps {} page 3 of 7", mid), "the paged grid keeps its page position");
}

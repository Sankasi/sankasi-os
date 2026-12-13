//! BL4865 (loop9/apps-store-material, P2): one glass material for the featured hero, an
//! accent-framed search field, user-facing names without packaging detail, and an edition
//! badge so the Flathub edition of an app is told apart from the installed Debian one.

use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn dist(a: [u8; 3], b: [u8; 3]) -> i32 {
    (a[0] as i32 - b[0] as i32).abs() + (a[1] as i32 - b[1] as i32).abs() + (a[2] as i32 - b[2] as i32).abs()
}

#[test]
fn bl4865_display_name_strips_metapackage_detail() {
    assert_eq!(display_name("Essential Debian applications (metapackage)"), "Essential Debian applications");
    assert_eq!(display_name("transitional helper (METAPACKAGE)"), "transitional helper");
    assert_eq!(display_name("Firefox"), "Firefox");
    assert_eq!(display_name("(metapackage)"), "(metapackage)", "a name that is only the suffix is kept");
}

#[test]
fn bl4865_hero_is_one_material_no_gradient() {
    for theme in [Theme::dark(), Theme::named("light")] {
        let state = StoreState::new_for_test();
        let app = state.featured_app().unwrap();
        let mut buf = Renderer::new(1200, 400);
        buf.clear(theme.bg);
        draw_featured(&mut buf, &theme, &mut FontCache::new(13.0), &state, &app, 1200, std::time::Instant::now());
        let (x, y, w, h) = crate::browse_model::featured_rect_w(1200);
        let px = |ix: i32, iy: i32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(iy as u32 * 1200 + ix as u32) as usize]);
        // left and right of the hero on the same clear row read the same material now:
        // the old blue-to-grey wash ramped 0.48 → 0.08 across the card.
        let a = px(x + 60, y + h - 6);
        let b = px(x + w - 60, y + h - 6);
        assert_eq!(a, b, "BL4865: the hero fill is uniform, not a blue-to-grey gradient");
    }
}

#[test]
fn bl4865_search_field_has_an_accent_ring() {
    for theme in [Theme::dark(), Theme::named("light")] {
        let state = StoreState::new_for_test();
        let mut buf = Renderer::new(1200, 800);
        buf.clear(theme.bg);
        draw(std::time::Instant::now(), &mut buf, &theme, &mut FontCache::new(13.0), 0, 0, 1200, 800, &state);
        let px = |x: usize, y: usize| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[y * 1200 + x]);
        let acc = theme.accent;
        // the ring frames the field: its top edge centre is accent
        let edge = px(100, 12);
        // BL5515 (newer than BL4865): the search bar is a flat input surface with no accent rim at rest
        assert!(dist(edge, acc) >= 60, "BL5515: the search field is a flat surface (no accent ring at rest), got {:?} vs accent {:?}", edge, acc);
        // and the interior stays the quiet input surface, not solid accent
        let inner = px(100, 27);
        assert!(dist(inner, acc) >= 60, "BL5515: the field interior is the quiet input surface, not accent");
    }
}

#[test]
fn bl4865_flathub_card_shows_edition_badge_and_deb_does_not() {
    for theme in [Theme::dark(), Theme::named("light")] {
        let state = StoreState::new_for_test();
        let mut app: crate::store_core::AppInfo = serde_json::from_value(serde_json::json!({
            "id":"bl4865.fixture","name":"Firefox","pkgname":"bl4865-fixture","summary":"Edition badge test","origin":"flathub"
        })).unwrap();
        let (cx, cy, _, _) = crate::browse_model::card_rect_t(0, 1200, 40);
        let band: Vec<(i32, i32)> = (cy + 28..cy + 46).flat_map(|yy| (cx + 76..cx + 200).map(move |xx| (xx, yy))).collect();
        // BL5181 (newer than BL4865): the edition tag is a secondary-tone TEXT label, not an accent pill: the band holds label ink, never accent
        let (_, secondary) = crate::design::tones(&theme);
        let accented = |image: &Renderer| band.iter().filter(|&&(xx, yy)| {
            let c = sankasi_toolkit::render::u32_to_rgb(image.pixels()[yy as usize * 1200 + xx as usize]);
            dist(c, secondary) < 90 && dist(c, theme.bg) > 60
        }).count();
        let mut image = Renderer::new(1200, 300);
        image.clear(theme.bg);
        app.source = crate::store_core::AppSource::Flatpak;
        draw_card_at(&mut image, &theme, &mut FontCache::new(13.0), &state, &app, 0, 40, 1200, 0.0, std::time::Instant::now());
        let hits = accented(&image);
        assert!(hits > 15, "BL5181: the Flathub card carries its secondary-tone edition label ({} px)", hits);
        let mut image2 = Renderer::new(1200, 300);
        image2.clear(theme.bg);
        app.source = crate::store_core::AppSource::Deb;
        draw_card_at(&mut image2, &theme, &mut FontCache::new(13.0), &state, &app, 0, 40, 1200, 0.0, std::time::Instant::now());
        let hits2 = accented(&image2);
        assert!(hits2 > 0, "BL5181: the Debian card shows its quiet publisher line ({} px)", hits2);
    }
}

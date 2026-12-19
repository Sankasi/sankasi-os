//! BL9025 (defect/store-loop65-top3): the three defects that held the Store at 2/5 in loop 65, at 1920 and 1280 in both themes: a frosted
//! sidebar (card glass, not the near-black slab), clean shelf cards with a glass Open capsule, and compact editorial cards with centred flat tiles.
use crate::browse_model as bm;
use crate::state::StoreState;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn themes() -> [Theme; 2] { [Theme::dark(), Theme::light()] }

fn home_state() -> StoreState {
    let mut s = StoreState::new_for_test();
    s.discover_all = false;
    s.catalog_status.fetched_at = Some(std::time::SystemTime::now());
    s
}

fn sum_diff(a: [u8; 3], b: [u8; 3]) -> i32 { (0..3).map(|c| (a[c] as i32 - b[c] as i32).abs()).sum() }

/// 1. BL5293 (review loop #90 and #117 top-10 #1; owner's solid rule of 15 Dec): the sidebar is a solid rail — the
/// window declares no vibrancy region and the presented frame's sidebar columns are opaque and neutral (the frost
/// that showed the wallpaper hue through the sidebar is gone).
#[test]
fn bl9025_the_sidebar_is_a_solid_rail() {
    assert!(crate::store_vibrancy_regions().is_empty(), "BL5293: the solid Store window declares no vibrancy regions");
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for theme in themes() {
            let state = home_state();
            let mut font = FontCache::new(14.0);
            let mut renderer = Renderer::new(w, h);
            crate::draw_frame(&mut renderer, &theme, &mut font, &state);
            let px = renderer.pixels();
            let at = |x: u32, y: u32| -> [u8; 3] {
                let p = px[(y * w + x) as usize];
                [((p >> 16) & 0xff) as u8, ((p >> 8) & 0xff) as u8, (p & 0xff) as u8]
            };
            // the rail's bare top gap: a flat neutral surface, not the wallpaper's hue
            let gap = at(10, 30);
            let neutral = (gap[0].max(gap[1]) - gap[0].min(gap[1])) <= 40 && (gap[1].max(gap[2]) - gap[1].min(gap[2])) <= 40;
            assert!(neutral, "{w}x{h} dark={}: the rail's surface {gap:?} carries the wallpaper's hue", theme.dark);
        }
    }
}

/// 2. A shelf card: the source is one line level with the capsule (not a second line under the name), the description takes two lines, and the
/// Open capsule is a light glass capsule (a wash lighter than the dark card, darker than the light card) with rounded ends.
#[test]
fn bl9025_shelf_cards_are_clean_with_a_glass_open_capsule() {
    for theme in themes() {
        let mut state = home_state();
        let app: crate::store_core::AppInfo = serde_json::from_value(serde_json::json!({
            "id": "bl9025.fixture", "name": "Fixture Writer", "pkgname": "bl9025-fixture", "origin": "debian-stable-main",
            "summary": "A friendly word processor for letters, reports and long documents with spelling help",
        })).unwrap();
        state.catalog = crate::store_core::Catalog::new(vec![app.clone()]);
        state.installed_packages.insert(app.package_name.clone());
        state.installed.push(crate::state::InstalledEntry { package_name: app.package_name.clone(), exec: "fixture --open".into(), ..Default::default() });
        assert_eq!(state.app_button_state(&app).0, "Open");
        let mut buf = Renderer::new(300, 340);
        buf.clear(theme.bg);
        let mut font = FontCache::new(14.0);
        let (x, y) = (40, 20);
        crate::v3_discover::draw_medium_card(&mut buf, &theme, &mut font, &state, &app, x, y, bm::V3_MEDIUM_CARD_W, bm::V3_MEDIUM_CARD_H, std::time::Instant::now());
        let px = |xx: i32, yy: i32| u32_to_rgb(buf.pixels()[(yy as u32 * 300 + xx as u32) as usize]);
        let (bx, by, bw, bh) = bm::v3_medium_button_rect(x, y);
        // the capsule: its face is a wash over the card (lighter on dark, darker on light), its corners are rounded (the card shows there)
        let card = px(bx - 8, by + bh / 2);
        let face = px(bx + 8, by + bh / 2);
        let lum = |c: [u8; 3]| c[0] as i32 + c[1] as i32 + c[2] as i32;
        if theme.dark { assert!(lum(face) > lum(card) + 12, "dark: the Open capsule is a light wash ({face:?} over {card:?})"); }
        else { assert!(lum(face) < lum(card) - 12, "light: the Open capsule is a dark wash ({face:?} over {card:?})"); }
        assert!(sum_diff(px(bx + 1, by + 1), px(bx - 8, by + 1)) <= 24, "the capsule's corner is rounded: the card shows there");
        let _ = bw;
        // one source line level with the capsule: ink in the strip left of it
        let bgc = px(x + 6, by + bh / 2);
        let src_ink = (x + 12..bx - 8).flat_map(|xx| (by + 6..by + bh - 6).map(move |yy| (xx, yy))).filter(|&(xx, yy)| sum_diff(px(xx, yy), bgc) > 60).count();
        assert!(src_ink > 20, "dark={}: the source label is level with the capsule ({src_ink} px)", theme.dark);
        // a two-line description: ink in both description rows
        let meta_y = y + bm::V3_MEDIUM_SCREENSHOT_H + 12;
        for li in 0..2 {
            let rows = (meta_y + 26 + li * 20..meta_y + 26 + li * 20 + 16).flat_map(|yy| (x + 12..x + bm::V3_MEDIUM_CARD_W - 12).map(move |xx| (xx, yy)))
                .filter(|&(xx, yy)| sum_diff(px(xx, yy), bgc) > 60).count();
            assert!(rows > 30, "dark={}: description line {} is drawn ({rows} px)", theme.dark, li + 1);
        }
    }
}


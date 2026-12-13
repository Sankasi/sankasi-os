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

/// 1. The sidebar is the card glass: the vibrancy region it declares is MATERIAL_CARD over the sidebar's 220 columns (it was MATERIAL_SIDEBAR),
/// and in the glass frame its bare background is alpha 0 so the compositor's frost shows the wallpaper through it.
#[test]
fn bl9025_the_sidebar_is_the_frosted_card_glass() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for theme in themes() {
            let regions = crate::design::sidebar_vibrancy_regions(&theme, w, h);
            assert_eq!(regions, vec![(0, 0, bm::V3_SIDEBAR_W as u32, h, sankasi_toolkit::vibrancy::MATERIAL_CARD)], "{w}x{h}: the sidebar region is the card material");
            let state = home_state();
            let mut font = FontCache::new(14.0);
            let (mut black, mut white) = (Renderer::new(w, h), Renderer::new(w, h));
            let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
                crate::draw_frame(b, t, &mut font, &state);
            });
            let empty = (60..bm::V3_SIDEBAR_W as u32 - 60).filter(|x| argb[((h - 120) * w + *x) as usize] >> 24 == 0).count();
            assert!(empty > 60, "{w}x{h} dark={}: the sidebar background is transparent in the glass frame ({empty} px)", theme.dark);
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

/// 3. The editorial cards are compact (128 px) and their flat tiles sit centred in 64 px slots, at 1920 and 1280.
#[test]
fn bl9025_editorial_cards_are_compact_with_centred_flat_tiles() {
    assert!(bm::V3_EDITORIAL_CARD_H <= 130, "the editorial card is compact");
    for w in [1920u32, 1280] {
        for theme in themes() {
            let state = home_state();
            let mut font = FontCache::new(14.0);
            let mut buf = Renderer::new(w, 1400);
            crate::draw_frame(&mut buf, &theme, &mut font, &state);
            let (cx, cy, _, ch) = bm::v3_story_rect(0, w, 0);
            assert_eq!(ch, bm::V3_EDITORIAL_CARD_H);
            let card_w = if bm::v3_content_w(w) >= 1200 { (bm::v3_content_w(w) - bm::GAP_X) / 2 } else { bm::v3_content_w(w) };
            let px = |xx: i32, yy: i32| u32_to_rgb(buf.pixels()[(yy as u32 * w + xx as u32) as usize]);
            let bgc = px(cx + card_w - 10, cy + 10);
            let mut tiles = 0;
            for slot in 0..3 {
                let sx = cx + card_w - 24 - 3 * 64 + slot * 64;
                let (mut lo, mut hi) = (i32::MAX, i32::MIN);
                for xx in sx..sx + 64 {
                    if (cy + 40..cy + 88).any(|yy| sum_diff(px(xx, yy), bgc) > 60) { lo = lo.min(xx); hi = hi.max(xx); }
                }
                if lo <= hi {
                    tiles += 1;
                    let centre = (lo + hi) / 2;
                    assert!((centre - (sx + 32)).abs() <= 4, "{w} dark={}: tile {slot} is centred in its slot (centre {centre}, slot centre {})", theme.dark, sx + 32);
                    assert!(hi - lo >= 30, "{w}: the tile is a 48 px glyph tile ({} px wide at 60 levels of contrast)", hi - lo + 1);
                }
            }
            assert!(tiles >= 1, "{w}: the card shows its app tiles");
        }
    }
}

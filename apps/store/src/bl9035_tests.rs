//! BL9035 (part 2, loop 66 12-store-grid.png): the editorial cards show a glyph for every app they list (up to three), also when the glyph's hue or
//! name is not in the icon set (the cards drew one plain square, or nothing). The first-paint half lives in first_paint.rs.
use crate::browse_model as bm;
use crate::state::StoreState;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn app(id: &str, name: &str, cat: &str) -> crate::store_core::AppInfo {
    serde_json::from_value(serde_json::json!({
        "id": id, "name": name, "pkgname": id, "origin": "debian-stable-main", "summary": format!("{name} summary"), "categories": {"category": [cat]},
    })).unwrap()
}

#[test]
fn bl9035_every_editorial_card_draws_up_to_three_glyphs() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for theme in [Theme::dark(), Theme::light()] {
            let mut s = StoreState::new_for_test();
            s.discover_all = false;
            s.catalog_status.fetched_at = Some(std::time::SystemTime::now());
            // names that map to a hue the palette lacks (calc -> green), to a glyph the set may lack (generic application) and to plain ones
            let mut apps = Vec::new();
            for (cat, tag) in [("Graphics", "gfx"), ("Office", "off"), ("Audio", "aud"), ("Development", "dev")] {
                apps.push(app(&format!("{tag}.calcfix"), &format!("Calc {tag}"), cat));
                apps.push(app(&format!("{tag}.zzfix"), &format!("Zz {tag}"), cat));
                apps.push(app(&format!("{tag}.qqfix"), &format!("Qq {tag}"), cat));
            }
            s.catalog = crate::store_core::Catalog::new(apps);
            let stories = s.v3_editorial_stories();
            assert_eq!(stories.len(), 4, "all four editorial cards have apps");
            let mut font = FontCache::new(14.0);
            let mut b = Renderer::new(w, h);
            crate::draw_frame(&mut b, &theme, &mut font, &s);
            let (pw, _) = b.size_px();
            let at = |x: i32, y: i32| u32_to_rgb(b.pixels()[(y as u32 * pw + x as u32) as usize]);
            let cols = if bm::v3_content_w(w) >= 1200 { 2 } else { 1 };
            for (i, (title, _, apps)) in stories.iter().enumerate() {
                assert_eq!(apps.len(), 3, "{title}: three apps listed");
                let (cx, cy, cw, ch) = bm::v3_story_rect(i, w, 0);
                if cy + ch > h as i32 - 28 { continue; }
                let _ = cols;
                let page = at(cx + cw / 2, cy + ch - 6);
                let (tile, slot) = (48, 64);
                let row_w = 3 * slot;
                for ai in 0..3 {
                    let ix = cx + cw - 24 - row_w + ai * slot + (slot - tile) / 2;
                    let iy = cy + (ch - tile) / 2;
                    let ink = (ix..ix + tile).flat_map(|x| (iy..iy + tile).map(move |y| (x, y)))
                        .filter(|&(x, y)| (0..3).map(|c| (at(x, y)[c] as i32 - page[c] as i32).abs()).sum::<i32>() > 40).count();
                    assert!(ink > 150, "{w}x{h} dark={} {title}: glyph {ai} is drawn ({ink} px)", theme.dark);
                }
            }
        }
    }
}

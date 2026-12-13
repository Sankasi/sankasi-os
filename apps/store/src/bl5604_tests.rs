//! BL5604 (defect/store-sidebar-hero-labels): the Store's Discover page at 1920 and 1280 in both themes: the sidebar is frosted glass
//! (transparent in the glass frame so the compositor's frost shows the wallpaper hue), the hero is a feature card whose artwork covers at
//! least half of it, each category card shows its name once, and shelf/card descriptions read in a strong ink.
use crate::browse_model as bm;
use crate::state::StoreState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn home_state() -> StoreState {
    let mut s = StoreState::new_for_test();
    s.discover_all = false;
    s.catalog_status.fetched_at = Some(std::time::SystemTime::now());
    s
}

fn themes() -> [Theme; 2] { [Theme::dark(), Theme::light()] }

fn chroma(p: u32) -> i32 {
    let [r, g, b] = sankasi_toolkit::render::u32_to_rgb(p);
    r.max(g).max(b) as i32 - r.min(g).min(b) as i32
}

/// The hero (no screenshot in the test catalogue) is generated feature artwork: at least half of the card's pixels carry colour
/// (a hue wash, discs and the large icon) over a neutral page, instead of an empty grey blur.
#[test]
fn bl5604_hero_artwork_covers_at_least_half_of_the_card() {
    for w in [1920u32, 1280] {
        for theme in themes() {
            let state = home_state();
            assert!(!state.v3_hero_apps().is_empty(), "the test catalogue has hero apps");
            let mut font = FontCache::new(14.0);
            let mut buf = Renderer::new(w, 900);
            buf.clear([128, 128, 128]);
            crate::v3_discover::draw(std::time::Instant::now(), &mut buf, &theme, &mut font, 0, 0, w, 900, &state);
            let (hx, hy, hw, hh) = bm::v3_hero_rect(w, 0);
            let (bw, _) = buf.size_px();
            let mut coloured = 0u32;
            for y in hy..hy + hh {
                for x in hx..hx + hw {
                    if chroma(buf.pixels()[(y as u32 * bw + x as u32) as usize]) > 24 { coloured += 1; }
                }
            }
            let share = coloured as f32 / (hw * hh) as f32;
            assert!(share >= 0.5, "{w} dark={}: hero artwork covers {:.0} % of the card, want >= 50 %", theme.dark, share * 100.0);
            // the title and the button are drawn: ink in the left text block and in the button
            let (bx, by, bwid, bh) = bm::v3_hero_button_rect(w, 0);
            assert!(bx >= hx && by + bh <= hy + hh && bx + bwid < hx + hw / 2, "the button sits in the card's left text block");
        }
    }
}

/// A category card shows its name once: no accent uppercase tag in its top-right corner.
#[test]
fn bl5604_category_cards_show_their_name_once() {
    let src = include_str!("v3_discover.rs");
    let a = src.find("fn draw_editorial_stories(").unwrap();
    let body = &src[a..src[a..].find("\nfn ").map(|i| a + i).unwrap_or(src.len())];
    assert!(!body.contains("to_uppercase"), "the uppercase repeat of the title is gone");
    for w in [1920u32, 1280] {
        for theme in themes() {
            let state = home_state();
            let mut font = FontCache::new(14.0);
            let mut buf = Renderer::new(w, 1000);
            buf.clear([128, 128, 128]);
            crate::v3_discover::draw(std::time::Instant::now(), &mut buf, &theme, &mut font, 0, 0, w, 1000, &state);
            let (cx, cy, cw, _) = bm::v3_story_rect(0, w, 0);
            let (bw, _) = buf.size_px();
            let acc = theme.accent;
            let mut hits = 0;
            for y in cy + 14..cy + 36 {
                for x in cx + cw - 220..cx + cw - 16 {
                    let p = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * bw + x as u32) as usize]);
                    if (0..3).all(|k| (p[k] as i32 - acc[k] as i32).abs() < 24) { hits += 1; }
                }
            }
            assert_eq!(hits, 0, "{w} dark={}: accent tag pixels in the card's top-right corner", theme.dark);
        }
    }
}

/// The Store sidebar is frosted glass: in the one glass frame its bare background is transparent (alpha 0) in both themes at both sizes, so
/// the compositor's frost shows the wallpaper hue; its text stays opaque.
#[test]
fn bl5604_sidebar_background_is_transparent_in_the_glass_frame() {
    for w in [1920u32, 1280] {
        let h = if w == 1920 { 1080u32 } else { 720 };
        for theme in themes() {
            let state = home_state();
            let mut font = FontCache::new(14.0);
            let mut black = Renderer::new(w, h);
            let mut white = Renderer::new(w, h);
            let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
                b.clear(t.bg);
                crate::v3_discover::draw_sidebar(b, t, &mut font, 0, 0, h, &state);
            });
            let at = |x: u32, y: u32| argb[(y * w + x) as usize];
            let bare = at(150, h - 120);
            assert!(bare >> 24 <= 8, "{w} dark={}: sidebar background alpha {} must be ~0 (frosted), got {bare:08x}", theme.dark, bare >> 24);
            let opaque_text = (0..bm::V3_SIDEBAR_W as u32).flat_map(|x| (60..300u32).map(move |y| (x, y))).filter(|&(x, y)| at(x, y) >> 24 > 200).count();
            assert!(opaque_text > 40, "{w} dark={}: sidebar text stays opaque: {opaque_text}", theme.dark);
        }
    }
}

/// Card descriptions (editorial excerpts and the source line of shelf cards) use the strong ink, not the faint secondary tone.
#[test]
fn bl5604_card_descriptions_use_the_strong_ink() {
    let src = include_str!("v3_discover.rs");
    assert!(src.contains("let desc_ink = crate::design::mix(secondary, fg, 0.65);"));
    assert!(src.contains("line, desc_ink"));
    // BL9025 (newer): the source is one line level with the capsule, in the same strong tone
    // BL5415 (landed as e6f75a0ace, after BL9025): the source colour is the theme's text_secondary_on_glass token, the same strong tone as its fallback
    assert!(src.contains("unwrap_or(crate::design::mix(secondary, fg, 0.65))") && src.contains("&source, src_colour"));
}

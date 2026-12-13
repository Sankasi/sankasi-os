//! BL9008 (defect/store-loop63-top3): the Store's Discover page at 1920 and 1280 in both themes: a compact hero filled with real artwork (the app's
//! own icon large), one rim per card, story-card icons centred in slots, a visible scroll cue while there is more page below, and the BL5611 glass
//! sidebar really transparent in the glass frame.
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

fn frame(w: u32, h: u32, theme: &Theme, state: &StoreState) -> Renderer {
    let mut font = FontCache::new(14.0);
    let mut buf = Renderer::new(w, h);
    crate::draw_frame(&mut buf, theme, &mut font, state);
    buf
}

/// The hero is a compact banner (<= 280 logical px at 1920) and is filled: at least half its pixels carry colour (the wash and the large icon),
/// and its title and button sit inside it.
#[test]
fn bl9008_the_hero_is_compact_and_filled_with_artwork() {
    for w in [1920u32, 1280] {
        for theme in themes() {
            let state = home_state();
            let buf = frame(w, 1080, &theme, &state);
            let (hx, hy, hw, hh) = bm::v3_hero_rect(w, 0);
            assert!(hh <= 280, "{w}: the hero is {hh} px tall (max 280)");
            let (bw, _) = buf.size_px();
            let mut coloured = 0u32;
            for y in hy..hy + hh {
                for x in hx..hx + hw {
                    if chroma(buf.pixels()[(y as u32 * bw + x as u32) as usize]) > 24 { coloured += 1; }
                }
            }
            let share = coloured as f32 / (hw * hh) as f32;
            assert!(share >= 0.5, "{w} dark={}: the hero artwork covers {:.0} % of the card", theme.dark, share * 100.0);
            let (bx, by, bwid, bh) = bm::v3_hero_button_rect(w, 0);
            assert!(bx >= hx && by >= hy && by + bh <= hy + hh && bx + bwid < hx + hw / 2, "{w}: the button is inside the card's left block");
        }
    }
}

/// The hero uses the app's own icon first: the flat override names (Firefox's generic "browser" glyph) come last.
#[test]
fn bl9008_the_hero_icon_candidates_put_the_apps_own_icon_before_the_flat_override() {
    let own = crate::icon_loader::own_icon_candidates(Some("org.mozilla.firefox"), "org.mozilla.firefox", "firefox");
    let browser = own.iter().position(|c| c == "browser").expect("the flat override is still a fallback");
    let real = own.iter().position(|c| c == "org.mozilla.firefox").expect("the app's own icon is a candidate");
    assert!(real < browser, "own icon ({real}) before the flat override ({browser}): {own:?}");
}

/// A shelf card has ONE rim: inside the card, between its screenshot zone and its text, no divider row and no nested plate edge: the pixel row at
/// the old divider is the same colour along the card as the row under it.
#[test]
fn bl9008_a_shelf_card_has_no_nested_outline() {
    for w in [1920u32, 1280] {
        for theme in themes() {
            let state = home_state();
            let buf = frame(w, 2400, &theme, &state); // tall enough for the shelf at the narrow width
            let (bw, _) = buf.size_px();
            let (cx, cy, cw, _) = bm::v3_medium_card_rect(0, 0, bm::v3_shelf_top_w(0, w, 0));
            let row = |y: i32| -> Vec<u32> { (cx + 24..cx + cw - 24).map(|x| buf.pixels()[(y as u32 * bw + x as u32) as usize]).collect() };
            let divider_y = cy + bm::V3_MEDIUM_SCREENSHOT_H + 2;
            let (a, b) = (row(divider_y), row(divider_y + 4));
            let differing = a.iter().zip(&b).filter(|(p, q)| p != q).count();
            assert!(differing < 6, "{w} dark={}: a divider or plate edge at y {divider_y} ({differing} px differ)", theme.dark);
        }
    }
}

/// Story-card icons: each centred in its own slot (no overlap) and the row centred vertically in the card, nothing in a corner.
#[test]
fn bl9008_story_icons_are_centred_not_clustered_in_a_corner() {
    for w in [1920u32, 1280] {
        for theme in themes() {
            let state = home_state();
            let buf = frame(w, 1080, &theme, &state);
            let (bw, _) = buf.size_px();
            let (cx, cy, _, _) = bm::v3_story_rect(0, w, 0);
            let cols = if bm::v3_content_w(w) >= 1200 { 2 } else { 1 };
            let card_w = if cols == 2 { (bm::v3_content_w(w) - bm::GAP_X) / 2 } else { bm::v3_content_w(w) };
            let ch = bm::V3_EDITORIAL_CARD_H;
            // the icon area: the right 3 slots; the card colour is read at its top-right inside corner
            let (ax, ay0, ay1) = (cx + card_w - 24 - 192, cy + 8, cy + ch - 8); // BL9025: three 64 px slots
            let bg = buf.pixels()[((cy + 12) as u32 * bw + (cx + card_w - 12) as u32) as usize];
            let (mut top, mut bot) = (i32::MAX, i32::MIN);
            for y in ay0..ay1 {
                for x in ax..cx + card_w - 24 {
                    let p = buf.pixels()[(y as u32 * bw + x as u32) as usize];
                    let [r, g, b] = sankasi_toolkit::render::u32_to_rgb(p);
                    let [br, bg_, bb] = sankasi_toolkit::render::u32_to_rgb(bg);
                    if (r as i32 - br as i32).abs() + (g as i32 - bg_ as i32).abs() + (b as i32 - bb as i32).abs() > 60 { top = top.min(y); bot = bot.max(y); }
                }
            }
            assert!(top < bot, "{w}: the story card draws its icons");
            let mid = (top + bot) / 2;
            assert!((mid - (cy + ch / 2)).abs() <= 8, "{w} dark={}: the icon row is centred in the card (centre {mid}, card centre {})", theme.dark, cy + ch / 2);
            assert!(top - cy >= 24 && cy + ch - bot >= 24, "{w}: the icons keep 24 px from the card's top and bottom ({} / {})", top - cy, cy + ch - bot);
        }
    }
}

/// The scroll cue: shown while there is more page below (a short viewport), absent when everything fits (a very tall one).
#[test]
fn bl9008_a_scroll_cue_shows_while_there_is_more_page_below() {
    for theme in themes() {
        let state = home_state();
        for (w, h, cue) in [(1280u32, 720u32, true), (1920, 900, true), (1920, 4000, false)] {
            let buf = frame(w, h, &theme, &state);
            assert_eq!(state.v3_more_below(w, h), cue, "{w}x{h}: more below");
            let (bx, by, bw, bh) = bm::v3_scroll_cue_rect(w, h);
            let (sw, _) = buf.size_px();
            let page = buf.pixels()[((by - 20) as u32 * sw + bx as u32) as usize];
            let mut differing = 0;
            for y in by + 4..by + bh - 4 {
                for x in bx + 4..bx + bw - 4 {
                    if buf.pixels()[(y as u32 * sw + x as u32) as usize] != page { differing += 1; }
                }
            }
            if cue { assert!(differing > 300, "{w}x{h} dark={}: the scroll cue is drawn ({differing} px)", theme.dark); }
        }
    }
}

/// BL5611's glass sidebar really shows in the glass frame: through `vibrancy::glass_argb` the sidebar's bare background is alpha 0 (the compositor's
/// frost shows through) while its text is opaque, at 1920 and 1280 in both themes.
#[test]
fn bl9008_the_glass_sidebar_is_transparent_in_the_glass_frame() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for theme in themes() {
            let state = home_state();
            let mut font = FontCache::new(14.0);
            let (mut black, mut white) = (Renderer::new(w, h), Renderer::new(w, h));
            let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
                crate::draw_frame(b, t, &mut font, &state);
            });
            // an empty stretch of the sidebar, well below its last row
            let alpha = |x: u32, y: u32| argb[(y * w + x) as usize] >> 24;
            let empty = (60..bm::SIDEBAR_W as u32 - 60).filter(|x| alpha(*x, h - 120) == 0).count();
            assert!(empty > 60, "{w}x{h} dark={}: the sidebar background is transparent in the glass frame ({empty} alpha-0 px)", theme.dark);
            let opaque_text = (0..bm::SIDEBAR_W as u32).flat_map(|x| (40..400u32).map(move |y| (x, y))).filter(|(x, y)| alpha(*x, *y) > 200).count();
            assert!(opaque_text > 300, "{w}x{h}: the sidebar's labels are opaque ({opaque_text} px)");
        }
    }
}

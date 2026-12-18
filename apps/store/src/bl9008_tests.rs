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

/// The scroll cue: shown while there is more page below (a short viewport), absent when everything fits (a very tall one).
#[test]
fn bl9008_a_scroll_cue_shows_while_there_is_more_page_below() {
    for theme in themes() {
        let state = home_state();
        for (w, h, cue) in [(1280u32, 720u32, true), (1920, 900, true), (1920, 4000, false)] {
            let buf = frame(w, h, &theme, &state);
            assert_eq!(state.v3_more_below(w, h), cue, "{w}x{h}: more below");
            // BL10056: the cue where the drawer put it (the page above the footer bands is shorter than the window)
            if !cue {
                continue;
            }
            let (bx, by, bw, bh) = crate::v3_discover::last_scroll_cue().expect("the cue is drawn while there is more below");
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

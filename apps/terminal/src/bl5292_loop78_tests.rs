//! BL5292 (defect/11-terminal, P0) loop #78, review 2026-12-16-0424 (11-terminal): the capture showed the prompt row transmitting the
//! backdrop almost untouched ("the pale wash weakens blue prompt contrast"), a strip of "grey toolbar plates" beside the body, a rim too
//! faint to read as the enclosure ("the material lacks a bounded illuminated enclosure") and "oversized split/add symbols".
//!
//! The fixes under test: the body wash starts at bl9036's calibrated density (WASH_TOP 0.66) instead of 0; the strip band is the body's
//! Obsidian tint family instead of the neutral grey backing; the dark rim is 0.16; the strip glyphs are 16 px.

use super::*;
use crate::term::TerminalState;
use std::time::Instant;

const W: u32 = 900;
const H: u32 = 508;
const K: u32 = 2;
/// The brightest backdrop the chrome material leaves of a wallpaper patch (bl9036, calibrated from the 2026-12-12-0545 capture).
const KEY: [u8; 3] = [248, 244, 236];

fn frame(theme: &Theme) -> Renderer {
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, W, H);
    tabs.new_tab(&config);
    let mut buf = Renderer::new_scaled(W, H, K);
    draw_frame_hover(&mut buf, theme, &mut FontCache::new(13.0), &tabs, None, Instant::now());
    buf
}

fn at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[y as usize * w as usize + x as usize])
}

fn near(c: [u8; 3], t: [u8; 3]) -> bool {
    (0..3).all(|k| (c[k] as i32 - t[k] as i32).abs() <= 40)
}

/// The review's first fault: "the pale wash weakens blue prompt contrast". On the prompt row (the first text row) over the brightest frost
/// the chrome material leaves, the default ink, the prompt's green and every ANSI colour hold 4.5:1 (the glass shadow credited). With the
/// old WASH_TOP 0.0 the row's glass WAS the frost and white ink there measured ~1:1, so this test discriminates the fix.
#[test]
fn bl5292_loop78_the_prompt_row_holds_4_5_over_the_worst_frost() {
    let first = crate::tabs::grid_top() as i32;
    let a = TerminalState::body_wash_alpha(first, first, crate::TERMINAL_CARD_BOTTOM);
    assert!(a >= 0.62 && a <= 0.70, "the prompt row's wash is bl9036's readable band, not a pale wash (alpha {a:.2})");
    let worst = TerminalState::body_glass_at(first, first, crate::TERMINAL_CARD_BOTTOM);
    let mut inks: Vec<[u8; 3]> = vec![[107, 203, 154]];
    for look in [Theme::dark(), Theme::light()] {
        inks.push(look.token("fg").unwrap_or(look.fg));
        for name in crate::colors::PALETTE_NAMES {
            inks.extend(crate::colors::resolve_palette(name, &look).colors.to_vec());
        }
    }
    for ink in &inks {
        let shown = TerminalState::glass_ink_on(*ink, worst);
        let c = TerminalState::contrast_on(shown, worst);
        assert!(c >= 4.5, "ink {ink:?} drawn as {shown:?} on the prompt-row glass {worst:?} is {c:.2}:1");
    }
}

/// The review's "grey toolbar plates ... inconsistent" beside the body: on the glass pass the strip band is the BODY's Obsidian tint
/// (WASH_TINT) at the strip's share over the backdrop key — the same material family as the body under it, one shade lighter — and not
/// the old neutral grey backing (BACKING_DARK).
#[test]
fn bl5292_loop78_the_strip_band_is_the_body_s_material_family() {
    for theme in [Theme::dark(), Theme::light()] {
        sankasi_toolkit::window_focus::set_glass_key(Some(KEY));
        let buf = frame(&theme);
        sankasi_toolkit::window_focus::set_glass_key(None);
        // the strip's right end: past every tab and control, plain band
        let got = at(&buf, (W as i32 - 4) * K as i32, 8 * K as i32);
        let want = sankasi_toolkit::anim::mix(KEY, TerminalState::WASH_TINT, crate::BACKING_STRIP_GLASS);
        assert_eq!(got, want, "dark={}: the strip band is the body's Obsidian tint at the strip's share over the key", theme.dark);
        // ... and measurably darker than the neutral grey band it replaced, on every channel
        let grey = sankasi_toolkit::anim::mix(KEY, sankasi_toolkit::window_focus::BACKING_DARK, crate::BACKING_STRIP_GLASS);
        for k in 0..3 {
            assert!(
                grey[k] as i32 - want[k] as i32 >= 10,
                "dark={}: the band is not the old grey plate: grey {grey:?} vs Obsidian {want:?} (channel {k} too close)",
                theme.dark
            );
        }
    }
}

/// The review's "the material lacks a bounded illuminated enclosure": the body's rim lights its left edge over the glass. At 0.16 the dark
/// look's lift over the wash is ~29 levels per channel; the old 0.10 gave ~18 — the threshold below separates the two.
#[test]
fn bl5292_loop78_the_body_carries_a_bounded_illuminated_rim() {
    for theme in [Theme::dark(), Theme::light()] {
        let alpha = if theme.dark { crate::TERMINAL_RIM_ALPHA_DARK } else { crate::TERMINAL_RIM_ALPHA_LIGHT };
        assert!(alpha >= 0.14, "dark={}: the rim alpha {alpha:.2} lights the enclosure", theme.dark);
        sankasi_toolkit::window_focus::set_glass_key(Some(KEY));
        let buf = frame(&theme);
        sankasi_toolkit::window_focus::set_glass_key(None);
        let (cx, cy, _cw, _ch) = crate::terminal_card_rect(W, H);
        let y = (cy + 300) * K as i32;
        let rim = at(&buf, cx * K as i32, y);
        let body = at(&buf, (cx + 10) * K as i32, y);
        let lift = (0..3).map(|k| rim[k] as i32 - body[k] as i32).collect::<Vec<_>>();
        assert!(
            lift.iter().all(|&d| d >= 20),
            "dark={}: the rim lights the body's left edge (rim {rim:?} over body {body:?}, lift {lift:?})",
            theme.dark
        );
    }
}

/// The review's "oversized split/add symbols": the strip glyphs are 16 px (inside BL3991/BL3926's [12, 24] band), and the shipped plus
/// stroke spans exactly that extent at the new-tab capsule's centre — not the old 18 px.
#[test]
fn bl5292_loop78_the_strip_glyphs_are_the_review_s_weight() {
    assert_eq!(crate::STRIP_GLYPH, 16, "loop #78: the split/add glyphs were oversized at 18 px");
    assert!((12u32..=24u32).contains(&crate::STRIP_GLYPH), "BL3991/BL3926 band");
    let theme = Theme::dark();
    let mut tabs = TabManager::new_with_size(&TermConfig::default(), W, H);
    tabs.new_tab(&TermConfig::default());
    let mut buf = Renderer::new_scaled(W, H, K);
    draw_frame(&mut buf, &theme, &mut FontCache::new(13.0), &tabs);
    let ink = crate::titlerow::strip_glyph_ink(&theme);
    let (nx, ny, nw, nh) = tabs.new_tab_rect(W);
    let (cx, cy) = (nx + nw as i32 / 2, ny + nh as i32 / 2);
    let pw = buf.size_px().0 as usize;
    let at = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * K as i32) as usize * pw + (x * K as i32) as usize]);
    let half = crate::STRIP_GLYPH as i32 / 2;
    for dx in [-(half - 1), 0, half - 1] {
        assert!(near(at(cx + dx, cy), ink), "the + stroke carries the shared strip ink at cx{dx:+}: {:?}", at(cx + dx, cy));
    }
    for dx in [-(half + 1), half + 1] {
        assert!(!near(at(cx + dx, cy), ink), "the + is not wider than STRIP_GLYPH at cx{dx:+}: {:?}", at(cx + dx, cy));
    }
}
//! BL5292 (defect/11-terminal, P0) loop #74, review 2026-12-15-1741 (1/5): the Terminal was a black slab —
//! "the pure-black body eliminates backdrop transmission across almost the entire window. The separately rounded console inset and wallpaper gutters break
//! enclosure continuity." The P0 fix: "unify console and chrome into readable translucent glass, removing the black inset and wallpaper gutters".
//!
//! The body is one dark glass material from under the strip to the bottom edge (BL9810's solid black slab is gone), still readable over the worst
//! wallpapers. The readability model is the one bl9036 calibrated from a real capture (design-review/2026-12-12-0545): the chrome material leaves
//! (248,244,236) of the lightest backdrop.

use super::*;
use crate::term::TerminalState;
use std::time::Instant;

const W: u32 = 900;
const H: u32 = 508;
const K: u32 = 2;
const KS: i32 = 2;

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

/// The body's wash colour as the presented frame shows it: the frame clear mixed toward the Obsidian tint at the body wash's share of row `y`.
fn wash_at(theme: &Theme, y: i32) -> [u8; 3] {
    let canvas = sankasi_toolkit::window_focus::canvas(theme.token("bg").unwrap_or(theme.bg), theme);
    TerminalState::lay_wash(canvas, y, crate::tabs::grid_top() as i32, crate::TERMINAL_CARD_BOTTOM)
}

fn lum(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// The body is translucent glass, not a black inset: the wash grows from the strip down (a gradient, not a slab), stays a DARK tint (never the
/// light grey veil the chrome alone leaves), and transmits the backdrop at every row (alpha < 1); the bottom edge sits in bl9036's readable band.
/// BL5292 loop #78 (review 2026-12-16-0424): the top left the prompt row transmitting the backdrop almost untouched ("the pale wash weakens
/// blue prompt contrast"), so the top is bl9036's calibrated 0.66 — the band's floor — and the gradient continues to the bottom's 0.74.
#[test]
fn bl5292_loop74_the_body_is_translucent_glass_not_a_black_inset() {
    for theme in [Theme::dark(), Theme::light()] {
        let first = crate::tabs::grid_top() as i32;
        let a_top = TerminalState::body_wash_alpha(first, first, H as i32 - 1);
        let a_bottom = TerminalState::body_wash_alpha(H as i32 - 1, first, crate::TERMINAL_CARD_BOTTOM);
        assert!(a_top >= 0.62 && a_top <= 0.70, "dark={}: the top of the body is bl9036's readable glass, not a pale wash (alpha {a_top:.2})", theme.dark);
        assert!(a_bottom >= 0.62 && a_bottom <= 0.80, "dark={}: the bottom of the body is dense enough for output (alpha {a_bottom:.2})", theme.dark);
        assert!(TerminalState::body_translucent() < 1.0, "the body transmits the backdrop");
        for y in [first, (first + H as i32) / 2, H as i32 - 1] {
            let a = TerminalState::body_wash_alpha(y, first, crate::TERMINAL_CARD_BOTTOM);
            assert!(a < 1.0, "y={y}: the body is glass at every row (alpha {a:.2})");
            let t = TerminalState::WASH_TINT;
            assert!(lum([t[0] as f32, t[1] as f32, t[2] as f32]) < lum(TerminalState::FROST.map(|c| c as f32)), "the wash is a dark tint, not a grey veil");
        }
    }
}

/// BL9810's solid black inset and its separate console rect are gone: the painter lays one wash from under the strip to the card's bottom edge,
/// cells take no per-cell background repaint (their own background only), ONE chrome vibrancy region (the card rect) carries the compositor's
/// backdrop under strip and body alike, and the body's wash never reaches a pure black or pure white.
#[test]
fn bl5292_loop74_the_black_inset_is_removed_and_the_body_is_declared_glass() {
    for theme in [Theme::dark(), Theme::light()] {
        let buf = frame(&theme);
        // 20 logical rows above the bottom: the last rows carry the enclosure's bottom shadow
        let last = (H - 20) as i32 * KS;
        for x in [100, 450, 800] {
            let px = at(&buf, x * KS, last);
            // the dark look's last rows are the dense wash; the light look's canvas is the white key, so there the wash over the key is
            // exactly the modelled glass at that row (the key IS the backdrop's brightest patch)
            assert_eq!(px, wash_at(&theme, last / KS), "look dark={}: the bottom rows are the body's wash at their row", theme.dark);
            if theme.dark {
                assert!(px != [0, 0, 0], "dark={}: the bottom rows are not a black slab: {px:?}", theme.dark);
                assert!(TerminalState::body_translucent() < 1.0, "the wash transmits the backdrop");
            }
        }
        // no per-cell repaint: a row of cells without their own background equals the wash, column after column
        for row in [crate::tabs::grid_top() as i32 + 60, 400] {
            let top = row * KS + KS / 2; // physical row at the logical row's centre (scale {KS})
            let want = wash_at(&theme, row);
            for x in [100, 450, 800] {
                assert_eq!(at(&buf, x * KS, top), want, "dark={}: row {row}: an empty cell is the body's wash at its row", theme.dark);
            }
        }
    }
    let src = include_str!("main.rs");
    assert!(src.contains("window.set_vibrancy(&[(bx, by, bw, bh, sankasi_toolkit::vibrancy::MATERIAL_CHROME)])"), "one chrome region");
    assert!(!src.contains("window.set_vibrancy(&[(0, 0, rw, tabs::tab_bar_h()"), "BL9810's strip-only region is gone");
    let term = include_str!("term.rs");
    assert!(!term.contains("Self::body_solid(theme), Self::WASH_TINT"), "the default cell background is no longer a per-cell wash");
}

/// Readability on the real composite (bl9036's model, calibrated from a capture): every ANSI colour of every palette, the default text and the
/// prompt green hold 4.5:1 (the glass shadow credited) over the worst backdrop of the body at the bottom row, where the wash is at its lightest
/// share of the frost — and over a cell's own bright background.
#[test]
fn bl5292_loop74_ink_holds_4_5_over_the_translucent_body() {
    let bottom = H as i32 - 1;
    for look in [Theme::dark(), Theme::light()] {
        let worst = TerminalState::body_glass_at(bottom, 0, bottom);
        let prompt = look.token("text_link_on_glass").unwrap_or([107, 203, 154]);
        let fg = look.token("fg").unwrap_or(look.fg);
        let mut inks: Vec<[u8; 3]> = vec![prompt, fg];
        for name in crate::colors::PALETTE_NAMES {
            inks.extend(crate::colors::resolve_palette(name, &look).colors.to_vec());
        }
        for ink in &inks {
            let shown = TerminalState::glass_ink_on(*ink, worst);
            let c = TerminalState::contrast_on(shown, worst);
            assert!(c >= 4.5, "dark={}: ink {ink:?} drawn as {shown:?} on the worst body glass {worst:?} is {c:.2}:1", look.dark);
        }
        // a cell's own background: ink on that background over the same shadow model
        for bg in [[0u8, 0, 0], [255, 255, 255], [253, 224, 71]] {
            for ink in inks.iter() {
                let c = TerminalState::contrast_on(*ink, bg);
                if c < 4.5 {
                    let shown = TerminalState::glass_ink_on(*ink, bg);
                    assert!(TerminalState::contrast_on(shown, bg) >= 4.5, "dark={}: ink {ink:?} on {bg:?} is {c:.2}:1 and the lift {shown:?} too", look.dark);
                }
            }
        }
    }
}

/// The ink of a cell is judged against the backdrop the cell actually sits on: just under the strip the body glass is bl9036's dense glass over
/// the worst wallpaper (loop #78: the pale top let the wallpaper compete with the prompt), the ink holds 4.5:1 there, and on a cell's own
/// background it is judged on that background.
#[test]
fn bl5292_loop74_ink_is_judged_on_the_glass_under_the_cell() {
    let theme = Theme::dark();
    let fg = theme.token("fg").unwrap_or(theme.fg);
    let first = crate::tabs::grid_top() as i32;
    let top = TerminalState::body_glass_at(first, first, crate::TERMINAL_CARD_BOTTOM);
    assert!(lum(top.map(|c| c as f32)) < 130.0, "the top of the body is bl9036's dense glass over the worst wallpaper, not a pale wash: {top:?}");
    let ink = TerminalState::glass_ink_on(fg, top);
    assert!(TerminalState::contrast_on(ink, top) >= 4.5, "ink {fg:?} as {ink:?} on {top:?} is below 4.5:1");
    // on the dense bottom glass the same ink keeps its own colour
    let bottom = TerminalState::body_glass_at(508 - 20, first, crate::TERMINAL_CARD_BOTTOM);
    // the dense bottom glass: the tint at its share (0.74 here) over the brightest frost — a dark grey veil (lum ~71 of 255), not a black slab
    // (loop #78: lay_wash now mixes base + d*round(a*255)/255, the share the comment described; the old form clamped every row to white)
    let y_bottom = TerminalState::body_wash_alpha(508 - 20, first, crate::TERMINAL_CARD_BOTTOM);
    assert!(y_bottom >= 0.60 && y_bottom < 1.0, "the row 20 above the bottom is the dense end of the wash: {y_bottom:.2}");
    assert!(lum(bottom.map(|c| c as f32)) < 100.0 && bottom != [0, 0, 0], "the dense bottom glass is dark: {bottom:?}");
    assert_eq!(TerminalState::glass_ink_on(fg, bottom), fg, "over the dense bottom glass the ink needs no lift");
}

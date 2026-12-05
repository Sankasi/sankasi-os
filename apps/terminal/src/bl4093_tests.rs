//! BL4093 / BL3782 (docs/design/icons/colourful-everywhere.md §2 row 59,
//! docs/design/terminal-redesign.md §2): Terminal tab process icons are GLYPH
//! treatment (14 px colourful-icons glyph per terminal-redesign.md §2);
//! close × buttons and toolbar controls (new-tab, split, overflow chevron)
//! stay MONO. Coordinator ruling: the MONO rule covers the toolbar and split
//! controls from the new-tab button to the right edge, over the whole 36 px
//! height; tab icons to the left are allowed to be colourful.

use crate::{config::TermConfig, draw_frame_hover, tabs::TabManager};
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::time::Instant;

/// The 13 colourful icon palette hue names per colourful-everywhere.md §1.
/// Excludes `slate` which is intentionally grey (#8A96A8/#5E6A7C) and overlaps
/// with normal MONO UI colours (borders, muted text), causing false positives.
const COLOURFUL_HUES: &[&str] = &[
    "sky", "indigo", "violet", "magenta", "coral", "amber", "lime", "teal",
    "cyan", "blue", "emerald", "rose", "tangerine",
];

/// Collect every RGB stop (top + bottom) of the colourful palette hues for the given theme.
fn palette_stops(theme: &Theme) -> Vec<[u8; 3]> {
    let mut stops = Vec::with_capacity(COLOURFUL_HUES.len() * 2);
    for name in COLOURFUL_HUES {
        if let Some((top, bottom)) = theme.icon_hue(name) {
            stops.push(top);
            stops.push(bottom);
        }
    }
    stops
}

/// True when `pixel` is within ±4 sRGB units of any palette stop on all three channels.
fn near_any_palette(pixel: [u8; 3], stops: &[[u8; 3]]) -> bool {
    stops.iter().any(|s| {
        (pixel[0] as i32 - s[0] as i32).abs() <= 4
            && (pixel[1] as i32 - s[1] as i32).abs() <= 4
            && (pixel[2] as i32 - s[2] as i32).abs() <= 4
    })
}

/// BL3782: colourful-everywhere.md §2 row 59 documents Terminal toolbar as GLYPH
/// (tab process icons), not MONO. The old MONO entry conflicted with
/// terminal-redesign.md §2 which specifies 14 px colourful-icons glyphs.
#[test]
fn bl3782_colourful_everywhere_says_glyph_for_terminal_tabs() {
    let spec = include_str!("../../../docs/design/icons/colourful-everywhere.md");
    let terminal_row = spec
        .lines()
        .find(|l| l.contains("Terminal toolbar") && l.contains("apps/terminal"))
        .expect("BL3782: colourful-everywhere.md must have Terminal toolbar row in §2 table");
    assert!(
        terminal_row.contains("GLYPH"),
        "BL3782: Terminal toolbar must be GLYPH per terminal-redesign.md §2 (tab process icons); got: {terminal_row}"
    );
}

/// BL3782: terminal-redesign.md §2 specifies 14 px colourful-icons glyph for tabs.
#[test]
fn bl3782_terminal_redesign_specifies_tab_glyph() {
    let spec = include_str!("../../../docs/design/terminal-redesign.md");
    assert!(
        spec.contains("14 × 14 px glyph") && spec.contains("colourful-icons"),
        "BL3782: terminal-redesign.md must specify 14 px colourful-icons glyph for tab icons"
    );
}

/// BL4093 / BL3782: the Terminal toolbar controls (new-tab button, split buttons,
/// overflow chevron) stay MONO. Tab process icons to the left are allowed to be
/// colourful per terminal-redesign.md §2. The MONO scan covers from the new-tab
/// button x-position to the right edge, over the full 36 px tab bar height.
#[test]
fn bl3782_terminal_tab_bar_renders_with_glyph_icons() {
    let theme = Theme::dark();
    let stops = palette_stops(&theme);
    assert!(!stops.is_empty(), "icon palette must have stops");

    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    tabs.new_tab(&config);

    let mut r = Renderer::new_scaled_f(1040, 760, 2.0);
    draw_frame_hover(
        &mut r,
        &theme,
        &mut FontCache::new(13.0),
        &tabs,
        None,
        Instant::now(),
    );

    let (bw, _bh) = r.size_px();
    let bw_usize = bw as usize;
    let bar_h = crate::tabs::tab_bar_h() as usize;
    // BL3782 (coordinator ruling): the tab icons are coloured (terminal-redesign.md §2);
    // the MONO rule covers the toolbar and split controls: the new-tab button, the split
    // buttons and the overflow chevron, i.e. the row from the new-tab button to the right
    // edge, over the whole 36 px height.
    let mut colourful_pixels = 0usize;
    let pixels = r.pixels();
    let (nx, _, _, _) = tabs.new_tab_rect(bw / 2);
    let x0 = (nx.max(0) as usize) * 2;
    for y in 0..(bar_h * 2).min(pixels.len() / bw_usize) {
        for x in x0..bw_usize {
            let px = u32_to_rgb(pixels[y * bw_usize + x]);
            if near_any_palette(px, &stops) {
                colourful_pixels += 1;
            }
        }
    }
    assert_eq!(
        colourful_pixels, 0,
        "BL4093: Terminal toolbar must be MONO; found {colourful_pixels} pixels matching the icon palette in the new-tab, split and chevron controls"
    );
}
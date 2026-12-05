//! BL4093 (docs/design/icons/colourful-everywhere.md §2 rows 59–60): Files toolbar actions
//! stay MONO — no TILE gradient or coloured glyph from the icon palette appears in that rect.
//! Regression test: if a future change accidentally migrates these surfaces to TILE/GLYPH
//! treatment, this test fails.
use crate::{draw_frame, layout::toolbar_h};
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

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
/// Tight tolerance avoids matching normal UI colours that happen to be near a hue stop.
fn near_any_palette(pixel: [u8; 3], stops: &[[u8; 3]]) -> bool {
 stops.iter().any(|s| {
 (pixel[0] as i32 - s[0] as i32).abs() <= 4
 && (pixel[1] as i32 - s[1] as i32).abs() <= 4
 && (pixel[2] as i32 - s[2] as i32).abs() <= 4
 })
}

/// BL4093: the Files toolbar at 1200×720 scale 2 contains no icon-palette colour.
/// Per colourful-everywhere.md §2 row 60, Files toolbar actions are MONO (text-like
/// sort/view/grid controls), so no TILE gradient or coloured glyph should appear there.
#[test]
fn bl4093_files_toolbar_is_mono_no_icon_palette_colour() {
 let theme = Theme::dark();
 let stops = palette_stops(&theme);
 assert!(!stops.is_empty(), "icon palette must have stops");

 let model = crate::model::FileModel::new();
 let mut font = FontCache::new(13.0);
 let mut icons = IconCache::new();
 let sidebar = crate::sidebar::Sidebar::new();
 let toolbar = crate::toolbar::Toolbar::new();
 let content = crate::view::ContentView::new();

 let mut buf = Renderer::new_scaled_f(1200, 720, 2.0);
 draw_frame(
 &mut buf,
 &theme,
 &mut font,
 &mut icons,
 &model,
 &sidebar,
 &toolbar,
 &content,
 );

 let (bw, _bh) = buf.size_px();
 let bw_usize = bw as usize;
 // Toolbar sits below the title bar; scan the first toolbar_h()*scale rows.
 let th_rows = (toolbar_h() as usize) * 2;
 let pixels = buf.pixels();
 let max_rows = th_rows.min(pixels.len() / bw_usize);
 let mut colourful_pixels = 0usize;
 for y in 0..max_rows {
 for x in 0..bw_usize {
 let px = u32_to_rgb(pixels[y * bw_usize + x]);
 if near_any_palette(px, &stops) {
 colourful_pixels += 1;
 }
 }
 }
 assert_eq!(
 colourful_pixels, 0,
 "BL4093: Files toolbar must be MONO; found {colourful_pixels} pixels matching icon palette in toolbar region (0..{th_rows})"
 );
}
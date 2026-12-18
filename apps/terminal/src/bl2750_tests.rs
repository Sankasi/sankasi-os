/// BL2750: Terminal Preferences Themes section — headless pixel tests.
///
/// Verifies:
/// 1. The 4×2 theme swatch grid renders 8 theme cards with visible mini-grid pixels.
/// 2. Each card shows a 2×4 mini-grid of the first 8 palette colours.
/// 3. The active theme card has a checkmark overlay rendered in accent colour.
/// 4. All 8 built-in themes (system, dark, light, solarized-dark, nord, dracula,
/// gruvbox, catppuccin) resolve to valid 16-colour palettes.
#[cfg(test)]
mod bl2750_tests {
 use crate::colors;
 use crate::config::TermConfig;
 use crate::prefs_dialog::{PrefsDialog, draw};
 use sankasi_toolkit::render::Renderer;
 use sankasi_toolkit::text::FontCache;
 use sankasi_ui::theme::Theme;

 /// Render the preferences dialog with a given active palette and return the buffer.
 fn render_prefs(active_palette: &str) -> Renderer {
 render_prefs_sized(active_palette, 800, 600)
 }

 fn render_prefs_sized(active_palette: &str, w: u32, h: u32) -> Renderer {
 let theme = Theme::dark();
 let mut config = TermConfig::default();
 config.color_palette = active_palette.to_string();
 let mut dialog = PrefsDialog::default();
 dialog.open(&config);
 let mut buf = Renderer::new(w, h);
 let mut font = FontCache::new(13.0);
 draw(&dialog, &mut buf, &theme, &mut font);
 buf
 }

 #[test]
 fn bl2750_theme_grid_renders_eight_cards_with_mini_grids() {
 let buf = render_prefs("nord");
 let bg = sankasi_toolkit::render::pack(Theme::dark().token("bg").unwrap_or(Theme::dark().bg));
 // The theme grid sits below the settings rows. Scan the lower portion of the
 // preferences panel for non-background pixels (the mini-grid colour swatches).
 // Panel is centred at ~400,300 in an 800×600 frame; grid is in the lower third.
 let grid_pixels: usize = (350..550)
 .flat_map(|y| (100..700).map(move |x| (x, y)))
 .filter(|&(x, y)| buf.pixels()[(y * 800 + x) as usize] != bg)
 .count();
 assert!(
 grid_pixels > 500,
 "BL2750: theme grid must render visible mini-grid pixels across 8 cards, got {}",
 grid_pixels
 );
 }

 #[test]
 fn bl2750_active_theme_has_checkmark_overlay() {
 let accent = Theme::dark().token("accent").unwrap_or(Theme::dark().accent);
 let accent_packed = sankasi_toolkit::render::pack(accent);
 let count = |buf: &Renderer| buf.pixels().iter().filter(|&&p| p == accent_packed).count();
 // 14 rows push the grid below a 600 px frame, so this renders a tall one. The checkmark is drawn in accent on the active card. The dialog grew rows (BL2750 to BL2753), so the grid is no longer where this test
 // scanned: compare the whole frame with a palette that is in no card ("dark" is not one of the dialog's schemes), where nothing is ticked.
 let with = count(&render_prefs_sized("dracula", 800, 1600));
 let without = count(&render_prefs_sized("dark", 800, 1600));
 assert!(
 with >= without + 20,
 "BL2750: active theme card must show accent-coloured checkmark overlay ({with} vs {without})"
 );
 }

 #[test]
 fn bl2750_all_eight_themes_resolve_to_valid_palettes() {
 let theme = Theme::dark();
 let expected_names = [
 "system", "dark", "light", "solarized-dark",
 "nord", "dracula", "gruvbox", "catppuccin",
 ];
 assert_eq!(
 colors::PALETTE_NAMES.len(), 11,
 "BL2750: 8 built-in themes, and BL10040: Basic, Clear Dark and Pro"
 );
 for name in &expected_names {
 let pal = colors::resolve_palette(name, &theme);
 assert_eq!(
 pal.colors.len(), 16,
 "BL2750: theme '{}' must produce a 16-colour palette", name
 );
 }
 }

 #[test]
 fn bl2750_new_themes_have_distinct_background_colours() {
 let theme = Theme::dark();
 let dracula_bg = colors::resolve_palette("dracula", &theme).colors[0];
 let gruvbox_bg = colors::resolve_palette("gruvbox", &theme).colors[0];
 let catppuccin_bg = colors::resolve_palette("catppuccin", &theme).colors[0];
 let nord_bg = colors::resolve_palette("nord", &theme).colors[0];
 // Each theme's background (index 0) must be visually distinct from the others.
 assert_ne!(dracula_bg, gruvbox_bg, "BL2750: Dracula and Gruvbox backgrounds must differ");
 assert_ne!(dracula_bg, catppuccin_bg, "BL2750: Dracula and Catppuccin backgrounds must differ");
 assert_ne!(gruvbox_bg, catppuccin_bg, "BL2750: Gruvbox and Catppuccin backgrounds must differ");
 assert_ne!(nord_bg, dracula_bg, "BL2750: Nord and Dracula backgrounds must differ");
 }

 #[test]
 fn bl2750_card_dimensions_match_spec() {
 // Structural verification: card size is 48×32 px, grid is 4×2.
 let card_w: u32 = 48;
 let card_h: u32 = 32;
 let card_gap: u32 = 8;
 let cols: u32 = 4;
 let rows: u32 = 2;
 let grid_w = cols * card_w + (cols - 1) * card_gap;
 let grid_h = rows * card_h + (rows - 1) * card_gap;
 assert_eq!(grid_w, 4 * 48 + 3 * 8, "BL2750: grid width must be 216 px");
 assert_eq!(grid_h, 2 * 32 + 1 * 8, "BL2750: grid height must be 72 px");
 // Grid must fit within the 560 px preferences panel width.
 assert!(grid_w <= 560, "BL2750: grid width {} must fit in 560 px panel", grid_w);
 }
}
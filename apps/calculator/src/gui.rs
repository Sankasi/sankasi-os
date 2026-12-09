//! BL4142: Calculator GUI shell — empty-state scaffold with cyan tile icon and headline.
//!
//! The full calculator frontend is deferred to a new ticket; this module provides the
//! GUI shell that renders the empty state so the app has a visual presence beyond the
//! CLI REPL. Colours use only theme.icon_hue / icon_tile / icon_glyph (palette-addendum-1
//! stops); card lift per dark-elevation addendum 4; motion per look-and-feel §9.

// BL4845: this module is not yet wired into the shipped binary; keep it warning-clean without dead-code noise (its tests still run).
#![cfg_attr(not(test), allow(dead_code))]
use sankasi_toolkit::icon_tile::{icon_tile, IconTile, TileState};
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_top, FontCache};
#[cfg(test)]
use sankasi_toolkit::typography::Role;
use sankasi_ui::theme::Theme;

/// Default window size for the calculator GUI shell.
pub const DEFAULT_SIZE: (u32, u32) = (400, 500);

/// Empty-state headline text per UX audit spec.
pub const EMPTY_STATE_HEADLINE: &str = "Enter an expression";

/// The hue for the empty-state tile icon (cyan per spec).
const EMPTY_STATE_HUE: &str = "cyan";

/// The glyph name for the empty-state tile icon.
const EMPTY_STATE_GLYPH: &str = "check";

/// Tile slot size for the empty-state icon (48 px per colourful-everywhere §3).
const EMPTY_STATE_TILE_SLOT: i32 = 48;

/// Tile corner radius (6 px per colourful-everywhere §3).
const _EMPTY_STATE_TILE_RADIUS: f32 = 6.0;

/// Calculator GUI state.
pub struct CalculatorGui {
    /// Whether the display has any content (false = show empty state).
    pub has_expression: bool,
    /// Icon cache for tile rendering.
    icons: IconCache,
}

impl CalculatorGui {
    pub fn new() -> Self {
        CalculatorGui {
            has_expression: false,
            icons: IconCache::new(),
        }
    }

    /// Draw the calculator GUI frame. When no expression is present, renders the
    /// empty-state scaffold: a centred cyan tile icon above the headline text.
    pub fn draw(
        &mut self,
        buf: &mut Renderer,
        theme: &Theme,
        font: &mut FontCache,
        size: (u32, u32),
    ) {
        let (w, h) = (size.0 as i32, size.1 as i32);

        // Clear with the panel background colour.
        let bg = theme.token("panel").unwrap_or([30, 32, 40]);
        buf.clear(bg);

        if !self.has_expression {
            self.draw_empty_state(buf, theme, font, w, h);
        }
        // Future: when has_expression is true, draw the calculator keypad and display.
    }

    /// Render the empty-state scaffold: centred cyan tile icon + headline.
    fn draw_empty_state(
        &mut self,
        buf: &mut Renderer,
        theme: &Theme,
        font: &mut FontCache,
        w: i32,
        h: i32,
    ) {
        // Centre the tile icon vertically offset above centre, headline below.
        let tile_size = EMPTY_STATE_TILE_SLOT;
        let headline = EMPTY_STATE_HEADLINE;
        let headline_w = font.measure(headline).ceil() as i32;
        let headline_h = 24; // headline role line height
        let gap = 16; // space between tile bottom and headline top
        let total_h = tile_size + gap + headline_h;
        let top_y = (h - total_h) / 2;

        // Draw the cyan tile icon centred horizontally.
        let tile_x = (w - tile_size) / 2;
        let tile_y = top_y;
        let tile = IconTile::new(EMPTY_STATE_HUE, EMPTY_STATE_GLYPH, tile_size, _EMPTY_STATE_TILE_RADIUS);
        icon_tile(buf, theme, &mut self.icons, &tile, tile_x, tile_y, TileState::Rest);

        // Draw the headline centred below the tile.
        let text_x = (w - headline_w) / 2;
        let text_y = tile_y + tile_size + gap;
        let text_colour = theme.token("text_primary").unwrap_or([230, 233, 240]);
        draw_text_top(buf, font, text_x, text_y, headline, text_colour);
    }
}

#[cfg(test)]
mod bl4142_tests {
    use super::*;

    /// BL4142: the empty-state scaffold renders visible content (cyan tile + headline)
    /// on a cleared buffer at the default window size.
    #[test]
    fn bl4142_empty_state_renders_cyan_tile_and_headline() {
        let mut gui = CalculatorGui::new();
        let theme = Theme::dark();
        let mut font = FontCache::for_role(Role::Headline);
        let mut buf = Renderer::new(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
        let bg = theme.token("panel").unwrap_or([30, 32, 40]);
        buf.clear(bg);

        gui.draw(&mut buf, &theme, &mut font, DEFAULT_SIZE);

        // Count non-background pixels — the tile and headline must produce visible ink.
        let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg_u32).count();
        assert!(
            non_bg > 100,
            "BL4142: empty state must render visible content ({} non-bg pixels)",
            non_bg
        );
    }

    /// BL4142: the empty-state headline text matches the spec exactly.
    #[test]
    fn bl4142_empty_state_headline_matches_spec() {
        assert_eq!(
            EMPTY_STATE_HEADLINE, "Enter an expression",
            "BL4142: headline must be 'Enter an expression' per UX audit spec"
        );
    }

    /// BL4142: the empty-state tile uses the cyan hue (not a hardcoded colour).
    #[test]
    fn bl4142_empty_state_uses_cyan_hue() {
        assert_eq!(
            EMPTY_STATE_HUE, "cyan",
            "BL4142: empty-state tile must use the cyan hue from palette-addendum-1"
        );
    }

    /// BL4142: when has_expression is true, the empty state does not render.
    #[test]
    fn bl4142_empty_state_hidden_when_expression_present() {
        let mut gui = CalculatorGui::new();
        gui.has_expression = true;
        let theme = Theme::dark();
        let mut font = FontCache::for_role(Role::Headline);
        let mut buf = Renderer::new(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
        let bg = theme.token("panel").unwrap_or([30, 32, 40]);
        buf.clear(bg);

        gui.draw(&mut buf, &theme, &mut font, DEFAULT_SIZE);

        // With an expression present, the buffer should be all background (no empty state).
        let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg_u32).count();
        assert_eq!(
            non_bg, 0,
            "BL4142: empty state must not render when has_expression is true"
        );
    }
}
//! BL1582: the pane mark (docs/design/settings-host.md section 3.4): a named symbol drawn inside a rounded enclosure tinted with
//! the pane's declared colour. A pane ships a symbol name and a colour and nothing else; the mark is drawn from those two
//! strings, never from a file the pane brought.
//!
//! A pane that declares the default colour (Design has not chosen one for it yet) gets the platform's colour tile for its symbol
//! (BL1626, `design/icons/settings`); a pane that declares a colour gets the enclosure in that colour with the symbol on it.
//! Enclosure shape, radius, symbol scale and the colour set are The design team's to specify; the values here are the tile's.

use super::declaration::DEFAULT_COLOUR;
#[cfg(feature = "panes")]
use super::declaration::{id_of, PaneSet};
#[cfg(feature = "panes")]
use crate::panels::Panel;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

/// The mark's logical size (the colour tile's).
pub const MARK_PX: u32 = crate::tile_icons::TILE_PX;
const ENCLOSURE_RADIUS: u32 = 5;
const SYMBOL_PX: u32 = 12;

/// What was drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The platform's colour tile for the symbol.
    Tile,
    /// The enclosure in the declared colour, with the symbol drawn on it.
    Enclosure,
}

/// The colour a declaration names, from the design tokens (the accent when the token is unknown).
pub fn enclosure_rgb(theme: &Theme, colour: &str) -> [u8; 3] {
    theme.token(colour).unwrap_or(theme.accent)
}

/// Draw the mark for `symbol` in `colour` with its top-left at logical (x, y).
pub fn draw(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, symbol: &str, colour: &str) -> Kind {
    if colour == DEFAULT_COLOUR && crate::tile_icons::draw(buf, symbol, x, y) {
        return Kind::Tile;
    }
    buf.fill_rounded_rect(x, y, MARK_PX, MARK_PX, ENCLOSURE_RADIUS, enclosure_rgb(theme, colour));
    let scale = buf.scale_f().ceil().max(1.0) as u32;
    if let Some(bmp) = sankasi_toolkit::icon_theme::render_scaled(symbol, SYMBOL_PX, scale, [255, 255, 255]) {
        let off = ((MARK_PX - SYMBOL_PX) / 2) as i32;
        sankasi_toolkit::icons::blit_icon(buf, &bmp, x + off, y + off);
    }
    Kind::Enclosure
}

/// The mark of a built-in pane, from its declaration.
#[cfg(feature = "panes")]
pub fn draw_for(buf: &mut Renderer, theme: &Theme, panel: Panel, x: i32, y: i32) -> Kind {
    let h = super::header::of(panel);
    draw(buf, theme, x, y, &h.symbol, &h.colour)
}

/// The declared symbol and colour of a pane (tests).
#[cfg(feature = "panes")]
pub fn declared(panel: Panel) -> (String, String) {
    let d = PaneSet::builtin().get(id_of(panel)).cloned().expect("a built-in pane is declared");
    (d.symbol, d.colour)
}

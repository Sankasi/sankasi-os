//! BL2237 / BL2238: link text (depth-text-glass.md section 2.3). The colour comes from the material depth of the surface the link sits
//! on, hovered and focused links use the hover token, and the underline appears on hover only.
use crate::render::Renderer;
use crate::text::{draw_text_baseline, FontCache};
use sankasi_ui::theme::{Theme, TextSurface};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkState {
    Rest,
    Hover,
    Focus,
}

/// The colour a link wears.
pub fn link_color(theme: &Theme, surface: TextSurface, state: LinkState) -> [u8; 3] {
    match state {
        LinkState::Rest => theme.link_color(surface),
        LinkState::Hover | LinkState::Focus => theme.link_hover_color(),
    }
}

/// Draw a link with its baseline at `baseline_y`; returns the x after the text. A hovered link is underlined one pixel below the
/// baseline's descender gap, in the text colour; a link at rest or focused is not.
pub fn draw_link(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, baseline_y: i32, text: &str, surface: TextSurface, state: LinkState) -> i32 {
    // BL4410: a link at rest under the pointer is a hovered link (its hover colour and underline), whoever draws it
    let state = if state == LinkState::Rest {
        let (w, asc, lh) = (font.measure(text).ceil() as i32, font.ascent().round() as i32, font.line_height().ceil() as i32);
        // BL4410: the pointer over a link wears the pointing hand
        crate::hover::cursor_region((x, baseline_y - asc, w, lh), crate::hover::Cursor::Pointer);
        if crate::hover::level(buf, (x, baseline_y - asc, w, lh), true) > 0.5 { LinkState::Hover } else { state }
    } else {
        state
    };
    let c = link_color(theme, surface, state);
    let end = draw_text_baseline(buf, font, x, baseline_y, text, c);
    if state == LinkState::Hover {
        buf.fill_rect(x, baseline_y + 2, (end - x).max(0) as u32, 1, c);
    }
    end
}

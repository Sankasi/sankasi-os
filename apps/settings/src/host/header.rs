//! BL1583: the host-owned pane header (docs/design/settings-host.md section 4). The host renders the pane's mark (symbol in its
//! enclosure), its title and a one-line description, in one geometry for every pane; a pane supplies the words and draws none of
//! it. The title row is the header's row: the mark stands in the gutter left of the title. BL5059: the description is a calm
//! second line — its own line DESCRIPTION_GAP under the title's baseline, left-aligned with the title, never crowded onto it.

use super::declaration::PaneSet;
#[cfg(feature = "panes")]
use crate::panels::Panel;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The shipped one-line descriptions, keyed by pane identity.
pub const BUILTIN_HEADERS_TOML: &str = include_str!("../../data/headers.toml");

/// BL1894: where the content groups start. The header starts there too: the mark's left edge is the groups' left edge, no longer
/// out in the gutter beside the sidebar divider, and the title follows the mark.
pub const CONTENT_X: i32 = 272;
pub const MARK_X: i32 = CONTENT_X;
/// The gap between the mark and the title (spacing scale space.2).
pub const MARK_TITLE_GAP: i32 = sankasi_toolkit::spacing::S2 as i32;
pub const TITLE_X: i32 = MARK_X + super::mark::MARK_PX as i32 + MARK_TITLE_GAP;
/// The header's top padding above the mark: spacing scale space.1.
pub const TOP_PAD: i32 = sankasi_toolkit::spacing::S1 as i32;
/// The gap between the title and its description.
pub const DESCRIPTION_GAP: i32 = 12;
/// The description's size, a body line.
pub const DESCRIPTION_PX: f32 = 13.0;
/// BL5059: the description hangs on its own calm line below the header row: the baseline sits this far under the row's bottom
/// edge (12 so its ascenders clear the title row's band even at 1.25x), left-aligned with the title, never crowded onto it.
pub const DESCRIPTION_LINE_DROP: i32 = 12;
/// The right margin the description may not enter.
pub const RIGHT_MARGIN: i32 = 32;

fn descriptions() -> &'static HashMap<String, String> {
    static D: OnceLock<HashMap<String, String>> = OnceLock::new();
    D.get_or_init(|| {
        let doc: toml_edit::DocumentMut = BUILTIN_HEADERS_TOML.parse().expect("data/headers.toml is valid");
        doc.get("descriptions")
            .and_then(|t| t.as_table())
            .map(|t| t.iter().filter_map(|(k, v)| Some((k.to_string(), v.as_str()?.to_string()))).collect())
            .unwrap_or_default()
    })
}

/// What the host shows for a pane: all of it declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub title: String,
    pub description: String,
    pub symbol: String,
    pub colour: String,
}

/// The header of the built-in pane `id`, titled `title`.
pub fn for_id(id: &str, title: &str) -> Header {
    let decl = PaneSet::builtin().get(id).cloned();
    Header {
        title: title.to_string(),
        description: descriptions().get(id).cloned().unwrap_or_default(),
        symbol: decl.as_ref().map(|d| d.symbol.clone()).unwrap_or_default(),
        colour: decl.map(|d| d.colour).unwrap_or_else(|| super::declaration::DEFAULT_COLOUR.to_string()),
    }
}

#[cfg(feature = "panes")]
pub fn of(panel: Panel) -> Header {
    for_id(super::declaration::id_of(panel), panel.label())
}

/// The form column's width (the search results' and the panes' content width): the description stays inside it.
pub const FORM_COLUMN_W: u32 = crate::search_view::MAX_CONTENT_W;

/// Paint the mark and the description of `panel`'s header. The title itself is painted by the caller's title run (the row's
/// 20 px semibold line); this puts everything else of the header around it, at the same geometry for every pane.
/// `row_top` is the top of the 28 px header row (or of the 26 px title line), `baseline` the title's baseline,
/// `title_w` the title's advance, `width` the window width.
#[cfg(feature = "panes")]
pub fn draw_around_title(buf: &mut Renderer, theme: &Theme, panel: Panel, row_top: i32, row_h: i32, baseline: i32, title_w: i32, width: i32) {
    draw_header_around_title(buf, theme, &of(panel), row_top, row_h, baseline, title_w, width)
}

/// As `draw_around_title` for a header already in hand (what the host-only build uses).
pub fn draw_header_around_title(buf: &mut Renderer, theme: &Theme, h: &Header, row_top: i32, row_h: i32, baseline: i32, title_w: i32, width: i32) {
    let _ = (baseline, title_w);
    let mark_y = row_top + TOP_PAD;
    super::mark::draw(buf, theme, MARK_X, mark_y, &h.symbol, &h.colour);
    if h.description.is_empty() {
        return;
    }
    // BL5059: the description is a calm second line: its own line below the header row (drop DESCRIPTION_LINE_DROP under the
    // row's bottom edge), left-aligned with the title — never crowded onto the title's baseline. It stays inside the form
    // column, like the pane body does.
    let x = TITLE_X;
    let y_base = row_top + row_h + DESCRIPTION_LINE_DROP;
    let limit = (width - RIGHT_MARGIN).min(CONTENT_X + FORM_COLUMN_W as i32);
    let room = (limit - x).max(0);
    if room < 40 {
        return;
    }
    let muted = theme.token("muted").unwrap_or(theme.mut_);
    let mut font = FontCache::new(DESCRIPTION_PX);
    let mut text = h.description.clone();
    while font.measure(&text) > room as f32 && text.chars().count() > 1 {
        text.pop();
    }
    sankasi_toolkit::text::draw_text_baseline(buf, &mut font, x, y_base, &text, muted);
}

/// The title line the host draws at the top of a pane whose body is not ready yet (the same 20 px semibold run as the row's).
pub fn draw_title_top(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, title: &str) {
    let fg = theme.token("fg_strong").unwrap_or(theme.fg);
    sankasi_toolkit::text::with_semibold(20.0, |f| {
        let base = y + f.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, f, x, base, title, fg);
    });
}

//! BL9625 (astra58/files-typeahead-discovery): the type-ahead prefix of the file list, shown while it is being typed.
//!
//! Typing letters over the listing moves the selection to the first name under the prefix (BL386), and repeating a
//! letter steps to the next one — but until now nothing on screen said which prefix was active. The list draws the
//! active prefix as one capsule of its own measured width, 28 px high, over the first rows, for the 1 s the prefix
//! stays active. The listing is never filtered by it: the row count is the directory's.
//!
//! The capsule is a solid surface with a 1 px edge (the sidebar tip's shape), not a frost: a transient control over a
//! solid body is flat here, on light and dark alike.

use crate::model::FileModel;
use crate::view::{self, ContentView, ViewMode};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// The capsule's height: the same 28 px every other transient target of the app carries.
pub const CAPSULE_H: i32 = 28;
/// Horizontal padding inside the capsule, a side.
pub const PAD_X: i32 = 10;
/// The shortest the capsule is: never narrower than the 28 px the shared hit map asks of a control.
pub const MIN_W: i32 = 28;
/// The gap between the capsule's edge and the content area's edge.
pub const GUTTER: i32 = 12;

/// Where the capsule sits for a given listing: over the first rows, clear of the table's column headings, and over the
/// first tile in the views that have no heading row.
pub fn origin(content: &ContentView, content_x: i32, content_y: i32) -> (i32, i32) {
    let headed = matches!(content.mode, ViewMode::List | ViewMode::Details);
    let y = content_y + if headed { view::LIST_HEADER_H } else { 0 } + 6;
    (content_x + GUTTER, y)
}

/// The capsule's rectangle for the active prefix, or None when no prefix is active or the content is too narrow for
/// one. `room` is the width of the content area the capsule may use.
pub fn rect(model: &FileModel, content: &ContentView, font: &FontCache, content_x: i32, content_y: i32, room: i32) -> Option<(i32, i32, i32, i32)> {
    let prefix = model.type_ahead_prefix();
    if prefix.is_empty() || room <= 2 * GUTTER {
        return None;
    }
    let (x, y) = origin(content, content_x, content_y);
    let text = font.measure(&prefix).ceil() as i32;
    let w = (text + 2 * PAD_X).clamp(MIN_W, room - 2 * GUTTER);
    Some((x, y, w, CAPSULE_H))
}

/// Draw the active prefix's capsule over the listing. Returns the rectangle it drew.
pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    model: &FileModel,
    content: &ContentView,
    content_x: i32,
    content_y: i32,
    room: i32,
) -> Option<(i32, i32, i32, i32)> {
    let Some((x, y, w, h)) = rect(model, content, font, content_x, content_y, room) else { return None };
    let bg = theme.token("popover").or_else(|| theme.token("surface")).unwrap_or(theme.panel);
    let edge = theme.token("line_strong").unwrap_or(theme.line);
    buf.fill_rounded_rect(x, y, w as u32, h as u32, 8, edge);
    buf.fill_rounded_rect(x + 1, y + 1, (w - 2) as u32, (h - 2) as u32, 7, bg);
    let base = sankasi_toolkit::text::baseline_for_row(font, y, h as u32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + PAD_X, base, &model.type_ahead_prefix(), theme.fg);
    Some((x, y, w, h))
}

//! Drawing the dialog on the toolkit's renderer (network-flows.md section 2). The glass, the e4 shadow, the radius and the entry
//! animation belong to the compositor's dialog material; this draws the content on the panel colour.
use crate::layout::{layout, Frame, Item, Kind, Rect};
use crate::view::DialogView;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_top, FontCache};
use sankasi_ui::theme::Theme;

pub struct Fonts {
    pub body: FontCache,
    pub caption: FontCache,
}
impl Fonts {
    pub fn new() -> Self {
        Self { body: FontCache::new(13.0), caption: FontCache::new(12.0) }
    }
}
impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

fn tok(theme: &Theme, name: &str, fallback: [u8; 3]) -> [u8; 3] {
    theme.token(name).unwrap_or(fallback)
}

/// A 1 px outline: the border colour as a rounded rectangle with the fill inset by one.
fn outlined(buf: &mut Renderer, r: Rect, radius: i32, fill: [u8; 3], border: [u8; 3]) {
    buf.fill_rounded_rect(r.0, r.1, r.2 as u32, r.3 as u32, radius as u32, border);
    buf.fill_rounded_rect(r.0 + 1, r.1 + 1, (r.2 - 2) as u32, (r.3 - 2) as u32, (radius - 1) as u32, fill);
}

fn centred_y(r: Rect, size: i32) -> i32 {
    r.1 + (r.3 - size) / 2
}

fn text_fit(font: &FontCache, s: &str, max: i32) -> String {
    if font.measure(s) <= max as f32 {
        return s.to_string();
    }
    let mut out: String = s.to_string();
    while !out.is_empty() && font.measure(&format!("{out}\u{2026}")) > max as f32 {
        out.pop();
    }
    format!("{out}\u{2026}")
}

/// The 16 x 16 document-with-check glyph of the file buttons: a page outline with a check mark in it.
fn document_glyph(buf: &mut Renderer, x: i32, y: i32, c: [u8; 3], bg: [u8; 3]) {
    outlined(buf, (x + 2, y, 12, 16), 2, bg, c);
    for (dx, dy) in [(5, 9), (6, 10), (7, 11), (8, 10), (9, 9), (10, 8), (11, 7)] {
        buf.fill_rect(x + dx, y + dy, 1, 2, c);
    }
}

/// The 12 x 12 circle-exclamation glyph of the error line.
fn error_glyph(buf: &mut Renderer, x: i32, y: i32, c: [u8; 3], page: [u8; 3]) {
    buf.fill_circle(x + 6, y + 6, 6, c);
    buf.fill_rect(x + 5, y + 2, 2, 5, page);
    buf.fill_rect(x + 5, y + 8, 2, 2, page);
}

pub fn paint(buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, v: &DialogView) -> Frame {
    let f = layout(v);
    let panel = tok(theme, "panel", theme.panel);
    let surface = tok(theme, "surface", panel);
    let border = tok(theme, "border", theme.line);
    let primary = theme.fg;
    let secondary = tok(theme, "text_secondary", theme.mut_);
    let muted = tok(theme, "text_muted", theme.mut_);
    let accent = theme.accent;
    let accent_fg = tok(theme, "accent_fg", [255, 255, 255]);
    let action = tok(theme, "text_action", accent);
    let danger = theme.danger;
    let hover = tok(theme, "hover", border);
    let selected = tok(theme, "selected", hover);
    buf.fill_rect(0, 0, f.w as u32, f.h as u32, sankasi_toolkit::window_focus::root(panel, theme)); // BL3765: the root fill follows the window's focus
    let focused = |it: &Item| it.focus.is_some() && it.focus == Some(v.focus);
    let mut rings: Vec<(Rect, f32)> = Vec::new();
    for it in &f.items {
        let r = it.rect;
        match &it.kind {
            Kind::Caption => {
                draw_text_top(buf, &mut fonts.caption, r.0, r.1, &it.label, secondary);
            }
            Kind::Input { secret } => {
                outlined(buf, r, 10, surface, border);
                let shown = if *secret { "\u{2022}".repeat(it.label.chars().count()) } else { it.label.clone() };
                let shown = text_fit(&fonts.body, &shown, r.2 - 24);
                draw_text_top(buf, &mut fonts.body, r.0 + 12, centred_y(r, 18), &shown, primary);
                if focused(it) {
                    let w = fonts.body.measure(&shown).ceil() as i32;
                    buf.fill_rect(r.0 + 12 + w + 1, r.1 + 9, 1, 18, primary);
                }
            }
            Kind::Dropdown => {
                outlined(buf, r, 10, surface, border);
                draw_text_top(buf, &mut fonts.body, r.0 + 12, centred_y(r, 18), &it.label, primary);
                draw_text_top(buf, &mut fonts.body, r.0 + r.2 - 24, centred_y(r, 18), "\u{25be}", secondary);
            }
            Kind::FileButton => {
                outlined(buf, r, 10, panel, border);
                document_glyph(buf, r.0 + 12, r.1 + 10, action, panel);
                let label = text_fit(&fonts.body, &it.label, r.2 - 12 - 16 - 4 - 12);
                draw_text_top(buf, &mut fonts.body, r.0 + 12 + 16 + 4, centred_y(r, 18), &label, action);
            }
            Kind::Error => {
                error_glyph(buf, r.0, r.1 + 2, danger, panel);
                draw_text_top(buf, &mut fonts.caption, r.0 + 16, r.1, &it.label, danger);
            }
            Kind::Primary => {
                buf.fill_rounded_rect(r.0, r.1, r.2 as u32, r.3 as u32, 10, if v.busy { tok(theme, "disabled", muted) } else { accent });
                let w = fonts.body.measure(&it.label).ceil() as i32;
                draw_text_top(buf, &mut fonts.body, r.0 + (r.2 - w) / 2, centred_y(r, 18), &it.label, accent_fg);
            }
            Kind::Ghost => {
                outlined(buf, r, 10, panel, border);
                let w = fonts.body.measure(&it.label).ceil() as i32;
                draw_text_top(buf, &mut fonts.body, r.0 + (r.2 - w) / 2, centred_y(r, 18), &it.label, action);
            }
            Kind::Menu => outlined(buf, r, 10, tok(theme, "overlay", surface), border),
            Kind::MenuRow { highlighted } => {
                if *highlighted {
                    buf.fill_rounded_rect(r.0, r.1, r.2 as u32, r.3 as u32, 8, selected);
                }
                draw_text_top(buf, &mut fonts.body, r.0 + 12, centred_y(r, 18), &it.label, primary);
            }
        }
        if focused(it) && v.menu.is_none() {
            let radius = 10.0;
            rings.push((r, radius));
        }
    }
    // the two-colour focus ring (focus-ring-and-rulings 2.2), on top of everything
    for (r, radius) in rings {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, radius, theme);
    }
    f
}

/// Draw the dialog to a PNG file (review, and the tests).
pub fn render_png(v: &DialogView, theme: &Theme, path: &std::path::Path) -> Result<(), String> {
    let f = layout(v);
    let mut buf = Renderer::new(f.w as u32, f.h as u32);
    let mut fonts = Fonts::new();
    paint(&mut buf, theme, &mut fonts, v);
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), f.w as u32, f.h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    let rgb: Vec<u8> = buf.pixels().iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    w.write_image_data(&rgb).map_err(|e| e.to_string())
}


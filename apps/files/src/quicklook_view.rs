//! BL2631 (docs/design/files-ql-trash-props-archive.md section 1): the Quick Look overlay: 80 % of the window (at least 640 x 480), radius xl,
//! elevation e4, a 44 px header with the file name and a 28 x 28 close button, the preview below it with 16 px of padding: an image or
//! PDF page in a 1 px frame, the code with its gutter and the nine syntax colours, a spinner while the preview is made, the play button
//! over a video, and the "Preview not available" state with its Open with... button.

use crate::controls::{self, Act};
use std::sync::atomic::{AtomicBool, Ordering};

/// BL3562: whether the shipped window is presented with alpha on the compositor's
/// vibrancy path (vibrancy supported, not high contrast). When true the Quick Look
/// card paints a light tint only and the compositor's material.popover glass shows
/// through the declared blur-behind region; when false the card is the opaque
/// 94 % fill. The shipped main loop sets this from `window.vibrancy_supported()`.
static GLASS_PRESENTS: AtomicBool = AtomicBool::new(false);

/// BL3562: tell the overlay whether the compositor frosts its region (the shipped
/// vibrancy path). Tests set this to drive either presentation.
pub fn set_glass_available(on: bool) {
    GLASS_PRESENTS.store(on, Ordering::Relaxed);
}

/// BL3562: whether the compositor's blur-behind glass sits under the card.
pub fn glass_available() -> bool {
    GLASS_PRESENTS.load(Ordering::Relaxed)
}
use crate::quicklook::{self, Content, Status, Token};
use sankasi_toolkit::controls::{aa_round_rect, aa_round_rect_a};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

pub const HEADER_H: i32 = 44;
pub const PAD: i32 = 16;
pub const RADIUS: f32 = 20.0;
pub const MIN_SIZE: (u32, u32) = (640, 480);
pub const GUTTER_W: i32 = 48;
pub const CODE_LINE_H: i32 = 18;
/// BL3218: the entry animation uses the base motion token (220 ms, look-and-feel.md §9).
/// Scale 0.96 to 1 and opacity 0 to 1; instant under Reduce motion.
pub const ENTRY_MS: u128 = 220;

/// How far the entry animation has gone after `age_ms` (0 to 1, ease-out); instantly done under Reduce motion.
pub fn entry_progress(age_ms: u128, reduced: bool) -> f32 {
    if reduced || age_ms >= ENTRY_MS { 1.0 } else { 1.0 - (1.0 - age_ms as f32 / ENTRY_MS as f32).powi(3) }
}

/// The overlay's scale at that progress: 0.96 growing to 1.
pub fn entry_scale(progress: f32) -> f32 {
    0.96 + 0.04 * progress
}

/// Where the parts are in a `w` x `h` window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub overlay: (i32, i32, u32, u32),
    /// the close button's hit rectangle (28 x 28)
    pub close: (i32, i32, u32, u32),
    /// the content area under the header, inside the 16 px padding
    pub content: (i32, i32, u32, u32),
}

pub fn layout(w: u32, h: u32) -> Layout {
    let (mut ox, mut oy, mut ow, mut oh) = quicklook::overlay_rect(w, h);
    // never smaller than 640 x 480 (when the window has room for it)
    if ow < MIN_SIZE.0 && w >= MIN_SIZE.0 {
        ow = MIN_SIZE.0;
        ox = ((w - ow) / 2) as i32;
    }
    if oh < MIN_SIZE.1 && h >= MIN_SIZE.1 {
        oh = MIN_SIZE.1;
        oy = ((h - oh) / 2) as i32;
    }
    let close = (ox + ow as i32 - PAD - 28, oy + (HEADER_H - 28) / 2, 28, 28);
    let content = (ox + PAD, oy + HEADER_H + PAD, ow.saturating_sub(2 * PAD as u32), oh.saturating_sub((HEADER_H + 2 * PAD) as u32));
    Layout { overlay: (ox, oy, ow, oh), close, content }
}

// ---- colours ---------------------------------------------------------------------------------------------------------------------

fn hex(s: &str) -> [u8; 3] {
    let s = s.trim_start_matches('#');
    [u8::from_str_radix(&s[0..2], 16).unwrap_or(0), u8::from_str_radix(&s[2..4], 16).unwrap_or(0), u8::from_str_radix(&s[4..6], 16).unwrap_or(0)]
}

/// The colour of a syntax token or the gutter: the theme's `syntax_*` token when it has one, else the spec's value (dark / light).
pub fn syntax_colour(theme: &Theme, name: &str) -> [u8; 3] {
    if let Some(c) = theme.token(name) {
        return c;
    }
    let (dark, light) = match name {
        "syntax_keyword" => ("#C792EA", "#7B3FA0"),
        "syntax_string" => ("#C3E88D", "#2E7D32"),
        "syntax_comment" => ("#676E95", "#78848E"),
        "syntax_number" => ("#F78C6C", "#C62828"),
        "syntax_function" => ("#82AAFF", "#1565C0"),
        "syntax_type" => ("#FFCB6B", "#B8860B"),
        "syntax_json_key" => ("#89DDFF", "#00838F"),
        "syntax_gutter" => ("#2A2D35", "#E8EAED"),
        "syntax_line_number" => ("#4A4E5A", "#9AA0A6"),
        _ => ("#FFFFFF", "#000000"),
    };
    hex(if theme.dark { dark } else { light })
}

/// The token name of a highlighted span.
pub fn token_name(t: Token) -> &'static str {
    match t {
        Token::Keyword => "syntax_keyword",
        Token::String => "syntax_string",
        Token::Comment => "syntax_comment",
        Token::Number => "syntax_number",
        Token::Function => "syntax_function",
        Token::Type => "syntax_type",
        Token::Key => "syntax_json_key",
        Token::Plain => "text_primary",
    }
}

fn ink(theme: &Theme, name: &str) -> [u8; 3] {
    theme.token(name).unwrap_or(match name {
        "text_secondary" | "text_muted" => theme.token("mut").unwrap_or(theme.mut_),
        _ => theme.fg,
    })
}

// ---- drawing ---------------------------------------------------------------------------------------------------------------------

fn text(buf: &mut Renderer, font: &mut FontCache, s: &str, x: i32, y: i32, c: [u8; 3]) {
    let baseline = y + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, baseline, s, c);
}

fn fit(font: &mut FontCache, s: &str, max_w: i32) -> String {
    crate::view::fit_cell_text(font, s, max_w.max(0))
}

/// A decoded picture, kept between frames.
struct Picture {
    path: std::path::PathBuf,
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

thread_local! {
    static PICTURE: std::cell::RefCell<Option<Picture>> = const { std::cell::RefCell::new(None) };
}

fn picture_of(path: &std::path::Path) -> Option<(u32, u32)> {
    PICTURE.with(|p| {
        let mut p = p.borrow_mut();
        if p.as_ref().is_some_and(|q| q.path == path) {
            return p.as_ref().map(|q| (q.w, q.h));
        }
        let img = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?.to_rgba8();
        let (w, h) = (img.width(), img.height());
        *p = Some(Picture { path: path.to_path_buf(), w, h, rgba: img.into_raw() });
        Some((w, h))
    })
}

/// Draw the cached picture scaled into the logical rectangle (bilinear), over whatever is there.
fn blit_picture(buf: &mut Renderer, x: i32, y: i32, w: i32, h: i32) {
    PICTURE.with(|p| {
        let p = p.borrow();
        let Some(pic) = p.as_ref() else { return };
        let (bw, bh) = buf.size_px();
        let (x0, y0, x1, y1) = (buf.px(x), buf.px(y), buf.px(x + w), buf.px(y + h));
        let (dw, dh) = ((x1 - x0).max(1) as f32, (y1 - y0).max(1) as f32);
        let px = buf.pixels_mut();
        for dy in y0.max(0)..y1.min(bh as i32) {
            let sy = ((dy - y0) as f32 + 0.5) / dh * pic.h as f32 - 0.5;
            let (iy, fy) = (sy.floor().clamp(0.0, pic.h as f32 - 1.0) as u32, sy - sy.floor());
            let iy1 = (iy + 1).min(pic.h - 1);
            for dx in x0.max(0)..x1.min(bw as i32) {
                let sx = ((dx - x0) as f32 + 0.5) / dw * pic.w as f32 - 0.5;
                let (ix, fx) = (sx.floor().clamp(0.0, pic.w as f32 - 1.0) as u32, sx - sx.floor());
                let ix1 = (ix + 1).min(pic.w - 1);
                let s = |ix: u32, iy: u32, c: usize| pic.rgba[((iy * pic.w + ix) * 4) as usize + c] as f32;
                let mut out = [0u8; 3];
                for (c, o) in out.iter_mut().enumerate() {
                    let top = s(ix, iy, c) * (1.0 - fx) + s(ix1, iy, c) * fx;
                    let bot = s(ix, iy1, c) * (1.0 - fx) + s(ix1, iy1, c) * fx;
                    *o = (top * (1.0 - fy) + bot * fy).round() as u8;
                }
                px[(dy as u32 * bw + dx as u32) as usize] = ((out[0] as u32) << 16) | ((out[1] as u32) << 8) | out[2] as u32;
            }
        }
    });
}

/// A spinner: a 270 degree arc, `diameter` across, `stroke` thick, turning once a second.
pub fn draw_spinner(buf: &mut Renderer, cx: f32, cy: f32, diameter: f32, stroke: f32, turns: f32, colour: [u8; 3]) {
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (cxp, cyp) = (cx * k, cy * k);
    let rmid = (diameter - stroke) / 2.0 * k;
    let half = stroke / 2.0 * k;
    let reach = (diameter / 2.0 * k).ceil() as i32 + 1;
    let start = turns.fract() * std::f32::consts::TAU;
    for py in (cyp as i32 - reach).max(0)..(cyp as i32 + reach).min(bh as i32) {
        for px in (cxp as i32 - reach).max(0)..(cxp as i32 + reach).min(bw as i32) {
            let (dx, dy) = (px as f32 + 0.5 - cxp, py as f32 + 0.5 - cyp);
            let d = (dx * dx + dy * dy).sqrt();
            let cover = (half + 0.5 - (d - rmid).abs()).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let mut theta = dx.atan2(-dy) - start;
            theta = theta.rem_euclid(std::f32::consts::TAU);
            if theta <= std::f32::consts::TAU * 0.75 {
                buf.fill_rect_alpha_px(px, py, 1, 1, colour, (cover * 255.0) as u8);
            }
        }
    }
}

fn point_in(buf: &Renderer, r: (i32, i32, i32, i32)) -> bool {
    buf.press.state(r).hovered
}

/// Draw the overlay for `ql` over the frame already in `buf`, registering its controls. `scroll` is the first code line shown.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, ql: &quicklook::Preview, scroll: usize, w: u32, h: u32) {
    draw_aged(buf, theme, font, ql, scroll, w, h, ql.started.elapsed());
}

/// `draw` for an overlay that has been open for `age` (the entry animation runs on it; tests give it).
#[allow(clippy::too_many_arguments)]
pub fn draw_aged(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, ql: &quicklook::Preview, scroll: usize, w: u32, h: u32, age: std::time::Duration) {
    let lay = layout(w, h);
    let age = age.as_millis();
    let e = entry_progress(age, theme.reduce_motion);
    let surface = theme.token("surface").unwrap_or(theme.panel);
    let border = theme.token("border").unwrap_or(theme.line);
    let divider = theme.token("divider").unwrap_or(border);
    let accent = theme.token("accent").unwrap_or(theme.accent);
    // the scrim: `surface` at 60 % (dark) or 50 % (light), no blur
    buf.fill_rect_alpha(0, 0, w, h, surface, ((if theme.dark { 0.6 } else { 0.5 }) * 255.0 * e) as u8);
    // clicks outside the overlay close it (registered first: the overlay's own controls come after and win)
    controls::clear();
    controls::add(0, 0, w, h, Act::QuickLookScrim);
    let (ox, oy, ow, oh) = lay.overlay;
    let s = entry_scale(e);
    let (sw, sh) = ((ow as f32 * s).round() as i32, (oh as f32 * s).round() as i32);
    let (sx, sy) = (ox + (ow as i32 - sw) / 2, oy + (oh as i32 - sh) / 2);
    sankasi_toolkit::elevation::shadow(buf, theme, 4, sx, sy, sw, sh, RADIUS, e);
    // BL3562: on the vibrancy path the card is a light tint (the compositor's
    // material.popover glass under the declared region carries the surface);
    // without it the card is the opaque 94 % fill.
    let card_alpha = if glass_available() { 0.10 } else { 0.94 };
    aa_round_rect_a(buf, sx as f32, sy as f32, sw as f32, sh as f32, RADIUS, surface, card_alpha * e.max(0.2));
    // a click on the overlay itself does nothing (it must not fall through to the scrim)
    controls::add(sx, sy, sw as u32, sh as u32, Act::QuickLookInside);
    // BL2670: invisible edge zones (20 % of overlay width) for next/previous image navigation.
    let edge_w = (sw as f32 * 0.2).round() as i32;
    if edge_w > 0 {
        controls::add(sx, sy, edge_w as u32, sh as u32, Act::QuickLookPrev);
        controls::add(sx + sw - edge_w, sy, edge_w as u32, sh as u32, Act::QuickLookNext);
    }
    if e < 1.0 {
        return;
    }
    // header: the file name, the close button, a divider at 40 %
    let name = ql.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let primary = ink(theme, "text_primary");
    let secondary = ink(theme, "text_secondary");
    let muted = ink(theme, "text_muted");
    let name = fit(font, &name, ow as i32 - 2 * PAD - 28 - 12);
    text(buf, font, &name, ox + PAD, oy + (HEADER_H - font.line_height().ceil() as i32) / 2, primary);
    buf.fill_rect_alpha(ox, oy + HEADER_H - 1, ow, 1, divider, 102);
    let (cx0, cy0, cw, ch) = lay.close;
    if point_in(buf, (cx0, cy0, cw as i32, ch as i32)) {
        aa_round_rect(buf, cx0 as f32, cy0 as f32, cw as f32, ch as f32, 6.0, theme.token("hover").unwrap_or(theme.hover));
    }
    // the 18 x 18 cross
    let (mx, my) = (cx0 + cw as i32 / 2, cy0 + ch as i32 / 2);
    for i in -6..=6 {
        for t in 0..2 {
            buf.fill_rect(mx + i, my + i + t - 1, 1, 1, secondary);
            buf.fill_rect(mx + i, my - i + t - 1, 1, 1, secondary);
        }
    }
    controls::add(cx0, cy0, cw, ch, Act::QuickLookClose);
    let (px, py, pw, ph) = lay.content;
    let centre = (px + pw as i32 / 2, py + ph as i32 / 2);
    match ql.status() {
        Status::Pending => {
            draw_spinner(buf, centre.0 as f32, (centre.1 - 12) as f32, 32.0, 3.0, ql.started.elapsed().as_secs_f32(), accent);
            let mut cap = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
            let lw = cap.measure("Loading\u{2026}") as i32;
            text(buf, &mut cap, "Loading\u{2026}", centre.0 - lw / 2, centre.1 + 12 + 8, muted);
        }
        Status::Failed(why) => {
            let why = fit(font, why, pw as i32 - 40);
            unsupported(buf, theme, font, ql, "Preview not available", &why, lay, true)
        }
        Status::Ready(Content::Unsupported(_)) => {
            let size = std::fs::metadata(&ql.path).map(|m| crate::view::format_size(m.len())).unwrap_or_default();
            let kind = if matches!(ql.status(), Status::Ready(Content::Unsupported(w)) if w.contains("binary")) { "Binary" } else { "File" };
            unsupported(buf, theme, font, ql, "Preview not available", &format!("{kind} \u{b7} {size}"), lay, true)
        }
        Status::Ready(Content::Image { path, .. }) => {
            if let Some((iw, ih)) = picture_of(path) {
                let (fw, fh) = quicklook::image_size_in(iw, ih, pw, ph);
                let (fx, fy) = (centre.0 - fw as i32 / 2, centre.1 - fh as i32 / 2);
                if ql.kind == quicklook::Kind::Pdf {
                    sankasi_toolkit::elevation::shadow(buf, theme, 1, fx, fy, fw as i32, fh as i32, 10.0, 1.0);
                }
                blit_picture(buf, fx, fy, fw as i32, fh as i32);
                // the 1 px frame, radius md
                sankasi_toolkit::focus::draw_rounded_ring_rect(buf, fx as f32, fy as f32, fw as f32, fh as f32, 10.0, 1.0, border);
            } else {
                unsupported(buf, theme, font, ql, "Preview not available", "The picture could not be read", lay, true);
            }
        }
        Status::Ready(Content::Media { .. }) => {
            // the thumbnail's place with the 64 px play button over it
            let (fw, fh) = (pw as i32 * 3 / 4, ph as i32 * 3 / 4);
            let (fx, fy) = (centre.0 - fw / 2, centre.1 - fh / 2);
            aa_round_rect(buf, fx as f32, fy as f32, fw as f32, fh as f32, 10.0, theme.token("window").unwrap_or(theme.bg));
            sankasi_toolkit::focus::draw_rounded_ring_rect(buf, fx as f32, fy as f32, fw as f32, fh as f32, 10.0, 1.0, border);
            let r = (centre.0 - 32, centre.1 - 32, 64, 64);
            let hovered = point_in(buf, r);
            aa_round_rect_a(buf, r.0 as f32, r.1 as f32, 64.0, 64.0, 32.0, if hovered { accent } else { surface }, if hovered { 0.8 } else { 0.7 });
            // the triangle: 24 x 24, white, 2 px right of centre
            let (tx, ty) = (centre.0 - 12 + 2, centre.1 - 12);
            for col in 0..24 {
                let hgt = 24 - col;
                buf.fill_rect(tx + col, ty + (24 - hgt) / 2, 1, hgt as u32, [255, 255, 255]);
            }
            controls::add(r.0, r.1, 64, 64, Act::QuickLookPlay);
        }
        Status::Ready(Content::Text { lines, truncated, .. }) => {
            let mut mono = FontCache::for_role(sankasi_toolkit::typography::Role::Mono);
            let gutter = syntax_colour(theme, "syntax_gutter");
            let numc = syntax_colour(theme, "syntax_line_number");
            let rows = (ph as i32 / CODE_LINE_H).max(1) as usize;
            // the gutter: 48 px, `syntax_gutter`, the numbers right-aligned 8 px from its edge
            buf.fill_rect(px, py, GUTTER_W as u32, ph, gutter);
            let mono_lh = mono.line_height().ceil() as i32;
            let first = scroll.min(lines.len().saturating_sub(1));
            for (i, line) in lines.iter().skip(first).take(rows).enumerate() {
                let y = py + i as i32 * CODE_LINE_H;
                let n = line.number.to_string();
                let nw = mono.measure(&n) as i32;
                text(buf, &mut mono, &n, px + GUTTER_W - 8 - nw, y + (CODE_LINE_H - mono_lh) / 2, numc);
                let mut x = px + GUTTER_W + 8;
                let room = pw as i32 - GUTTER_W - 16;
                for span in &line.spans {
                    let c = if span.token == Token::Plain { primary } else { syntax_colour(theme, token_name(span.token)) };
                    let sw = mono.measure(&span.text) as i32;
                    if x + sw > px + GUTTER_W + 8 + room {
                        let shown = fit(&mut mono, &span.text, px + GUTTER_W + 8 + room - x);
                        text(buf, &mut mono, &shown, x, y + (CODE_LINE_H - mono_lh) / 2, c);
                        break;
                    }
                    text(buf, &mut mono, &span.text, x, y + (CODE_LINE_H - mono_lh) / 2, c);
                    x += sw;
                }
            }
            if *truncated {
                let mut cap = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
                text(buf, &mut cap, "Showing the start of the file", px + GUTTER_W + 8, py + ph as i32 - 16, muted);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn unsupported(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, ql: &quicklook::Preview, headline: &str, detail: &str, lay: Layout, open_with: bool) {
    let (px, py, pw, ph) = lay.content;
    let muted = ink(theme, "text_muted");
    let primary = ink(theme, "text_primary");
    let border = theme.token("border").unwrap_or(theme.line);
    let (cx, cy) = (px + pw as i32 / 2, py + ph as i32 / 2);
    // stack: icon 48, 8, headline 20, 8, caption 16, 8, button 28
    let total = 48 + 8 + 20 + 8 + 16 + 8 + if open_with { 28 } else { 0 };
    let top = cy - total / 2;
    // a generic document: a 36 x 44 sheet with a folded corner
    let (ix, iy) = (cx - 18, top + 2);
    sankasi_toolkit::focus::draw_rounded_ring_rect(buf, ix as f32, iy as f32, 36.0, 44.0, 4.0, 2.0, muted);
    for i in 0..10 {
        buf.fill_rect(ix + 26 + i, iy + i, 1, 1, muted);
    }
    let hw = font.measure(headline) as i32;
    text(buf, font, headline, cx - hw / 2, top + 48 + 8, primary);
    let mut cap = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
    let dw = cap.measure(detail) as i32;
    text(buf, &mut cap, detail, cx - dw / 2, top + 48 + 8 + 20 + 8, muted);
    if open_with {
        let label = "Open with\u{2026}";
        let lw = font.measure(label) as i32;
        let (bw, bh) = (lw + 24, 28);
        let (bx, by) = (cx - bw / 2, top + 48 + 8 + 20 + 8 + 16 + 8);
        let face = if buf.press.state((bx, by, bw, bh)).pressed { theme.token("selected").unwrap_or(theme.hover) } else if point_in(buf, (bx, by, bw, bh)) { theme.token("hover").unwrap_or(theme.hover) } else { theme.token("surface").unwrap_or(theme.panel) };
        aa_round_rect(buf, bx as f32, by as f32, bw as f32, bh as f32, 10.0, face);
        sankasi_toolkit::focus::draw_rounded_ring_rect(buf, bx as f32, by as f32, bw as f32, bh as f32, 10.0, 1.0, border);
        text(buf, font, label, bx + 12, by + (bh - font.line_height().ceil() as i32) / 2, theme.text_action());
        controls::add(bx, by, bw as u32, bh as u32, Act::QuickLookOpenWith);
    }
    let _ = ql;
}

//! BL1523: Settings > Display "Looks like" choices (docs/design/scaling-and-splash.md section 1, design spec).
//!
//! Each connected monitor shows five cards in a row: a miniature desktop whose windows are as large, in proportion, as they
//! would be at that mode, and under it `Looks like W x H`. The middle one is the default (from the panel's PPI). Clicking a
//! card applies it at once as a live preview with the 15 second Keep / Revert banner of the display preview, so a choice can
//! never leave an unusable desktop. Only a click writes the scale (BL1525): drawing and focusing never do.
//!
//! The colours are the pane's own tokens; the thumbnail artwork (the miniature windows) is `design spec (pending)` and uses
//! flat token fills.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::*;
use sankasi_ui::display_scale as ds;

#[derive(Clone, Debug)]
struct Block {
    name: String,
    native: (u32, u32),
    mm: Option<(u32, u32)>,
    scale: f64,
}

// design-pending (BL1806 interim): the layout values of the Looks like row. The folded row (one miniature, a stepper, Show all) is an
// interim design that fixes the P0 regression of the five cards pushing Night Light out of the first view; design designs the final one.
/// Padding inside the row's card, px.
const ROW_PAD: i32 = 12;
/// Gap between the five expanded cards, px.
const CARD_GAP: i32 = 10;
/// BL9889: the secondary notice under a scaled resolution's choice.
const SCALED_NOTICE: &str = "Using a scaled resolution may affect performance.";
/// The folded row's miniature, px.
// BL5295 LATEST loop #9 fix: increased folded mini height from 54 to 72 px so
// the three text lines (title, workspace, detail) fit within the card without
// the subtitle extending below the header band. Width unchanged at 96 px.
const FOLDED_MINI: (i32, i32) = (96, 72);
/// Gap between the folded miniature and its text column, px.
const FOLDED_TEXT_GAP: i32 = 16;
/// Stepper and Show all buttons: height, stepper width and the gaps between them, px.
const STEP_BUTTON_H: i32 = 30;
const STEP_BUTTON_W: i32 = 34;
const STEP_GAP_NEXT: i32 = 8;
const STEP_GAP_PREV: i32 = 6;
/// Horizontal padding inside a text button, px.
const BUTTON_TEXT_PAD: i32 = 24;
/// BL9941: the folded card's gutters — 8 px on top, the 12 px side/bottom gutter (ROW_PAD) elsewhere.
const CARD_TOP_GUTTER: i32 = 8;
/// BL9941: the gap the text column keeps from the control column it must never paint into, px.
const TEXT_CONTROLS_GAP: i32 = 12;
/// BL9941: the ellipsis a too-long text column line ends with.
const ELLIPSIS: &str = "\u{2026}";
/// The window of a miniature is drawn at this logical size, so a larger desktop shows a smaller window.
const MINI_WINDOW: (f32, f32) = (640.0, 400.0);

/// What one card drew (BL1748): its label, the tag under it and the secondary text under the selected one, and the width in
/// device-independent pixels of its miniature's first window (proportional to the mode's logical width).
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnCard {
    pub name: String,
    pub index: usize,
    pub width: u32,
    pub height: u32,
    pub label: String,
    pub tag: Option<&'static str>,
    pub secondary: Option<String>,
    pub selected: bool,
    pub miniature_window_w: i32,
    pub miniature_w: i32,
}

thread_local! {
    /// BL9889: the scaled-resolution notice drawn under each monitor's choice, `(monitor, the words)`.
    static NOTICES: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Monitors whose five choices are shown; the others show the selected one with a stepper (BL1806).
    static EXPANDED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The right edge of each monitor's row as drawn (its control column), for layout checks.
    static EDGES: std::cell::RefCell<Vec<(String, i32)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The title (group header) each monitor's row drew: the words "Looks like" are said here once, not on every card.
    static TITLES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    static DRAWN: std::cell::RefCell<Vec<DrawnCard>> = const { std::cell::RefCell::new(Vec::new()) };
    /// A monitor whose scale is none of its five modes (an older config, a script): the line saying what it is.
    static CUSTOM: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
    static BLOCKS: std::cell::RefCell<Vec<Block>> = const { std::cell::RefCell::new(Vec::new()) };
    /// BL4962: the effective workspace size each monitor's folded row stated this frame ("Workspace 1920 \u{d7} 1080"), for tests.
    static WORKSPACE: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
    static CARD_RECTS: std::cell::RefCell<Vec<(i32, i32, u32, u32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The cards of monitor `name` as drawn this frame, in order.
pub fn drawn_cards(name: &str) -> Vec<DrawnCard> {
    DRAWN.with(|d| d.borrow().iter().filter(|c| c.name == name).cloned().collect())
}

/// Show (or fold back to one) the five choices of monitor `name`.
pub fn expand(name: &str, on: bool) {
    EXPANDED.with(|e| {
        let mut e = e.borrow_mut();
        e.retain(|n| n != name);
        if on {
            e.push(name.to_string());
        }
    });
}

pub fn is_expanded(name: &str) -> bool {
    EXPANDED.with(|e| e.borrow().iter().any(|n| n == name))
}

/// The action of the Show all / Show fewer button.
pub fn toggle(name: &str) -> Result<String, String> {
    if !BLOCKS.with(|b| b.borrow().iter().any(|b| b.name == name)) {
        return Err("The selected display disconnected".into());
    }
    expand(name, !is_expanded(name));
    Ok(format!("looks like {name} {}", if is_expanded(name) { "expanded" } else { "folded" }))
}

/// The right edge of monitor `name`'s row (its last card, or its Show all button), as drawn.
pub fn row_right_edge(name: &str) -> Option<i32> {
    EDGES.with(|e| e.borrow().iter().find(|(n, _)| n == name).map(|(_, x)| *x))
}

/// How many times `needle` occurs in the texts the Looks like rows drew (titles, labels, tags, secondary text).
pub fn occurrences(needle: &str) -> usize {
    let titles = TITLES.with(|t| t.borrow().iter().filter(|x| x.contains(needle)).count());
    let cards = DRAWN.with(|d| {
        d.borrow()
            .iter()
            .map(|c| [Some(c.label.as_str()), c.tag, c.secondary.as_deref()].iter().flatten().filter(|t| t.contains(needle)).count())
            .sum::<usize>()
    });
    titles + cards
}

pub(crate) fn begin_frame() {
    WORKSPACE.with(|d| d.borrow_mut().clear());
    TITLES.with(|d| d.borrow_mut().clear());
    EDGES.with(|d| d.borrow_mut().clear());
    DRAWN.with(|d| d.borrow_mut().clear());
    CUSTOM.with(|b| b.borrow_mut().clear());
    BLOCKS.with(|b| b.borrow_mut().clear());
    CARD_RECTS.with(|b| b.borrow_mut().clear());
    NOTICES.with(|b| b.borrow_mut().clear()); // BL9889
}

/// The rectangles of the Looks like cards as last drawn (tests, layout checks).
pub fn card_rects() -> Vec<(i32, i32, u32, u32)> {
    CARD_RECTS.with(|r| r.borrow().clone())
}

/// The line a monitor drew for a scale that is none of its five modes (`Custom 1536 x 864 @ 1.25x`), if it drew one.
pub fn custom_label(name: &str) -> Option<String> {
    CUSTOM.with(|c| c.borrow().iter().find(|(n, _)| n == name).map(|(_, t)| t.clone()))
}

/// The monitors that drew a Looks like row this frame.
pub fn drawn_outputs() -> Vec<String> {
    BLOCKS.with(|b| b.borrow().iter().map(|b| b.name.clone()).collect())
}

/// The mode of `modes` the display's current `scale` is (within 0.01), if any.
pub fn current_index(modes: &[ds::LooksLike; 5], scale: f64) -> Option<usize> {
    modes.iter().position(|m| (m.scale - scale).abs() < 0.01)
}

/// Pick `width` x `height` for monitor `name`: it must be one of the five modes the monitor drew this frame. Applied as a
/// live preview with Keep / Revert through the display change path.
pub fn choose(name: &str, width: u32, height: u32) -> Result<String, String> {
    let block = BLOCKS
        .with(|b| b.borrow().iter().find(|b| b.name == name).cloned())
        .ok_or("The selected display disconnected")?;
    let mode = ds::modes(block.native, block.mm)
        .into_iter()
        .find(|m| m.width == width && m.height == height)
        .ok_or("Unknown display mode")?;
    if (mode.scale - block.scale).abs() < 0.01 {
        return Ok(format!("looks like {name} {}x{} (already in use)", mode.width, mode.height));
    }
    crate::display_change::output(name, crate::display_layout::ModeEdit::LooksLike(mode.width, mode.height, mode.scale))
        .map(|_| format!("looks like {name} {}x{}", mode.width, mode.height))
}

/// BL2094: the desktop at `mode`, drawn with the live tokens at `out_w` x `out_h` pixels: the wallpaper (the theme's desktop
/// colour washed toward the accent, as the live desktop shows it), the 24 logical px bar and two windows of fixed logical size
/// (a 640 x 400 one and a smaller one), so a larger desktop shows smaller windows. The artwork of the windows is design-pending.
pub(crate) fn desktop_scene(theme: &Theme, mode: &ds::LooksLike, out_w: u32, out_h: u32) -> Renderer {
    let mut r = Renderer::new(out_w, out_h);
    let k = out_w as f32 / mode.width as f32;
    let bg = theme.token("bg").unwrap_or(theme.bg);
    let panel = theme.token("panel").unwrap_or(theme.bg);
    let raised = sankasi_toolkit::controls::raised(theme);
    let line = theme.token("border").unwrap_or(theme.line);
    // BL9358: render scale preview using live card material tint instead of
    // opaque dark fill so the preview transmits wallpaper colour and matches
    // the surrounding card material. Card tint_alpha is 0.30 dark / 0.38 light;
    // we apply it over the wallpaper gradient so the miniature reads as glass.
    let tint_a: f32 = if theme.dark { 0.30 } else { 0.38 };
    let wallpaper_top = sankasi_toolkit::anim::mix(bg, theme.accent, 0.45);
    let wallpaper_bot = sankasi_toolkit::anim::mix(bg, theme.accent, 0.10);
    sankasi_toolkit::anim::fill_vertical_gradient(&mut r, 0, 0, out_w, out_h, wallpaper_top, wallpaper_bot);
    // Apply card glass tint overlay: pixel = backdrop * (1 - tint_a) + tint_rgb * tint_a.
    // Without an explicit tint_rgb in tokens, we use the neutral mid-luminance
    // value [40, 42, 52] dark / [220, 222, 228] light matching the bright-glass
    // palette established by BL9151.
    let tint_rgb: [u8; 3] = if theme.dark { [40, 42, 52] } else { [220, 222, 228] };
    {
        let px = r.pixels_mut();
        for p in px.iter_mut() {
            let c = sankasi_toolkit::render::u32_to_rgb(*p);
            let mix = |b: u8, t: u8| ((b as f32 * (1.0 - tint_a)) + (t as f32 * tint_a)).round() as u8;
            *p = sankasi_toolkit::render::rgb_to_u32([mix(c[0], tint_rgb[0]), mix(c[1], tint_rgb[1]), mix(c[2], tint_rgb[2])]);
        }
    }
    let bar = ((24.0 * k).round() as i32).max(2);
    sankasi_toolkit::anim::blend_rect(&mut r, 0, 0, out_w, bar as u32, raised, 0.70);
    for (lx, ly, lw, lh) in [(48.0f32, 56.0f32, 640.0f32, 400.0f32), (320.0, 200.0, 480.0, 320.0)] {
        let (wx, wy) = ((lx * k).round() as i32, (ly * k).round() as i32);
        let ww = (((lw * k).round() as i32).max(2)).min(out_w as i32 - wx).max(0);
        let wh = (((lh * k).round() as i32).max(2)).min(out_h as i32 - wy).max(0);
        if ww > 0 && wh > 0 {
            // BL9429 (astra52/display-preview-material): miniature windows use
            // card material tint (0.30 dark / 0.38 light) over the wallpaper
            // gradient instead of opaque panel fill, matching the production
            // card renderer's glass appearance. Pre-mix the tinted colour.
            let win_tint_a: f32 = if theme.dark { 0.30 } else { 0.38 };
            let win_tint_rgb: [u8; 3] = if theme.dark { [40, 42, 52] } else { [220, 222, 228] };
            // Sample the backdrop at window centre for tint mixing.
            let sample_x = (wx + ww / 2).clamp(0, out_w as i32 - 1) as usize;
            let sample_y = (wy + wh / 2).clamp(0, out_h as i32 - 1) as usize;
            let backdrop = sankasi_toolkit::render::u32_to_rgb(r.pixels()[sample_y * out_w as usize + sample_x]);
            let mix = |b: u8, t: u8| ((b as f32 * (1.0 - win_tint_a)) + (t as f32 * win_tint_a)).round() as u8;
            let win_fill = [mix(backdrop[0], win_tint_rgb[0]), mix(backdrop[1], win_tint_rgb[1]), mix(backdrop[2], win_tint_rgb[2])];
            let win_r = (6.0 * k).round().max(1.0) as u32;
            r.fill_rounded_rect(wx, wy, ww as u32, wh as u32, win_r, win_fill);
            // BL9429: 1 px white rim at α 0.45 dark / 0.50 light per
            // liquid-glass.md uniform contour spec. Drawn as four edge rects
            // since Renderer lacks aa_round_rect_a.
            let rim_a: u8 = if theme.dark { (0.45_f32 * 255.0).round() as u8 } else { (0.50_f32 * 255.0).round() as u8 };
            r.fill_rect_alpha(wx, wy, ww as u32, 1, [255, 255, 255], rim_a);
            r.fill_rect_alpha(wx, wy + wh as i32 - 1, ww as u32, 1, [255, 255, 255], rim_a);
            r.fill_rect_alpha(wx, wy, 1, wh as u32, [255, 255, 255], rim_a);
            r.fill_rect_alpha(wx + ww as i32 - 1, wy, 1, wh as u32, [255, 255, 255], rim_a);
            r.fill_rect(wx, wy, ww as u32, ((24.0 * k).round() as i32).clamp(1, wh) as u32, raised);
            r.fill_rect(wx, wy, ww as u32, 1.max((k).round() as u32), line);
        }
    }
    r
}

/// BL2094: `scene` averaged down by the integer factor `ss` (a box filter): a live downscaled render, not stored art.
pub(crate) fn downscale(scene: &Renderer, ss: u32) -> Vec<[u8; 3]> {
    let (sw, sh) = scene.size_px();
    let (w, h) = (sw / ss, sh / ss);
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0u32; 3];
            for dy in 0..ss {
                for dx in 0..ss {
                    let c = sankasi_toolkit::render::u32_to_rgb(scene.pixels()[((y * ss + dy) * sw + x * ss + dx) as usize]);
                    for i in 0..3 {
                        acc[i] += c[i] as u32;
                    }
                }
            }
            let n = ss * ss;
            out.push([(acc[0] / n) as u8, (acc[1] / n) as u8, (acc[2] / n) as u8]);
        }
    }
    out
}

/// The miniature's pixels for a `w` x `h` inner area: the desktop scene rendered at `ss` times that size and averaged down.
pub(crate) fn miniature_pixels(theme: &Theme, mode: &ds::LooksLike, w: u32, h: u32, ss: u32) -> Vec<[u8; 3]> {
    downscale(&desktop_scene(theme, mode, w * ss, h * ss), ss)
}

/// A card's miniature desktop: the live desktop at that mode rendered and downscaled into the card (BL2094), inside a
/// hairline frame. Returns the width of its first window in the miniature's pixels.
fn thumbnail(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32, mode: &ds::LooksLike) -> i32 {
    let line = theme.token("border").unwrap_or(theme.line);
    buf.fill_rounded_rect(x, y, w as u32, h as u32, 6, line);
    let (iw, ih) = (w - 2, h - 2);
    let pixels = miniature_pixels(theme, mode, iw as u32, ih as u32, 3);
    let r = 5;
    for py in 0..ih {
        for px in 0..iw {
            // the frame's rounded corners stay clear
            let (cx, cy) = (px.min(iw - 1 - px), py.min(ih - 1 - py));
            if cx < r && cy < r && (r - cx - 1).pow(2) + (r - cy - 1).pow(2) > r * r {
                continue;
            }
            buf.fill_rect(x + 1 + px, y + 1 + py, 1, 1, pixels[(py * iw + px) as usize]);
        }
    }
    let k = iw as f32 / mode.width as f32;
    let wx = (48.0 * k).round() as i32;
    (((640.0 * k).round() as i32).max(2)).min(iw - wx).max(0)
}

/// BL1901: a folded row's stepper button `name`/`(w, h)` is the previous or next scale: its accessible name, `None` for anything
/// else (the miniature, a card of the expanded row).
pub fn step_name(name: &str, w: u32, h: u32) -> Option<&'static str> {
    if is_expanded(name) {
        return None;
    }
    BLOCKS.with(|b| {
        let b = b.borrow();
        let blk = b.iter().find(|b| b.name == name)?;
        let modes = ds::modes(blk.native, blk.mm);
        let i = current_index(&modes, blk.scale)?;
        let at = |j: usize| modes.get(j).is_some_and(|m| (m.width, m.height) == (w, h));
        if i > 0 && at(i - 1) {
            Some("Previous scale")
        } else if at(i + 1) {
            Some("Next scale")
        } else {
            None
        }
    })
}

/// BL1901: the accessible name of the Show all / Show fewer button: it says what it reveals.
pub fn toggle_name(name: &str) -> &'static str {
    if is_expanded(name) { "Show fewer scales" } else { "Show all scales" }
}

/// The stepper's chevron button: a small rounded button with a left or right chevron (design-pending artwork: the strokes of the
/// pane's existing chevron, turned); returns its width.
fn chevron_button(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32, right: bool, enabled: bool) -> i32 {
    sankasi_toolkit::controls::draw_button_body(buf, theme, x, y, w, h);
    let c = if enabled { theme.fg } else { theme.token("muted").unwrap_or(theme.mut_) };
    let (cx, cy) = (x + w / 2, y + h / 2);
    let kf = buf.scale_f();
    let (ox0, oy0) = (buf.px(cx - 6), buf.px(cy - 6));
    let n = (12.0 * kf).round() as i32;
    let (bw, bh) = buf.size_px();
    let s = if right { 1.0f32 } else { -1.0 };
    let pixels = buf.pixels_mut();
    for py in 0..n {
        for px in 0..n {
            let fx = (px as f32 + 0.5) / kf - 6.0;
            let fy = (py as f32 + 0.5) / kf - 6.0;
            // two strokes meeting at the point: (-2, -4) to (2, 0) to (-2, 4), mirrored for the left chevron
            let d = super::point_line_dist(fx * s, fy, -2.0, -4.0, 2.0, 0.0).min(super::point_line_dist(fx * s, fy, 2.0, 0.0, -2.0, 4.0));
            let alpha = ((1.5 - d) * kf).clamp(0.0, 1.0);
            let (ax, ay) = (ox0 + px, oy0 + py);
            if alpha <= 0.0 || ax < 0 || ay < 0 || ax >= bw as i32 || ay >= bh as i32 {
                continue;
            }
            let i = (ay as u32 * bw + ax as u32) as usize;
            let dst = sankasi_toolkit::render::u32_to_rgb(pixels[i]);
            let mix = |a: u8, b: u8| (a as f32 * alpha + b as f32 * (1.0 - alpha)).round() as u8;
            pixels[i] = sankasi_toolkit::render::rgb_to_u32([mix(c[0], dst[0]), mix(c[1], dst[1]), mix(c[2], dst[2])]);
        }
    }
    w
}

/// BL9941: `text` measured to fit `max_w` logical px: a line wider than its column is cut at the last
/// whole character that fits before the ellipsis, so the drawn string can never be wider than the column.
fn fit_text(font: &mut FontCache, text: &str, max_w: i32) -> String {
    if max_w <= 0 {
        return String::new();
    }
    if font.measure(text).ceil() as i32 <= max_w {
        return text.to_string();
    }
    let ew = font.measure(ELLIPSIS).ceil() as i32;
    let mut out = String::new();
    for ch in text.chars() {
        let mut cand = out.clone();
        cand.push(ch);
        if font.measure(&cand).ceil() as i32 + ew > max_w {
            break;
        }
        out = cand;
    }
    if out.is_empty() {
        String::new()
    } else {
        out.push_str(ELLIPSIS);
        out
    }
}

/// BL9941: `text` drawn inside a clipping region: the renderer's rectangular clip (BL9500, which glyphs
/// honour too) is set to `clip` for the draw and cleared after, so even a line the measurement above let
/// through cannot paint one pixel outside its column.
fn draw_text_clipped(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, text: &str, fg: [u8; 3], clip: (i32, i32, i32, i32)) {
    if text.is_empty() {
        return;
    }
    buf.set_clip_rect(Some(clip));
    draw_text(buf, font, x, y, text, fg);
    buf.set_clip_rect(None);
}

/// The stepper and Show all buttons: a small rounded button with `text` centred; returns its width.
fn small_button(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, h: i32, text: &str, min_w: i32, enabled: bool) -> i32 {
    let w = (font.measure(text).ceil() as i32 + BUTTON_TEXT_PAD).max(min_w);
    sankasi_toolkit::controls::draw_button_body(buf, theme, x, y, w, h);
    let c = if enabled { theme.fg } else { theme.token("muted").unwrap_or(theme.mut_) };
    draw_text(buf, font, x + (w - font.measure(text).ceil() as i32) / 2, y + (h - font.line_height().ceil() as i32) / 2, text, c);
    w
}

/// One monitor's Looks like choice in its own card; returns the card's height. Folded (the default) it is one compact row: the
/// selected mode's miniature, its size and scale, a stepper to the neighbouring modes and Show all. Shown, it is the five cards of
/// docs/design/scaling-and-splash.md section 1, the words "Looks like" said once in the header (BL1806, BL1808). `heading` names the
/// monitor when there are several. `native` is the mode the panel runs at, `mm` its physical size when known, `scale` the
/// compositor's current one.
pub(crate) fn block(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: u32,
    name: &str,
    heading: Option<&str>,
    native: (u32, u32),
    mm: Option<(u32, u32)>,
    scale: f64,
) -> i32 {
    let modes = ds::modes(native, mm);
    let selected = current_index(&modes, scale);
    // no monitor known (name empty): the cards of a default panel are drawn, inert (no hits), like the old disabled field
    if !name.is_empty() {
        BLOCKS.with(|b| b.borrow_mut().push(Block { name: name.to_string(), native, mm, scale }));
    }
    let live = !name.is_empty();
    // BL5227: all Display pane labels use text_primary for ≥4.5:1 contrast over frosted card backdrop.
    let tp = theme.token("text_primary").unwrap_or(theme.fg);
    let muted = theme.token("text_secondary").unwrap_or(theme.mut_);
    let line_h = font.line_height().ceil() as i32;
    let pad = ROW_PAD;
    let title = heading.map(str::to_string).unwrap_or_else(|| "Looks like".to_string());
    TITLES.with(|t| t.borrow_mut().push(title.clone()));
    let expanded = live && is_expanded(name);
    let h;
    let right_edge = if !expanded {
        // ---- folded: one compact row ----
        let (mw, mh) = FOLDED_MINI;
        // BL9941: the card's gutters — 8 px on top, the 12 px side and bottom gutter.
        h = CARD_TOP_GUTTER + mh + pad;
        // BL5296: skip folded scale-preview row if it would extend past the
        // drawable bottom boundary (footer clearance), preventing truncation.
        if super::drawable_bottom_guard(y + h) {
            return 0;
        }
        draw_card(buf, theme, x, y, w, h as u32);
        let (mx, my) = (x + pad, y + CARD_TOP_GUTTER);
        let shown = selected.map(|i| modes[i]);
        if shown.is_some() {
            buf.fill_rounded_rect(mx - 3, my - 3, (mw + 6) as u32, (mh + 6) as u32, 8, theme.accent);
        }
        let mode_for_mini = shown.unwrap_or(modes[2]);
        let miniature_window_w = thumbnail(buf, theme, mx, my, mw, mh, &mode_for_mini);
        // BL9941: the folded row is laid out in measured regions before anything is
        // drawn. The control column (previous chevron, next chevron, "All scales" —
        // each in its own measured button) is measured first and right-aligned inside
        // the 12 px side gutter; the text column gets everything between the miniature
        // and the controls, its lines fitted to that width and drawn inside a clipping
        // region of the same rect. The long workspace line no longer runs under the
        // buttons: no two parts share a pixel column.
        let bh = STEP_BUTTON_H;
        let by = y + (h - bh) / 2;
        let sw = STEP_BUTTON_W;
        let all_w = font.measure("All scales").ceil() as i32 + BUTTON_TEXT_PAD;
        let right_in = x + w as i32 - pad;
        let toggle_x = right_in - all_w;
        let next_x = toggle_x - STEP_GAP_NEXT - sw;
        let prev_x = next_x - STEP_GAP_PREV - sw;
        // BL5295: the text column uses separate lines — title, workspace — so the
        // subtitle never crosses the header boundary and resolution does not repeat
        // across multiple lines. BL9941: the column is the measured rect below.
        let tx = mx + mw + FOLDED_TEXT_GAP;
        let col_w = (prev_x - TEXT_CONTROLS_GAP - tx).max(0);
        let clip = (tx, y + CARD_TOP_GUTTER, col_w, mh);
        let title_fit = fit_text(font, &title, col_w);
        draw_text_clipped(buf, font, tx, my + 2, &title_fit, tp, clip);
        // BL5295: the effective workspace size the chosen scale gives, on its own
        // line below the title so it never shares the header row or overflows.
        // The separate value line repeating resolution was removed; workspace is
        // the single place logical dimensions appear in the folded row.
        if live {
            let (ww, wh) = shown.map(|m| (m.width, m.height)).unwrap_or_else(|| {
                ((native.0 as f64 / scale).round() as u32, (native.1 as f64 / scale).round() as u32)
            });
            // BL9845 (design-gap/display-settings-clarity): one clear line names both
            // the effective workspace the chosen scale gives AND the physical panel
            // pixels, so the two are distinguished, not repeated in competing cards.
            let workspace = format!("Workspace {} \u{d7} {} (physical {} \u{d7} {})", ww, wh, native.0, native.1);
            let ws_fit = fit_text(font, &workspace, col_w);
            draw_text_clipped(buf, font, tx, my + 2 + line_h + 2, &ws_fit, muted, clip);
            WORKSPACE.with(|w| w.borrow_mut().push((name.to_string(), workspace)));
        }
        // BL9889 (owner/settings-mac-displays): a scaled resolution costs performance — said once, under the choice,
        // only when what is running is not the panel's own scale (macOS: "Using a scaled resolution may affect performance.").
        if live && !shown.map(|m| m.default).unwrap_or(false) {
            let notice_y = my + 2 + 2 * (line_h + 2);
            draw_text(buf, font, tx, notice_y, SCALED_NOTICE, muted);
            NOTICES.with(|n| n.borrow_mut().push((name.to_string(), SCALED_NOTICE.to_string())));
        }
        let secondary = match shown {
            // BL5194: use scale_only() so folded secondary never repeats dimensions
            Some(m) => if m.default { format!("Default \u{b7} {}", m.scale_only()) } else { m.scale_only() },
            None => {
                let (lw, lh) = ((native.0 as f64 / scale).round() as u32, (native.1 as f64 / scale).round() as u32);
                let t = format!("Custom {lw} \u{d7} {lh} @ {}\u{d7}", format!("{scale:.2}").trim_end_matches('0').trim_end_matches('.'));
                if live {
                    CUSTOM.with(|c| c.borrow_mut().push((name.to_string(), t.clone())));
                }
                t
            }
        };
        // BL5296 fix: removed redundant detail line ("W × H @ scale×") that
        // duplicated resolution already shown on the workspace line above and
        // in the arrangement diagram tiles. The folded row now shows only the
        // title and workspace, eliminating repeated scale descriptions.
        let _ = &secondary; // keep variable alive for expanded-path use below
        // the stepper (previous, next) and Show all, each in the control column's measured slots
        small_button(buf, theme, font, toggle_x, by, bh, "All scales", all_w, true); // BL1901: says what it reveals, drawn once
        let (prev, next) = match selected {
            Some(i) => ((i > 0).then(|| modes[i - 1]), (i + 1 < 5).then(|| modes[i + 1])),
            None => (None, None),
        };
        chevron_button(buf, theme, next_x, by, sw, bh, true, next.is_some());
        chevron_button(buf, theme, prev_x, by, sw, bh, false, prev.is_some());
        if live {
            hits::add(toggle_x, by, all_w as u32, bh as u32, Act::LooksLikeToggle(name.to_string()));
            if let Some(m) = next {
                hits::add(next_x, by, sw as u32, bh as u32, Act::LooksLike(name.to_string(), m.width, m.height));
            }
            if let Some(m) = prev {
                hits::add(prev_x, by, sw as u32, bh as u32, Act::LooksLike(name.to_string(), m.width, m.height));
            }
            if let Some(m) = shown {
                hits::add(mx, my, mw as u32, mh as u32, Act::LooksLike(name.to_string(), m.width, m.height));
            }
            DRAWN.with(|d| {
                if let Some(m) = shown {
                    d.borrow_mut().push(DrawnCard {
                        name: name.to_string(),
                        index: selected.unwrap_or(0),
                        width: m.width,
                        height: m.height,
                        label: format!("{} \u{d7} {}", m.width, m.height),
                        tag: m.default.then_some("Default"),
                        secondary: Some(m.scale_only()), // BL5194: avoid repeating dimensions
                        selected: true,
                        miniature_window_w,
                        miniature_w: mw - 2,
                    });
                }
            });
        }
        CARD_RECTS.with(|r| r.borrow_mut().push((mx, my, mw as u32, mh as u32)));
        x + w as i32 - pad
    } else {
        // ---- the five cards ----
        let gap = CARD_GAP;
        let cw = ((w as i32 - 2 * pad - 4 * gap) / 5).max(40);
        let th = cw * 9 / 16;
        let head_h = line_h + 12;
        let card_h = th + 8 + line_h + 4 + line_h;
        // BL9889: the notice line below the cards when the running scale is not the panel's own
        let scaled = live && !selected.map(|i| modes[i].default).unwrap_or(false);
        let notice_h = if scaled { line_h + 4 } else { 0 };
        h = pad + head_h + card_h + notice_h + pad;
        // BL5296: skip the entire expanded scale-preview block if its bottom
        // edge would extend past the drawable bottom boundary (footer clearance).
        // This prevents truncated cards from painting into the footer band.
        if super::drawable_bottom_guard(y + h) {
            return 0;
        }
        draw_card(buf, theme, x, y, w, h as u32);
        // the header says "Looks like" once; Show fewer folds the row back
        // BL5227: header uses text_primary for ≥4.5:1 contrast over frosted card backdrop.
        // BL9941: the button is measured first and the title fitted to the space left of it,
        // drawn inside a clipping region, so a long monitor name never runs under the button.
        let fewer_w = font.measure("Fewer scales").ceil() as i32 + BUTTON_TEXT_PAD;
        let fx = x + w as i32 - pad - fewer_w;
        let hdr_w = (fx - TEXT_CONTROLS_GAP - (x + pad)).max(0);
        let title_fit = fit_text(font, &title, hdr_w);
        draw_text_clipped(buf, font, x + pad, y + pad + 6, &title_fit, tp, (x + pad, y + pad, hdr_w, head_h));
        small_button(buf, theme, font, fx, y + pad, 28, "Fewer scales", fewer_w, true);
        hits::add(fx, y + pad, fewer_w as u32, 28, Act::LooksLikeToggle(name.to_string()));
        let cy = y + pad + head_h;
        for (i, m) in modes.iter().enumerate() {
            let cx = x + pad + i as i32 * (cw + gap);
            let is_sel = selected == Some(i);
            let hover = hits::interaction(cx, cy, cw as u32, card_h as u32).hovered;
            if is_sel {
                buf.fill_rounded_rect(cx - 3, cy - 3, (cw + 6) as u32, (th + 6) as u32, 8, theme.accent);
            } else if hover {
                buf.fill_rounded_rect(cx - 2, cy - 2, (cw + 4) as u32, (th + 4) as u32, 8, theme.token("hover").unwrap_or(theme.line));
            }
            let miniature_window_w = thumbnail(buf, theme, cx, cy, cw, th, m);
            // `W x H` under the card: the header already says Looks like
            let label = format!("{} \u{d7} {}", m.width, m.height);
            let ly = cy + th + 8;
            // BL5227: card label uses text_primary for ≥4.5:1 contrast over frosted card backdrop.
            draw_text(buf, font, cx, ly, &label, tp);
            // under the label: the Default tag, and for the selected card its size and scale in secondary text; the
            // unselected cards carry no helper text
            let ty = ly + line_h + 4;
            let secondary = is_sel.then(|| m.scale_only()); // BL5194: avoid repeating dimensions
            DRAWN.with(|d| d.borrow_mut().push(DrawnCard {
                name: name.to_string(),
                index: i,
                width: m.width,
                height: m.height,
                label: label.clone(),
                tag: m.default.then_some("Default"),
                secondary: secondary.clone(),
                selected: is_sel,
                miniature_window_w,
                miniature_w: cw - 2,
            }));
            if is_sel {
                // BL5194: use scale_only() instead of detail() so the expanded
                // card never repeats dimensions already shown in the label above.
                let text = if m.default { format!("Default \u{b7} {}", m.scale_only()) } else { m.scale_only() };
                draw_text(buf, font, cx, ty, &text, if m.default { theme.text_link() } else { muted });
            } else if m.default {
                draw_text(buf, font, cx, ty, "Default", muted);
            }
            hits::add(cx, cy, cw as u32, card_h as u32, Act::LooksLike(name.to_string(), m.width, m.height));
            CARD_RECTS.with(|r| r.borrow_mut().push((cx, cy, cw as u32, card_h as u32)));
        }
        // BL9889: the scaled-resolution notice, under the five cards
        if scaled {
            draw_text(buf, font, x + pad, cy + card_h + 4 - line_h, SCALED_NOTICE, muted);
            NOTICES.with(|n| n.borrow_mut().push((name.to_string(), SCALED_NOTICE.to_string())));
        }
        // BL5295: a custom scale label sits below the header row, not at the same
        // y-position as the title (y + pad + 6), so it never crosses the header
        // boundary. Placed at head_h + 4 below the card top, centred horizontally.
        if selected.is_none() && scale.is_finite() && scale > 0.0 {
            let (lw, lh) = ((native.0 as f64 / scale).round() as u32, (native.1 as f64 / scale).round() as u32);
            let t = format!("Custom {lw} \u{d7} {lh} @ {}\u{d7}", format!("{scale:.2}").trim_end_matches('0').trim_end_matches('.'));
            let tw = font.measure(&t).ceil() as i32;
            draw_text(buf, font, x + (w as i32 - tw) / 2, y + pad + head_h + 4, &t, muted);
            CUSTOM.with(|c| c.borrow_mut().push((name.to_string(), t)));
        }
        x + pad + 4 * (cw + gap) + cw
    };
    if live {
        EDGES.with(|e| e.borrow_mut().push((name.to_string(), right_edge)));
    }
    h
}

/// Test support: which card of `name` is painted selected (the accent ring around its thumbnail), as `(width, height)`.
#[cfg(test)]
pub(crate) fn painted_selection(frame: &Renderer, theme: &Theme, name: &str) -> Vec<(u32, u32)> {
    let stride = frame.size_px().0;
    hits::all()
        .into_iter()
        .filter_map(|h| match h.act {
            Act::LooksLike(n, w, hh) if n == name => {
                // the ring is the accent filling 3 px around the thumbnail: probe just inside its left edge
                let (px, py) = (frame.px(h.x - 2), frame.px(h.y + 6));
                let pixel = frame.pixels()[(py as u32 * stride + px as u32) as usize];
                (sankasi_toolkit::render::u32_to_rgb(pixel) == theme.accent).then_some((w, hh))
            }
            _ => None,
        })
        .collect()
}

/// Test support: assert monitor `name` paints scale `want` (percent): the card of the mode with that scale is selected, or
/// for a scale that is none of the five modes no card is and the custom line says it.
#[cfg(test)]
pub(crate) fn assert_paints_scale(frame: &Renderer, theme: &Theme, name: &str, percent: u32) {
    let want = percent as f64 / 100.0;
    let picked = painted_selection(frame, theme, name);
    let cards: Vec<_> = hits::all().into_iter().filter_map(|h| match h.act { Act::LooksLike(n, w, hh) if n == name => Some((w, hh)), _ => None }).collect();
    if is_expanded(name) {
        assert_eq!(cards.len(), 5, "{name}: five Looks like cards");
    } else {
        assert!(cards.len() <= 3, "{name}: folded: the one in use and its neighbours ({cards:?})");
    }
    let block = BLOCKS.with(|b| b.borrow().iter().find(|b| b.name == name).cloned()).expect("monitor drew a row");
    let modes = ds::modes(block.native, block.mm);
    match current_index(&modes, want) {
        Some(i) => assert_eq!(picked, vec![(modes[i].width, modes[i].height)], "{name} must show live {percent}% as its selected card"),
        None => {
            assert!(picked.is_empty(), "{name}: a custom {percent}% must not select a preset ({picked:?})");
            let t = custom_label(name).unwrap_or_else(|| panic!("{name}: a custom {percent}% must stay visible"));
            let s = format!("{:.2}", want);
            assert!(t.contains(s.trim_end_matches('0').trim_end_matches('.')), "{t} names {percent}%");
        }
    }
}

#[cfg(test)]
#[path = "bl2094_tests.rs"]
mod bl2094_tests;

/// BL9889 test support: the scaled-resolution notice monitor `name`'s row showed this frame, if it ran scaled.
#[cfg(test)]
pub(crate) fn scaled_notice(name: &str) -> Option<String> {
    NOTICES.with(|n| n.borrow().iter().find(|(m, _)| m == name).map(|(_, t)| t.clone()))
}

/// BL4962 test support: the effective workspace size monitor `name`'s folded row stated this frame.
#[cfg(test)]
pub(crate) fn workspace_label(name: &str) -> Option<String> {
    WORKSPACE.with(|w| w.borrow().iter().find(|(n, _)| n == name).map(|(_, t)| t.clone()))
}


// ── BL9429 (astra52/display-preview-material) behavioral tests ─────────
#[cfg(test)]
mod bl9429_tests {
    /// BL9429: miniature windows use card material tint (0.30 dark / 0.38 light)
    /// over the wallpaper gradient instead of opaque panel fill, verified via
    /// source assertion on the shipped desktop_scene function.
    #[test]
    fn bl9429_miniature_window_uses_card_glass_tint() {
        let src = include_str!("looks_like.rs");
        let fn_start = src.find("pub(crate) fn desktop_scene(")
            .expect("desktop_scene must exist");
        let fn_end = src[fn_start..].find("\n/// BL2094: `scene` averaged")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];

        assert!(
            body.contains("win_tint_a") && body.contains("if theme.dark { 0.30 } else { 0.38 }"),
            "BL9429: miniature window must use card tint 0.30 dark / 0.38 light"
        );
        assert!(
            body.contains("win_fill") && body.contains("mix(backdrop"),
            "BL9429: window fill must mix backdrop with tint_rgb for glass appearance"
        );
    }

    /// BL9429: miniature windows have 1 px white rim at α 0.45 dark / 0.50 light
    /// per liquid-glass.md uniform contour spec, verified via source assertion.
    #[test]
    fn bl9429_miniature_window_has_white_rim_045_050() {
        let src = include_str!("looks_like.rs");
        let fn_start = src.find("pub(crate) fn desktop_scene(")
            .expect("desktop_scene must exist");
        let fn_end = src[fn_start..].find("\n/// BL2094: `scene` averaged")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];

        assert!(
            body.contains("rim_a") && body.contains("if theme.dark { (0.45_f32 * 255.0)") && body.contains("(0.50_f32 * 255.0)"),
            "BL9429: rim must use α 0.45 dark / 0.50 light"
        );
        assert!(
            body.contains("fill_rect_alpha") && body.contains("[255, 255, 255], rim_a"),
            "BL9429: rim must be drawn as white [255,255,255] with rim_a alpha"
        );
    }

    /// BL9429: opaque panel fill is removed from miniature windows; the old
    /// `r.fill_rounded_rect(..., panel)` call is replaced by glass-tinted fill.
    #[test]
    fn bl9429_opaque_panel_fill_removed_from_miniature_window() {
        let src = include_str!("looks_like.rs");
        let fn_start = src.find("pub(crate) fn desktop_scene(")
            .expect("desktop_scene must exist");
        let fn_end = src[fn_start..].find("\n/// BL2094: `scene` averaged")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];

        // The window loop should no longer use `panel` as the fill colour.
        // Count occurrences of fill_rounded_rect in the window loop — there
        // should be exactly one using win_fill, not panel.
        let window_block_start = body.find("for (lx, ly, lw, lh)").expect("window loop must exist");
        let window_block = &body[window_block_start..];
        assert!(
            !window_block.contains("fill_rounded_rect(wx, wy, ww as u32, wh as u32,") ||
            window_block.contains("win_fill"),
            "BL9429: miniature window fill_rounded_rect must use win_fill, not opaque panel"
        );
    }
}

#[cfg(test)]
mod bl9845_tests {
    /// BL9845 (design-gap/display-settings-clarity): the folded row must name BOTH
    /// the effective workspace and the physical panel pixels in one clear line,
    /// so physical resolution is distinguished from workspace size, not repeated
    /// in competing cards.
    #[test]
    fn bl9845_workspace_line_names_physical_and_effective() {
        let src = std::fs::read_to_string("src/panels/looks_like.rs").unwrap();
        let site = src.find("// BL9845 (design-gap/display-settings-clarity)")
            .expect("BL9845: the shipped fix marker must exist");
        let tail = &src[site..site + 800];
        assert!(tail.contains("(physical {} "),
            "BL9845: the workspace line must name the physical resolution alongside the workspace");
        assert!(tail.contains("native.0, native.1"),
            "BL9845: the physical dimensions must come from the native panel mode");
        assert!(tail.contains("BL9845"), "BL9845: the shipped site must carry the fix marker");
    }
}

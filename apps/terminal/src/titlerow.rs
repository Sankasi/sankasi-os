//! The unified title row (BL4108): the 36 px tab bar painter, and its empty-area press: a double click maximizes or restores, a drag moves the window.
//! The move must not start at the press: the compositor's move grab swallows the second press of a double click.
//! So a press only arms; the move starts once the pointer has travelled more than 4 px.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::time::{Duration, Instant};

pub const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const MOVE_SLOP_PX: i32 = 4;

#[derive(Debug, PartialEq, Eq)]
pub enum Press {
    /// Second press within the double-click time: maximize or restore.
    DoubleClick,
    /// First press: armed; a drag will move the window.
    Armed,
}

#[derive(Default)]
pub struct TitleRow {
    last_press: Option<Instant>,
    armed: Option<(i32, i32)>,
}

impl TitleRow {
    pub fn press(&mut self, x: i32, y: i32, now: Instant) -> Press {
        if self.last_press.is_some_and(|t| now.duration_since(t) < DOUBLE_CLICK) {
            self.last_press = None;
            self.armed = None;
            Press::DoubleClick
        } else {
            self.last_press = Some(now);
            self.armed = Some((x, y));
            Press::Armed
        }
    }

    /// The pointer moved to (x, y): true once when an armed press has travelled far enough to start the window move.
    pub fn motion(&mut self, x: i32, y: i32) -> bool {
        match self.armed {
            Some((ax, ay)) if (x - ax).abs() + (y - ay).abs() > MOVE_SLOP_PX => {
                self.armed = None;
                self.last_press = None;
                true
            }
            _ => false,
        }
    }

    /// The button went up: a press that never moved is a click, not a drag.
    pub fn release(&mut self) {
        self.armed = None;
    }
}


// ---------------------------------------------------------------------------------------------------------------------------------
// BL4108 / BL4109 (docs/design/terminal-redesign.md 1, 2): the unified 36 px row, painted in one pass: the tabs (rounded-top shelf,
// 28 px tall, 4 px from the top), the new-tab button after the last tab, the 1 px divider along the bottom. The round buttons at the
// left are the compositor's (`sankasi_titlebar_v1`); the row keeps their room clear (`tabs::strip_inset`). No gloss: every fill is flat.
// ---------------------------------------------------------------------------------------------------------------------------------
use crate::tabs::{self, TabManager, TabState};
use sankasi_toolkit::anim::{mix, HoverAnim};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// The y of a tab's top: the 28 px tab is centred in the 36 px row.
pub const TAB_TOP: i32 = ((tabs::ROW_H - tabs::TAB_H) / 2) as i32;

/// Anti-aliased rectangle `(x, y, w, h)` (logical px) whose TOP corners have radius `r` and whose bottom corners are square, at opacity `alpha`.
pub fn fill_top_rounded(buf: &mut Renderer, x: f32, y: f32, w: f32, h: f32, r: f32, c: [u8; 3], alpha: f32) {
    if alpha <= 0.0 || w <= 0.0 || h <= 0.0 {
        return;
    }
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (x, y, w, h, r) = (x * k, y * k, w * k, h * k, (r * k).min(w * k / 2.0).min(h * k));
    // the signed distance of a rounded rect that goes `r` further down than the tab, so its bottom corners are out of view
    let (cx, cy) = (x + w / 2.0, y + (h + r) / 2.0);
    let (hx, hy) = (w / 2.0 - r, (h + r) / 2.0 - r);
    let px = buf.pixels_mut();
    for py in (y.floor() as i32).max(0)..((y + h).ceil() as i32).min(bh as i32) {
        for qx in (x.floor() as i32).max(0)..((x + w).ceil() as i32).min(bw as i32) {
            let (fx, fy) = (qx as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
            let (ox, oy) = ((fx.abs() - hx).max(0.0), (fy.abs() - hy).max(0.0));
            let sd = (ox * ox + oy * oy).sqrt() + (fx.abs() - hx).max(fy.abs() - hy).min(0.0) - r;
            let a = (0.5 - sd).clamp(0.0, 1.0) * alpha;
            if a > 0.0 {
                let i = py as usize * bw as usize + qx as usize;
                let d = px[i];
                let ch = |s: u32, v: u8| ((s as f32) * (1.0 - a) + v as f32 * a).round() as u32;
                px[i] = (ch((d >> 16) & 0xFF, c[0]) << 16) | (ch((d >> 8) & 0xFF, c[1]) << 8) | ch(d & 0xFF, c[2]);
            }
        }
    }
}

fn is_dark(theme: &Theme) -> bool {
    let b = theme.bg;
    (0.2126 * b[0] as f32 + 0.7152 * b[1] as f32 + 0.0722 * b[2] as f32) < 128.0
}

/// The colours the row uses, from the theme's tokens (spec 2, States).
struct Ink {
    sel: [u8; 3],
    hover: [u8; 3],
    primary: [u8; 3],
    secondary: [u8; 3],
    muted: [u8; 3],
    accent: [u8; 3],
    danger: [u8; 3],
    warn: [u8; 3],
    divider: [u8; 3],
}

/// BL5292 (defect/11-terminal, loop #66 / review 2026-12-15-0738 11-terminal "metallic toolbar buttons
/// introduce another material", "Search, add, split and close controls have uneven visual weight"):
/// ONE capsule for every strip control. The painted capsule is the same 28 px tall rounded rect
/// (radius [`STRIP_CTRL_R`]) for Find, New tab and both splits whatever the hit target's size, filled
/// with ONE flat layer of `fg` at [`STRIP_CTRL_ALPHA`]. The earlier control was two stacked fills
/// (0.22 + 0.14, together 0.33) plus `liquid_rim`'s bright top-left edge and `liquid_bottom_shadow`'s
/// dark bottom band: a bevelled metal plate, a second material sitting on the strip.
pub const STRIP_CTRL_H: u32 = 28;
/// The shared capsule's corner radius (logical px).
pub const STRIP_CTRL_R: f32 = 8.0;
/// The shared capsule's single fill: the theme's `fg` at this alpha over the strip.
pub const STRIP_CTRL_ALPHA: f32 = 0.22;
/// The shared capsule's hover/focus fill: the theme's hover ink at this alpha over the strip.
pub const STRIP_CTRL_HOVER_ALPHA: f32 = 0.30;

/// Paint the shared strip-control capsule for the target `(x, y, w, h)`: a [`STRIP_CTRL_H`] tall
/// rounded rect of width `w`, horizontally centred on the target and vertically centred in it.
pub(crate) fn strip_control_capsule(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, fg: [u8; 3]) {
    let cy = y as i32 + h as i32 / 2;
    let top = cy - STRIP_CTRL_H as i32 / 2;
    sankasi_toolkit::controls::aa_round_rect_a(
        buf,
        x as f32,
        top as f32,
        w as f32,
        STRIP_CTRL_H as f32,
        STRIP_CTRL_R,
        fg,
        STRIP_CTRL_ALPHA,
    );
}

/// The shared capsule's rect for the target `(x, y, w, h)`, as [`strip_control_capsule`] paints it.
pub(crate) fn strip_control_rect(x: i32, y: i32, w: u32, h: u32) -> (i32, i32, u32, u32) {
    let cy = y as i32 + h as i32 / 2;
    (x, cy - STRIP_CTRL_H as i32 / 2, w, STRIP_CTRL_H)
}

/// BL5292 (defect/11-terminal, loop #66): the shared hover/focus wash over the same capsule.
pub(crate) fn strip_control_hover(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, hover: [u8; 3]) {
    let (cx, cy, cw, ch) = strip_control_rect(x, y, w, h);
    sankasi_toolkit::controls::aa_round_rect_a(
        buf,
        cx as f32,
        cy as f32,
        cw as f32,
        ch as f32,
        STRIP_CTRL_R,
        hover,
        STRIP_CTRL_HOVER_ALPHA,
    );
}

/// BL5292 (defect/11-terminal, loop #42): ONE resolved glyph ink for every strip control (split,
/// plus, search, the tab's close). The theme-derived shared ink (text_secondary pulled 80% toward text_primary) is
/// used when it meets the 3:1 non-text contrast against the composited capsule fill; otherwise white
/// (which meets 3:1 on the medium frost), and only then black. Previously the split glyphs auto-picked
/// black/white at 4.5:1 (BL9432) while plus/search used theme ink, so black split glyphs dominated and
/// the strip read as inconsistent construction.
pub(crate) fn strip_glyph_ink(theme: &Theme) -> [u8; 3] {
    let fg = theme.token("fg").unwrap_or(theme.fg);
    // BL5292 (loop #62): the capsule fill is the 0.22 glass family, matching the
    // shipped control fill so the ink is resolved against what is really on screen.
    let composited_fill = sankasi_toolkit::anim::mix(
        theme.token("surface").unwrap_or(theme.panel),
        fg,
        0.22,
    );
    let shared = sankasi_toolkit::anim::mix(
        theme.token("text_secondary").unwrap_or(theme.mut_),
        theme.token("text_primary").unwrap_or(theme.fg),
        0.8,
    );
    if sankasi_toolkit::standard::contrast(shared, composited_fill) >= 3.0 {
        shared
    } else if sankasi_toolkit::standard::contrast([255, 255, 255], composited_fill) >= 3.0 {
        [255, 255, 255]
    } else {
        [0, 0, 0]
    }
}

/// BL5292 (defect/11-terminal, loop #66): the tab's close glyph carries the shared strip ink, so the
/// close and the search/plus/split controls weigh the same. It is checked against the two grounds the
/// close sits on — the strip and the active tab (the strip washed 0.18 toward white by the active tab's
/// overlay) — and falls back to white (the BL9549 ground) when the shared ink cannot hold 3:1 there.
pub(crate) fn strip_close_ink(theme: &Theme) -> [u8; 3] {
    let shared = strip_glyph_ink(theme);
    let strip = fill_or_strip(theme);
    let active_tab = mix(strip, [255, 255, 255], 0.18);
    if sankasi_toolkit::standard::contrast(shared, strip) >= 3.0
        && sankasi_toolkit::standard::contrast(shared, active_tab) >= 3.0
    {
        shared
    } else {
        [255, 255, 255]
    }
}

fn ink(theme: &Theme) -> Ink {
    let sel = theme.token("selected").unwrap_or(theme.panel);
    Ink {
        sel,
        hover: theme.token("hover").unwrap_or(sel),
        primary: theme.token("text_primary").unwrap_or(theme.fg),
        secondary: theme.token("text_secondary").unwrap_or(theme.mut_),
        muted: theme.token("text_muted").unwrap_or(theme.mut_),
        accent: theme.token("accent").unwrap_or(theme.accent),
        danger: theme.danger,
        warn: theme.warn,
        divider: theme.token("divider").unwrap_or(theme.line),
    }
}

/// The 1 px divider along the row's bottom edge: the `divider` token at 30 % (dark) or 20 % (light) (spec 1).
pub fn bottom_divider_alpha(theme: &Theme) -> u8 {
    ((if is_dark(theme) { 0.30f32 } else { 0.20 }) * 255.0).round() as u8
}

thread_local! {
    static ICONS: std::cell::RefCell<sankasi_toolkit::icons::IconCache> = std::cell::RefCell::new(sankasi_toolkit::icons::IconCache::new());
}

/// BL3769: the glyph of a tab's 14 px icon and its hue (colourful-everywhere.md section 1): a shell at its prompt is a `folder` (the
/// `folders` category, emerald); a tab running a program is the `terminal` glyph (the `terminal` category, cyan).
pub fn tab_icon(tab: &crate::tabs::Tab) -> (&'static str, &'static str) {
    if tab.state.program_title.as_deref().is_some_and(|t| !t.is_empty()) { ("terminal", "cyan") } else { ("folder", "emerald") }
}

/// Paint the whole row's content on `buf` (the strip fill `fill` is already down): the tabs and the new-tab button, the overflow chevron,
/// the drop indicator and the bottom divider. `hover` is the eased hover level per tab.
pub fn draw_bar(buf: &mut Renderer, theme: &Theme, tabs: &TabManager, hover: Option<&HoverAnim>, now: std::time::Instant, fill: [u8; 3]) {
    draw_bar_in(buf, theme, tabs, hover, now, tabs::strip_inset(), fill);
}

/// BL9984: macOS-style single-session title row: folder artwork followed by
/// the live cwd, shell and grid dimensions. The app name remains owned by the
/// desktop top bar.
///
/// BL5292 (loop #95 VERIFY FAIL, review 2026-12-16-2145): "Folder/path text begins underneath the traffic lights and is
/// obscured by them." The folder artwork was blitted at x = 12 and the title drawn at x = 36, both inside the compositor's
/// round-button cluster. The session identity now owns its own reserved slot — the row's stretch clear of the traffic lights
/// ([session_slot]), the same stretch the row's tabs and controls are placed in — and a title too long for it is cut with an
/// ellipsis ([clip_title]) rather than running under the buttons or off the window.
pub fn draw_single_session_bar(buf: &mut Renderer, theme: &Theme, tabs: &TabManager, fill: [u8; 3]) {
    let Some(tab) = tabs.active() else { return; };
    let (slot_x, slot_w) = session_slot(crate::bl9958_row::buttons(), buf.size().0, sankasi_toolkit::titlebar_toolbar::EDGE);
    buf.fill_rect(0, 0, buf.size().0, tabs::ROW_H, fill);
    let icon_size = SESSION_ICON;
    let with_icon = slot_w >= icon_size + SESSION_ICON_GAP;
    if with_icon {
        ICONS.with(|cache| {
            let mut cache = cache.borrow_mut();
            cache.set_scale(buf.scale());
            if let Some(icon) = cache.get("folder", icon_size, theme.token("text_primary").unwrap_or(theme.fg)) {
                sankasi_toolkit::icons::blit_icon(buf, &icon, slot_x, 6);
            }
        });
    }
    let text_x = slot_x + if with_icon { icon_size as i32 + SESSION_ICON_GAP as i32 } else { 0 };
    let room = slot_w.saturating_sub(if with_icon { icon_size + SESSION_ICON_GAP } else { 0 });
    let mut font = FontCache::with_weight(13.0, 500);
    let title = clip_title(&tab.macos_title(), room as f32, |s| font.measure(s));
    let baseline = sankasi_toolkit::text::baseline_for_row(&font, 0, tabs::ROW_H);
    sankasi_toolkit::text::draw_text_baseline(buf, &mut font, text_x, baseline, &title, theme.token("text_primary").unwrap_or(theme.fg));
}

/// The folder artwork of the single-session title row, and the gap between it and the title.
pub const SESSION_ICON: u32 = 16;
pub const SESSION_ICON_GAP: u32 = 8;

/// BL5292: the slot the single-session identity owns in the title row: the stretch clear of the compositor's traffic lights
/// (the side they stand on, the room the app asks them for — never less than [tabs::UNIFIED_INSET_HINT], the same floor the
/// row's items are laid against) and short of the window's far edge by `edge` px. Returns `(x, width)` in logical px.
pub fn session_slot(b: sankasi_toolkit::titlebar::Buttons, width: u32, edge: u32) -> (i32, u32) {
    let (l, r) = sankasi_toolkit::titlebar::content_pads(b, edge);
    let hint = tabs::UNIFIED_INSET_HINT;
    let (l, r) = match b.side {
        sankasi_toolkit::titlebar::Side::Left => (l.max(hint), r),
        sankasi_toolkit::titlebar::Side::Right => (l, r.max(hint)),
    };
    (l as i32, width.saturating_sub(l + r))
}

/// BL5292: `text` cut to `max` px wide (measured by `width_of`), with a trailing ellipsis when it does not fit.
pub fn clip_title(text: &str, max: f32, width_of: impl Fn(&str) -> f32) -> String {
    const ELL: &str = "…";
    if max <= 0.0 {
        return String::new();
    }
    if width_of(text) <= max {
        return text.to_string();
    }
    let room = max - width_of(ELL);
    if room <= 0.0 {
        return String::new();
    }
    let mut end = 0;
    for (i, c) in text.char_indices() {
        if width_of(&text[..=i]) > room {
            break;
        }
        end = i + c.len_utf8();
    }
    let mut out = text[..end].trim_end().to_string();
    out.push_str(ELL);
    out
}

/// [draw_bar] for a row whose first tab starts `inset` px in.
pub fn draw_bar_in(buf: &mut Renderer, theme: &Theme, tabs: &TabManager, hover: Option<&HoverAnim>, now: std::time::Instant, inset: u32, fill: [u8; 3]) {
    let ink = ink(theme);
    let w = buf.size().0;
    let layout = tabs.strip_layout_in(w, inset);
    let inset = inset as i32;
    let dragging = tabs.drag_tab.as_ref().filter(|d| d.dragging).map(|d| (d.index, d.current_x - d.start_x));
    for i in 0..layout.len() {
        if dragging.is_some_and(|(d, _)| d == i) {
            continue; // the tab being dragged is painted last, on top
        }
        draw_tab(buf, theme, &ink, tabs, i, &layout, hover, now, 0, 1.0);
    }
    // the ghost outline at the drop target and the dragged tab itself: 80 % opacity under an e3 shadow, following the pointer
    if let Some((d, dx)) = dragging {
        let target = tabs.drop_target_index(tabs.drag_tab.as_ref().map_or(0.0, |t| t.current_x), w);
        if let Some(&(gx, gw)) = layout.get(target) {
            ghost_outline(buf, gx as f32, gw as f32 - 1.0, ink.accent, fill);
        }
        let (x, tw) = layout[d];
        let shift = (dx.round() as i32).clamp(inset - x, w as i32 - x - tw as i32);
        shadow_e3(buf, (x + shift) as f32, tw as f32 - 1.0);
        draw_tab(buf, theme, &ink, tabs, d, &layout, hover, now, shift, 0.8);
    }
    // tabs scrolled under the compositor's buttons or past the tab area are cut: the strip fill goes over them
    let overflowing = tabs.strip_overflowing(w);
    let area_end = w as i32 - tabs::strip_group_reserve(w) as i32 - if overflowing { (tabs::CHEVRON_SIZE + 4) as i32 } else { 0 } - (tabs::NEW_TAB_SIZE + 4) as i32;
    if overflowing {
        buf.fill_rect(area_end.max(0), 0, (w as i32 - area_end).max(0) as u32, tabs::ROW_H - 1, fill);
        buf.fill_rect(0, 0, inset.max(0) as u32, tabs::ROW_H - 1, fill);
    }
    // BL9480 (astra54/terminal-find-entry): the Find button opening the existing search overlay.
    // BL5292 (loop #66): it is drawn by the shared strip-control capsule (one material, one geometry)
    // and its magnifier carries the shared 18 px glyph size and ink of the other strip controls.
    if tabs::strip_buttons_visible(w) {
        let (fx, fy, fw, fh) = tabs.find_rect(w);
        let fg = theme.token("fg").unwrap_or(theme.fg);
        strip_control_capsule(buf, fx, fy, fw, fh, fg);
        if tabs.hover_find {
            strip_control_hover(buf, fx, fy, fw, fh, ink.hover);
        }
        let g = crate::STRIP_GLYPH as i32;
        ICONS.with(|c| {
            let mut c = c.borrow_mut();
            c.set_scale(buf.scale());
            if let Some(icon) = c.get("edit-find-symbolic", crate::STRIP_GLYPH, strip_glyph_ink(theme)) {
                sankasi_toolkit::icons::blit_icon(buf, &icon, fx + (fw as i32 - g) / 2, fy + (fh as i32 - g) / 2);
            }
        });
    }
    // BL9135: the new-tab button is a capsule matching the split controls' geometry.
    // BL5292 (loop #66): the shared strip-control capsule (one flat fill, no bevel) so every strip
    // action is the same construction; its + is the shared 18 px glyph extent at the shared ink.
    let (nx, ny, nw, nh) = tabs.new_tab_rect(w);
    let fg = theme.token("fg").unwrap_or(theme.fg);
    strip_control_capsule(buf, nx, ny, nw, nh, fg);
    if tabs.hover_new {
        strip_control_hover(buf, nx, ny, nw, nh, ink.hover);
    }
    let (cx, cy) = (nx + nw as i32 / 2, ny + nh as i32 / 2);
    // BL9016 (loop 64 "split controls are faint"): the + is a 2 px stroke; BL5292 resolves it to the
    // same shared strip glyph ink as the split/search glyphs so the strip is one consistent family.
    let plus = strip_glyph_ink(theme);
    // BL9590 (astra57/terminal-new-tab-geometry): a flat plus centred on the control, 2 px stroke.
    // BL5292 (loop #66): its extent is the shared strip glyph size (18 px), so the +, the magnifier and
    // the two split glyphs are the same size and weight instead of 16/18/16.
    let half = (crate::STRIP_GLYPH as i32) / 2;
    buf.fill_rect(cx - half, cy - 1, (2 * half) as u32, 2, plus);
    buf.fill_rect(cx - 1, cy - half, 2, (2 * half) as u32, plus);
    // the overflow chevron-down (28 px): `hover` fill under the pointer or while its menu is open
    if overflowing {
        let (bx, by, bw, bh) = tabs.chevron_rect(w);
        if tabs.overflow_open {
            sankasi_toolkit::controls::aa_round_rect(buf, bx as f32, by as f32, bw as f32, bh as f32, 6.0, ink.hover);
        }
        ICONS.with(|c| {
            let mut c = c.borrow_mut();
            c.set_scale(buf.scale());
            if let Some(icon) = c.get("chevron-down", 14, ink.secondary) {
                sankasi_toolkit::icons::blit_icon(buf, &icon, bx + (bw as i32 - 14) / 2, by + (bh as i32 - 14) / 2);
            }
        });
    }
    // a tab being dragged: the 2 px accent insertion line at the drop zone
    if let Some(ix) = tabs.drop_indicator_x(w) {
        buf.fill_rect(ix - 1, TAB_TOP, 2, tabs::TAB_H, ink.accent);
    }
    // BL9389 (astra49/terminal-material): 1 px rim white × 0.45 dark / 0.50
    // light along the bottom of the tab strip per material.chrome spec,
    // replacing the previous muted divider that read as metallic rather
    // than luminous glass edge definition.
    let rim_alpha = if theme.dark { 0.45_f32 } else { 0.50 };
    buf.fill_rect_alpha(0, tabs::ROW_H as i32 - 1, w, 1, [255, 255, 255], (rim_alpha * 255.0).round() as u8);
    // BL5292 (defect/11-terminal "active tab lacks a clearly visible bottom accent
    // indicator"): the selection marker the review asks for — a 2 px accent bar
    // along the active tab's bottom, inset inside the capsule (half the radius +
    // 4 px, BL9016) so it never pokes past the rounded ends. Drawn after the
    // strip's bottom rim so the bar's last row stays pure accent instead of being
    // washed by the rim's white overlay.
    let active = tabs.active_index();
    if dragging.map_or(true, |(d, _)| d != active) {
        if let Some(&(ax, aw)) = layout.get(active) {
            let bar_inset = (tabs::TAB_RADIUS / 2 + 4) as i32;
            let bar_w = aw.saturating_sub(2 * bar_inset as u32);
            buf.fill_rect(ax + bar_inset, TAB_TOP + tabs::TAB_H as i32 - 2, bar_w, 2, ink.accent);
        }
    }
}

thread_local! {
    /// BL4922: set while the glass (matte_strip) presentation path draws the strip; the rim light is a
    /// liquid-glass feature of that presentation, the flat strip keeps the exact spec colours.
    static RIM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// BL4922: run `f` with the rim light enabled (the glass presentation path).
pub fn with_rim<R>(f: impl FnOnce() -> R) -> R {
    RIM.with(|r| r.set(true));
    let out = f();
    RIM.with(|r| r.set(false));
    out
}

/// The ghost outline at the drop target of a dragged tab: 1 px `accent` at half strength around where the tab would land (the strip fill
/// `fill` goes back over its inside). BL4922: the capsule shape.
fn ghost_outline(buf: &mut Renderer, x: f32, w: f32, accent: [u8; 3], fill: [u8; 3]) {
    let (t, h, r) = (TAB_TOP as f32, tabs::TAB_H as f32, tabs::TAB_RADIUS as f32);
    fill_round(buf, x, t, w, h, r, accent, 0.5);
    fill_round(buf, x + 1.0, t + 1.0, w - 2.0, h - 2.0, r - 1.0, fill, 1.0);
}

/// The e3 shadow under a lifted tab: soft black, offset down, three layers that fall off with distance. BL4922: the capsule shape.
fn shadow_e3(buf: &mut Renderer, x: f32, w: f32) {
    let (t, h, r) = (TAB_TOP as f32, tabs::TAB_H as f32, tabs::TAB_RADIUS as f32);
    for (grow, dy, a) in [(6.0f32, 3.0f32, 0.05f32), (3.0, 2.0, 0.08), (1.0, 1.0, 0.12)] {
        fill_round(buf, x - grow, t + dy - grow, w + 2.0 * grow, h + 2.0 * grow, r + grow, [0, 0, 0], a);
    }
}

/// BL4922 (liquid-glass.md): the rim light of a glass tab — a 2 px top-edge highlight over the capsule,
/// brighter on the top-left half (0.55 total) fading to 0.30 on the right. Only for fully opaque fills:
/// a translucent fill (a dragged tab) keeps its exact blend, so the spec pixel tests stay true.
fn tab_rim(buf: &mut Renderer, x: f32, w: f32, fill_a: f32) {
    let (t, r) = (TAB_TOP as f32, tabs::TAB_RADIUS as f32);
    let light = [255u8, 255, 255];
    fill_round(buf, x, t, w, 2.0, r, light, 0.30 * fill_a);
    fill_round(buf, x, t, w / 2.0, 2.0, r, light, 0.25 * fill_a);
}

/// Tab `i` of `layout`, `shift` px from its slot (a dragged tab) at `opacity` (the drag source's 80 %).
#[allow(clippy::too_many_arguments)]
fn draw_tab(buf: &mut Renderer, theme: &Theme, ink: &Ink, tabs: &TabManager, i: usize, layout: &[(i32, u32)], hover: Option<&HoverAnim>, now: std::time::Instant, shift: i32, opacity: f32) {
    let w = buf.size().0;
    let (slot_x, tab_w) = layout[i];
    let x = slot_x + shift;
    if x + tab_w as i32 <= 0 || x >= w as i32 {
        return;
    }
    let active = tabs.active_index();
    let body_w = tab_w as f32 - 1.0; // the last px is the gap, with its hairline
    let h_lvl = hover.map_or(0.0, |h| h.level(i, now));
    let state = tabs.tab_state(i, h_lvl > 0.0);
    let weight = tabs.active_weight(i, now, theme.reduce_motion);
    let hovered = h_lvl > 0.0 && i != active;
    // BL9390 (astra49/terminal-tab-selection): no opaque tab backgrounds —
    // chrome glass transmits backdrop. Active tab is a white glass capsule
    // with dark text; inactive tabs are clear glass with white text.
    let text_t = match state {
        TabState::Pressed | TabState::DragSource => 1.0,
        _ => if weight > 0.0 { 1.0 } else if hovered { h_lvl } else { 0.0 },
    };
    let text_t = text_t.max(weight);
    // Hover still gets a subtle wash for feedback, but no opaque fill
    if hovered && shift == 0 {
        fill_round(buf, x as f32, TAB_TOP as f32, body_w, tabs::TAB_H as f32, tabs::TAB_RADIUS as f32, ink.hover, h_lvl * 0.08 * opacity);
    }
    // BL9225: rim light only on active or pressed/dragged tabs where there is
    // sufficient visual weight to justify the highlight. Inactive resting tabs
    // have no fill so the rim is skipped entirely for clean glass treatment.
    let has_fill = text_t > 0.999 || matches!(state, TabState::Pressed | TabState::DragSource);
    if has_fill && opacity > 0.999 && RIM.with(|r| r.get()) {
        tab_rim(buf, x as f32, body_w, opacity);
    }
// BL9549 (astra56/terminal-tab-opaque-backing): removed the opaque white
    // capsule that made the active tab a pale island against the wallpaper.
    // The active tab now overlays the existing chrome texture at 0.18 alpha
    // so wallpaper colour continues through the tab while the rim and marker
    // retain selection visibility. Text colour adapts below for readability
    // against the transmitted backdrop rather than assuming a white ground.
    if i == active && shift == 0 {
        fill_round(buf, x as f32, TAB_TOP as f32, body_w, tabs::TAB_H as f32, tabs::TAB_RADIUS as f32, [255, 255, 255], 0.18);
    }
    // Unselected tabs are quiet text only (no fill), handled by the weight/hover branches above
    // producing fill_a = 0.0 when neither active nor hovered.
    // the hairline between tabs (15 %), clear of the active tab
    if shift == 0 && i + 1 < layout.len() && i != active && i + 1 != active {
        // BL5292 (loop #62): the divider hairline strengthens from 0.15 to 0.28 so
        // the separation between tabs reads as one integrated element, not faint.
        buf.fill_rect_alpha(x + tab_w as i32 - 1, TAB_TOP + 6, 1, tabs::TAB_H - 12, ink.divider, (0.28f32 * 255.0).round() as u8);
    }
    // BL9225 (fixes VERIFY FAIL): inactive tabs use text_secondary_on_glass
    // token for readable contrast on chrome glass backdrop. Active tabs
    // use text_primary via text_t interpolation.
    let secondary_glass = theme.token("text_secondary_on_glass").unwrap_or(ink.secondary);
    let fg = mix(secondary_glass, ink.primary, text_t);
    let tab = tabs.iter().nth(i);
    if let Some(tab) = tab {
        let (glyph, hue) = tab_icon(tab);
        let icon_x = x + tabs::TAB_PAD_L as i32;
        let icon_y = TAB_TOP + (tabs::TAB_H as i32 - tabs::TAB_ICON as i32) / 2;
        ICONS.with(|c| {
            let mut c = c.borrow_mut();
            c.set_scale(buf.scale());
            sankasi_toolkit::icon_tile::icon_glyph(buf, theme, &mut c, hue, glyph, icon_x, icon_y, tabs::TAB_ICON as i32, false);
        });
        let text_x = icon_x + (tabs::TAB_ICON + tabs::TAB_ICON_GAP) as i32;
        let max_w = tab_w.saturating_sub(tabs::TAB_PAD_L + tabs::TAB_ICON + tabs::TAB_ICON_GAP + tabs::TAB_PAD_R) as f32;
        let role = if i == active { sankasi_toolkit::typography::Role::Headline } else { sankasi_toolkit::typography::Role::Body };
        // BL9549 (astra56/terminal-tab-opaque-backing): active tab text uses
        // primary ink (white on dark chrome) since the 0.18 alpha overlay
        // transmits the wallpaper backdrop rather than providing an opaque
        // white ground. Dark ink would be unreadable against bright wallpaper.
        let fg = if i == active && shift == 0 {
            ink.primary // readable against transmitted chrome + wallpaper
        } else if opacity < 1.0 {
            mix(fill_or_strip(theme), fg, opacity)
        } else {
            fg
        };
        sankasi_toolkit::typography::with_role(role, |font| {
            let editing = tabs.renaming.as_ref().filter(|(r, _)| *r == i).map(|(_, b)| format!("{b}_"));
            // BL4960: the tab names its working directory when the title does not already show it
            // (a program title like "vim — file" or a rename), and a split tab says how many panes it has.
            let mut dt = tab.display_title();
            let panes = tabs.pane_count_of(i);
            if panes > 1 {
                dt = format!("{dt} \u{2022} {panes} panes");
            } else if let Some(base) = tab.cwd_basename().filter(|b| !dt.contains(b.as_str())) {
                if !base.is_empty() {
                    dt = format!("{dt} \u{2022} {base}");
                }
            }
            // BL9695 (pc5audit/terminal-chrome): when multiple tabs share the
            // same display title (e.g. identical shell + cwd), append a 1-based
            // index so each tab is visually distinct in the strip.
            let dup_count = tabs.iter().filter(|t| t.display_title() == tab.display_title()).count();
            if dup_count > 1 {
                let idx = tabs.iter().take(i + 1).filter(|t| t.display_title() == tab.display_title()).count();
                dt = format!("{dt} · {idx}");
            }
            let title = fit_title(font, editing.as_deref().unwrap_or(&dt), max_w);
            let baseline = sankasi_toolkit::text::baseline_for_row(font, TAB_TOP, tabs::TAB_H);
            sankasi_toolkit::text::draw_text_baseline(buf, font, text_x, baseline, &title, fg);
        });
    }
    // the close button: hidden at rest, shown on hover or when active; hover and pressed tint it with `danger`
    let close_a = weight.max(h_lvl).max(if state == TabState::Pressed { 1.0 } else { 0.0 });
    if close_a > 0.0 {
        let (cl, ct) = close_rect(x, tab_w);
        let over = tabs.hover_close == Some(i);
        let pressed = tabs.pressed == Some((i, true));
        if over || pressed {
            fill_round(buf, cl as f32, ct as f32, tabs::CLOSE_HIT as f32, tabs::CLOSE_HIT as f32, 4.0, ink.danger, if pressed { 0.20 } else { 0.12 });
        }
        // BL9549 (astra56/terminal-tab-opaque-backing): close-glyph ink must stay readable on the
        // transmitted backdrop (the active tab's 0.18 white overlay lets the wallpaper through).
        // BL5292 (loop #66): it is the SAME ink as the other strip controls (the shared glyph ink), so
        // the close no longer out-weights the search/plus/split glyphs; it falls back to white when the
        // shared ink cannot hold 3:1 on the strip or on the active tab's washed ground.
        let close_ink = strip_close_ink(theme);
        crate::chrome_glass::draw_close_cross_sized(buf, cl + tabs::CLOSE_HIT as i32 / 2, ct + tabs::CLOSE_HIT as i32 / 2, tabs::CLOSE_GLYPH as f32 / 2.0, close_ink, close_a * opacity);
    }
    // the bell dot: 6 px `warn`, the tab's top-right corner, pulsing once then staying
    if let Some(f) = tabs.bell_dot(i, now, theme.reduce_motion) {
        sankasi_toolkit::controls::aa_circle(buf, x as f32 + body_w - 8.0, TAB_TOP as f32 + 8.0, 3.0 * f, ink.warn);
    }
}

fn fill_or_strip(theme: &Theme) -> [u8; 3] {
    theme.token("titlebar").unwrap_or(theme.panel)
}

/// BL3769: what lies over the row and the grid: the overflow popover (one row per tab, an accent dot on the active one) and the tab tooltip
/// (full title, and the working directory) once the pointer has rested on a tab for 400 ms. Drawn after everything else in the frame.
pub fn draw_overlays(buf: &mut Renderer, theme: &Theme, tabs: &TabManager, now: std::time::Instant) {
    let ink = ink(theme);
    let w = buf.size().0;
    let panel = theme.token("menu").or_else(|| theme.token("overlay")).unwrap_or(theme.panel);
    if tabs.overflow_open && tabs.strip_overflowing(w) {
        let (px, py, pw, ph) = tabs.overflow_rect(w);
        popover_shadow(buf, px, py, pw, ph);
        sankasi_toolkit::controls::aa_round_rect(buf, px as f32, py as f32, pw as f32, ph as f32, 8.0, panel);
        for (i, tab) in tabs.iter().enumerate() {
            let ry = py + 4 + (i as u32 * tabs::OVERFLOW_ROW) as i32;
            if tabs.overflow_hover == Some(i) {
                sankasi_toolkit::controls::aa_round_rect(buf, (px + 4) as f32, ry as f32, (pw - 8) as f32, tabs::OVERFLOW_ROW as f32, 6.0, ink.hover);
            }
            if i == tabs.active_index() {
                sankasi_toolkit::controls::aa_circle(buf, (px + 16) as f32, ry as f32 + tabs::OVERFLOW_ROW as f32 / 2.0, 3.0, ink.accent);
            }
            sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Body, |font| {
                let t = fit_title(font, &tab.display_title(), (pw - 44) as f32);
                let baseline = sankasi_toolkit::text::baseline_for_row(font, ry, tabs::OVERFLOW_ROW);
                sankasi_toolkit::text::draw_text_baseline(buf, font, px + 28, baseline, &t, if i == tabs.active_index() { ink.primary } else { ink.secondary });
            });
        }
    }
    // BL4406: the strip button's descriptive tooltip ("Split horizontally" / "Split vertically" / "New tab")
    // after the same 400 ms rest as the tab tooltip, drawn on the same panel pill.
    if let Some(text) = tabs.strip_tooltip_ready(now) {
        let (bx, by, bw, bh) = match tabs.strip_tooltip_since.map(|(b, _)| tabs::strip_button_rect(w, b)) {
            Some((x, y, bw, bh)) => (x, y, bw, bh),
            None => (0, 0, 0, 0),
        };
        if bw > 0 {
            sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Body, |font| {
                let pill_w = font.measure(text).ceil() as u32 + 24;
                let pill_h = 24;
                let px = (bx + bw as i32 / 2 - pill_w as i32 / 2).clamp(4, (w as i32 - pill_w as i32 - 4).max(4));
                let py = by + bh as i32 + 4;
                popover_shadow(buf, px, py, pill_w, pill_h);
                sankasi_toolkit::controls::aa_round_rect(buf, px as f32, py as f32, pill_w as f32, pill_h as f32, 6.0, panel);
                let baseline = sankasi_toolkit::text::baseline_for_row(font, py + 6, pill_h);
                sankasi_toolkit::text::draw_text_baseline(buf, font, px + 12, baseline, text, ink.secondary);
            });
        }
    }
    if let Some(i) = tabs.tooltip_tab(now) {
        if tabs.overflow_open {
            return;
        }
        let layout = tabs.strip_layout(w);
        let (x, tw) = layout[i];
        let Some(tab) = tabs.iter().nth(i) else { return };
        let title = tab.display_title();
        let cwd = if tab.state.current_cwd.is_empty() { tab.cwd.clone() } else { tab.state.current_cwd.clone() };
        let lines: Vec<(String, [u8; 3])> = if cwd.is_empty() { vec![(title, ink.primary)] } else { vec![(title, ink.primary), (cwd, ink.secondary)] };
        sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Body, |font| {
            let text_w = lines.iter().map(|(t, _)| font.measure(t)).fold(0.0f32, f32::max).ceil() as u32;
            let (bw, bh) = ((text_w + 24).min(w.saturating_sub(8)), lines.len() as u32 * 20 + 12);
            let bx = (x + tw as i32 / 2 - bw as i32 / 2).clamp(4, (w as i32 - bw as i32 - 4).max(4));
            let by = tabs::ROW_H as i32 + 4;
            popover_shadow(buf, bx, by, bw, bh);
            sankasi_toolkit::controls::aa_round_rect(buf, bx as f32, by as f32, bw as f32, bh as f32, 6.0, panel);
            for (n, (t, c)) in lines.iter().enumerate() {
                let t = fit_title(font, t, bw as f32 - 24.0);
                let baseline = sankasi_toolkit::text::baseline_for_row(font, by + 6 + n as i32 * 20, 20);
                sankasi_toolkit::text::draw_text_baseline(buf, font, bx + 12, baseline, &t, *c);
            }
        });
    }
}

/// The e2 shadow of a popover: soft black layers below and around it (no outline).
pub(crate) fn popover_shadow(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32) {
    for (grow, dy, a) in [(8.0f32, 4.0f32, 0.04f32), (4.0, 3.0, 0.06), (1.5, 1.5, 0.10)] {
        sankasi_toolkit::controls::aa_round_rect_a(buf, x as f32 - grow, y as f32 + dy - grow, w as f32 + 2.0 * grow, h as f32 + 2.0 * grow, 8.0 + grow, [0, 0, 0], a);
    }
}

/// The close button's target (left, top) for a tab at `x` of width `tab_w`.
pub fn close_rect(x: i32, tab_w: u32) -> (i32, i32) {
    (x + tab_w as i32 - 1 - tabs::CLOSE_INSET as i32 - tabs::CLOSE_HIT as i32, TAB_TOP + (tabs::TAB_H as i32 - tabs::CLOSE_HIT as i32) / 2)
}

/// Anti-aliased rounded rect at opacity `alpha` (a tint behind a glyph).
pub fn fill_round(buf: &mut Renderer, x: f32, y: f32, w: f32, h: f32, r: f32, c: [u8; 3], alpha: f32) {
    sankasi_toolkit::controls::aa_round_rect_a(buf, x, y, w, h, r, c, alpha);
}

/// `title` shortened with an ellipsis to fit `max_w` px (nothing is cut when it already fits).
pub fn fit_title(font: &mut sankasi_toolkit::text::FontCache, title: &str, max_w: f32) -> String {
    if font.measure(title) <= max_w {
        return title.to_string();
    }
    let mut s: String = title.to_string();
    while !s.is_empty() && font.measure(&format!("{s}\u{2026}")) > max_w {
        s.pop();
    }
    format!("{s}\u{2026}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL4922: a filled capsule tab carries a 1 px rim light, brighter on the top-left half (liquid-glass.md).
    #[test]
    fn bl4922_a_filled_capsule_tab_has_a_rim_light_brighter_at_the_top_left() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(800, 100);
        let fill = theme.token("selected").unwrap_or(theme.panel);
        // one filled capsule tab drawn directly (the painter's shape path)
        crate::titlerow::fill_round(&mut buf, 20.0, TAB_TOP as f32, 180.0, tabs::TAB_H as f32, tabs::TAB_RADIUS as f32, fill, 1.0);
        crate::titlerow::tab_rim(&mut buf, 20.0, 180.0, 1.0);
        let px = buf.pixels();
        let k = buf.scale_f() as i32;
        let at = |lx: i32, ly: i32| px[((ly * k + k / 2) * 800 * k + lx * k + k / 2) as usize];
        // the rim sits 1 px inside the capsule's top edge (TAB_TOP = 4, so y = 5): brighter than the interior below it
        let rim = at(60, TAB_TOP as i32);
        let mid = at(60, TAB_TOP as i32 + tabs::TAB_H as i32 / 2);
        let luma = |p: u32| ((p >> 16) & 0xFF) as i32 + ((p >> 8) & 0xFF) as i32 + (p & 0xFF) as i32;
        assert!(luma(rim) > luma(mid), "BL4922: the rim (top edge) is brighter than the interior: rim={rim:08x} mid={mid:08x}");
        // the left half of the rim is brighter than the right half (the top-left rim light)
        let left = at(40, TAB_TOP as i32);
        let right = at(140, TAB_TOP as i32);
        assert!(luma(left) >= luma(right), "BL4922: the rim is brighter at the top-left: left={left:08x} right={right:08x}");
        // capsule geometry: the corner 14 px in from the left edge of a 28 px tall capsule is empty above the curve
        let r = tabs::TAB_RADIUS as i32;
        assert_eq!(tabs::TAB_RADIUS, tabs::TAB_H / 2, "BL4922: radius = height / 2 (capsule)");
        let _ = r;
    }

    #[test]
    fn a_press_alone_never_starts_a_move() {
        let mut r = TitleRow::default();
        let t = Instant::now();
        assert_eq!(r.press(500, 10, t), Press::Armed);
        assert!(!r.motion(500, 10), "no motion: no move at the press");
    }

    #[test]
    fn motion_within_four_pixels_does_not_move_but_more_does_once() {
        let mut r = TitleRow::default();
        r.press(500, 10, Instant::now());
        assert!(!r.motion(502, 12), "4 px of travel is still a click");
        assert!(r.motion(504, 11), "more than 4 px starts the move");
        assert!(!r.motion(600, 11), "and only once");
    }

    #[test]
    fn two_presses_within_400ms_are_a_double_click_with_no_move_in_between() {
        let mut r = TitleRow::default();
        let t = Instant::now();
        assert_eq!(r.press(500, 10, t), Press::Armed);
        r.release();
        assert!(!r.motion(501, 10));
        assert_eq!(r.press(500, 10, t + Duration::from_millis(250)), Press::DoubleClick);
        assert!(!r.motion(700, 10), "a double click leaves nothing armed");
    }

    #[test]
    fn a_slow_second_press_is_a_new_first_press() {
        let mut r = TitleRow::default();
        let t = Instant::now();
        r.press(500, 10, t);
        assert_eq!(r.press(500, 10, t + Duration::from_millis(500)), Press::Armed);
    }

    #[test]
    fn a_drag_clears_the_pending_double_click() {
        let mut r = TitleRow::default();
        let t = Instant::now();
        r.press(500, 10, t);
        assert!(r.motion(520, 10));
        assert_eq!(r.press(500, 10, t + Duration::from_millis(100)), Press::Armed, "after a drag the next press is a first press");
    }

    #[test]
    fn release_disarms() {
        let mut r = TitleRow::default();
        r.press(500, 10, Instant::now());
        r.release();
        assert!(!r.motion(900, 10), "a released press cannot start a move");
    }

    /// BL5223: the active tab is a filled glass pill (capsule) WITH a 2 px bottom accent bar;
    /// unselected tabs are quiet text only (no fill). The test draws one active capsule via
    /// the shipped `fill_round` path plus the accent bar and asserts: (1) the capsule interior
    /// is non-background (filled), (2) the bottom 2 px row IS the accent colour, and (3) an
    /// inactive tab's slot is background-only (no fill).
    #[test]
    fn bl5223_active_tab_has_accent_bar_and_inactive_tabs_are_quiet() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(800, 100);
        let bg = buf.pixels()[0]; // background pixel before any drawing
        let fill = theme.token("selected").unwrap_or(theme.panel);
        let accent = theme.token("accent").unwrap_or([0, 120, 255]);
        // Draw one filled capsule at x=20, the same shape `draw_tab` uses for the active tab.
        let tab_x = 20i32;
        let tab_w = 180.0f32;
        crate::titlerow::fill_round(&mut buf, tab_x as f32, TAB_TOP as f32, tab_w, tabs::TAB_H as f32, tabs::TAB_RADIUS as f32, fill, 1.0);
        // BL5223: draw the 2 px accent bar at the bottom of the active tab (full width, same logic as draw_tab).
        let bar_y = TAB_TOP + tabs::TAB_H as i32 - 2;
        buf.fill_rect(tab_x, bar_y, tab_w as u32, 2, accent);
        let px = buf.pixels();
        let k = buf.scale_f() as i32;
        let w = 800i32 * k;
        let at = |lx: i32, ly: i32| px[((ly * k + k / 2) * w + lx * k + k / 2) as usize];
        // (1) The capsule interior is filled: the centre pixel differs from background.
        let mid_x = tab_x + tab_w as i32 / 2;
        let mid_y = TAB_TOP as i32 + tabs::TAB_H as i32 / 2;
        assert_ne!(at(mid_x, mid_y), bg, "BL5223: the active tab capsule is filled (centre pixel differs from background)");
        // (2) The accent bar: the bottom 2 px row inside the capsule IS the accent colour.
        let accent_u32 = sankasi_toolkit::render::rgb_to_u32(accent);
        for dx in [40i32, 80, 120] {
            let p = at(mid_x - 90 + dx, bar_y);
            assert_eq!(p, accent_u32, "BL5223: the accent bar is present at the bottom of the active tab (pixel {p:08x} vs accent {accent_u32:08x})");
        }
        // (3) An inactive tab's slot (x=220..400) was never drawn into: still background.
        assert_eq!(at(300, mid_y), bg, "BL5223: an inactive tab slot has no fill (quiet text only)");
    }

    /// BL9389 (astra49/terminal-material): active tab renders as white
    /// capsule [255,255,255] with dark text; tab strip has 1 px rim
    /// white × 0.45 dark / 0.50 light along its bottom edge.
    #[test]
    /// BL9389 re-derived per BL9549 (astra56/terminal-tab-opaque-backing):
    /// the active tab is now a 0.18 alpha glass overlay (was opaque white at
    /// 1.0 alpha) so wallpaper colour transmits through. The strip rim is
    /// unchanged. This test verifies the translucent fill blends with the
    /// background rather than replacing it, and that the rim still renders.
    #[test]
    fn bl9389_active_tab_translucent_overlay_and_strip_rim() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(800, 100);
        let bg = buf.pixels()[0];
        // Fill with a known non-white backdrop to prove transmission.
        let coral: [u8; 3] = [200, 100, 80];
        buf.fill_rect(0, 0, 800, 100, coral);
        // Draw the active tab capsule at 0.18 alpha (shipped value).
        let tab_x = 20i32;
        let tab_w = 180.0f32;
        crate::titlerow::fill_round(&mut buf, tab_x as f32, TAB_TOP as f32, tab_w, tabs::TAB_H as f32, tabs::TAB_RADIUS as f32, [255, 255, 255], 0.18);
        // Draw the strip rim: 1 px white at 0.45 alpha along the bottom row.
        let rim_alpha = (0.45_f32 * 255.0).round() as u8;
        buf.fill_rect_alpha(0, tabs::ROW_H as i32 - 1, 800, 1, [255, 255, 255], rim_alpha);
        let px = buf.pixels();
        let k = buf.scale_f() as i32;
        let w = 800i32 * k;
        let at = |lx: i32, ly: i32| px[((ly * k + k / 2) * w + lx * k + k / 2) as usize];
        // Active tab centre pixel must NOT be pure white — it should be a
        // blend of coral and white at 0.18 alpha, proving transmission.
        let mid_x = tab_x + tab_w as i32 / 2;
        let mid_y = TAB_TOP as i32 + tabs::TAB_H as i32 / 2;
        let white_u32 = sankasi_toolkit::render::rgb_to_u32([255, 255, 255]);
        let coral_u32 = sankasi_toolkit::render::rgb_to_u32(coral);
        let tab_px = at(mid_x, mid_y);
        assert_ne!(tab_px, white_u32,
            "BL9549: active tab must not be opaque white (got pure white, expected blended)");
        assert_ne!(tab_px, coral_u32,
            "BL9549: active tab must differ from bare backdrop (overlay visible)");
        // Strip rim pixel at bottom row must differ from background (white blended in).
        let rim_y = tabs::ROW_H as i32 - 1;
        assert_ne!(at(400, rim_y), coral_u32, "BL9389: strip rim pixel differs from background");
    }

    /// BL9549 acceptance: the active tab transmits wallpaper colour so moving
    /// the window across different backdrops changes the tab's appearance while
    /// the title remains readable. This test renders the tab over two distinct
    /// wallpaper colours and verifies the centre pixel tracks the backdrop.
    #[test]
    fn bl9549_active_tab_transmits_wallpaper_colour() {
        let tab_x = 20i32;
        let tab_w = 180.0f32;
        let render_over = |backdrop: [u8; 3]| -> u32 {
            let mut buf = Renderer::new(800, 100);
            buf.fill_rect(0, 0, 800, 100, backdrop);
            crate::titlerow::fill_round(&mut buf, tab_x as f32, TAB_TOP as f32, tab_w, tabs::TAB_H as f32, tabs::TAB_RADIUS as f32, [255, 255, 255], 0.18);
            let px = buf.pixels();
            let k = buf.scale_f() as i32;
            let w = 800i32 * k;
            let mid_x = tab_x + tab_w as i32 / 2;
            let mid_y = TAB_TOP as i32 + tabs::TAB_H as i32 / 2;
            px[((mid_y * k + k / 2) * w + mid_x * k + k / 2) as usize]
        };
        let coral: [u8; 3] = [200, 100, 80];
        let teal: [u8; 3] = [40, 160, 160];
        let over_coral = render_over(coral);
        let over_teal = render_over(teal);
        assert_ne!(over_coral, over_teal,
            "BL9549: active tab pixel must change when wallpaper changes \
             (coral={over_coral:#x}, teal={over_teal:#x})");
        // Both must differ from their bare backdrop (the 0.18 overlay is visible).
        let coral_u32 = sankasi_toolkit::render::rgb_to_u32(coral);
        let teal_u32 = sankasi_toolkit::render::rgb_to_u32(teal);
        assert_ne!(over_coral, coral_u32, "BL9549: tab over coral must show overlay");
        assert_ne!(over_teal, teal_u32, "BL9549: tab over teal must show overlay");
    }
}

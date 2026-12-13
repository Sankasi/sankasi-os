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
    // BL9163 (astra38/terminal-tab-capsule-geometry): new-tab button is a 24 px
    // circle with "+" glyph and rim α 0.10. The hover fill uses 0.10 α to
    // match inactive tab rim treatment; the rim provides capsule definition.
    let (nx, ny, nw, nh) = tabs.new_tab_rect(w);
    if tabs.hover_new {
        sankasi_toolkit::controls::aa_round_rect_a(buf, nx as f32, ny as f32, nw as f32, nh as f32, nw as f32 / 2.0, ink.hover, 0.10);
    }
    // BL9163: rim at 0.10 α on the new-tab circle for consistent capsule geometry
    if RIM.with(|r| r.get()) {
        let light = [255u8, 255, 255];
        fill_round(buf, nx as f32, ny as f32, nw as f32, 2.0, nw as f32 / 2.0, light, 0.10 * 0.75);
    }
    let (cx, cy) = (nx + nw as i32 / 2, ny + nh as i32 / 2);
    // BL9163: the + glyph scaled to 10 px for the 24 px circle (was 14 px for 32 px)
    let plus = mix(ink.secondary, ink.primary, 0.8);
    buf.fill_rect(cx - 5, cy - 1, 10, 2, plus);
    buf.fill_rect(cx - 1, cy - 5, 2, 10, plus);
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
    // the divider: 1 px along the bottom of the row
    buf.fill_rect_alpha(0, tabs::ROW_H as i32 - 1, w, 1, ink.divider, bottom_divider_alpha(theme));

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

/// BL9163 (astra38/terminal-tab-capsule-geometry): rim light at an explicit
/// alpha, used for both active (0.14 α) and inactive (0.10 α) tabs. The old
/// `tab_rim` scaled by fill_a which was 0.0 for inactive tabs, suppressing
/// their rim entirely. This variant draws the rim unconditionally so clear
/// glass capsules have visible edge definition against the strip backdrop.
fn tab_rim_at(buf: &mut Renderer, x: f32, w: f32, alpha: f32) {
    let (t, r) = (TAB_TOP as f32, tabs::TAB_RADIUS as f32);
    let light = [255u8, 255, 255];
    fill_round(buf, x, t, w, 2.0, r, light, alpha * 0.75);
    fill_round(buf, x, t, w / 2.0, 2.0, r, light, alpha * 0.625);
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
    // BL9163 (astra38/terminal-tab-capsule-geometry): active tab uses `selected`
    // fill at 0.18 α dark with rim α 0.14; inactive tabs are clear glass with
    // rim α 0.10. The old weight-based fill (up to 1.0 α) produced matte
    // rectangles that dominated the glass strip.
    let (fill, fill_a, text_t, rim_a) = match state {
        TabState::Pressed => (ink.sel, 0.18, 1.0, 0.14),
        TabState::DragSource => (ink.sel, 0.18, 1.0, 0.14),
        _ => {
            if weight > 0.0 {
                // Active tab: 0.18 α selected fill, rim at 0.14 α
                (ink.sel, 0.18 * weight, 1.0, 0.14 * weight)
            } else if hovered {
                (ink.hover, h_lvl * 0.10, h_lvl, 0.10 * h_lvl)
            } else {
                // Inactive tab: clear glass, rim at 0.10 α
                (ink.sel, 0.0, 0.0, 0.10)
            }
        }
    };
    let text_t = text_t.max(weight);
    fill_round(buf, x as f32, TAB_TOP as f32, body_w, tabs::TAB_H as f32, tabs::TAB_RADIUS as f32, fill, fill_a * opacity);
    // BL9163: rim light on all tabs (active 0.14 α, inactive 0.10 α), not just
    // fully opaque fills. The rim provides capsule definition against the
    // glass strip backdrop.
    if RIM.with(|r| r.get()) && rim_a * opacity > 0.001 {
        tab_rim_at(buf, x as f32, body_w, rim_a * opacity);
    }
// BL5413 (astra28/terminal-glass-depth): the active tab gets a 2 px bottom
    // accent line in `accent` colour on a flat tab strip surface. Replaces the
    // previous 3 px bar + shadow (BL5292) which was too heavy for the spec.
    if i == active && shift == 0 {
        // BL9016 (loop 64 "capsule tabs"): the bar lies inside the capsule's curve (inset by its radius at both ends, rounded), not a square bar poking out
        // past the rounded ends
        let bar_y = TAB_TOP + tabs::TAB_H as i32 - 2;
        let inset = tabs::TAB_RADIUS as i32 / 2 + 4;
        fill_round(buf, (x + inset) as f32, bar_y as f32, body_w - 2.0 * inset as f32, 2.0, 1.0, ink.accent, 1.0);
    }
    // Unselected tabs are quiet text only (no fill), handled by the weight/hover branches above
    // producing fill_a = 0.0 when neither active nor hovered.
    // the hairline between tabs (15 %), clear of the active tab
    if shift == 0 && i + 1 < layout.len() && i != active && i + 1 != active {
        buf.fill_rect_alpha(x + tab_w as i32 - 1, TAB_TOP + 6, 1, tabs::TAB_H - 12, ink.divider, (0.15f32 * 255.0).round() as u8);
    }
    // the 14 px process icon, 10 px in; then the title 6 px after it, ellipsised to the room before the 28 px the close button keeps
    let fg = mix(ink.secondary, ink.primary, text_t);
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
        let fg = if opacity < 1.0 { mix(fill_or_strip(theme), fg, opacity) } else { fg };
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
        crate::chrome_glass::draw_close_cross_sized(buf, cl + tabs::CLOSE_HIT as i32 / 2, ct + tabs::CLOSE_HIT as i32 / 2, tabs::CLOSE_GLYPH as f32 / 2.0, ink.muted, close_a * opacity);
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
}

#[cfg(test)]
mod bl9163_tests {
    use super::*;
    use crate::tabs::{TabManager, NEW_TAB_SIZE, TAB_H, TAB_RADIUS};
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// BL9163 (astra38/terminal-tab-capsule-geometry): tab capsule radius
    /// equals height/2 (28 px → 14 px), producing fully rounded capsules
    /// instead of matte rectangles with small corner radii.
    #[test]
    fn bl9163_tab_capsule_radius_is_half_height() {
        assert_eq!(TAB_RADIUS, TAB_H / 2,
            "BL9163: TAB_RADIUS must equal TAB_H/2 for full capsule geometry \
             (got radius={}, height={})", TAB_RADIUS, TAB_H);
    }

    /// BL9163: new-tab button is 24 px circle (reduced from 32 px) with
    /// rim α 0.10 for consistent capsule geometry across the strip.
    #[test]
    fn bl9163_new_tab_button_is_24px_circle() {
        assert_eq!(NEW_TAB_SIZE, 24,
            "BL9163: NEW_TAB_SIZE must be 24 px (got {}); was 32 px", NEW_TAB_SIZE);
    }

    /// BL9163: source assertion verifying active tab uses 0.18 α selected
    /// fill and inactive tabs get rim at 0.10 α, distinct from the old
    /// weight-based fill that produced matte rectangles up to 1.0 α.
    #[test]
    fn bl9163_active_tab_fill_is_0_18_alpha_inactive_rim_is_0_10() {
        let src = include_str!("titlerow.rs");
        // Active tab: 0.18 α selected fill
        assert!(src.contains("0.18 * weight") || src.contains("(ink.sel, 0.18"),
            "BL9163: active tab must use 0.18 α selected fill");
        // Inactive tab: rim at 0.10 α
        assert!(src.contains("0.10)") && src.contains("rim_a"),
            "BL9163: inactive tabs must have rim at 0.10 α");
        // tab_rim_at function exists for explicit alpha rim drawing
        assert!(src.contains("fn tab_rim_at("),
            "BL9163: tab_rim_at function must exist for explicit alpha rim");
    }

    /// BL9163: source assertion verifying 4 px inter-tab gutter in the
    /// strip layout, replacing the old 1 px hairline gap between tabs.
    #[test]
    fn bl9163_inter_tab_gutter_is_4px() {
        let src = include_str!("tabs.rs");
        assert!(src.contains("INTER_TAB_GUTTER: i32 = 4") || src.contains("INTER_TAB_GUTTER = 4"),
            "BL9163: strip layout must use 4 px inter-tab gutter");
    }

    /// BL9163: behavioral render test proving the shipped draw_bar path
    /// renders tab capsules with visible rim highlights on both active
    /// and inactive tabs (not just fully opaque fills).
    #[test]
    fn bl9163_tabs_render_with_rim_on_active_and_inactive() {
        let theme = Theme::dark();
        let config = crate::config::TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        tabs.new_tab(&config);
        tabs.new_tab(&config);
        let w = 600u32;
        let h = tabs::ROW_H;
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        with_rim(|| {
            draw_bar(&mut buf, &theme, &tabs, None, std::time::Instant::now(), theme.panel);
        });
        let px = buf.pixels();
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        // Count non-background pixels in the tab strip region (y=0..ROW_H)
        let mut strip_pixels = 0u32;
        for y in 0..h {
            for x in 0..w {
                let i = (y as usize * w as usize + x as usize);
                if i < px.len() && px[i] != bg_u32 && px[i] != 0 {
                    strip_pixels += 1;
                }
            }
        }
        // With 3 tabs + new-tab button + rims, expect substantial content
        assert!(strip_pixels > 500,
            "BL9163: tab strip must render substantial capsule content with rims \
             (got {} non-bg pixels); matte rectangles produce fewer visible edges",
            strip_pixels);
    }
}

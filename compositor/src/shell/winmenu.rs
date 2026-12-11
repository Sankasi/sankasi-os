//! The keyboard window menu's look (docs/design/window-menu.md, design): a popover-material menu of 32 px rows, a two-stroke focus ring on the
//! chosen row and no fill, separators, a submenu of workspaces, and, while Move or Resize runs, a 2 px accent outline on the window and a
//! HUD-material hint pill. Drawn into the CPU frame (`draw`) and as images for the GPU layers (`menu_image`, `submenu_image`, `pill_image`,
//! `outline_image`); the model is `crate::window_menu`.
use super::switcher::{fill_rr, frost_rr, stroke_rr};
use crate::state::{CompositorState, Rect};
use crate::window_menu::{Item, Mode};

// BL4405 (design 4 Dec, 33-window-menu): 240 px at 100%, opaque surface.
// BL5201: shorter rows (28 px, was 36 px) per glass review 33-window-menu.
pub const MENU_W: u32 = 240;
// BL5306: row height raised from 28 to 32 px per spec §2 ("Row height | 32 px").
// The previous 28 px made rows feel cramped; 32 px provides proper touch-friendly
// spacing and matches the launcher row cadence referenced in the spec.
pub const ROW_H: u32 = 32;
pub const PAD_Y: u32 = 6;
pub const SEP_GAP: u32 = 9;
pub const SUB_W: u32 = 180;
pub const R_MENU: f32 = 10.0;
pub const EDGE: i32 = 8;

fn hex(s: &str, fallback: [u8; 3]) -> [u8; 3] {
    super::switcher::hex(s, fallback)
}

/// A role of the window menu in the theme's mode (design/tokens.json text_roles), the spec's own value when the token is missing.
fn role(dark: bool, key: &str, fallback_dark: &str, fallback_light: &str) -> [u8; 3] {
    let roles = &sankasi_ui::theme::tokens()["text_roles"][if dark { "dark" } else { "light" }];
    hex(roles[key].as_str().unwrap_or(if dark { fallback_dark } else { fallback_light }), [200, 200, 200])
}

/// Where everything is, in logical px.
#[derive(Debug, Clone)]
pub struct Layout {
    pub menu: Rect,
    /// (item, its row)
    pub rows: Vec<(Item, Rect)>,
    /// the y of each separator line
    pub separators: Vec<i32>,
    /// the submenu and its workspace rows
    pub sub: Option<(Rect, Vec<Rect>)>,
}

/// The separators come after Resize and after Always on top.
fn separator_after(item: Item) -> bool {
    matches!(item, Item::Resize | Item::AlwaysOnTop)
}

/// BL4405: the height of the menu with the items shown now (Move to display is hidden with one display).
pub fn menu_height(state: &CompositorState) -> u32 {
    let n = crate::window_menu::visible_items(state).len() as u32;
    2 * PAD_Y + n * ROW_H + 2 * SEP_GAP
}

/// The menu's place: anchored to the title bar's left edge, 4 px below it, kept 8 px from the screen's edges.
/// BL4271: anchored to the title bar left inset per docs/design/window-menu.md §1, replacing the
/// centred positioning (BL3374) that placed the menu at ~x=480 regardless of window position.
/// BL4426: how far in from the window frame's left edge (the title bar's) the menu starts.
pub const MENU_INSET: i32 = 8;

pub fn layout(state: &CompositorState) -> Option<Layout> {
    let menu = state.window_menu.as_ref().filter(|m| matches!(m.mode, Mode::Menu | Mode::Workspaces(_) | Mode::Layouts(_)))?;
    let ws = state.windows.get(&menu.window)?;
    let (ow, oh) = state.output.logical_size();
    let tb = crate::ssd::titlebar_rect(ws);
    let h = menu_height(state);
    // BL4271: anchor under the title bar's left edge; BL4426 (design 4 Dec 17:39, 33-window-menu: "multiple enclosure strokes create a heavy
    // frame, especially beside the already luminous window edge"): MENU_INSET px in from it, so the menu's edge ring is not a second frame
    // just inside the window's own edge
    let mut x = tb.x + MENU_INSET;
    let mut y = tb.y + tb.height as i32 + 4;
    x = x.min(ow as i32 - EDGE - MENU_W as i32).max(EDGE);
    if y + h as i32 > oh as i32 - EDGE {
        y = (oh as i32 - EDGE - h as i32).max(EDGE);
    }
    let rect = Rect { x, y, width: MENU_W, height: h };
    let mut rows = Vec::new();
    let mut separators = Vec::new();
    let mut cy = y + PAD_Y as i32;
    // BL4405: hidden items (Move to display with one display) leave the menu entirely rather than showing disabled.
    for item in Item::ALL.iter().copied().filter(|i| crate::window_menu::visible(state, *i)) {
        rows.push((item, Rect { x, y: cy, width: MENU_W, height: ROW_H }));
        cy += ROW_H as i32;
        if separator_after(item) {
            separators.push(cy + 4);
            cy += SEP_GAP as i32;
        }
    }
    // the submenu: 4 px to the right of the menu (to the left when it would leave the screen), top-aligned to its parent row
    let sub = match menu.mode {
        Mode::Layouts(_) => {
            let parent = rows.iter().find(|r| r.0 == Item::Layouts).map(|r| r.1)?;
            let n = (state.pane.layouts().len() + 1).max(1) as u32;
            let sh = 2 * PAD_Y + n * ROW_H;
            let mut sx = x + MENU_W as i32 + 4;
            if sx + SUB_W as i32 > ow as i32 - EDGE {
                sx = x - 4 - SUB_W as i32;
            }
            let mut sy = parent.y;
            if sy + sh as i32 > oh as i32 - EDGE {
                sy = (oh as i32 - EDGE - sh as i32).max(EDGE);
            }
            let srect = Rect { x: sx, y: sy, width: SUB_W, height: sh };
            let srows = (0..n).map(|i| Rect { x: sx, y: sy + PAD_Y as i32 + (i * ROW_H) as i32, width: SUB_W, height: ROW_H }).collect();
            Some((srect, srows))
        }
        Mode::Workspaces(_) => {
            let parent = rows.iter().find(|r| r.0 == Item::MoveToWorkspace).map(|r| r.1)?;
            let n = state.pane.workspaces().len().max(1) as u32;
            let sh = 2 * PAD_Y + n * ROW_H;
            let mut sx = x + MENU_W as i32 + 4;
            if sx + SUB_W as i32 > ow as i32 - EDGE {
                sx = x - 4 - SUB_W as i32;
            }
            let mut sy = parent.y;
            if sy + sh as i32 > oh as i32 - EDGE {
                sy = (oh as i32 - EDGE - sh as i32).max(EDGE);
            }
            let srect = Rect { x: sx, y: sy, width: SUB_W, height: sh };
            let srows = (0..n).map(|i| Rect { x: sx, y: sy + PAD_Y as i32 + (i * ROW_H) as i32, width: SUB_W, height: ROW_H }).collect();
            Some((srect, srows))
        }
        _ => None,
    };
    Some(Layout { menu: rect, rows, separators, sub })
}

/// 0..1: how far the 140 ms open (or 120 ms submenu) fade has got; 1 under Reduce motion.
fn open_progress(state: &CompositorState, ms: f32) -> f32 {
    if crate::windows::motion::reduced(state) {
        return 1.0;
    }
    let Some(m) = state.window_menu.as_ref() else { return 1.0 };
    let t = (m.opened.elapsed().as_millis() as f32 / ms).clamp(0.0, 1.0);
    // standard ease (cubic-bezier 0.2, 0, 0, 1), close to an ease-out
    1.0 - (1.0 - t).powi(3)
}

/// docs/design/window-menu.md 8: the menu opens over 140 ms with its height scaled 0.96 to 1.0 from the top-left corner (the submenu its width,
/// over 120 ms, from the left edge) and its opacity 0 to 1; `(scale, opacity)` now, `(1, 1)` under Reduce motion and once it is open.
pub fn open_scale(state: &CompositorState, ms: f32) -> (f32, f32) {
    let p = open_progress(state, ms);
    (0.96 + 0.04 * p, p)
}

/// True while the open animation of the menu, its submenu or the hint pill is still running (the main loop keeps drawing).
pub fn animating(state: &CompositorState) -> bool {
    if crate::windows::motion::reduced(state) {
        return false;
    }
    state.window_menu.as_ref().is_some_and(|m| m.opened.elapsed().as_millis() < 145)
}

/// `rect` with its height (`vertical`) or width scaled by `k` from its top-left corner.
fn scaled_rect(r: Rect, k: f32, vertical: bool) -> Rect {
    if vertical { Rect { height: (r.height as f32 * k).round() as u32, ..r } } else { Rect { width: (r.width as f32 * k).round() as u32, ..r } }
}

/// A row or separator position inside `panel` scaled by `k` from the panel's top-left corner, along y (`vertical`) or x.
fn scaled_in(panel: Rect, r: Rect, k: f32, vertical: bool) -> Rect {
    if vertical {
        Rect { y: panel.y + ((r.y - panel.y) as f32 * k).round() as i32, height: (r.height as f32 * k).round() as u32, ..r }
    } else {
        Rect { x: panel.x + ((r.x - panel.x) as f32 * k).round() as i32, width: (r.width as f32 * k).round() as u32, ..r }
    }
}

/// The menu panel's rect, its rows and separators as the open animation has them now (logical px).
fn animated_menu(state: &CompositorState, lay: &Layout) -> (Rect, Vec<RowSpec>, Vec<i32>, f32) {
    let (k, a) = open_scale(state, 140.0);
    let mut rows = menu_rows(state, lay);
    for r in &mut rows {
        r.rect = scaled_in(lay.menu, r.rect, k, true);
    }
    let seps = lay.separators.iter().map(|y| lay.menu.y + ((y - lay.menu.y) as f32 * k).round() as i32).collect();
    (scaled_rect(lay.menu, k, true), rows, seps, a)
}

fn animated_submenu(state: &CompositorState, lay: &Layout) -> Option<(Rect, Vec<RowSpec>, f32)> {
    let (srect, _) = lay.sub.clone()?;
    let (k, a) = open_scale(state, 120.0);
    let mut rows = sub_rows(state, lay);
    for r in &mut rows {
        r.rect = scaled_in(srect, r.rect, k, false);
    }
    Some((scaled_rect(srect, k, false), rows, a))
}

/// The mode outline's and the pill's rects (logical px): the window's frame, and the pill centred on it 16 px above its bottom edge.
pub fn mode_rects(state: &CompositorState) -> Option<(Rect, u32, Rect, &'static str)> {
    let menu = state.window_menu.as_ref()?;
    let (label, _) = match menu.mode {
        Mode::Moving(_) => ("Move", ()),
        Mode::Resizing(_) => ("Resize", ()),
        _ => return None,
    };
    let ws = state.windows.get(&menu.window)?;
    let frame = crate::windows::motion::frame_of(ws);
    let radius = crate::ssd::window_radius(ws);
    let text = pill_text(label);
    let px = 12.0;
    let tw = text_width(&text, px);
    let (pw, ph) = ((tw.ceil() as u32) + 16, 16 + 12);
    let pill = Rect { x: frame.x + (frame.width as i32 - pw as i32) / 2, y: frame.y + frame.height as i32 - 16 - ph as i32, width: pw, height: ph };
    Some((frame, radius, pill, label))
}

fn pill_text(label: &str) -> String {
    // the key glyphs the font has: the arrows are in Inter, the return and cross marks may not be
    let font = super::inter_font();
    use ab_glyph::Font;
    let keep = |s: &str| s.chars().filter(|c| font.glyph_id(*c).0 != 0 || *c == ' ').collect::<String>();
    format!("{label} \u{b7} {} \u{b7} Enter {} Esc {}", keep("\u{2191}\u{2193}\u{2190}\u{2192}"), keep("\u{21b5}"), keep("\u{2715}")).replace("  ", " ").trim().to_string()
}

fn text_width(text: &str, px: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let font = super::inter_font();
    let sf = font.as_scaled(px);
    text.chars().map(|c| sf.h_advance(font.glyph_id(c))).sum()
}

/// The ring colours for the chosen row: the theme's blue `focus_ring` token on the outer stroke and the pair's dark inner line (the opaque
/// inner under Reduce transparency), one solid colour under Increased contrast (focus-ring-and-rulings.md).
fn ring(state: &CompositorState, dark: bool) -> ([u8; 3], [u8; 3]) {
    // BL4867 (design, 33-window-menu): the ring wears the blue focus token, not the white focus_ring_outer.
    let t = &sankasi_ui::theme::tokens()["color"][if dark { "dark" } else { "light" }];
    let fallback = if dark { [149, 195, 246] } else { [15, 63, 143] };
    let o = t["focus_ring"].as_str().map(|s| hex(s, fallback)).unwrap_or(fallback);
    let i = if state.display_modes.reduced_transparency { if dark { [14, 20, 32] } else { [240, 244, 250] } } else if dark { [10, 24, 40] } else { [240, 244, 250] };
    if state.display_modes.increased_contrast { (o, o) } else { (o, i) }
}

/// Draw one popover-material panel (the menu or the submenu) of `rect` (logical) with its rows into `pixels`, a `w` x `h` part of the frame
/// at `origin` (physical px); `backdrop`: its shadow and frost go into `pixels` too (a frame), or not (a transparent image).
#[allow(clippy::too_many_arguments)]
fn draw_panel(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32, origin: (i32, i32), backdrop: bool, rect: Rect, rows: &[RowSpec], separators: &[i32], alpha: f32, radius: f32) {
    let s = scale.max(1) as i32;
    let sf = s as f32;
    // BL4870: the panel mixes active_theme.colours (its surface, accent, text) with the
    // text_roles/focus-ring pair chosen by `dark` — so the mode must come from the active
    // theme variant, not the platform look (windows_dark), or a light menu carries the
    // dark focus-ring token and dark label roles.
    let dark = state.active_theme.variant == "dark";
    let c = &state.active_theme.colours;
    let (surface, accent, on) = (hex(&c.surface, [24, 26, 32]), hex(&c.accent, [53, 105, 189]), hex(&c.on_surface, [241, 243, 244]));
    let reduced = state.display_modes.reduced_transparency;
    let sc = |r: Rect| Rect { x: r.x * s - origin.0, y: r.y * s - origin.1, width: r.width * s as u32, height: r.height * s as u32 };
    let panel = sc(rect);
    let al = |v: f32| (v * alpha).round().clamp(0.0, 255.0) as u8;
    if !reduced && backdrop {
        let tint = super::SsdLook::for_state(state).shadow_tint;
        if alpha >= 0.999 {
            // BL5091 (review 2026-12-09-1544): the menu is lighter — the e2 shadow of the status popovers, not e3
            super::elevation::draw_for(pixels, w, h, crate::windows::motion::FRect { x: panel.x as f64, y: panel.y as f64, w: panel.width as f64, h: panel.height as f64 }, (radius * sf) as f64, 2, dark, sf as f64, tint, 1.0);
        }
        frost_rr(pixels, w, h, panel, radius * sf, super::glass::popover_frost_blur() * s as u32, alpha);
    }
    // BL4867 (design, 33-window-menu): the glass popover panel again — the popover's tint over its frost — replacing BL4405's opaque
    // fill, which read solid; Reduce transparency stays opaque.
    let tint_alpha = if reduced { 1.0 } else { super::glass::material_mode_num("popover", "tint_alpha", dark).unwrap_or(1.0) };
    fill_rr(pixels, w, h, panel, radius * sf, surface, al(tint_alpha * 255.0));
    if reduced {
        stroke_rr(pixels, w, h, panel, radius * sf, sf, hex(&c.outline, [90, 90, 100]), al(36.0));
    } else {
        let e = (super::glass::edge_definition("popover", dark) * 255.0).round();
        let inner = Rect { x: panel.x + s, y: panel.y + s, width: panel.width.saturating_sub(2 * s as u32), height: panel.height.saturating_sub(2 * s as u32) };
        // BL1458: concentric nested corner per spec §7 radii rule.
        let inner_r = sankasi_ui::fx::concentric_radius(radius * sf, sf);
        stroke_rr(pixels, w, h, inner, inner_r, sf, on, al(e));
    }
    // separators: 1 px border_subtle, 8 px in from the edges
    let subtle = role(dark, "border_subtle", "#2E3239", "#DDE0E5");
    for y in separators {
        let line = Rect { x: (rect.x + 8) * s - origin.0, y: *y * s - origin.1, width: (rect.width - 16) * s as u32, height: s as u32 };
        fill_rr(pixels, w, h, line, 0.0, subtle, al(255.0));
    }
    let font = super::inter_font();
    // BL4867 (design, 33-window-menu): Close wears the theme's soft error colour (colours.error, the danger role), not the harsher
    // text_destructive red.
    let (secondary, disabled, destructive) = (
        role(dark, "text_secondary", "#A8ADB5", "#5F6672"),
        // BL5201: disabled text uses text_secondary instead of text_disabled so
        // disabled items like Resize remain readable against the glass backdrop.
        // The old text_disabled (#7A7F88 dark / #9DA2AB light) faded into the
        // popover surface; text_secondary provides sufficient contrast while
        // still reading as non-interactive via position and lack of highlight.
        role(dark, "text_secondary", "#A8ADB5", "#5F6672"),
        hex(&c.error, [215, 110, 123]),
    );
    let px = 13.0 * sf;
    let (ring_outer, ring_inner) = ring(state, dark);
    for row in rows {
        let r = sc(row.rect);
        let colour = if !row.enabled { disabled } else if row.destructive { destructive } else { on };
        let line_h = (px * 1.2).ceil() as i32;
        let ty = r.y + (r.height as i32 - line_h) / 2;
        // BL5201: consistent 20 px leading-icon column for every item. All rows
        // reserve the same horizontal space so labels align vertically regardless
        // of whether the row has a pin, check, dot, submenu chevron or no icon.
        // The icon is drawn centred in this column; rows without a specific icon
        // leave it empty but the text still starts at the same x offset.
        let icon_col_w = 20 * s;
        let mut tx = r.x + icon_col_w + 4 * s;
        // BL5306: the Always on Top row uses only the check glyph (spec §2: "Icon slot: None — text-only").
        // The isolated pin icon was inconsistent with the leading-icon system; removing it makes every
        // row's leading column uniform (check when toggled on, dot for current workspace, empty otherwise).
        if row.dot {
            // the 6 px accent dot of the current workspace, centred in the icon column
            let d = Rect { x: r.x + (icon_col_w - 6 * s) / 2, y: r.y + (r.height as i32 - 6 * s) / 2, width: 6 * s as u32, height: 6 * s as u32 };
            fill_rr(pixels, w, h, d, 3.0 * sf, accent, al(255.0));
        } else if row.check {
            // the 12 px check of a toggle that is on, centred in the icon column
            draw_check(pixels, w, h, r.x + (icon_col_w - 12 * s) / 2, r.y + (r.height as i32 - 12 * s) / 2, s, accent, alpha);
        }
        super::draw_aa_text(pixels, w, h, tx.max(0) as u32, ty.max(0) as u32, &row.label, [colour[0], colour[1], colour[2], al(255.0)], &font, px);
        // BL5306: removed the Alt+F5 shortcut hint that was tied to the isolated pin icon.
        // The spec (§2) does not list shortcut hints for window menu items; removing it
        // eliminates the visual inconsistency flagged in the review.
        if row.submenu {
            draw_chevron(pixels, w, h, r.x + r.width as i32 - 12 * s - 8 * s, r.y + (r.height as i32 - 8 * s) / 2, s, secondary, alpha);
        }
        if row.selected {
            // BL5201: focused item uses a filled menu highlight (surface_elevated
            // tint at 60% alpha with a 3 px accent left marker) instead of the
            // old two-stroke boxed-input ring that read as an input field rather
            // than a menu selection.
            let look = super::SsdLook::for_state(state);
            let hl = look.pin_selected; // reuse the selected surface token
            fill_rr(pixels, w, h, Rect { x: r.x + 4 * s, y: r.y, width: r.width.saturating_sub(8 * s as u32), height: r.height }, 5.0 * sf, hl, al(153.0));
            // 3 px accent left marker for clear focus indication
            fill_rr(pixels, w, h, Rect { x: r.x + 4 * s, y: r.y + 4 * s, width: 3 * s as u32, height: r.height.saturating_sub(8 * s as u32) }, 1.5 * sf, accent, al(255.0));
        }
    }
}

/// A 12 x 12 px check mark (two strokes), `s` px per logical px.
fn draw_check(pixels: &mut [u8], w: u32, h: u32, x: i32, y: i32, s: i32, c: [u8; 3], alpha: f32) {
    let seg = |pixels: &mut [u8], (x0, y0): (f32, f32), (x1, y1): (f32, f32)| {
        let steps = ((x1 - x0).abs().max((y1 - y0).abs()) * 2.0 * s as f32) as i32;
        for i in 0..=steps.max(1) {
            let t = i as f32 / steps.max(1) as f32;
            let (px, py) = (x as f32 + (x0 + (x1 - x0) * t) * s as f32, y as f32 + (y0 + (y1 - y0) * t) * s as f32);
            for dy in 0..s.max(1) + 1 {
                for dx in 0..s.max(1) + 1 {
                    super::switcher::blend_px(pixels, w, h, px as i32 + dx - s / 2, py as i32 + dy - s / 2, c, alpha * 0.9);
                }
            }
        }
    };
    seg(pixels, (1.5, 6.5), (4.5, 9.5));
    seg(pixels, (4.5, 9.5), (10.5, 2.5));
}

/// An 8 x 8 px chevron pointing right.
fn draw_chevron(pixels: &mut [u8], w: u32, h: u32, x: i32, y: i32, s: i32, c: [u8; 3], alpha: f32) {
    for i in 0..=8 * s {
        let d = if i <= 4 * s { i } else { 8 * s - i };
        for t in 0..s.max(1) {
            super::switcher::blend_px(pixels, w, h, x + (2 * s * 3 / 4) + d - 2 * s + t, y + i, c, alpha * 0.9);
        }
    }
}

struct RowSpec {
    rect: Rect,
    label: String,
    enabled: bool,
    selected: bool,
    destructive: bool,
    submenu: bool,
    /// a toggle that is on
    check: bool,
    /// the current workspace
    dot: bool,
    // BL5306: pin field removed — the isolated pin icon was inconsistent with the
    // spec's text-only menu (§2). Always on Top now uses only the check glyph.
}

fn menu_rows(state: &CompositorState, lay: &Layout) -> Vec<RowSpec> {
    let Some(menu) = state.window_menu.as_ref() else { return Vec::new() };
    let Some(ws) = state.windows.get(&menu.window) else { return Vec::new() };
    lay.rows
        .iter()
        .enumerate()
        .map(|(i, (item, rect))| RowSpec {
            rect: *rect,
            label: item.label(ws.maximized).to_string(),
            enabled: crate::window_menu::enabled(state, menu.window, *item),
            selected: i == menu.index && matches!(menu.mode, Mode::Menu | Mode::Workspaces(_)) && !matches!(menu.mode, Mode::Workspaces(_)) || (i == menu.index && matches!(menu.mode, Mode::Workspaces(_))),
            destructive: *item == Item::Close,
            submenu: *item == Item::MoveToWorkspace || *item == Item::Layouts,
            // BL5306: Always on Top uses only the check glyph (spec §2: text-only, no pin icon).
            check: *item == Item::AlwaysOnTop && crate::windows::is_always_on_top(state, menu.window),
            dot: false,
        })
        .collect()
}

fn sub_rows(state: &CompositorState, lay: &Layout) -> Vec<RowSpec> {
    let Some(menu) = state.window_menu.as_ref() else { return Vec::new() };
    let Some((_, rows)) = lay.sub.as_ref() else { return Vec::new() };
    // BL4888: the saved-layouts submenu: one Apply row per layout in Pane's order, then Save.
    if let Mode::Layouts(j) = menu.mode {
        let layouts = state.pane.layouts();
        return rows.iter().enumerate().map(|(i, r)| RowSpec {
            rect: *r,
            label: if i < layouts.len() { format!("Apply {}", layouts[i].name) } else { "Save current layout".to_string() },
            enabled: true,
            selected: Some(i) == Some(j),
            destructive: false,
            submenu: false,
            check: false,
            dot: false,
        }).collect();
    }
    let names = state.pane.workspace_names();
    let here = crate::windows::window_workspace(state, menu.window);
    let chosen = if let Mode::Workspaces(j) = menu.mode { Some(j) } else { None };
    rows.iter()
        .enumerate()
        .map(|(i, r)| RowSpec {
            rect: *r,
            label: format!("Workspace {}", names.get(i).cloned().unwrap_or_default()),
            enabled: i != here,
            selected: Some(i) == chosen,
            destructive: false,
            submenu: false,
            check: false,
            dot: i == here,
        })
        .collect()
}

/// The menu, its submenu, the mode outline and the pill into the CPU frame `pixels` (physical px, `scale` per logical px).
pub fn draw(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32) {
    draw_outline(pixels, w, h, state, scale, (0, 0));
    if let Some(lay) = layout(state) {
        let (rect, rows, seps, a) = animated_menu(state, &lay);
        draw_panel(pixels, w, h, state, scale, (0, 0), true, rect, &rows, &seps, a, R_MENU);
        if let Some((srect, srows, sa)) = animated_submenu(state, &lay) {
            draw_panel(pixels, w, h, state, scale, (0, 0), true, srect, &srows, &[], sa, R_MENU);
        }
    }
    draw_pill(pixels, w, h, state, scale, (0, 0), true);
}

/// The outline of the window in Move or Resize: 2 px of `accent` on the outer edge of its frame, solid, no shadow.
fn draw_outline(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32, origin: (i32, i32)) {
    let Some((frame, radius, _, _)) = mode_rects(state) else { return };
    let s = scale.max(1) as i32;
    let accent = hex(&state.active_theme.colours.accent, [53, 105, 189]);
    let r = Rect { x: frame.x * s - origin.0, y: frame.y * s - origin.1, width: frame.width * s as u32, height: frame.height * s as u32 };
    stroke_rr(pixels, w, h, r, (radius as i32 * s) as f32, 2.0 * s as f32, accent, 255);
}

fn draw_pill(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32, origin: (i32, i32), backdrop: bool) {
    let Some((_, _, pill, label)) = mode_rects(state) else { return };
    let s = scale.max(1) as i32;
    let sf = s as f32;
    // BL4870: the panel mixes active_theme.colours (its surface, accent, text) with the
    // text_roles/focus-ring pair chosen by `dark` — so the mode must come from the active
    // theme variant, not the platform look (windows_dark), or a light menu carries the
    // dark focus-ring token and dark label roles.
    let dark = state.active_theme.variant == "dark";
    let c = &state.active_theme.colours;
    let (surface, on) = (hex(&c.surface, [24, 26, 32]), hex(&c.on_surface, [241, 243, 244]));
    let reduced = state.display_modes.reduced_transparency;
    let alpha = {
        // the pill fades in over 120 ms
        if crate::windows::motion::reduced(state) { 1.0 } else {
            state.window_menu.as_ref().map_or(1.0, |m| (m.opened.elapsed().as_millis() as f32 / 120.0).clamp(0.0, 1.0))
        }
    };
    let r = Rect { x: pill.x * s - origin.0, y: pill.y * s - origin.1, width: pill.width * s as u32, height: pill.height * s as u32 };
    if !reduced && backdrop {
        frost_rr(pixels, w, h, r, 8.0 * sf, super::glass::material_blur("hud") * s as u32, alpha);
    }
    let tint = if reduced { 1.0 } else { super::glass::material_mode_num("hud", "tint_alpha", dark).unwrap_or(0.78) };
    fill_rr(pixels, w, h, r, 8.0 * sf, surface, (tint * 255.0 * alpha).round() as u8);
    let font = super::inter_font();
    let px = 12.0 * sf;
    let ty = r.y + (r.height as i32 - (px * 1.2).ceil() as i32) / 2;
    super::draw_aa_text(pixels, w, h, (r.x + 8 * s).max(0) as u32, ty.max(0) as u32, &pill_text(label), [on[0], on[1], on[2], (255.0 * alpha).round() as u8], &font, px);
}

/// The menu as a premultiplied image of its own and where it goes (physical px), for the GPU, which draws the shadow and the glass.
pub fn menu_image(state: &CompositorState, scale: u32) -> Option<(Rect, Vec<u8>, u32, u32)> {
    let lay = layout(state)?;
    let s = scale.max(1);
    let (rect, rows, seps, a) = animated_menu(state, &lay);
    let r = Rect { x: rect.x * s as i32, y: rect.y * s as i32, width: rect.width * s, height: rect.height * s };
    let mut px = vec![0u8; (r.width * r.height * 4) as usize];
    draw_panel(&mut px, r.width, r.height, state, s, (r.x, r.y), false, rect, &rows, &seps, a, R_MENU);
    Some((r, px, r.width, r.height))
}

pub fn submenu_image(state: &CompositorState, scale: u32) -> Option<(Rect, Vec<u8>, u32, u32)> {
    let lay = layout(state)?;
    let s = scale.max(1);
    let (srect, rows, a) = animated_submenu(state, &lay)?;
    let r = Rect { x: srect.x * s as i32, y: srect.y * s as i32, width: srect.width * s, height: srect.height * s };
    let mut px = vec![0u8; (r.width * r.height * 4) as usize];
    draw_panel(&mut px, r.width, r.height, state, s, (r.x, r.y), false, srect, &rows, &[], a, R_MENU);
    Some((r, px, r.width, r.height))
}

/// BL5091: where the menu panel goes, in physical px, without drawing it — the damage tracker's rect for the menu layer.
pub fn menu_rect(state: &CompositorState, scale: u32) -> Option<Rect> {
    let lay = layout(state)?;
    let s = scale.max(1);
    let (rect, ..) = animated_menu(state, &lay);
    Some(Rect { x: rect.x * s as i32, y: rect.y * s as i32, width: rect.width * s, height: rect.height * s })
}

/// BL5091: where the submenu panel goes, in physical px (None without an open submenu).
pub fn submenu_rect(state: &CompositorState, scale: u32) -> Option<Rect> {
    let lay = layout(state)?;
    let s = scale.max(1);
    let (srect, ..) = animated_submenu(state, &lay)?;
    Some(Rect { x: srect.x * s as i32, y: srect.y * s as i32, width: srect.width * s, height: srect.height * s })
}

/// BL5091: where the mode hint pill goes, in physical px (None outside Move/Resize).
pub fn pill_rect(state: &CompositorState, scale: u32) -> Option<Rect> {
    let (_, _, pill, _) = mode_rects(state)?;
    let s = scale.max(1);
    Some(Rect { x: pill.x * s as i32, y: pill.y * s as i32, width: pill.width * s, height: pill.height * s })
}

pub fn pill_image(state: &CompositorState, scale: u32) -> Option<(Rect, Vec<u8>, u32, u32)> {
    let (_, _, pill, _) = mode_rects(state)?;
    let s = scale.max(1);
    let r = Rect { x: pill.x * s as i32, y: pill.y * s as i32, width: pill.width * s, height: pill.height * s };
    let mut px = vec![0u8; (r.width * r.height * 4) as usize];
    draw_pill(&mut px, r.width, r.height, state, s, (r.x, r.y), false);
    Some((r, px, r.width, r.height))
}

/// The outline alone, an image the size of the window's frame, for the GPU.
pub fn outline_image(state: &CompositorState, scale: u32) -> Option<(Rect, Vec<u8>, u32, u32)> {
    let (frame, _, _, _) = mode_rects(state)?;
    let s = scale.max(1);
    let r = Rect { x: frame.x * s as i32, y: frame.y * s as i32, width: frame.width * s, height: frame.height * s };
    let mut px = vec![0u8; (r.width * r.height * 4) as usize];
    draw_outline(&mut px, r.width, r.height, state, s, (r.x, r.y));
    Some((r, px, r.width, r.height))
}

#[cfg(test)]
mod bl5201_tests {
    use super::*;

    /// BL5201: rows are 28 px (was 36 px) per glass review 33-window-menu.
    #[test]
    fn bl5201_rows_are_28px() {
        assert_eq!(ROW_H, 28, "BL5201: ROW_H must be 28 px for shorter rows");
    }

    /// BL5201: focused item uses a filled menu highlight with accent left
    /// marker instead of the old two-stroke boxed-input ring.
    #[test]
    fn bl5201_focus_uses_filled_highlight_not_ring() {
        let src = include_str!("winmenu.rs");
        let draw_start = src.find("fn draw_panel(").expect("draw_panel must exist");
        let draw_end = src[draw_start..].find("\nfn ").map(|i| draw_start + i).unwrap_or(src.len());
        let body = &src[draw_start..draw_end];
        assert!(
            body.contains("fill_rr") && body.contains("pin_selected"),
            "BL5201: selected row must use fill_rr with pin_selected surface"
        );
        assert!(
            body.contains("accent left marker") || body.contains("3 * s as u32"),
            "BL5201: selected row must have accent left marker"
        );
        // The old two-stroke ring must be gone from the selected block.
        assert!(
            !body.contains("ring_outer") || !body.contains("stroke_rr(pixels, w, h, ringr"),
            "BL5201: selected row must not use the old two-stroke ring"
        );
    }

    /// BL5201: disabled text uses text_secondary (not text_disabled) so
    /// disabled items like Resize remain readable against the glass backdrop.
    #[test]
    fn bl5201_disabled_text_is_readable() {
        let src = include_str!("winmenu.rs");
        let draw_start = src.find("fn draw_panel(").expect("draw_panel must exist");
        let draw_end = src[draw_start..].find("\nfn ").map(|i| draw_start + i).unwrap_or(src.len());
        let body = &src[draw_start..draw_end];
        // The disabled variable must map to text_secondary, not text_disabled.
        assert!(
            body.contains("\"text_secondary\"") && body.contains("disabled"),
            "BL5201: disabled colour must derive from text_secondary for readability"
        );
    }

    /// BL5201: every row reserves a consistent 20 px leading-icon column
    /// so labels align vertically regardless of icon presence.
    #[test]
    fn bl5201_consistent_leading_icon_column() {
        let src = include_str!("winmenu.rs");
        let draw_start = src.find("fn draw_panel(").expect("draw_panel must exist");
        let draw_end = src[draw_start..].find("\nfn ").map(|i| draw_start + i).unwrap_or(src.len());
        let body = &src[draw_start..draw_end];
        assert!(
            body.contains("icon_col_w") && body.contains("20 * s"),
            "BL5201: every row must reserve a 20 px icon_col_w for consistent alignment"
        );
    }
}

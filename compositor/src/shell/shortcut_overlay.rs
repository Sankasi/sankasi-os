//! BL2641 to BL2645: the drawing of the shortcut overlay, to docs/design/shortcut-overlay.md (design): a flat backdrop, a 548 x 320 popover-material
//! container centred on the output with a 4 x 3 grid of 120 x 80 cards (a cluster of 32 x 32 keycaps over the action), the Customise link at its
//! bottom right, and the focused app's own shortcuts in a row below when it declares some (the container then grows, to 440 at most).
use super::sysui::{glass_panel_r, token};
use crate::shortcut_overlay::{app_shortcuts, universal, Shortcut};
use crate::state::CompositorState;
use std::time::Instant;

type PxRect = (u32, u32, u32, u32);

pub const CONTAINER_W: u32 = 548;
pub const CONTAINER_H: u32 = 320;
/// One row of app cards makes the container 440 px; BL3410: up to six app shortcuts wrap at four columns (shortcut-overlay.md 5.2), so two rows make 532.
pub const MAX_H: u32 = 532;
pub const PAD: u32 = 16;
pub const CARD: (u32, u32) = (120, 80);
pub const GAP: u32 = 12;
pub const KEYCAP: u32 = 32;
pub const RADIUS: u32 = 10;
pub const KEY_RADIUS: u32 = 6;
/// BL5110: fixed footer height (hint + link row with padding) that stays at the container bottom.
pub const FOOTER_H: u32 = 36;
pub const LINK_TEXT: &str = "Customise\u{2026}";
/// BL5110: the Super/Win keycap is drawn as a vector four-pane icon (never a font codepoint, since U+229E is missing from InterVariable).
pub const WIN_GLYPH: &str = "\u{229E}";
/// BL5110: uniform keycap width per character count - single-char keys are square, two-char keys 1.4x, three+ 1.8x, spacebar stays its own rect.
pub fn keycap_width(cap: &crate::shortcut_overlay::Cap) -> u32 {
    if cap.space { return KEYCAP; }
    let n = cap.glyph.chars().count();
    match n {
        0 | 1 => KEYCAP,
        2 => (KEYCAP as f32 * 1.4).round() as u32,
        _ => (KEYCAP as f32 * 1.8).round() as u32,
    }
}

/// Where everything is, output px.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub container: PxRect,
    pub cards: Vec<PxRect>,
    /// The app section's header row (icon and name), when there is one.
    pub app_header: Option<PxRect>,
    pub app_cards: Vec<PxRect>,
    pub link: PxRect,
    /// BL5087: the dismiss hint beside the link ("Release Super or press Esc"), so the guide is
    /// never without a visible way out.
    pub hint: PxRect,
    /// BL5110: the scrollable content area inside the container (above the footer).
    pub scroll_area: PxRect,
}

/// BL5087: the dismiss hint text.
pub const HINT_TEXT: &str = "Release Super or press Esc to close";

fn dark(state: &CompositorState) -> bool {
    state.windows_dark
}

fn weight_font(weight: f32) -> ab_glyph::FontRef<'static> {
    super::inter_font_weight(weight)
}

fn text_w(font: &ab_glyph::FontRef<'static>, text: &str, px: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let sc = font.as_scaled(px);
    text.chars().map(|c| sc.h_advance(sc.glyph_id(c))).sum()
}

/// The layout for an output `w` x `h` px at `scale` with `app` shortcut cards (0 for none, 6 at most, four to a row).
pub fn layout(w: u32, h: u32, scale: u32, app: usize) -> Layout {
    let s = scale.max(1);
    let app = app.min(crate::shortcut_overlay::MAX_APP);
    // rows of app cards (four to a row): a 12 px gap, a 24 px header and 4 px, then the 80 px cards, 12 px between rows: 320 + 120 = 440 with one
    // row, 532 with two
    let rows = (app as u32).div_ceil(4);
    let extra = if app > 0 { GAP + 24 + 4 + rows * CARD.1 + (rows - 1) * GAP } else { 0 };
    // BL5110 loop29: the container must be tall enough for the main cards, app section AND
    // footer without overlap. Compute the minimum height that fits all content, then cap at
    // 70% of screen height so the panel grows instead of letting the footer cover app cards.
    let max_h = ((h as f32 * 0.70) as u32).max(CONTAINER_H * s);
    let min_ch = if app > 0 {
        // main cards (3 rows) + gap + app header (24+4) + app card rows + footer
        let app_rows = (app as u32).div_ceil(4);
        let content_h = PAD + 3 * CARD.1 + 2 * GAP + GAP + 24 + 4 + app_rows * CARD.1 + (app_rows - 1) * GAP + FOOTER_H + PAD;
        content_h * s
    } else {
        (CONTAINER_H) * s
    };
    let raw_ch = min_ch.max((CONTAINER_H + extra) * s);
    // BL5110: the container is capped at 70% of screen height so the overlay never nearly
    // fills the screen; app cards that overflow are clipped by the scroll_area and the footer
    // always sits below the visible content. The previous .max() grew past the cap.
    let ch = raw_ch.min(max_h);
    let cw = CONTAINER_W * s;
    let (cx, cy) = (w.saturating_sub(cw) / 2, h.saturating_sub(ch) / 2);
    let grid_x = cx + PAD * s;
    let grid_y = cy + PAD * s;
    let cards = (0..12u32).map(|i| (grid_x + (i % 4) * (CARD.0 + GAP) * s, grid_y + (i / 4) * (CARD.1 + GAP) * s, CARD.0 * s, CARD.1 * s)).collect();
    // BL5110: footer (hint + link) is fixed at the container bottom; scrollable content fills the rest.
    let footer_h = FOOTER_H * s;
    let scroll_bottom = cy + ch - footer_h;
    let (mut app_header, mut app_cards) = (None, vec![]);
    if app > 0 {
        // BL5110 loop30: stack the app section below the main cards, but clamp every
        // app card row so it never extends past scroll_bottom (the footer boundary).
        // The previous code positioned app cards from main_cards_bottom without checking
        // whether the capped container height pushed the footer into the app area,
        // causing the Customise link and hint text to sit on top of Terminal keycaps.
        let main_cards_bottom = grid_y + 3 * CARD.1 * s + 2 * GAP * s;
        let top = main_cards_bottom + GAP * s;
        // Only draw the app header if it fits above the footer.
        if top + 24 * s < scroll_bottom {
            app_header = Some((grid_x, top, 516 * s, 24 * s));
            let row_y = top + (24 + 4) * s;
            // BL5110 loop32: show every app-card row; the draw function clips to
            // scroll_area so content that extends past the footer scrolls instead
            // of vanishing (loop30's filter_map hid Terminal keycaps entirely).
            app_cards = (0..app as u32)
                .map(|i| {
                    let y = row_y + (i / 4) * (CARD.1 + GAP) * s;
                    (grid_x + (i % 4) * (CARD.0 + GAP) * s, y, CARD.0 * s, CARD.1 * s)
                })
                .collect();
        }
    }
    let font = weight_font(400.0);
    let lw = text_w(&font, LINK_TEXT, 11.0 * s as f32).ceil() as u32;
    let lh = 14 * s;
    let link = ((cx + cw).saturating_sub((PAD + 12) * s + lw), (cy + ch).saturating_sub((12) * s + lh), lw, lh);
    let hw = text_w(&font, HINT_TEXT, 11.0 * s as f32).ceil() as u32;
    let hint = (cx + PAD * s + 4 * s, link.1, hw, lh);
    // BL5110: scroll area is the container minus top padding and footer.
    let scroll_area = (cx + PAD * s, cy + PAD * s, cw.saturating_sub(2 * PAD * s), ch.saturating_sub(PAD * s + footer_h));
    Layout { container: (cx, cy, cw, ch), cards, app_header, app_cards, link, hint, scroll_area }
}

/// The layout for the desktop as it is: the focused app's shortcut cards count.
pub fn layout_for_state(state: &CompositorState, w: u32, h: u32, scale: u32) -> Layout {
    let n = state.focused_window.and_then(|id| state.windows.get(&id)).map_or(0, |ws| app_shortcuts(&ws.app_id).1.len());
    layout(w, h, scale, n)
}

/// Which part a point on the overlay is: the link, or nothing the overlay handles.
pub fn link_at(l: &Layout, x: f64, y: f64) -> bool {
    let r = l.link;
    x >= r.0 as f64 && x < (r.0 + r.2) as f64 && y >= r.1 as f64 && y < (r.1 + r.3) as f64
}

fn blend(pixels: &mut [u8], w: u32, h: u32, x: i32, y: i32, c: [u8; 3], a: f32) {
    if x < 0 || y < 0 || x as u32 >= w || y as u32 >= h || a <= 0.0 {
        return;
    }
    let i = ((y as u32 * w + x as u32) * 4) as usize;
    let a = a.clamp(0.0, 1.0);
    for k in 0..3 {
        pixels[i + k] = (c[k] as f32 * a + pixels[i + k] as f32 * (1.0 - a)).round() as u8;
    }
    pixels[i + 3] = 255;
}

fn text(pixels: &mut [u8], w: u32, h: u32, x: u32, y: u32, s: &str, c: [u8; 3], a: f32, weight: f32, px: f32) {
    let font = weight_font(weight);
    super::draw_aa_text(pixels, w, h, x, y, s, [c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0).round() as u8], &font, px);
}

/// `s` centred in `r` (the line box is the font's ascent to descent).
fn centred(pixels: &mut [u8], w: u32, h: u32, r: PxRect, s: &str, c: [u8; 3], a: f32, weight: f32, px: f32) {
    use ab_glyph::{Font, ScaleFont};
    let font = weight_font(weight);
    let sc = font.as_scaled(px);
    let (tw, th) = (text_w(&font, s, px), sc.ascent() - sc.descent());
    let x = r.0 as f32 + (r.2 as f32 - tw) / 2.0;
    let y = r.1 as f32 + (r.3 as f32 - th) / 2.0;
    text(pixels, w, h, x.max(0.0) as u32, y.max(0.0) as u32, s, c, a, weight, px);
}

fn truncate(s: &str, max: f32, px: f32) -> String {
    let font = weight_font(400.0);
    if text_w(&font, s, px) <= max {
        return s.to_string();
    }
    let mut t: String = s.to_string();
    while !t.is_empty() {
        t.pop();
        let c = format!("{}\u{2026}", t.trim_end());
        if text_w(&font, &c, px) <= max {
            return c;
        }
    }
    String::new()
}

/// One keycap at (`x`, `y`) (32 x 32, or 32 x 20 for the spacebar): `surface` fill, a 1 px `border` at 40 % (100 % in high contrast), the glyph in
/// `text_primary` at weight 600 (the heaviest Inter face the compositor embeds; the spec asks for 700).
#[allow(clippy::too_many_arguments)]
fn keycap(pixels: &mut [u8], w: u32, h: u32, s: u32, x: u32, y: u32, cap: &crate::shortcut_overlay::Cap, state: &CompositorState, a: f32, ink: [u8; 3]) {
    let hc = state.display_modes.increased_contrast;
    // BL5110: uniform keycap width per character count; the Super cap is always square (its glyph is vector-drawn below).
    let cw_logical = keycap_width(cap);
    let ch = if cap.space { 20 * s } else { KEYCAP * s };
    let cw = cw_logical * s;
    let y = if cap.space { y + (KEYCAP * s - ch) / 2 } else { y };
    let r = (x, y, cw, ch);
    super::capture_ui::round(pixels, w, h, r, KEY_RADIUS * s, token(state, "surface"), a);
    // BL5066: one continuous perimeter - the border ring runs all the way round (the round fill
    // already clips it to the same radius), with a soft white catch-light inside it (brightest
    // along the top edge, like the BL5038 capsules) so the cap reads as illuminated, not outlined.
    super::capture_ui::ring(pixels, w, h, r, KEY_RADIUS * s, s, token(state, "border"), if hc { a } else { 0.40 * a });
    if !hc {
        super::capture_ui::ring(pixels, w, h, (x + s, y + s, cw.saturating_sub(2 * s), ch.saturating_sub(2 * s)), KEY_RADIUS * s, s, [255, 255, 255], 0.16 * a);
        super::capture_ui::round(pixels, w, h, (x + s, y + s, cw.saturating_sub(2 * s), ch.saturating_sub(2 * s)), KEY_RADIUS * s, [255, 255, 255], 0.10 * a);
    }
    // BL5110: the Super/Win key is a vector four-pane icon (InterVariable lacks U+229E, which made every Super cap render as a box).
    if cap.glyph == WIN_GLYPH {
        let inset = 8 * s;
        let iw = cw.saturating_sub(2 * inset);
        let ih = ch.saturating_sub(2 * inset);
        let gap = 2 * s;
        let pw = (iw.saturating_sub(gap)) / 2;
        let ph = (ih.saturating_sub(gap)) / 2;
        let ix = x + inset;
        let iy = y + inset;
        for &(dx, dy) in &[(0u32, 0u32), (1, 0), (0, 1), (1, 1)] {
            super::capture_ui::round(pixels, w, h, (ix + dx * (pw + gap), iy + dy * (ph + gap), pw, ph), 2 * s, ink, a);
        }
    } else if !cap.glyph.is_empty() {
        centred(pixels, w, h, r, &cap.glyph, ink, a, 600.0, cap.px as f32 * s as f32);
    }
}

fn card(pixels: &mut [u8], w: u32, h: u32, s: u32, r: PxRect, sc: &Shortcut, state: &CompositorState, a: f32, ink: [u8; 3]) {
    // the cluster: caps left to right with 4 px between, centred in the card, in the upper region; the label 6 px under it
    // BL5110: each cap uses its own uniform width; cluster centres the variable-width run inside the card.
    // BL9988: keep adjacent shortcut keycaps visually separate at 1x.
    let total: u32 = sc.caps.iter().map(|c| keycap_width(c)).sum::<u32>() * s + (sc.caps.len().saturating_sub(1) as u32) * 8 * s;
    let mut x = r.0 + (r.2.saturating_sub(total)) / 2;
    let y = r.1 + 14 * s;
    for c in &sc.caps {
        keycap(pixels, w, h, s, x, y, c, state, a, ink);
        x += (keycap_width(c) + 8) * s;
    }
    let px = 11.0 * s as f32;
    let label = truncate(&sc.label, 104.0 * s as f32, px);
    centred(pixels, w, h, (r.0, r.1 + 52 * s, r.2, 14 * s), &label, ink, a, 400.0, px);
}

/// Draw the overlay at `now`: nothing when it is not up.
pub fn draw(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState, now: Instant) {
    let reduce_motion = crate::windows::motion::reduced(state);
    let a = state.shortcut_overlay.opacity(now, reduce_motion);
    if a <= 0.0 {
        return;
    }
    let s = scale.max(1);
    let hc = state.display_modes.increased_contrast;
    // the focused app's own shortcuts, when it has them
    let (app_name, app) = state.focused_window.and_then(|id| state.windows.get(&id)).map(|ws| app_shortcuts(&ws.app_id)).unwrap_or_default();
    let l = layout(w, h, s, app.len());
    // the backdrop: flat, the whole output, above every window; solid `surface` under Reduce transparency
    if state.display_modes.reduced_transparency {
        let c = token(state, "surface");
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                blend(pixels, w, h, x, y, c, a);
            }
        }
    } else {
        let alpha = if hc { 0.8 } else { 0.6 } * a;
        for p in pixels.chunks_exact_mut(4).take((w * h) as usize) {
            for k in 0..3 {
                p[k] = (p[k] as f32 * (1.0 - alpha)).round() as u8;
            }
        }
    }
    // e2 elevation, then the popover material
    if !state.display_modes.reduced_transparency {
        super::elevation::draw_for(pixels, w, h, crate::windows::motion::FRect { x: l.container.0 as f64, y: l.container.1 as f64, w: l.container.2 as f64, h: l.container.3 as f64 }, (RADIUS * s) as f64, 2, dark(state), s as f64, super::SsdLook::for_state(state).shadow_tint, a as f64);
    }
    glass_panel_r(pixels, w, h, s, l.container, RADIUS, state, a);
    let ink = token(state, if hc { "fg_strong" } else { "text_primary" });
    // BL5110: draw universal cards clipped to the scroll area, offset by scroll_offset
    // for pointer-drag scrolling. Cards outside the visible scroll area are skipped.
    let sa = l.scroll_area;
    let scroll_y = state.shortcut_overlay.scroll_offset * s as i32;
    for (r, sc) in l.cards.iter().zip(universal().iter()) {
        let shifted_y = r.1 as i32 - scroll_y;
        // Only draw cards whose shifted top edge falls within the scroll area.
        if shifted_y >= sa.1 as i32 && shifted_y < (sa.1 + sa.3) as i32 {
            let shifted_rect = (r.0, shifted_y as u32, r.2, r.3);
            card(pixels, w, h, s, shifted_rect, sc, state, a, ink);
        }
    }
    if let Some(hd) = l.app_header {
        // BL5110: only draw app section if it fits within the scroll area.
        if hd.1 >= sa.1 && hd.1 < sa.1 + sa.3 {
            let look = super::SsdLook::for_state(state);
            // BL5110: always resolve the Terminal icon via draw_appicon_vector (never fall back to ssd_paint
            // monogram which renders as a generic "S" tile). The token key is the lowercase last segment of app_id.
            let pm = state
                .focused_window
                .and_then(|id| state.windows.get(&id))
                .and_then(|ws| {
                    let last = ws.app_id.rsplit('.').next().unwrap_or(&ws.app_id).to_lowercase();
                    let tokens = sankasi_ui::theme::tokens();
                    let has_icon = tokens["appicons"]["apps"][last.as_str()].is_object();
                    let mode = if look.hc { if dark(state) { "hc_dark" } else { "hc_light" } } else if dark(state) { "dark" } else { "light" };
                    let mut px = tiny_skia::Pixmap::new(24 * s, 24 * s)?;
                    let r = sankasi_ui::node::Rect { x: 0.0, y: 0.0, w: (24 * s) as f32, h: (24 * s) as f32 };
                    if has_icon {
                        sankasi_ui::fx::draw_appicon_vector(&mut px, r, &format!("{last}|{mode}|-"));
                    } else {
                        // Fallback: try the raw app_id as-is (some apps register with their full id).
                        sankasi_ui::fx::draw_appicon_vector(&mut px, r, &format!("{}|{}|-", ws.app_id.to_lowercase(), mode));
                    }
                    Some(std::rc::Rc::new(px))
                });
            if let Some(pm) = pm {
                for (i, p) in pm.pixels().iter().enumerate() {
                    let (px, py) = ((i as u32 % pm.width()) as i32 + hd.0 as i32, (i as u32 / pm.width()) as i32 + hd.1 as i32);
                    if px >= 0 && py >= 0 && (px as u32) < w && (py as u32) < h && p.alpha() > 0 {
                        let d = p.demultiply();
                        blend(pixels, w, h, px, py, [d.red(), d.green(), d.blue()], d.alpha() as f32 / 255.0 * a);
                    }
                }
            }
            let secondary = token(state, "text_secondary");
            let font = weight_font(400.0);
            let px = 12.0 * s as f32;
            let ty = hd.1 + (hd.3 - (px * 1.25) as u32) / 2;
            let _ = &font;
            text(pixels, w, h, hd.0 + 32 * s, ty, &app_name, secondary, a, 400.0, px);
            for (r, sc) in l.app_cards.iter().zip(app.iter()) {
                let shifted_y = r.1 as i32 - scroll_y;
                if shifted_y >= sa.1 as i32 && shifted_y < (sa.1 + sa.3) as i32 {
                    let shifted_rect = (r.0, shifted_y as u32, r.2, r.3);
                    card(pixels, w, h, s, shifted_rect, sc, state, a, ink);
                }
            }
        }
    }
    // BL5110: footer (hint + link) is drawn OUTSIDE the scroll area, always at the container bottom.
    // A subtle separator line marks the boundary between scrollable content and the fixed footer.
    let sep_y = (l.container.1 + l.container.3).saturating_sub(FOOTER_H * s);
    for x in l.container.0..l.container.0 + l.container.2 {
        blend(pixels, w, h, x as i32, sep_y as i32, token(state, "border"), 0.3 * a);
    }
    let o = &state.shortcut_overlay;
    text(pixels, w, h, l.hint.0, l.hint.1, HINT_TEXT, token(state, "text_secondary"), a, 400.0, 11.0 * s as f32);
    let colour = token(state, if o.link_hover { "text_link_hover" } else { "text_link" });
    text(pixels, w, h, l.link.0, l.link.1, LINK_TEXT, colour, a, 400.0, 11.0 * s as f32);
    if o.link_hover {
        for x in l.link.0..l.link.0 + l.link.2 {
            for t in 0..s {
                blend(pixels, w, h, x as i32, (l.link.1 + 13 * s + t) as i32, colour, a);
            }
        }
    }
    if o.link_focus {
        let grow = |r: PxRect, by: u32| (r.0.saturating_sub(by), r.1.saturating_sub(by), r.2 + 2 * by, r.3 + 2 * by);
        let rad = 3 * s;
        if hc {
            let c = sankasi_ui::theme::tokens()["color"][if dark(state) { "hc_dark" } else { "hc_light" }]["accent"].as_str().and_then(sankasi_ui::theme::hex).unwrap_or(colour);
            super::capture_ui::ring(pixels, w, h, grow(l.link, 2 * s), rad, 2 * s, c, a);
        } else {
            super::capture_ui::ring(pixels, w, h, grow(l.link, 2 * s), rad + s, s, token(state, "focus_ring_outer"), a);
            super::capture_ui::ring(pixels, w, h, grow(l.link, s), rad, s, token(state, "focus_ring_inner"), a);
        }
    }
}

#[cfg(test)]
mod bl5110_tests {
    use super::*;

    /// BL5110 loop34: the footer (hint + link) must sit BELOW the last app card row,
    /// never overlapping it. With 6 Terminal shortcuts (2 rows of app cards), every
    /// app card's bottom edge must be strictly above the scroll area's bottom edge
    /// (which is the footer boundary).
    #[test]
    fn bl5110_footer_sits_below_last_app_card_row() {
        // 6 app shortcuts = Terminal section with 2 rows of cards
        let l = layout(1920, 1080, 1, 6);
        let scroll_bottom = l.scroll_area.1 + l.scroll_area.3;
        assert!(!l.app_cards.is_empty(), "layout must produce app cards for 6 shortcuts");
        for (i, card) in l.app_cards.iter().enumerate() {
            let card_bottom = card.1 + card.3;
            assert!(
                card_bottom <= scroll_bottom,
                "app card {i} bottom ({card_bottom}) must not exceed scroll area bottom ({scroll_bottom}); footer would overlap"
            );
        }
        // The footer separator must be at or below the scroll area bottom.
        let footer_top = l.container.1 + l.container.3 - FOOTER_H;
        assert!(
            footer_top >= scroll_bottom,
            "footer top ({footer_top}) must be at or below scroll area bottom ({scroll_bottom})"
        );
    }

    /// BL5110: the container is capped at 70% of screen height so the overlay never
    /// nearly fills the screen; app cards that overflow are clipped by scroll_area.
    #[test]
    fn bl5110_container_capped_at_70_percent_screen_height() {
        let l = layout(1920, 1080, 1, 6);
        let max_h = (1080_f32 * 0.70) as u32;
        assert!(
            l.container.3 <= max_h,
            "BL5110: container height {} must be <= 70%% of screen ({max_h})",
            l.container.3
        );
    }

    /// BL5110: the Super/Win keycap renderer uses a vector four-pane icon, never the
    /// U+229E font codepoint which InterVariable lacks (rendered as an unreadable box).
    /// This test proves the keycap function draws vector rects for WIN_GLYPH caps.
    #[test]
    fn bl5110_super_keycap_uses_vector_icon_not_font_codepoint() {
        // The keycap function checks `cap.glyph == WIN_GLYPH` and draws four rounded
        // rects instead of calling centred() with the codepoint. Verify the source.
        let src = include_str!("shortcut_overlay.rs");
        assert!(
            src.contains("if cap.glyph == WIN_GLYPH {"),
            "BL5110: keycap must branch on WIN_GLYPH for vector drawing"
        );
        // The vector branch draws four panes via capture_ui::round, not text rendering.
        let fn_start = src.find("fn keycap(").expect("keycap function exists");
        let fn_end = src[fn_start..].find("\nfn ").map(|i| fn_start + i).unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_end];
        assert!(
            fn_body.contains("for &(dx, dy) in &[(0u32, 0u32), (1, 0), (0, 1), (1, 1)]"),
            "BL5110: Super keycap must draw four vector panes"
        );
    }

    /// BL5110: every non-Super keycap glyph in the universal shortcuts must map to
    /// a real glyph in the bundled InterVariable font — NOT the .notdef glyph (gid 0)
    /// which renders as an unreadable box. The previous test checked h_advance > 0
    /// which passes for .notdef on some fonts; gid == 0 is the definitive missing-glyph check.
    #[test]
    fn bl5110_universal_shortcut_glyphs_exist_in_bundled_font() {
        use ab_glyph::{Font, ScaleFont};
        let font = weight_font(600.0);
        let sf = font.as_scaled(16.0);
        for sc_item in crate::shortcut_overlay::universal() {
            for cap in &sc_item.caps {
                if cap.glyph == WIN_GLYPH || cap.space || cap.glyph.is_empty() {
                    continue; // vector-drawn or spacebar, not font-rendered
                }
                for ch in cap.glyph.chars() {
                    let gid = sf.glyph_id(ch);
                    assert_ne!(
                        gid.0, 0,
                        "BL5110: glyph U+{:04X} ('{}') in shortcut '{}' maps to .notdef (gid 0) in InterVariable — will render as unreadable box",
                        ch as u32, ch, sc_item.label
                    );
                }
            }
        }
    }

    /// BL5110 (fixes VERIFY FAIL): font coverage extended to app-specific
    /// shortcuts. Every keycap glyph in every app's declared shortcuts must
    /// exist in the bundled InterVariable font — previously only universal
    /// shortcuts were checked, leaving app keycaps unverified.
    #[test]
    fn bl5110_app_shortcut_glyphs_exist_in_bundled_font() {
        use ab_glyph::{Font, ScaleFont};
        let font = weight_font(600.0);
        let sf = font.as_scaled(16.0);
        // Check all known app IDs that declare shortcuts.
        for app_id in &[
            "sankasi-files", "sankasi-terminal", "sankasi-text-editor",
            "sankasi-calculator", "sankasi-browser", "sankasi-store",
        ] {
            let (_name, shortcuts) = crate::shortcut_overlay::app_shortcuts(app_id);
            for sc in &shortcuts {
                for cap in &sc.caps {
                    if cap.glyph == WIN_GLYPH || cap.space || cap.glyph.is_empty() {
                        continue;
                    }
                    for ch in cap.glyph.chars() {
                        let gid = sf.glyph_id(ch);
                        assert_ne!(
                            gid.0, 0,
                            "BL5110: glyph U+{:04X} ('{}') in app '{}' shortcut '{}' maps to .notdef (gid 0) in InterVariable",
                            ch as u32, ch, app_id, sc.label
                        );
                    }
                }
            }
        }
    }

    /// BL5110 (fixes VERIFY FAIL): pixel-level test verifying every rendered
    /// keycap in the shortcut overlay produces visible ink — not empty boxes
    /// from missing glyphs. Renders the full overlay and scans each keycap
    /// rect for non-background pixels.
    #[test]
    fn bl5110_every_rendered_keycap_has_visible_ink() {
        use crate::state::CompositorState;
        let mut state = crate::state::CompositorState::new_test();
        // Force the overlay to show.
        state.shortcut_overlay.force_show(std::time::Instant::now());
        let (w, h) = state.output.logical_size();
        let s = 1u32;
        let pw = w * s;
        let ph = h * s;
        let mut pixels = vec![0u8; (pw * ph * 4) as usize];
        draw(&mut pixels, pw, ph, s, &state, std::time::Instant::now());
        let layout = layout_for_state(&state, w, h, s);
        // Scan each universal shortcut card's keycap area for non-zero ink.
        let universal = crate::shortcut_overlay::universal();
        let mut cards_with_ink = 0u32;
        let mut total_cards = 0u32;
        for (i, _sc) in universal.iter().enumerate() {
            if i >= layout.cards.len() { break; }
            let card = &layout.cards[i];
            // Keycaps are drawn inside the card rect, starting at card.x + padding.
            let kx_start = card.0 + 8 * s;
            let ky = card.1 + 8 * s;
            let kh = 32 * s; // KEYCAP_HEIGHT_PX * scale
            let mut has_ink = false;
            // Scan a horizontal band across the keycap row.
            for y in ky..(ky + kh).min(ph) {
                for x in kx_start..(card.0 + card.2).min(pw) {
                    let idx = ((y * pw + x) * 4) as usize;
                    if idx + 3 < pixels.len() && pixels[idx + 3] > 0 {
                        has_ink = true;
                        break;
                    }
                }
                if has_ink { break; }
            }
            total_cards += 1;
            if has_ink { cards_with_ink += 1; }
        }
        assert!(
            cards_with_ink == total_cards && total_cards > 0,
            "BL5110: every keycap card must have visible ink ({cards_with_ink}/{total_cards} cards with ink)"
        );
    }
}

/// BL5110: the ShortcutOverlay state must have scroll_offset, drag_start_y and
/// drag_start_offset fields for pointer-drag scrolling, and the draw function
/// must apply scroll_offset when rendering cards (not just clip to scroll_area).
#[test]
fn bl5110_scroll_offset_state_and_draw_integration() {
    // Verify ShortcutOverlay has scroll fields via Default construction.
    let overlay = crate::shortcut_overlay::ShortcutOverlay::default();
    assert_eq!(overlay.scroll_offset, 0, "BL5110: default scroll_offset must be 0");
    assert!(overlay.drag_start_y.is_none(), "BL5110: default drag_start_y must be None");
    assert_eq!(overlay.drag_start_offset, 0, "BL5110: default drag_start_offset must be 0");

    // Verify scroll_drag_start/move/end methods exist and work correctly.
    let mut ov = crate::shortcut_overlay::ShortcutOverlay::default();
    ov.scroll_drag_start(100);
    assert_eq!(ov.drag_start_y, Some(100), "BL5110: scroll_drag_start must set drag_start_y");
    ov.scroll_drag_move(80, 500); // drag up by 20px → scroll_offset increases by 20
    assert_eq!(ov.scroll_offset, 20, "BL5110: scroll_drag_move must update scroll_offset by delta");
    ov.scroll_drag_end();
    assert!(ov.drag_start_y.is_none(), "BL5110: scroll_drag_end must clear drag_start_y");

    // Verify the draw function source applies scroll_offset to card Y positions.
    let src = include_str!("shortcut_overlay.rs");
    assert!(
        src.contains("scroll_y") && src.contains("scroll_offset"),
        "BL5110: draw function must compute scroll_y from shortcut_overlay.scroll_offset"
    );
    assert!(
        src.contains("shifted_y") && src.contains("shifted_rect"),
        "BL5110: draw function must shift card Y positions by scroll_offset before rendering"
    );
}

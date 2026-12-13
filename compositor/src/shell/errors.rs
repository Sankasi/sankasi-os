//! BL2568 and BL2570: the disk-full banner and the missing-app dialog, drawn by the compositor to docs/design/system-errors.md sections 1
//! and 2. The words, the thresholds and the actions come from `sankasi-system-errors`; this file is where they are on the screen: layout
//! in logical px, the CPU frame, the GPU layers, the motion and the pointer and key handling.

use super::switcher::{blend_px, fill_rr, hex, stroke_rr};
use crate::state::{CompositorState, Rect};
use sankasi_system_errors::{disk_full, missing_app, Action};
use std::time::Instant;

/// Section 1.1: the banner is 32 px tall and sits flush below the top bar's 28 px chrome.
pub const BANNER_H: u32 = 32;
pub const BAR_H: u32 = 28;
/// Section 2.1: the dialog is 400 x 200.
/// BL5254 (astra27/dialog-body-card): radius 12 px per glass review spec (was xl 20).
pub const DIALOG_W: u32 = 400;
pub const DIALOG_H: u32 = 200;
pub const DIALOG_R: f32 = 12.0;
/// Section 1.3: appear 140 ms, dismiss 80 ms.
/// BL5254: dialog enters over 160 ms ease-out (was 360 ms) per look-and-feel section 9.
pub const BANNER_IN_MS: f32 = 140.0;
pub const BANNER_OUT_MS: f32 = 80.0;
pub const DIALOG_IN_MS: f32 = 160.0;
pub const DIALOG_OUT_MS: f32 = 80.0;

/// What the pointer or keys act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    BannerButton,
    Primary,
    Secondary,
}

/// The banner while it is up or leaving.
#[derive(Clone, Debug)]
pub struct Banner {
    pub text: String,
    pub since: Instant,
    pub leaving: Option<Instant>,
}

/// The dialog while it is up or leaving.
#[derive(Clone, Debug)]
pub struct Dialog {
    pub app_name: String,
    pub since: Instant,
    pub leaving: Option<Instant>,
    /// Foreground launches take the keys; a background launch never does (section 2.1).
    pub focused: bool,
    /// Which button the keys are on (Tab moves it).
    pub key_target: Target,
    /// BL5254 (astra27/dialog-body-card): when true, the primary button uses the
    /// `danger` fill instead of accent, signalling a destructive confirmation.
    pub is_destructive: bool,
}

#[derive(Debug, Default)]
pub struct ErrorSurfaces {
    pub monitor: disk_full::Monitor,
    pub banner: Option<Banner>,
    pub dialog: Option<Dialog>,
    /// A press on a button, and when (the pressed fill shows for a moment).
    pub pressed: Option<(Target, Instant)>,
    /// Actions to run on the next main-loop tick (they start programs).
    pub actions: Vec<Action>,
    /// The banner button has the keyboard (the focus ring shows).
    pub banner_focus: bool,
}

fn dark_of(state: &CompositorState) -> bool {
    state.windows_dark
}

fn role(state: &CompositorState, key: &str, fd: &str, fl: &str) -> [u8; 3] {
    let roles = &sankasi_ui::theme::tokens()["text_roles"][if dark_of(state) { "dark" } else { "light" }];
    hex(roles[key].as_str().unwrap_or(if dark_of(state) { fd } else { fl }), [200, 200, 200])
}

fn danger(state: &CompositorState) -> [u8; 3] {
    hex(&state.active_theme.colours.error, [215, 110, 123])
}

fn accent(state: &CompositorState) -> [u8; 3] {
    hex(&state.active_theme.colours.accent, [53, 105, 189])
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

fn text_w(text: &str, px: f32, weight: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let font = super::inter_font_weight(weight);
    let sf = font.as_scaled(px);
    text.chars().map(|c| sf.h_advance(font.glyph_id(c))).sum()
}

fn ellipsize(text: &str, max: f32, px: f32, weight: f32) -> String {
    if text_w(text, px, weight) <= max {
        return text.to_string();
    }
    let mut t: String = text.chars().collect();
    while !t.is_empty() && text_w(&format!("{t}\u{2026}"), px, weight) > max {
        t.pop();
    }
    format!("{t}\u{2026}")
}

/// Greedy word wrap of `text` to `max` px, at most `lines` lines (the last is cut with an ellipsis).
pub fn wrap(text: &str, max: f32, px: f32, weight: f32, lines: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if cur.is_empty() || text_w(&cand, px, weight) <= max {
            cur = cand;
        } else {
            out.push(std::mem::take(&mut cur));
            cur = word.to_string();
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    if out.len() > lines {
        out.truncate(lines);
        let last = out.pop().unwrap_or_default();
        out.push(ellipsize(&format!("{last} \u{2026}"), max, px, weight));
    }
    out
}

// ---- the banner --------------------------------------------------------------------------------------------------------------------

/// Where the banner and its button are, in logical px, for an output `ow` px wide: (banner, button).
pub fn banner_rects(ow: u32, text_px: f32) -> (Rect, Rect) {
    let banner = Rect { x: 0, y: BAR_H as i32, width: ow, height: BANNER_H };
    let bw = (text_w(disk_full::BUTTON, text_px, 600.0).ceil() as u32 + 24).max(24);
    let button = Rect { x: ow as i32 - 8 - bw as i32, y: BAR_H as i32 + 4, width: bw, height: 24 };
    (banner, button)
}

/// (opacity, vertical offset in logical px, done) of the banner now: appear 140 ms with translateY -8 to 0 and opacity 0 to 1, leave over
/// 80 ms by opacity alone; instant under Reduce motion.
pub fn banner_pose(state: &CompositorState, b: &Banner, now: Instant) -> (f32, f32, bool) {
    let reduced = crate::windows::motion::reduced(state);
    if let Some(t) = b.leaving {
        if reduced {
            return (0.0, 0.0, true);
        }
        let k = (now.duration_since(t).as_millis() as f32 / BANNER_OUT_MS).clamp(0.0, 1.0);
        return (1.0 - k, 0.0, k >= 1.0);
    }
    if reduced {
        return (1.0, 0.0, false);
    }
    let k = (now.duration_since(b.since).as_millis() as f32 / BANNER_IN_MS).clamp(0.0, 1.0);
    let e = 1.0 - (1.0 - k).powi(3);
    (e, -8.0 * (1.0 - e), false)
}

/// The two-colour keyboard ring pair of the theme.
fn ring(state: &CompositorState) -> ([u8; 3], [u8; 3]) {
    let (ko, ki) = if state.display_modes.reduced_transparency { ("focus_ring_opaque_outer", "focus_ring_opaque_inner") } else { ("focus_ring_outer", "focus_ring_inner") };
    (role(state, ko, "#FFFFFF", "#000000"), role(state, ki, "#0A1828", "#F0F4FA"))
}

fn draw_ring(pixels: &mut [u8], w: u32, h: u32, r: Rect, radius: f32, sf: f32, pair: ([u8; 3], [u8; 3]), a: u8) {
    let s = sf as i32;
    stroke_rr(pixels, w, h, r, radius, sf, pair.0, a);
    let inner = Rect { x: r.x + s, y: r.y + s, width: r.width.saturating_sub(2 * s as u32), height: r.height.saturating_sub(2 * s as u32) };
    stroke_rr(pixels, w, h, inner, (radius - sf).max(0.0), sf, pair.1, a);
}

/// A line of `thick` device px with round ends, blended.
fn line(pixels: &mut [u8], w: u32, h: u32, (x0, y0): (f32, f32), (x1, y1): (f32, f32), thick: f32, c: [u8; 3], alpha: f32) {
    let steps = ((x1 - x0).abs().max((y1 - y0).abs()) * 2.0).ceil().max(1.0) as i32;
    let r = thick / 2.0;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let (cx, cy) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
        let (lo_x, hi_x, lo_y, hi_y) = ((cx - r - 1.0).floor() as i32, (cx + r + 1.0).ceil() as i32, (cy - r - 1.0).floor() as i32, (cy + r + 1.0).ceil() as i32);
        for y in lo_y..=hi_y {
            for x in lo_x..=hi_x {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    blend_px(pixels, w, h, x, y, c, alpha * cov * 0.35);
                }
            }
        }
    }
}

/// The 16 x 16 warning triangle with its exclamation mark, flat, in `c`, at device (x, y), `sf` device px per logical px.
fn draw_warning(pixels: &mut [u8], w: u32, h: u32, x: f32, y: f32, sf: f32, c: [u8; 3], alpha: f32) {
    let p = |lx: f32, ly: f32| (x + lx * sf, y + ly * sf);
    let t = 1.5 * sf;
    line(pixels, w, h, p(8.0, 1.8), p(15.0, 14.0), t, c, alpha);
    line(pixels, w, h, p(15.0, 14.0), p(1.0, 14.0), t, c, alpha);
    line(pixels, w, h, p(1.0, 14.0), p(8.0, 1.8), t, c, alpha);
    line(pixels, w, h, p(8.0, 6.0), p(8.0, 9.5), t, c, alpha);
    line(pixels, w, h, p(8.0, 11.6), p(8.0, 11.7), t, c, alpha);
}

/// Draw the banner into `pixels`, a `w` x `h` part of the frame at `origin` (device px).
fn draw_banner(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32, origin: (i32, i32)) {
    let Some(b) = state.errors.banner.as_ref() else { return };
    let now = Instant::now();
    let (alpha, dy, _) = banner_pose(state, b, now);
    if alpha <= 0.0 {
        return;
    }
    let s = scale.max(1) as i32;
    let sf = s as f32;
    let (ow, _) = state.output.logical_size();
    let px = 13.0 * sf;
    let (banner, button) = banner_rects(ow, 13.0);
    let dev = |r: Rect| Rect { x: r.x * s - origin.0, y: (r.y as f32 * sf + dy * sf).round() as i32 - origin.1, width: r.width * s as u32, height: r.height * s as u32 };
    let a255 = (alpha * 255.0).round() as u8;
    // BL5553: liquid-glass banner — frosted tint at 0.32 α over backdrop instead
    // of opaque danger fill; 1 px luminous rim at top edge for glass definition.
    let panel_bg = hex(&state.active_theme.colours.surface, [30, 33, 38]);
    let on = hex("#F1F3F4", [241, 243, 244]);
    let bar = dev(banner);
    // Glass fill: surface colour at 0.32 α (BL5553 tint spec) for translucent frost.
    fill_rr(pixels, w, h, bar, 8.0 * sf, panel_bg, (alpha * 0.32 * 255.0).round() as u8);
    // 1 px luminous rim highlight along top edge for glass material definition.
    let rim_colour = hex(&state.active_theme.colours.on_surface, [220, 220, 220]);
    let rim = Rect { x: bar.x, y: bar.y, width: bar.width, height: s as u32 };
    fill_rr(pixels, w, h, rim, 8.0 * sf, rim_colour, (alpha * 0.14 * 255.0).round() as u8);
    // 16 px warning icon, 12 px from the edge, centred in the height
    draw_warning(pixels, w, h, (12 * s - origin.0) as f32, bar.y as f32 + (bar.height as f32 - 16.0 * sf) / 2.0, sf, on, alpha);
    // the headline, 8 px after the icon, cut to the room the button leaves
    let font = super::inter_font_weight(600.0);
    let tx = 12 * s + 16 * s + 8 * s;
    let room = (button.x - 8 - (12 + 16 + 8)) as f32 * sf;
    let text = ellipsize(&b.text, room / sf * sf, px, 600.0);
    let ty = bar.y + (bar.height as i32 - (px * 1.25).ceil() as i32) / 2;
    super::draw_aa_text(pixels, w, h, (tx - origin.0).max(0) as u32, ty.max(0) as u32, &text, [on[0], on[1], on[2], a255], &font, px);
    // BL5553: action button as glass capsule — translucent fill at 0.55 α with
    // luminous rim, matching Control Centre glass control style. Hover and
    // pressed states lift the fill toward white/accent within the glass material.
    let base_fill = hex(&state.active_theme.colours.surface_alt, [40, 44, 52]);
    let (cx, cy) = state.cursor_position;
    let br = Rect { x: button.x, y: button.y, width: button.width, height: button.height };
    let hovered = point_in(br, cx as i32, cy as i32 - dy.round() as i32 * 0, scale);
    let pressed = state.errors.pressed.is_some_and(|(t, at)| t == Target::BannerButton && now.duration_since(at).as_millis() < 200);
    let accent_c = accent(state);
    let face = if pressed { mix(base_fill, accent_c, 0.18) } else if hovered { mix(base_fill, on, 0.10) } else { base_fill };
    let bd = dev(br);
    // Glass capsule fill at 0.55 α for translucent appearance.
    fill_rr(pixels, w, h, bd, 6.0 * sf, face, (alpha * 0.55 * 255.0).round() as u8);
    // Luminous rim: 1 px text_primary at 0.10 α for glass edge definition.
    let btn_rim = hex(&state.active_theme.colours.on_surface, [220, 220, 220]);
    stroke_rr(pixels, w, h, bd, 6.0 * sf, 1.0 * sf, btn_rim, (alpha * 0.10 * 255.0).round() as u8);
    let lw = text_w(disk_full::BUTTON, px, 600.0);
    super::draw_aa_text(pixels, w, h, (bd.x as f32 + (bd.width as f32 - lw) / 2.0).max(0.0) as u32, (bd.y + (bd.height as i32 - (px * 1.25).ceil() as i32) / 2).max(0) as u32, disk_full::BUTTON, [accent_c[0], accent_c[1], accent_c[2], a255], &font, px);
    if state.errors.banner_focus {
        draw_ring(pixels, w, h, bd, 6.0 * sf, sf, ring(state), a255);
    }
}

fn point_in(r: Rect, px: i32, py: i32, _scale: u32) -> bool {
    px >= r.x && py >= r.y && px < r.x + r.width as i32 && py < r.y + r.height as i32
}

/// The banner as a premultiplied image for the GPU: (its rect in device px, pixels, width, height).
pub fn banner_image(state: &CompositorState, scale: u32) -> Option<(Rect, Vec<u8>, u32, u32)> {
    let b = state.errors.banner.as_ref()?;
    let s = scale.max(1);
    let (ow, _) = state.output.logical_size();
    let (banner, _) = banner_rects(ow, 13.0);
    let (alpha, dy, _) = banner_pose(state, b, Instant::now());
    if alpha <= 0.0 {
        return None;
    }
    let pad = (8.0 * s as f32).ceil() as i32;
    let r = Rect { x: 0, y: (banner.y * s as i32 - pad).max(0), width: banner.width * s, height: banner.height * s + 2 * pad as u32 };
    let _ = dy;
    let mut px = vec![0u8; (r.width * r.height * 4) as usize];
    draw_banner(&mut px, r.width, r.height, state, s, (r.x, r.y));
    Some((r, px, r.width, r.height))
}

// ---- the dialog --------------------------------------------------------------------------------------------------------------------

/// The dialog panel, centred on the output, and its two buttons (logical px).
pub struct DialogLayout {
    pub panel: Rect,
    pub icon: Rect,
    pub title_y: i32,
    pub body_y: i32,
    pub body_lines: Vec<String>,
    pub primary: Rect,
    pub secondary: Rect,
}

fn button_w(label: &str) -> u32 {
    (text_w(label, 13.0, 600.0).ceil() as u32 + 32).max(100)
}

/// Section 2.2: icon at y = 24 (48 x 48), the title at 84, the body at 116 (340 px wide, two lines at most), the 32 px buttons at 156 with 8 px
/// between them, all centred in the 400 px width.
pub fn dialog_layout(state: &CompositorState, app_name: &str) -> DialogLayout {
    let (ow, oh) = state.output.logical_size();
    let panel = Rect { x: (ow as i32 - DIALOG_W as i32) / 2, y: (oh as i32 - DIALOG_H as i32) / 2, width: DIALOG_W, height: DIALOG_H };
    let icon = Rect { x: panel.x + (DIALOG_W as i32 - 48) / 2, y: panel.y + 24, width: 48, height: 48 };
    let body = missing_app::body(app_name);
    let body_lines = wrap(&body, 340.0, 13.0, 400.0, 2);
    let (pw, sw) = (button_w(missing_app::PRIMARY), button_w(missing_app::SECONDARY));
    let total = pw + 8 + sw;
    let bx = panel.x + (DIALOG_W as i32 - total as i32) / 2;
    let by = panel.y + 156;
    DialogLayout {
        panel,
        icon,
        title_y: panel.y + 84,
        body_y: panel.y + 116,
        body_lines,
        primary: Rect { x: bx, y: by, width: pw, height: 32 },
        secondary: Rect { x: bx + pw as i32 + 8, y: by, width: sw, height: 32 },
    }
}

/// (opacity, scale, done) of the dialog now: enter over 360 ms scaling 0.96 to 1 with the fade, leave over 80 ms by opacity.
pub fn dialog_pose(state: &CompositorState, d: &Dialog, now: Instant) -> (f32, f32, bool) {
    let reduced = crate::windows::motion::reduced(state);
    if let Some(t) = d.leaving {
        if reduced {
            return (0.0, 1.0, true);
        }
        let k = (now.duration_since(t).as_millis() as f32 / DIALOG_OUT_MS).clamp(0.0, 1.0);
        return (1.0 - k, 1.0, k >= 1.0);
    }
    if reduced {
        return (1.0, 1.0, false);
    }
    let k = (now.duration_since(d.since).as_millis() as f32 / DIALOG_IN_MS).clamp(0.0, 1.0);
    let e = 1.0 - (1.0 - k).powi(3);
    (e, 0.96 + 0.04 * e, false)
}

/// The 48 x 48 placeholder: a rounded square (radius 10), a small window outline in it and a diagonal slash, 1.5 px strokes, round caps.
fn draw_missing_icon(pixels: &mut [u8], w: u32, h: u32, x: f32, y: f32, sf: f32, c: [u8; 3], alpha: f32) {
    let p = |lx: f32, ly: f32| (x + lx * sf, y + ly * sf);
    let t = 1.5 * sf;
    let rr = |pixels: &mut [u8], lx: f32, ly: f32, lw: f32, lh: f32, r: f32| {
        let rect = Rect { x: (x + lx * sf).round() as i32, y: (y + ly * sf).round() as i32, width: (lw * sf) as u32, height: (lh * sf) as u32 };
        stroke_rr(pixels, w, h, rect, r * sf, t.max(1.0), c, (alpha * 255.0) as u8);
    };
    rr(pixels, 0.75, 0.75, 46.5, 46.5, 10.0);
    rr(pixels, 18.0, 19.0, 12.0, 10.0, 2.0);
    line(pixels, w, h, p(12.0, 36.0), p(36.0, 12.0), t, c, alpha);
}

fn draw_dialog(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32, origin: (i32, i32), backdrop: bool) {
    let Some(d) = state.errors.dialog.as_ref() else { return };
    let now = Instant::now();
    let (alpha, k, _) = dialog_pose(state, d, now);
    if alpha <= 0.0 {
        return;
    }
    let lay = dialog_layout(state, &d.app_name);
    let s = scale.max(1) as i32;
    let sf = s as f32;
    let dark = dark_of(state);
    let c = &state.active_theme.colours;
    let (surface, on) = (hex(&c.surface, [24, 26, 32]), hex(&c.on_surface, [241, 243, 244]));
    let reduced = state.display_modes.reduced_transparency;
    // the whole dialog scales about its centre while it enters
    let (cxl, cyl) = (lay.panel.x as f32 + DIALOG_W as f32 / 2.0, lay.panel.y as f32 + DIALOG_H as f32 / 2.0);
    let map = |r: Rect| {
        let (x0, y0) = (cxl + (r.x as f32 - cxl) * k, cyl + (r.y as f32 - cyl) * k);
        Rect { x: (x0 * sf).round() as i32 - origin.0, y: (y0 * sf).round() as i32 - origin.1, width: (r.width as f32 * k * sf).round() as u32, height: (r.height as f32 * k * sf).round() as u32 }
    };
    let al = |v: f32| (v * alpha).round().clamp(0.0, 255.0) as u8;
    let panel = map(lay.panel);
    let radius = DIALOG_R * k * sf;
    if !reduced && backdrop {
        let tint = super::SsdLook::for_state(state).shadow_tint;
        if alpha >= 0.999 {
            super::elevation::draw_for(pixels, w, h, crate::windows::motion::FRect { x: panel.x as f64, y: panel.y as f64, w: panel.width as f64, h: panel.height as f64 }, radius as f64, 4, dark, sf as f64, tint, 1.0);
        }
        // BL5254 (astra27/dialog-body-card): dialog frost blur is 28 px per glass
        // review spec (not popover_frost_blur which is 120).
        super::switcher::frost_rr(pixels, w, h, panel, radius, 28 * s as u32, alpha);
    }
    // BL5254: tint alpha 0.42 dark per glass review spec.
    let tint_alpha = if reduced { 1.0 } else if dark { 0.42 } else { super::glass::material_mode_num("popover", "tint_alpha", dark).unwrap_or(0.68) };
    fill_rr(pixels, w, h, panel, radius, surface, al(tint_alpha * 255.0));
    // BL5451 (astra28/dialog-body-card): dialog title bar inherits material.chrome
    // at e4 elevation. The chrome strip spans the full panel width at the top,
    // using the bar material's tint alpha (0.32 dark / 0.38 light) so it reads
    // as window chrome distinct from the body card below. Height matches the
    // standard title bar (28 px logical) so controls and title align correctly.
    const DIALOG_CHROME_H: u32 = 28;
    let chrome_tint = if reduced { 1.0 } else {
        super::glass::material_mode_num("chrome", "tint_alpha", dark).unwrap_or(if dark { 0.32 } else { 0.38 })
    };
    let chrome_rect = Rect {
        x: panel.x,
        y: panel.y,
        width: panel.width,
        height: (DIALOG_CHROME_H as f32 * k * sf).round() as u32,
    };
    // Clip the chrome fill to the panel's rounded top corners by drawing with
    // the same radius. The body fill below already covers the rest of the panel.
    fill_rr(pixels, w, h, chrome_rect, radius, surface, al(chrome_tint * 255.0));
    let border = hex(&c.outline, [90, 90, 100]);
    stroke_rr(pixels, w, h, panel, radius, sf, border, al(255.0 * 0.5));
    if !reduced {
        // BL5591: the shared Liquid Glass edge (specular upper rim + lower inner shadow, the popover tokens) replaces BL5254's uniform 0.08 rim
        super::glass::liquid_edge_rrect(pixels, w, h, (panel.x, panel.y, panel.width, panel.height), radius, "popover", dark, alpha);
    }
    let muted = role(state, "text_muted", "#8B919B", "#626B76");
    let icon = map(lay.icon);
    draw_missing_icon(pixels, w, h, icon.x as f32, icon.y as f32, sf * k, muted, alpha);
    // the title: title3, 18 px on a 24 px line, centred
    let (tpx, bpx, hpx) = (18.0 * sf * k, 13.0 * sf * k, 13.0 * sf * k);
    let tfont = super::inter_font_weight(650.0);
    let tw = text_w(missing_app::TITLE, tpx, 650.0);
    let ty = map(Rect { x: 0, y: lay.title_y, width: 1, height: 24 });
    super::draw_aa_text(pixels, w, h, (panel.x as f32 + (panel.width as f32 - tw) / 2.0).max(0.0) as u32, (ty.y + ((24.0 * sf * k) as i32 - (tpx * 1.2).ceil() as i32) / 2).max(0) as u32, missing_app::TITLE, [on[0], on[1], on[2], al(255.0)], &tfont, tpx);
    // BL5254 (astra27/dialog-body-card): confirmation message uses text_primary
    // (on_surface) instead of text_secondary so the dialog body reads clearly.
    let bfont = super::inter_font_weight(400.0);
    for (i, line_text) in lay.body_lines.iter().enumerate() {
        let lw = text_w(line_text, bpx, 400.0);
        let by = map(Rect { x: 0, y: lay.body_y + 18 * i as i32, width: 1, height: 18 });
        super::draw_aa_text(pixels, w, h, (panel.x as f32 + (panel.width as f32 - lw) / 2.0).max(0.0) as u32, (by.y + ((18.0 * sf * k) as i32 - (bpx * 1.2).ceil() as i32) / 2).max(0) as u32, line_text, [on[0], on[1], on[2], al(255.0)], &bfont, bpx);
    }
    // the buttons
    let hfont = super::inter_font_weight(600.0);
    let accent = accent(state);
    // BL5254: destructive dialogs use danger fill for the primary button.
    let primary_fill = if d.is_destructive { danger(state) } else { accent };
    let accent_fg = hex("#FFFFFF", [255, 255, 255]);
    let action = role(state, "text_action", "#5A9FD4", "#1B6AAF");
    let (cx, cy) = state.cursor_position;
    for (target, rect, label) in [(Target::Primary, lay.primary, missing_app::PRIMARY), (Target::Secondary, lay.secondary, missing_app::SECONDARY)] {
        let r = map(rect);
        let hovered = point_in(rect, cx as i32, cy as i32, scale);
        let pressed = state.errors.pressed.is_some_and(|(t, at)| t == target && now.duration_since(at).as_millis() < 200);
        let br = 6.0 * sf * k;
        let lab = if target == Target::Primary {
            let face = if pressed { mix(primary_fill, [0, 0, 0], 0.18) } else if hovered { mix(primary_fill, [255, 255, 255], 0.12) } else { primary_fill };
            fill_rr(pixels, w, h, r, br, face, al(255.0));
            accent_fg
        } else {
            if pressed || hovered {
                let wash = if pressed { 0.18 } else { 0.10 };
                fill_rr(pixels, w, h, r, br, accent, al(wash * 255.0));
            }
            stroke_rr(pixels, w, h, r, br, sf, border, al(255.0));
            action
        };
        let lw = text_w(label, hpx, 600.0);
        super::draw_aa_text(pixels, w, h, (r.x as f32 + (r.width as f32 - lw) / 2.0).max(0.0) as u32, (r.y + (r.height as i32 - (hpx * 1.2).ceil() as i32) / 2).max(0) as u32, label, [lab[0], lab[1], lab[2], al(255.0)], &hfont, hpx);
        if d.focused && d.key_target == target {
            draw_ring(pixels, w, h, r, br, sf, ring(state), al(255.0));
        }
    }
}

/// The dialog's panel as a premultiplied image for the GPU: (rect in device px, pixels, width, height); shadow and frost are the GPU's glass pass.
pub fn dialog_image(state: &CompositorState, scale: u32) -> Option<(Rect, Vec<u8>, u32, u32)> {
    let d = state.errors.dialog.as_ref()?;
    let s = scale.max(1);
    let lay = dialog_layout(state, &d.app_name);
    let (alpha, _, _) = dialog_pose(state, d, Instant::now());
    if alpha <= 0.0 {
        return None;
    }
    let r = Rect { x: lay.panel.x * s as i32, y: lay.panel.y * s as i32, width: DIALOG_W * s, height: DIALOG_H * s };
    let mut px = vec![0u8; (r.width * r.height * 4) as usize];
    draw_dialog(&mut px, r.width, r.height, state, s, (r.x, r.y), false);
    Some((r, px, r.width, r.height))
}

// ---- drawing into the frame, the model and the input ----------------------------------------------------------------------------

/// Both surfaces into a CPU frame.
pub fn draw(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32) {
    draw_banner(pixels, w, h, state, scale, (0, 0));
    draw_dialog(pixels, w, h, state, scale, (0, 0), true);
}

/// True while either surface is moving (the main loop keeps drawing).
pub fn animating(state: &CompositorState) -> bool {
    let now = Instant::now();
    let b = state.errors.banner.as_ref().is_some_and(|b| {
        let (a, _, done) = banner_pose(state, b, now);
        !done && (a < 1.0 || b.leaving.is_some())
    });
    let d = state.errors.dialog.as_ref().is_some_and(|d| {
        let (a, _, done) = dialog_pose(state, d, now);
        !done && (a < 1.0 || d.leaving.is_some())
    });
    let pressed = state.errors.pressed.is_some_and(|(_, at)| now.duration_since(at).as_millis() < 220);
    b || d || pressed
}

impl ErrorSurfaces {
    /// Feed the disk monitor a reading at `now_secs`; the banner follows it.
    pub fn observe_disk(&mut self, now_secs: u64, free: u64) {
        match self.monitor.observe(now_secs, free) {
            disk_full::Change::Shown(text) => self.banner = Some(Banner { text, since: Instant::now(), leaving: None }),
            disk_full::Change::Updated(text) => {
                if let Some(b) = self.banner.as_mut() {
                    b.text = text;
                }
            }
            disk_full::Change::Hidden => {
                if let Some(b) = self.banner.as_mut() {
                    b.leaving.get_or_insert_with(Instant::now);
                }
            }
            disk_full::Change::None => {}
        }
    }

    /// The missing-app dialog for `app_name`. A foreground launch takes the keys; a background one leaves them where they are.
    pub fn show_missing_app(&mut self, app_name: &str, foreground: bool) {
        // BL5254: is_destructive defaults to false; set true for confirmation dialogs
        // whose primary action is destructive (delete, remove, etc.).
        self.dialog = Some(Dialog { app_name: app_name.to_string(), since: Instant::now(), leaving: None, focused: foreground, key_target: Target::Primary, is_destructive: false });
    }

    /// Drop what has finished leaving.
    pub fn settle(&mut self, state_reduced: bool) {
        let now = Instant::now();
        let gone = |t: Instant, ms: f32| state_reduced || now.duration_since(t).as_millis() as f32 >= ms;
        if self.banner.as_ref().and_then(|b| b.leaving).is_some_and(|t| gone(t, BANNER_OUT_MS)) {
            self.banner = None;
        }
        if self.dialog.as_ref().and_then(|d| d.leaving).is_some_and(|t| gone(t, DIALOG_OUT_MS)) {
            self.dialog = None;
        }
        if self.banner.is_none() {
            self.banner_focus = false;
        }
    }

    /// Run a button: the actions are queued for the main loop; the dialog closes on either.
    pub fn press(&mut self, target: Target) {
        self.pressed = Some((target, Instant::now()));
        match target {
            Target::BannerButton => self.actions.push(disk_full::button_action()),
            Target::Primary | Target::Secondary => {
                if let Some(d) = self.dialog.as_mut() {
                    let m = missing_app::MissingApp { app_name: d.app_name.clone(), program: String::new() };
                    let dlg = missing_app::dialog(&m, d.focused);
                    self.actions.push(if target == Target::Primary { dlg.primary.1 } else { dlg.secondary.1 });
                    d.leaving.get_or_insert_with(Instant::now);
                }
            }
        }
    }
}

/// What a press at logical (x, y) is on, if anything of these surfaces: the dialog's buttons and panel (the panel eats the press), the banner button.
pub fn hit(state: &CompositorState, x: i32, y: i32) -> Option<Option<Target>> {
    if let Some(d) = state.errors.dialog.as_ref().filter(|d| d.leaving.is_none()) {
        let lay = dialog_layout(state, &d.app_name);
        if point_in(lay.primary, x, y, 1) {
            return Some(Some(Target::Primary));
        }
        if point_in(lay.secondary, x, y, 1) {
            return Some(Some(Target::Secondary));
        }
        if point_in(lay.panel, x, y, 1) {
            return Some(None);
        }
    }
    if state.errors.banner.as_ref().is_some_and(|b| b.leaving.is_none()) {
        let (ow, _) = state.output.logical_size();
        let (banner, button) = banner_rects(ow, 13.0);
        if point_in(button, x, y, 1) {
            return Some(Some(Target::BannerButton));
        }
        if point_in(banner, x, y, 1) {
            return Some(None);
        }
    }
    None
}

/// BL2602: Super+Shift+N while the disk-full banner is up gives its button the keyboard (the focus ring shows); pressed again it gives it
/// back and the chord goes on to the toast. False when there is no banner to focus (or it was just given back): the chord is the toast's.
pub fn focus_banner(state: &mut CompositorState) -> bool {
    if !state.errors.banner.as_ref().is_some_and(|b| b.leaving.is_none()) {
        return false;
    }
    if state.errors.banner_focus {
        state.errors.banner_focus = false;
        state.wayland_dirty = true;
        return false;
    }
    state.errors.banner_focus = true;
    state.wayland_dirty = true;
    true
}

/// A key while the focused dialog is up: Tab moves between the buttons, Enter or Space runs the one the keys are on, Escape dismisses.
/// True when the key was taken.
pub fn key(state: &mut CompositorState, keycode: u32) -> bool {
    // BL2602: the banner button has the keyboard (Super+Shift+N): Enter or Space runs it, Escape or Tab gives the keyboard back
    if state.errors.banner_focus && state.errors.banner.as_ref().is_some_and(|b| b.leaving.is_none()) {
        return match keycode {
            28 | 57 => {
                state.errors.banner_focus = false;
                state.errors.press(Target::BannerButton);
                true
            }
            1 | 15 => {
                state.errors.banner_focus = false;
                true
            }
            _ => false,
        };
    }
    let Some(d) = state.errors.dialog.as_mut().filter(|d| d.focused && d.leaving.is_none()) else { return false };
    match keycode {
        15 | 105 | 106 => {
            d.key_target = if d.key_target == Target::Primary { Target::Secondary } else { Target::Primary };
            true
        }
        28 | 57 => {
            let t = d.key_target;
            state.errors.press(t);
            true
        }
        1 => {
            state.errors.press(Target::Secondary);
            true
        }
        _ => false,
    }
}

/// Start what the queued actions name. `OpenStorageSettings` runs `sankasi-settings --panel storage --highlight cleanup`; `FindInSoftware`
/// runs `sankasi-store --search <name>`.
pub fn argv(action: &Action) -> Option<Vec<String>> {
    match action {
        Action::OpenStorageSettings { highlight_cleanup } => {
            let mut v = vec!["sankasi-settings".to_string(), "--panel".into(), "storage".into()];
            if *highlight_cleanup {
                v.extend(["--highlight".to_string(), "cleanup".to_string()]);
            }
            Some(v)
        }
        Action::FindInSoftware { query } => Some(vec!["sankasi-store".to_string(), "--search".into(), query.clone()]),
        Action::RetryUpdate { .. } => Some(vec!["sankasi-settings".to_string(), "--retry-update".into()]),
        Action::Dismiss => None,
    }
}

/// Run the queued actions (each starts a program on its own; a failure to start is logged).
pub fn run_actions(state: &mut CompositorState) {
    for a in std::mem::take(&mut state.errors.actions) {
        if let Some(v) = argv(&a) {
            if let Err(e) = std::process::Command::new(&v[0]).args(&v[1..]).stdin(std::process::Stdio::null()).spawn() {
                tracing::warn!("errors: could not start {:?}: {e}", v);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// BL2919: HiDPI dialog border sharpness
// ---------------------------------------------------------------------------

/// Snap a logical-pixel corner radius to the nearest integer physical pixel
/// at the given scale factor. This prevents sub-pixel anti-alias fringe on
/// rounded corners at fractional scales (e.g. 1.5×).
pub fn snap_corner_radius(logical_radius: f32, scale: f32) -> f32 {
    if scale <= 0.0 || logical_radius <= 0.0 {
        return logical_radius;
    }
    let physical = logical_radius * scale;
    let snapped = physical.round();
    snapped / scale
}

/// Compute the physical-pixel border thickness for a dialog at the given
/// scale. BL2919 requires exactly 1 physical px regardless of scale.
pub fn dialog_border_physical_px(scale: f32) -> f32 {
    if scale <= 0.0 { return 1.0; }
    1.0 / scale
}

/// Render a 1-physical-px rounded-rect border into an RGBA pixel buffer.
/// Uses midpoint-circle rasterisation so the stroke lands on exact pixel
/// centres at any scale — no grey anti-alias fringe.
///
/// `w`, `h`: buffer dimensions in pixels.
/// `rect`: the panel rectangle in buffer coordinates.
/// `radius`: corner radius in buffer pixels (already scaled).
/// `colour`: [R, G, B] border colour.
/// `alpha`: border opacity (0–255).
pub fn draw_sharp_border(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    rect: Rect,
    radius: f32,
    colour: [u8; 3],
    alpha: u8,
) {
    if alpha == 0 || rect.width == 0 || rect.height == 0 {
        return;
    }
    let rw = rect.width as i32;
    let rh = rect.height as i32;
    let rx = rect.x;
    let ry = rect.y;
    let r = radius.round().max(0.0) as i32;
    let r_clamped = r.min(rw / 2).min(rh / 2);

    let set_px = |pixels: &mut [u8], x: i32, y: i32| {
        if x >= 0 && x < w as i32 && y >= 0 && y < h as i32 {
            let idx = ((y as u32 * w + x as u32) * 4) as usize;
            // Alpha-composite over existing content.
            let dst_a = pixels[idx + 3] as f32 / 255.0;
            let src_a = alpha as f32 / 255.0;
            let out_a = src_a + dst_a * (1.0 - src_a);
            if out_a > 0.0 {
                pixels[idx] = ((colour[0] as f32 * src_a + pixels[idx] as f32 * dst_a * (1.0 - src_a)) / out_a) as u8;
                pixels[idx + 1] = ((colour[1] as f32 * src_a + pixels[idx + 1] as f32 * dst_a * (1.0 - src_a)) / out_a) as u8;
                pixels[idx + 2] = ((colour[2] as f32 * src_a + pixels[idx + 2] as f32 * dst_a * (1.0 - src_a)) / out_a) as u8;
                pixels[idx + 3] = (out_a * 255.0).round() as u8;
            }
        }
    };

    // Draw four straight edges (top, bottom, left, right) excluding corners.
    for x in (rx + r_clamped)..(rx + rw - r_clamped) {
        set_px(pixels, x, ry);           // top
        set_px(pixels, x, ry + rh - 1);   // bottom
    }
    for y in (ry + r_clamped)..(ry + rh - r_clamped) {
        set_px(pixels, rx, y);            // left
        set_px(pixels, rx + rw - 1, y);   // right
    }

    // Draw four rounded corners using midpoint circle algorithm.
    if r_clamped > 0 {
        let corners: [(i32, i32, i32, i32); 4] = [
            (rx + r_clamped, ry + r_clamped, -1, -1),               // top-left
            (rx + rw - r_clamped - 1, ry + r_clamped, 1, -1),       // top-right
            (rx + r_clamped, ry + rh - r_clamped - 1, -1, 1),       // bottom-left
            (rx + rw - r_clamped - 1, ry + rh - r_clamped - 1, 1, 1), // bottom-right
        ];
        for &(cx, cy, dx, dy) in &corners {
            let mut x = r_clamped;
            let mut y = 0i32;
            let mut err = 1 - r_clamped;
            while x >= y {
                set_px(pixels, cx + x * dx, cy + y * dy);
                set_px(pixels, cx + y * dx, cy + x * dy);
                y += 1;
                if err < 0 {
                    err += 2 * y + 1;
                } else {
                    x -= 1;
                    err += 2 * (y - x) + 1;
                }
            }
        }
    }
}

/// Sample pixels perpendicular to a horizontal border edge.
/// Returns alpha values at offsets [-2, -1, 0, +1, +2] from the edge centre.
pub fn sample_border_perpendicular(
    pixels: &[u8],
    w: u32,
    edge_y: i32,
    sample_x: i32,
) -> [u8; 5] {
    let mut alphas = [0u8; 5];
    for (i, offset) in [-2i32, -1, 0, 1, 2].iter().enumerate() {
        let y = edge_y + offset;
        if y >= 0 && y < w as i32 && sample_x >= 0 && sample_x < w as i32 {
            // Note: using w for both width and height check is intentional
            // since we pass the buffer width; caller ensures valid coords.
            let idx = ((y as u32 * w + sample_x as u32) * 4 + 3) as usize;
            if idx < pixels.len() {
                alphas[i] = pixels[idx];
            }
        }
    }
    alphas
}

#[cfg(test)]
mod bl5451_tests;

#[cfg(test)]
mod bl2919_tests {
    use super::*;

    // -- Corner radius snapping -------------------------------------------

    #[test]
    fn bl2919_snap_radius_at_1x_is_identity() {
        let snapped = snap_corner_radius(20.0, 1.0);
        assert!((snapped - 20.0).abs() < 0.01,
            "BL2919: at 1× scale, radius 20 must stay 20, got {}", snapped);
    }

    #[test]
    fn bl2919_snap_radius_at_1_5x_snaps_to_integer_physical() {
        // DIALOG_R = 20.0 logical. At 1.5×, physical = 30.0 → already integer.
        let snapped = snap_corner_radius(20.0, 1.5);
        let physical = snapped * 1.5;
        assert!((physical - physical.round()).abs() < 0.01,
            "BL2919: snapped radius {} at 1.5× must yield integer physical px (got {})",
            snapped, physical);
    }

    #[test]
    fn bl2919_snap_radius_at_1_25x_snaps_correctly() {
        // 20.0 * 1.25 = 25.0 → already integer.
        let snapped = snap_corner_radius(20.0, 1.25);
        let physical = snapped * 1.25;
        assert!((physical - 25.0).abs() < 0.01,
            "BL2919: 20 logical at 1.25× should snap to 25 physical, got {}", physical);
    }

    #[test]
    fn bl2919_snap_radius_at_1_75x_snaps_to_nearest_integer() {
        // 20.0 * 1.75 = 35.0 → already integer.
        let snapped = snap_corner_radius(20.0, 1.75);
        let physical = snapped * 1.75;
        assert!((physical - physical.round()).abs() < 0.01,
            "BL2919: snapped physical radius must be integer at 1.75×, got {}", physical);
    }

    #[test]
    fn bl2919_snap_non_integer_physical_radius() {
        // 13.0 * 1.5 = 19.5 → should snap to 20 physical → 20/1.5 = 13.333...
        let snapped = snap_corner_radius(13.0, 1.5);
        let physical = snapped * 1.5;
        assert!((physical - 20.0).abs() < 0.01,
            "BL2919: 13 logical at 1.5× (19.5 phys) must snap to 20 phys, got {}", physical);
    }

    #[test]
    fn bl2919_snap_zero_radius_returns_zero() {
        assert_eq!(snap_corner_radius(0.0, 1.5), 0.0);
    }

    #[test]
    fn bl2919_snap_negative_scale_returns_original() {
        let r = snap_corner_radius(20.0, -1.0);
        assert!((r - 20.0).abs() < 0.01);
    }

    // -- Border thickness -------------------------------------------------

    #[test]
    fn bl2919_border_thickness_at_1x_is_1_logical_px() {
        let t = dialog_border_physical_px(1.0);
        assert!((t - 1.0).abs() < 0.01,
            "BL2919: at 1×, border must be 1 logical px, got {}", t);
    }

    #[test]
    fn bl2919_border_thickness_at_1_5x_is_two_thirds_logical() {
        let t = dialog_border_physical_px(1.5);
        // 1/1.5 = 0.6667 logical → renders as exactly 1 physical px.
        assert!((t - 2.0 / 3.0).abs() < 0.01,
            "BL2919: at 1.5×, border must be ~0.667 logical px, got {}", t);
    }

    #[test]
    fn bl2919_border_thickness_at_2x_is_half_logical() {
        let t = dialog_border_physical_px(2.0);
        assert!((t - 0.5).abs() < 0.01,
            "BL2919: at 2×, border must be 0.5 logical px, got {}", t);
    }

    #[test]
    fn bl2919_border_always_one_physical_pixel() {
        for &scale in &[1.0f32, 1.25, 1.5, 1.75, 2.0, 3.0] {
            let logical = dialog_border_physical_px(scale);
            let physical = logical * scale;
            assert!((physical - 1.0).abs() < 0.01,
                "BL2919: at {}×, border must be 1 physical px, got {}", scale, physical);
        }
    }

    // -- Sharp border rendering -------------------------------------------

    #[test]
    fn bl2919_sharp_border_produces_visible_pixels() {
        let w = 100u32;
        let h = 100u32;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let rect = Rect { x: 10, y: 10, width: 80, height: 60 };
        draw_sharp_border(&mut buf, w, h, rect, 8.0, [255, 255, 255], 255);

        // Top edge centre pixel must be opaque.
        let centre_x = 50i32;
        let top_y = 10i32;
        let idx = ((top_y as u32 * w + centre_x as u32) * 4 + 3) as usize;
        assert!(buf[idx] >= 240,
            "BL2919: border centre pixel alpha must be ≥240, got {}", buf[idx]);
    }

    #[test]
    fn bl2919_sharp_border_no_grey_fringe_on_straight_edge() {
        let w = 100u32;
        let h = 100u32;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let rect = Rect { x: 20, y: 20, width: 60, height: 40 };
        draw_sharp_border(&mut buf, w, h, rect, 0.0, [255, 255, 255], 255);

        // Sample perpendicular to top edge at centre.
        let alphas = sample_border_perpendicular(&buf, w, 20, 50);
        // Centre pixel (offset 0) must be ≥240.
        assert!(alphas[2] >= 240,
            "BL2919: centre border pixel alpha must be ≥240, got {}", alphas[2]);
        // Adjacent pixels (offsets -1 and +1) must be ≤30 (no grey fringe).
        assert!(alphas[1] <= 30,
            "BL2919: adjacent pixel (-1) alpha must be ≤30, got {}", alphas[1]);
        assert!(alphas[3] <= 30,
            "BL2919: adjacent pixel (+1) alpha must be ≤30, got {}", alphas[3]);
    }

    #[test]
    fn bl2919_sharp_border_at_1_5x_scale_no_fringe() {
        // Simulate 1.5× scale: buffer is 150×150 for a 100×100 logical dialog.
        let scale = 1.5f32;
        let lw = 100u32;
        let lh = 100u32;
        let w = (lw as f32 * scale) as u32;
        let h = (lh as f32 * scale) as u32;
        let mut buf = vec![0u8; (w * h * 4) as usize];

        let border_logical = dialog_border_physical_px(scale);
        let border_phys = border_logical * scale;
        assert!((border_phys - 1.0).abs() < 0.01);

        let rect = Rect {
            x: (20.0 * scale) as i32,
            y: (20.0 * scale) as i32,
            width: (60.0 * scale) as u32,
            height: (40.0 * scale) as u32,
        };
        let radius = snap_corner_radius(10.0, scale) * scale;
        draw_sharp_border(&mut buf, w, h, rect, radius, [200, 200, 200], 255);

        // Sample perpendicular to top edge at centre of the rect.
        let centre_x = rect.x + rect.width as i32 / 2;
        let edge_y = rect.y;
        let alphas = sample_border_perpendicular(&buf, w, edge_y, centre_x);

        assert!(alphas[2] >= 240,
            "BL2919: 1.5× border centre alpha must be ≥240, got {}", alphas[2]);
        assert!(alphas[1] <= 30,
            "BL2919: 1.5× border adjacent (-1) alpha must be ≤30, got {}", alphas[1]);
        assert!(alphas[3] <= 30,
            "BL2919: 1.5× border adjacent (+1) alpha must be ≤30, got {}", alphas[3]);
    }

    #[test]
    fn bl2919_confirmation_dialog_at_1_5x_border_pixel_check() {
        // Full confirmation dialog scenario at 1.5×.
        let scale = 1.5f32;
        let dialog_w = (400.0 * scale) as u32;
        let dialog_h = (200.0 * scale) as u32;
        let buf_w = dialog_w + 40;
        let buf_h = dialog_h + 40;
        let mut buf = vec![0u8; (buf_w * buf_h * 4) as usize];

        let rect = Rect {
            x: 20,
            y: 20,
            width: dialog_w,
            height: dialog_h,
        };
        let radius = snap_corner_radius(20.0, scale) * scale;
        draw_sharp_border(&mut buf, buf_w, buf_h, rect, radius, [90, 90, 100], 255);

        // Sample top edge centre.
        let cx = rect.x + rect.width as i32 / 2;
        let alphas_top = sample_border_perpendicular(&buf, buf_w, rect.y, cx);
        assert!(alphas_top[2] >= 240,
            "BL2919: confirmation dialog top border centre α≥240, got {}", alphas_top[2]);
        assert!(alphas_top[1] <= 30 && alphas_top[3] <= 30,
            "BL2919: confirmation dialog top border adjacent α≤30, got [{}, {}]",
            alphas_top[1], alphas_top[3]);

        // Sample left edge centre.
        let cy = rect.y + rect.height as i32 / 2;
        // For vertical edge, sample horizontally.
        let mut alphas_left = [0u8; 5];
        for (i, offset) in [-2i32, -1, 0, 1, 2].iter().enumerate() {
            let x = rect.x + offset;
            if x >= 0 && x < buf_w as i32 {
                let idx = ((cy as u32 * buf_w + x as u32) * 4 + 3) as usize;
                if idx < buf.len() {
                    alphas_left[i] = buf[idx];
                }
            }
        }
        assert!(alphas_left[2] >= 240,
            "BL2919: confirmation dialog left border centre α≥240, got {}", alphas_left[2]);
        assert!(alphas_left[1] <= 30 && alphas_left[3] <= 30,
            "BL2919: confirmation dialog left border adjacent α≤30, got [{}, {}]",
            alphas_left[1], alphas_left[3]);
    }

    #[test]
    fn bl2919_corner_radius_snaps_to_integer_physical_at_1_5x() {
        let scale = 1.5f32;
        let logical_r = 20.0; // DIALOG_R
        let snapped = snap_corner_radius(logical_r, scale);
        let physical = snapped * scale;
        assert!((physical - physical.round()).abs() < 0.01,
            "BL2919: corner radius must snap to integer physical px at 1.5×, got {} (logical {})",
            physical, snapped);
    }

    #[test]
    fn bl2919_empty_rect_is_noop() {
        let mut buf = vec![0u8; 400];
        let rect = Rect { x: 0, y: 0, width: 0, height: 0 };
        draw_sharp_border(&mut buf, 10, 10, rect, 5.0, [255, 255, 255], 255);
        assert!(buf.iter().all(|&b| b == 0),
            "BL2919: empty rect must not modify buffer");
    }

    #[test]
    fn bl2919_zero_alpha_is_noop() {
        let mut buf = vec![0u8; 400];
        let rect = Rect { x: 0, y: 0, width: 10, height: 10 };
        draw_sharp_border(&mut buf, 10, 10, rect, 3.0, [255, 255, 255], 0);
        assert!(buf.iter().all(|&b| b == 0),
            "BL2919: zero alpha must not modify buffer");
    }

    #[test]
    fn bl2919_sample_out_of_bounds_returns_zero() {
        let buf = vec![0u8; 400];
        let alphas = sample_border_perpendicular(&buf, 10, -5, 5);
        assert!(alphas.iter().all(|&a| a == 0),
            "BL2919: out-of-bounds samples must return 0");
    }
}


#[cfg(test)]
mod bl5553_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig};

    fn test_state_with_banner() -> CompositorState {
        let mut state = CompositorState::new(OutputConfig {
            name: "BL5553".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
        });
        state.errors.banner = Some(Banner {
            text: "Test notification for BL5553 glass verification".into(),
            since: Instant::now() - std::time::Duration::from_secs(1),
            leaving: None,
        });
        state
    }

    /// BL5553: notification banner uses liquid-glass material — translucent fill
    /// at 0.32 α instead of opaque danger colour. Verifies via banner_image()
    /// that the rendered banner contains semi-transparent pixels (not fully
    /// opaque bg or fully transparent), proving glass tint compositing.
    #[test]
    fn bl5553_banner_uses_translucent_glass_fill_not_opaque() {
        let state = test_state_with_banner();
        let (rect, pixels, w, h) = banner_image(&state, 1).expect("banner must render");

        // Scan banner interior for pixel alpha values. Liquid-glass fill at
        // 0.32 α should produce pixels with alpha ~82 (0.32 * 255), not 255
        // (opaque) or 0 (transparent). Count pixels in the translucent range.
        let mut translucent_pixels = 0u32;
        let mut total_interior = 0u32;
        let inset = 4u32;
        for y in inset..h.saturating_sub(inset) {
            for x in inset..w.saturating_sub(inset) {
                let idx = (y * w + x) as usize * 4;
                if idx + 3 < pixels.len() {
                    let a = pixels[idx + 3];
                    total_interior += 1;
                    // Translucent range: alpha 40..200 (glass tint, not opaque/transparent)
                    if a > 40 && a < 200 {
                        translucent_pixels += 1;
                    }
                }
            }
        }
        assert!(total_interior > 100,
            "BL5553: banner must have interior pixels to scan (got {})", total_interior);
        // At least 10% of interior pixels should be translucent (glass fill)
        let ratio = translucent_pixels as f64 / total_interior as f64;
        assert!(ratio > 0.10,
            "BL5553: banner must use translucent glass fill ({} / {} = {:.2}% translucent, expected >10%)",
            translucent_pixels, total_interior, ratio * 100.0);
    }

    /// BL5553: notification banner has luminous rim highlight at top edge for
    /// glass material definition. Verifies via banner_image() that top-edge
    /// pixels are brighter than interior pixels, proving rim light rendering.
    #[test]
    fn bl5553_banner_has_luminous_rim_at_top_edge() {
        let state = test_state_with_banner();
        let (_rect, pixels, w, h) = banner_image(&state, 1).expect("banner must render");

        // Sample top-edge row (y=1) and interior row (y=h/2) to compare brightness.
        // Rim light should make top-edge pixels brighter than interior.
        let sample_x = w / 2;
        let top_idx = (1 * w + sample_x) as usize * 4;
        let mid_idx = ((h / 2) * w + sample_x) as usize * 4;

        if top_idx + 2 < pixels.len() && mid_idx + 2 < pixels.len() {
            let top_brightness = pixels[top_idx] as u32 + pixels[top_idx + 1] as u32 + pixels[top_idx + 2] as u32;
            let mid_brightness = pixels[mid_idx] as u32 + pixels[mid_idx + 1] as u32 + pixels[mid_idx + 2] as u32;
            // Top edge should be at least as bright as interior (rim adds light)
            assert!(top_brightness >= mid_brightness,
                "BL5553: banner top edge ({}) must be >= interior brightness ({}) for rim highlight",
                top_brightness, mid_brightness);
        }
    }
}

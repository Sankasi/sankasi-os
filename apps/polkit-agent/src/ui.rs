//! Drawing and running the password dialog (docs/design/camera-settings-polkit-keyring.md Part 2, BL3249): a 400 px sheet, radius 20,
//! 24 px padding, the requester's 48 px icon beside the action text, the user picker (two or more administrators) or the user's name, a
//! 36 px password field, the inline error (140 ms fade, no shake) and the 32 px Cancel and Authenticate buttons, right-aligned 8 px apart.
//! It enters over `slow` (360 ms), scaling 0.96 to 1 and fading in; under Reduce Motion it is there at once. The dialog gives up after 30 s.
//! All colours are theme tokens.
//!
//! The window is a full-screen Overlay layer surface (see [`crate::layer`]). Its ARGB buffer is a black scrim at
//! [`SCRIM_ALPHA`] with the sheet on it; the sheet's own fill is translucent (`material.sheet`: tint alpha 0.68 dark, 0.74 light) so the
//! compositor frosts the desktop behind it as well as behind the scrim, and a soft e4 shadow darkens the scrim around it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_baseline, FontCache};
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use sankasi_ui::theme::Theme;

use crate::agent::UiRequest;
use crate::dialog::{Dialog, FocusTarget, Outcome};
use crate::helper::{authenticate, AttemptResult, HelperLauncher};
use crate::layer::LayerWindow;

/// Opacity of the scrim over the blurred desktop (0..255): 69 %, where the compositor's frost is all but full.
pub const SCRIM_ALPHA: u8 = 176;
/// 2.2: width 400 px, padding 24 px (space.6), radius `xl` 20 px.
pub const PANEL_W: i32 = 400;
pub const PAD: i32 = 24;
pub const RADIUS: u32 = 20;
/// 2.3.1: the requester icon is 48 px, 16 px from the action text.
pub const ICON: i32 = 48;
pub const HEAD_GAP: i32 = 16;
/// 2.3: 16 px between sections.
pub const SECTION_GAP: i32 = 16;
/// 2.3.3: the password field is 36 px.
pub const FIELD_H: i32 = 36;
/// 2.3.5: the buttons are 32 px high, 8 px apart; Cancel at least 80 px wide, Authenticate at least 100.
pub const BTN_H: i32 = 32;
pub const BTN_GAP: i32 = 8;
pub const CANCEL_MIN_W: i32 = 80;
pub const OK_MIN_W: i32 = 100;
/// 1.4.2 / 2.3.2: the picker is the dropdown: 28 px trigger, 32 px menu rows.
pub const PICKER_H: i32 = 28;
pub const PICKER_ROW_H: i32 = 32;
/// look-and-feel.md section 9: slow (the sheet enters), fast (hover, the error fades in).
pub const ENTER_MS: u64 = 360;
pub const FAST_MS: u64 = 140;
const TITLE_LH: i32 = 24;

/// The text sizes of the dialog.
pub struct Fonts {
    pub title: FontCache,
    pub body: FontCache,
    pub detail: FontCache,
    pub label: FontCache,
    pub button: FontCache,
}

impl Fonts {
    pub fn new() -> Self {
        use sankasi_toolkit::typography::Role;
        Self { title: FontCache::for_role(Role::Title3), body: FontCache::for_role(Role::Body), detail: FontCache::for_role(Role::Caption), label: FontCache::for_role(Role::Caption), button: FontCache::for_role(Role::Headline) }
    }

    /// Fonts scaled for HiDPI rendering: each role's size is multiplied by `scale` so glyphs rasterise at
    /// physical resolution when drawn into a `Renderer::new_scaled_f` buffer. Layout stays in logical pixels.
    pub fn new_scaled(scale: f32) -> Self {
        use sankasi_toolkit::typography::Role;
        Self {
            title: FontCache::for_role_scaled(Role::Title3, scale),
            body: FontCache::for_role_scaled(Role::Body, scale),
            detail: FontCache::for_role_scaled(Role::Caption, scale),
            label: FontCache::for_role_scaled(Role::Caption, scale),
            button: FontCache::for_role_scaled(Role::Headline, scale),
        }
    }
}

impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

type R = (i32, i32, i32, i32);

/// Where everything sits, for an output of `w` x `h`.
#[derive(Debug, Clone)]
pub struct Layout {
    pub panel: R,
    pub icon: R,
    /// where the first line of the action text is
    pub title: (i32, i32),
    pub title_lines: Vec<String>,
    /// the action id under the action text: (text, x, y)
    pub action_line: (String, i32, i32),
    /// single administrator: where the user's name is written
    pub who_label: Option<(i32, i32)>,
    /// two or more: the picker's trigger and, when open, its rows
    pub picker: Option<R>,
    pub picker_rows: Vec<R>,
    pub field: R,
    /// the line under the field (the error, or "Checking...")
    pub status_y: i32,
    pub cancel: R,
    pub ok: R,
}

/// Split `text` into lines no wider than `max_w`, at most `max_lines`.
pub fn wrap(font: &FontCache, text: &str, max_w: f32, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if font.measure(&cand) > max_w && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        } else {
            cur = cand;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines.truncate(max_lines);
    lines
}

/// Cut `s` with an ellipsis so that it fits `max_w`.
fn fit(font: &FontCache, s: &str, max_w: f32) -> String {
    if font.measure(s) <= max_w {
        return s.to_string();
    }
    let mut t: String = s.to_string();
    while t.chars().count() > 1 {
        t.pop();
        let c = format!("{t}\u{2026}");
        if font.measure(&c) <= max_w {
            return c;
        }
    }
    s.chars().take(1).collect()
}

/// Compute the layout. The sheet is as tall as its content and centred.
pub fn compute(fonts: &Fonts, d: &Dialog, w: u32, h: u32) -> Layout {
    let inner = PANEL_W - 2 * PAD;
    let text_w = inner - ICON - HEAD_GAP;
    let msg = if d.request.message.is_empty() { d.request.action_id.as_str() } else { d.request.message.as_str() };
    let title_lines = wrap(&fonts.title, msg, text_w as f32, 3);
    let action_h = 16;
    let text_h = title_lines.len() as i32 * TITLE_LH + 4 + action_h;
    let head_h = ICON.max(text_h);
    let mut y = PAD; // relative to the panel top
    let title_y = y + if text_h < ICON { (ICON - text_h) / 2 } else { 0 };
    let action_y = title_y + title_lines.len() as i32 * TITLE_LH + 4;
    y += head_h + SECTION_GAP;
    let (mut picker, mut who_label) = (None, None);
    let mut picker_rows_rel = Vec::new();
    if d.has_picker() {
        picker = Some((PAD, y, inner, PICKER_H));
        if d.picker_open {
            for i in 0..d.request.identities.len() {
                picker_rows_rel.push((PAD, y + PICKER_H + 4 + i as i32 * PICKER_ROW_H, inner, PICKER_ROW_H));
            }
        }
        y += PICKER_H + SECTION_GAP;
    } else {
        who_label = Some((PAD, y));
        y += 18 + SECTION_GAP;
    }
    let field_y = y;
    y += FIELD_H;
    let has_status = d.error.is_some() || d.busy;
    let status_y = y + 4;
    if has_status {
        y += 4 + 16;
    }
    y += 8;
    let btn_y = y;
    let total = btn_y + BTN_H + PAD;
    let px = ((w as i32 - PANEL_W) / 2).max(0);
    let py = ((h as i32 - total) / 2).max(0);
    let right = px + PANEL_W - PAD;
    let ok_w = OK_MIN_W.max(fonts.button.measure("Authenticate") as i32 + 32);
    let cancel_w = CANCEL_MIN_W.max(fonts.button.measure("Cancel") as i32 + 32);
    let ok = (right - ok_w, py + btn_y, ok_w, BTN_H);
    let cancel = (ok.0 - BTN_GAP - cancel_w, py + btn_y, cancel_w, BTN_H);
    let abs = |r: R| (px + r.0, py + r.1, r.2, r.3);
    Layout {
        panel: (px, py, PANEL_W, total),
        icon: (px + PAD, py + PAD + if head_h > ICON { (head_h - ICON) / 2 } else { 0 }, ICON, ICON),
        title: (px + PAD + ICON + HEAD_GAP, py + title_y),
        title_lines,
        action_line: (fit(&fonts.detail, &d.request.action_id, text_w as f32), px + PAD + ICON + HEAD_GAP, py + action_y),
        who_label: who_label.map(|(x, yy)| (px + x, py + yy)),
        picker: picker.map(abs),
        picker_rows: picker_rows_rel.into_iter().map(abs).collect(),
        field: (px + PAD, py + field_y, inner, FIELD_H),
        status_y: py + status_y,
        cancel,
        ok,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Cancel,
    Authenticate,
    Picker,
    PickerRow(usize),
    Field,
}

fn inside(r: R, x: i32, y: i32) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

/// What is under (x, y)? The picker's open list is over everything else.
pub fn hit_test(l: &Layout, x: i32, y: i32) -> Option<Hit> {
    if let Some(i) = l.picker_rows.iter().position(|r| inside(*r, x, y)) {
        return Some(Hit::PickerRow(i));
    }
    if l.picker.is_some_and(|r| inside(r, x, y)) {
        Some(Hit::Picker)
    } else if inside(l.cancel, x, y) {
        Some(Hit::Cancel)
    } else if inside(l.ok, x, y) {
        Some(Hit::Authenticate)
    } else if inside(l.field, x, y) {
        Some(Hit::Field)
    } else {
        None
    }
}

pub(crate) fn text(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, s: &str, c: [u8; 3]) {
    let baseline = y + font.ascent().round() as i32;
    draw_text_baseline(buf, font, x, baseline, s, c);
}

/// What the frame needs besides the dialog: where the pointer is, whether the keyboard is in use, how far the error has faded in.
#[derive(Debug, Clone, Copy)]
pub struct UiState {
    pub hover: Option<Hit>,
    /// 0 to 1: how far the hover fill has come (140 ms)
    pub hover_t: f32,
    /// keyboard driven: focus rings show on the buttons (never after a pointer press, look-and-feel.md section 4)
    pub kbd: bool,
    pub error_alpha: f32,
}

impl UiState {
    pub fn settled() -> Self {
        UiState { hover: None, hover_t: 1.0, kbd: false, error_alpha: 1.0 }
    }
}

fn down_chevron(buf: &mut Renderer, cx: i32, cy: i32, c: [u8; 3]) {
    for r in 0..5 {
        let w = 11 - 2 * r;
        buf.fill_rect(cx - w / 2, cy - 3 + r, w as u32, 1, c);
    }
}

/// Paint the dialog into `buf` (w x h) at rest: black everywhere the scrim goes (see [`to_argb_sheet`]), the sheet on top.
pub fn draw(buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, d: &Dialog, l: &Layout) {
    draw_state(buf, theme, fonts, d, l, &UiState::settled());
}

pub fn draw_state(buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, d: &Dialog, l: &Layout, st: &UiState) {
    let popover = theme.token("popover").or_else(|| theme.token("raised")).unwrap_or(theme.panel);
    let border = theme.token("border").unwrap_or(theme.line);
    let icon_bg = theme.token("icon_bg").unwrap_or(theme.hover);
    let secondary = theme.token("text_secondary").or_else(|| theme.token("mut")).unwrap_or(theme.mut_);
    let muted = theme.token("text_muted").or_else(|| theme.token("faint")).unwrap_or(secondary);
    let action = theme.token("text_action").unwrap_or(theme.accent);
    let hover_c = theme.token("hover").unwrap_or(theme.hover);
    let selected_c = theme.token("selected").unwrap_or(hover_c);
    let danger = theme.token("danger").unwrap_or([0xE8, 0x94, 0x94]);
    let accent = theme.accent;
    let accent_fg = theme.accent_fg;
    let fg = theme.fg;
    buf.clear([0, 0, 0]);
    let (px, py, pw, ph) = l.panel;
    buf.fill_rounded_rect(px, py, pw as u32, ph as u32, RADIUS, border);
    buf.fill_rounded_rect(px + 1, py + 1, (pw - 2) as u32, (ph - 2) as u32, RADIUS - 1, popover);
    // the requester's icon (48 px), or the padlock well when the app named none
    let (ix, iy, iw, ih) = l.icon;
    let named = (!d.request.icon_name.is_empty()).then(|| sankasi_toolkit::icon_theme::render_scaled(&d.request.icon_name, ICON as u32, buf.scale(), [0, 0, 0])).flatten();
    if let Some(bm) = named {
        sankasi_toolkit::icons::blit_icon(buf, &bm, ix, iy);
    } else {
        buf.fill_rounded_rect(ix, iy, iw as u32, ih as u32, 10, icon_bg);
        buf.fill_rect(ix + 19, iy + 11, 2, 12, fg);
        buf.fill_rect(ix + 27, iy + 11, 2, 12, fg);
        buf.fill_rect(ix + 19, iy + 11, 10, 2, fg);
        buf.fill_rounded_rect(ix + 15, iy + 22, 18, 14, 3, fg);
    }
    // the action text (title3) and, under it, the action id
    for (i, line) in l.title_lines.iter().enumerate() {
        text(buf, &mut fonts.title, l.title.0, l.title.1 + i as i32 * TITLE_LH, line, fg);
    }
    text(buf, &mut fonts.detail, l.action_line.1, l.action_line.2, &l.action_line.0, muted);
    // who authenticates: the name, or the picker
    if let Some((x, y)) = l.who_label {
        if let Some(id) = d.identity() {
            text(buf, &mut fonts.body, x, y, &id.name, secondary);
        }
    }
    let mut menu: Option<()> = None;
    if let Some(r) = l.picker {
        let hov = st.hover == Some(Hit::Picker);
        buf.fill_rounded_rect(r.0, r.1, r.2 as u32, r.3 as u32, 10, border);
        let base = if hov { sankasi_toolkit::anim::mix(popover, hover_c, st.hover_t) } else { popover };
        buf.fill_rounded_rect(r.0 + 1, r.1 + 1, (r.2 - 2) as u32, (r.3 - 2) as u32, 9, base);
        if let Some(id) = d.identity() {
            avatar(buf, fonts, r.0 + 8, r.1 + (r.3 - 20) / 2, &id.name, accent, accent_fg);
            let label = fit(&fonts.body, &id.name, (r.2 - 8 - 20 - 8 - 12 - 12) as f32);
            text(buf, &mut fonts.body, r.0 + 8 + 20 + 8, r.1 + (r.3 - 18) / 2, &label, action);
        }
        down_chevron(buf, r.0 + r.2 - 14, r.1 + r.3 / 2, secondary);
        if d.focus_target() == FocusTarget::UserPicker && st.kbd {
            sankasi_toolkit::focus::draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, 9.0, theme);
        }
        if !l.picker_rows.is_empty() {
            menu = Some(());
        }
    }
    // the password field: 1 px border, transparent inside, "Password" until something is typed, dots never the text
    let (fx, fy, fw, fh) = l.field;
    buf.fill_rounded_rect(fx, fy, fw as u32, fh as u32, 10, border);
    buf.fill_rounded_rect(fx + 1, fy + 1, (fw - 2) as u32, (fh - 2) as u32, 9, popover);
    let dots = d.typed_len().min(((fw - 40) / 14).max(1) as usize);
    if d.typed_len() == 0 {
        text(buf, &mut fonts.body, fx + 14, fy + (fh - 18) / 2, "Password", muted);
    }
    for i in 0..dots {
        buf.fill_rounded_rect(fx + 14 + i as i32 * 14, fy + fh / 2 - 4, 8, 8, 4, fg);
    }
    if !d.busy && d.focus_target() == FocusTarget::PasswordField {
        buf.fill_rect(fx + 14 + dots as i32 * 14, fy + 9, 1, (fh - 18) as u32, accent);
    }
    if d.focus_target() == FocusTarget::PasswordField && d.outcome().is_none() {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, fx as f32, fy as f32, fw as f32, fh as f32, 9.0, theme);
    }
    // the error under the field: caption 12/16 in danger, faded in over 140 ms, no shake
    if let Some(e) = &d.error {
        let c = sankasi_toolkit::anim::mix(popover, danger, st.error_alpha);
        text(buf, &mut fonts.detail, px + PAD, l.status_y, e, c);
    } else if d.busy {
        text(buf, &mut fonts.detail, px + PAD, l.status_y, "Checking\u{2026}", secondary);
    }
    // Cancel: ghost, 1 px border, text_action label; Authenticate: accent fill
    let (cx, cy, cw, ch) = l.cancel;
    buf.fill_rounded_rect(cx, cy, cw as u32, ch as u32, 10, border);
    let cancel_base = if st.hover == Some(Hit::Cancel) { sankasi_toolkit::anim::mix(popover, hover_c, st.hover_t) } else { popover };
    let cancel_fill = sankasi_toolkit::press::fill(buf, theme, l.cancel, cancel_base, false);
    buf.fill_rounded_rect(cx + 1, cy + 1, (cw - 2) as u32, (ch - 2) as u32, 9, if cancel_fill == popover { cancel_base } else { cancel_fill });
    let _ = selected_c;
    let t = "Cancel";
    let tw = fonts.button.measure(t) as i32;
    text(buf, &mut fonts.button, cx + (cw - tw) / 2, cy + (ch - 16) / 2, t, action);
    let (ox, oy, ow, oh) = l.ok;
    let enabled = d.typed_len() > 0 && !d.busy;
    let accent_hover = theme.token("accent_hover").unwrap_or_else(|| sankasi_toolkit::anim::mix(accent, [255, 255, 255], 0.12));
    let ok_base = if st.hover == Some(Hit::Authenticate) { sankasi_toolkit::anim::mix(accent, accent_hover, st.hover_t) } else { accent };
    let ok_fill = if enabled { sankasi_toolkit::press::fill(buf, theme, l.ok, ok_base, true) } else { border };
    buf.fill_rounded_rect(ox, oy, ow as u32, oh as u32, 10, ok_fill);
    let t = "Authenticate";
    let tw = fonts.button.measure(t) as i32;
    text(buf, &mut fonts.button, ox + (ow - tw) / 2, oy + (oh - 16) / 2, t, if enabled { accent_fg } else { muted });
    if st.kbd && d.outcome().is_none() {
        let ring = match d.focus_target() {
            FocusTarget::CancelButton => Some(l.cancel),
            FocusTarget::AuthenticateButton => Some(l.ok),
            _ => None,
        };
        if let Some(r) = ring {
            sankasi_toolkit::focus::draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, 9.0, theme);
        }
    }
    // the picker's list over everything else: popover surface, e2, 32 px rows; the chosen one `selected`, the hovered one `hover`
    if menu.is_some() {
        if let (Some(first), Some(last)) = (l.picker_rows.first(), l.picker_rows.last()) {
            let (mx, my, mw, mh) = (first.0, first.1, first.2, last.1 + last.3 - first.1);
            buf.fill_rounded_rect(mx - 1, my - 1, (mw + 2) as u32, (mh + 2) as u32, 10, border);
            buf.fill_rounded_rect(mx, my, mw as u32, mh as u32, 9, popover);
        }
        for (i, r) in l.picker_rows.iter().enumerate() {
            let chosen = i == d.identity_index;
            let hov = st.hover == Some(Hit::PickerRow(i));
            if chosen {
                buf.fill_rounded_rect(r.0 + 2, r.1 + 2, (r.2 - 4) as u32, (r.3 - 4) as u32, 6, selected_c);
            } else if hov {
                buf.fill_rounded_rect(r.0 + 2, r.1 + 2, (r.2 - 4) as u32, (r.3 - 4) as u32, 6, sankasi_toolkit::anim::mix(popover, hover_c, st.hover_t));
            }
            if let Some(id) = d.request.identities.get(i) {
                avatar(buf, fonts, r.0 + 10, r.1 + (r.3 - 20) / 2, &id.name, accent, accent_fg);
                text(buf, &mut fonts.body, r.0 + 10 + 20 + 8, r.1 + (r.3 - 18) / 2, &id.name, fg);
            }
        }
    }
}

/// A 20 px circle with the user's initial: the avatar beside the name.
fn avatar(buf: &mut Renderer, fonts: &mut Fonts, x: i32, y: i32, name: &str, bg: [u8; 3], fg: [u8; 3]) {
    buf.fill_circle(x + 10, y + 10, 10, bg);
    let initial: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    let w = fonts.label.measure(&initial) as i32;
    text(buf, &mut fonts.label, x + (20 - w) / 2, y + 2, &initial, fg);
}

/// Turn the painted buffer into the premultiplied ARGB the compositor takes: pure black (the scrim key) becomes a black pixel at
/// `scrim_alpha`; everything else is opaque. (The plain form: see [`to_argb_sheet`] for the translucent sheet.)
pub fn to_argb(pixels: &[u32], scrim_alpha: u8) -> Vec<u32> {
    let scrim = (scrim_alpha as u32) << 24;
    pixels.iter().map(|&p| if p & 0x00FF_FFFF == 0 { scrim } else { 0xFF00_0000 | (p & 0x00FF_FFFF) }).collect()
}

/// Authentication sheets are opaque; only the backdrop is dimmed.
pub fn sheet_tint_alpha(dark: bool) -> u8 {
    let _ = dark;
    255
}

/// The compositor's buffer for a painted frame: the scrim key becomes the scrim (darker around the sheet: its e4 shadow), the sheet's
/// fill (the popover colour, inside the panel) becomes translucent so that the desktop frosts through it, everything else is opaque.
pub fn to_argb_sheet(pixels: &[u32], w: u32, panel: R, popover: [u8; 3], tint_alpha: u8, scrim_alpha: u8) -> Vec<u32> {
    let pop = sankasi_toolkit::render::rgb_to_u32(popover) & 0x00FF_FFFF;
    let scrim = scrim_alpha as f32 / 255.0;
    let (px0, py0, px1, py1) = (panel.0, panel.1, panel.0 + panel.2, panel.1 + panel.3);
    // e4 ambient: 40 px blur, 8 px down, 32 % at the edge
    let reach = 40;
    pixels
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let (x, y) = ((i as u32 % w) as i32, (i as u32 / w) as i32);
            let rgb = p & 0x00FF_FFFF;
            if rgb == 0 {
                let mut a = scrim;
                if x > px0 - reach && x < px1 + reach && y > py0 - reach && y < py1 + reach + 8 {
                    let dx = (px0 - x).max(0).max(x - px1 + 1) as f32;
                    let dy = (py0 + 8 - y).max(0).max(y - (py1 + 8) + 1) as f32;
                    let d = (dx * dx + dy * dy).sqrt();
                    let sh = 0.32 * (1.0 - d / reach as f32).max(0.0).powi(2);
                    a = 1.0 - (1.0 - a) * (1.0 - sh);
                }
                return ((a * 255.0).round() as u32) << 24;
            }
            if rgb == pop && x >= px0 && x < px1 && y >= py0 && y < py1 {
                let a = tint_alpha as u32;
                let (r, g, b) = ((rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255);
                return (a << 24) | ((r * a / 255) << 16) | ((g * a / 255) << 8) | (b * a / 255);
            }
            0xFF00_0000 | rgb
        })
        .collect()
}

/// 0 to 1 as the sheet enters over `slow` (360 ms); Reduce Motion is 1 at once.
pub fn enter_progress(elapsed: Duration, reduce_motion: bool) -> f32 {
    if reduce_motion {
        return 1.0;
    }
    (elapsed.as_millis() as f32 / ENTER_MS as f32).clamp(0.0, 1.0)
}

/// The sheet entering: scaled 0.96 to 1 about its centre (standard ease) and faded in with `t`; the scrim fades with it. Premultiplied ARGB in, out.
pub fn enter_frame(settled: &[u32], w: u32, h: u32, panel: R, t: f32) -> Vec<u32> {
    if t >= 1.0 {
        return settled.to_vec();
    }
    let ease = t * (2.0 - t);
    let k = 0.96 + 0.04 * ease;
    let (cx, cy) = (panel.0 as f32 + panel.2 as f32 / 2.0, panel.1 as f32 + panel.3 as f32 / 2.0);
    let scale = |p: u32| -> u32 {
        let a = (((p >> 24) & 255) as f32 * t).round() as u32;
        let f = |s: u32| ((((p >> s) & 255) as f32) * t).round() as u32;
        (a << 24) | (f(16) << 16) | (f(8) << 8) | f(0)
    };
    let margin = 48;
    let (x0, y0) = ((panel.0 - margin).max(0), (panel.1 - margin).max(0));
    let (x1, y1) = ((panel.0 + panel.2 + margin).min(w as i32), (panel.1 + panel.3 + margin).min(h as i32));
    let mut out: Vec<u32> = settled.iter().map(|&p| scale(p)).collect();
    for y in y0..y1 {
        for x in x0..x1 {
            let sx = (cx + (x as f32 + 0.5 - cx) / k).floor() as i32;
            let sy = (cy + (y as f32 + 0.5 - cy) / k).floor() as i32;
            if sx >= 0 && sy >= 0 && sx < w as i32 && sy < h as i32 {
                out[(y as u32 * w + x as u32) as usize] = scale(settled[(sy as u32 * w + sx as u32) as usize]);
            }
        }
    }
    out
}

/// Show the dialog for one request and answer it. Runs on the main thread, one dialog at a time.
pub fn run_dialog(req: UiRequest, launcher: Arc<dyn HelperLauncher>) {
    let UiRequest { request, reply, cancelled } = req;
    let cookie = request.cookie.clone();
    let mut dialog = Dialog::new(request);
    let mut window = match DialogWindow::new() {
        Ok(w) => w,
        Err(e) => { log::error!("cannot open authentication dialog: {e}"); let _ = reply.send(Outcome::Cancelled); return; }
    };
    let mut fonts = Fonts::new();
    let mut buf = Renderer::new(1, 1);
    let (rtx, rrx) = std::sync::mpsc::channel::<AttemptResult>();
    let mut pointer = (0i32, 0i32);
    let mut first = true;
    let mut layout: Option<Layout> = None;
    let mut hover: Option<Hit> = None;
    let mut hover_since = Instant::now();
    let mut kbd = true;
    while dialog.outcome().is_none() && !window.is_closed() {
        let theme = sankasi_ui::theme::current_theme();
        let now = Instant::now();
        let entering = !theme.reduce_motion && now.saturating_duration_since(dialog.opened) < Duration::from_millis(ENTER_MS);
        let fading = dialog.error.is_some() && !theme.reduce_motion && dialog.error_at.is_some_and(|at| now.saturating_duration_since(at) < Duration::from_millis(FAST_MS));
        let hovering = hover.is_some() && !theme.reduce_motion && now.saturating_duration_since(hover_since) < Duration::from_millis(FAST_MS);
        let events = window.wait_events(if entering || fading || hovering { 16 } else { 200 });
        let mut redraw = first || events.is_empty() || entering || fading || hovering;
        first = false;
        if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
            log::info!("request {} cancelled by polkit", cookie);
            dialog.cancel();
            break;
        }
        // 2.1: 30 s without an answer cancels, with no authentication
        if dialog.check_timeout(Instant::now()) {
            log::info!("request {} timed out", cookie);
            break;
        }
        while let Ok(r) = rrx.try_recv() {
            log::info!("attempt for {}: {}", cookie, match &r { AttemptResult::Success => "success".to_string(), other => format!("{other:?}") });
            dialog.finish_attempt(r);
            redraw = true;
        }
        for ev in &events {
            redraw |= buf.press.event(ev);
            match ev {
                WindowEvent::Resized { .. } | WindowEvent::RedrawNeeded => redraw = true,
                WindowEvent::Closed => dialog.cancel(),
                WindowEvent::TextInput { text } => {
                    dialog.type_text(text);
                    redraw = true;
                }
                WindowEvent::Key { keycode, pressed: true, modifiers, .. } => {
                    kbd = true;
                    match *keycode {
                        1 => {
                            // Escape closes the picker's list first, then cancels
                            if dialog.picker_open {
                                dialog.picker_open = false;
                            } else {
                                dialog.cancel();
                            }
                        }
                        14 => {
                            // BL2178: backspace only when password field is focused.
                            if dialog.focus_target() == FocusTarget::PasswordField {
                                dialog.backspace();
                            }
                        }
                        15 => {
                            // BL2178: Tab cycles focus; Shift+Tab goes backward.
                            if modifiers.shift {
                                dialog.tab_backward();
                            } else {
                                dialog.tab_forward();
                            }
                        }
                        // the picker: Up and Down choose a user, Space and Enter open and close the list
                        103 | 108 if dialog.focus_target() == FocusTarget::UserPicker => {
                            let n = dialog.request.identities.len();
                            let i = dialog.identity_index;
                            dialog.pick(if *keycode == 103 { (i + n - 1) % n } else { (i + 1) % n });
                            dialog.picker_open = true;
                        }
                        57 if dialog.focus_target() == FocusTarget::UserPicker => dialog.toggle_picker(),
                        28 | 96 => {
                            // BL2178: Enter activates the focused target.
                            match dialog.focus_target() {
                                FocusTarget::UserPicker => dialog.toggle_picker(),
                                FocusTarget::PasswordField | FocusTarget::AuthenticateButton => {
                                    start_attempt(&mut dialog, &launcher, &rtx);
                                }
                                FocusTarget::CancelButton => {
                                    dialog.cancel();
                                }
                            }
                        }
                        _ => {}
                    }
                    redraw = true;
                }
                WindowEvent::PointerMotion { x, y } => {
                    pointer = (*x as i32, *y as i32);
                    let h = layout.as_ref().and_then(|l| hit_test(l, pointer.0, pointer.1));
                    if h != hover {
                        hover = h;
                        hover_since = Instant::now();
                        redraw = true;
                    }
                }
                WindowEvent::PointerButton { button: 0x110, pressed: true } => {
                    kbd = false;
                    if let Some(l) = &layout {
                        match hit_test(l, pointer.0, pointer.1) {
                            Some(Hit::Cancel) => dialog.cancel(),
                            Some(Hit::Authenticate) => start_attempt(&mut dialog, &launcher, &rtx),
                            Some(Hit::Picker) => dialog.toggle_picker(),
                            Some(Hit::PickerRow(i)) => dialog.pick(i),
                            Some(Hit::Field) => {
                                dialog.picker_open = false;
                                if let Some(i) = dialog.focus_order().iter().position(|t| *t == FocusTarget::PasswordField) {
                                    dialog.focus_index = i;
                                }
                            }
                            None => dialog.picker_open = false,
                        }
                    }
                    redraw = true;
                }
                _ => {}
            }
        }
        if redraw && dialog.outcome().is_none() {
            let (w, h) = window.size();
            if w > 0 && h > 0 {
                if buf.size() != (w, h) {
                    buf.resize(w, h);
                }
                let l = compute(&fonts, &dialog, w, h);
                let now = Instant::now();
                let st = UiState {
                    hover,
                    hover_t: if theme.reduce_motion { 1.0 } else { (now.saturating_duration_since(hover_since).as_millis() as f32 / FAST_MS as f32).clamp(0.0, 1.0) },
                    kbd,
                    error_alpha: dialog.error_alpha(now, theme.reduce_motion),
                };
                draw_state(&mut buf, &theme, &mut fonts, &dialog, &l, &st);
                let popover = theme.token("popover").or_else(|| theme.token("raised")).unwrap_or(theme.panel);
                // BL5174: declare a frosted card region for the dialog panel so the compositor draws
                // material 4 (card glass) under it. The panel's background pixels are left transparent
                // by to_argb_sheet where the scrim is not drawn, letting the card material show through.
                // vibrancy_supported() guard retained for compositor capability tests;
                // the authentication card itself is opaque (no glass).
                if window.vibrancy_supported() {
                    let (px, py, pw, ph) = l.panel;
                    window.set_vibrancy(&[(px, py, pw as u32, ph as u32, sankasi_toolkit::vibrancy::MATERIAL_CARD)]);
                }
                let settled = to_argb_sheet(buf.pixels(), w, l.panel, popover, sheet_tint_alpha(theme.dark), SCRIM_ALPHA);
                let t = enter_progress(now.saturating_duration_since(dialog.opened), theme.reduce_motion);
                window.present(&enter_frame(&settled, w, h, l.panel, t));
                layout = Some(l);
            }
        }
    }
    let outcome = dialog.outcome().cloned().unwrap_or(Outcome::Cancelled);
    log::info!("request {} -> {:?}", cookie, outcome);
    let _ = reply.send(outcome);
}

fn start_attempt(dialog: &mut Dialog, launcher: &Arc<dyn HelperLauncher>, rtx: &std::sync::mpsc::Sender<AttemptResult>) {
    if let Some(s) = dialog.submit() {
        let launcher = launcher.clone();
        let cookie = dialog.request.cookie.clone();
        let tx = rtx.clone();
        std::thread::spawn(move || {
            let r = authenticate(launcher.as_ref(), &s.username, &cookie, &s.password);
            let _ = tx.send(r);
        });
    }
}

enum DialogWindow { Layer(LayerWindow), Toplevel(Window) }
impl DialogWindow {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        match LayerWindow::new("sankasi-polkit-agent") {
            Ok(w) => Ok(Self::Layer(w)),
            Err(e) => {
                log::warn!("layer-shell unavailable ({e}); using xdg_toplevel fallback");
                Ok(Self::Toplevel(Window::new(WindowConfig { title: "Sankasi Authentication".into(), width: 520, height: 360, app_id: "sankasi-polkit-agent".into(), ..Default::default() })?))
            }
        }
    }
    fn is_closed(&self) -> bool { match self { Self::Layer(w) => w.is_closed(), Self::Toplevel(w) => w.is_closed() } }
    fn wait_events(&mut self, timeout: i32) -> Vec<WindowEvent> { match self { Self::Layer(w) => w.wait_events(timeout), Self::Toplevel(w) => { let _ = timeout; w.wait_events() } } }
    fn size(&self) -> (u32, u32) { match self { Self::Layer(w) => w.size(), Self::Toplevel(w) => w.size() } }
    fn vibrancy_supported(&self) -> bool { matches!(self, Self::Layer(w) if w.vibrancy_supported()) }
    fn set_vibrancy(&mut self, regions: &[sankasi_toolkit::vibrancy::Region]) { if let Self::Layer(w) = self { w.set_vibrancy(regions); } }
    fn present(&mut self, pixels: &[u32]) { match self { Self::Layer(w) => w.present(pixels), Self::Toplevel(w) => w.present_argb(pixels) } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialog::{AuthRequest, Identity};
    use crate::helper::ScriptedHelper;

    fn dialog() -> Dialog {
        Dialog::new(AuthRequest {
            action_id: "org.freedesktop.packagekit.package-install".into(),
            message: "Authentication is required to install software on this computer".into(),
            icon_name: String::new(),
            cookie: "c".into(),
            identities: vec![Identity { uid: 1000, name: "robin".into() }],
        })
    }

    fn two_admins() -> Dialog {
        Dialog::new(AuthRequest {
            action_id: "org.freedesktop.packagekit.package-install".into(),
            message: "Authentication is required to install software on this computer".into(),
            icon_name: String::new(),
            cookie: "c".into(),
            identities: vec![Identity { uid: 1000, name: "robin".into() }, Identity { uid: 1001, name: "root".into() }],
        })
    }

    const W: u32 = 1280;
    const H: u32 = 800;

    fn render(d: &Dialog) -> (Renderer, Layout) {
        let theme = Theme::dark();
        let mut fonts = Fonts::new();
        let l = compute(&fonts, d, W, H);
        let mut b = Renderer::new(W, H);
        draw(&mut b, &theme, &mut fonts, d, &l);
        (b, l)
    }

    fn px(b: &Renderer, x: i32, y: i32) -> u32 {
        b.pixels()[(y as u32 * W + x as u32) as usize]
    }

    fn rgb(c: [u8; 3]) -> u32 {
        sankasi_toolkit::render::rgb_to_u32(c)
    }

    fn near(p: u32, c: [u8; 3], tol: i32) -> bool {
        let (r, g, b) = ((p >> 16) as i32 & 255, (p >> 8) as i32 & 255, p as i32 & 255);
        (r - c[0] as i32).abs() <= tol && (g - c[1] as i32).abs() <= tol && (b - c[2] as i32).abs() <= tol
    }

    fn ink(b: &Renderer, r: R, bg: [u8; 3]) -> usize {
        (r.1..r.1 + r.3).flat_map(|y| (r.0..r.0 + r.2).map(move |x| (x, y))).filter(|&(x, y)| px(b, x, y) != rgb(bg)).count()
    }

    /// 2.2 / 2.3: a 400 px sheet centred on the output with 24 px padding; the 48 px icon, 16 px from the action text; the field 36 px; the
    /// buttons 32 px high, right-aligned and 8 px apart, Cancel at least 80 px wide and Authenticate at least 100.
    #[test]
    #[serial_test::serial]
    fn the_sheet_is_400_wide_centred_and_laid_out_as_the_spec_says() {
        let (_, l) = render(&dialog());
        let (px_, py, pw, ph) = l.panel;
        assert_eq!(pw, 400);
        assert_eq!(px_, (W as i32 - 400) / 2, "horizontally centred");
        assert!((py * 2 + ph - H as i32).abs() <= 1, "vertically centred");
        assert_eq!((l.icon.2, l.icon.3), (48, 48));
        assert_eq!(l.icon.0, px_ + 24, "24 px padding");
        assert_eq!(l.title.0, l.icon.0 + 48 + 16, "the action text is 16 px right of the icon");
        assert!(!l.title_lines.is_empty() && l.action_line.0 == "org.freedesktop.packagekit.package-install");
        assert_eq!(l.field.3, 36, "the field is 36 px");
        assert!(l.field.1 >= l.icon.1 + 48 + 16, "16 px between sections");
        assert_eq!((l.cancel.3, l.ok.3), (32, 32));
        assert!(l.cancel.2 >= 80 && l.ok.2 >= 100);
        assert_eq!(l.ok.0 - (l.cancel.0 + l.cancel.2), 8, "8 px between the buttons");
        assert_eq!(l.ok.0 + l.ok.2, px_ + pw - 24, "right-aligned inside the padding");
        assert!(l.ok.1 >= l.field.1 + 36 + 8, "8 px above the buttons");
        assert!(l.who_label.is_some() && l.picker.is_none(), "one administrator: the name, no picker");
    }

    /// The sheet is the popover token with a rounded border, the rest is the scrim key; theme tokens only.
    #[test]
    #[serial_test::serial]
    fn the_sheet_is_drawn_in_theme_tokens_over_the_scrim_key() {
        let theme = Theme::dark();
        let (b, l) = render(&dialog());
        let popover = theme.token("popover").or_else(|| theme.token("raised")).unwrap_or(theme.panel);
        assert_eq!(px(&b, 5, 5), 0, "outside the sheet is the scrim key (black)");
        assert_eq!(px(&b, l.panel.0 + 30, l.ok.1 + 16), rgb(popover), "sheet fill beside the buttons");
        assert_eq!(px(&b, l.panel.0, l.panel.1), 0, "the 20 px corner shows the scrim");
        let border = theme.token("border").unwrap_or(theme.line);
        assert_eq!(px(&b, l.panel.0 + 200, l.panel.1), rgb(border), "1 px border at the top edge");
        assert!(ink(&b, l.icon, popover) > 200, "the icon well");
        assert!(ink(&b, (l.title.0, l.title.1, 280, 22), popover) > 40, "the action text");
    }

    /// The sheet is opaque; only the scrim remains translucent.
    #[test]
    #[serial_test::serial]
    fn the_sheet_is_translucent_and_the_scrim_deepens_around_it_in_the_argb_buffer() {
        let theme = Theme::dark();
        let (b, l) = render(&dialog());
        let popover = theme.token("popover").or_else(|| theme.token("raised")).unwrap_or(theme.panel);
        let argb = to_argb_sheet(b.pixels(), W, l.panel, popover, sheet_tint_alpha(true), SCRIM_ALPHA);
        let at = |x: i32, y: i32| argb[(y as u32 * W + x as u32) as usize];
        assert_eq!(sheet_tint_alpha(true), 255);
        assert_eq!(at(5, 5) >> 24, SCRIM_ALPHA as u32, "scrim alpha far from the sheet");
        assert_eq!(at(l.panel.0 + 30, l.ok.1 + 16) >> 24, 255, "the authentication sheet must be opaque");
        assert_eq!(at(l.panel.0 + 200, l.panel.1) >> 24, 255, "its border is opaque");
        assert_eq!(at(l.icon.0 + 20, l.icon.1 + 24) >> 24, 255, "ink is opaque");
        let near_edge = at(l.panel.0 + 200, l.panel.1 + l.panel.3 + 6) >> 24;
        assert!(near_edge > SCRIM_ALPHA as u32, "the shadow darkens the scrim just below the sheet: {near_edge}");
        assert_eq!(sheet_tint_alpha(false), 255, "light authentication sheet must be opaque");
    }

    /// 2.2: the sheet enters over `slow` 360 ms, scaling 0.96 to 1 and fading in; Reduce Motion: there at once.
    #[test]
    #[serial_test::serial]
    fn the_sheet_enters_over_360_ms_scaling_and_fading_and_reduce_motion_skips_it() {
        assert_eq!(enter_progress(Duration::from_millis(0), false), 0.0);
        assert!((enter_progress(Duration::from_millis(180), false) - 0.5).abs() < 0.01);
        assert_eq!(enter_progress(Duration::from_millis(360), false), 1.0);
        assert_eq!(enter_progress(Duration::from_millis(0), true), 1.0);
        let theme = Theme::dark();
        let (b, l) = render(&dialog());
        let popover = theme.token("popover").unwrap_or(theme.panel);
        let settled = to_argb_sheet(b.pixels(), W, l.panel, popover, 173, SCRIM_ALPHA);
        let at = |v: &[u32], x: i32, y: i32| v[(y as u32 * W + x as u32) as usize];
        assert_eq!(enter_frame(&settled, W, H, l.panel, 1.0), settled, "at 1 the frame is the settled one");
        let none = enter_frame(&settled, W, H, l.panel, 0.0);
        assert!(none.iter().all(|p| p >> 24 == 0), "nothing at 0");
        let half = enter_frame(&settled, W, H, l.panel, 0.5);
        let (cx, cy) = (l.panel.0 + 200, l.panel.1 + l.panel.3 / 2);
        let a_half = at(&half, cx, cy) >> 24;
        let a_full = at(&settled, cx, cy) >> 24;
        assert!(a_half < a_full && a_half > 0, "fading in: {a_half} of {a_full}");
        // scaling: just inside the settled left edge the half-way sheet has not reached yet (that pixel is still scrim)
        assert_ne!(at(&settled, l.panel.0 + 1, cy) & 0x00FF_FFFF, 0, "the settled sheet's border is there");
        assert_eq!(at(&half, l.panel.0, cy) & 0x00FF_FFFF, 0, "the half-way sheet is smaller: the edge pixel is still scrim");
    }

    /// 2.3.3: "Password" in the field until something is typed, then dots, never the text; the field has the focus ring when the dialog opens.
    #[test]
    #[serial_test::serial]
    fn the_field_shows_a_placeholder_then_dots_and_has_the_focus_ring() {
        let theme = Theme::dark();
        let popover = theme.token("popover").unwrap_or(theme.panel);
        let mut d = dialog();
        let (empty, l) = render(&d);
        let (fx, fy, fw, fh) = l.field;
        assert!(ink(&empty, (fx + 12, fy + 8, 90, fh - 16), popover) > 20, "the placeholder is written");
        d.type_text("abc");
        let (three, _) = render(&d);
        let fg = rgb(theme.fg);
        let dots = |b: &Renderer| (0..3).filter(|i| px(b, fx + 14 + i * 14 + 4, fy + fh / 2) == fg).count();
        assert_eq!(dots(&empty), 0);
        assert_eq!(dots(&three), 3);
        // the field has the focus ring while it has the keyboard, and not once Cancel has it
        // BL5228, BL9087: one 2 px stroke in the ring colour, 2 px inside the field's edge
        let colour = rgb(sankasi_toolkit::controls::focus_ring_color(&theme));
        let ring = |b: &Renderer| (fy + 2..fy + 4).flat_map(|y| (fx..fx + fw).map(move |x| (x, y))).filter(|&(x, y)| px(b, x, y) == colour).count();
        let mut elsewhere = dialog();
        elsewhere.tab_forward();
        let (off, _) = render(&elsewhere);
        assert!(ring(&empty) as i32 > 2 * (fw - 24), "the password field has the ring along its top: {} px", ring(&empty));
        assert_eq!(ring(&off), 0, "no ring without the keyboard");
    }

    /// 2.3.4: the error is caption danger text 4 px under the field, fading in over 140 ms, no shake; it stays while typing and goes at the next
    /// submission.
    #[test]
    #[serial_test::serial]
    fn an_error_fades_in_under_the_field_stays_while_typing_and_goes_at_the_next_submission() {
        let theme = Theme::dark();
        let popover = theme.token("popover").unwrap_or(theme.panel);
        let danger = theme.token("danger").unwrap_or([0xE8, 0x94, 0x94]);
        let mut d = dialog();
        d.type_text("x");
        let _ = d.submit();
        d.finish_attempt(AttemptResult::Failure("Authentication failure".into()));
        assert_eq!(d.error.as_deref(), Some("Incorrect password. Try again."));
        let fonts_l = |d: &Dialog| compute(&Fonts::new(), d, W, H);
        let l = fonts_l(&d);
        assert_eq!(l.status_y, l.field.1 + 36 + 4, "4 px under the field");
        let draw_with = |alpha: f32| {
            let mut fonts = Fonts::new();
            let mut b = Renderer::new(W, H);
            draw_state(&mut b, &theme, &mut fonts, &d, &l, &UiState { error_alpha: alpha, ..UiState::settled() });
            b
        };
        let has = |b: &Renderer, c: [u8; 3]| (l.panel.0 + 24..l.panel.0 + 300).any(|x| (l.status_y..l.status_y + 16).any(|y| near(px(b, x, y), c, 30)));
        assert!(has(&draw_with(1.0), danger), "danger text");
        assert!(!has(&draw_with(0.0), danger), "invisible at the start of the fade");
        assert!(draw_with(0.0).pixels()[0] == 0);
        let t0 = Instant::now();
        d.error_at = Some(t0);
        assert_eq!(d.error_alpha(t0, false), 0.0);
        assert!((d.error_alpha(t0 + Duration::from_millis(70), false) - 0.5).abs() < 0.01);
        assert_eq!(d.error_alpha(t0 + Duration::from_millis(140), false), 1.0);
        assert_eq!(d.error_alpha(t0, true), 1.0, "Reduce Motion: at once");
        d.type_text("y");
        assert!(d.error.is_some(), "typing does not clear it");
        let _ = d.submit();
        assert!(d.error.is_none(), "the next submission does");
        assert!(!has(&render(&dialog()).0, danger));
        let _ = popover;
    }

    /// Authenticate is the accent colour only when there is something to submit; Cancel is the ghost button (border, no fill).
    #[test]
    #[serial_test::serial]
    fn the_authenticate_button_is_accent_only_when_enabled() {
        let theme = Theme::dark();
        let accent = rgb(theme.accent);
        let mut d = dialog();
        let (b, l) = render(&d);
        let (ox, oy, _, _) = l.ok;
        assert_ne!(px(&b, ox + 4, oy + 16), accent, "disabled while empty");
        d.type_text("pw");
        assert_eq!(px(&render(&d).0, ox + 4, oy + 16), accent, "enabled with input");
        let _ = d.submit();
        assert_ne!(px(&render(&d).0, ox + 4, oy + 16), accent, "disabled while checking");
        let popover = theme.token("popover").unwrap_or(theme.panel);
        assert_eq!(px(&b, l.cancel.0 + 4, l.cancel.1 + 16), rgb(popover), "Cancel has no fill");
        let border = theme.token("border").unwrap_or(theme.line);
        assert_eq!(px(&b, l.cancel.0 + 40, l.cancel.1), rgb(border), "but a 1 px border");
    }

    /// 2.3.5: hover fills fade in over 140 ms (the hover token on Cancel, accent_hover on Authenticate).
    #[test]
    #[serial_test::serial]
    fn hovering_a_button_fills_it() {
        let theme = Theme::dark();
        let mut d = dialog();
        d.type_text("pw");
        let l = compute(&Fonts::new(), &d, W, H);
        let paint = |hover: Option<Hit>, t: f32| {
            let mut fonts = Fonts::new();
            let mut b = Renderer::new(W, H);
            draw_state(&mut b, &theme, &mut fonts, &d, &l, &UiState { hover, hover_t: t, ..UiState::settled() });
            b
        };
        let (rest, hov) = (paint(None, 1.0), paint(Some(Hit::Cancel), 1.0));
        let (cx, cy) = (l.cancel.0 + 4, l.cancel.1 + 16);
        assert_ne!(px(&rest, cx, cy), px(&hov, cx, cy), "Cancel takes the hover fill");
        assert_eq!(px(&paint(Some(Hit::Cancel), 0.0), cx, cy), px(&rest, cx, cy), "and starts from nothing");
        let (ox, oy) = (l.ok.0 + 4, l.ok.1 + 16);
        assert_ne!(px(&rest, ox, oy), px(&paint(Some(Hit::Authenticate), 1.0), ox, oy), "Authenticate brightens");
    }

    /// 2.3.2: two or more administrators: the dropdown picker (28 px trigger, 32 px rows, 20 px avatar) in place of the name; the focus order starts there.
    #[test]
    #[serial_test::serial]
    fn with_two_administrators_the_picker_replaces_the_name_and_opens_a_list_of_32_px_rows() {
        let mut d = two_admins();
        let l = compute(&Fonts::new(), &d, W, H);
        let t = l.picker.expect("a picker");
        assert_eq!(t.3, 28);
        assert!(l.who_label.is_none());
        assert!(l.picker_rows.is_empty(), "closed");
        assert_eq!(d.focus_order(), vec![FocusTarget::UserPicker, FocusTarget::PasswordField, FocusTarget::CancelButton, FocusTarget::AuthenticateButton]);
        assert_eq!(d.focus_target(), FocusTarget::PasswordField, "the password field is focused on open");
        d.toggle_picker();
        let l = compute(&Fonts::new(), &d, W, H);
        assert_eq!(l.picker_rows.len(), 2);
        assert!(l.picker_rows.iter().all(|r| r.3 == 32 && r.2 == t.2));
        assert_eq!(hit_test(&l, l.picker_rows[1].0 + 5, l.picker_rows[1].1 + 5), Some(Hit::PickerRow(1)));
        assert_eq!(hit_test(&l, t.0 + 5, t.1 + 5), Some(Hit::Picker));
        // choosing a row names that user in the submission and closes the list
        d.pick(1);
        assert!(!d.picker_open);
        d.type_text("pw");
        assert_eq!(d.submit().unwrap().username, "root");
        // the list is drawn: its rows hold the names (ink) and the chosen row is selected-filled
        let mut d = two_admins();
        d.toggle_picker();
        let (b, l) = render(&d);
        let popover = Theme::dark().token("popover").unwrap();
        for r in &l.picker_rows {
            assert!(ink(&b, *r, popover) > 60, "a row with an avatar and a name");
        }
    }

    #[test]
    #[serial_test::serial]
    fn tab_starts_at_the_picker_when_there_is_one_and_walks_the_four_targets() {
        let mut d = two_admins();
        let mut seen = vec![d.focus_target()];
        for _ in 0..4 {
            d.tab_forward();
            seen.push(d.focus_target());
        }
        use FocusTarget::*;
        assert_eq!(seen, [PasswordField, CancelButton, AuthenticateButton, UserPicker, PasswordField]);
        let mut one = dialog();
        assert_eq!(one.focus_order().len(), 3, "single administrator: no picker in the order");
        one.tab_backward();
        assert_eq!(one.focus_target(), AuthenticateButton);
    }

    /// 2.1: 30 s without an answer cancels with no authentication; an attempt in progress is allowed to finish.
    #[test]
    #[serial_test::serial]
    fn thirty_seconds_without_an_answer_cancels_the_dialog() {
        let mut d = dialog();
        let t0 = d.opened;
        assert!(!d.check_timeout(t0 + Duration::from_secs(29)));
        assert!(d.outcome().is_none());
        assert!(d.check_timeout(t0 + Duration::from_secs(30)));
        assert_eq!(d.outcome(), Some(&Outcome::Cancelled));
        let mut busy = dialog();
        busy.type_text("pw");
        let _ = busy.submit();
        assert!(!busy.check_timeout(busy.opened + Duration::from_secs(60)), "a running attempt is not cut off");
    }

    /// The whole dialog: the action string is on the sheet, and the right password authenticates through the helper.
    #[test]
    #[serial_test::serial]
    fn the_dialog_shows_the_action_and_authenticates_with_the_right_password() {
        let mut d = dialog();
        let l = compute(&Fonts::new(), &d, W, H);
        assert_eq!(l.title_lines.join(" "), "Authentication is required to install software on this computer");
        assert_eq!(l.action_line.0, "org.freedesktop.packagekit.package-install");
        d.type_text("right");
        let s = d.submit().expect("something to submit");
        let helper = ScriptedHelper { user: "robin".into(), accepts: "right".into() };
        let r = authenticate(&helper, &s.username, &d.request.cookie, &s.password);
        d.finish_attempt(r);
        assert_eq!(d.outcome(), Some(&Outcome::Authenticated));
    }

    #[test]
    #[serial_test::serial]
    fn buttons_are_hit_tested_where_they_are_drawn() {
        let (_, l) = render(&dialog());
        assert_eq!(hit_test(&l, l.cancel.0 + 5, l.cancel.1 + 5), Some(Hit::Cancel));
        assert_eq!(hit_test(&l, l.ok.0 + 5, l.ok.1 + 5), Some(Hit::Authenticate));
        assert_eq!(hit_test(&l, l.field.0 + 5, l.field.1 + 5), Some(Hit::Field));
        assert_eq!(hit_test(&l, 5, 5), None);
        assert_eq!(hit_test(&l, l.ok.0 - 1, l.ok.1 + 5), None, "gap between the buttons");
    }

    /// A long message wraps (three lines at most) beside the icon and the sheet grows, staying centred.
    #[test]
    #[serial_test::serial]
    fn long_messages_wrap_and_the_sheet_grows() {
        let fonts = Fonts::new();
        let mut d = dialog();
        d.request.message = "Authentication is required to change the system configuration of this computer because the requested action affects every user of the system".into();
        let short = compute(&fonts, &dialog(), W, H);
        let long = compute(&fonts, &d, W, H);
        assert!(long.title_lines.len() > short.title_lines.len() && long.title_lines.len() <= 3);
        assert!(long.panel.3 > short.panel.3);
        assert!((long.panel.1 * 2 + long.panel.3 - H as i32).abs() <= 1);
        for line in &long.title_lines {
            assert!(fonts.title.measure(line) <= (PANEL_W - 2 * PAD - ICON - HEAD_GAP) as f32 + 1.0, "{line}");
        }
    }

    #[test]
    #[serial_test::serial]
    fn bl1347_polkit_cancel_uses_selected_pixels() {
        for t in [Theme::dark(),Theme::light()] {
            let d=dialog();let mut fonts=Fonts::new();let l=compute(&fonts,&d,W,H);
            super::bl1347_support::exercise(if t.dark {"polkit-dark"} else {"polkit-light"},&t,l.cancel,(W,H),
                |b| draw(b,&t,&mut fonts,&d,&l));
        }
    }
}

#[cfg(test)]
#[path = "../../../tools/test-support/bl1347.rs"]
mod bl1347_support;

/// BL2179: HiDPI scaled rendering — the polkit dialog must stay centred with unchanged logical size at any
/// scale, while password dots and the action icon rasterise at physical resolution and no text is clipped.
#[cfg(test)]
mod bl2179_hidpi_tests {
    use super::*;
    use crate::dialog::{AuthRequest, Identity};

    fn dialog() -> Dialog {
        Dialog::new(AuthRequest {
            action_id: "org.freedesktop.packagekit.package-install".into(),
            message: "Authentication is required to install software on this computer".into(),
            icon_name: String::new(),
            cookie: "c".into(),
            identities: vec![Identity { uid: 1000, name: "robin".into() }],
        })
    }

    const W: u32 = 1280;
    const H: u32 = 800;

    /// Render the dialog at `scale` into a physically-sized buffer using scaled fonts, returning the buffer,
    /// layout (in logical coordinates) and the scale factor.
    fn render_scaled(scale: f32) -> (Renderer, Layout, f32) {
        let theme = Theme::dark();
        let mut fonts = Fonts::new_scaled(scale);
        let l = compute(&fonts, &dialog(), W, H);
        let mut b = Renderer::new_scaled_f(W, H, scale);
        draw(&mut b, &theme, &mut fonts, &dialog(), &l);
        (b, l, scale)
    }

    /// At every scale the card's logical width is PANEL_W and it is centred on the output.
    #[test]
    #[serial_test::serial]
    fn bl2179_dialog_stays_centred_with_unchanged_logical_size() {
        for scale in [1.0_f32, 1.5, 2.0] {
            let (_, l, s) = render_scaled(scale);
            assert_eq!(l.panel.2, PANEL_W, "logical width unchanged at {s}x");
            assert_eq!(l.panel.0, (W as i32 - PANEL_W) / 2, "horizontally centred at {s}x");
            assert!((l.panel.1 * 2 + l.panel.3 - H as i32).abs() <= 1, "vertically centred at {s}x");
        }
    }

    /// Password dots render at physical resolution: at 2x there are twice as many physical pixels per dot as
    /// at 1x, and the dot colour matches the foreground token.
    #[test]
    #[serial_test::serial]
    fn bl2179_password_dots_render_at_physical_resolution() {
        let theme = Theme::dark();
        let fg = sankasi_toolkit::render::rgb_to_u32(theme.fg);
        let mut d = dialog();
        d.type_text("abc");

        // Count physical pixels of the first dot at each scale.
        let dot_phys_pixels = |scale: f32| -> usize {
            let mut fonts = Fonts::new_scaled(scale);
            let l = compute(&fonts, &d, W, H);
            let mut b = Renderer::new_scaled_f(W, H, scale);
            draw(&mut b, &theme, &mut fonts, &d, &l);
            let (fx, fy, _, fh) = l.field;
            // First dot centre in logical coords: fx + 14 + 4, fy + fh/2
            let cx = (fx + 14 + 4) as f32 * scale;
            let cy = (fy + fh / 2) as f32 * scale;
            let dot_r = 4.0 * scale; // radius in physical pixels
            let (pw, _) = b.size_px();
            let mut count = 0usize;
            let y0 = (cy - dot_r - 1.0).max(0.0) as usize;
            let y1 = (cy + dot_r + 1.0).min(b.size_px().1 as f32) as usize;
            let x0 = (cx - dot_r - 1.0).max(0.0) as usize;
            let x1 = (cx + dot_r + 1.0).min(pw as f32) as usize;
            for y in y0..y1 {
                for x in x0..x1 {
                    if b.pixels()[y * pw as usize + x] == fg {
                        count += 1;
                    }
                }
            }
            count
        };

        let p1 = dot_phys_pixels(1.0);
        let p15 = dot_phys_pixels(1.5);
        let p2 = dot_phys_pixels(2.0);
        assert!(p1 > 0, "at least one dot pixel at 1x");
        // Physical pixel count grows with scale²: 1.5x should have ~2.25× pixels, 2x ~4×.
        assert!(p15 > p1, "1.5x has more physical dot pixels than 1x: {p15} > {p1}");
        assert!(p2 > p15, "2x has more physical dot pixels than 1.5x: {p2} > {p15}");
        // Allow rounding tolerance: ratio should be between 1.5 and 3.0 for 1.5x vs 1x.
        let ratio_15 = p15 as f64 / p1 as f64;
        assert!(ratio_15 > 1.5 && ratio_15 < 3.5, "1.5x/1x pixel ratio {ratio_15} out of range");
        let ratio_2 = p2 as f64 / p1 as f64;
        assert!(ratio_2 > 2.5 && ratio_2 < 5.5, "2x/1x pixel ratio {ratio_2} out of range");
    }

    /// The action icon well renders at physical resolution: its border and fill cover more physical pixels at
    /// higher scales.
    #[test]
    #[serial_test::serial]
    fn bl2179_action_icon_renders_at_physical_resolution() {
        let theme = Theme::dark();
        let icon_bg = theme.token("icon_bg").unwrap_or(theme.hover);
        let icon_rgb = sankasi_toolkit::render::rgb_to_u32(icon_bg);

        let icon_phys_pixels = |scale: f32| -> usize {
            let mut fonts = Fonts::new_scaled(scale);
            let d = dialog();
            let l = compute(&fonts, &d, W, H);
            let mut b = Renderer::new_scaled_f(W, H, scale);
            draw(&mut b, &theme, &mut fonts, &d, &l);
            let (ix, iy, iw, ih) = l.icon;
            let (pw, _) = b.size_px();
            let mut count = 0usize;
            let y0 = ((iy as f32 * scale).round()) as usize;
            let y1 = (((iy + ih) as f32 * scale).round()) as usize;
            let x0 = ((ix as f32 * scale).round()) as usize;
            let x1 = (((ix + iw) as f32 * scale).round()) as usize;
            for y in y0..y1.min(b.size_px().1 as usize) {
                for x in x0..x1.min(pw as usize) {
                    let p = b.pixels()[y * pw as usize + x];
                    if p != 0 && p != icon_rgb {
                        // icon well interior or padlock ink — any non-scrim, non-bg pixel counts
                        count += 1;
                    }
                }
            }
            count
        };

        let p1 = icon_phys_pixels(1.0);
        let p15 = icon_phys_pixels(1.5);
        let p2 = icon_phys_pixels(2.0);
        assert!(p1 > 0, "icon has physical pixels at 1x");
        assert!(p2 > p1, "2x icon has more physical pixels than 1x: {p2} > {p1}");
        assert!(p15 >= p1, "1.5x icon has at least as many pixels as 1x: {p15} >= {p1}");
    }

    /// No text is clipped at any scale: every desc line, the title, labels and button text fit within the
    /// card boundaries in logical pixels (the renderer maps them to physical pixels automatically).
    #[test]
    #[serial_test::serial]
    fn bl2179_no_text_clipped_at_any_scale() {
        for scale in [1.0_f32, 1.5, 2.0] {
            let theme = Theme::dark();
            let mut fonts = Fonts::new_scaled(scale);
            let d = dialog();
            let l = compute(&fonts, &d, W, H);
            let mut b = Renderer::new_scaled_f(W, H, scale);
            draw(&mut b, &theme, &mut fonts, &d, &l);
            let (px_, py, pw, ph) = l.panel;
            let card_right = px_ + pw;
            let card_bottom = py + ph;
            let inner_w = (pw - 2 * PAD) as f32;

            // Title must be within the card vertically.
            assert!(l.title.1 >= py && l.title.1 < card_bottom,
                "title y {} outside card [{}, {card_bottom}) at {scale}x", l.title.1, py);

            // Every action-text line must fit beside the icon (this is what `wrap` guarantees, verified here post-layout).
            for line in &l.title_lines {
                let measured = fonts.title.measure(line);
                assert!(measured <= inner_w - (ICON + HEAD_GAP) as f32 + 1.0,
                    "title line '{line}' measures {measured} too wide at {scale}x");
            }
            assert!(l.action_line.2 < card_bottom, "action id below card bottom at {scale}x");

            // Buttons must be within the card horizontally.
            assert!(l.ok.0 + l.ok.2 <= card_right, "OK button past card right at {scale}x");
            assert!(l.cancel.0 >= px_, "Cancel button past card left at {scale}x");

            // Field must be within the card.
            assert!(l.field.0 + l.field.2 <= card_right, "field past card right at {scale}x");

            // The physical buffer must be large enough for the scaled card.
            let (bpw, bph) = b.size_px();
            let phys_right = (card_right as f32 * scale).round() as u32;
            let phys_bottom = (card_bottom as f32 * scale).round() as u32;
            assert!(phys_right <= bpw, "card right {phys_right} exceeds buffer width {bpw} at {scale}x");
            assert!(phys_bottom <= bph, "card bottom {phys_bottom} exceeds buffer height {bph} at {scale}x");
        }
    }

    /// Structural layout invariants hold across scales: the panel width is always PANEL_W, the card is
    /// centred, buttons stay below the field, and Cancel is left of Authenticate. Scaled fonts change
    /// vertical spacing (line heights grow) but the horizontal structure and centering are preserved.
    #[test]
    #[serial_test::serial]
    fn bl2179_layout_structure_holds_across_scales() {
        for scale in [1.0_f32, 1.5, 2.0] {
            let (_, l, s) = render_scaled(scale);
            // Panel width is the fixed logical constant.
            assert_eq!(l.panel.2, PANEL_W, "panel width at {s}x");
            // Horizontally centred.
            assert_eq!(l.panel.0, (W as i32 - PANEL_W) / 2, "horizontal centering at {s}x");
            // Vertically centred (within 1 px rounding).
            assert!((l.panel.1 * 2 + l.panel.3 - H as i32).abs() <= 1, "vertical centering at {s}x");
            // Icon is at the top-left padding of the card.
            assert_eq!(l.icon.0, l.panel.0 + PAD, "icon x at {s}x");
            assert!(l.icon.1 >= l.panel.1 + PAD, "icon below the top padding at {s}x (centred beside the text)");
            // Field is below the description.
            assert!(l.field.1 > l.panel.1 + PAD, "field below card top at {s}x");
            // Buttons are below the field.
            assert!(l.ok.1 > l.field.1, "OK below field at {s}x");
            assert!(l.cancel.1 > l.field.1, "Cancel below field at {s}x");
            // Cancel is left of Authenticate with the correct gap.
            assert!(l.cancel.0 < l.ok.0, "Cancel left of OK at {s}x");
            assert_eq!(l.ok.0 - (l.cancel.0 + l.cancel.2), BTN_GAP, "button gap at {s}x");
            // Both buttons are right-aligned within the card padding.
            assert_eq!(l.ok.0 + l.ok.2, l.panel.0 + PANEL_W - PAD, "OK right-aligned at {s}x");
        }
    }
}

#[cfg(test)]
mod bl1354_typography_tests {
    use super::*;
    #[test]
    fn bl1354_polkit_roles_render_the_shared_specimen_pixels() {
        use sankasi_toolkit::typography::Role;
        let mut fonts=Fonts::new();
        for (font,role) in [(&mut fonts.title,Role::Title3),(&mut fonts.body,Role::Body),(&mut fonts.detail,Role::Caption),(&mut fonts.label,Role::Caption)] {
            let mut actual=Renderer::new(500,120);actual.clear([19,27,41]);
            let mut expected=Renderer::new(500,120);expected.clear([19,27,41]);
            sankasi_toolkit::text::draw_text_top(&mut actual,font,8,8,"Hgj0\nHgj0",[237,242,249]);
            sankasi_toolkit::text::draw_text_top(&mut expected,&mut FontCache::for_role(role),8,8,"Hgj0\nHgj0",[237,242,249]);
            assert!(actual.pixels()==expected.pixels(),"system dialog role {role:?} must match spec raster");
        }
    }
}

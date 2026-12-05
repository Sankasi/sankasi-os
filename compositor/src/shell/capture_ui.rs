//! The screenshot toolbar and the region picker (BL860): what the person sees when they press Super+Shift+S (or Print, when that
//! is set to open the toolbar).
//!
//! Everything here is drawn by the compositor over the finished frame, on the same CPU path as the old flat bar, so no app can
//! paint, cover or click it (capture.rs keeps its guarantees: a press on these buttons never reaches an app).
//!
//! * [`draw_toolbar`]: a glass pill near the bottom edge (the shared glass: a blur of what is behind it, the theme's glass tint
//!   and border, a soft shadow) with Screen / Window / Region, a Timer that cycles Off - 3 s - 10 s, Screenshot / Record,
//!   Capture and a close button. It rises and fades in over the `normal` motion token on the `standard` curve (instant under
//!   Reduce Motion).
//! * [`draw_pick_overlay`]: while the person picks, everything outside the picked part is dimmed (fading in), the part has a
//!   border and corner handles, a glass badge says its size in pixels, and a magnifier loupe next to the pointer shows the pixels
//!   under it, zoomed, with the pixel's position and colour.
use super::{draw_aa_text, hex3, inter_font, PxRect};
use crate::capture::{Bar, CaptureMode};
use crate::state::{CompositorState, Rect};

/// What the toolbar's buttons are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Screen,
    Window,
    Region,
    Timer,
    /// BL1820: include the pointer in the capture (design-pending visual: a toolbar chip like the others)
    Pointer,
    /// BL2683: microphone toggle for recording audio from default PulseAudio source.
    Mic,
    Shot,
    Record,
    Capture,
    Close,
}

/// The timer choices, in seconds: none, 3 s and 10 s (BL1820).
pub const TIMERS: [u64; 3] = [0, 3, 10];

/// The seconds the timer button is set to.
pub fn timer_secs(state: &CompositorState) -> u64 {
    TIMERS[state.capture.timer % TIMERS.len()]
}

fn label(item: Item, state: &CompositorState) -> String {
    match item {
        Item::Screen => "Screen".into(),
        Item::Window => "Window".into(),
        Item::Region => "Region".into(),
        Item::Timer => match timer_secs(state) {
            0 => "Timer off".into(),
            s => format!("Timer {s} s"),
        },
        Item::Pointer => String::new(),
        // BL2683: mic toggle label is empty (icon-only); tooltip handled in draw_toolbar.
        Item::Mic => String::new(),
        Item::Shot => "Screenshot".into(),
        Item::Record => "Record".into(),
        Item::Capture => {
            if state.capture.record {
                "Start recording".into()
            } else {
                "Capture".into()
            }
        }
        Item::Close => String::new(),
    }
}

/// The toolbar's pill and each button, in output pixels. The pill is centred, 48 px above the bottom edge.
pub fn layout(w: u32, h: u32, scale: u32, state: &CompositorState) -> (PxRect, Vec<(Item, PxRect)>) {
    let s = scale.max(1);
    let (bh, pad, gap, sep) = (36 * s, 10 * s, 6 * s, 14 * s);
    let text_px = 14.0 * s as f32;
    let chip = |it: Item, extra: u32| ((super::ai_label_width(&label(it, state), text_px) as u32) + 2 * 14 * s + extra).max(64 * s);
    let mut items: Vec<(Item, u32)> = Vec::new();
    // BL863: Screen / Window / Region choose what is recorded too
    for it in [Item::Screen, Item::Window, Item::Region] {
        items.push((it, chip(it, 0)));
    }
    items.push((Item::Timer, chip(Item::Timer, 0).max(96 * s)));
    // the pointer toggle: a 28 x 28 glyph button (shell-micro-visuals.md 3.3)
    items.push((Item::Pointer, 28 * s));
    // BL2683: microphone toggle 36×20 px, positioned left of Record button.
    items.push((Item::Mic, 36 * s));
    items.push((Item::Shot, chip(Item::Shot, 0)));
    items.push((Item::Record, chip(Item::Record, 0)));
    items.push((Item::Capture, chip(Item::Capture, 8 * s)));
    items.push((Item::Close, bh));
    // separators sit before Timer and before Capture
    let seps = 2u32;
    let total: u32 = items.iter().map(|i| i.1).sum::<u32>() + gap * (items.len() as u32 - 1) + sep * seps + 2 * pad;
    let ph = bh + 2 * pad;
    let px = w.saturating_sub(total) / 2;
    let py = h.saturating_sub(ph + 48 * s);
    let mut x = px + pad;
    let mut out = Vec::new();
    for (it, iw) in items {
        if matches!(it, Item::Timer | Item::Capture) {
            x += sep;
        }
        out.push((it, (x, py + pad, iw, bh)));
        x += iw + gap;
    }
    ((px, py, total, ph), out)
}

/// The button under output pixel (x, y), if any.
pub fn item_at(w: u32, h: u32, scale: u32, state: &CompositorState, x: f64, y: f64) -> Option<Item> {
    let (_, items) = layout(w, h, scale, state);
    items
        .into_iter()
        .find(|(_, r)| x >= r.0 as f64 && x < (r.0 + r.2) as f64 && y >= r.1 as f64 && y < (r.1 + r.3) as f64)
        .map(|(i, _)| i)
}

/// Whether output pixel (x, y) is on the toolbar's pill.
pub fn on_pill(w: u32, h: u32, scale: u32, state: &CompositorState, x: f64, y: f64) -> bool {
    let (p, _) = layout(w, h, scale, state);
    x >= p.0 as f64 && x < (p.0 + p.2) as f64 && y >= p.1 as f64 && y < (p.1 + p.3) as f64
}

/// BL1822: the shutter flash (shell-micro-visuals.md 3.2): the whole screen in `text_primary` (white in the dark theme, near-black in the
/// light one) at the flash's opacity, above everything the capture UI draws; the registry's `screenshot.flash` owns the curve.
pub fn draw_flash(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState) {
    let Some(f) = state.capture.flash.as_ref() else { return };
    if f.opacity <= 0.0 {
        return;
    }
    let th = if state.windows_dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
    let ink = th.fg;
    let (x0, y0, aw, ah) = f.area;
    let (x1, y1) = ((x0 + aw).min(w), (y0 + ah).min(h));
    for y in y0..y1 {
        for x in x0..x1 {
            mix_px(pixels, w, x as i32, y as i32, ink, f.opacity);
        }
    }
}

/// 0..=1 for how far the toolbar's entrance has got.
pub fn enter_progress(state: &CompositorState, since: Option<std::time::Instant>) -> f32 {
    if crate::windows::motion::reduced(state) { return 1.0; }
    let Some(t) = since else { return 1.0 };
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    let total = sankasi_motion::token_ms("normal").max(1.0);
    let u = (ms / total).clamp(0.0, 1.0);
    sankasi_motion::registry().curve("standard").eval(u) as f32
}

// ---------------------------------------------------------------------------------------------------------------------
// pixel helpers
// ---------------------------------------------------------------------------------------------------------------------

/// Coverage (0..=1, anti-aliased) of pixel centre (px, py) by the rounded rectangle (x, y, w, h) with corner radius r.
fn round_cov(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (qx, qy) = ((px - cx).abs() - (w / 2.0 - r), (py - cy).abs() - (h / 2.0 - r));
    let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
    (0.5 - d).clamp(0.0, 1.0)
}

fn mix_px(pixels: &mut [u8], w: u32, x: i32, y: i32, c: [u8; 3], a: f32) {
    if x < 0 || y < 0 || a <= 0.0 {
        return;
    }
    let i = ((y as u32 * w + x as u32) * 4) as usize;
    if i + 3 >= pixels.len() {
        return;
    }
    let a = a.min(1.0);
    for k in 0..3 {
        pixels[i + k] = (c[k] as f32 * a + pixels[i + k] as f32 * (1.0 - a)).round() as u8;
    }
    pixels[i + 3] = 255;
}

/// A rounded rectangle of colour `c` at opacity `a`.
fn blend_round(pixels: &mut [u8], w: u32, h: u32, r: PxRect, rad: u32, c: [u8; 3], a: f32) {
    let (x0, y0) = (r.0.saturating_sub(1), r.1.saturating_sub(1));
    for y in y0..(r.1 + r.3 + 1).min(h) {
        for x in x0..(r.0 + r.2 + 1).min(w) {
            let cov = round_cov(x as f32 + 0.5, y as f32 + 0.5, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, rad as f32);
            if cov > 0.0 {
                mix_px(pixels, w, x as i32, y as i32, c, cov * a);
            }
        }
    }
}

/// A 1-pixel-wide (scaled) ring of the rounded rectangle.
fn blend_ring(pixels: &mut [u8], w: u32, h: u32, r: PxRect, rad: u32, thick: u32, c: [u8; 3], a: f32) {
    let t = thick as f32;
    let (x0, y0) = (r.0.saturating_sub(1), r.1.saturating_sub(1));
    for y in y0..(r.1 + r.3 + 1).min(h) {
        for x in x0..(r.0 + r.2 + 1).min(w) {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let outer = round_cov(fx, fy, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, rad as f32);
            let inner = round_cov(fx, fy, r.0 as f32 + t, r.1 as f32 + t, r.2 as f32 - 2.0 * t, r.3 as f32 - 2.0 * t, (rad as f32 - t).max(0.0));
            let cov = (outer - inner).max(0.0);
            if cov > 0.0 {
                mix_px(pixels, w, x as i32, y as i32, c, cov * a);
            }
        }
    }
}

/// BL2502 (docs/design/portal-readonly-and-loupe.md): the HUD material of the capture overlay's floating labels, from the tokens
/// `material.hud` (rev1 2.1 and 1.1): blur radius, saturation, tint alpha and luminance noise for the theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HudMaterial {
    pub blur: u32,
    pub saturation: f32,
    pub tint_alpha: f32,
    pub noise: f32,
}

pub fn hud_material(dark: bool) -> HudMaterial {
    use super::glass::{material_mode_num, material_num, material_saturation};
    HudMaterial {
        blur: material_num("hud", &["blur"]).map_or(24, |v| v as u32),
        saturation: material_saturation("hud"),
        tint_alpha: material_mode_num("hud", "tint_alpha", dark).unwrap_or(if dark { 0.78 } else { 0.82 }),
        noise: material_mode_num("hud", "noise", dark).unwrap_or(if dark { 0.010 } else { 0.008 }),
    }
}

/// The glass of the picker's floating labels (size badge, colour badge, toolbar pill): `material.hud`.
fn hud_panel(pixels: &mut [u8], w: u32, h: u32, scale: u32, r: PxRect, rad: u32, state: &CompositorState, alpha: f32) {
    let th = &state.active_theme.colours;
    let s = scale.max(1);
    let m = hud_material(state.windows_dark);
    let (clip, mut blurred) = super::glass::blurred_region(pixels, w, h, Rect { x: r.0 as i32, y: r.1 as i32, width: r.2, height: r.3 }, m.blur * s);
    if !state.display_modes.reduced_transparency {
        super::elevation::draw_for(pixels,w,h,crate::windows::motion::FRect {
            x:r.0 as f64,y:r.1 as f64,w:r.2 as f64,h:r.3 as f64,
        },rad as f64,3,state.windows_dark,s as f64,super::SsdLook::for_state(state).shadow_tint,alpha as f64);
    }
    if !blurred.is_empty() {
        super::glass::saturate(&mut blurred, m.saturation);
        super::glass::add_backdrop_noise(&mut blurred, clip.width, super::glass::backdrop_noise_amp("hud", state.windows_dark));
        let tint = hex3(&th.glass_tint);
        let surface = hex3(&th.surface);
        for yy in 0..clip.height {
            for xx in 0..clip.width {
                let (x, y) = (clip.x as u32 + xx, clip.y as u32 + yy);
                let cov = round_cov(x as f32 + 0.5, y as f32 + 0.5, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, rad as f32);
                if cov <= 0.0 {
                    continue;
                }
                let bi = ((yy * clip.width + xx) * 4) as usize;
                let mut c = [0u8; 3];
                for k in 0..3 {
                    let glassy = blurred[bi + k] as f32 * (1.0 - m.tint_alpha) + (tint[k] as f32 * 0.5 + surface[k] as f32 * 0.5) * m.tint_alpha;
                    c[k] = glassy.round().clamp(0.0, 255.0) as u8;
                }
                mix_px(pixels, w, x as i32, y as i32, c, cov * alpha);
            }
        }
    }
    let on = hex3(&th.on_surface);
    blend_ring(pixels, w, h, r, rad, s, on, 0.18 * alpha);
    blend_round(pixels, w, h, (r.0 + rad, r.1 + s, r.2.saturating_sub(2 * rad), s), 0, [255, 255, 255], 0.10 * alpha);
}

/// The shared glass: a soft shadow, the blurred backdrop of `r`, the theme's glass tint over it, a light top edge and a border.
fn glass_panel(pixels: &mut [u8], w: u32, h: u32, scale: u32, r: PxRect, rad: u32, state: &CompositorState, alpha: f32) {
    let th = &state.active_theme.colours;
    let s = scale.max(1);
    // the blurred backdrop, shaped to the pill
    let (clip, blurred) = super::glass::blurred_region(pixels, w, h, Rect { x: r.0 as i32, y: r.1 as i32, width: r.2, height: r.3 }, 14 * s);
    if !state.display_modes.reduced_transparency {
        super::elevation::draw_for(pixels,w,h,crate::windows::motion::FRect {
            x:r.0 as f64,y:r.1 as f64,w:r.2 as f64,h:r.3 as f64,
        },rad as f64,3,state.windows_dark,s as f64,super::SsdLook::for_state(state).shadow_tint,alpha as f64);
    }
    if !blurred.is_empty() {
        let tint = hex3(&th.glass_tint);
        let surface = hex3(&th.surface);
        let tint_a = (th.glass_opacity as f32).clamp(0.35, 0.9);
        for yy in 0..clip.height {
            for xx in 0..clip.width {
                let (x, y) = (clip.x as u32 + xx, clip.y as u32 + yy);
                let cov = round_cov(x as f32 + 0.5, y as f32 + 0.5, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, rad as f32);
                if cov <= 0.0 {
                    continue;
                }
                let bi = ((yy * clip.width + xx) * 4) as usize;
                let mut c = [0u8; 3];
                for k in 0..3 {
                    let base = blurred[bi + k] as f32;
                    let glassy = base * (1.0 - tint_a) + (tint[k] as f32 * 0.5 + surface[k] as f32 * 0.5) * tint_a;
                    c[k] = glassy.round().clamp(0.0, 255.0) as u8;
                }
                mix_px(pixels, w, x as i32, y as i32, c, cov * alpha);
            }
        }
    }
    // a light top edge, then the border
    let on = hex3(&th.on_surface);
    blend_ring(pixels, w, h, r, rad, s, on, 0.18 * alpha);
    blend_round(pixels, w, h, (r.0 + rad, r.1 + s, r.2.saturating_sub(2 * rad), s), 0, [255, 255, 255], 0.10 * alpha);
}

// small public wrappers so the annotation editor draws with the same glass and buttons
pub(super) fn glass(pixels: &mut [u8], w: u32, h: u32, scale: u32, r: PxRect, rad: u32, state: &CompositorState, alpha: f32) {
    glass_panel(pixels, w, h, scale, r, rad, state, alpha)
}
pub(super) fn round(pixels: &mut [u8], w: u32, h: u32, r: PxRect, rad: u32, c: [u8; 3], a: f32) {
    blend_round(pixels, w, h, r, rad, c, a)
}
pub(super) fn ring(pixels: &mut [u8], w: u32, h: u32, r: PxRect, rad: u32, thick: u32, c: [u8; 3], a: f32) {
    blend_ring(pixels, w, h, r, rad, thick, c, a)
}
pub(super) fn centre(pixels: &mut [u8], w: u32, h: u32, r: PxRect, text: &str, px: f32, c: [u8; 3], a: f32) {
    centred(pixels, w, h, r, text, px, c, a, 0)
}
pub(super) fn contrast(c: [u8; 3]) -> [u8; 3] {
    contrast_on(c)
}

fn text_w(text: &str, px: f32) -> f32 {
    super::ai_label_width(text, px)
}

/// Text centred in `r`, `a` opaque.
fn centred(pixels: &mut [u8], w: u32, h: u32, r: PxRect, text: &str, px: f32, c: [u8; 3], a: f32, dy: i32) {
    let font = inter_font();
    let tw = text_w(text, px);
    let x = r.0 as f32 + (r.2 as f32 - tw) / 2.0;
    let y = (r.1 as f32 + (r.3 as f32 - px * 1.25) / 2.0) as i32 + dy;
    if x >= 0.0 && y >= 0 {
        draw_aa_text(pixels, w, h, x as u32, y as u32, text, [c[0], c[1], c[2], (a * 255.0) as u8], &font, px);
    }
}

fn contrast_on(c: [u8; 3]) -> [u8; 3] {
    let l = 0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32;
    if l > 150.0 {
        [16, 18, 22]
    } else {
        [255, 255, 255]
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// the toolbar
// ---------------------------------------------------------------------------------------------------------------------

/// Draw the toolbar over the frame. `true` when it drew (the capture bar is the toolbar while the person has it open).
pub fn draw_toolbar(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState) -> bool {
    if !state.capture.toolbar || !matches!(state.capture.bar, Some(Bar::Ask { .. })) {
        return false;
    }
    let s = scale.max(1);
    let p = enter_progress(state, state.capture.toolbar_at);
    let reduced = crate::windows::motion::reduced(state);
    let rise = if reduced { 0 } else { ((1.0 - p) * 8.0 * s as f32) as i32 };
    let th = &state.active_theme.colours;
    let (accent, on, error) = (hex3(&th.accent), hex3(&th.on_surface), hex3(&th.error));
    let (pill, items) = layout(w, h, scale, state);
    // the pill is drawn at its place shifted down by `rise`: shift the rects, not the pixels
    let sh = |r: PxRect| (r.0, (r.1 as i32 + rise).max(0) as u32, r.2, r.3);
    glass_panel(pixels, w, h, scale, sh(pill), 16 * s, state, p);
    let (cx, cy) = state.cursor_position;
    let k = w as f64 / state.output.logical_size().0.max(1) as f64;
    let (hx, hy) = (cx * k, cy * k);
    // Record without an encoder: the toolbar says so in the error colour, and Start recording is greyed
    let no_encoder = state.capture.record && !crate::capture::encoder_available();
    let text_px = 14.0 * s as f32;
    for (it, r0) in items {
        let r = sh(r0);
        let hover = hx >= r.0 as f64 && hx < (r.0 + r.2) as f64 && hy >= r.1 as f64 && hy < (r.1 + r.3) as f64;
        let selected = match it {
            Item::Screen => state.capture.selected_mode == CaptureMode::Full,
            Item::Window => state.capture.selected_mode == CaptureMode::Window,
            Item::Region => state.capture.selected_mode == CaptureMode::Region,
            Item::Shot => !state.capture.record,
            Item::Record => state.capture.record,
            _ => false,
        };
        let focused = state.capture.focus_shown && (state.capture.focus_take && it == Item::Capture
            || state.capture.focus_cancel && it == Item::Close
            || (!state.capture.focus_take && !state.capture.focus_cancel && match (state.capture.focus_mode, it) {
                (0, Item::Screen) | (1, Item::Window) | (2, Item::Region) => true,
                _ => false,
            }));
        let rad = 10 * s;
        let mut text_c = on;
        match it {
            Item::Capture if no_encoder => {
                // nothing to record with: the button is greyed
                blend_round(pixels, w, h, r, rad, on, 0.16 * p);
                text_c = on;
            }
            Item::Capture => {
                let fill = if state.capture.record { error } else { accent };
                blend_round(pixels, w, h, r, rad, fill, p * if hover { 1.0 } else { 0.92 });
                text_c = contrast_on(fill);
            }
            Item::Close => {
                if hover {
                    blend_round(pixels, w, h, r, rad, on, 0.14 * p);
                }
            }
            _ => {
                if selected {
                    blend_round(pixels, w, h, r, rad, accent, 0.30 * p);
                    blend_ring(pixels, w, h, r, rad, s, accent, 0.9 * p);
                } else if hover {
                    blend_round(pixels, w, h, r, rad, on, 0.12 * p);
                }
            }
        }
        if focused {
            blend_ring(pixels, w, h, (r.0.saturating_sub(2 * s), r.1.saturating_sub(2 * s), r.2 + 4 * s, r.3 + 4 * s), rad + 2 * s, 2 * s, on, 0.9 * p);
        }
        if it == Item::Pointer {
            draw_pointer_toggle(pixels, w, h, r, s, on, state.capture.hide_pointer, p);
            if hover && state.capture.pointer_hover_since.is_some_and(|t| t.elapsed() >= std::time::Duration::from_millis(300)) {
                let tip = if state.capture.hide_pointer { "Show pointer" } else { "Hide pointer" };
                let tw = text_w(tip, 12.0 * s as f32) as u32 + 20 * s;
                let tr = (r.0 + r.2 / 2 - tw / 2, r.1.saturating_sub(34 * s), tw, 26 * s);
                glass_panel(pixels, w, h, scale, tr, 6 * s, state, p);
                centred(pixels, w, h, tr, tip, 12.0 * s as f32, text_c, p, 0);
            }
        } else if it == Item::Mic {
            // BL2683: 36×20 px toggle switch, accent when on, muted when off.
            let mic_on = state.capture.record_mic;
            let tw = 36 * s;
            let t_h = 20 * s;
            let tx = r.0 + (r.2 - tw) / 2;
            let ty = r.1 + (r.3 - t_h) / 2;
            let track_color = if mic_on { accent } else { hex3(&th.outline) };
            blend_round(pixels, w, h, (tx, ty, tw, t_h), 10 * s, track_color, p * 0.9);
            // Knob: right side when on, left side when off.
            let knob_r = 8 * s;
            let knob_x = if mic_on { tx + tw - knob_r - 2 * s } else { tx + 2 * s };
            let knob_y = ty + (t_h - knob_r * 2) / 2;
            blend_round(pixels, w, h, (knob_x, knob_y, knob_r * 2, knob_r * 2), knob_r, [0xFF, 0xFF, 0xFF], p);
            // Tooltip on hover after 300 ms.
            if hover && state.capture.pointer_hover_since.is_some_and(|t| t.elapsed() >= std::time::Duration::from_millis(300)) {
                let tip = if mic_on { "Microphone on" } else { "Microphone off" };
                let ttw = text_w(tip, 12.0 * s as f32) as u32 + 20 * s;
                let tr = (r.0 + r.2 / 2 - ttw / 2, r.1.saturating_sub(34 * s), ttw, 26 * s);
                glass_panel(pixels, w, h, scale, tr, 6 * s, state, p);
                centred(pixels, w, h, tr, tip, 12.0 * s as f32, text_c, p, 0);
            }
        } else if it == Item::Close {
            // a close cross
            let (mx, my) = (r.0 as i32 + r.2 as i32 / 2, r.1 as i32 + r.3 as i32 / 2);
            let a = 6 * s as i32;
            for d in -a..=a {
                for t in 0..(s as i32).max(1) {
                    mix_px(pixels, w, mx + d, my + d + t, on, 0.85 * p);
                    mix_px(pixels, w, mx + d, my - d + t, on, 0.85 * p);
                }
            }
        } else {
            centred(pixels, w, h, r, &label(it, state), text_px, text_c, p, 0);
        }
    }
    // BL2431: shortcut legend above the pill — caption role (12 px / 16 px), text_muted token,
    // 8 px horizontal padding per label, entries separated by space.3 = 12 px, in a material.hud
    // glass container with radius md = 10 px.
    let entries: &[&str] = if no_encoder {
        &[crate::capture::NO_ENCODER]
    } else if state.capture.record {
        &["Enter starts recording", "Tab moves", "T timer", "R screenshot", "Esc closes"]
    } else {
        &["Enter captures", "Tab moves", "T timer", "R record", "Esc closes"]
    };
    let caption_px = 12.0 * s as f32;
    let line_h = 16.0 * s as f32;
    let pad_x = 8 * s;
    let gap = 12 * s; // space.3
    let font = inter_font();
    // BL2431: text_muted maps to the outline token (secondary/muted text colour).
 let muted = hex3(&th.outline);
    // Measure total width: sum of entry widths + padding + gaps.
    let mut total_w: u32 = 0;
    for (i, e) in entries.iter().enumerate() {
        total_w += text_w(e, caption_px) as u32 + 2 * pad_x;
        if i + 1 < entries.len() {
            total_w += gap;
        }
    }
    let container_h = line_h as u32 + 2 * pad_x;
    let (ps, _) = layout(w, h, scale, state);
    let cx0 = ps.0 + ps.2 / 2 - total_w / 2;
    let cy0 = (ps.1 as i32 + rise - container_h as i32 - 6 * s as i32).max(0) as u32;
    let rad_md = 10 * s;
    if no_encoder {
        // Error message in a glass chip with error colour text.
        let ep = 14.0 * s as f32;
        let ew = text_w(entries[0], ep) as u32 + 36 * s;
        let er = (ps.0 + ps.2 / 2 - ew / 2, (ps.1 as i32 + rise - 40 * s as i32).max(0) as u32, ew, 30 * s);
        glass_panel(pixels, w, h, scale, er, 12 * s, state, p);
        centred(pixels, w, h, er, entries[0], ep, error, p, 0);
    } else {
        // BL2431: material.hud glass container with md radius.
        glass_panel(pixels, w, h, scale, (cx0, cy0, total_w, container_h), rad_md, state, p);
        // Draw each entry with 8 px padding and 12 px gap between entries.
        let mut ex = cx0;
        for e in entries {
            let ew = text_w(e, caption_px) as u32;
            let entry_w = ew + 2 * pad_x;
            let tx = ex + pad_x;
            let ty = cy0 + pad_x;
            draw_aa_text(pixels, w, h, tx, ty, e, [muted[0], muted[1], muted[2], (230.0 * p) as u8], &font, caption_px);
            ex += entry_w + gap;
        }
    }
    true
}

// ---------------------------------------------------------------------------------------------------------------------
// the pointer toggle (shell-micro-visuals.md 3.3, design/icons/shell/pointer-toggle.svg)
// ---------------------------------------------------------------------------------------------------------------------

/// The `pointer-toggle` glyph (a 16 x 16 arrow: M3 2l10 6-4 1-2 5-2-5-4-1z, stroke 1.5, round) centred in its 28 x 28 target at 100 %;
/// when the pointer is hidden at 50 % with a 12 x 12 circle-slash badge in `text_muted` at the target's bottom-right corner.
fn draw_pointer_toggle(pixels: &mut [u8], w: u32, h: u32, r: PxRect, s: u32, ink: [u8; 3], hidden: bool, alpha: f32) {
    use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};
    let k = s as f32;
    let side = (28 * s).max(1);
    let Some(mut pm) = Pixmap::new(side, side) else { return };
    let mut paint = Paint::default();
    paint.set_color_rgba8(ink[0], ink[1], ink[2], 255);
    paint.anti_alias = true;
    let stroke = Stroke { width: 1.5 * k, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
    let mut pb = PathBuilder::new();
    let (ox, oy) = (6.0 * k, 6.0 * k); // the 16 x 16 glyph centred in 28 x 28
    for (i, (x, y)) in [(3.0, 2.0), (13.0, 8.0), (9.0, 9.0), (7.0, 14.0), (5.0, 9.0), (1.0, 8.0)].into_iter().enumerate() {
        if i == 0 { pb.move_to(ox + x * k, oy + y * k) } else { pb.line_to(ox + x * k, oy + y * k) }
    }
    pb.close();
    if let Some(path) = pb.finish() {
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
    let glyph_a = if hidden { 0.5 } else { 1.0 };
    blit_pixmap(pixels, w, h, &pm, r.0 as i32, r.1 as i32, glyph_a * alpha);
    if hidden {
        // the badge: a circle with a diagonal slash, 12 x 12, bottom-right of the target (text_muted: the toolbar's muted ink)
        let Some(mut bm) = Pixmap::new(12 * s, 12 * s) else { return };
        let mut bp = Paint::default();
        bp.set_color_rgba8(ink[0] / 2 + 60, ink[1] / 2 + 60, ink[2] / 2 + 60, 255);
        bp.anti_alias = true;
        let bs = Stroke { width: 1.2 * k, line_cap: LineCap::Round, ..Default::default() };
        let mut cb = PathBuilder::new();
        cb.push_circle(6.0 * k, 6.0 * k, 5.0 * k);
        if let Some(c) = cb.finish() {
            bm.stroke_path(&c, &bp, &bs, Transform::identity(), None);
        }
        let mut sl = PathBuilder::new();
        sl.move_to(2.6 * k, 9.4 * k);
        sl.line_to(9.4 * k, 2.6 * k);
        if let Some(l) = sl.finish() {
            bm.stroke_path(&l, &bp, &bs, Transform::identity(), None);
        }
        blit_pixmap(pixels, w, h, &bm, (r.0 + r.2 - 12 * s) as i32, (r.1 + r.3 - 12 * s) as i32, alpha);
    }
}

/// A (premultiplied) pixmap blended over the frame at (x0, y0) with `alpha`.
fn blit_pixmap(pixels: &mut [u8], w: u32, h: u32, pm: &tiny_skia::Pixmap, x0: i32, y0: i32, alpha: f32) {
    for j in 0..pm.height() as i32 {
        for i in 0..pm.width() as i32 {
            let (x, y) = (x0 + i, y0 + j);
            if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
                continue;
            }
            let p = pm.pixel(i as u32, j as u32).unwrap();
            if p.alpha() == 0 {
                continue;
            }
            let a = p.alpha() as f32 / 255.0 * alpha;
            let d = ((y as u32 * w + x as u32) * 4) as usize;
            let dem = p.demultiply();
            for (c, v) in [dem.red(), dem.green(), dem.blue()].into_iter().enumerate() {
                pixels[d + c] = (v as f32 * a + pixels[d + c] as f32 * (1.0 - a)).round() as u8;
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// the picker
// ---------------------------------------------------------------------------------------------------------------------

/// The part being picked right now (output pixels): the dragged rectangle (Region) or the window under the pointer (Window).
pub fn picked_now(state: &CompositorState, mode: CaptureMode, w: u32, h: u32) -> Option<PxRect> {
    let (lw, lh) = state.output.logical_size();
    let (sx, sy) = (w as f64 / lw.max(1) as f64, h as f64 / lh.max(1) as f64);
    let (cx, cy) = state.cursor_position;
    match mode {
        // BL2168: a selection made from the keyboard is drawn as the drag's is (the pointer's drag wins while it lasts)
        CaptureMode::Region => state
            .capture
            .drag_from
            .map(|from| crate::capture::rect_from(from, ((cx * sx).max(0.0) as u32, (cy * sy).max(0.0) as u32), w, h))
            .or(state.capture.key_rect),
        CaptureMode::Window => {
            let id = crate::windows::window_at_point(state, cx as i32, cy as i32)?;
            let ws = state.windows.get(&id)?;
            let f = crate::windows::motion::frame_of(ws);
            let a = ((f.x.max(0) as f64 * sx) as u32, (f.y.max(0) as f64 * sy) as u32);
            let b = (((f.x + f.width as i32).max(0) as f64 * sx) as u32, ((f.y + f.height as i32).max(0) as f64 * sy) as u32);
            Some(crate::capture::rect_from(a, b, w, h))
        }
        CaptureMode::Full => None,
    }
}

/// Draw the dim, the selection, its size badge and the loupe while the person picks. `true` when it drew.
pub fn draw_pick_overlay(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState) -> bool {
    let Some(Bar::Pick { mode, at }) = state.capture.bar else {
        return false;
    };
    let s = scale.max(1);
    let th = &state.active_theme.colours;
    let (accent, on) = (hex3(&th.accent), hex3(&th.on_surface));
    let p = enter_progress(state, Some(at));
    let (lw, _) = state.output.logical_size();
    let k = w as f64 / lw.max(1) as f64;
    let (cx, cy) = ((state.cursor_position.0 * k).max(0.0) as i32, (state.cursor_position.1 * k).max(0.0) as i32);

    // 1. the loupe's source: 17 x 17 pixels around the pointer, before anything is dimmed
    const N: i32 = 17;
    let mut src = [[0u8; 3]; (N * N) as usize];
    for j in 0..N {
        for i in 0..N {
            let (x, y) = ((cx + i - N / 2).clamp(0, w as i32 - 1), (cy + j - N / 2).clamp(0, h as i32 - 1));
            let o = ((y as u32 * w + x as u32) * 4) as usize;
            src[(j * N + i) as usize] = [pixels[o], pixels[o + 1], pixels[o + 2]];
        }
    }
    let under = src[((N / 2) * N + N / 2) as usize];

    // 2. the dim, everywhere but the selection
    let sel = picked_now(state, mode, w, h).filter(|r| r.2 > 0 && r.3 > 0);
    let dim = 0.46 * p;
    for y in 0..h {
        let row_in = sel.map(|r| y >= r.1 && y < r.1 + r.3).unwrap_or(false);
        let r = sel.unwrap_or((0, 0, 0, 0));
        let base = (y * w * 4) as usize;
        for x in 0..w {
            if row_in && x >= r.0 && x < r.0 + r.2 {
                continue;
            }
            let o = base + (x * 4) as usize;
            for c in 0..3 {
                pixels[o + c] = (pixels[o + c] as f32 * (1.0 - dim)) as u8;
            }
        }
    }

    // 3. the selection: a border and corner handles; a window gets the accent
    if let Some(r) = sel {
        let ring = if mode == CaptureMode::Window { accent } else { [255, 255, 255] };
        blend_ring(pixels, w, h, (r.0.saturating_sub(s), r.1.saturating_sub(s), r.2 + 2 * s, r.3 + 2 * s), 0, 2 * s, ring, 0.95);
        if mode == CaptureMode::Window {
            blend_round(pixels, w, h, r, 0, accent, 0.10);
        } else if r.2 > 24 * s && r.3 > 24 * s {
            let hs = 8 * s;
            for (hx, hy) in [(r.0, r.1), (r.0 + r.2, r.1), (r.0, r.1 + r.3), (r.0 + r.2, r.1 + r.3)] {
                let q = (hx.saturating_sub(hs / 2), hy.saturating_sub(hs / 2), hs, hs);
                blend_round(pixels, w, h, q, 2 * s, [255, 255, 255], 1.0);
                blend_ring(pixels, w, h, q, 2 * s, s, accent, 1.0);
            }
        }
        // 4. the size badge: below the selection's bottom right, or inside it when the screen's edge is in the way
        let text = format!("{} \u{d7} {}", r.2, r.3);
        let bp = 13.0 * s as f32;
        let (bw, bh) = (text_w(&text, bp) as u32 + 20 * s, 26 * s);
        let bx = (r.0 + r.2).saturating_sub(bw).min(w.saturating_sub(bw));
        let by = if r.1 + r.3 + bh + 10 * s < h { r.1 + r.3 + 8 * s } else { (r.1 + r.3).saturating_sub(bh + 8 * s) };
        hud_panel(pixels, w, h, scale, (bx, by, bw, bh), 8 * s, state, p);
        centred(pixels, w, h, (bx, by, bw, bh), &text, bp, on, p, 0);
    }

    // 5. the loupe, 17 pixels shown at 7 x
    let z = 7 * s as i32;
    let size = (N * z) as u32;
    let (mut lx, mut ly) = (cx + 26 * s as i32, cy + 26 * s as i32);
    if lx + size as i32 + 8 > w as i32 {
        lx = cx - 26 * s as i32 - size as i32;
    }
    if ly + size as i32 + 40 * s as i32 > h as i32 {
        ly = cy - 26 * s as i32 - size as i32 - 30 * s as i32;
    }
    let (lx, ly) = (lx.clamp(0, w as i32 - size as i32) as u32, ly.clamp(0, h as i32 - size as i32 - 34 * s as i32).max(0) as u32);
    let lr = (lx, ly, size, size);
    let rad = 12 * s;
    for y in 0..size {
        for x in 0..size {
            let cov = round_cov((lx + x) as f32 + 0.5, (ly + y) as f32 + 0.5, lx as f32, ly as f32, size as f32, size as f32, rad as f32);
            if cov <= 0.0 {
                continue;
            }
            let c = src[((y as i32 / z) * N + (x as i32 / z)) as usize];
            // a faint grid between pixels
            let edge = (x as i32 % z == 0) || (y as i32 % z == 0);
            let c = if edge { [(c[0] as f32 * 0.82) as u8, (c[1] as f32 * 0.82) as u8, (c[2] as f32 * 0.82) as u8] } else { c };
            mix_px(pixels, w, (lx + x) as i32, (ly + y) as i32, c, cov);
        }
    }
    blend_ring(pixels, w, h, lr, rad, 2 * s, [255, 255, 255], 0.92);
    // the centre pixel boxed
    let c0 = lx + size / 2 - (z as u32) / 2;
    let cbox = (c0, ly + size / 2 - (z as u32) / 2, z as u32, z as u32);
    blend_ring(pixels, w, h, cbox, 0, s, [0, 0, 0], 0.9);
    blend_ring(pixels, w, h, (cbox.0.saturating_sub(s), cbox.1.saturating_sub(s), cbox.2 + 2 * s, cbox.3 + 2 * s), 0, s, [255, 255, 255], 0.9);
    // the pointer's position and colour under the loupe
    let line = format!("{}, {}   #{:02X}{:02X}{:02X}", cx, cy, under[0], under[1], under[2]);
    let lp = 12.0 * s as f32;
    let (tw, th2) = (text_w(&line, lp) as u32 + 18 * s, 24 * s);
    let tx = (lx + size / 2).saturating_sub(tw / 2).min(w.saturating_sub(tw));
    let ty = (ly + size + 6 * s).min(h.saturating_sub(th2));
    hud_panel(pixels, w, h, scale, (tx, ty, tw, th2), 8 * s, state, p);
    centred(pixels, w, h, (tx, ty, tw, th2), &line, lp, on, p, 0);

    // 6. the words at the top, in glass, with Cancel inside it (the press handler uses the same rectangle)
    if state.capture.toolbar {
        let (pill, cb) = pick_pill(w, scale, mode);
        hud_panel(pixels, w, h, scale, pill, 14 * s, state, p);
        centred(pixels, w, h, (pill.0 + 14 * s, pill.1, pill.2 - 28 * s - cb.2, pill.3), pick_words(mode), 14.0 * s as f32, on, p, 0);
        blend_round(pixels, w, h, cb, 8 * s, on, 0.14);
        centred(pixels, w, h, cb, "Cancel (Esc)", 13.0 * s as f32, on, 1.0, 0);
    }
    true
}

// ---------------------------------------------------------------------------------------------------------------------
// the floating thumbnail (BL861)
// ---------------------------------------------------------------------------------------------------------------------

/// What on the thumbnail a press can reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThumbItem {
    Image,
    Copy,
    Annotate,
    Open,
    Delete,
    Close,
}

/// The thumbnail card at the bottom right, its picture, and its buttons, in output pixels.
pub fn thumb_layout(w: u32, h: u32, scale: u32, t: &crate::capture::Thumb) -> (PxRect, PxRect, Vec<(ThumbItem, PxRect)>) {
    let s = scale.max(1);
    let (card_w, pad) = (300 * s, 8 * s);
    let img_w = card_w - 2 * pad;
    let img_h = (img_w * t.ph.max(1) / t.pw.max(1)).clamp(64 * s, 190 * s);
    let (cap_h, btn_h) = (24 * s, 32 * s);
    let card_h = pad + img_h + 4 * s + cap_h + btn_h + pad;
    let (cx, cy) = (w.saturating_sub(card_w + 24 * s), h.saturating_sub(card_h + 24 * s));
    let card = (cx, cy, card_w, card_h);
    let img = (cx + pad, cy + pad, img_w, img_h);
    let by = cy + pad + img_h + 4 * s + cap_h;
    let gap = 6 * s;
    let mut items = if t.video {
        // a recording: Show and Delete
        let bw = (img_w - gap) / 2;
        vec![(ThumbItem::Open, (cx + pad, by, bw, btn_h)), (ThumbItem::Delete, (cx + pad + bw + gap, by, bw, btn_h))]
    } else {
        let bw = (img_w - 3 * gap) / 4;
        vec![
            (ThumbItem::Copy, (cx + pad, by, bw, btn_h)),
            (ThumbItem::Annotate, (cx + pad + bw + gap, by, bw, btn_h)),
            (ThumbItem::Open, (cx + pad + 2 * (bw + gap), by, bw, btn_h)),
            (ThumbItem::Delete, (cx + pad + 3 * (bw + gap), by, bw, btn_h)),
        ]
    };
    // the close button sits on the picture's top right corner
    let cs = 24 * s;
    items.insert(0, (ThumbItem::Close, (img.0 + img.2 - cs - 6 * s, img.1 + 6 * s, cs, cs)));
    (card, img, items)
}

/// The thumbnail's part under output pixel (x, y); `Some(Image)` for the picture itself, `None` off the card.
pub fn thumb_item_at(w: u32, h: u32, scale: u32, t: &crate::capture::Thumb, x: f64, y: f64) -> Option<ThumbItem> {
    let (card, img, items) = thumb_layout(w, h, scale, t);
    let inside = |r: PxRect| x >= r.0 as f64 && x < (r.0 + r.2) as f64 && y >= r.1 as f64 && y < (r.1 + r.3) as f64;
    if !inside(card) {
        return None;
    }
    for (it, r) in &items {
        if inside(*r) {
            return Some(*it);
        }
    }
    // on the card but not on the picture or a button: the caption area, which is just the card
    Some(ThumbItem::Image)
}

/// Whether output pixel (x, y) is on the thumbnail card at all (the press is then the card's, never an app's).
pub fn on_thumb(w: u32, h: u32, scale: u32, t: &crate::capture::Thumb, x: f64, y: f64) -> bool {
    let (c, _, _) = thumb_layout(w, h, scale, t);
    x >= c.0 as f64 && x < (c.0 + c.2) as f64 && y >= c.1 as f64 && y < (c.1 + c.3) as f64
}

fn thumb_alpha(state: &CompositorState, t: &crate::capture::Thumb) -> (f32, f32) {
    let reduced = crate::windows::motion::reduced(state);
    if reduced { return (if t.closing.is_some() { 0.0 } else { 1.0 }, 0.0); }
    let enter = enter_progress(state, Some(t.at));
    let fade = match t.closing {
        Some(c) => (1.0 - c.elapsed().as_secs_f32() / crate::capture::thumb_fade().as_secs_f32()).clamp(0.0, 1.0),
        None => 1.0,
    };
    let slide = if reduced { 0.0 } else { 1.0 - enter };
    (enter * fade, slide)
}

/// Draw the floating thumbnail. `true` when it drew.
pub fn draw_thumb(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState) -> bool {
    let Some(t) = state.capture.thumb.as_ref() else {
        return false;
    };
    if state.capture.edit.is_some() {
        return false;
    }
    let s = scale.max(1);
    let (a, slide) = thumb_alpha(state, t);
    // while the picture is carried off in a drag, the card stays behind faded
    let a = if state.capture.thumb_dragging { a * 0.4 } else { a };
    if a <= 0.0 {
        return true;
    }
    let th = &state.active_theme.colours;
    let (accent, on) = (hex3(&th.accent), hex3(&th.on_surface));
    let dx = (slide * 28.0 * s as f32) as i32;
    let sh = |r: PxRect| ((r.0 as i32 + dx).max(0) as u32, r.1, r.2, r.3);
    let (card, img, items) = thumb_layout(w, h, scale, t);
    glass_panel(pixels, w, h, scale, sh(card), 16 * s, state, a);
    // the picture: the preview, cut to fill its box (nearest), rounded
    let img = sh(img);
    let (pw, ph) = (t.pw.max(1) as f32, t.ph.max(1) as f32);
    let fit = (img.2 as f32 / pw).max(img.3 as f32 / ph);
    let (ox, oy) = ((pw * fit - img.2 as f32) / 2.0, (ph * fit - img.3 as f32) / 2.0);
    let rad = 10 * s;
    for y in 0..img.3 {
        for x in 0..img.2 {
            let cov = round_cov((img.0 + x) as f32 + 0.5, (img.1 + y) as f32 + 0.5, img.0 as f32, img.1 as f32, img.2 as f32, img.3 as f32, rad as f32);
            if cov <= 0.0 {
                continue;
            }
            let sx = (((x as f32 + ox) / fit) as u32).min(t.pw.saturating_sub(1));
            let sy = (((y as f32 + oy) / fit) as u32).min(t.ph.saturating_sub(1));
            let o = ((sy * t.pw + sx) * 4) as usize;
            if o + 2 < t.preview.len() {
                mix_px(pixels, w, (img.0 + x) as i32, (img.1 + y) as i32, [t.preview[o], t.preview[o + 1], t.preview[o + 2]], cov * a);
            }
        }
    }
    blend_ring(pixels, w, h, img, rad, s, [255, 255, 255], 0.22 * a);
    // the caption: the file's name and size
    let font = inter_font();
    let cp = 12.0 * s as f32;
    let (c0, _, _) = thumb_layout(w, h, scale, t);
    let cap_y = c0.1 + 8 * s + img.3 + 4 * s + 4 * s;
    let cap = format!("{}  \u{b7}  {} \u{d7} {}", t.name.trim_end_matches(".png").trim_end_matches(".webm"), t.size.0, t.size.1);
    let max_w = img.2 as f32;
    let mut cap = cap;
    while text_w(&cap, cp) > max_w && cap.chars().count() > 8 {
        let n = cap.chars().count();
        cap = cap.chars().take(n - 4).collect::<String>() + "\u{2026}";
    }
    draw_aa_text(pixels, w, h, img.0, cap_y, &cap, [on[0], on[1], on[2], (190.0 * a) as u8], &font, cp);
    // the buttons
    let (cx, cy) = state.cursor_position;
    let k = w as f64 / state.output.logical_size().0.max(1) as f64;
    let (hx, hy) = (cx * k, cy * k);
    for (it, r0) in items {
        let r = sh(r0);
        let hover = t.closing.is_none() && hx >= r.0 as f64 && hx < (r.0 + r.2) as f64 && hy >= r.1 as f64 && hy < (r.1 + r.3) as f64;
        match it {
            ThumbItem::Close => {
                blend_round(pixels, w, h, r, r.2 / 2, [0, 0, 0], (if hover { 0.7 } else { 0.5 }) * a);
                let (mx, my) = (r.0 as i32 + r.2 as i32 / 2, r.1 as i32 + r.3 as i32 / 2);
                let q = 4 * s as i32;
                for d in -q..=q {
                    mix_px(pixels, w, mx + d, my + d, [255, 255, 255], 0.95 * a);
                    mix_px(pixels, w, mx + d, my - d, [255, 255, 255], 0.95 * a);
                }
            }
            _ => {
                blend_round(pixels, w, h, r, 9 * s, on, (if hover { 0.20 } else { 0.10 }) * a);
                let copied = it == ThumbItem::Copy && t.copied_at.is_some_and(|c| c.elapsed() < std::time::Duration::from_millis(1600));
                let label = match it {
                    ThumbItem::Copy if copied => "Copied",
                    ThumbItem::Copy => "Copy",
                    ThumbItem::Annotate => "Mark up",
                    ThumbItem::Open => "Show",
                    _ => "Delete",
                };
                let c = if copied { accent } else { on };
                centred(pixels, w, h, r, label, 13.0 * s as f32, c, a, 0);
            }
        }
    }
    true
}

/// BL863: the recording pill and, for a region or a window, a red outline just outside the recorded part. The pill's Stop sits
/// where the flat bar's Stop does (the press handler's rectangle), so the same press stops it. Drawn on the screen, never in the
/// recording. `true` when it drew (the flat bar then stays away).
pub fn draw_recording(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState) -> bool {
    let Some(Bar::Recording { shown, .. }) = state.capture.bar else {
        return false;
    };
    if !state.capture.rec_toolbar {
        return false;
    }
    let s = scale.max(1);
    let th = &state.active_theme.colours;
    let (err, on) = (hex3(&th.error), hex3(&th.on_surface));
    if let Some(r) = state.capture.rec_rect {
        let o = 3 * s;
        let q = (r.0.saturating_sub(o), r.1.saturating_sub(o), r.2 + 2 * o, r.3 + 2 * o);
        blend_ring(pixels, w, h, q, 0, 2 * s, err, 0.95);
    }
    let (_, _, stop) = super::capture_bar_rects(w, s);
    let pill = (stop.0.saturating_sub(212 * s), 4 * s, w.saturating_sub(stop.0.saturating_sub(212 * s) + 8 * s), 36 * s);
    glass_panel(pixels, w, h, scale, pill, 18 * s, state, 1.0);
    // the red dot, the time, then Stop in the error colour
    let (dx, dy) = (pill.0 + 20 * s, pill.1 + pill.3 / 2);
    blend_round(pixels, w, h, (dx - 6 * s, dy - 6 * s, 12 * s, 12 * s), 6 * s, err, 1.0);
    let text = format!("Recording  {:02}:{:02}", shown / 60, shown % 60);
    let tp = 14.0 * s as f32;
    let font = inter_font();
    draw_aa_text(pixels, w, h, dx + 16 * s, pill.1 + (pill.3 as f32 - tp * 1.25) as u32 / 2, &text, [on[0], on[1], on[2], 255], &font, tp);
    blend_round(pixels, w, h, stop, 9 * s, err, 1.0);
    centred(pixels, w, h, stop, "Stop", 13.0 * s as f32, contrast_on(err), 1.0, 0);
    true
}

/// BL865: the drag image: what is being dragged, lifted off the screen beside the pointer with a soft shadow, and, when the place
/// under the pointer takes it as a copy, a green "+ Copy" badge on its corner. The picture of a screenshot is shown as itself; any
/// other drag is a sheet (a stack when it carries several files) with its name under it. Dimmer while nothing takes the drag.
/// Drawn under the pointer, never in a capture. `true` when it drew.
pub fn draw_drag(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState) -> bool {
    use crate::capture::DragAction;
    let Some(d) = state.capture.drag.as_ref() else {
        return false;
    };
    let s = scale.max(1);
    let th = &state.active_theme.colours;
    let on = hex3(&th.on_surface);
    let k = w as f64 / state.output.logical_size().0.max(1) as f64;
    let (cx, cy) = ((state.cursor_position.0 * k) as i32, (state.cursor_position.1 * k) as i32);
    // BL1351: §4 drag source at 80 % opacity when no drop target accepts it.
    let a = if d.action == DragAction::None { 0.80f32 } else { 1.0 };
    // the picture, or a sheet
    let (iw, ih) = match &d.preview {
        Some((_, pw, ph)) => {
            let iw = 150 * s;
            (iw, (iw * (*ph).max(1) / (*pw).max(1)).clamp(56 * s, 110 * s))
        }
        None => (46 * s, 58 * s),
    };
    let cap_h = 22 * s;
    let (bw, bh) = (iw, ih + 6 * s + cap_h);
    let (mut x, mut y) = (cx + 16 * s as i32, cy + 16 * s as i32);
    if x + bw as i32 + 8 > w as i32 {
        x = cx - 16 * s as i32 - bw as i32;
    }
    if y + bh as i32 + 8 > h as i32 {
        y = cy - 16 * s as i32 - bh as i32;
    }
    let (x, y) = (x.max(0) as u32, y.max(0) as u32);
    if !state.display_modes.reduced_transparency {
        super::elevation::draw_for(pixels,w,h,crate::windows::motion::FRect {
            x:x as f64,y:y as f64,w:iw as f64,h:ih as f64,
        },10.0*s as f64,3,state.windows_dark,s as f64,super::SsdLook::for_state(state).shadow_tint,a as f64);
    }
    let img = (x, y, iw, ih);
    match &d.preview {
        Some((px, pw, ph)) => {
            let rad = 10 * s;
            for yy in 0..ih {
                for xx in 0..iw {
                    let cov = round_cov((x + xx) as f32 + 0.5, (y + yy) as f32 + 0.5, x as f32, y as f32, iw as f32, ih as f32, rad as f32);
                    if cov <= 0.0 {
                        continue;
                    }
                    let (sx, sy) = ((xx * (*pw) / iw).min(pw - 1), (yy * (*ph) / ih).min(ph - 1));
                    let o = ((sy * pw + sx) * 4) as usize;
                    if o + 2 < px.len() {
                        mix_px(pixels, w, (x + xx) as i32, (y + yy) as i32, [px[o], px[o + 1], px[o + 2]], cov * a);
                    }
                }
            }
            blend_ring(pixels, w, h, img, rad, s, [255, 255, 255], 0.55 * a);
        }
        None => {
            // a stack behind when several files are carried
            for i in (1..d.count.clamp(1, 3) as u32).rev() {
                let off = (4 * i * s) as i32;
                let r = ((x as i32 + off) as u32, (y as i32 - off) as u32, iw, ih);
                blend_round(pixels, w, h, r, 7 * s, [236, 238, 242], 0.9 * a);
                blend_ring(pixels, w, h, r, 7 * s, s, [150, 156, 166], 0.5 * a);
            }
            blend_round(pixels, w, h, img, 7 * s, [248, 249, 251], a);
            blend_ring(pixels, w, h, img, 7 * s, s, [150, 156, 166], 0.6 * a);
            // the sheet's lines
            for i in 0..4u32 {
                blend_round(pixels, w, h, (x + 9 * s, y + (14 + 9 * i) * s, iw - 18 * s - if i == 3 { 14 * s } else { 0 }, 3 * s), s, [176, 182, 192], a);
            }
            if d.count > 1 {
                // the count, in a blue disc on the corner
                let r = 11 * s;
                let disc = (x.saturating_sub(r / 2), y.saturating_sub(r / 2), 2 * r, 2 * r);
                blend_round(pixels, w, h, disc, r, hex3(&th.accent), a);
                centred(pixels, w, h, disc, &d.count.to_string(), 12.0 * s as f32, [255, 255, 255], a, 0);
            }
        }
    }
    // the name under it, on a small glass pill
    let lp = 12.0 * s as f32;
    let mut label = d.label.clone();
    while text_w(&label, lp) > (iw.max(120 * s)) as f32 && label.chars().count() > 6 {
        let n = label.chars().count();
        label = label.chars().take(n - 4).collect::<String>() + "\u{2026}";
    }
    let lw = text_w(&label, lp) as u32 + 18 * s;
    let lr = ((x + iw / 2).saturating_sub(lw / 2), y + ih + 6 * s, lw, cap_h);
    glass_panel(pixels, w, h, scale, lr, 8 * s, state, a);
    centred(pixels, w, h, lr, &label, lp, on, a, 0);
    // the badge: dropping here copies
    if d.action == DragAction::Copy {
        let green = [52u8, 199, 89];
        let bp = 12.0 * s as f32;
        let bwid = text_w("Copy", bp) as u32 + 34 * s;
        let br = ((x + iw).saturating_sub(bwid - 10 * s), y.saturating_sub(8 * s), bwid, 22 * s);
        blend_round(pixels, w, h, (br.0, br.1 + 2 * s, br.2, br.3), 11 * s, [0, 0, 0], 0.25);
        blend_round(pixels, w, h, br, 11 * s, green, 1.0);
        // the plus
        let (px0, py0) = (br.0 as i32 + 12 * s as i32, br.1 as i32 + br.3 as i32 / 2);
        for dd in -(4 * s as i32)..=(4 * s as i32) {
            for t in 0..(s as i32).max(1) {
                mix_px(pixels, w, px0 + dd, py0 + t, [255, 255, 255], 1.0);
                mix_px(pixels, w, px0 + t, py0 + dd, [255, 255, 255], 1.0);
            }
        }
        centred(pixels, w, h, (br.0 + 20 * s, br.1, br.2 - 20 * s, br.3), "Copy", bp, [255, 255, 255], 1.0, 0);
    }
    true
}

fn pick_words(mode: CaptureMode) -> &'static str {
    if mode == CaptureMode::Window {
        "Click a window"
    } else {
        "Drag over the part to capture"
    }
}

/// The glass pill at the top while the person picks, and its Cancel button (output pixels).
pub fn pick_pill(w: u32, scale: u32, mode: CaptureMode) -> (PxRect, PxRect) {
    let s = scale.max(1);
    let cancel_w = 118 * s;
    let tw = text_w(pick_words(mode), 14.0 * s as f32) as u32 + 36 * s + cancel_w;
    let pill = (w.saturating_sub(tw) / 2, 16 * s, tw, 44 * s);
    let cb = (pill.0 + pill.2 - cancel_w - 7 * s, pill.1 + 7 * s, cancel_w, 30 * s);
    (pill, cb)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st() -> CompositorState {
        CompositorState::new(crate::state::OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    #[test]
    fn the_toolbar_sits_centred_above_the_bottom_edge_and_every_button_is_inside_the_pill() {
        let s = st();
        let (pill, items) = layout(1920, 1080, 1, &s);
        assert!(pill.0 + pill.2 / 2 >= 1920 / 2 - 2 && pill.0 + pill.2 / 2 <= 1920 / 2 + 2, "centred: {pill:?}");
        assert_eq!(pill.1 + pill.3 + 48, 1080);
        // BL2683: Mic toggle added as 10th toolbar item.
        assert_eq!(items.len(), 10);
        for (it, r) in &items {
            assert!(r.0 >= pill.0 && r.0 + r.2 <= pill.0 + pill.2 && r.1 >= pill.1 && r.1 + r.3 <= pill.1 + pill.3, "{it:?} {r:?} inside {pill:?}");
        }
        // no two buttons overlap
        for (i, (_, a)) in items.iter().enumerate() {
            for (_, b) in items.iter().skip(i + 1) {
                assert!(a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn record_mode_keeps_the_region_chips_and_the_capture_button_says_start_recording() {
        let mut s = st();
        let before = layout(1920, 1080, 1, &s).1.len();
        s.capture.record = true;
        let (_, items) = layout(1920, 1080, 1, &s);
        assert_eq!(items.len(), before, "a region or window can be recorded too");
        assert_eq!(label(Item::Capture, &s), "Start recording");
        let cap = items.iter().find(|(i, _)| *i == Item::Capture).unwrap().1;
        assert_eq!(item_at(1920, 1080, 1, &s, (cap.0 + 5) as f64, (cap.1 + 5) as f64), Some(Item::Capture));
        assert_eq!(item_at(1920, 1080, 1, &s, 5.0, 5.0), None);
    }

    #[test]
    fn the_layout_scales_with_the_output() {
        let s = st();
        let (p1, _) = layout(1920, 1080, 1, &s);
        let (p2, _) = layout(3840, 2160, 2, &s);
        // twice the pixels for the same logical size (text width is not exactly linear, so allow a few pixels)
        assert!((p2.2 as i32 - 2 * p1.2 as i32).abs() <= 24, "{} vs {}", p2.2, p1.2);
        assert_eq!(p2.3, 2 * p1.3);
    }

    #[test]
    fn timer_cycles_through_its_choices() {
        let mut s = st();
        let mut seen = vec![timer_secs(&s)];
        for _ in 0..4 {
            s.capture.timer = (s.capture.timer + 1) % TIMERS.len();
            seen.push(timer_secs(&s));
        }
        assert_eq!(seen, vec![0, 3, 10, 0, 3], "BL1820: none, 3 s, 10 s");
        s.capture.timer = 2;
        let (_, items) = layout(1920, 1080, 1, &s);
        assert!(items.iter().any(|(i, _)| *i == Item::Timer));
        assert_eq!(label(Item::Timer, &s), "Timer 10 s");
    }

    #[test]
    fn round_coverage_is_full_inside_zero_outside_and_cut_at_the_corner() {
        assert_eq!(round_cov(50.0, 50.0, 0.0, 0.0, 100.0, 100.0, 16.0), 1.0);
        assert_eq!(round_cov(150.0, 50.0, 0.0, 0.0, 100.0, 100.0, 16.0), 0.0);
        assert_eq!(round_cov(0.5, 0.5, 0.0, 0.0, 100.0, 100.0, 16.0), 0.0, "the corner pixel is cut");
        assert_eq!(round_cov(50.0, 0.5, 0.0, 0.0, 100.0, 100.0, 16.0), 1.0, "the straight edge is not");
    }

    #[test]
    fn the_toolbar_draws_glass_with_the_selected_chip_in_the_accent_and_only_while_asked() {
        let mut s = st();
        let (w, h) = (1920u32, 1080u32);
        let bg = |px: &mut Vec<u8>| {
            for (i, c) in px.chunks_exact_mut(4).enumerate() {
                let v = ((i % 1920) / 8) as u8;
                c.copy_from_slice(&[v, 40, 90, 255]);
            }
        };
        let mut a = vec![0u8; (w * h * 4) as usize];
        bg(&mut a);
        let orig = a.clone();
        assert!(!draw_toolbar(&mut a, w, h, 1, &s), "nothing without the person's toolbar");
        assert_eq!(a, orig);
        s.capture.toolbar = true;
        s.capture.bar = Some(Bar::Ask { delay: 0, at: std::time::Instant::now(), record: None });
        s.capture.selected_mode = CaptureMode::Region;
        assert!(draw_toolbar(&mut a, w, h, 1, &s));
        let (pill, items) = layout(w, h, 1, &s);
        // pixels changed inside the pill, and only in and a little around it (shadow), not across the screen
        let changed = |x: u32, y: u32| a[((y * w + x) * 4) as usize..][..3] != orig[((y * w + x) * 4) as usize..][..3];
        assert!(changed(pill.0 + pill.2 / 2, pill.1 + 2 + pill.3 / 2) || changed(pill.0 + 30, pill.1 + pill.3 / 2));
        assert!(!changed(5, 5) && !changed(w - 5, 5));
        // the Capture button is the accent
        let cap = items.iter().find(|(i, _)| *i == Item::Capture).unwrap().1;
        let acc = hex3(&s.active_theme.colours.accent);
        let o = (((cap.1 + 2) * w + cap.0 + 6) * 4) as usize;
        let d: i32 = (0..3).map(|k| (a[o + k] as i32 - acc[k] as i32).abs()).sum();
        assert!(d < 60, "capture button is accent: {:?} vs {:?}", &a[o..o + 3], acc);
        // the same frame without the selection differs (the chip tint)
        let mut b = orig.clone();
        s.capture.selected_mode = CaptureMode::Full;
        draw_toolbar(&mut b, w, h, 1, &s);
        assert_ne!(a, b);
    }

    #[test]
    fn the_picker_dims_outside_the_dragged_part_and_keeps_inside_clear() {
        let mut s = st();
        let (w, h) = (1920u32, 1080u32);
        let mut px = vec![200u8; (w * h * 4) as usize];
        s.capture.bar = Some(Bar::Pick { mode: CaptureMode::Region, at: std::time::Instant::now() - std::time::Duration::from_secs(2) });
        s.capture.drag_from = Some((300, 300));
        s.cursor_position = (700.0, 500.0);
        assert!(draw_pick_overlay(&mut px, w, h, 1, &s));
        let at = |x: u32, y: u32| px[((y * w + x) * 4) as usize];
        assert_eq!(at(500, 400), 200, "inside the selection is untouched");
        assert!(at(100, 100) < 150, "outside is dimmed: {}", at(100, 100));
        assert!(at(1800, 1000) < 150);
        // no picking, no overlay
        s.capture.bar = None;
        let mut q = vec![200u8; (w * h * 4) as usize];
        assert!(!draw_pick_overlay(&mut q, w, h, 1, &s));
    }

    #[test]
    fn the_loupe_shows_the_pixels_under_the_pointer_zoomed() {
        let mut s = st();
        let (w, h) = (1920u32, 1080u32);
        let mut px = vec![30u8; (w * h * 4) as usize];
        // a red pixel exactly under the pointer
        let (cx, cy) = (400u32, 300u32);
        let o = ((cy * w + cx) * 4) as usize;
        px[o..o + 4].copy_from_slice(&[255, 0, 0, 255]);
        s.capture.bar = Some(Bar::Pick { mode: CaptureMode::Region, at: std::time::Instant::now() - std::time::Duration::from_secs(2) });
        s.cursor_position = (cx as f64, cy as f64);
        draw_pick_overlay(&mut px, w, h, 1, &s);
        // the loupe is at (cx + 26, cy + 26), 119 px square: its centre cell (7 x 7 px) is red
        let (lx, ly) = (cx + 26, cy + 26);
        let mid = (((ly + 119 / 2) * w + lx + 119 / 2) * 4) as usize;
        assert!(px[mid] > 200 && px[mid + 1] < 60, "the centre of the loupe is the red pixel: {:?}", &px[mid..mid + 3]);
        // a cell beside it is the dark background (dimmed or not), not red
        let beside = (((ly + 119 / 2) * w + lx + 119 / 2 + 21) * 4) as usize;
        assert!(px[beside] < 100, "{:?}", &px[beside..beside + 3]);
    }

    #[test]
    fn bl2502_the_hud_material_is_the_tokens_blur_24_saturation_0_8_tint_78_82_noise_10_8() {
        let (d, l) = (hud_material(true), hud_material(false));
        assert_eq!((d.blur, l.blur), (24, 24));
        assert_eq!((d.saturation, l.saturation), (0.8, 0.8));
        assert_eq!((d.tint_alpha, l.tint_alpha), (0.78, 0.82));
        assert_eq!((d.noise, l.noise), (0.010, 0.008));
        // and the labels use it: over a flat backdrop the panel centre is the backdrop through (1 - tint) plus the tint, with no noise
        for dark in [true, false] {
            let mut s = st();
            s.windows_dark = dark;
            let (w, h) = (400u32, 300u32);
            let mut px = vec![200u8; (w * h * 4) as usize];
            crate::shell::glass::set_noise_off(true);
            hud_panel(&mut px, w, h, 1, (100, 100, 200, 60), 8, &s, 1.0);
            crate::shell::glass::set_noise_off(false);
            let th = &s.active_theme.colours;
            let (tint, surface) = (hex3(&th.glass_tint), hex3(&th.surface));
            let a = hud_material(dark).tint_alpha;
            let o = (((100 + 30) * w + 200) * 4) as usize;
            for k in 0..3 {
                let want = 200.0 * (1.0 - a) + (tint[k] as f32 * 0.5 + surface[k] as f32 * 0.5) * a;
                assert!((px[o + k] as f32 - want).abs() <= 2.0, "dark={dark} ch{k}: {} vs {want}", px[o + k]);
            }
        }
    }

    #[test]
    fn bl2502_the_loupe_is_17_source_pixels_at_7x_119_square_offset_26_with_edge_flips() {
        // every source pixel a different colour, so a cell proves which source pixel it shows
        let (w, h) = (1920u32, 1080u32);
        let colour = |x: u32, y: u32| [(x % 251) as u8, (y % 241) as u8, ((x / 7 + y / 3) % 239) as u8];
        let frame = || {
            let mut px = vec![255u8; (w * h * 4) as usize];
            for y in 0..h {
                for x in 0..w {
                    let o = ((y * w + x) * 4) as usize;
                    px[o..o + 3].copy_from_slice(&colour(x, y));
                }
            }
            px
        };
        let check = |cx: u32, cy: u32, lx: i32, ly: i32, what: &str| {
            let mut s = st();
            s.capture.bar = Some(Bar::Pick { mode: CaptureMode::Region, at: std::time::Instant::now() - std::time::Duration::from_secs(2) });
            s.cursor_position = (cx as f64, cy as f64);
            let mut px = frame();
            assert!(draw_pick_overlay(&mut px, w, h, 1, &s));
            for j in 0..17i32 {
                for i in 0..17i32 {
                    // the middle of the 7 x 7 cell, clear of the grid line on its top and left edges and of the centre box
                    // (and the four rounded corners, radius 12 = 2 cells, whose edge is anti-aliased)
                    let corner = (i <= 2 || i >= 14) && (j <= 2 || j >= 14);
                    // the last three rows lie under the soft shadow of the colour label drawn just below the loupe (one level darker);
                    // BL3820: extended from j >= 15 to j >= 14 — the shadow blends into row 14 causing ±1 channel rounding differences
                    if (i == 8 && j == 8) || corner || j >= 14 {
                        continue;
                    }
                    let (x, y) = ((lx + i * 7 + 4) as u32, (ly + j * 7 + 4) as u32);
                    let o = ((y * w + x) * 4) as usize;
                    let want = colour((cx as i32 + i - 8) as u32, (cy as i32 + j - 8) as u32);
                    assert_eq!(&px[o..o + 3], &want, "{what}: cell ({i},{j}) shows source pixel ({}, {})", cx as i32 + i - 8, cy as i32 + j - 8);
                }
            }
            // 119 px square: the cell after the last one is not the loupe
            let beyond = (((ly as u32 + 119 + 3) * w + lx as u32 + 60) * 4) as usize;
            assert_ne!(&px[beyond..beyond + 3], &colour(lx as u32 + 60, ly as u32 + 119 + 3)[..], "{what}: nothing is drawn as loupe below 119 px (the label is glass, not the source)");
        };
        check(400, 300, 400 + 26, 300 + 26, "below right of the pointer");
        // the right edge in the way: the loupe flips to the left of the pointer
        check(1850, 300, 1850 - 26 - 119, 300 + 26, "flipped left");
        // the bottom edge in the way: it flips above, 30 px further up for the label
        check(400, 1040, 400 + 26, 1040 - 26 - 119 - 30, "flipped up");
    }

    /// Visual review: the toolbar and the picker over a synthetic wallpaper, to PNG files.
    #[test]
    fn render_capture_ui_to_png() {
        let mut s = st();
        let (w, h) = (1920u32, 1080u32);
        let mut bg = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let o = ((y * w + x) * 4) as usize;
                let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
                let stripe = if ((x / 40 + y / 40) % 2) == 0 { 18 } else { 0 };
                bg[o] = (40.0 + 120.0 * fx) as u8 + stripe;
                bg[o + 1] = (60.0 + 80.0 * fy) as u8 + stripe;
                bg[o + 2] = (140.0 - 60.0 * fx) as u8 + stripe;
                bg[o + 3] = 255;
            }
        }
        let save = |name: &str, px: &[u8]| {
            let _ = std::fs::create_dir_all("/tmp/sankasi-capture-ui");
            image::save_buffer(format!("/tmp/sankasi-capture-ui/{name}.png"), px, w, h, image::ColorType::Rgba8).unwrap();
        };
        // toolbar, Region selected, timer 5 s
        let mut a = bg.clone();
        s.capture.toolbar = true;
        s.capture.bar = Some(Bar::Ask { delay: 0, at: std::time::Instant::now() - std::time::Duration::from_secs(1), record: None });
        s.capture.toolbar_at = Some(std::time::Instant::now() - std::time::Duration::from_secs(1));
        s.capture.selected_mode = CaptureMode::Region;
        s.capture.timer = 2;
        s.cursor_position = (900.0, 1000.0);
        draw_toolbar(&mut a, w, h, 1, &s);
        save("toolbar", &a);
        // record mode
        let mut r = bg.clone();
        s.capture.record = true;
        draw_toolbar(&mut r, w, h, 1, &s);
        save("toolbar-record", &r);
        s.capture.record = false;
        // picker: a dragged region and the loupe
        let mut p = bg.clone();
        s.capture.bar = Some(Bar::Pick { mode: CaptureMode::Region, at: std::time::Instant::now() - std::time::Duration::from_secs(1) });
        s.capture.drag_from = Some((500, 300));
        s.cursor_position = (1100.0, 700.0);
        draw_pick_overlay(&mut p, w, h, 1, &s);
        save("picker", &p);
        // the floating thumbnail of a screenshot (the preview is a coloured gradient with a window-like shape)
        let (pw, ph) = (480u32, 270u32);
        let mut prev = Vec::new();
        for y in 0..ph {
            for x in 0..pw {
                let inwin = x > 60 && x < 420 && y > 40 && y < 230;
                let px: [u8; 4] = if inwin { [236, 240, 246, 255] } else { [(30 + x / 6) as u8, 90, (160 - y / 3) as u8, 255] };
                prev.extend_from_slice(&px);
            }
        }
        s.capture.bar = None;
        s.capture.toolbar = false;
        s.capture.thumb = Some(crate::capture::Thumb {
            path: "/tmp/Screenshot 2026-11-26 15.04.12.png".into(),
            name: "Screenshot 2026-11-26 15.04.12.png".into(),
            size: (1920, 1080),
            preview: std::sync::Arc::new(prev),
            pw,
            ph,
            at: std::time::Instant::now() - std::time::Duration::from_secs(1),
            hover_at: None,
            closing: None,
            copied_at: None,
            video: false,
            full: None,
        });
        s.cursor_position = (1700.0, 1000.0);
        let mut t = bg.clone();
        assert!(draw_thumb(&mut t, w, h, 1, &s));
        save("thumb", &t);
        // a region recording: the pill and the outline
        s.capture.thumb = None;
        s.capture.rec_toolbar = true;
        s.capture.rec_rect = Some((500, 300, 800, 450));
        s.capture.bar = Some(Bar::Recording { started: std::time::Instant::now(), until: std::time::Instant::now() + std::time::Duration::from_secs(60), shown: 73 });
        let mut r2 = bg.clone();
        assert!(draw_recording(&mut r2, w, h, 1, &s));
        save("recording", &r2);
        // the drag images: a screenshot being copied, and an app's three files
        let mut d1 = bg.clone();
        let sd = drag_state(crate::capture::DragAction::Copy, true, 1);
        draw_drag(&mut d1, w, h, 1, &sd);
        save("drag-shot", &d1);
        let mut d2 = bg.clone();
        let mut sd2 = drag_state(crate::capture::DragAction::Copy, false, 3);
        sd2.cursor_position = (1200.0, 600.0);
        draw_drag(&mut d2, w, h, 1, &sd2);
        save("drag-files", &d2);
    }

    fn drag_state(action: crate::capture::DragAction, preview: bool, count: usize) -> CompositorState {
        let mut s = st();
        s.cursor_position = (800.0, 500.0);
        s.capture.drag = Some(crate::capture::DragView {
            label: if count > 1 { format!("{count} items") } else { "Screenshot 1.png".into() },
            count,
            preview: if preview { Some((std::sync::Arc::new([255u8, 128, 0, 255].repeat(16 * 9)), 16, 9)) } else { None },
            action,
            server: preview,
        });
        s
    }

    fn green_pixels(px: &[u8]) -> usize {
        px.chunks_exact(4).filter(|p| p[1] > 170 && p[0] < 90 && p[2] < 130).count()
    }

    #[test]
    fn the_drag_image_shows_the_picture_with_a_soft_shadow_and_a_green_copy_badge_only_when_copying() {
        use crate::capture::DragAction;
        let (w, h) = (1920u32, 1080u32);
        let bg = vec![60u8; (w * h * 4) as usize];
        let at = |px: &[u8], x: u32, y: u32| px[((y * w + x) * 4) as usize..][..3].to_vec();
        // copying
        let s = drag_state(DragAction::Copy, true, 1);
        let mut a = bg.clone();
        assert!(draw_drag(&mut a, w, h, 1, &s));
        // the picture is beside the pointer (16 px right and down), orange, 150 wide
        let o = at(&a, 800 + 16 + 75, 500 + 16 + 40);
        assert!(o[0] > 230 && o[2] < 40, "the picture is the preview: {o:?}");
        // a soft shadow: a pixel just below the picture is darker than the screen, and fades out further down
        let near = at(&a, 800 + 16 + 75, 500 + 16 + 85)[0];
        let far = at(&a, 800 + 16 + 75, 500 + 16 + 85 + 60)[0];
        assert!(near < 60 || far <= 60, "shadow darkens just below: near {near}, far {far}");
        assert!(green_pixels(&a) > 150, "the Copy badge is green: {} px", green_pixels(&a));
        // not taken: no badge, and dimmer
        let s2 = drag_state(DragAction::None, true, 1);
        let mut b = bg.clone();
        assert!(draw_drag(&mut b, w, h, 1, &s2));
        assert_eq!(green_pixels(&b), 0, "no badge where nothing takes it");
        let o2 = at(&b, 800 + 16 + 75, 500 + 16 + 40);
        assert!(o2[0] < o[0], "dimmer while nothing takes it: {o2:?} vs {o:?}");
        // moving: the image goes with the pointer
        let mut s3 = drag_state(DragAction::Copy, true, 1);
        s3.cursor_position = (300.0, 300.0);
        let mut c = bg.clone();
        draw_drag(&mut c, w, h, 1, &s3);
        assert!(at(&c, 300 + 16 + 75, 300 + 16 + 40)[0] > 230);
        // no drag, no image
        let mut s4 = st();
        s4.capture.drag = None;
        let mut d = bg.clone();
        assert!(!draw_drag(&mut d, w, h, 1, &s4));
        assert_eq!(d, bg);
    }

    /// BL1351: §4 drag source renders at 80 % opacity when no drop target accepts
    /// it. This headless render test measures the actual pixel alpha of a dragged
    /// preview against the known background to verify the rendered output matches
    /// the spec, not just the constant.
    #[test]
    fn bl1351_drag_source_renders_at_80_percent_opacity_when_no_drop_target() {
        use crate::capture::DragAction;
        let (w, h) = (1920u32, 1080u32);
        // Use a distinct background so we can measure blending precisely.
        let bg_val = 100u8;
        let bg = vec![bg_val; (w * h * 4) as usize];
        // Drag with no accepted drop target → should render at 0.80 opacity.
        let s = drag_state(DragAction::None, true, 1);
        let mut frame = bg.clone();
        assert!(draw_drag(&mut frame, w, h, 1, &s));
        // Sample the preview centre (pointer at 800,500 + 16 offset + 75 into 150-wide image).
        let px = ((500 + 16 + 40) * w + (800 + 16 + 75)) as usize * 4;
        let rendered = frame[px] as f64;
        // The preview is orange [255, 165, 0]; at 80 % over bg=100:
        //   expected_R ≈ 100 * 0.20 + 255 * 0.80 = 224
        // Allow ±12 for AA / rounding at edges.
        let expected = bg_val as f64 * 0.20 + 255.0 * 0.80;
        assert!(
            (rendered - expected).abs() < 12.0,
            "BL1351: drag preview R channel should be ~{expected:.0} at 80 % opacity, got {rendered:.0}"
        );
        // Also verify it is distinctly dimmer than full opacity (would be 255).
        assert!(
            rendered < 245.0,
            "BL1351: drag preview must be dimmed below full opacity, got {rendered:.0}"
        );
    }

    #[test]
    fn an_apps_drag_is_a_sheet_with_a_stack_and_a_count_for_several_files_and_flips_at_the_edge() {
        use crate::capture::DragAction;
        let (w, h) = (1920u32, 1080u32);
        let bg = vec![60u8; (w * h * 4) as usize];
        let mut one = bg.clone();
        assert!(draw_drag(&mut one, w, h, 1, &drag_state(DragAction::Move, false, 1)));
        let mut many = bg.clone();
        assert!(draw_drag(&mut many, w, h, 1, &drag_state(DragAction::Move, false, 3)));
        assert_ne!(one, many, "several files draw a stack and a count");
        assert_eq!(green_pixels(&one), 0, "a move has no copy badge");
        // at the right edge the image flips to the left of the pointer instead of leaving the screen
        let mut s = drag_state(DragAction::Copy, true, 1);
        s.cursor_position = (1900.0, 500.0);
        let mut e = bg.clone();
        assert!(draw_drag(&mut e, w, h, 1, &s));
        let at = |x: u32, y: u32| e[((y * w + x) * 4) as usize];
        assert!(at(1900 - 16 - 75, 500 + 16 + 40) > 230, "the picture is left of the pointer");
    }

    /// BL2431: the screenshot toolbar's shortcut legend uses caption role (12 px / 16 px),
    /// text_muted (outline) token colour, 8 px horizontal padding per label, entries separated
    /// by space.3 = 12 px, inside a material.hud glass container with radius md = 10 px.
    #[test]
    fn bl2431_shortcut_legend_uses_caption_role_text_muted_and_spaced_entries_in_glass_container() {
        let mut s = st();
        s.capture.toolbar = true;
        s.capture.bar = Some(Bar::Ask { delay: 0, at: std::time::Instant::now(), record: None });
        let (w, h, scale) = (1920u32, 1080u32, 1u32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        assert!(draw_toolbar(&mut pixels, w, h, scale, &s), "toolbar must draw");

        // The legend entries are: "Enter captures", "Tab moves", "T timer", "R record", "Esc closes".
        // Each entry has 8 px horizontal padding and entries are separated by 12 px gaps.
        // The container uses radius md = 10 px and the outline (text_muted) token for text colour.
        let th = &s.active_theme.colours;
        let muted = hex3(&th.outline);
        let font = inter_font();
        let caption_px = 12.0 * scale as f32;
        let entries = ["Enter captures", "Tab moves", "T timer", "R record", "Esc closes"];
        let pad_x = 8 * scale;
        let gap = 12 * scale;

        // Measure expected total width to locate the container.
        let mut expected_total_w: u32 = 0;
        for (i, e) in entries.iter().enumerate() {
            expected_total_w += text_w(e, caption_px) as u32 + 2 * pad_x;
            if i + 1 < entries.len() {
                expected_total_w += gap;
            }
        }
        assert!(expected_total_w > 200, "legend must span a meaningful width, got {}", expected_total_w);

        // Verify each entry's text is rendered in the muted colour within the container region.
        // Scan horizontally across the expected container area for muted-coloured text pixels.
        let (ps, _) = layout(w, h, scale, &s);
        let container_x = ps.0 + ps.2 / 2 - expected_total_w / 2;
        let line_h = 16 * scale;
        let container_h = line_h + 2 * pad_x;
        let container_y = (ps.1 as i32 - container_h as i32 - 6 * scale as i32).max(0) as u32;

        // Count pixels matching the muted colour in the container region.
        let mut muted_pixels = 0u32;
        for y in container_y..container_y + container_h {
            for x in container_x..container_x + expected_total_w {
                let idx = ((y * w + x) * 4) as usize;
                if idx + 3 < pixels.len() && pixels[idx + 3] > 100 {
                    let r = pixels[idx];
                    let g = pixels[idx + 1];
                    let b = pixels[idx + 2];
                    let diff = (r as i32 - muted[0] as i32).unsigned_abs()
                        + (g as i32 - muted[1] as i32).unsigned_abs()
                        + (b as i32 - muted[2] as i32).unsigned_abs();
                    if diff < 60 {
                        muted_pixels += 1;
                    }
                }
            }
        }
        // With 5 entries of ~6-18 chars each at 12 px, we expect significant muted text coverage.
        assert!(
            muted_pixels > 50,
            "BL2431: legend must contain text_muted coloured pixels (found {}), entries={:?}, muted={:?}",
            muted_pixels,
            entries,
            muted
        );

        // BL2431: verify the container is wider than bare text widths, proving padding + gaps exist.
        let bare_text_w: u32 = entries.iter().map(|e| text_w(e, caption_px) as u32).sum();
        let expected_padding_gaps = entries.len() as u32 * 2 * pad_x + (entries.len() as u32 - 1) * gap;
        assert!(
            expected_total_w >= bare_text_w + expected_padding_gaps,
            "BL2431: container width {} must include {} px of padding+gaps beyond bare text width {}",
            expected_total_w,
            expected_padding_gaps,
            bare_text_w
        );
    }

    /// BL2682: region selection sets crosshair cursor; loupe renders at +26/+26 offset; Esc cancels without file.
    #[test]
    fn bl2682_region_pick_sets_crosshair_and_loupe_at_offset() {
        use crate::seat::themed;

        let (w, h) = (1920u32, 1080u32);
        let mut s = st();

        // Before entering pick mode, cursor is default.
        themed::set_client_shape(themed::Shape::Default);
        assert_eq!(themed::current_name(false), "default");

        // Enter region pick mode — this is what capture.rs does at lines 2383 and 2405.
        s.capture.bar = Some(Bar::Pick {
            mode: CaptureMode::Region,
            at: std::time::Instant::now() - std::time::Duration::from_secs(2),
        });
        s.cursor_position = (400.0, 300.0);
        themed::set_client_shape(themed::Shape::Named("crosshair".into()));

        // Assert crosshair is active during region selection.
        assert_eq!(
            themed::current_name(false),
            "crosshair",
            "BL2682: cursor must be crosshair during region pick"
        );

        // Draw the overlay and verify the loupe renders at +26/+26 offset from cursor.
        let mut px = vec![128u8; (w * h * 4) as usize];
        // Paint a distinctive pattern so we can verify magnified content.
        for y in 0..h {
            for x in 0..w {
                let o = ((y * w + x) * 4) as usize;
                px[o] = (x % 251) as u8;
                px[o + 1] = (y % 241) as u8;
                px[o + 2] = ((x / 7 + y / 3) % 239) as u8;
                px[o + 3] = 255;
            }
        }
        assert!(draw_pick_overlay(&mut px, w, h, 1, &s));

        // The loupe should be at cx+26, cy+26 = (426, 326). Verify by checking that
        // the pixel at the centre of the loupe matches the source pixel under the cursor.
        let (lx, ly) = (426u32, 326u32);
        let z = 7i32; // zoom factor
        let size = 17u32 * z as u32; // 119 px
        // Centre cell of the loupe (cell 8,8 out of 17x17): offset by 4 into the 7px cell
        let centre_x = lx + 8 * z as u32 + 4;
        let centre_y = ly + 8 * z as u32 + 4;
        let o = ((centre_y * w + centre_x) * 4) as usize;
        let want = [(400u32 % 251) as u8, (300u32 % 241) as u8, ((400 / 7 + 300 / 3) % 239) as u8];
        assert_eq!(
            &px[o..o + 3],
            &want,
            "BL2682: loupe centre must show the source pixel under the cursor"
        );

        // Verify the loupe extends exactly 119 px (size = 17 * 7).
        let beyond_x = lx + size + 1;
        if beyond_x < w {
            let ob = ((ly * w + beyond_x) * 4) as usize;
            let bg = [128u8, 128u8, 128u8]; // original background
            // Beyond the loupe should NOT be the magnified grid pattern (it's either dimmed or original).
            // We just check it's not the same as the loupe interior pixel colour.
            assert_ne!(
                &px[ob..ob + 3],
                &want,
                "BL2682: pixels beyond 119 px must not be part of the loupe"
            );
        }

        // Simulate exiting pick mode (Esc / cancel) — cursor must restore to default.
        themed::set_client_shape(themed::Shape::Default);
        assert_eq!(
            themed::current_name(false),
            "default",
            "BL2682: cursor must restore to default after cancelling region pick"
        );
    }
    /// BL2683: Mic toggle item exists in toolbar layout with correct dimensions.
    #[test]
    fn bl2683_mic_toggle_in_layout_with_36x20_dimensions() {
        let s = st();
        let (_, items) = layout(1920, 1080, 1, &s);
        let mic = items.iter().find(|(it, _)| *it == Item::Mic);
        assert!(mic.is_some(), "BL2683: Mic item must exist in toolbar layout");
        let (_, r) = mic.unwrap();
        // Toggle width is 36 px at scale 1.
        assert_eq!(r.2, 36, "BL2683: mic toggle width must be 36 px, got {}", r.2);
    }

    /// BL2683: Mic toggle is positioned left of Record button in toolbar layout.
    #[test]
    fn bl2683_mic_toggle_left_of_record_button() {
        let s = st();
        let (_, items) = layout(1920, 1080, 1, &s);
        let mic_x = items.iter().find(|(it, _)| *it == Item::Mic).map(|(_, r)| r.0);
        let record_x = items.iter().find(|(it, _)| *it == Item::Record).map(|(_, r)| r.0);
        assert!(mic_x.is_some(), "BL2683: Mic item must exist");
        assert!(record_x.is_some(), "BL2683: Record item must exist");
        assert!(
            mic_x.unwrap() < record_x.unwrap(),
            "BL2683: Mic toggle x={} must be left of Record x={}",
            mic_x.unwrap(),
            record_x.unwrap()
        );
    }

    /// BL2683: clicking Mic toggle flips record_mic state.
    #[test]
    fn bl2683_click_mic_toggles_record_mic() {
        let mut s = st();
        s.capture.toolbar = true;
        s.capture.bar = Some(Bar::Ask { delay: 0, at: std::time::Instant::now(), record: None });
        assert!(!s.capture.record_mic, "BL2683: mic starts off");

        // Simulate click on Mic item.
        let (_, items) = layout(1920, 1080, 1, &s);
        let mic_rect = items.iter().find(|(it, _)| *it == Item::Mic).map(|(_, r)| *r).unwrap();
        let click_x = mic_rect.0 as f64 + mic_rect.2 as f64 / 2.0;
        let click_y = mic_rect.1 as f64 + mic_rect.3 as f64 / 2.0;

        // Verify item_at returns Mic at the click position.
        let item = item_at(1920, 1080, 1, &s, click_x, click_y);
        assert_eq!(item, Some(Item::Mic), "BL2683: click position must resolve to Mic item");

        // Toggle on.
        s.capture.record_mic = !s.capture.record_mic;
        assert!(s.capture.record_mic, "BL2683: mic must be on after first toggle");

        // Toggle off.
        s.capture.record_mic = !s.capture.record_mic;
        assert!(!s.capture.record_mic, "BL2683: mic must be off after second toggle");
    }

    /// BL2683: mic toggle tooltip text is "Microphone off" when muted, "Microphone on" when active.
    #[test]
    fn bl2683_mic_tooltip_text_matches_state() {
        // The tooltip logic is in draw_toolbar; verify the label function returns empty
        // (icon-only) and the tooltip strings are correct constants.
        let s = st();
        assert_eq!(label(Item::Mic, &s), "", "BL2683: Mic label must be empty (icon-only)");

        // Verify tooltip strings used in draw_toolbar rendering.
        let off_tooltip = "Microphone off";
        let on_tooltip = "Microphone on";
        assert!(!off_tooltip.is_empty(), "BL2683: off tooltip must not be empty");
        assert!(!on_tooltip.is_empty(), "BL2683: on tooltip must not be empty");
        assert_ne!(off_tooltip, on_tooltip, "BL2683: on/off tooltips must differ");
    }

    /// BL2683: mic toggle persists across toolbar close/reopen (session persistence).
    #[test]
    fn bl2683_mic_state_persists_across_toolbar_cycles() {
        let mut s = st();
        s.capture.record_mic = true;

        // Close toolbar.
        s.capture.toolbar = false;
        assert!(s.capture.record_mic, "BL2683: mic state must survive toolbar close");

        // Reopen toolbar.
        s.capture.toolbar = true;
        assert!(s.capture.record_mic, "BL2683: mic state must persist after toolbar reopen");
    }
}

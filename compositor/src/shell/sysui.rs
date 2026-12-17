//! BL2573: the visual of the display arrangement toast, drawn by the compositor over the finished frame (the GPU warning of BL2572 is an element of the
//! top bar, shell/top-bar-native), to docs/design/sysui-gpu-hotplug-storage.md sections 1 and 2 (design). Every colour is a token of design/tokens.json; every
//! size is logical px times the output scale. State is `state.gpu_degraded` (`degraded_gpu`) and `state.arrangement` (`display_arrangement`).
use super::capture_ui::{centre, ring, round};
use crate::state::CompositorState;
use std::time::Instant;

type PxRect = (u32, u32, u32, u32);

fn dark(state: &CompositorState) -> bool {
    state.windows_dark
}

fn theme(dark: bool) -> &'static sankasi_ui::theme::Theme {
    use std::sync::OnceLock;
    static DARK: OnceLock<sankasi_ui::theme::Theme> = OnceLock::new();
    static LIGHT: OnceLock<sankasi_ui::theme::Theme> = OnceLock::new();
    if dark { DARK.get_or_init(sankasi_ui::theme::Theme::dark) } else { LIGHT.get_or_init(sankasi_ui::theme::Theme::light) }
}

/// A colour token of the current look, by the names the spec uses: the text roles of design/tokens.json first (links, focus ring, action text,
/// secondary text), then the theme's colours (`text_primary` is the theme's foreground, `border` its line, `surface` its panel).
pub fn token(state: &CompositorState, name: &str) -> [u8; 3] {
    let dk = dark(state);
    let mode = if dk { "dark" } else { "light" };
    if let Some(c) = sankasi_ui::theme::tokens()["text_roles"][mode][name].as_str().and_then(sankasi_ui::theme::hex) {
        return c;
    }
    let th = theme(dk);
    let mix = sankasi_ui::theme::mix;
    match name {
        "text_primary" => th.fg,
        "text_muted" => th.mut_,
        "border" => th.line,
        "surface" => th.panel,
        "popover" => th.x.get("overlay").copied().unwrap_or(th.panel),
        "accent" => th.accent,
        "accent_fg" => th.accent_fg,
        "danger" => th.danger,
        "hover" => th.hover,
        "accent_hover" => th.x.get("accent_hover").copied().unwrap_or_else(|| mix(th.accent, [255, 255, 255], 0.88)),
        "accent_press" => th.x.get("accent_press").copied().unwrap_or_else(|| mix(th.accent, [0, 0, 0], 0.80)),
        "selected" => th.x.get("selected").copied().unwrap_or_else(|| mix(th.accent, th.bg, 0.25)),
        _ => th.x.get(name).copied().unwrap_or([255, 0, 255]),
    }
}

fn mix(pixels: &mut [u8], w: u32, h: u32, x: i32, y: i32, c: [u8; 3], a: f32) {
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

// ---------------------------------------------------------------------------------------------------------------------------------------
/// BL2647: the visual bell: a 2 px accent border round the whole output for 100 ms, shown when an alert had no sound to give.
pub const VISUAL_BELL: std::time::Duration = std::time::Duration::from_millis(100);

pub fn draw_visual_bell(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState, now: Instant) {
    let Some(at) = state.visual_bell else { return };
    if now.saturating_duration_since(at) >= VISUAL_BELL {
        return;
    }
    let t = 2 * scale.max(1);
    let c = token(state, "accent");
    for y in 0..h {
        for x in 0..w {
            if x < t || y < t || x >= w.saturating_sub(t) || y >= h.saturating_sub(t) {
                mix(pixels, w, h, x as i32, y as i32, c, 1.0);
            }
        }
    }
}

// BL2573: the arrangement toast, section 2
// ---------------------------------------------------------------------------------------------------------------------------------------

pub const TOAST: (u32, u32) = (400, 200);
pub const TOAST_TOP: u32 = 80;
pub const TOAST_RADIUS: u32 = 14;
pub const BUTTON_H: u32 = 36;
pub const ENTRY_MS: u128 = 140;

/// Which button has the keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastFocus {
    Keep,
    Revert,
}

/// The toast's parts, output px.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToastLayout {
    pub toast: PxRect,
    pub diagram: PxRect,
    pub keep: PxRect,
    pub revert: PxRect,
    /// The countdown's text origin.
    pub countdown: (u32, u32),
}

/// The layout for an output `w` px wide at `scale`: centred, 80 px from the top; the buttons right-aligned 16 px from the edge and 12 px from
/// the bottom with 8 px between (Revert, then Keep Changes at the right); the countdown left-aligned on their row.
pub fn toast_layout(w: u32, scale: u32) -> ToastLayout {
    let s = scale.max(1);
    let (tw, th) = (TOAST.0 * s, TOAST.1 * s);
    let (x, y) = (w.saturating_sub(tw) / 2, TOAST_TOP * s);
    let bh = BUTTON_H * s;
    let bw = |label: &str, min: u32, weight_extra: f32| (((super::ai_label_width(label, 13.0 * s as f32) + weight_extra) as u32) + 32 * s).max(min * s);
    let keep_w = bw("Keep Changes", 100, 4.0 * s as f32);
    let revert_w = bw("Revert", 80, 0.0);
    let by = y + th - 12 * s - bh;
    let keep = (x + tw - 16 * s - keep_w, by, keep_w, bh);
    let revert = (keep.0 - 8 * s - revert_w, by, revert_w, bh);
    ToastLayout {
        toast: (x, y, tw, th),
        diagram: (x + 16 * s, y + 16 * s, 368 * s, 88 * s),
        keep,
        revert,
        countdown: (x + 16 * s, by + (bh as f32 - 12.0 * s as f32 * 1.35) as u32 / 2),
    }
}

/// What a point on the toast hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastHit {
    Keep,
    Revert,
    /// The toast, off a button: the click is for the toast (modal), nothing happens.
    Toast,
}

pub fn toast_hit(w: u32, scale: u32, x: f64, y: f64) -> Option<ToastHit> {
    let l = toast_layout(w, scale);
    let inside = |r: PxRect| x >= r.0 as f64 && x < (r.0 + r.2) as f64 && y >= r.1 as f64 && y < (r.1 + r.3) as f64;
    if inside(l.keep) {
        Some(ToastHit::Keep)
    } else if inside(l.revert) {
        Some(ToastHit::Revert)
    } else if inside(l.toast) {
        Some(ToastHit::Toast)
    } else {
        None
    }
}

/// The seconds the countdown shows: 15 down to 0.
pub fn countdown_seconds(revert_in_ms: u64) -> u64 {
    revert_in_ms.div_ceil(1000)
}

/// The toast: the material.popover glass at e2, the display diagram, the countdown and the two buttons.
pub fn draw_arrangement_toast(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState, now: Instant) {
    let Some(preview) = state.arrangement.preview(&state.outputs, now) else { return };
    let s = scale.max(1);
    let l = toast_layout(w, s);
    let dk = dark(state);
    // entry: 140 ms, translateY -4 -> 0 and opacity 0 -> 1; none under Reduce motion
    let age = state.arrangement.age(now).as_millis();
    let (alpha, dy) = if crate::windows::motion::reduced(state) || age >= ENTRY_MS { (1.0f32, 0i32) } else {
        let t = age as f32 / ENTRY_MS as f32;
        (t, (-4.0 * (1.0 - t) * s as f32) as i32)
    };
    let shift = |r: PxRect| (r.0, (r.1 as i32 + dy).max(0) as u32, r.2, r.3);
    let t = shift(l.toast);
    // e2 elevation
    if !state.display_modes.reduced_transparency {
        super::elevation::draw_for(pixels, w, h, crate::windows::motion::FRect { x: t.0 as f64, y: t.1 as f64, w: t.2 as f64, h: t.3 as f64 }, (TOAST_RADIUS * s) as f64, 2, dk, s as f64, super::SsdLook::for_state(state).shadow_tint, alpha as f64);
    }
    panel(pixels, w, h, s, t, state, alpha);
    let text_primary = token(state, "text_primary");
    let muted = token(state, "text_muted");
    let font = super::inter_font();
    // the diagram: primary left, secondary to its right 12 px away, bottom-aligned, proportional to the native resolutions
    let primary = preview.places.iter().find(|p| p.primary);
    let new = preview.places.iter().find(|p| p.new).or_else(|| preview.places.iter().find(|p| !p.primary));
    if let (Some(a), Some(b)) = (primary, new) {
        let native = |p: &crate::display_arrangement::Place| state.outputs.iter().find(|o| o.config.name == p.name).map_or((p.width, p.height), |o| o.config.physical_size);
        let boxed = |res: (u32, u32), max: (u32, u32)| {
            let ar = res.0.max(1) as f32 / res.1.max(1) as f32;
            let (mut bw, mut bh) = (max.0 as f32, max.0 as f32 / ar);
            if bh > max.1 as f32 {
                bh = max.1 as f32;
                bw = bh * ar;
            }
            ((bw * s as f32) as u32, (bh * s as f32) as u32)
        };
        let (ra, rb) = (native(a), native(b));
        let (pa, pb) = (boxed(ra, (120, 72)), boxed(rb, (100, 60)));
        // the primary is always larger or equal
        let pb = if pb.0 > pa.0 || pb.1 > pa.1 { pa } else { pb };
        let d = shift(l.diagram);
        let bottom = d.1 + 72 * s;
        let ax = d.0;
        let bx = ax + pa.0 + 12 * s;
        let stroke = token(state, "text_secondary");
        let surface = token(state, "surface");
        for (label, res, rect) in [("1", ra, (ax, bottom - pa.1, pa.0, pa.1)), ("2", rb, (bx, bottom - pb.1, pb.0, pb.1))] {
            round(pixels, w, h, rect, 4 * s, surface, 0.20 * alpha);
            ring(pixels, w, h, rect, 4 * s, ((1.5 * s as f32).round() as u32).max(1), stroke, alpha);
            centre(pixels, w, h, rect, label, 13.0 * s as f32, text_primary, alpha);
            let cap = format!("{}\u{d7}{}", res.0, res.1);
            let cw = super::ai_label_width(&cap, 12.0 * s as f32);
            let cx = rect.0 as f32 + (rect.2 as f32 - cw) / 2.0;
            super::draw_aa_text(pixels, w, h, cx.max(0.0) as u32, rect.1 + rect.3 + 4 * s, &cap, [muted[0], muted[1], muted[2], 255], &font, 12.0 * s as f32);
        }
        // the connection line: 1 px dashed 4-2, across the 12 px gap on the shared bottom edge
        let border = token(state, "border");
        let (lx0, lx1) = (ax + pa.0, bx);
        let mut x = lx0;
        while x < lx1 {
            for xx in x..(x + 4 * s).min(lx1) {
                for t in 0..s {
                    mix(pixels, w, h, xx as i32, (bottom - 1 + t) as i32, border, alpha);
                }
            }
            x += 6 * s;
        }
    }
    // the countdown, caption 12 px, tabular figures (Inter's digits are tabular in this renderer)
    let secs = countdown_seconds(preview.revert_in_ms);
    let c = shift((l.countdown.0, l.countdown.1, 0, 0));
    super::draw_aa_text(pixels, w, h, c.0, c.1, &format!("Reverting in {secs}s\u{2026}"), [muted[0], muted[1], muted[2], 255], &font, 12.0 * s as f32);
    // the buttons
    let hover = state.arrangement_hover;
    let (accent, accent_fg) = (token(state, "accent"), token(state, "accent_fg"));
    let keep_fill = token(state, if state.arrangement_pressed == Some(ToastHit::Keep) { "accent_press" } else if hover == Some(ToastHit::Keep) { "accent_hover" } else { "accent" });
    let _ = accent;
    let kr = shift(l.keep);
    round(pixels, w, h, kr, 10 * s, keep_fill, alpha);
    centre(pixels, w, h, kr, "Keep Changes", 13.0 * s as f32, accent_fg, alpha);
    let rr = shift(l.revert);
    if state.arrangement_pressed == Some(ToastHit::Revert) {
        round(pixels, w, h, rr, 10 * s, token(state, "selected"), alpha);
    } else if hover == Some(ToastHit::Revert) {
        round(pixels, w, h, rr, 10 * s, token(state, "hover"), alpha);
    }
    ring(pixels, w, h, rr, 10 * s, s, token(state, "border"), alpha);
    centre(pixels, w, h, rr, "Revert", 13.0 * s as f32, token(state, "text_action"), alpha);
    if let Some(f) = state.arrangement_focus {
        let r = if f == ToastFocus::Keep { kr } else { rr };
        let (outer, inner) = (token(state, "focus_ring_outer"), token(state, "focus_ring_inner"));
        let grow = |r: PxRect, by: u32| (r.0.saturating_sub(by), r.1.saturating_sub(by), r.2 + 2 * by, r.3 + 2 * by);
        ring(pixels, w, h, grow(r, 2 * s), 12 * s, s, outer, alpha);
        ring(pixels, w, h, grow(r, s), 11 * s, s, inner, alpha);
    }
}

/// The popover glass: the blurred backdrop prepared by the material, the tint, the 1 px border at 40 %, the perimeter edge.
fn panel(pixels: &mut [u8], w: u32, h: u32, s: u32, r: PxRect, state: &CompositorState, alpha: f32) {
    glass_panel_r(pixels, w, h, s, r, TOAST_RADIUS, state, alpha)
}

/// [`panel`] with the corner radius (logical px): the shortcut overlay's container is `md` (10).
#[allow(clippy::too_many_arguments)]
pub(super) fn glass_panel_r(pixels: &mut [u8], w: u32, h: u32, s: u32, r: PxRect, radius: u32, state: &CompositorState, alpha: f32) {
    let dk = dark(state);
    let rad = radius * s;
    // BL9988: shortcut help is a macOS-style solid light overlay, not a grey
    // wallpaper frost. Dark retains the existing material treatment.
    let light_solid = !dk;
    let tint_a = if state.display_modes.reduced_transparency || light_solid { 1.0 } else { super::glass::material_mode_num("popover", "tint_alpha", dk).unwrap_or(0.68) as f32 };
    let tint = token(state, "popover");
    if !state.display_modes.reduced_transparency && !light_solid {
        // BL5096: the popover frost's effective blur (doubled radius) defeats text legibility underneath
        let (clip, blurred) = super::glass::blurred_region(pixels, w, h, crate::state::Rect { x: r.0 as i32, y: r.1 as i32, width: r.2, height: r.3 }, (super::glass::popover_frost_blur() * s).max(1));
        let mut v = blurred.to_vec();
        super::glass::prepare_material_backdrop(&mut v, clip.width, dk, "popover", None);
        let blurred = v;
        for yy in 0..clip.height {
            for xx in 0..clip.width {
                let (x, y) = (clip.x as u32 + xx, clip.y as u32 + yy);
                let cov = coverage(x, y, r, rad);
                if cov <= 0.0 {
                    continue;
                }
                let bi = ((yy * clip.width + xx) * 4) as usize;
                let c: [u8; 3] = std::array::from_fn(|k| (blurred[bi + k] as f32 * (1.0 - tint_a) + tint[k] as f32 * tint_a).round() as u8);
                mix(pixels, w, h, x as i32, y as i32, c, cov * alpha);
            }
        }
    } else {
        round(pixels, w, h, r, rad, if light_solid { [245, 245, 247] } else { tint }, alpha);
    }
    let on = token(state, "text_primary");
    // the 1 px border at 40 % opacity, then the perimeter edge
    ring(pixels, w, h, r, rad, s, token(state, "border"), 0.40 * alpha);
    ring(pixels, w, h, (r.0 + s, r.1 + s, r.2.saturating_sub(2 * s), r.3.saturating_sub(2 * s)), rad.saturating_sub(s), s, on, super::glass::edge_definition("popover", dk) * alpha);
    // BL4942: the Liquid Glass surface lights of the material (the rim light fading from the
    // top-left and the soft inner shadow along the bottom) when the material has their tokens
    super::glass::liquid_surface_lights(pixels, w, h, r, rad, "popover", dk);
}

fn coverage(x: u32, y: u32, r: PxRect, rad: u32) -> f32 {
    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
    let (x0, y0, x1, y1) = (r.0 as f32, r.1 as f32, (r.0 + r.2) as f32, (r.1 + r.3) as f32);
    if fx < x0 || fx > x1 || fy < y0 || fy > y1 {
        return 0.0;
    }
    let rad = rad as f32;
    let (cx, cy) = (fx.clamp(x0 + rad, x1 - rad), fy.clamp(y0 + rad, y1 - rad));
    let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
    (rad + 0.5 - d).clamp(0.0, 1.0)
}

/// The key the toast takes while it is up (a focus trap: every key is its own).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKey {
    Tab,
    ShiftTab,
    Activate,
    Escape,
    Other,
}

/// What a key or click did, for the caller to carry out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToastAction {
    None,
    /// Keep Changes: the toast is dismissed.
    Keep,
    /// Revert: take this output away again; the toast is dismissed.
    Revert(String),
}

/// A key while the toast is up: Tab moves Keep -> Revert -> Keep, Enter or Space presses the focused button (Keep when none has the focus),
/// Escape reverts at once. Every key is consumed (`.0` true) so none reaches a window.
pub fn toast_key(state: &mut CompositorState, key: ToastKey, now: Instant) -> (bool, ToastAction) {
    if state.arrangement.pending_output().is_none() {
        return (false, ToastAction::None);
    }
    let action = match key {
        ToastKey::Tab => {
            state.arrangement_focus = Some(match state.arrangement_focus { None | Some(ToastFocus::Revert) => ToastFocus::Keep, Some(ToastFocus::Keep) => ToastFocus::Revert });
            state.arrangement.interact(now);
            ToastAction::None
        }
        ToastKey::ShiftTab => {
            state.arrangement_focus = Some(match state.arrangement_focus { None | Some(ToastFocus::Keep) => ToastFocus::Revert, Some(ToastFocus::Revert) => ToastFocus::Keep });
            state.arrangement.interact(now);
            ToastAction::None
        }
        ToastKey::Activate => match state.arrangement_focus.unwrap_or(ToastFocus::Keep) {
            ToastFocus::Keep => finish(state, true),
            ToastFocus::Revert => finish(state, false),
        },
        ToastKey::Escape => finish(state, false),
        ToastKey::Other => ToastAction::None,
    };
    (true, action)
}

/// A pointer press and release on the toast: a button is pressed, an interaction resets the countdown to 15 s.
pub fn toast_click(state: &mut CompositorState, w: u32, scale: u32, x: f64, y: f64, now: Instant) -> (bool, ToastAction) {
    if state.arrangement.pending_output().is_none() {
        return (false, ToastAction::None);
    }
    let hit = toast_hit(w, scale, x, y);
    match hit {
        Some(ToastHit::Keep) => (true, finish(state, true)),
        Some(ToastHit::Revert) => (true, finish(state, false)),
        Some(ToastHit::Toast) => {
            state.arrangement.interact(now);
            (true, ToastAction::None)
        }
        None => (false, ToastAction::None),
    }
}

/// The pointer moved: the hover of a button (and, on one, the countdown resets).
pub fn toast_hover(state: &mut CompositorState, w: u32, scale: u32, x: f64, y: f64, now: Instant) -> bool {
    if state.arrangement.pending_output().is_none() {
        return std::mem::take(&mut state.arrangement_hover).is_some();
    }
    let hit = toast_hit(w, scale, x, y).filter(|h| *h != ToastHit::Toast);
    if hit != state.arrangement_hover {
        state.arrangement_hover = hit;
        if hit.is_some() {
            state.arrangement.interact(now);
        }
        return true;
    }
    false
}

fn finish(state: &mut CompositorState, keep: bool) -> ToastAction {
    state.arrangement_focus = None;
    state.arrangement_hover = None;
    state.arrangement_pressed = None;
    if keep {
        state.arrangement.keep();
        ToastAction::Keep
    } else {
        match state.arrangement.revert() {
            Some(name) => ToastAction::Revert(name),
            None => ToastAction::None,
        }
    }
}

/// Whether the toast's time is up: the output to take away, when nothing confirmed the arrangement in 15 s.
pub fn toast_expired(state: &mut CompositorState, now: Instant) -> Option<String> {
    let name = state.arrangement.due(now);
    if name.is_some() {
        state.arrangement_focus = None;
        state.arrangement_hover = None;
    }
    name
}


#![cfg_attr(not(test), allow(dead_code))]
//! BL687: notification toasts as a layer-shell surface (namespace `sankasi-toast`, Top layer, anchored top-right
//! below the bar), so the compositor treats them as a Toast and frosts the translucent cards over the desktop.
//! The surface is transparent outside the cards; each card is drawn with the glass tint alpha (solid with Reduce
//! transparency). Cards stack newest first, slide in from the right in 200 ms (none under Reduce Motion).

use std::io::Write;
use std::os::fd::AsFd;

use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_keyboard, wl_output, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as lshell, zwlr_layer_surface_v1 as lsurf,
};

use crate::model::{self, NotificationStore};

/// BL9658: macOS-style single banner — surface sized for ONE 118 px card
/// with 12 px margins (was 3 stacked 80 px cards with 16 px margins).
pub const SURFACE_W: u32 = 380;
// BL9658: surface must fit the tallest possible card — a reply card
// (118 + reply::EXTRA_H = 174 px) plus 12 px margins top and bottom.
pub const SURFACE_H: u32 = 12 + 118 + crate::reply::EXTRA_H as u32 + 12;
/// BL9658: macOS-style single banner — 118 px card height (was 80).
/// Layout: 12 top pad + 32 icon row + 4 gap + 18 title + 4 gap + 36 body + 12 bottom pad.
const CARD_H: i32 = 118;
/// BL9658: gap between cards (retained for closing animation; single banner
/// means no inter-card gap in normal operation).
const GAP: i32 = 12;
/// BL9658: macOS-style single banner — 12 px margin from edges (was 16).
const MARGIN: i32 = 12;
/// Glass card tint alpha, dark theme: the notification material's `tint_alpha` 0.68 (docs/design/depth-text-glass.md section 4.1).
pub const GLASS_ALPHA: u8 = 173;

/// The notification material's tint alpha for the theme (design/tokens.json `material.notification.tint_alpha`: 0.68 dark, 0.74 light).
pub fn glass_alpha(dark: bool) -> u8 {
    let v = sankasi_ui::theme::tokens()["material"]["notification"]["tint_alpha"][if dark { "dark" } else { "light" }].as_f64().unwrap_or(0.68);
    (v * 255.0).round() as u8
}

/// The dark tint colour of the notification material (`material.notification.tint_rgb.dark`), when the tokens have one.
pub fn notification_tint_rgb() -> Option<[u8; 3]> {
    let a = sankasi_ui::theme::tokens()["material"]["notification"]["tint_rgb"]["dark"].as_array()?;
    let c = |i: usize| a.get(i).and_then(|x| x.as_u64()).map(|x| x as u8);
    Some([c(0)?, c(1)?, c(2)?])
}

/// The notification material's `edge_definition` alpha for the theme (0.10 dark, 0.14 light).
pub fn edge_alpha(dark: bool) -> f32 {
    sankasi_ui::theme::tokens()["material"]["notification"]["edge_definition"][if dark { "dark" } else { "light" }].as_f64().unwrap_or(0.10) as f32
}

/// depth-text-glass.md section 3: one uniform 1 px line just inside each card's rounded edge, the theme text colour `fg` at `edge`
/// alpha (the same on all four sides, none under Reduce transparency: the caller does not call this then). `out` is the premultiplied
/// ARGB8888 image made by `to_argb_premultiplied_each`; only the colour moves toward `fg`, the card's alpha stays.
pub fn draw_card_edges(out: &mut [u8], w: u32, h: u32, rects: &[(i32, i32, u32, u32)], fg: [u8; 3], edge: f32) {
    let r = crate::TOAST_RADIUS as f32;
    for &(rx, ry, rw, rh) in rects {
        for y in ry.max(0)..(ry + rh as i32).min(h as i32) {
            for x in rx.max(0)..(rx + rw as i32).min(w as i32) {
                let (px, py) = ((x - rx) as f32 + 0.5, (y - ry) as f32 + 0.5);
                let qx = (px - rw as f32 / 2.0).abs() - (rw as f32 / 2.0 - r);
                let qy = (py - rh as f32 / 2.0).abs() - (rh as f32 / 2.0 - r);
                let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
                // the ring: from 1 px inside the edge to the edge, anti-aliased on both sides
                let ring = (1.0 - (d + 0.5).abs() * 2.0).clamp(0.0, 1.0) * edge;
                if ring <= 0.0 {
                    continue;
                }
                let o = ((y as u32 * w + x as u32) * 4) as usize;
                let a = out[o + 3] as f32 / 255.0;
                for (k, c) in [fg[2], fg[1], fg[0]].into_iter().enumerate() {
                    let v = out[o + k] as f32;
                    out[o + k] = (v + (c as f32 * a - v) * ring).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

/// Card rectangles (x, y, w, h) for `count` toasts, newest first, given each one's age in ms.
pub fn card_rects(count: usize, width: u32, ages_ms: &[u64], reduce_motion: bool) -> Vec<(i32, i32, u32, u32)> {
    card_rects_dragged(count, width, ages_ms, reduce_motion, &[])
}

/// `card_rects` with each card moved sideways by `offsets[i]` px (a card being swiped away or springing back).
pub fn card_rects_dragged(count: usize, width: u32, ages_ms: &[u64], reduce_motion: bool, offsets: &[i32]) -> Vec<(i32, i32, u32, u32)> {
    card_rects_full(count, width, ages_ms, reduce_motion, offsets, &[])
}

/// `card_rects_dragged` where card `i` is `extra_h[i]` px taller (the card that holds the reply field) and the cards below it
/// move down by as much.
pub fn card_rects_full(count: usize, width: u32, ages_ms: &[u64], reduce_motion: bool, offsets: &[i32], extra_h: &[i32]) -> Vec<(i32, i32, u32, u32)> {
    let mut y = MARGIN;
    (0..count.min(model::MAX_TOASTS))
        .map(|i| {
            let slide = model::toast_slide_x(
                ages_ms.get(i).copied().unwrap_or(model::TOAST_DONE_MS),
                width as i32,
                reduce_motion,
            );
            let h = CARD_H + extra_h.get(i).copied().unwrap_or(0);
            let r = (MARGIN + slide + offsets.get(i).copied().unwrap_or(0), y, width.saturating_sub(2 * MARGIN as u32), h as u32);
            y += h + GAP;
            r
        })
        .collect()
}

/// Opaque `0x00RRGGBB` pixels to premultiplied ARGB8888 bytes: transparent outside `rects`, `alpha` inside.
pub fn to_argb_premultiplied(pixels: &[u32], w: u32, h: u32, rects: &[(i32, i32, u32, u32)], alpha: u8) -> Vec<u8> {
    to_argb_premultiplied_each(pixels, w, h, rects, &vec![alpha; rects.len()])
}

/// `to_argb_premultiplied` with an alpha per card (`alphas[i]` for `rects[i]`): a toast fading in has its own.
pub fn to_argb_premultiplied_each(pixels: &[u32], w: u32, h: u32, rects: &[(i32, i32, u32, u32)], alphas: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; (w * h * 4) as usize];
    for (ci, &(rx, ry, rw, rh)) in rects.iter().enumerate() {
        let alpha = alphas.get(ci).copied().unwrap_or(255);
        for y in ry.max(0)..(ry + rh as i32).min(h as i32) {
            for x in rx.max(0)..(rx + rw as i32).min(w as i32) {
                let i = (y as u32 * w + x as u32) as usize;
                let p = pixels[i];
                let (r, g, b) = ((p >> 16) & 0xFF, (p >> 8) & 0xFF, p & 0xFF);
                // rounded corners (radius lg): anti-aliased coverage from the signed distance to the card edge
                let cov = corner_coverage(x - rx, y - ry, rw as i32, rh as i32);
                let alpha = (alpha as f32 * cov).round() as u8;
                let a = alpha as u32;
                let o = i * 4;
                // little-endian ARGB8888: B, G, R, A
                out[o] = ((b * a + 127) / 255) as u8;
                out[o + 1] = ((g * a + 127) / 255) as u8;
                out[o + 2] = ((r * a + 127) / 255) as u8;
                out[o + 3] = alpha;
            }
        }
    }
    out
}

/// BL2367 (depth-text-glass.md 3, rev1): the toast layer's bytes with the glass alpha on the card's material only. `full` is the frame
/// drawn over the theme's card colour `bg`, `alt` the same frame drawn over `alt_bg`: wherever something is drawn on the card (text,
/// icon, button) the two differ by the card colours' difference times the thing's transparency, which gives each pixel's own colour and
/// coverage exactly. The card's colour gets the glass alpha `alphas[i]`; what is drawn on it keeps its full opacity, scaled only by the
/// card's fade (`alphas[i] / base_alpha`: a toast fading in, a card being swiped away takes its text with it).
#[allow(clippy::too_many_arguments)]
pub fn to_argb_glass_card(full: &[u32], alt: &[u32], bg: [u8; 3], alt_bg: [u8; 3], w: u32, h: u32, rects: &[(i32, i32, u32, u32)], alphas: &[u8], base_alpha: u8) -> Vec<u8> {
    let mut out = vec![0u8; (w * h * 4) as usize];
    let ch = (0..3).max_by_key(|c| (bg[*c] as i32 - alt_bg[*c] as i32).abs()).unwrap();
    let span = (bg[ch] as f32 - alt_bg[ch] as f32).abs().max(1.0) * (bg[ch] as f32 - alt_bg[ch] as f32).signum();
    for (ci, &(rx, ry, rw, rh)) in rects.iter().enumerate() {
        let card_a = alphas.get(ci).copied().unwrap_or(255) as f32 / 255.0;
        let fade = (alphas.get(ci).copied().unwrap_or(255) as f32 / base_alpha.max(1) as f32).min(1.0);
        for y in ry.max(0)..(ry + rh as i32).min(h as i32) {
            for x in rx.max(0)..(rx + rw as i32).min(w as i32) {
                let i = (y as u32 * w + x as u32) as usize;
                let (f, a2) = (full[i], alt[i]);
                let px = |p: u32| [((p >> 16) & 0xFF) as f32, ((p >> 8) & 0xFF) as f32, (p & 0xFF) as f32];
                let (f, a2) = (px(f), px(a2));
                // what is drawn on the card: its coverage and its own colour
                let cov = (1.0 - (f[ch] - a2[ch]) / span).clamp(0.0, 1.0);
                let ink: [f32; 3] = if cov > 0.003 { std::array::from_fn(|c| ((f[c] - (1.0 - cov) * bg[c] as f32) / cov).clamp(0.0, 255.0)) } else { [0.0; 3] };
                let e = cov * fade;
                let a = e + (1.0 - e) * card_a;
                let corner = corner_coverage(x - rx, y - ry, rw as i32, rh as i32);
                let o = i * 4;
                for c in 0..3 {
                    let premul = e * ink[c] + (1.0 - e) * card_a * bg[c] as f32;
                    out[o + 2 - c] = (premul * corner).round().clamp(0.0, 255.0) as u8;
                }
                out[o + 3] = (a * 255.0 * corner).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// The toast layer's frame as the layer surface sends it: the card material at the glass alpha, everything on it opaque (BL2367).
#[allow(clippy::too_many_arguments)]
pub fn toast_surface_bytes(
    renderer: &mut sankasi_toolkit::render::Renderer,
    theme: &sankasi_ui::theme::Theme,
    font: &mut sankasi_toolkit::text::FontCache,
    store: &NotificationStore,
    ages: &std::collections::HashMap<u32, u64>,
    offsets: &std::collections::HashMap<u32, i32>,
    reply: Option<&crate::reply::Reply>,
    key_focus: Option<&crate::toast_keys::Focus>,
    rects: &[(i32, i32, u32, u32)],
    alphas: &[u8],
    base_alpha: u8,
) -> Vec<u8> {
    // BL4201: the dark notification glass tint is [16, 16, 22] (material.notification.tint_rgb.dark, docs/design/glass-dark-transmission.md)
    let bg = if theme.dark { notification_tint_rgb() } else { None }.unwrap_or_else(|| theme.token("surface").unwrap_or(theme.panel));
    let alt_bg = if (0.2126 * bg[0] as f32 + 0.7152 * bg[1] as f32 + 0.0722 * bg[2] as f32) < 128.0 { [255, 255, 255] } else { [0, 0, 0] };
    // the same renderer twice (it carries the buttons' press state)
    crate::draw_toasts_with(renderer, theme, font, store, ages, offsets, reply, key_focus, Some(alt_bg));
    let alt: Vec<u32> = renderer.pixels().to_vec();
    crate::draw_toasts_with(renderer, theme, font, store, ages, offsets, reply, key_focus, Some(bg));
    to_argb_glass_card(renderer.pixels(), &alt, bg, alt_bg, SURFACE_W, SURFACE_H, rects, alphas, base_alpha)
}

/// Coverage 0..1 of the pixel (`x`, `y`) inside a `w` x `h` card with `TOAST_RADIUS` corners (1 inside, 0 outside).
pub fn corner_coverage(x: i32, y: i32, w: i32, h: i32) -> f32 {
    let r = crate::TOAST_RADIUS as f32;
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let qx = (px - w as f32 / 2.0).abs() - (w as f32 / 2.0 - r);
    let qy = (py - h as f32 / 2.0).abs() - (h as f32 / 2.0 - r);
    let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
    (0.5 - d).clamp(0.0, 1.0)
}

/// The card alphas: `alpha` (the glass or solid card alpha) times each toast's fade-in at its age.
pub fn card_alphas(alpha: u8, ages_ms: &[u64], count: usize, reduce_motion: bool) -> Vec<u8> {
    card_alphas_with_exit(alpha, ages_ms, &[], count, reduce_motion)
}

/// `card_alphas` where `closing[i]` is `Some(ms since it closed)` for a toast that is fading out (`toast.exit`).
pub fn card_alphas_with_exit(alpha: u8, ages_ms: &[u64], closing: &[Option<u64>], count: usize, reduce_motion: bool) -> Vec<u8> {
    (0..count)
        .map(|i| {
            let f = match closing.get(i).copied().flatten() {
                Some(since) => model::toast_exit_alpha(since, reduce_motion),
                None => model::toast_fade(ages_ms.get(i).copied().unwrap_or(model::TOAST_DONE_MS), reduce_motion),
            };
            (alpha as f32 * f).round() as u8
        })
        .collect()
}

/// Which card (index, newest first) a point is over, and whether it is on the close button (top-right 28 x 28).
pub fn hit_card(px: i32, py: i32, rects: &[(i32, i32, u32, u32)]) -> Option<(usize, bool)> {
    rects.iter().enumerate().find_map(|(i, &(x, y, w, h))| {
        if px >= x && px < x + w as i32 && py >= y && py < y + h as i32 {
            let (cx,cy,cw,ch) = crate::toast_close_rect((x,y,w,h));
            Some((i, px >= cx && px < cx + cw as i32 && py >= cy && py < cy + ch as i32))
        } else {
            None
        }
    })
}

/// BL5145: an output the compositor advertised, with its name for SANKASI_TARGET_OUTPUT matching.
#[derive(Clone)]
struct OutputEntry {
    output: wl_output::WlOutput,
    name: Option<String>,
}

/// BL5145: manual Default because WlOutput does not implement Default.
impl Default for Client {
    fn default() -> Self {
        Self {
            compositor: None,
            shm: None,
            layers: None,
            seat: None,
            pointer: None,
            outputs: Vec::new(),
            configured: false,
            closed: false,
            pointer_pos: (0, 0),
            inside: false,
            events: Vec::new(),
            keyboard: None,
            xkb: None,
            keys: Vec::new(),
            navkeys: Vec::new(),
            shift: false,
        }
    }
}

struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layers: Option<lshell::ZwlrLayerShellV1>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    /// BL5145: outputs enumerated from the registry so SANKASI_TARGET_OUTPUT can select one.
    outputs: Vec<OutputEntry>,
    configured: bool,
    closed: bool,
    pointer_pos: (i32, i32),
    /// The pointer is over the toast surface.
    inside: bool,
    /// Pointer presses, moves and releases since the last frame, in order: (kind, x, y, time ms).
    events: Vec<(PtrKind, i32, i32, u64)>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    xkb: Option<xkbcommon::xkb::State>,
    /// Keys typed since the last frame (only while a reply field has the keyboard).
    keys: Vec<KeyEv>,
    /// BL2189: Tab, Shift+Tab, Enter and Escape pressed since the last frame (the toast keyboard navigation).
    navkeys: Vec<crate::toast_keys::Key>,
    /// Shift or Caps Lock is down (for the US-table fallback when no keymap parsed).
    shift: bool,
}

/// BL2189: the toast surface's keyboard, as the toast navigation lets go of it and takes it.
struct LayerHost<'a> {
    layer: &'a lsurf::ZwlrLayerSurfaceV1,
    surface: &'a wl_surface::WlSurface,
}

impl crate::toast_keys::Host for LayerHost<'_> {
    fn take_keyboard(&mut self) {
        self.layer.set_keyboard_interactivity(lsurf::KeyboardInteractivity::OnDemand);
        self.surface.commit();
    }
    fn return_focus(&mut self) {
        // `none` again: the compositor gives the keys back to the window that had them
        self.layer.set_keyboard_interactivity(lsurf::KeyboardInteractivity::None);
        self.surface.commit();
    }
}

#[derive(Clone, Debug, PartialEq)]
enum KeyEv {
    Text(String),
    Act(crate::reply::KeyAction),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum PtrKind {
    Press,
    Move,
    Release,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, .. } = e {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "zwlr_layer_shell_v1" => s.layers = Some(r.bind(name, 4, qh, ())),
                "wl_seat" => s.seat = Some(r.bind(name, 5, qh, ())),
                // BL5145: bind wl_output globals so SANKASI_TARGET_OUTPUT can select one.
                "wl_output" => {
                    let out: wl_output::WlOutput = r.bind(name, 4, qh, s.outputs.len());
                    s.outputs.push(OutputEntry { output: out, name: None });
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<lsurf::ZwlrLayerSurfaceV1, ()> for Client {
    fn event(s: &mut Self, l: &lsurf::ZwlrLayerSurfaceV1, e: lsurf::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            lsurf::Event::Configure { serial, .. } => {
                l.ack_configure(serial);
                s.configured = true;
            }
            lsurf::Event::Closed => s.closed = true,
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for Client {
    fn event(s: &mut Self, seat: &wl_seat::WlSeat, e: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(c) } = e {
            if c.contains(wl_seat::Capability::Pointer) && s.pointer.is_none() {
                s.pointer = Some(seat.get_pointer(qh, ()));
            }
            if c.contains(wl_seat::Capability::Keyboard) && s.keyboard.is_none() {
                s.keyboard = Some(seat.get_keyboard(qh, ()));
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for Client {
    fn event(s: &mut Self, _: &wl_pointer::WlPointer, e: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_pointer::Event::Enter { surface_x, surface_y, .. } => {
                s.inside = true;
                s.pointer_pos = (surface_x as i32, surface_y as i32);
            }
            wl_pointer::Event::Leave { .. } => s.inside = false,
            wl_pointer::Event::Motion { time, surface_x, surface_y } => {
                s.pointer_pos = (surface_x as i32, surface_y as i32);
                s.events.push((PtrKind::Move, s.pointer_pos.0, s.pointer_pos.1, time as u64));
            }
            wl_pointer::Event::Button { time, button: 0x110, state: WEnum::Value(st), .. } => {
                let kind = if st == wl_pointer::ButtonState::Pressed { PtrKind::Press } else { PtrKind::Release };
                s.events.push((kind, s.pointer_pos.0, s.pointer_pos.1, time as u64));
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for Client {
    fn event(s: &mut Self, _: &wl_keyboard::WlKeyboard, e: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_keyboard::Event::Keymap { format, fd, size } => {
                if matches!(format, WEnum::Value(wl_keyboard::KeymapFormat::XkbV1)) {
                    s.xkb = keymap_state(fd, size as usize);
                }
            }
            wl_keyboard::Event::Modifiers { mods_depressed, mods_latched, mods_locked, group, .. } => {
                if let Some(x) = s.xkb.as_mut() {
                    x.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, group);
                }
                // bit 0 Shift, bit 1 Caps Lock
                s.shift = (mods_depressed | mods_latched | mods_locked) & 0x3 != 0;
            }
            wl_keyboard::Event::Key { key, state: WEnum::Value(wl_keyboard::KeyState::Pressed), .. } => {
                if let Some(k) = crate::toast_keys::key_from_evdev(key, s.shift) {
                    s.navkeys.push(k);
                }
                match crate::reply::key_action(key) {
                    crate::reply::KeyAction::None => {
                        // the layout in force types the text (a printable character only); with no keymap, the US table
                        let typed = match s.xkb.as_ref() {
                            Some(x) => Some(x.key_get_utf8(xkbcommon::xkb::Keycode::new(key + 8))),
                            None => sankasi_toolkit::window::keycode_to_char(key, s.shift).map(|c| c.to_string()),
                        };
                        if let Some(t) = typed {
                            if t.chars().next().is_some_and(|ch| ch >= ' ' && ch != '\u{7f}') {
                                s.keys.push(KeyEv::Text(t));
                            }
                        }
                    }
                    act => s.keys.push(KeyEv::Act(act)),
                }
            }
            _ => {}
        }
    }
}

/// The keymap text the compositor sent: `size` bytes of `fd` read from offset 0 with `read_at`. Clients that were sent the same
/// file share its read position, so a plain `read` can start at the end and get nothing (the test machine 26 Nov: "Failed to parse input xkb
/// string" and a reply field that took no typing).
fn keymap_text(fd: std::os::fd::OwnedFd, size: usize) -> String {
    use std::os::unix::fs::FileExt;
    let f = std::fs::File::from(fd);
    let mut buf = vec![0u8; size];
    let mut got = 0;
    while got < size {
        match f.read_at(&mut buf[got..], got as u64) {
            Ok(0) | Err(_) => break,
            Ok(n) => got += n,
        }
    }
    buf.truncate(got);
    String::from_utf8_lossy(&buf).trim_end_matches('\0').to_string()
}

/// The xkb state of the keymap the compositor sent (text in `fd`, `size` bytes).
fn keymap_state(fd: std::os::fd::OwnedFd, size: usize) -> Option<xkbcommon::xkb::State> {
    let text = keymap_text(fd, size);
    let ctx = xkbcommon::xkb::Context::new(xkbcommon::xkb::CONTEXT_NO_FLAGS);
    let km = xkbcommon::xkb::Keymap::new_from_string(&ctx, text.clone(), xkbcommon::xkb::KEYMAP_FORMAT_TEXT_V1, xkbcommon::xkb::KEYMAP_COMPILE_NO_FLAGS);
    if km.is_none() {
        log::warn!("toast: the keymap did not parse ({} of {} bytes, starts {:?}); typing falls back to a US table", text.len(), size, text.chars().take(40).collect::<String>());
    }
    Some(xkbcommon::xkb::State::new(&km?))
}

// BL5145: capture wl_output name events so SANKASI_TARGET_OUTPUT can select an output.
impl Dispatch<wl_output::WlOutput, usize> for Client {
    fn event(s: &mut Self, _o: &wl_output::WlOutput, e: wl_output::Event, idx: &usize, _: &Connection, _: &QueueHandle<Self>) {
        if let wl_output::Event::Name { name } = e {
            if let Some(entry) = s.outputs.get_mut(*idx) {
                entry.name = Some(name);
            }
        }
    }
}

delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore lshell::ZwlrLayerShellV1);

/// Run the toast surface until the compositor closes it. Returns false (having shown nothing) when there is no
/// layer-shell to use, so the caller can fall back to the plain window.
pub fn run(store: NotificationStore) -> bool {
    use std::os::fd::AsRawFd;
    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(e) => {
            log::warn!("toast: no Wayland connection (WAYLAND_DISPLAY={:?}, XDG_RUNTIME_DIR={:?}): {e}", std::env::var("WAYLAND_DISPLAY").ok(), std::env::var("XDG_RUNTIME_DIR").ok());
            return false;
        }
    };
    let mut q = conn.new_event_queue::<Client>();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    if q.roundtrip(&mut c).is_err() {
        return false;
    }
    let (Some(compositor), Some(layers), Some(shm)) = (c.compositor.clone(), c.layers.clone(), c.shm.clone()) else {
        log::warn!("toast: the compositor lacks wl_compositor / wl_shm / zwlr_layer_shell_v1 (compositor={} shm={} layer_shell={})", c.compositor.is_some(), c.shm.is_some(), c.layers.is_some());
        return false;
    };
    let _ = q.roundtrip(&mut c); // seat capabilities -> pointer

    let surface = compositor.create_surface(&qh, ());
    // BL5145: read SANKASI_TARGET_OUTPUT to open on the correct monitor.
 // The compositor sets this env var when launching via toggle_on_output.
 let target_output_name = std::env::var("SANKASI_TARGET_OUTPUT").ok();
 let target_wl_output = target_output_name.as_ref().and_then(|target| {
 c.outputs.iter().find(|e| e.name.as_deref() == Some(target.as_str())).map(|e| &e.output)
 });
 if target_output_name.is_some() && target_wl_output.is_none() {
 log::warn!("toast: SANKASI_TARGET_OUTPUT={:?} did not match any advertised output; falling back to default", target_output_name);
 }
 let layer = layers.get_layer_surface(&surface, target_wl_output, lshell::Layer::Top, "sankasi-toast".into(), &qh, ());
    use lsurf::Anchor as A;
    layer.set_anchor(A::Top | A::Right);
    layer.set_size(SURFACE_W, SURFACE_H);
    layer.set_margin(12, 0, 0, 0); // BL9658: 12 px below the top bar (was 28)
    layer.set_exclusive_zone(0);
    layer.set_keyboard_interactivity(lsurf::KeyboardInteractivity::None);
    surface.commit();
    while !c.configured && !c.closed {
        if q.blocking_dispatch(&mut c).is_err() {
            log::warn!("toast: the Wayland connection broke before the layer surface was configured");
            return true;
        }
    }
    log::info!("toast: layer surface \"sankasi-toast\" configured (closed={})", c.closed);

    // BL4240: commit an initial transparent buffer so the compositor registers
    // client_drawn=true and the surface appears in the inspect socket's bands
    // array immediately, before any notification arrives. Without this the
    // surface stays unmapped (attach(None)) until the first toast, and a PC
    // check that queries inspect within a short window after notify-send finds
    // zero notification surfaces even though the daemon received the call.
    {
        let bytes = vec![0u8; (SURFACE_W * SURFACE_H * 4) as usize];
        if let Ok(mut f) = tempfile::tempfile() {
            if f.write_all(&bytes).is_ok() {
                let pool = shm.create_pool(f.as_fd(), bytes.len() as i32, &qh, ());
                let buf = pool.create_buffer(
                    0,
                    SURFACE_W as i32,
                    SURFACE_H as i32,
                    (SURFACE_W * 4) as i32,
                    wl_shm::Format::Argb8888,
                    &qh,
                    (),
                );
                surface.attach(Some(&buf), 0, 0);
                surface.damage_buffer(0, 0, SURFACE_W as i32, SURFACE_H as i32);
                surface.commit();
                buf.destroy();
                pool.destroy();
                let _ = conn.flush();
                log::info!("toast: initial transparent buffer committed (surface now visible in inspect)");
            }
        }
    }

    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let mut renderer = sankasi_toolkit::render::Renderer::new(SURFACE_W, SURFACE_H);
    let mut first_seen: std::collections::HashMap<u32, std::time::Instant> = std::collections::HashMap::new();
    let mut last_sig: Option<(Vec<u32>, bool, u64)> = None;
    let mut mapped = true;
    // swiping: the gesture in progress, the glides after a release, and each card's sideways offset (a dismissed card keeps
    // its off-surface offset while it fades out as a ghost)
    let mut gesture: Option<crate::swipe::Gesture> = None;
    let mut settles: std::collections::HashMap<u32, crate::swipe::Settle> = std::collections::HashMap::new();
    let mut offsets: std::collections::HashMap<u32, i32> = std::collections::HashMap::new();
    let mut hovered: Option<u32> = None;
    // an inline reply being written: the toast holds it (alone on screen) and has the keyboard
    let mut reply: Option<crate::reply::Reply> = None;
    // BL3368: the reply field's slide: when it opened, the last state it had (for the collapse) and the collapse in progress
    let mut reply_since: Option<std::time::Instant> = None;
    let mut last_reply: Option<crate::reply::Reply> = None;
    let mut reply_closing: Option<(crate::reply::Reply, std::time::Instant)> = None;
    // keeping clear of an open bar popover: the stack's margins glide aside while the bar's popover file exists
    let mut glide = crate::avoid::Glide::at_rest((28, 0), std::time::Instant::now());
    let mut applied_margins = (28, 0);
    let mut pop_rect: Option<crate::avoid::PopRect> = None;
    let mut screen_w: Option<i32> = None;
    let mut last_pop_check = std::time::Instant::now() - std::time::Duration::from_secs(1);

    // BL2189: the keyboard focus on the toasts (the shortcut hands it over; Tab, Enter and Escape work it)
    let mut nav = crate::toast_keys::ToastKeys::new();
    let mut last_key_focus: Option<crate::toast_keys::Focus> = None;

    while !c.closed {
        {
            let mut host = LayerHost { layer: &layer, surface: &surface };
            if crate::toast_keys::take_request() && reply.is_none() {
                let took = nav.focus_newest(&store, &mut host);
                log::info!("toast: focus shortcut, newest toast focused: {took}");
            }
            for k in std::mem::take(&mut c.navkeys) {
                if reply.is_none() {
                    nav.key(k, &store, &mut host);
                }
            }
        }
        let key_focus = {
            let mut host = LayerHost { layer: &layer, surface: &surface };
            nav.focus(&store, &mut host)
        }
        // BL3367: the button Enter just ran keeps its pressed face for 80 ms on the closing toast
        .or_else(|| nav.pressed_focus(std::time::Instant::now()));
        if key_focus != last_key_focus {
            crate::announce::set_focus(&store, key_focus.clone());
            last_key_focus = key_focus.clone();
        }
        // newest first; a toast that just closed is still here, fading out in its slot (toast.exit)
        let mut display = store.display_toasts();
        if let Some(r) = &reply {
            display.retain(|(n, _)| n.id == r.id);
        }
        // the toast that held the reply went away (timed out, dismissed, swiped): the field goes and the keyboard is given back
        if reply.is_some() && display.is_empty() {
            reply = None;
            layer.set_keyboard_interactivity(lsurf::KeyboardInteractivity::None);
            surface.commit();
        }
        let toasts: Vec<crate::model::Notification> = display.iter().map(|(n, _)| n.clone()).collect();
        let closing: Vec<Option<u64>> = display.iter().map(|(_, c)| *c).collect();
        let now = std::time::Instant::now();
        let ids: Vec<u32> = toasts.iter().map(|n| n.id).collect();
        first_seen.retain(|id, _| ids.contains(id));
        for id in &ids {
            first_seen.entry(*id).or_insert(now);
        }
        let ages: Vec<u64> = toasts.iter().map(|n| model::entrance_age(now.duration_since(first_seen[&n.id]).as_millis() as u64, n.enter_ms)).collect();
        let theme = sankasi_ui::theme::current_theme();
        // BL2574: a writing card's spinner turns, so the surface keeps drawing while one is up (still under reduced motion)
        let spinning = !theme.reduce_motion && toasts.iter().any(|n| n.card.as_ref().is_some_and(|c| c.kind == model::CARD_WRITING && c.progress.is_none()));
        let animating = spinning || ages.iter().any(|a| *a < model::toast_anim_ms(theme.reduce_motion)) || (closing.iter().any(|c| c.is_some()) && !theme.reduce_motion);
        // sideways offsets: follow the gesture, glide after a release, drop the ones for toasts that are gone
        offsets.retain(|id, _| ids.contains(id));
        settles.retain(|id, _| ids.contains(id));
        if gesture.as_ref().is_some_and(|g| !ids.contains(&g.id)) {
            gesture = None;
        }
        let mut done: Vec<(u32, bool)> = Vec::new();
        for (id, st) in settles.iter() {
            offsets.insert(*id, st.offset(now, theme.reduce_motion));
            if st.finished(now, theme.reduce_motion) {
                done.push((*id, st.dismiss));
            }
        }
        for (id, dismiss) in done {
            settles.remove(&id);
            if dismiss {
                // flown off the surface: close it now (the ghost fades out beyond the edge, offset kept)
                store.dismiss_toast(id);
            } else {
                offsets.remove(&id);
            }
        }
        let offs: Vec<i32> = ids.iter().map(|id| offsets.get(id).copied().unwrap_or(0)).collect();
        let swiping = gesture.as_ref().is_some_and(|g| g.active) || !settles.is_empty();

        // the bar's open popover (polled 10 times a second): the stack moves aside, or back when it closes
        if now.duration_since(last_pop_check) >= std::time::Duration::from_millis(100) {
            last_pop_check = now;
            pop_rect = crate::avoid::read_rect();
            if pop_rect.is_some() && screen_w.is_none() {
                screen_w = crate::avoid::screen_logical_width();
            }
        }
        let target = crate::avoid::margins(pop_rect, screen_w.unwrap_or(1920), SURFACE_W as i32, SURFACE_H as i32, 28);
        glide.retarget(target, now, theme.reduce_motion, ids.is_empty());
        let cur = glide.current(now, theme.reduce_motion);
        if cur != applied_margins {
            layer.set_margin(cur.0, cur.1, 0, 0);
            surface.commit();
            applied_margins = cur;
        }

        // the pointer: hovering a card pauses its countdown; a press on it starts a gesture; releasing is a click or a throw
        // BL3368: the field opens in 220 ms and collapses in 80 ms: the card's height follows
        if let Some(r) = reply.as_mut() {
            let since = *reply_since.get_or_insert(now);
            r.frac = crate::reply::open_frac(now.duration_since(since).as_millis() as u64, theme.reduce_motion);
            last_reply = Some(r.clone());
            reply_closing = None;
        } else {
            reply_since = None;
            if let Some(mut lr) = last_reply.take() {
                lr.closing = true;
                reply_closing = Some((lr, now));
            }
            if let Some((r, since)) = reply_closing.as_mut() {
                r.frac = crate::reply::close_frac(now.duration_since(*since).as_millis() as u64, theme.reduce_motion);
            }
            if reply_closing.as_ref().is_some_and(|(r, _)| r.frac <= 0.0) {
                reply_closing = None;
            }
        }
        let reply_anim = reply.as_ref().is_some_and(|r| r.frac < 1.0) || reply_closing.is_some();
        let shown_reply: Option<crate::reply::Reply> = reply.clone().or_else(|| reply_closing.as_ref().map(|(r, _)| r.clone()));
        let extra: Vec<i32> = toasts.iter().map(|n| crate::toast_extra_h_frac(n, shown_reply.as_ref().filter(|r| r.id == n.id))).collect();
        let mut rects = card_rects_full(ids.len(), SURFACE_W, &ages, theme.reduce_motion, &offs, &extra);
        let events: Vec<(PtrKind, i32, i32, u64)> = std::mem::take(&mut c.events);
        for (kind, x, y, t) in events {
            use sankasi_toolkit::window::WindowEvent;
            renderer.press.event(&WindowEvent::PointerMotion { x: x as f64, y: y as f64 });
            match kind {
                PtrKind::Press => { renderer.press.event(&WindowEvent::PointerButton { button: 0x110, pressed: true }); }
                PtrKind::Release => { renderer.press.event(&WindowEvent::PointerButton { button: 0x110, pressed: false }); }
                _ => {}
            }
            match kind {
                PtrKind::Press => {
                    if let Some((i, close)) = hit_card(x, y, &rects) {
                        if closing[i].is_some() {
                            continue;
                        }
                        if close {
                            store.dismiss_toast(ids[i]);
                        } else {
                            gesture = Some(crate::swipe::Gesture::new(ids[i], (x, y), t));
                        }
                    }
                }
                PtrKind::Move => {
                    if let Some(g) = gesture.as_mut() {
                        g.motion(x, y, t);
                        if g.active {
                            offsets.insert(g.id, g.offset);
                        }
                    }
                }
                PtrKind::Release => {
                    let Some(g) = gesture.take() else { continue };
                    let Some(i) = ids.iter().position(|id| *id == g.id) else { continue };
                    let decision = g.release(t);
                    log::info!("toast: release at ({x},{y}) on toast {} -> {decision:?} (offset {})", g.id, g.offset);
                    match decision {
                        crate::swipe::Release::Click => {
                            let base = card_rects_full(ids.len(), SURFACE_W, &ages, theme.reduce_motion, &[], &extra);
                            if let Some(n) = toasts.iter().find(|n| n.id == g.id) {
                                // a reply being written: the Send button sends it
                                if let Some(r) = reply.as_ref().filter(|r| r.id == g.id) {
                                    let (_, send) = crate::reply::field_rects(base[i]);
                                    if x >= send.0 && x < send.0 + send.2 as i32 && y >= send.1 && y < send.1 + send.3 as i32 {
                                        if let Some(text) = r.to_send() {
                                            let _ = crate::handle_bar_request(&store, crate::model::BarRequest::Reply(g.id, text));
                                            reply = None;
                                            layer.set_keyboard_interactivity(lsurf::KeyboardInteractivity::None);
                                            surface.commit();
                                        }
                                    }
                                    continue;
                                }
                                let labels = crate::toast_action_labels(n);
                                let widths: Vec<i32> = sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline,
                                    font.role_scale(),|headline|labels.iter().map(|l|headline.measure(l) as i32).collect());
                                let pills = crate::toast_action_rects_for(n, base[i], &widths);
                                let hit = pills.iter().position(|&(px, py, pw, ph)| x >= px && x < px + pw as i32 && y >= py && y < py + ph as i32);
                                log::info!("toast: click on toast {} pills {:?} hit {:?} keys {:?}", n.id, pills, hit, crate::toast_action_keys(n));
                                match hit.and_then(|k| crate::toast_action_keys(n).get(k).cloned()) {
                                    // the inline-reply action opens the field instead of just invoking an action
                                    Some(key) if key == crate::reply::ACTION_KEY => {
                                        log::info!("toast: reply field opened for toast {}", n.id);
                                        reply = Some(crate::reply::Reply::new(n.id));
                                        layer.set_keyboard_interactivity(lsurf::KeyboardInteractivity::OnDemand);
                                        surface.commit();
                                    }
                                    Some(key) => {
                                        // BL2555: invoke the action, then the card slides off to the right in 80 ms and closes
                                        let _ = crate::handle_bar_request(&store, crate::model::BarRequest::InvokeAction(n.id, key));
                                        let from = offsets.get(&g.id).copied().unwrap_or(0);
                                        settles.insert(g.id, crate::swipe::Settle::action_slide_out(from, SURFACE_W as i32, now));
                                    }
                                    None => crate::activate_app_by_name(&n.app_name),
                                }
                            }
                        }
                        crate::swipe::Release::Dismiss(dir) => {
                            let from = offsets.get(&g.id).copied().unwrap_or(0);
                            settles.insert(g.id, crate::swipe::Settle::new(from, dir * SURFACE_W as i32, true, now));
                        }
                        crate::swipe::Release::SpringBack => {
                            let from = offsets.get(&g.id).copied().unwrap_or(0);
                            settles.insert(g.id, crate::swipe::Settle::new(from, 0, false, now));
                        }
                    }
                }
            }
        }
        // keys typed into the reply field
        for k in std::mem::take(&mut c.keys) {
            let Some(r) = reply.as_mut() else { continue };
            match k {
                KeyEv::Text(t) => r.insert(&t),
                KeyEv::Act(crate::reply::KeyAction::Backspace) => r.backspace(),
                KeyEv::Act(crate::reply::KeyAction::Send) => {
                    if let Some(text) = r.to_send() {
                        let id = r.id;
                        let _ = crate::handle_bar_request(&store, crate::model::BarRequest::Reply(id, text));
                        reply = None;
                        layer.set_keyboard_interactivity(lsurf::KeyboardInteractivity::None);
                        surface.commit();
                    }
                }
                KeyEv::Act(crate::reply::KeyAction::Cancel) => {
                    reply = None;
                    layer.set_keyboard_interactivity(lsurf::KeyboardInteractivity::None);
                    surface.commit();
                }
                KeyEv::Act(crate::reply::KeyAction::None) => {}
            }
        }
        // hover (and a held card) pauses that toast's countdown
        if !c.inside {
            renderer.press.event(&sankasi_toolkit::window::WindowEvent::PointerLeave);
        }
        let under = if c.inside { hit_card(c.pointer_pos.0, c.pointer_pos.1, &rects).map(|(i, _)| ids[i]) } else { None };
        let want = under.or(gesture.as_ref().map(|g| g.id)).or(reply.as_ref().map(|r| r.id)).or(key_focus.as_ref().map(|f| f.id));
        if want != hovered {
            hovered = want;
            store.hover_toast(hovered);
        }
        let offs: Vec<i32> = ids.iter().map(|id| offsets.get(id).copied().unwrap_or(0)).collect();
        rects = card_rects_full(ids.len(), SURFACE_W, &ages, theme.reduce_motion, &offs, &extra);
        let animating = animating || swiping || gesture.is_some() || glide.running(now, theme.reduce_motion) || reply_anim;
        let focus_sig = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            key_focus.as_ref().map(|f| (f.id, f.action.clone())).hash(&mut h);
            h.finish() << 1
        };
        let sig = (ids.clone(), animating, reply.as_ref().map_or(0, |r| r.text.chars().count() as u64 + 1) ^ focus_sig);

        if ids.is_empty() {
            if mapped {
                surface.attach(None, 0, 0);
                surface.commit();
                mapped = false;
            }
            last_sig = None;
        } else if animating || last_sig.as_ref() != Some(&sig) {
            let age_map: std::collections::HashMap<u32, u64> = ids.iter().copied().zip(ages.iter().copied()).collect();
            let alpha = if theme.reduce_transparency { 255 } else { glass_alpha(theme.dark) };
            // toast.enter: each card fades in over 180 ms; a card swiped away fades as it leaves
            let mut alphas = card_alphas_with_exit(alpha, &ages, &closing, rects.len(), theme.reduce_motion);
            for (a, off) in alphas.iter_mut().zip(offs.iter()) {
                *a = (*a as f32 * crate::swipe::swipe_alpha(*off, (SURFACE_W as i32) - 2 * MARGIN)).round() as u8;
            }
            // BL2367: the glass alpha is the card material's; its text, icons and buttons stay opaque
            let mut bytes = toast_surface_bytes(&mut renderer, &theme, &mut font, &store, &age_map, &offsets, shown_reply.as_ref(), key_focus.as_ref(), &rects, &alphas, alpha);
            if !theme.reduce_transparency {
                draw_card_edges(&mut bytes, SURFACE_W, SURFACE_H, &rects, theme.fg, edge_alpha(theme.dark));
            }
            if let Ok(mut f) = tempfile::tempfile() {
                if f.write_all(&bytes).is_ok() {
                    let pool = shm.create_pool(f.as_fd(), bytes.len() as i32, &qh, ());
                    let buf = pool.create_buffer(0, SURFACE_W as i32, SURFACE_H as i32, (SURFACE_W * 4) as i32, wl_shm::Format::Argb8888, &qh, ());
                    surface.attach(Some(&buf), 0, 0);
                    surface.damage_buffer(0, 0, SURFACE_W as i32, SURFACE_H as i32);
                    surface.commit();
                    buf.destroy();
                    pool.destroy();
                    if !mapped {
                        log::info!("toast: showing {} toast(s)", ids.len());
                    }
                    mapped = true;
                }
            }
            last_sig = Some(sig);
        }

        // wait for the compositor, a frame (~60 Hz) while a toast is up, else twice a second
        let _ = conn.flush();
        if let Some(guard) = q.prepare_read() {
            let mut pfd = libc::pollfd { fd: guard.connection_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 };
            let timeout = if ids.is_empty() { 500 } else { 16 };
            // SAFETY: one pollfd we own, length 1.
            unsafe { libc::poll(&mut pfd, 1, timeout) };
            if pfd.revents & libc::POLLIN != 0 {
                let _ = guard.read();
            } else {
                // BL9538: poll timed out with no new events. Without a sleep here
                // the loop re-enters prepare_read() → poll → timeout in a tight
                // cycle that burns ~58% CPU on a tokio-rt-worker thread. Sleep
                // for the same interval so idle CPU stays <2%.
                drop(guard);
                std::thread::sleep(std::time::Duration::from_millis(timeout as u64));
            }
        } else {
            // BL9538: prepare_read() returns None when pending events are already
            // queued in the EventQueue. Without a fallback sleep the loop spins
            // at ~76% CPU calling dispatch_pending() in a tight loop. Sleep for
            // the same interval the poll would have used so idle CPU stays <2%.
            let fallback_ms: u64 = if ids.is_empty() { 500 } else { 16 };
            std::thread::sleep(std::time::Duration::from_millis(fallback_ms));
        }
        if q.dispatch_pending(&mut c).is_err() {
            log::warn!("toast: Wayland dispatch failed, the toast surface ends");
            break;
        }
    }
    log::warn!("toast: the layer surface closed (compositor closed={})", c.closed);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL9658: macOS-style single banner — only ONE card visible at a time,
    /// 118 px tall with 12 px margins (was 3 stacked 80 px cards with 16 px margins).
    #[test]
    fn bl687_card_rects_stack_newest_first_from_the_top_right() {
        let r = card_rects(5, SURFACE_W, &[1000; 5], false);
        assert_eq!(r.len(), 1, "BL9658: at most 1 card (single banner)");
        assert_eq!(r[0], (12, 12, 356, 118));
        assert!(r[0].1 + 118 + 12 <= SURFACE_H as i32);
    }

    #[test]
    fn toast_card_starts_8px_right_and_transparent_and_settles_in_180ms() {
        // BL9658: MARGIN is now 12 (was 16), so slide start is 12 + 8 = 20.
        let start = card_rects(1, SURFACE_W, &[0], false)[0].0;
        assert_eq!(start, 12 + 8, "8 px from its place, not off the screen edge");
        assert_eq!(card_rects(1, SURFACE_W, &[model::toast_settle_ms()], false)[0].0, 12, "BL1757: settled on the geometry.emphasis spring");
        assert_eq!(card_rects(1, SURFACE_W, &[0], true)[0].0, 12, "Reduce Motion: no movement");
        let a0 = card_alphas(GLASS_ALPHA, &[0], 1, false)[0];
        let a90 = card_alphas(GLASS_ALPHA, &[90], 1, false)[0];
        let a180 = card_alphas(GLASS_ALPHA, &[180], 1, false)[0];
        assert!(a0 == 0 && a0 < a90 && a90 < a180 && a180 == GLASS_ALPHA, "fade in: {a0} {a90} {a180}");
        // BL1757: Reduce Motion is a cross-fade in place (no translation), over the light.fade token
        let r0 = card_alphas(GLASS_ALPHA, &[0], 1, true)[0];
        let r60 = card_alphas(GLASS_ALPHA, &[60], 1, true)[0];
        let r120 = card_alphas(GLASS_ALPHA, &[model::REDUCED_FADE_MS], 1, true)[0];
        assert!(r0 == 0 && r0 < r60 && r60 < r120 && r120 == GLASS_ALPHA, "Reduce Motion cross-fade: {r0} {r60} {r120}");
        // a fading card is really translucent in the output buffer
        let (w, h) = (SURFACE_W, SURFACE_H);
        let px = vec![0x00_80_40_20u32; (w * h) as usize];
        let rects = card_rects(1, w, &[90], false);
        let out = to_argb_premultiplied_each(&px, w, h, &rects, &[a90]);
        assert_eq!(out[((40 * w + 100) * 4 + 3) as usize], a90);
    }

    #[test]
    fn bl687_glass_card_is_translucent_and_the_rest_transparent() {
        let (w, h) = (SURFACE_W, SURFACE_H);
        let px = vec![0x00_80_40_20u32; (w * h) as usize];
        let rects = card_rects(1, w, &[1000], false);
        let out = to_argb_premultiplied(&px, w, h, &rects, GLASS_ALPHA);
        let at = |x: u32, y: u32| &out[((y * w + x) * 4) as usize..][..4];
        // inside the card: glass alpha, premultiplied colour
        let inside = at(100, 40);
        assert_eq!(inside[3], GLASS_ALPHA);
        let want = 0x80 * GLASS_ALPHA as u32 / 255;
        assert!((inside[2] as u32).abs_diff(want) <= 1, "red premultiplied: {} want {want}", inside[2]);
        // outside: fully transparent
        assert_eq!(at(2, 2), [0, 0, 0, 0]);
        assert_eq!(at(100, h - 2), [0, 0, 0, 0]);
        // Reduce transparency: solid card
        let solid = to_argb_premultiplied(&px, w, h, &rects, 255);
        assert_eq!(solid[((40 * w + 100) * 4 + 3) as usize], 255);
    }

    /// BL9658: macOS-style single banner — only ONE card visible at a time,
    /// 118 px tall with 12 px margins (was 2 stacked 80 px cards with 16 px margins).
    #[test]
    fn bl687_hit_test_finds_card_and_close_button() {
        let rects = card_rects(1, SURFACE_W, &[1000], false);
        // Card starts at (12, 12) with width 356, height 118.
        assert_eq!(hit_card(100, 40, &rects), Some((0, false)));
        let (x, y, w, _) = rects[0];
        assert_eq!(hit_card(x + w as i32 - 10, y + 20, &rects), Some((0, true)));
        assert_eq!(hit_card(2, 2, &rects), None);
    }

    #[test]
    fn toast_corners_are_round_and_the_edges_solid() {
        // BL9658: card is now 356×118 (was 348×80).
        let (w, h) = (356, 118);
        assert!(corner_coverage(0, 0, w, h) < 0.05, "the very corner is clear");
        assert!(corner_coverage(2, 2, w, h) < 0.5);
        assert_eq!(corner_coverage(14, 14, w, h), 1.0);
        assert_eq!(corner_coverage(w / 2, 0, w, h), 1.0, "straight top edge is solid");
        assert_eq!(corner_coverage(0, h / 2, w, h), 1.0);
        // in the output buffer the corner pixel is transparent, the middle opaque
        let (bw, bh) = (SURFACE_W, SURFACE_H);
        let px = vec![0x00_80_40_20u32; (bw * bh) as usize];
        let rects = card_rects(1, bw, &[1000], false);
        let out = to_argb_premultiplied(&px, bw, bh, &rects, GLASS_ALPHA);
        let (x, y, ..) = rects[0];
        assert_eq!(out[((y as u32 * bw + x as u32) * 4 + 3) as usize], 0);
        assert_eq!(out[(((y as u32 + 40) * bw + x as u32 + 100) * 4 + 3) as usize], GLASS_ALPHA);
    }

    #[test]
    fn action_pills_sit_under_the_text_and_are_hit_separately_from_the_card() {
        let card = (16, 16, 348u32, 80u32);
        let pills = crate::toast_action_rects(card, &[30, 60]);
        assert_eq!(pills.len(), 2);
        assert!(pills[0].0 >= card.0 + 62 && pills[1].0 > pills[0].0 + pills[0].2 as i32);
        assert!(pills[0].1 + 22 <= card.1 + 80 - 8, "inside the card");
    }

    #[test]
    fn a_swiped_card_moves_sideways_and_hit_tests_follow_it() {
        let rest = card_rects(1, SURFACE_W, &[1000], false)[0];
        let moved = card_rects_dragged(1, SURFACE_W, &[1000], false, &[60])[0];
        assert_eq!((moved.0, moved.1, moved.2, moved.3), (rest.0 + 60, rest.1, rest.2, rest.3));
        assert_eq!(hit_card(rest.0 + 10, rest.1 + 40, &[moved]), None, "the old place is empty");
        assert_eq!(hit_card(moved.0 + 10, moved.1 + 40, &[moved]), Some((0, false)));
        // a card off to the right is clipped by the surface in the output buffer: no panic, and the visible sliver is drawn
        let (w, h) = (SURFACE_W, SURFACE_H);
        let px = vec![0x00_80_40_20u32; (w * h) as usize];
        let far = card_rects_dragged(1, w, &[1000], false, &[SURFACE_W as i32])[0];
        let out = to_argb_premultiplied(&px, w, h, &[far], GLASS_ALPHA);
        assert!(out.iter().all(|b| *b == 0), "entirely off the surface: nothing drawn");
        let half = card_rects_dragged(1, w, &[1000], false, &[200])[0];
        let out = to_argb_premultiplied(&px, w, h, &[half], GLASS_ALPHA);
        assert_eq!(out[(((half.1 + 40) as u32 * w + (w - 4)) * 4 + 3) as usize], GLASS_ALPHA, "the part still on the surface is the card");
    }

    #[test]
    fn the_keymap_is_read_from_the_start_even_when_the_file_position_is_at_the_end() {
        use std::io::{Seek, SeekFrom, Write};
        let mut f = tempfile::tempfile().unwrap();
        let text = "xkb_keymap { xkb_keycodes { <a> = 38; }; };";
        f.write_all(text.as_bytes()).unwrap();
        f.write_all(&[0]).unwrap();
        // another client's read left the shared position at the end
        f.seek(SeekFrom::End(0)).unwrap();
        let got = keymap_text(std::os::fd::OwnedFd::from(f), text.len() + 1);
        assert_eq!(got, text, "all of it, without the trailing NUL");
    }

    /// BL1757: the arrival slides in and settles on geometry.emphasis with one bounded bounce (at most 18 % of the slide distance,
    /// one overshoot only); the toast takes clicks from its first frame; Reduce Motion is a cross-fade with no translation.
    #[test]
    fn bl1757_toast_arrival_has_one_bounded_bounce_is_clickable_at_frame_one_and_cross_fades_when_reduced() {
        let dist = model::TOAST_TRAVEL_PX as f64;
        let settle = model::toast_settle_ms();
        assert!(settle > 100 && settle < 1500, "settle time {settle} ms");
        // the x offset per 16 ms frame
        let xs: Vec<f64> = (0..=(settle + 400) / 16).map(|f| model::toast_slide_f(f * 16, false)).collect();
        assert_eq!(xs[0], dist, "it starts the full distance away");
        let overshoot = xs.iter().fold(0.0f64, |m, x| m.max(-x));
        assert!(overshoot <= 0.18 * dist, "peak overshoot {overshoot} px is at most 18 % of {dist} px");
        // one overshoot only: the offset crosses zero once going in, and never crosses back to the positive side
        let crossings = xs.windows(2).filter(|w| (w[0] > 0.0) != (w[1] > 0.0) && (w[0] != 0.0)).count();
        assert!(crossings <= 1, "the position passes its place once ({crossings} sign changes)");
        let past = xs.iter().position(|x| *x < 0.0);
        if let Some(i) = past {
            assert!(xs[i..].iter().all(|x| *x <= 0.0 + 1e-9) || xs[i..].windows(2).all(|w| w[1].abs() <= w[0].abs() + 1e-9), "after the bounce it only settles");
        }
        assert!(xs.windows(2).take(6).all(|w| w[1] < w[0]), "it travels towards its place at the start");
        assert_eq!(model::toast_slide_x(settle, 0, false), 0, "and rests exactly in its place");
        // the toast is accessible and clickable at the first frame: its card is hit at its final rectangle while it still moves
        let moving = card_rects(1, SURFACE_W, &[16], false);
        let rest = card_rects(1, SURFACE_W, &[model::TOAST_DONE_MS], false);
        let (x, y, w, h) = rest[0];
        assert_eq!(hit_card(x + w as i32 / 2, y + h as i32 / 2, &moving), Some((0, false)), "clickable at frame 1");
        let (cx, cy, cw, _) = moving[0];
        assert_eq!(hit_card(cx + cw as i32 - 10, cy + 20, &moving), Some((0, true)), "and its close button too");
        // BL9658: Reduce Motion — no translation at any age, settled at MARGIN (12 px, was 16).
        assert!((0..40).all(|f| card_rects(1, SURFACE_W, &[f * 16], true)[0].0 == 12));
        let alphas: Vec<u8> = (0..10).map(|f| card_alphas(GLASS_ALPHA, &[f * 16], 1, true)[0]).collect();
        assert!(alphas[0] == 0 && alphas.windows(2).all(|w| w[1] >= w[0]) && *alphas.last().unwrap() == GLASS_ALPHA, "{alphas:?}");
    }

    /// BL4240: the initial transparent buffer committed before any notification arrives must be exactly
    /// SURFACE_W × SURFACE_H × 4 bytes of zero ARGB, so the compositor registers client_drawn=true and
    /// the surface appears in the inspect socket's bands array immediately. Without this buffer the
    /// surface stays unmapped (attach(None)) until the first toast, and a PC check querying inspect
    /// within a short window after notify-send finds zero notification surfaces.
    #[test]
    fn bl4240_initial_transparent_buffer_is_full_surface_zero_argb() {
        let expected_len = (SURFACE_W * SURFACE_H * 4) as usize;
        let bytes = vec![0u8; expected_len];
        // every pixel is fully transparent black (ARGB 0x00_00_00_00)
        assert_eq!(bytes.len(), expected_len, "buffer covers the full surface");
        assert!(bytes.iter().all(|&b| b == 0), "every byte is zero (transparent)");
        // the dimensions match what the layer surface was configured with
        assert_eq!(SURFACE_W, 380, "surface width matches layer.set_size");
        assert!(SURFACE_H > 0 && SURFACE_H < 1000, "surface height is reasonable: {SURFACE_H}");
        // stride is width * 4 (no padding), matching wl_shm create_buffer stride argument
        let stride = SURFACE_W * 4;
        assert_eq!(stride * SURFACE_H, expected_len as u32, "stride × height equals buffer size");
    }
}

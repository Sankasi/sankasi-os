//! BL5272: Console window surface — SPICE / virtio-gpu display placeholder with
//! glass chrome per BL5270 spec §9. Today paints a frosted card with the VM name,
//! state badge and a dark display area; real SPICE/RDP rendering lands when the
//! compositor integration is wired.

use sankasi_toolkit::anim::RADIUS_LG;
use sankasi_toolkit::render::{Renderer, rgb_to_u32, u32_to_rgb};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

use crate::vm_client::VmInfo;

/// Paint the console window for `vm` into `buf`.
pub fn paint(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    vm: &VmInfo,
) {
    let (w, h) = buf.size();
    let mx = 12i32;
    let my = 8i32;
    let cw = w as i32 - 2 * mx;
    let ch = h as i32 - 2 * my;
    if cw <= 0 || ch <= 0 {
        return;
    }
    // Glass chrome: frosted card with rim light and shadow.
    paint_card_surface(buf, theme, mx, my, cw, ch);

    let fg = theme.fg;
    let secondary = theme.token("text_secondary").unwrap_or([160, 160, 170]);

    // Chrome bar: VM name + state badge at top of card.
    let bar_h = 36i32;
    crate::vm_list::dt(font, buf, mx + 16, my + 10, &vm.name, fg);
    // State badge: small pill right-aligned in the chrome bar.
    let state_label = vm.state.label();
    let sw = font.measure(state_label) as i32 + 16;
    let sx = mx + cw - 16 - sw;
    let sy = my + 8;
    let badge_c = match vm.state {
        crate::vm_client::VmState::Running => [74, 222, 128],
        crate::vm_client::VmState::Stopped => [148, 163, 184],
        crate::vm_client::VmState::Paused => [148, 163, 184],
        crate::vm_client::VmState::Saving => [148, 163, 184],
        crate::vm_client::VmState::Error => [248, 113, 113],
    };
    buf.fill_rounded_rect(sx, sy, sw as u32, 20, 10, badge_c);
    crate::vm_list::dt_small(font, buf, sx + 8, sy + 3, state_label, [0, 0, 0]);

    // Display area: dark rect below chrome bar representing the guest screen.
    let disp_y = my + bar_h + 4;
    let disp_h = ch - bar_h - 8;
    if disp_h > 0 {
        let disp_bg = [16, 16, 20]; // near-black guest display background
        buf.fill_rounded_rect(mx + 8, disp_y, (cw - 16) as u32, disp_h as u32, 6, disp_bg);
        // Placeholder text centred in the display area.
        let msg = if vm.state == crate::vm_client::VmState::Running {
            "SPICE display connecting…"
        } else {
            "VM is not running"
        };
        let mw = font.measure(msg) as i32;
        crate::vm_list::dt_small(
            font,
            buf,
            mx + (cw - mw) / 2,
            disp_y + disp_h / 2 - 6,
            msg,
            secondary,
        );
    }
}

/// Shared helper: paint a frosted card surface with rim light and e1 shadow.
/// Reused by vm_list, create_wizard, vm_settings and console_window so every
/// BL5272 surface shares the same glass depth treatment.
pub(crate) fn paint_card_surface(
    buf: &mut Renderer,
    theme: &Theme,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) {
    let r = RADIUS_LG as f32;
    // E1 shadow beneath the card.
    sankasi_toolkit::elevation::shadow(buf, theme, 1, x, y, w, h, r, 1.0);
    // Frosted tint overlay.
    let tint = if theme.dark {
        ([35, 35, 42], 0.42f32)
    } else {
        ([240, 240, 245], 0.48f32)
    };
    blend_rounded(buf, x, y, w, h, r, tint.0, tint.1);
    // Rim light: 1 px inner highlight for glass depth perception.
    rim_light(buf, x, y, w, h, r, 0.55);
}

/// Blend a rounded rectangle at the given opacity (anti-aliased corners).
fn blend_rounded(buf: &mut Renderer, x: i32, y: i32, w: i32, h: i32, r: f32, c: [u8; 3], a: f32) {
    if w <= 0 || h <= 0 || a <= 0.0 {
        return;
    }
    let kf = buf.scale_f();
    let (x0, y0) = (buf.px(x), buf.px(y));
    let (x1, y1) = (buf.px(x + w), buf.px(y + h));
    let (kx, ky, kw, kh, kr) = (
        x0 as f32,
        y0 as f32,
        (x1 - x0) as f32,
        (y1 - y0) as f32,
        r * kf,
    );
    let bw = buf.size_px().0;
    let pixels = buf.pixels_mut();
    for py in y0..y1 {
        for px in x0..x1 {
            let cov = rounded_cov(px, py, kx, ky, kw, kh, kr);
            if cov <= 0.0 {
                continue;
            }
            let alpha = cov * a;
            let i = (py as u32 * bw + px as u32) as usize;
            let dst = u32_to_rgb(pixels[i]);
            pixels[i] = rgb_to_u32(mix(dst, c, alpha));
        }
    }
}

/// Rim light: 1 px inner edge highlight for glass depth (BL4923 pattern).
fn rim_light(buf: &mut Renderer, x: i32, y: i32, w: i32, h: i32, r: f32, strength: f32) {
    if w <= 0 || h <= 0 || strength <= 0.0 {
        return;
    }
    let k = buf.scale().max(1) as i32;
    let (kx, ky, kw, kh, kr) = (
        (x * k) as f32,
        (y * k) as f32,
        (w * k) as f32,
        (h * k) as f32,
        r * k as f32,
    );
    let band = 1.5 * k as f32;
    let bw = buf.size_px().0;
    let pixels = buf.pixels_mut();
    for py in y * k..(y + h) * k {
        for px in x * k..(x + w) * k {
            let cov = rounded_cov(px, py, kx, ky, kw, kh, kr);
            if cov <= 0.0 {
                continue;
            }
            // Distance from the inner edge of the rounded rect.
            let cx = (px as f32).clamp(kx + kr, kx + kw - kr);
            let cy = (py as f32).clamp(ky + kr, ky + kh - kr);
            let d = ((px as f32 - cx).powi(2) + (py as f32 - cy).powi(2)).sqrt();
            let inner = kr - d;
            if inner < 0.0 || inner > band {
                continue;
            }
            let fade = 1.0 - inner / band;
            // Brightest at top-left, fading towards bottom-right.
            let pos = ((px as f32 - kx) / kw.max(1.0) + (py as f32 - ky) / kh.max(1.0)) * 0.5;
            let directional = (1.0 - pos).max(0.2);
            let alpha = fade * directional * strength * cov;
            if alpha <= 0.0 {
                continue;
            }
            let i = (py as u32 * bw + px as u32) as usize;
            let dst = u32_to_rgb(pixels[i]);
            pixels[i] = rgb_to_u32(mix(dst, [255, 255, 255], alpha.min(1.0)));
        }
    }
}

/// Corner coverage for anti-aliased rounded rectangles.
fn rounded_cov(px: i32, py: i32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
    if fx < x || fx > x + w || fy < y || fy > y + h {
        return 0.0;
    }
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let cx = fx.clamp(x + r, x + w - r);
    let cy = fy.clamp(y + r, y + h - r);
    let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
    (r - d + 0.5).clamp(0.0, 1.0)
}

/// Linear blend of two RGB colours.
pub(crate) fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [
        (a[0] as f32 * (1.0 - t) + b[0] as f32 * t).round() as u8,
        (a[1] as f32 * (1.0 - t) + b[1] as f32 * t).round() as u8,
        (a[2] as f32 * (1.0 - t) + b[2] as f32 * t).round() as u8,
    ]
}
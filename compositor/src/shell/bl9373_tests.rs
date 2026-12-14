//! BL9373 (astra49/launcher-grid-material): end-to-end composed-frame proof that
//! the launcher grid reads as saturated frost with a uniform 1 px rim on all four
//! sides, no heavy lower edge, and the depth-text-glass §1.2 e3 shadow.
//!
//! The frame is composed through the shipped paths: the client panel tint
//! (material.launcher tint_alpha), the commit edge (glass::liquid_edge_client),
//! the material backdrop preparation (blur + saturation + tint clamp), the e3
//! suspension shadow (layer_shadow_for + motion::draw_shadow) and the premultiplied
//! blit over the blurred backdrop (blit_rgba_scaled_backdrop).
//!
//! Set SANKASI_BL9373_PNG=1 to also write the composed frame to
//! evidence/bl9373-pc5/launcher-composed-after.png for on-machine visual review.

use super::*;
use crate::state::ShellKind;

const W: u32 = 360;
const H: u32 = 280;
const PANEL: (i32, i32, u32, u32) = (80, 60, 200, 160);
const RAD: u32 = 20;

/// Uniform saturated wallpaper with a bright text-like stripe: the hue must
/// transmit through the frost. Uniform so the rim's composed lift is comparable
/// on all four edges (rim alpha != body alpha, so a varying backdrop would make
/// the composed delta differ per edge even for a perfectly uniform rim).
fn wallpaper() -> Vec<u8> {
    let mut px = vec![0u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            let c = if (90..100).contains(&y) && (40..320).contains(&x) { [240u8, 240, 240] } else { [190u8, 60, 50] };
            let i = ((y * W + x) * 4) as usize;
            px[i..i + 3].copy_from_slice(&c);
            px[i + 3] = 255;
        }
    }
    px
}

fn rounded_cover(x: i32, y: i32, w: u32, h: u32, r: u32, fx: f32, fy: f32) -> bool {
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let (qx, qy) = ((fx - cx).abs() - (w as f32 / 2.0 - r as f32), (fy - cy).abs() - (h as f32 / 2.0 - r as f32));
    let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r as f32;
    d <= 0.0
}

/// The launcher client buffer: material tint at tint_alpha over clear, plus one
/// opaque ink line (a label), exactly what draw_popup_chrome_for paints.
fn client_panel(dark: bool) -> Vec<u8> {
    let (pw, ph) = (PANEL.2, PANEL.3);
    let tint = if dark {
        let v = &sankasi_ui::theme::tokens()["material"]["launcher"]["tint_rgb"]["dark"];
        let a = v.as_array().expect("launcher tint_rgb.dark");
        [a[0].as_u64().unwrap() as u8, a[1].as_u64().unwrap() as u8, a[2].as_u64().unwrap() as u8]
    } else {
        sankasi_ui::theme::Theme::light().token("popover").unwrap_or([240, 242, 246])
    };
    let a = glass::material_mode_num("launcher", "tint_alpha", dark).unwrap_or(0.2);
    let mut px = vec![0u8; (pw * ph * 4) as usize];
    for y in 0..ph as i32 {
        for x in 0..pw as i32 {
            if !rounded_cover(x, y, pw, ph, RAD, x as f32 + 0.5, y as f32 + 0.5) { continue; }
            let i = ((y as u32 * pw + x as u32) * 4) as usize;
            let ink = (40..50).contains(&y) && (20..180).contains(&x);
            // BL9373: the client's ONE uniform 1 px white rim at rim_light, on all
            // four sides (draw_popup_chrome_for), premultiplied over the tint.
            let inner = rounded_cover(x - 1, y - 1, pw - 2, ph - 2, RAD.saturating_sub(1), x as f32 - 0.5, y as f32 - 0.5);
            let rim = if !inner {
                glass::material_mode_num("launcher", "rim_light", dark).unwrap_or(0.45)
            } else { 0.0 };
            if ink {
                px[i..i + 3].copy_from_slice(&[240, 240, 240]);
                px[i + 3] = 255;
            } else {
                for c in 0..3 {
                    px[i + c] = (tint[c] as f32 * a * (1.0 - rim) + 255.0 * rim).round() as u8;
                }
                px[i + 3] = ((a * (1.0 - rim) + rim) * 255.0).round() as u8;
            }
        }
    }
    px
}

fn composed_frame(dark: bool) -> Vec<u8> {
    let wp = wallpaper();
    let mut client = client_panel(dark);
    // the commit edge: uniform rim, no bottom shadow (BL9373)
    glass::liquid_edge_client(&mut client, PANEL.2, PANEL.3, "launcher", dark);
    let area = Rect { x: PANEL.0, y: PANEL.1, width: PANEL.2, height: PANEL.3 };
    let (clip, blurred) = glass::blurred_region_cached(0x9373, &wp, W, H, area, 8);
    let mut prepared = (*blurred).clone();
    glass::prepare_material_backdrop(&mut prepared, clip.width, dark, "launcher", None);
    let mut frame = wp.clone();
    let theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
    let shadow_tint = theme.token("shadow").unwrap_or([10, 12, 16]);
    let layers = layer_shadow_for(ShellKind::Launcher, "sankasi-launcher", dark).expect("e3");
    crate::windows::motion::draw_shadow(
        &mut frame, W, H,
        crate::windows::motion::FRect { x: PANEL.0 as f64, y: PANEL.1 as f64, w: PANEL.2 as f64, h: PANEL.3 as f64 },
        crate::windows::motion::ShadowStyle { layers, radius: RAD as f64 },
        shadow_tint, 1, 1.0,
    );
    blit_rgba_scaled_backdrop(&mut frame, W, H, (PANEL.0, PANEL.1),
        (&client, PANEL.2, PANEL.3, 1), 1, Some((clip, &prepared)), true, None);
    frame
}

fn px(frame: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * W + x) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2]]
}

/// BL9373: the composed launcher panel transmits the saturated backdrop hue
/// (not a muted flat slab), wears the same rim on all four sides, has no heavy
/// lower edge, and sits on a visible e3 suspension shadow.
#[test]
fn bl9373_composed_launcher_frame_is_saturated_frost_with_uniform_rim() {
    for dark in [true, false] {
        let frame = composed_frame(dark);
        let (x0, y0, pw, ph) = PANEL;
        let body = px(&frame, (x0 + 100) as u32, (y0 + 100) as u32);
        // saturated transmission: the red wallpaper hue shows through the 0.20 tint
        // (a muted flat slab would sit near the tint's own red of ~40)
        assert!(body[0] > 100,
            "BL9373 (dark={dark}): launcher frost must transmit the saturated backdrop (body red {})", body[0]);
        // the bright stripe transmits muted but present (frost, not clear glass)
        let on_stripe = px(&frame, (x0 + 100) as u32, 95);
        assert!(on_stripe[0] as i32 > body[0] as i32 + 2,
            "BL9373 (dark={dark}): bright backdrop detail must transmit through the frost (stripe {} body {})", on_stripe[0], body[0]);
        // uniform rim: equal whitening over the LOCAL body just inside each edge
        let delta = |e: [u8; 3], b: [u8; 3]| -> i32 {
            (e[0] as i32 - b[0] as i32) + (e[1] as i32 - b[1] as i32) + (e[2] as i32 - b[2] as i32)
        };
        let cx = x0 as u32 + 100;
        let cy = y0 as u32 + 80;
        let top = delta(px(&frame, cx, y0 as u32), px(&frame, cx, y0 as u32 + 6));
        let bottom = delta(px(&frame, cx, (y0 + ph as i32 - 1) as u32), px(&frame, cx, (y0 + ph as i32 - 7) as u32));
        let left = delta(px(&frame, x0 as u32, cy), px(&frame, x0 as u32 + 6, cy));
        let right = delta(px(&frame, (x0 + pw as i32 - 1) as u32, cy), px(&frame, (x0 + pw as i32 - 7) as u32, cy));
        for (name, v) in [("bottom", bottom), ("left", left), ("right", right)] {
            assert!((v - top).abs() <= 6,
                "BL9373 (dark={dark}): rim must be uniform on all four sides (top {top}, {name} {v})");
        }
        // Over a bright light backdrop the white rim is necessarily subtler; the
        // dark look carries the strong luminous contour.
        let min_lift = if dark { 60 } else { 4 };
        assert!(top > min_lift, "BL9373 (dark={dark}): the rim must be a white highlight (got {top})");
        // no heavy lower edge: the band above the rim is plain body, not darkened
        let band = px(&frame, x0 as u32 + 100, (y0 + ph as i32 - 10) as u32);
        let body = px(&frame, x0 as u32 + 100, y0 as u32 + 100);
        for c in 0..3 {
            assert!((band[c] as i32 - body[c] as i32).abs() <= 4,
                "BL9373 (dark={dark}): no bottom inner shading may darken the lower band (channel {c}: {} vs {})", band[c], body[c]);
        }
        // e3 suspension shadow below the panel
        let below = px(&frame, x0 as u32 + 100, (y0 + ph as i32 + 3) as u32);
        let wp = wallpaper();
        let orig = px(&wp, x0 as u32 + 100, (y0 + ph as i32 + 3) as u32);
        let darkening = (orig[0] as i32 - below[0] as i32) + (orig[1] as i32 - below[1] as i32) + (orig[2] as i32 - below[2] as i32);
        assert!(darkening > 20,
            "BL9373 (dark={dark}): e3 contact+ambient shadow must darken under the panel (got {darkening})");
        if std::env::var("SANKASI_BL9373_PNG").as_deref() == Ok("1") && dark {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../evidence/bl9373-pc5");
            std::fs::create_dir_all(&dir).expect("evidence dir");
            let img = image::RgbaImage::from_raw(W, H, frame.clone()).expect("frame buffer");
            img.save(dir.join("launcher-composed-after.png")).expect("save evidence png");
        }
    }
}
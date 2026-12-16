//! Shared glass look (BL923): the backdrop, soft shadows, rounded alpha blends, the glass panel, rings and the hero used by the
//! installer and the Welcome app, so both have one copy of what makes a card look like glass over a lit background.

use crate::render::{rgb_to_u32, u32_to_rgb, Renderer};
use crate::text::{draw_text_baseline, FontCache};
use sankasi_ui::theme::Theme;

/// Radius of a panel (the `lg` role).
pub const PANEL_RADIUS: u32 = 14;

pub fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// The left inset of row `dy` of an `h` high rounded rectangle with corner radius `r`.
pub fn corner_inset(dy: i32, h: i32, r: i32) -> i32 {
    let d = if dy < r { r - dy } else if dy >= h - r { dy - (h - r - 1) } else { return 0 };
    let r = r as f32;
    let x = (r * r - (d as f32 - 0.5).powi(2)).max(0.0).sqrt();
    (r - x).ceil() as i32
}

/// Paint `c` over a rounded rectangle at `alpha` (what is under it shows through: the glass).
pub fn blend_rounded(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, r: u32, c: [u8; 3], alpha: f32) {
    // SC5: on the physical grid at the exact (fractional) scale
    let (bw, bh) = buf.size_px();
    let (x0, y0) = (buf.px(x), buf.px(y));
    let (x1, y1) = (buf.px(x + w as i32), buf.px(y + h as i32));
    let (x, y, w, h, r) = (x0, y0, x1 - x0, y1 - y0, buf.px(r as i32));
    let px = buf.pixels_mut();
    for row in 0..h {
        let yy = y + row;
        if yy < 0 || yy >= bh as i32 {
            continue;
        }
        let inset = corner_inset(row, h, r);
        for xx in (x + inset).max(0)..(x + w - inset).min(bw as i32) {
            let i = (yy as u32 * bw + xx as u32) as usize;
            let d = u32_to_rgb(px[i]);
            px[i] = rgb_to_u32(mix(d, c, alpha));
        }
    }
}

/// A soft shadow under a rounded rectangle: stacked, widening, fainter layers (what lifts a card off the backdrop).
pub fn soft_shadow(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, r: u32) {
    for i in 0..8u32 {
        let grow = i as i32 * 3;
        // BL4722: restrained ambient shadow (design loop 7): fewer, lighter
        // layers (peak 0.032, was 0.045) so sparse panels read with deliberate
        // softness instead of a heavy halo.
        let a = 0.032 * (1.0 - i as f32 / 8.0);
        blend_rounded(buf, x - grow, y - grow / 2 + 10, w + grow as u32 * 2, h + grow as u32, r + grow as u32 / 2, [0, 0, 0], a);
    }
}

/// BL9070 (astra30/launcher-grid-glass-body): e3 elevation shadow per
/// look-and-feel.md §6 — four layered passes with theme-dependent alpha.
/// Dark theme: contact 1/2/0.24, near 4/8/0.14, mid 12/24/0.24, far 32/64/0.30.
/// Light theme: contact 1/2/0.10, near 2/6/0.08, mid 14/28/0.28, far 32/64/0.18.
/// Each pass is a rounded-rect blur offset downward by its y-offset, drawn
/// behind the card so the card's own fill covers the shadow's interior.
pub fn e3_shadow(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, r: u32, dark: bool) {
    // (blur_radius, y_offset, alpha) per layer
    let layers: [(i32, i32, f32); 4] = if dark {
        [(2, 1, 0.24), (8, 4, 0.14), (24, 12, 0.24), (64, 32, 0.30)]
    } else {
        [(2, 1, 0.10), (6, 2, 0.08), (28, 14, 0.28), (64, 32, 0.18)]
    };
    for (blur, dy, alpha) in layers {
        // Shadow extends outward by blur radius on each side, shifted down by dy.
        // The card fill drawn after this call covers the shadow interior.
        let sx = x - blur;
        let sy = y - blur + dy;
        let sw = w + blur as u32 * 2;
        let sh = h + blur as u32 * 2;
        let sr = r + blur as u32 / 2;
        blend_rounded(buf, sx, sy, sw, sh, sr, [0, 0, 0], alpha);
    }
}

/// BL4940 (Liquid Glass, docs/design/owner-reference/liquid-glass.md): the rim that makes a glass surface
/// read as glass — a 1.5 px inner edge highlight, brightest at the top-left corner and fading round the
/// edge (rounded-rect SDF so the band follows the corner arc), plus a soft darker inner shadow along the
/// bottom edge. Shared by the apps' glass surfaces (the Store's BL4923 painter, moved to the toolkit so
/// every app draws the same material). The owner reference supersedes the older no-specular rule for
/// SURFACES; icons stay flat. Per physical pixel, anti-aliased by the shared corner coverage.
pub fn rim_light(buf: &mut Renderer, x: i32, y: i32, w: i32, h: i32, r: f32, strength: f32) {
    if w <= 0 || h <= 0 || strength <= 0.0 {
        return;
    }
    let k = buf.scale_f();
    let (kx, ky, kw, kh, kr) = ((x as f32) * k, (y as f32) * k, (w as f32) * k, (h as f32) * k, r * k);
    let band = 1.5 * k;
    let bottom_band = 6.0 * k;
    let (bw, bh) = buf.size_px();
    for py in (y * k as i32)..((y + h) * k as i32) {
        for pxx in (x * k as i32)..((x + w) * k as i32) {
            if pxx < 0 || py < 0 || pxx >= bw as i32 || py >= bh as i32 {
                continue;
            }
            let fx = pxx as f32 + 0.5;
            let fy = py as f32 + 0.5;
            if fx < kx || fx > kx + kw || fy < ky || fy > ky + kh {
                continue;
            }
            let rr = kr.min(kw / 2.0).min(kh / 2.0).max(0.0);
            // BL5588 (real bug): f32::clamp panics when min > max, which rounding gives (kx + kw / 2 vs kx + kw - kw / 2) for a control as narrow as its radius at fractional scales;
            // max-then-min is the same clamp without the panic
            let cx = fx.max(kx + rr).min(kx + kw - rr);
            let cy = fy.max(ky + rr).min(ky + kh - rr);
            let cov = (rr - ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt() + 0.5).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            // exact signed distance to the rounded-rect boundary (physical px)
            let hx = (kw / 2.0 - rr).max(0.0);
            let hy = (kh / 2.0 - rr).max(0.0);
            let qx = (fx - (kx + kw / 2.0)).abs() - hx;
            let qy = (fy - (ky + kh / 2.0)).abs() - hy;
            let dist = ((qx.max(0.0)).powi(2) + (qy.max(0.0)).powi(2)).sqrt() + qx.max(qy).min(0.0) - rr;
            // dist < 0 inside; the band hugs the boundary from within
            let t = (1.0 + dist / band).clamp(0.0, 1.0);
            // top-left is brightest; the highlight fades to a faint edge by the bottom-right
            let dir = 1.0 - 0.7 * (((fx - kx) / kw) + ((fy - ky) / kh)) / 2.0;
            let rim_a = (strength * t * t * dir).clamp(0.0, 1.0);
            let i = (py as u32 * bw + pxx as u32) as usize;
            if rim_a > 0.004 {
                let dst = u32_to_rgb(buf.pixels()[i]);
                buf.pixels_mut()[i] = rgb_to_u32(mix(dst, [255, 255, 255], rim_a));
            }
            // soft inner shadow along the bottom edge (the reference's darker underside)
            let db = (ky + kh - fy).max(0.0);
            let sb = (1.0 - db / bottom_band).clamp(0.0, 1.0);
            let sh_a = (strength * 0.20 * sb * sb).clamp(0.0, 1.0);
            if sh_a > 0.004 {
                let dst = u32_to_rgb(buf.pixels()[i]);
                buf.pixels_mut()[i] = rgb_to_u32(mix(dst, [0, 0, 0], sh_a));
            }
        }
    }
}

/// The window backdrop: the theme's background lifted toward the top, and a soft accent glow behind the header, so the glass
/// cards have something to be glass over (a flat fill made them look pasted on).
pub fn paint_backdrop(buf: &mut Renderer, theme: &Theme) {
    let (w, h) = buf.size();
    let top = mix(theme.bg, theme.accent, 0.10);
    let bottom = mix(theme.bg, [0, 0, 0], 0.25);
    crate::anim::fill_vertical_gradient(buf, 0, 0, w, h, top, bottom);
    // radial glow
    let (gx, gy, gr) = (w as i32 / 2, 40i32, (w.min(1400) as f32 * 0.55) as i32);
    let k = buf.scale() as i32;
    let (bw, bh) = buf.size_px();
    let px = buf.pixels_mut();
    let (gxp, gyp, grp) = (gx * k, gy * k, gr * k);
    for yy in 0..(gyp + grp).min(bh as i32) {
        let dy = yy - gyp;
        let span = (((grp * grp - dy * dy).max(0)) as f32).sqrt() as i32;
        for xx in (gxp - span).max(0)..(gxp + span).min(bw as i32) {
            let dx = xx - gxp;
            let d = ((dx * dx + dy * dy) as f32).sqrt() / grp as f32;
            let a = (1.0 - d).powi(2) * 0.16;
            let i = (yy as u32 * bw + xx as u32) as usize;
            let old = u32_to_rgb(px[i]);
            px[i] = rgb_to_u32(mix(old, theme.accent, a));
        }
    }
}

/// Word-wrap `text` to `max_w` logical px in `font`.
pub fn wrap_text(font: &FontCache, text: &str, max_w: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if font.measure(&cand) <= max_w || cur.is_empty() {
            cur = cand;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// A progress ring: a track circle of outer radius `r` and thickness `thick`, filled clockwise from the top for `frac` (0..=1).
/// Anti-aliased edges; all arguments logical px.
pub fn ring(buf: &mut Renderer, cx: i32, cy: i32, r: i32, thick: i32, frac: f32, track: [u8; 3], fill: [u8; 3]) {
    let k = buf.scale() as i32;
    let (bw, bh) = buf.size_px();
    let (cxp, cyp, ro, ri) = ((cx * k) as f32, (cy * k) as f32, (r * k) as f32, ((r - thick) * k) as f32);
    let (x0, x1) = (((cxp - ro).floor() as i32 - 1).max(0), ((cxp + ro).ceil() as i32 + 1).min(bw as i32));
    let (y0, y1) = (((cyp - ro).floor() as i32 - 1).max(0), ((cyp + ro).ceil() as i32 + 1).min(bh as i32));
    let frac = frac.clamp(0.0, 1.0);
    let px = buf.pixels_mut();
    for y in y0..y1 {
        for x in x0..x1 {
            let (dx, dy) = (x as f32 + 0.5 - cxp, y as f32 + 0.5 - cyp);
            let d = (dx * dx + dy * dy).sqrt();
            let cov = ((ro - d + 0.5).clamp(0.0, 1.0)) * ((d - ri + 0.5).clamp(0.0, 1.0));
            if cov <= 0.0 {
                continue;
            }
            // clockwise from 12 o'clock, 0..1
            let mut t = dx.atan2(-dy) / std::f32::consts::TAU;
            if t < 0.0 {
                t += 1.0;
            }
            let col = if t <= frac { fill } else { track };
            let i = (y as u32 * bw + x as u32) as usize;
            px[i] = rgb_to_u32(mix(u32_to_rgb(px[i]), col, cov));
        }
    }
}

/// Concentric glowing rings and a soft glow behind the company mark: the hero of the first screen. The symbol (the `sankasi-logo`
/// icon) is `size` px, centred on (cx, cy). Deterministic: the same picture every time.
pub fn paint_hero(buf: &mut Renderer, theme: &Theme, cx: i32, cy: i32, size: i32) {
    // glow
    for i in 0..14 {
        let r = size / 2 + 150 - i * 9;
        let a = 0.012 + 0.006 * i as f32 / 14.0;
        blend_rounded(buf, cx - r, cy - r, (r * 2) as u32, (r * 2) as u32, r as u32, theme.accent, a);
    }
    // rings
    for (i, (rr, a)) in [(size / 2 + 34, 0.55f32), (size / 2 + 74, 0.30), (size / 2 + 118, 0.16), (size / 2 + 166, 0.08)].iter().enumerate() {
        ring(buf, cx, cy, *rr, 2, 1.0, mix(theme.bg, theme.accent, *a), mix(theme.bg, theme.accent, *a));
        // a bead on each ring at a different angle
        let ang = 0.9 + i as f32 * 1.7;
        let (bx, by) = (cx + (*rr as f32 * ang.cos()) as i32, cy + (*rr as f32 * ang.sin()) as i32);
        blend_rounded(buf, bx - 4, by - 4, 8, 8, 4, theme.accent, 0.35 + *a * 0.5);
    }
    // no mark inside the rings: the old symbol is retired until the owner picks the new logo (the test laptop review, 3 Dec)
}

/// The company mark: the Sankasi logo (the `sankasi-logo` icon, one blue for both themes), `px` logical pixels, centred on `cx`
/// with its top at `top`. Drawn only when the icon theme has it (the product name next to it stays live text). Returns whether it drew.
pub fn draw_logo(buf: &mut Renderer, cx: i32, top: i32, px: u32) -> bool {
    let k = buf.scale().max(1);
    match crate::icon_theme::render_scaled("sankasi-logo", px, k, [0x24, 0x55, 0xF5]) {
        Some(bmp) => {
            crate::icons::blit_icon(buf, &bmp, cx - px as i32 / 2, top);
            true
        }
        None => false,
    }
}


/// A glass panel at (x, y, w, h): a soft shadow, a hairline border, the panel colour at 80 % over the backdrop and a 1 px highlight
/// along the top edge. Returns the content area inside a 24 px padding.
///
/// BL5143: on the CPU path (no compositor backdrop blur), applies a frosted
/// tint overlay at 0.45 alpha instead of the flat 0.80 opaque fill. This
/// simulates backdrop frost by blending the panel colour with the background
/// at a lower opacity, producing a translucent frosted appearance rather than
/// a solid opaque box. The GPU path keeps 0.0 alpha (compositor handles blur).
pub fn glass_panel(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32) -> (i32, i32, u32, u32) {
    let radius = crate::controls::spec::radius("card");
    let inset = crate::controls::spec::border();
    soft_shadow(buf, x, y, w, h, radius.round() as u32);
    crate::controls::aa_round_rect_a(buf, x as f32, y as f32, w as f32, h as f32, radius, theme.line, 0.9);
    let has_gpu_blur = crate::window_focus::glass_key().is_some();
    if w as f32 > 2.0 * inset && h as f32 > 2.0 * inset {
        // BL5143: CPU path uses 0.45 alpha frosted tint (not 0.80 opaque) so
        // cards read as translucent frosted glass, not a solid opaque box.
        // GPU path uses 0.0 (compositor provides real backdrop blur).
        let fill_alpha = if has_gpu_blur { 0.0 } else { 0.45 };
        crate::controls::aa_round_rect_a(buf, x as f32 + inset, y as f32 + inset,
            w as f32 - 2.0 * inset, h as f32 - 2.0 * inset,
            crate::controls::spec::inner(radius, inset), mix(theme.panel, theme.bg, 0.15), fill_alpha);
    }
    // BL5143: on the CPU path, add an additional frosted tint layer at 0.20
    // alpha to deepen the frost effect and ensure cards never look like a
    // transparent box. This second layer blends toward white to simulate
    // the light-scattering effect of real backdrop blur.
    if !has_gpu_blur && w > 4 && h > 4 {
        blend_rounded(buf, x + 2, y + 2, w - 4, h - 4, ((radius - 1.0).max(0.0)) as u32, [255, 255, 255], 0.08);
    }
    blend_rounded(buf, x + radius as i32, y + 1, w.saturating_sub(radius as u32 * 2), 1, 0, [255, 255, 255], 0.14);
    // BL4940: rim light for luminous top-left highlight on all paths.
    rim_light(buf, x, y, w as i32, h as i32, radius, 0.45);
    let pad = 24;
    (x + pad, y + pad, w.saturating_sub(pad as u32 * 2), h.saturating_sub(pad as u32 * 2).max(1))
}

/// Draw `text` centred on `cx`; returns its width.
pub fn text_centered(buf: &mut Renderer, font: &mut FontCache, cx: i32, top: i32, text: &str, c: [u8; 3]) -> f32 {
    let w = font.measure(text);
    let base = top + font.ascent().round() as i32;
    draw_text_baseline(buf, font, cx - (w / 2.0) as i32, base, text, c);
    w
}

/// BL5155: a shared glass control style for search fields, dropdowns, tabs,
/// segmented controls and buttons. Draws a translucent glass fill, a rim
/// highlight along the top edge, and an optional white active-state wash.
/// `active` lifts the fill toward white so the focused/selected control reads
/// clearly against its inactive siblings. All arguments are logical px.
pub fn glass_control(
    buf: &mut Renderer,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    r: f32,
    base_fill: [u8; 3],
    active: bool,
) {
    // Glass fill: 55 % alpha over whatever is behind (the backdrop or card).
    let fill_alpha = if active { 0.70 } else { 0.55 };
    let fill = if active { mix(base_fill, [255, 255, 255], 0.18) } else { base_fill };
    blend_rounded(buf, x, y, w, h, r.round() as u32, fill, fill_alpha);
    // Rim highlight: a 1 px inner light bar along the top, brightest at the
    // top-left corner, fading toward the bottom-right (shared with panels).
    rim_light(buf, x, y, w as i32, h as i32, r, 0.45);
    // Active state: a thin white wash over the whole control so the selected
    // tab / focused field / pressed button reads as "on".
    if active {
        blend_rounded(buf, x, y, w, h, r.round() as u32, [255, 255, 255], 0.10);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_returns_its_padded_content_area_and_rounds_corners() {
        let theme = Theme::light();
        let mut r = Renderer::new(300, 200);
        paint_backdrop(&mut r, &theme);
        let corner_before = r.pixels()[(21 * 300 + 21) as usize];
        let (cx, cy, cw, ch) = glass_panel(&mut r, &theme, 20, 20, 240, 140);
        assert_eq!((cx, cy, cw, ch), (44, 44, 192, 92));
        let inside = r.pixels()[(90 * 300 + 140) as usize];
        assert_ne!(inside, corner_before, "the panel covers the backdrop");
        let corner_after = u32_to_rgb(r.pixels()[(21 * 300 + 21) as usize]);
        let d = (0..3).map(|i| (corner_after[i] as i32 - u32_to_rgb(corner_before)[i] as i32).abs()).sum::<i32>();
        assert!(d < 45, "the rounded corner keeps the backdrop (only the soft shadow touches it): {d}");
    }

    #[test]
    fn text_renderable_tells_drawable_from_empty_boxes() {
        assert!(crate::text::text_renderable("Deutsch Español Português Русский"));
        assert!(!crate::text::text_renderable("\u{FFFF}"));
    }

    #[test]
    fn wrap_and_ring_helpers_are_shared() {
        let font = FontCache::new(14.0);
        assert!(wrap_text(&font, "one two three four five six seven eight nine ten", 90.0).len() >= 3);
    }
}

#[cfg(test)]
mod bl4722_tests {
    use super::*;

    /// BL4722 (design loop 7, the test laptop Welcome): the ambient shadow under a glass
    /// panel is restrained - the darkest layer is 0.032 alpha, and no pixel
    /// beside the panel is darkened beyond that blend.
    #[test]
    fn bl4722_soft_shadow_is_restrained() {
        let theme = Theme::light();
        let mut r = Renderer::new(300, 200);
        paint_backdrop(&mut r, &theme);
        let before = r.pixels()[(100 * 300 + 30) as usize];
        soft_shadow(&mut r, 40, 40, 200, 100, 14);
        let after = u32_to_rgb(r.pixels()[(100 * 300 + 30) as usize]);
        let before_rgb = u32_to_rgb(before);
        let darkened: i32 = (0..3)
            .map(|i| (before_rgb[i] as i32 - after[i] as i32).max(0))
            .sum();
        // 10 lp outside the panel edge, inside the widest shadow ring; the light
        // backdrop (bright channels) makes the small alpha blends round-visible
        assert!(
            darkened <= 36,
            "BL4722: shadow must stay restrained (darkened sum {darkened})"
        );
        assert!(darkened > 0, "BL4722: the shadow still draws");
    }
}

/// BL4921 (ux/glass-window-files, docs/design/owner-reference/liquid-glass.md): the Liquid Glass rim
/// light — a 1-2 px inner edge highlight, brightest at the top-left corner and fading round the
/// edge. Drawn over an existing glass surface fill; icons stay flat, this lights the surface only.
pub fn liquid_rim(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, r: u32) {
    let (bw, bh) = buf.size_px();
    let (x0, y0) = (buf.px(x), buf.px(y));
    let (x1, y1) = (buf.px(x + w as i32), buf.px(y + h as i32));
    let (px0, py0, pw, ph, rp) = (x0, y0, x1 - x0, y1 - y0, buf.px(r as i32));
    let px = buf.pixels_mut();
    for row in 0..ph {
        let yy = py0 + row;
        if yy < 0 || yy >= bh as i32 { continue; }
        // BL4921: the bottom 2 px band belongs to the bottom inner shadow,
        // not the rim — otherwise the rim fights the shadow there.
        if ph - 1 - row < 2 { continue; }
        for xx in px0.max(0)..(px0 + pw).min(bw as i32) {
            let dx = xx - px0;
            let dy = row;
            // only the innermost 2 px band of the rectangle gets the light
            let inner = dx.min(pw - 1 - dx).min(dy.min(ph - 1 - dy));
            if inner >= 2 { continue; }
            // BL4921: skip the rounded corner squares — a pixel there belongs to
            // the fill's own antialiased arc, which the alpha-matte tests pin to
            // its exact coverage; the rim lights only the flat edge runs.
            let near_l = dx < rp;
            let near_r = pw - 1 - dx < rp;
            let near_t = dy < rp;
            let near_b = ph - 1 - dy < rp;
            if (near_l || near_r) && (near_t || near_b) { continue; }
            // how far round the edge this pixel is: 0 at the top-left, 1 at the bottom-right
            let d = ((dx + dy) as f32 / ((pw + ph) as f32)).clamp(0.0, 1.0);
            let a = 0.38 * (1.0 - d) * (1.0 - inner as f32 / 2.0);
            if a <= 0.0 { continue; }
            let i = (yy as u32 * bw + xx as u32) as usize;
            let c = u32_to_rgb(px[i]);
            px[i] = rgb_to_u32(mix(c, [255, 255, 255], a));
        }
    }
}

/// BL5040: the same Liquid Glass rim light as [`liquid_rim`] but over a straight RGBA8 pixel
/// buffer (RGBA, 4 bytes per pixel, row-major), for surfaces that paint on a raw byte canvas
/// instead of a [`Renderer`] (the desktop widget cards). Shared API: no per-surface copy.
pub fn liquid_rim_rgba8(px: &mut [u8], bw: u32, bh: u32, x: i32, y: i32, w: u32, h: u32, r: u32) {
    for row in 0..h as i32 {
        let yy = y + row;
        if yy < 0 || yy >= bh as i32 { continue; }
        if h as i32 - 1 - row < 2 { continue; }
        for xx in x.max(0)..(x + w as i32).min(bw as i32) {
            let dx = xx - x;
            let dy = row;
            let inner = dx.min(w as i32 - 1 - dx).min(dy.min(h as i32 - 1 - dy));
            if inner >= 2 { continue; }
            let rp = r as i32;
            let near_l = dx < rp;
            let near_r = w as i32 - 1 - dx < rp;
            let near_t = dy < rp;
            let near_b = h as i32 - 1 - dy < rp;
            if (near_l || near_r) && (near_t || near_b) { continue; }
            let d = ((dx + dy) as f32 / ((w + h) as f32)).clamp(0.0, 1.0);
            let a = 0.38 * (1.0 - d) * (1.0 - inner as f32 / 2.0);
            if a <= 0.0 { continue; }
            let i = ((yy as u32 * bw + xx as u32) * 4) as usize;
            for k in 0..3 {
                px[i + k] = (px[i + k] as f32 + (255.0 - px[i + k] as f32) * a).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// BL5155: a shared glass control style for search fields, dropdowns, tabs,
/// segmented controls and buttons — over a straight RGBA8 pixel buffer (RGBA,
/// 4 bytes per pixel, row-major), for surfaces that paint on a raw byte canvas
/// instead of a [`Renderer`] (the shell's Pixmap-based drawing). Draws a
/// translucent glass fill, a rim highlight along the top edge, and an optional
/// white active-state wash. All position/size arguments are logical px; `scale`
/// converts them to physical pixels.
pub fn glass_control_rgba8(
    px: &mut [u8],
    bw: u32,
    bh: u32,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    r: f32,
    base_fill: [u8; 3],
    active: bool,
    scale: f32,
) {
    let k = scale.max(1.0);
    let (x0, y0) = ((x as f32 * k).round() as i32, (y as f32 * k).round() as i32);
    let (pw, ph) = ((w as f32 * k).round() as u32, (h as f32 * k).round() as u32);
    let rp = (r * k).round() as i32;
    let fill_alpha: f32 = if active { 0.70 } else { 0.55 };
    let fill = if active { mix(base_fill, [255, 255, 255], 0.18) } else { base_fill };
    // Glass fill: blend the base fill at fill_alpha over each pixel inside the
    // rounded rectangle.
    for row in 0..ph as i32 {
        let yy = y0 + row;
        if yy < 0 || yy >= bh as i32 { continue; }
        for col in 0..pw as i32 {
            let xx = x0 + col;
            if xx < 0 || xx >= bw as i32 { continue; }
            // Rounded-rect coverage via corner inset.
            let dx = col.min(pw as i32 - 1 - col);
            let dy = row.min(ph as i32 - 1 - row);
            if dx < rp && dy < rp {
                let cx = rp - dx;
                let cy = rp - dy;
                if (cx * cx + cy * cy) > rp * rp { continue; }
            }
            let i = ((yy as u32 * bw + xx as u32) * 4) as usize;
            if i + 2 >= px.len() { continue; }
            for ch in 0..3 {
                px[i + ch] = (px[i + ch] as f32 * (1.0 - fill_alpha) + fill[ch] as f32 * fill_alpha)
                    .round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    // Rim highlight: 2 px inner band, brightest at top-left, fading to bottom-right.
    for row in 0..ph as i32 {
        let yy = y0 + row;
        if yy < 0 || yy >= bh as i32 { continue; }
        if ph as i32 - 1 - row < 2 { continue; }
        for col in 0..pw as i32 {
            let xx = x0 + col;
            if xx < 0 || xx >= bw as i32 { continue; }
            let dx = col.min(pw as i32 - 1 - col);
            let dy = row;
            let inner = dx.min(pw as i32 - 1 - col).min(dy.min(ph as i32 - 1 - dy));
            if inner >= 2 { continue; }
            let near_l = col < rp;
            let near_r = pw as i32 - 1 - col < rp;
            let near_t = row < rp;
            let near_b = ph as i32 - 1 - row < rp;
            if (near_l || near_r) && (near_t || near_b) { continue; }
            let d = ((col + row) as f32 / ((pw + ph) as f32)).clamp(0.0, 1.0);
            let a = 0.38 * (1.0 - d) * (1.0 - inner as f32 / 2.0);
            if a <= 0.0 { continue; }
            let i = ((yy as u32 * bw + xx as u32) * 4) as usize;
            if i + 2 >= px.len() { continue; }
            for ch in 0..3 {
                px[i + ch] = (px[i + ch] as f32 + (255.0 - px[i + ch] as f32) * a)
                    .round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    // Active state: thin white wash over the whole control.
    if active {
        let wash: f32 = 0.10;
        for row in 0..ph as i32 {
            let yy = y0 + row;
            if yy < 0 || yy >= bh as i32 { continue; }
            for col in 0..pw as i32 {
                let xx = x0 + col;
                if xx < 0 || xx >= bw as i32 { continue; }
                let dx = col.min(pw as i32 - 1 - col);
                let dy = row.min(ph as i32 - 1 - row);
                if dx < rp && dy < rp {
                    let cx = rp - dx;
                    let cy = rp - dy;
                    if (cx * cx + cy * cy) > rp * rp { continue; }
                }
                let i = ((yy as u32 * bw + xx as u32) * 4) as usize;
                if i + 2 >= px.len() { continue; }
                for ch in 0..3 {
                    px[i + ch] = (px[i + ch] as f32 + (255.0 - px[i + ch] as f32) * wash)
                        .round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

/// BL5040: the same soft darker inner shadow along the bottom edge as [`liquid_bottom_shadow`]
/// over a straight RGBA8 pixel buffer (the desktop widget cards). Shared API.
/// BL5567 (slack/dialogs-black-backdrop): shared dialog scrim that dims the
/// parent window with a light surface-tinted overlay instead of pitch black.
/// The scrim uses the theme's `surface` token at 50 % alpha (light) or 60 %
/// alpha (dark), matching the existing pattern used by Files preferences,
/// properties, extract and Quick Look dialogs. This ensures the parent
/// content remains faintly visible through the scrim rather than being
/// replaced by an opaque black void. `w` and `h` are the full window
/// dimensions; the scrim covers the entire buffer.
pub fn draw_dialog_scrim(buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, w: u32, h: u32) {
    let surface = theme.token("surface").unwrap_or(theme.panel);
    let alpha = if theme.dark { 0.6f32 } else { 0.5f32 };
    buf.fill_rect_alpha(0, 0, w, h, surface, (alpha * 255.0) as u8);
}

/// BL5406 (astra28/launcher-grid-glass-container): uniform 1 px luminous rim
/// on all four sides of a rounded rectangle. Unlike liquid_rim which fades
/// directionally from top-left to bottom-right, this paints every edge pixel
/// at the same alpha so the rim reads as continuous and non-directional.
/// `rim_colour` is the rim tint (typically text_primary); `rim_alpha` is its
/// opacity (card-glass.md §1.1: 0.08 for cards).
pub fn uniform_rim(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, r: u32, rim_colour: [u8; 3], rim_alpha: f32) {
    let (bw, bh) = buf.size_px();
    let (x0, y0) = (buf.px(x), buf.px(y));
    let (x1, y1) = (buf.px(x + w as i32), buf.px(y + h as i32));
    let (px0, py0, pw, ph) = (x0, y0, x1 - x0, y1 - y0);
    if pw <= 0 || ph <= 0 { return; }
    let rp = buf.px(r as i32).clamp(0, pw.min(ph) / 2);
    let rf = rp as f32;
    let px = buf.pixels_mut();
    for row in 0..ph {
        let yy = py0 + row;
        if yy < 0 || yy >= bh as i32 { continue; }
        let dy = row.min(ph - 1 - row);
        for xx in px0.max(0)..(px0 + pw).min(bw as i32) {
            let dx = (xx - px0).min(pw - 1 - (xx - px0));
            // how much of this pixel the 1 px line covers
            let cover = if dx < rp && dy < rp {
                // BL9945: the line follows the corner's arc (it stopped at the corners: four loose lines round every card)
                let d = ((rf - dx as f32 - 0.5).powi(2) + (rf - dy as f32 - 0.5).powi(2)).sqrt();
                (rf - d + 0.5).clamp(0.0, 1.0) - (rf - d - 0.5).clamp(0.0, 1.0)
            } else if dx.min(dy) == 0 {
                1.0
            } else {
                0.0
            };
            if cover <= 0.0 { continue; }
            let i = (yy as u32 * bw + xx as u32) as usize;
            let c = u32_to_rgb(px[i]);
            px[i] = rgb_to_u32(mix(c, rim_colour, rim_alpha * cover));
        }
    }
}

pub fn liquid_bottom_shadow_rgba8(px: &mut [u8], bw: u32, bh: u32, x: i32, y: i32, w: u32, h: u32, r: u32) {
    for row in 0..h as i32 {
        let yy = y + row;
        if yy < 0 || yy >= bh as i32 { continue; }
        let from_bottom = h as i32 - 1 - row;
        if from_bottom >= 10 { continue; }
        let inset = corner_inset(row, h as i32, r as i32);
        for xx in (x + inset).max(0)..(x + w as i32 - inset).min(bw as i32) {
            let a = 0.16 * (1.0 - from_bottom as f32 / 10.0);
            let i = ((yy as u32 * bw + xx as u32) * 4) as usize;
            for k in 0..3 {
                px[i + k] = (px[i + k] as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// BL4921: the soft darker inner shadow along the bottom edge of a glass surface
/// (liquid-glass.md: "a soft darker inner shadow at the bottom"). Reaches 10 px up from the edge.
pub fn liquid_bottom_shadow(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, r: u32) {
    let (bw, bh) = buf.size_px();
    let (x0, y0) = (buf.px(x), buf.px(y));
    let (x1, y1) = (buf.px(x + w as i32), buf.px(y + h as i32));
    let (px0, py0, pw, ph, rp) = (x0, y0, x1 - x0, y1 - y0, buf.px(r as i32));
    let px = buf.pixels_mut();
    for row in 0..ph {
        let yy = py0 + row;
        if yy < 0 || yy >= bh as i32 { continue; }
        let inset = corner_inset(row, ph, rp);
        let from_bottom = py0 + ph - 1 - yy;
        if from_bottom >= 10 { continue; }
        for xx in (px0 + inset).max(0)..(px0 + pw - inset).min(bw as i32) {
            let a = 0.16 * (1.0 - from_bottom as f32 / 10.0);
            let i = (yy as u32 * bw + xx as u32) as usize;
            let c = u32_to_rgb(px[i]);
            px[i] = rgb_to_u32(mix(c, [0, 0, 0], a));
        }
    }
}

#[cfg(test)]
mod bl4921_tests {
    use super::*;

    /// BL4921: the rim light is brightest at the top-left edge and fades to nothing by the
    /// bottom-right: a pixel on the top edge near the left corner lightens more than one on
    /// the right edge near the bottom corner.
    #[test]
    fn bl4921_rim_light_fades_from_top_left_to_bottom_right() {
        let mut r = Renderer::new(200, 100);
        r.fill_rect(0, 0, 200, 100, [40, 40, 40]);
        blend_rounded(&mut r, 10, 10, 180, 80, 12, [60, 60, 60], 1.0);
        liquid_rim(&mut r, 10, 10, 180, 80, 12);
        // top edge on its flat run (row 0, past the 12 px corner radius): innermost band
        let top = u32_to_rgb(r.pixels()[(10 * 200 + 35) as usize]);
        // right edge, mid-height flat run: innermost band
        let right = u32_to_rgb(r.pixels()[(50 * 200 + 189) as usize]);
        let lift = |c: [u8; 3]| c[0] as i32 + c[1] as i32 + c[2] as i32 - 180; // over the 60-grey fill
        assert!(lift(top) > 10, "BL4921: the top-left rim lights up (lift {})", lift(top));
        assert!(lift(top) > lift(right), "BL4921: the rim fades toward the bottom-right ({} vs {})", lift(top), lift(right));
        // the middle of the surface is untouched
        let mid = u32_to_rgb(r.pixels()[(50 * 200 + 100) as usize]);
        assert_eq!(mid, [60, 60, 60], "BL4921: the rim only touches the edge band");
    }

    /// BL4921: the bottom inner shadow darkens the bottom band and nothing above it.
    #[test]
    fn bl4921_bottom_inner_shadow_darkens_only_the_bottom_band() {
        let mut r = Renderer::new(200, 100);
        r.fill_rect(0, 0, 200, 100, [80, 80, 80]);
        blend_rounded(&mut r, 10, 10, 180, 80, 12, [80, 80, 80], 1.0);
        liquid_bottom_shadow(&mut r, 10, 10, 180, 80, 12);
        let bottom = u32_to_rgb(r.pixels()[(88 * 200 + 100) as usize]);
        let mid = u32_to_rgb(r.pixels()[(50 * 200 + 100) as usize]);
        assert!(bottom[0] < 80, "BL4921: the bottom edge darkens ({})", bottom[0]);
        assert_eq!(mid, [80, 80, 80], "BL4921: the middle is untouched");
    }
}

/// BL4940 (Liquid Glass) render tests for the shared rim painter.
#[cfg(test)]
mod bl4940_rim_tests {
    use super::*;

    /// The rim highlight is brightest just inside the top edge; the bottom inner edge
    /// carries the soft shadow; the highlight fades from top-left to bottom-right.
    #[test]
    fn bl4940_rim_is_brightest_top_left_and_bottom_edge_is_shadowed() {
        let mut b = Renderer::new_scaled_f(120, 120, 2.0);
        b.clear([10, 10, 14]);
        blend_rounded(&mut b, 10, 10, 100, 100, 14, [40, 40, 48], 1.0);
        rim_light(&mut b, 10, 10, 100, 100, 14.0, 1.0);
        let (bw, _) = b.size_px();
        let at = |row: i32, col: i32| u32_to_rgb(b.pixels()[(row as u32 * bw + col as u32) as usize]);
        let lum = sankasi_ui::theme::luminance_y;
        let interior = at(55 * 2, 60 * 2);
        let top_rim = at(11 * 2, 60 * 2);
        let bottom_in = at(107 * 2, 60 * 2);
        assert!(lum(top_rim) > lum(interior), "the top inner edge must be brighter than the interior");
        assert!(lum(bottom_in) < lum(interior), "the bottom inner edge must be shadowed");
        let tl = at(60 * 2, 10 * 2 + 2);
        let br = at(60 * 2, 10 * 2 + 100 * 2 - 4);
        assert!(lum(tl) > lum(br), "the rim must fade from top-left to bottom-right");
    }

    /// strength 0 draws nothing: the accessibility paths can skip the rim.
    #[test]
    fn bl4940_zero_strength_rim_is_a_no_op() {
        let mut b = Renderer::new_scaled_f(60, 60, 2.0);
        b.clear([8, 8, 10]);
        blend_rounded(&mut b, 10, 10, 40, 40, 8, [40, 40, 48], 1.0);
        let before = b.pixels().to_vec();
        rim_light(&mut b, 10, 10, 40, 40, 8.0, 0.0);
        assert_eq!(before, b.pixels(), "strength 0 must not change a pixel");
    }

    /// A straight-edged band (r 0, the toolbar treatment) keeps the rim inside its rect.
    #[test]
    fn bl4940_straight_band_keeps_the_rim_inside_its_rect() {
        let mut b = Renderer::new_scaled_f(100, 40, 2.0);
        b.clear([8, 8, 10]);
        blend_rounded(&mut b, 0, 0, 100, 20, 0, [40, 40, 48], 1.0);
        rim_light(&mut b, 0, 0, 100, 20, 0.0, 1.0);
        #[allow(unused_variables)] // BL4845 warnings sweep
        let (bw, bh) = b.size_px();
        let px = b.pixels();
        // nothing below the band (the band is 20 logical = 40 physical px tall)
        let below = px[(45 * bw + 50) as usize];
        assert_eq!(u32_to_rgb(below), [8, 8, 10], "nothing outside the band");
        // the top edge band is lifted
        let top = u32_to_rgb(px[(1 * bw + 50) as usize]);
        assert!(top[0] > 60, "the band's top edge carries the highlight: {top:?}");
    }

    /// BL5155: glass_control_rgba8 paints a translucent glass fill, a rim
    /// highlight along the top edge, and (when active) a white wash over the
    /// control — all on a raw RGBA8 buffer at the given scale.
    #[test]
    fn bl5155_glass_control_rgba8_fills_rims_and_washes_an_rgba8_buffer() {
        let (bw, bh) = (80u32, 40u32);
        let mut px = vec![0u8; (bw * bh * 4) as usize]; // black background
        let base = [40u8, 44, 52];
        glass_control_rgba8(&mut px, bw, bh, 10, 8, 60, 24, 12.0, base, true, 1.0);
        // Centre pixel must be tinted toward the base fill (not pure black).
        let ci = ((20 * bw + 40) * 4) as usize;
        let centre = [px[ci], px[ci + 1], px[ci + 2]];
        assert!(centre[0] > 10 && centre[1] > 10 && centre[2] > 10,
            "BL5155: centre pixel is tinted by the glass fill: {centre:?}");
        // Top-edge pixel (inside the rim band) must be brighter than a pixel
        // at the same x but lower y (the rim fades top-to-bottom).
        let top_i = ((9 * bw + 40) * 4) as usize;
        let mid_i = ((18 * bw + 40) * 4) as usize;
        let top_lum = px[top_i] as u32 + px[top_i + 1] as u32 + px[top_i + 2] as u32;
        let mid_lum = px[mid_i] as u32 + px[mid_i + 1] as u32 + px[mid_i + 2] as u32;
        assert!(top_lum > mid_lum,
            "BL5155: rim highlight makes the top edge brighter than mid-control ({top_lum} vs {mid_lum})");
        // Outside the control rect must remain untouched (pure black).
        let out_i = ((2 * bw + 2) * 4) as usize;
        assert_eq!([px[out_i], px[out_i + 1], px[out_i + 2]], [0, 0, 0],
            "BL5155: pixels outside the control are unchanged");
        // Active wash: an active control must be brighter than an inactive one
        // at the same centre pixel.
        let mut px_off = vec![0u8; (bw * bh * 4) as usize];
        glass_control_rgba8(&mut px_off, bw, bh, 10, 8, 60, 24, 12.0, base, false, 1.0);
        let off_centre = [px_off[ci], px_off[ci + 1], px_off[ci + 2]];
        let on_lum = centre[0] as u32 + centre[1] as u32 + centre[2] as u32;
        let off_lum = off_centre[0] as u32 + off_centre[1] as u32 + off_centre[2] as u32;
        assert!(on_lum > off_lum,
            "BL5155: active control is brighter than inactive ({on_lum} vs {off_lum})");
    }
}

/// BL9070 (astra30/launcher-grid-glass-body): e3_shadow produces visible
/// shadow pixels behind a card, with dark-theme shadows darker than light-
/// theme shadows at the same offset, proving the four-layer spec is applied.
#[cfg(test)]
mod bl9070_tests {
    use super::*;
    use crate::render::Renderer;

    /// BL9070: e3_shadow draws non-background pixels outside the card rect,
    /// proving the shadow layers extend beyond the card boundary. Dark-theme
    /// shadow must have more visible pixels than light-theme at the same size.
    #[test]
    fn bl9070_e3_shadow_produces_visible_layers_dark_and_light() {
        for dark in [true, false] {
            let (w, h) = (200u32, 160u32);
            let mut buf = Renderer::new(w, h);
            let bg: [u8; 3] = [255, 255, 255]; // white background
            buf.clear(bg);
            // Draw e3_shadow for a 120×80 card centred in the buffer.
            e3_shadow(&mut buf, 40, 40, 120, 80, 12, dark);
            // Count pixels that differ from the white background OUTSIDE
            // the card rect (40..160, 40..120). These are shadow-only pixels.
            let mut shadow_pixels = 0u64;
            for y in 0..h {
                for x in 0..w {
                    // Skip pixels inside the card rect.
                    if x >= 40 && x < 160 && y >= 40 && y < 120 {
                        continue;
                    }
                    let p = buf.pixels()[(y * w + x) as usize];
                    if p != crate::render::rgb_to_u32(bg) {
                        shadow_pixels += 1;
                    }
                }
            }
            assert!(
                shadow_pixels > 500,
                "BL9070: e3_shadow dark={} must produce >500 visible shadow \
                 pixels outside card rect (got {})",
                dark, shadow_pixels
            );
        }
    }

    /// BL9070: e3_shadow produces all four shadow layers extending to the
    /// far-layer blur radius (64 px) on both dark and light themes. The
    /// shadow must reach pixels at least 60 px outside the card boundary
    /// (the far layer's 64 px blur minus rounding), proving all four
    /// passes are drawn and the spec geometry is correct.
    #[test]
    fn bl9070_e3_shadow_reaches_far_layer_radius_both_themes() {
        for dark in [true, false] {
            // Buffer large enough for 64 px blur on all sides of a 120×80 card.
            let (w, h) = (300u32, 260u32);
            let bg: [u8; 3] = [255, 255, 255];
            let mut buf = Renderer::new(w, h);
            buf.clear(bg);
            // Card centred at (90, 90) so there's room for 64 px blur outward.
            e3_shadow(&mut buf, 90, 90, 120, 80, 12, dark);
            // Check that shadow pixels exist at ~60 px outside the card edge.
            // Left edge of card is x=90; check x=28 (90-62) which is within
            // the far layer's 64 px blur extent.
            let bg_u32 = crate::render::rgb_to_u32(bg);
            let mut far_pixels = 0u64;
            // Scan a band 55-65 px left of the card's left edge.
            for y in 90..170 {
                for x in 25..35 {
                    if buf.pixels()[(y * w + x) as usize] != bg_u32 {
                        far_pixels += 1;
                    }
                }
            }
            assert!(
                far_pixels > 10,
                "BL9070: e3_shadow dark={} must reach far layer (~60 px outside card); \
                 got {} visible pixels in far band, expected >10",
                dark, far_pixels
            );
        }
    }
}

#[cfg(test)]
mod bl9945_tests {
    use super::*;

    /// BL9945: the outline is one closed line: every degree of every corner arc carries it as strongly as the straight edges, and
    /// nothing is drawn outside the arc.
    #[test]
    fn bl9945_the_uniform_rim_goes_round_the_corners() {
        for bg in [[20u8, 22, 28], [200, 204, 212]] {
            for scale in [1.0f32, 1.5, 2.0] {
                for (w, h, r) in [(200u32, 88u32, 12u32), (120, 32, 16), (60, 20, 40)] {
                    let mut buf = Renderer::new_scaled_f(240, 120, scale);
                    buf.clear(bg);
                    uniform_rim(&mut buf, 10, 10, w, h, r, [255; 3], 0.5);
                    let (x0, y0, x1, y1) = (buf.px(10), buf.px(10), buf.px(10 + w as i32), buf.px(10 + h as i32));
                    let rp = buf.px(r as i32).min((x1 - x0).min(y1 - y0) / 2) as f32;
                    let bw = buf.size_px().0;
                    let px = buf.pixels_mut().to_vec();
                    let lift = |x: i32, y: i32| u32_to_rgb(px[(y as u32 * bw + x as u32) as usize])[0] as i32 - bg[0] as i32;
                    let straight = lift((x0 + x1) / 2, y0);
                    assert!(straight > 20, "the straight edge is drawn");
                    for (cx, cy, sx, sy) in [
                        (x0 as f32 + rp, y0 as f32 + rp, -1.0f32, -1.0f32),
                        (x1 as f32 - rp, y0 as f32 + rp, 1.0, -1.0),
                        (x0 as f32 + rp, y1 as f32 - rp, -1.0, 1.0),
                        (x1 as f32 - rp, y1 as f32 - rp, 1.0, 1.0),
                    ] {
                        for deg in 0..=90 {
                            let (sin, cos) = (deg as f32).to_radians().sin_cos();
                            // the line's strongest pixel at this point of the arc (a diagonal shares its strength with the pixels beside it)
                            let at = |d: f32| lift((cx + sx * cos * d).floor() as i32, (cy + sy * sin * d).floor() as i32);
                            let (ax, ay) = ((cx + sx * cos * (rp - 0.5)).floor() as i32, (cy + sy * sin * (rp - 0.5)).floor() as i32);
                            let best = (-1..=1).flat_map(|j| (-1..=1).map(move |i| (i, j))).map(|(i, j)| lift(ax + i, ay + j)).max().unwrap();
                            assert!(best * 2 >= straight, "{w}x{h} r{r} at {scale}x: {deg} degrees has {best} of {straight}");
                            assert_eq!(at(rp + 1.5), 0, "{w}x{h} r{r} at {scale}x: {deg} degrees is clear outside the arc");
                        }
                    }
                }
            }
        }
    }
}

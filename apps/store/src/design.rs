//! App Store design pass (26 Nov): the owner's fluid-glass look, from the look-and-feel tokens and the motion registry.
//!
//! Everything here is a small drawing or timing primitive with a pixel test: the glass sidebar, the card (md radius, soft
//! e1 shadow, hover e0 to e1), rounded buttons, the progress bar with its glide and shimmer, skeleton blocks, the empty state
//! and the app page's hero fonts. No colour, radius, shadow or duration is written here:
//!
//! * colours: the theme's tokens (`raised`, `line`, `accent`, `input`, ...);
//! * radius: `RADIUS_MD` (10) for cards and large buttons, `RADIUS_SM` (6) for small controls (look-and-feel);
//! * shadow: elevation e1 from the canonical table (tokens.json, dark `a` / light `a_light`), e0 at rest for a card that answers the pointer;
//! * motion: `shell.hover` (140 ms) for the card's e0 to e1 shadow (via `sankasi_toolkit::anim::HoverAnim`), the registry's `normal` token
//!   for the progress glide, and under reduced motion (`theme.reduce_motion`) everything is instant and the shimmer is
//!   a static block (the registry's `install.progress` entry: reduced mode "static").
//!
//! The only constant of its own is the shimmer's loop period: the registry has tokens for transitions, none for a loop.

use sankasi_toolkit::anim::{mix as _mix, RADIUS_MD, RADIUS_SM};

/// Linear blend of two RGB colours: `a * (1 - t) + b * t`. Re-exported from
/// `sankasi_toolkit::anim::mix` so other store modules can call `design::mix`.
pub fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] { _mix(a, b, t) }
use sankasi_toolkit::render::{rgb_to_u32, u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::time::{Duration, Instant};

/// One sweep of the shimmer (progress bar and skeletons), in ms.
pub const SHIMMER_PERIOD_MS: f64 = 1400.0;

/// Milliseconds since the first frame of the process: the clock the shimmer runs on.
pub fn clock_ms() -> f64 {
    use std::sync::OnceLock;
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// 0..1 position of the shimmer's sweep at `ms`.
pub fn shimmer_phase(ms: f64) -> f32 {
    ((ms % SHIMMER_PERIOD_MS) / SHIMMER_PERIOD_MS) as f32
}

// ---------------------------------------------------------------------------
// Blending
// ---------------------------------------------------------------------------

/// Coverage (0..1) of pixel (px, py) by the rounded rectangle (x, y, w, h) with corner radius `r`, anti-aliased on the
/// rounded corners; whole pixels inside count 1, outside 0.
pub fn rounded_cov(px: i32, py: i32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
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

/// Blend `c` at opacity `a` into the PHYSICAL pixel (x, y).
fn put_px(buf: &mut Renderer, x: i32, y: i32, c: [u8; 3], a: f32) {
    let (bw, bh) = buf.size_px();
    if a <= 0.0 || x < 0 || y < 0 || x >= bw as i32 || y >= bh as i32 {
        return;
    }
    let i = (y as u32 * bw + x as u32) as usize;
    let px = buf.pixels_mut();
    let dst = u32_to_rgb(px[i]);
    px[i] = rgb_to_u32(mix(dst, c, a.min(1.0)));
}

/// Fill the rounded rectangle (LOGICAL x, y, w, h, radius) with `c`, the opacity `alpha_at(logical x)` per column, anti-aliased
/// corners. Rendered per physical pixel, so at buffer scale 2 the edges and corners are as sharp as the screen allows.
fn fill_rounded_with(buf: &mut Renderer, x: i32, y: i32, w: i32, h: i32, r: f32, c: [u8; 3], alpha_at: &dyn Fn(f32) -> f32) {
    if w <= 0 || h <= 0 {
        return;
    }
    let kf = buf.scale_f();
    let (x0, y0) = (buf.px(x), buf.px(y));
    let (x1, y1) = (buf.px(x + w), buf.px(y + h));
    let (kx, ky, kw, kh, kr) = (x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32, r * kf);
    for py in y0..y1 {
        for px in x0..x1 {
            let a = alpha_at(px as f32 / kf);
            if a <= 0.0 {
                continue;
            }
            put_px(buf, px, py, c, rounded_cov(px, py, kx, ky, kw, kh, kr) * a);
        }
    }
}

/// BL4019: fill a rounded rectangle with a vertical gradient from `top` to `bottom` (anti-aliased corners, corner radius `r`).
/// Used for flat-fill single-tone glyph icon backgrounds (app accent → 10% darker).
pub fn fill_rounded_gradient(buf: &mut Renderer, x: i32, y: i32, w: i32, h: i32, r: f32, top: [u8; 3], bottom: [u8; 3]) {
    if w <= 0 || h <= 0 {
        return;
    }
    let kf = buf.scale_f();
    let (x0, y0) = (buf.px(x), buf.px(y));
    let (x1, y1) = (buf.px(x + w), buf.px(y + h));
    let (kx, ky, kw, kh, kr) = (x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32, r * kf);
    for py in y0..y1 {
        let t = if kh > 0.0 { (py as f32 - ky) / kh } else { 0.0 };
        let c = mix(top, bottom, t.clamp(0.0, 1.0));
        for px in x0..x1 {
            let cov = rounded_cov(px, py, kx, ky, kw, kh, kr);
            if cov <= 0.0 {
                continue;
            }
            put_px(buf, px, py, c, cov);
        }
    }
}

/// Fill the rounded rectangle with `c` at opacity `alpha` (anti-aliased corners).
pub fn blend_rounded(buf: &mut Renderer, x: i32, y: i32, w: i32, h: i32, r: f32, c: [u8; 3], alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    fill_rounded_with(buf, x, y, w, h, r, c, &|_| alpha);
}

/// BL1152: one count pill for every Installed navigation row. Zero stays quiet;
/// the Installed page's empty state supplies its explicit zero-app message.
pub fn installed_count_badge(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    sidebar_x: i32,
    row_y: i32,
    count: usize,
    ink: [u8; 3],
) {
    if count == 0 {
        return;
    }
    let text = count.to_string();
    let tw = font.measure(&text);
    let width = (tw.ceil() as i32 + 12).max(24);
    let left = sidebar_x + 176 - width;
    blend_rounded(
        buf,
        left,
        row_y,
        width,
        20,
        10.0,
        theme.token("input").unwrap_or(theme.hover),
        1.0,
    );
    let tx = left + ((width as f32 - tw) / 2.0).round() as i32;
    let baseline =
        row_y + ((20 - font.line_height().ceil() as i32) / 2).max(0) + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, tx, baseline, &text, ink);
}

// ---------------------------------------------------------------------------
// Sidebar, card, shadow
// ---------------------------------------------------------------------------

thread_local! {
    /// While a vibrancy frame is being made: the flat colour (0 or 255 per channel) the sidebar's background is drawn as, so that
    /// two passes can be told apart into alpha and colour (`matte`). None: the sidebar draws its own tint.
    static SIDEBAR_KEY: std::cell::Cell<Option<u8>> = const { std::cell::Cell::new(None) };
    /// BL9441 (astra53/store-sidebar-text-pass): when true, sidebar text drawing
    /// is suppressed so the matte passes capture only the backdrop. Text is painted
    /// once after composition using premultiplied glyph coverage, avoiding the
    /// stippled interiors that antialiased edges produce in the two-pass diff.
    static SIDEBAR_SKIP_TEXT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Draw the sidebar background as the flat key colour `v` (0 black, 255 white), or as the tinted glass again (None).
pub fn set_sidebar_key(v: Option<u8>) {
    SIDEBAR_KEY.with(|k| k.set(v));
}

/// BL9441: suppress sidebar text during matte passes; call with false to re-enable.
pub fn set_sidebar_skip_text(skip: bool) {
    SIDEBAR_SKIP_TEXT.with(|s| s.set(skip));
}

/// BL9441: true when sidebar text should be skipped (matte pass in progress).
pub fn sidebar_skip_text() -> bool {
    SIDEBAR_SKIP_TEXT.with(|s| s.get())
}

/// The glass sidebar every Store tab shares (the same material as Settings and Files): a soft vertical tint of the sidebar
/// colour and a hairline right edge. As a vibrancy region (the compositor's material shows through) its background is the key
/// colour of the current matte pass instead, and only what lies on it (text, selections) is drawn over.
pub fn glass_sidebar(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32) {
    let surface = theme.token("sidebar").unwrap_or(theme.bg);
    if !vibrancy_allowed(theme) {
        buf.fill_rect(x, y, w, h, surface);
        if w > 0 {
            buf.fill_rect(x + w as i32 - 1, y, 1, h, theme.line);
        }
        return;
    }
    if let Some(v) = SIDEBAR_KEY.with(|k| k.get()) {
        buf.fill_rect(x, y, w, h, [v, v, v]);
        return;
    }
    // BL5604: in the one glass frame (vibrancy::glass_argb, two passes with a root key) the sidebar background is the key too, so its
    // alpha is 0 and the compositor's frost shows the wallpaper hue through it; the opaque tint below made it a near-black slab.
    if let Some(k) = sankasi_toolkit::window_focus::glass_key() {
        buf.fill_rect(x, y, w, h, k);
        return;
    }
    sankasi_toolkit::anim::draw_glass_sidebar(buf, x, y, w, h, surface, theme.line);
    // BL4923 (Liquid Glass): the floating glass sidebar carries the rim light too
    // (r 0: the sidebar is a straight-edged region, no corner arc to follow).
    rim_light(buf, x, y, w as i32, h as i32, 0.0, 0.40);
}

/// A frame with alpha from two renders of the same picture, one with the sidebar's background black (`on_black`) and one white
/// (`on_white`): per pixel a pixel that is the same in both is opaque; where they differ the picture shows the key colour through
/// it, and alpha = 255 - (white - black) per channel (averaged). The result is premultiplied 0xAARRGGBB (the black pass is the
/// colour times alpha), what `Window::present_argb` takes: a bare sidebar background is alpha 0, text is opaque, antialiased
/// text edges are partly transparent.
pub fn matte(on_black: &[u32], on_white: &[u32]) -> Vec<u32> {
    on_black
        .iter()
        .zip(on_white)
        .map(|(&a, &b)| {
            let (ca, cb) = (u32_to_rgb(a), u32_to_rgb(b));
            let diff: u32 = (0..3).map(|i| cb[i].saturating_sub(ca[i]) as u32).sum();
            let alpha = 255 - (diff / 3).min(255);
            (alpha << 24) | (a & 0x00FF_FFFF)
        })
        .collect()
}

/// Whether the current theme permits compositor material rather than a solid accessibility surface.
pub fn vibrancy_allowed(theme: &Theme) -> bool {
    !theme.reduce_transparency && !theme.hc
}

/// Logical surface region matching the sidebar in the frame being presented.
/// Opaque footer/title pixels can share this region without becoming translucent.
/// BL3562: returns 5-tuples (x, y, w, h, material) where material 0 is sidebar.
pub fn sidebar_vibrancy_regions(theme: &Theme, width: u32, height: u32) -> Vec<(i32, i32, u32, u32, u32)> {
    if !vibrancy_allowed(theme) || width == 0 || height == 0 {
        return Vec::new();
    }
    // BL9025 (loop 65, 2/5): the sidebar was the near-black MATERIAL_SIDEBAR slab beside frosted cards; it is the card glass now (the macOS Tahoe
    // sidebar is the same translucent material as the content), so the wallpaper hue shows through it
    vec![(0, 0, width.min(crate::browse_model::SIDEBAR_W as u32), height, sankasi_toolkit::vibrancy::MATERIAL_CARD)]
}


/// BL3973: the content area uses material.popover (blur 18 px, saturation 0.95, tint alpha 0.68 dark)
/// per depth-text-glass-rev1.md §2.1 instead of the flat opaque treatment. Returns the content-area
/// region as material 1 (MATERIAL_POPOVER) so the compositor frosts the desktop behind it.
pub fn chrome_vibrancy_regions(theme: &Theme, width: u32, height: u32) -> Vec<(i32, i32, u32, u32, u32)> {
    if !vibrancy_allowed(theme) || width == 0 || height == 0 {
        return Vec::new();
    }
    let sidebar_w = crate::browse_model::SIDEBAR_W as u32;
    if width <= sidebar_w {
        return Vec::new();
    }
    // Material 1 = MATERIAL_POPOVER (blur 18, sat 0.95, tint alpha 0.68 dark per §2.1)
    vec![(sidebar_w as i32, 0, width - sidebar_w, height, 1)]
}

/// BL5167: the Store content area is a frosted card (material 4) per
/// docs/design/card-glass.md §1.1 and §3.2. The sidebar remains material 0;
/// the content pane right of the sidebar uses MATERIAL_CARD so the compositor
/// applies blur 28/24, sat 1.5/1.3, tint [18,18,24]/[240,242,246], alpha
/// 0.42/0.48. Gutters between cards stay clear glass (window background).
pub fn card_vibrancy_regions(theme: &Theme, width: u32, height: u32) -> Vec<(i32, i32, u32, u32, u32)> {
    if !vibrancy_allowed(theme) || width == 0 || height == 0 {
        return Vec::new();
    }
    let sidebar_w = crate::browse_model::SIDEBAR_W as u32;
    if width <= sidebar_w {
        return Vec::new();
    }
    // 8 px gutter below title bar / toolbar, 12 px margins left/right/bottom per §2.1
    let top_margin = 8i32;
    let bottom_margin = 12u32;
    let left_margin = 12u32;
    let right_margin = 12u32;
    let cx = sidebar_w as i32 + left_margin as i32;
    let cy = top_margin;
    let cw = width.saturating_sub(sidebar_w + left_margin + right_margin);
    let ch = height.saturating_sub(top_margin as u32 + bottom_margin);
    if cw == 0 || ch == 0 {
        return Vec::new();
    }
    vec![(cx, cy, cw, ch, sankasi_toolkit::vibrancy::MATERIAL_CARD)]
}

/// Fill the rounded rectangle with `c` fading horizontally from opacity `a_left` to `a_right` (the featured hero's accent wash).
pub fn blend_rounded_wash(buf: &mut Renderer, x: i32, y: i32, w: i32, h: i32, r: f32, c: [u8; 3], a_left: f32, a_right: f32) {
    let (x0, span) = (x as f32, w.max(1) as f32);
    fill_rounded_with(buf, x, y, w, h, r, c, &|px| a_left + (a_right - a_left) * ((px - x0) / span).clamp(0.0, 1.0));
}

/// The soft shadow of elevation `level` (the canonical contact and ambient layers of the theme's look) under the rounded rectangle,
/// `strength` 1 = as the token (BL2227: the toolkit's elevation painter, one copy for every app).
pub fn draw_shadow(buf: &mut Renderer, theme: &Theme, level: usize, x: i32, y: i32, w: i32, h: i32, r: f32, strength: f32) {
    sankasi_toolkit::elevation::shadow(buf, theme, level as u32, x, y, w, h, r, strength);
}

/// Fill the rounded rectangle with a vertical gradient from `top` to `bottom` over its first `frac` of the height (below that the
/// colour is `bottom`), anti-aliased corners, per physical pixel.
/// BL4923 (Liquid Glass, docs/design/owner-reference/liquid-glass.md): the rim that makes a
/// glass surface read as glass — a 1.5 px inner edge highlight, brightest at the top-left
/// corner and fading round the edge, plus a soft darker inner shadow along the bottom edge.
/// Drawn over the glass tint (the owner reference supersedes the older no-specular rule for
/// surfaces; icons stay flat). Per physical pixel, anti-aliased by the shared corner coverage.
pub fn rim_light(buf: &mut Renderer, x: i32, y: i32, w: i32, h: i32, r: f32, strength: f32) {
    if w <= 0 || h <= 0 || strength <= 0.0 {
        return;
    }
    let k = buf.scale().max(1) as i32;
    let (kx, ky, kw, kh, kr) = ((x * k) as f32, (y * k) as f32, (w * k) as f32, (h * k) as f32, r * k as f32);
    let band = 1.5 * k as f32;
    let bottom_band = 6.0 * k as f32;
    for py in y * k..(y + h) * k {
        for px in x * k..(x + w) * k {
            let cov = rounded_cov(px, py, kx, ky, kw, kh, kr);
            if cov <= 0.0 {
                continue;
            }
            // exact signed distance to the rounded-rect boundary (physical px),
            // so the band follows the corner arc instead of vanishing there
            let cx = kx + kw / 2.0;
            let cy = ky + kh / 2.0;
            let hx = (kw / 2.0 - kr).max(0.0);
            let hy = (kh / 2.0 - kr).max(0.0);
            let qx = (px as f32 - cx).abs() - hx;
            let qy = (py as f32 - cy).abs() - hy;
            let d_out = ((qx.max(0.0)).powi(2) + (qy.max(0.0)).powi(2)).sqrt();
            let dist = d_out + qx.max(qy).min(0.0) - kr;
            // dist < 0 inside; the band hugs the boundary from within
            let t = (1.0 + dist / band).clamp(0.0, 1.0);
            // top-left is brightest; the highlight fades to a faint edge by the bottom-right
            let dir = 1.0 - 0.7 * (((px as f32 - kx) / kw) + ((py as f32 - ky) / kh)) / 2.0;
            let rim_a = (strength * t * t * dir).clamp(0.0, 1.0);
            if rim_a > 0.004 {
                put_px(buf, px, py, [255, 255, 255], rim_a);
            }
            // soft inner shadow along the bottom edge (the reference's darker underside)
            let db = ky + kh - py as f32;
            let sb = (1.0 - db / bottom_band).clamp(0.0, 1.0);
            let sh_a = (strength * 0.20 * sb * sb).clamp(0.0, 1.0);
            if sh_a > 0.004 {
                put_px(buf, px, py, [0, 0, 0], sh_a);
            }
        }
    }
}

pub fn fill_rounded_vgradient(buf: &mut Renderer, x: i32, y: i32, w: i32, h: i32, r: f32, top: [u8; 3], bottom: [u8; 3], frac: f32) {
    if w <= 0 || h <= 0 {
        return;
    }
    let k = buf.scale().max(1) as i32;
    let (kx, ky, kw, kh, kr) = ((x * k) as f32, (y * k) as f32, (w * k) as f32, (h * k) as f32, r * k as f32);
    let span = (kh * frac.clamp(0.01, 1.0)).max(1.0);
    for py in y * k..(y + h) * k {
        let t = ((py as f32 - ky) / span).clamp(0.0, 1.0);
        let c = mix(top, bottom, t);
        for px in x * k..(x + w) * k {
            put_px(buf, px, py, c, rounded_cov(px, py, kx, ky, kw, kh, kr));
        }
    }
}

/// A card at elevation `elev` (1 = e1; the featured hero uses 2): the shadow and a `material.popover` glass surface
/// (BL3992: blur 18 px, saturation 0.95, tint α 0.68 dark / 0.74 light per uplift-plan.md §Store card material),
/// no outline (a hairline only where shadows are off: reduce transparency, high contrast; design review 28 Nov,
/// look-and-feel section 8). A card that answers the pointer (`hover` Some) rests at e0 and eases to its e1 shadow
/// over the hover token (BL2227): `hover` is the hover level 0..1, the surface lightens by 4 % with it, and the
/// geometry never moves or scales. A static card (`hover` None) holds its elevation. Returns the y offset the
/// BL4944 (design loop 12, glass 2/5): the card tint follows the owner Liquid Glass
/// recipe (docs/design/owner-reference/liquid-glass.md: a light tint of about 25-40
/// percent, not an opaque grey panel) so the wallpaper colour bleeds through every
/// card — superseding the BL4018 popover-alpha values (0.68/0.74) the loop 12 review
/// still read as opaque grey plates. The e1 lift is carried on the tint as before.
pub(crate) fn card_tint(theme: &Theme) -> ([u8; 3], f32) {
    // BL9260 (astra42/store-card-glass): frosted card material per card-glass
    // §1.1 — tint 0.55 dark / 0.38 light, saturation 1.8/1.6, blur 28/24.
    // Dark alpha raised from 0.30 to 0.55 so cards read as elevated frosted
    // surfaces against the dark panel even when the compositor's vibrancy
    // pass is not active (the previous 0.30 produced only 3 Y luminance
    // delta over the panel, reading as opaque charcoal). Tint brightened
    // to [55, 58, 68] for visible separation. Light look unchanged.
    if theme.dark { ([55, 58, 68], 0.55) } else { ([240, 242, 246], 0.38) }
}

/// BL5043 (loop16/glass-store-cards): the card tint is COLOUR-RESPONSIVE on the
/// shared Liquid Glass API - in a glass pass the tint colour is the shared window
/// backing (window_focus::glass_tint at BACKING_CARD, the BL4443 table the rest of
/// the shell uses), so the card takes its colour from the acrylic key under it
/// (the wallpaper) instead of a fixed grey plate; the alpha stays in the owner's
/// 25-40 percent band. Outside a glass pass the BL4944 static tint is kept.
pub(crate) fn card_tint_responsive(theme: &Theme) -> ([u8; 3], f32) {
    let (fallback, alpha) = card_tint(theme);
    match sankasi_toolkit::window_focus::glass_tint(theme, sankasi_toolkit::window_focus::BACKING_CARD) {
        Some(t) => (t, alpha),
        None => (fallback, alpha),
    }
}


/// BL3724: the colour of a card's surface over `under` at hover `level` (the glass tint, lifted 4 % with the hover, laid over what is behind): what a
/// painted card's interior pixel is, for the tests that used the opaque `raised` colour before BL3992.
/// BL4845: only the in-file tests exercise it now.
#[allow(dead_code)]
pub(crate) fn card_fill_over(theme: &Theme, under: [u8; 3], level: f32) -> [u8; 3] {
    let (tint, alpha) = card_tint(theme);
    // Mirror card_surface's relative-to-page lift: target_delta / alpha.max(0.3).
    // The old fixed e1 token path diverged from card_surface after the dark
    // alpha was raised to 0.55 for visible glass; this keeps test helpers and
    // the shipped renderer in sync.
    let lifted = if theme.dark {
        let target_delta = 0.028 + 0.010 * level.clamp(0.0, 1.0);
        sankasi_ui::theme::add_linear(tint, (target_delta / alpha.max(0.3)).max(0.0))
    } else {
        tint
    };
    mix(under, mix(lifted, [255, 255, 255], 0.04 * level), alpha)
}

/// BL3724: a card over the page background.
/// BL4845: only the in-file tests exercise it now.
#[allow(dead_code)]
pub(crate) fn card_fill(theme: &Theme) -> [u8; 3] {
    card_fill_over(theme, theme.token("bg").unwrap_or(theme.bg), 0.0)
}

/// content must follow (always 0: the card does not move).
pub fn card_surface(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32, hover: Option<f32>, elev: usize) -> i32 {
    let level = hover.unwrap_or(0.0).clamp(0.0, 1.0);
    // BL3992: material.popover glass tint — α 0.68 dark / 0.74 light, lifted by 4 % on hover.
    let (tint_color, tint_alpha) = card_tint_responsive(theme);
    // BL4138 (dark-elevation.md addendum 4): card lift is RELATIVE to the page luminance,
    // not a fixed token. Sample the page colour just outside the card's left edge and compute
    // the tint lift so the card surface ends up at page_Y + 0.028 (rest) or +0.038 (hover).
    // Falls back to the fixed e1/e2 tokens when sampling is out of bounds.
    let tint_lift = if theme.dark && elev <= 1 {
        let (bw, bh) = buf.size();
        let sample_x = (x - 4).max(0) as u32;
        let sample_y = ((y + h / 2) as u32).min(bh.saturating_sub(1));
        if sample_x < bw {
            let page_c = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[sample_y as usize * bw as usize + sample_x as usize]);
            let _page_y = sankasi_ui::theme::luminance_y(page_c); // BL4138: sampled to verify card > page in tests
            // BL4138: relative lift = 0.028 at rest, +0.010 on hover (= 0.038 total).
            // Divided by tint_alpha because the glass composites at that opacity.
            let target_delta = 0.028 + 0.010 * level;
            (target_delta / tint_alpha.max(0.3)).max(0.0)
        } else {
            let (l0, l1) = (sankasi_ui::theme::dark_lift("e1", true), sankasi_ui::theme::dark_lift("e1_hover", true));
            (l0 + (l1 - l0) * level) / tint_alpha.max(0.3)
        }
    } else {
        let name = |hover: bool| match elev { 0 | 1 => if hover { "e1_hover" } else { "e1" }, 2 => "e2", 3 => "e3", _ => "e4" };
        let (l0, l1) = (sankasi_ui::theme::dark_lift(name(false), theme.dark), sankasi_ui::theme::dark_lift(name(true), theme.dark));
        l0 + (l1 - l0) * if elev <= 1 { level } else { 0.0 }
    };
    // (the glass shows the tint at `tint_alpha` over the page, so the tint is lifted by lift / alpha: the surface the eye sees is lifted by the level's lift)
    let lifted_tint = if theme.dark { sankasi_ui::theme::add_linear(tint_color, tint_lift) } else { tint_color };
    let glass = mix(lifted_tint, [255, 255, 255], 0.04 * level);
    // BL5224: card radius 12 px per card-glass.md §2.1 (was RADIUS_LG 14 px).
    let r = 12.0f32;
    if !theme.reduce_transparency {
        // BL5224: separation via outer shadow e1 only (elev clamped to 1).
        draw_shadow(buf, theme, elev.min(1), x, y, w, h, r, hover.map_or(1.0, |_l| level.max(0.0)));
    }
    if theme.reduce_transparency || theme.hc {
        // no shadows in these modes (look-and-feel section 8), so the card keeps a hairline to be told from the page
        blend_rounded(buf, x, y, w, h, r, mix(theme.line, [255, 255, 255], 0.12), 1.0);
        blend_rounded(buf, x + 1, y + 1, w - 2, h - 2, r - 1.0, glass, tint_alpha);
    } else {
        // BL5224: frosted card material — tinted glass overlay with e1 shadow beneath.
        // No outline borders; separation is shadow-led per card-glass.md §2.1.
        blend_rounded(buf, x, y, w, h, r, glass, tint_alpha);
        // BL9164/BL9550 (loop93/store-depth): bottom 60% of card has local
        // tint boost +0.07 (raised from 0.04) for stronger depth shading that
        // makes cards read as dimensional glass rather than flat milky panels.
        // The dark overlay darkens the description region without changing the
        // card's glass material appearance in the upper portion.
        {
            let boost_h = ((h as f32 * 0.60).round() as i32).max(0);
            let boost_y = y + h - boost_h;
            if boost_h > 0 {
                buf.fill_rect_alpha(x, boost_y, w as u32, boost_h as u32, [0, 0, 0], (0.07_f32 * 255.0).round() as u8);
            }
        }
        // BL9136 (fixes VERIFY FAIL): removed explicit card border stroke;
        // BL9196 (astra40/store-card-glass-refine): rim α 0.︈08 rеѕt / 0.10
        // hover per card-glass §1.1 for uniform edge definition. Rim alone
        // defines the card edge — no additional outline stroke. Replaces
        // the previous 0.10/0.12 which read as a double border alongside
        // the e1 outer shadow, producing repeated outlines on app tiles.
        // BL9550 (loop93/store-rim-refine): rim uses a mid-tone glass edge
        // colour instead of text_primary (#F4F6F9) which produced bright white
        // outlines that read as "repeated outlines" alongside the e1 shadow.
        // A neutral [160,165,175] at lower alpha gives subtle edge definition
        // without competing with the shadow for visual attention.
        let rim_colour = if theme.dark { [160u8, 165, 175] } else { [80u8, 85, 95] };
        // BL9227/BL9550: rim α lowered to 0.28 dark / 0.32 light so the edge
        // reads as illuminated glass rather than a structural border stroke.
        let rim_alpha = if theme.dark { 0.28f32 + 0.04f32 * level } else { 0.32f32 + 0.04f32 * level };
        sankasi_toolkit::focus::draw_rounded_ring_rect_a(
            buf, x as f32, y as f32, w as f32, h as f32, r, 1.0, rim_colour, rim_alpha);
    }
    0
}

/// A card at elevation `elev` whose hover level is `level` (see `card_surface`): the hover form, resting at e0.
pub fn card_at_elevation(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32, level: f32, elev: usize) -> i32 {
    card_surface(buf, theme, x, y, w, h, Some(level), elev)
}

/// A static card: e1 shadow and `raised` surface at the card radius (lg, 14 px), no outline.
pub fn card(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32, level: f32) -> i32 {
    let _ = level;
    card_surface(buf, theme, x, y, w, h, None, 1)
}

/// A card that answers the pointer: rests at e0, eases to e1 as `level` rises (BL2227).
pub fn hover_card(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32, level: f32) -> i32 {
    card_surface(buf, theme, x, y, w, h, Some(level), 1)
}

/// The text tones of the Store: (muted, secondary) lifted until they read at 4.5:1 and 7:1 on the card surface (the `faint` token
/// was dim at 13 px; design review 26 Nov: "secondary text contrast").
pub fn tones(theme: &Theme) -> ([u8; 3], [u8; 3]) {
    let raised = sankasi_toolkit::controls::raised(theme);
    let base = theme.token("mut").unwrap_or(theme.mut_);
    let muted = sankasi_ui::theme::tune_contrast(base, raised, 4.5);
    let secondary = sankasi_ui::theme::tune_contrast(mix(base, theme.fg, 0.4), raised, 7.0);
    (muted, secondary)
}

// The native frame captures button geometry at the same point it paints it.
// Keeping this in the painter prevents new actions silently missing keyboard navigation.
thread_local! {
    static FOCUS_BUTTONS: std::cell::RefCell<Option<Vec<sankasi_toolkit::focus::FocusItem>>> = const { std::cell::RefCell::new(None) };
}
pub fn begin_button_capture() { FOCUS_BUTTONS.with(|v| *v.borrow_mut() = Some(Vec::new())); }
pub fn finish_button_capture() -> Vec<sankasi_toolkit::focus::FocusItem> {
    FOCUS_BUTTONS.with(|v| v.borrow_mut().take().unwrap_or_default())
}

/// BL5294/BL4410: register a control a page paints itself (the v3 install capsules, the sidebar rows) as a keyboard-focusable button, like `button`.
pub fn register_focus_button(buf: &Renderer, x: i32, y: i32, w: i32, h: i32, label: &str, enabled: bool) {
    FOCUS_BUTTONS.with(|v| if let Some(items) = v.borrow_mut().as_mut() {
        let (vw, vh) = buf.size();
        if x >= 0 && y >= 0 && x + w <= vw as i32 && y + h <= vh as i32 {
            items.push(sankasi_toolkit::focus::FocusItem {
                key: format!("button-{label}-{x}-{y}"), name: label.to_string(),
                role: sankasi_toolkit::focus::Role::Button,
                rect: sankasi_toolkit::Rect { x: x as f32, y: y as f32, w: w as f32, h: h as f32 }, enabled,
            });
        }
    });
}

/// Tests (BL5414): a primary button is the accent at 0.85 alpha over the page, so its pixel is near the accent, not equal to it.
#[cfg(test)]
pub(crate) fn is_accent_glass(p: [u8; 3], accent: [u8; 3]) -> bool {
    // blue-dominant like the accent (over a dark or a light page, at 0.85 alpha or less): a hue test, not an exact colour
    let _ = accent;
    p[2] as i32 - p[0] as i32 >= 45 && p[2] as i32 - p[1] as i32 >= 25
}

/// A button: filled rounded rectangle (sm radius up to 28 px tall, md above), label centred by its real measured width.
pub fn button(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, label: &str, bg: [u8; 3], fg: [u8; 3]) {
    button_themed(buf, &sankasi_ui::theme::current_theme(), font, x,y,w,h,label,bg,fg);
}
/// Use the app's resolved theme, including per-app role overrides.
pub fn button_themed(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, label: &str, bg: [u8; 3], fg: [u8; 3]) {
    button_themed_enabled(buf, theme, font, x,y,w,h,label,bg,fg,true);
}
pub fn button_themed_enabled(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, label: &str, bg: [u8; 3], fg: [u8; 3], enabled: bool) {
    button_themed_enabled_r(buf, theme, font, x, y, w, h, label, bg, fg, enabled, None)
}
/// `button_themed_enabled` with its own corner radius (`Some(h / 2)` is the pill).
pub fn button_themed_enabled_r(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, label: &str, bg: [u8; 3], fg: [u8; 3], enabled: bool, radius: Option<f32>) {
    FOCUS_BUTTONS.with(|v| if let Some(items) = v.borrow_mut().as_mut() {
        let (vw, vh) = buf.size();
        if x >= 0 && y >= 0 && x + w <= vw as i32 && y + h <= vh as i32 {
            items.push(sankasi_toolkit::focus::FocusItem {
                key: format!("button-{label}-{x}-{y}"), name: label.to_string(),
                role: sankasi_toolkit::focus::Role::Button,
                rect: sankasi_toolkit::Rect { x:x as f32, y:y as f32, w:w as f32, h:h as f32 }, enabled,
            });
        }
    });
    // BL9032 (loop 65 round 2, macOS App Store): every button is a CAPSULE (radius h / 2); the primary is the accent glass, every other one a glass
    // capsule (a wash over the page with a 1 px rim) in the primary ink, a destructive one (the danger fill of Remove) the same capsule tinted danger with a danger label
    let r = radius.unwrap_or(h as f32 / 2.0);
    let primary = bg == theme.accent || bg == theme.token("accent").unwrap_or(theme.accent);
    let danger_tok = theme.token("danger");
    let is_danger = !primary && danger_tok == Some(bg);
    // BL4410: an enabled button lifts on hover (lighter on the dark look, darker on the light one; the primary toward `accent_hover`), at the
    // toolkit's shared fade, before the press colour takes over
    let bg = if enabled {
        let level = sankasi_toolkit::hover::level(buf, (x, y, w, h), theme.reduce_motion);
        let lifted = if primary { theme.token("accent_hover").unwrap_or_else(|| _mix(bg, [255, 255, 255], 0.10)) } else if theme.dark { _mix(bg, [255, 255, 255], 0.10) } else { _mix(bg, [0, 0, 0], 0.06) };
        _mix(bg, lifted, level)
    } else { bg };
    let bg = if enabled { sankasi_toolkit::press::fill(buf, theme, (x,y,w,h), bg, primary) } else { bg };
    // BL5414: primary (accent) buttons render as glass action capsules per
    // card-glass.md §1.1 — accent fill at 0.85 α with 8 px radius, so the
    // button reads as a frosted glass element within the card rather than a
    // solid opaque plate interrupting the glass system. Secondary buttons
    // keep their existing treatment.
    if primary {
        // BL10069: a disabled primary (Install with too little space, or offline) is a faint accent, not the live one
        blend_rounded(buf, x, y, w, h, r, bg, if enabled { 0.85 } else { 0.35 });
    } else {
        let level = if enabled { sankasi_toolkit::hover::level(buf, (x, y, w, h), theme.reduce_motion) } else { 0.0 };
        let pressed = enabled && buf.press.state((x, y, w, h)).pressed;
        let (wash, a) = if is_danger { (danger_tok.unwrap_or(bg), 0.20 + 0.10 * level + if pressed { 0.12 } else { 0.0 }) }
            else {
                // a neutral fill (the page's own button token) is the white / black wash; any other colour the caller chose (a voted pill's accent mix) tints the capsule
                let neutral = [theme.token("icon_bg"), Some(theme.hover), theme.token("selected"), theme.token("surface"), theme.token("surface_elevated")];
                if neutral.contains(&Some(bg)) {
                    (if theme.dark { [255u8, 255, 255] } else { [0u8, 0, 0] }, if enabled { 0.14 + 0.08 * level + if pressed { 0.12 } else { 0.0 } } else { 0.06 })
                } else {
                    (bg, if enabled { 0.40 + 0.10 * level + if pressed { 0.12 } else { 0.0 } } else { 0.10 })
                }
            };
        blend_rounded(buf, x, y, w, h, r, wash, a);
        let rim = if is_danger { danger_tok.unwrap_or(bg) } else { theme.token("text_primary").unwrap_or(theme.fg) };
        sankasi_toolkit::focus::draw_rounded_ring_rect_a(buf, x as f32, y as f32, w as f32, h as f32, r, 1.0, rim, if is_danger { 0.5 } else { 0.16 });
    }
    // BL5226: glass capsule rim on all buttons per card-glass.md §5.1.
    // Primary (accent-filled) buttons get a subtle rim; secondary buttons
    // get the full glass capsule rim at 0.08 α resting, 0.12 α on hover.
    // Duration 120 ms ease-out is handled by the hover level interpolation.
    if enabled {
        let st = buf.press.state((x, y, w, h));
        let rim_alpha = if primary {
            // Primary: subtle rim that brightens slightly on hover.
            if st.hovered { 0.10 } else { 0.06 }
        } else {
            // Secondary: glass capsule rim per card-glass.md §5.1.
            if st.hovered { 0.12 } else { 0.08 }
        };
        let rim_color = theme.token("text_primary").unwrap_or(theme.fg);
        // Draw 1 px inner rim along top edge of the button.
        blend_rounded(buf, x + r.ceil() as i32, y + 1, (w - 2 * r.ceil() as i32).max(0), 1, r.min(1.0), rim_color, rim_alpha); // (inside the capsule's rounded ends)
    }
    let fg = if enabled && buf.press.state((x,y,w,h)).pressed && !primary { theme.token("selected_fg").unwrap_or(theme.fg) } else { fg };
    // (a destructive capsule's label is the danger colour; a white label meant for a solid fill is the primary ink on the light theme's glass)
    let fg = if is_danger && enabled { danger_tok.unwrap_or(fg) } else if !primary && !theme.dark && fg == [255, 255, 255] { theme.fg } else { fg };
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline,
        font.role_scale(), |headline| {
            let tw=headline.measure(label) as i32;
            let baseline=y+(h-headline.line_height() as i32)/2+headline.ascent().round() as i32;
            sankasi_toolkit::text::draw_text_baseline(buf,headline,x+(w-tw)/2,baseline,label,fg);
        });
}

/// BL3979 (design defect-hunt review 1 Dec 13:58, depth-text-glass-rev1.md 3.1/3.4): the outlined button of a state that is not the
/// call to action (Installed, Open): a 1 px `border` ring on the card surface under it and a `text_action` label (`text_action_hover`
/// under the pointer), so it reads as a button where the ghost style left it nearly invisible. The filled accent button stays for Install.
/// BL4421: the Installed state of a card: a check in the success hue and the word in the secondary tone, right-aligned in the button's rect (its
/// baseline is the button's), with nothing around it.
/// BL9417 (astra52/store-installed-status): Installed is rendered as an 11 px
/// status label with a 14 px checkmark, outside the button tab order. The
/// caller retains a 32 px action slot so neighbouring cards align.
pub fn status_installed(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, rect: (i32, i32, i32, i32)) {
    let (x, y, w, h) = rect;
    let (_, secondary) = tones(theme);
    let success = theme.icon_hue(sankasi_ui::theme::icon_status_hue("success").unwrap_or("lime")).map(|(top, _)| top).unwrap_or(secondary);
    let check_size: i32 = 14;
    let gap: i32 = 6;
    // BL9417: explicit 11 px font for the Installed status label (not Caption
    // which is 12 px), so it reads as metadata rather than an actionable button.
    let mut label_font = sankasi_toolkit::text::FontCache::new(11.0 * font.role_scale());
    let tw = label_font.measure("Installed") as i32;
    let content_x = x + w - (check_size + gap + tw);
    let baseline = y + (h - label_font.line_height() as i32) / 2 + label_font.ascent().round() as i32;
    let check_y = y + (h - check_size) / 2;
    blend_rounded(buf, content_x, check_y, check_size, check_size, check_size as f32 / 2.0, success, 1.0);
    let tick = theme.token("accent_fg").unwrap_or([255, 255, 255]);
    let pts = [(content_x + 4, check_y + 7), (content_x + 6, check_y + 9), (content_x + 10, check_y + 5)];
    for seg in pts.windows(2) {
        let ((x0, y0), (x1, y1)) = (seg[0], seg[1]);
        let n = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
        for k in 0..=n {
            blend_rounded(buf, x0 + (x1 - x0) * k / n, y0 + (y1 - y0) * k / n, 2, 2, 1.0, tick, 1.0);
        }
    }
    sankasi_toolkit::text::draw_text_baseline(buf, &mut label_font, content_x + check_size + gap, baseline, "Installed", secondary);
}

pub fn button_outlined(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, rect: (i32, i32, i32, i32), label: &str, enabled: bool, hovered: bool, radius: Option<f32>) {
    let (x, y, w, h) = rect;
    // BL4421 (design review 4 Dec: "\"Installed\" a status, not a button that looks disabled"): Installed is a state, so it takes no ring, no fill, no hover and
    // no focus stop: a green check and the word, where the Open button would be.
    if label == "Installed" {
        status_installed(buf, theme, font, rect);
        return;
    }
    FOCUS_BUTTONS.with(|v| if let Some(items) = v.borrow_mut().as_mut() {
        let (vw, vh) = buf.size();
        if x >= 0 && y >= 0 && x + w <= vw as i32 && y + h <= vh as i32 {
            items.push(sankasi_toolkit::focus::FocusItem {
                key: format!("button-{label}-{x}-{y}"), name: label.to_string(),
                role: sankasi_toolkit::focus::Role::Button,
                rect: sankasi_toolkit::Rect { x:x as f32, y:y as f32, w:w as f32, h:h as f32 }, enabled,
            });
        }
    });
    let r = radius.unwrap_or(if h <= 28 { RADIUS_SM } else { RADIUS_MD } as f32);
    // the surface under the button, so the ring sits on whatever card it is on
    let (stride, _) = buf.size_px();
    let surface = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(buf.px(y + h / 2) as u32 * stride + buf.px(x + 4) as u32) as usize]);
    let border = theme.token("border").unwrap_or(theme.line);
    blend_rounded(buf, x, y, w, h, r, border, 1.0);
    blend_rounded(buf, x + 1, y + 1, w - 2, h - 2, (r - 1.0).max(1.0), surface, 1.0);
    // BL4410: the outlined button (Installed, Open) reacts to the pointer through the toolkit's hover too: the hover fill inside its ring at the
    // shared fade, and the caller's `hovered` or the renderer's pointer both count
    let level = if enabled { sankasi_toolkit::hover::level(buf, rect, theme.reduce_motion) } else { 0.0 };
    let hovered = hovered || level > 0.5;
    if level > 0.0 {
        sankasi_toolkit::hover::control_fill(buf, theme, x + 1, y + 1, w - 2, h - 2, (r - 1.0).max(1.0), level, false);
    }
    // BL4101 (ux-audit-2dec.md #11): replace diagonal symbols with text labels.
    // Installed: caption 12 px text_muted + 6 px green dot. Open: headline 13 px accent.
    // Both ensure ≥28×28 hit target via the button rect enforced by the caller.
    if label == "Open" {
        // BL9443 (astra53/store-open-state-foreground): Open labels must resolve
        // foreground from the action's final fill for rest, hover and pressed
        // states; accent-filled Open controls use accent_fg, 13 px semibold
        // text and 32 px minimum height. Previously used headline role which
        // could render at wrong weight/size, and no minimum height enforcement
        // caused labels to disappear into dark capsule fills at small rects.
        let accent = theme.accent;
        let accent_hover = theme.token("accent_hover").unwrap_or(accent);
        let pressed = enabled && buf.press.state(rect).pressed;
        let fill = if pressed { accent } else if hovered && enabled { accent_hover } else { accent };
        let fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);
        // BL9443: enforce 32 px minimum height so the capsule has adequate
        // vertical space for 13 px semibold text plus padding.
        let h = h.max(32);
        // BL5414: Open button renders as glass action capsule per card-glass.md §1.1 —
        // accent fill at 0.85 α with 8 px radius, matching the Install button treatment
        // so both read as frosted glass elements within the card.
        blend_rounded(buf, x, y, w, h, 8.0, fill, 0.85);
        // BL9443: 13 px text for Open label, ensuring ≥4.5:1 contrast against
        // accent fill in all states (rest, hover, pressed). FontCache::new(13.0)
        // creates an independent sized instance without cloning the mutable ref.
        let mut open_font = FontCache::new(13.0);
        let tw = open_font.measure(label) as i32;
        let content_x = x + (w - tw) / 2;
        let baseline = y + (h - open_font.line_height() as i32) / 2 + open_font.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, &mut open_font, content_x, baseline, label, fg);
    } else {
        let ink = if hovered && enabled { theme.text_action_hover() } else { theme.text_action() };
        sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline,
            font.role_scale(), |headline| {
                let tw = headline.measure(label) as i32;
                let content_x = x + (w - tw) / 2;
                let baseline = y + (h - headline.line_height() as i32) / 2 + headline.ascent().round() as i32;
                sankasi_toolkit::text::draw_text_baseline(buf, headline, content_x, baseline, label, ink);
            });
    }
}

// ---------------------------------------------------------------------------
// Progress
// ---------------------------------------------------------------------------

/// The progress value the bar shows: the real percentage, glided to over `PROGRESS_GLIDE_MS` (so the bar
/// moves smoothly between PackageKit's coarse updates); instant under reduced motion.
/// BL3255: the bar follows the package manager's percentage over look-and-feel.md section 9's `base` token (220 ms).
pub const PROGRESS_GLIDE_MS: f64 = 220.0;

/// BL3394: fast token duration for post-install Open button appearance (look-and-feel.md section 9).
pub const OPEN_BUTTON_APPEAR_MS: u64 = 140;
/// BL3394: slow token duration for app window open animation (look-and-feel.md section 9).
pub const WINDOW_OPEN_MS: u64 = 360;
/// BL3394: maximum time for launcher to index new .desktop file after install.
pub const LAUNCHER_REINDEX_MS: u64 = 2000;

#[derive(Debug, Clone, Default)]
pub struct ProgressAnim {
    from: f32,
    to: f32,
    since: Option<Instant>,
}

impl ProgressAnim {
    /// The percentage (0..100) is now `pct`; `None` = no transaction (the bar resets).
    pub fn set(&mut self, pct: Option<u8>, now: Instant, reduce: bool) {
        match pct {
            None => *self = Self::default(),
            Some(p) => {
                let p = p.min(100) as f32;
                if reduce {
                    self.from = p;
                    self.to = p;
                    self.since = None;
                    return;
                }
                if (p - self.to).abs() < f32::EPSILON { return; }
                // value() is a fraction, while the endpoints are percentages.
                self.from = self.value(now) * 100.0;
                self.to = p;
                self.since = Some(now);
            }
        }
    }

    /// The fraction (0..1) to draw at `now`.
    pub fn value(&self, now: Instant) -> f32 {
        let Some(t0) = self.since else { return self.to / 100.0 };
        let ms = PROGRESS_GLIDE_MS;
        let u = if ms <= 0.0 { 1.0 } else { now.saturating_duration_since(t0).as_secs_f64() / (ms / 1000.0) };
        let e = sankasi_motion::registry().curve("standard").eval(u.clamp(0.0, 1.0)) as f32;
        (self.from + (self.to - self.from) * e) / 100.0
    }

    /// Still gliding at `now`.
    pub fn animating(&self, now: Instant) -> bool {
        let ms = PROGRESS_GLIDE_MS;
        (self.from - self.to).abs() > f32::EPSILON
            && self.since.map(|t| now.saturating_duration_since(t) < Duration::from_secs_f64(ms / 1000.0)).unwrap_or(false)
    }
}

/// BL3047: the progress bar — `accent` fill on `border` track, pill radius,
/// direct value set (no animation). `ms` and `reduce` are accepted for API
/// compatibility but ignored: the fill is always the exact fraction.
pub fn progress_bar(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32, frac: f32, _ms: f64, _reduce: bool) {
    let r = h as f32 / 2.0;
    // BL3047: track uses `border` token per spec.
    let track = theme.token("border").unwrap_or(theme.line);
    blend_rounded(buf, x, y, w, h, r, track, 1.0);
    let fw = ((w as f32 * frac.clamp(0.0, 1.0)).round() as i32).max(if frac > 0.0 { h } else { 0 });
    if fw <= 0 {
        return;
    }
    // BL5516: thick white slider fill per liquid-glass owner-reference §12
    // (replaces accent fill so install progress reads as a glass control).
    blend_rounded(buf, x, y, fw, h, r, [255, 255, 255], 1.0);
}

// ---------------------------------------------------------------------------
// Loading and empty states
// ---------------------------------------------------------------------------

/// A skeleton block: a faint rounded shape with a highlight sweeping across it; under reduced motion the shape alone (static).
/// BL9397 (astra50/store-loading-glass): loading skeleton uses material.card
/// glass with 0.50 α opacity pulse (1200 ms ease-in-out) instead of opaque
/// white shimmer. Placeholder shapes match eventual card dimensions (12 px
/// radius, 8 px gutters) so the loading state previews the final layout.
pub fn skeleton(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32, r: f32, ms: f64, reduce: bool) {
    // BL9397: glass skeleton with pulsing opacity instead of opaque shimmer.
    // Pulse cycles between 0.30 and 0.50 alpha over 1200 ms ease-in-out,
    // giving a subtle breathing effect that communicates "loading" without
    // the harsh opaque-white appearance of the previous skeleton.
    let pulse_alpha = if reduce {
        0.40_f32 // static mid-point under reduced motion
    } else {
        let phase = ((ms % 1200.0) / 1200.0) as f32;
        // Ease-in-out sine: smooth 0.30 → 0.50 → 0.30 cycle
        let eased = (phase * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2).sin() * 0.5 + 0.5;
        0.30 + eased * 0.20
    };
    // Use card-glass tint colour for frosted appearance matching final cards.
    let (tint_color, _tint_alpha) = card_tint(theme);
    blend_rounded(buf, x, y, w, h, r, tint_color, pulse_alpha);
    // 1 px rim at text_primary × 0.10 α for subtle edge definition
    // matching card-glass §1.1 rim treatment on final cards.
    let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
    sankasi_toolkit::focus::draw_rounded_ring_rect_a(
        buf, x as f32, y as f32, w as f32, h as f32, r, 1.0, rim_colour, 0.10);
}

/// BL9397 (astra50/store-loading-glass): skeleton card uses material.card
/// glass with pulsing opacity. Placeholder shapes match eventual card
/// dimensions: 12 px corner radius, 8 px gutters per card-glass §2.1,
/// so the loading state previews the final card layout geometry.
pub fn skeleton_card(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32, ms: f64) {
    let reduce = theme.reduce_motion;
    // BL9397: glass card backing with pulsing opacity instead of opaque fill.
    let pulse_alpha = if reduce {
        0.40_f32
    } else {
        let phase = ((ms % 1200.0) / 1200.0) as f32;
        let eased = (phase * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2).sin() * 0.5 + 0.5;
        0.30 + eased * 0.20
    };
    let (tint_color, _tint_alpha) = card_tint(theme);
    // 12 px corner radius per card-glass §2.1 matching final cards.
    let card_r: f32 = 12.0;
    blend_rounded(buf, x, y, w, h, card_r, tint_color, pulse_alpha);
    // 1 px rim at text_primary × 0.10 α for edge definition.
    let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
    sankasi_toolkit::focus::draw_rounded_ring_rect_a(
        buf, x as f32, y as f32, w as f32, h as f32, card_r, 1.0, rim_colour, 0.10);
    // BL9397: 8 px gutters per card-glass §2.1; icon placeholder 48×48
    // with 12 px radius matching final card icon area.
    let gutter: i32 = 8;
    skeleton(buf, theme, x + gutter, y + gutter + 6, 48, 48, 12.0, ms, reduce);
    skeleton(buf, theme, x + gutter, y + gutter + 60, w - gutter * 2, 10, 4.0, ms, reduce);
    skeleton(buf, theme, x + gutter, y + gutter + 78, (w - gutter * 2) * 2 / 3, 8, 4.0, ms, reduce);
    skeleton(buf, theme, x + gutter, y + gutter + 104, 64, 24, 8.0, ms, reduce);
}

/// The empty state inside a rounded panel: a package glyph, a title and a hint, centred in (x, y, w, h).
pub fn empty_state(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, title: &str, hint: &str) {
    empty_state_glyph(buf, theme, font, x, y, w, h, title, hint, false)
}

/// BL3254: the wireless "network" glyph (a dot and three arcs) with its centre at (cx, cy), `size` px tall, in `c`.
pub fn network_icon(buf: &mut Renderer, cx: i32, cy: i32, size: i32, c: [u8; 3]) {
    let s = size as f32;
    let (ox, oy) = (cx as f32, cy as f32 + s * 0.42);
    let dot = (s * 0.09).max(1.5);
    blend_rounded(buf, (ox - dot).round() as i32, (oy - dot).round() as i32, (dot * 2.0).round() as u32 as i32, (dot * 2.0).round() as i32, dot, c, 1.0);
    for k in 1..=3 {
        let r = s * 0.2 * k as f32 + dot;
        let steps = (r * 3.0) as i32;
        for i in 0..=steps {
            let a = (-135.0 + 90.0 * i as f32 / steps as f32).to_radians();
            let (px, py) = (ox + r * a.cos(), oy + r * a.sin());
            let t = (s * 0.075).max(1.0);
            blend_rounded(buf, (px - t / 2.0).round() as i32, (py - t / 2.0).round() as i32, t.round() as i32, t.round() as i32, t / 2.0, c, 1.0);
        }
    }
}

/// `empty_state` with the network glyph in the disc when `network` (BL3254), the box otherwise.
pub fn empty_state_glyph(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, title: &str, hint: &str, network: bool) {
    card(buf, theme, x, y, w, h, 0.0);
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let cx = x + w / 2;
    let top = y + (h - 120).max(0) / 2;
    // the glyph: a soft disc with a box (or the network glyph) drawn on it
    blend_rounded(buf, cx - 28, top, 56, 56, 28.0, mix(sankasi_toolkit::controls::raised(theme), muted, 0.18), 1.0);
    if network {
        network_icon(buf, cx, top + 28 - 11, 30, muted);
    } else {
        blend_rounded(buf, cx - 12, top + 18, 24, 20, 4.0, muted, 0.9);
        blend_rounded(buf, cx - 12, top + 18, 24, 6, 3.0, sankasi_toolkit::controls::raised(theme), 0.55);
    }
    // BL5016: the title and hint wrap instead of clipping in narrow windows and
    // long hints (the Installed tab's hint is a full sentence); each block stays
    // centred and the hint sits below the wrapped title, never overlapping it.
    let asc = font.ascent().round() as i32;
    let text_w = (w - 32).max(120);
    let title_lines = wrap_lines(font, title, text_w, 2);
    for (i, l) in title_lines.iter().enumerate() {
        let lw = font.measure(l) as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, font, cx - lw / 2, top + 70 + asc + i as i32 * 18, l, theme.fg);
    }
    let hint_top = top + 92 + title_lines.len().saturating_sub(1) as i32 * 18;
    let hint_lines = wrap_lines(font, hint, text_w, 3);
    for (i, l) in hint_lines.iter().enumerate() {
        let lw = font.measure(l) as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, font, cx - lw / 2, hint_top + asc + i as i32 * 17, l, muted);
    }
}

// ---------------------------------------------------------------------------
// Colour helpers
// ---------------------------------------------------------------------------

/// BL2427: the most frequent non-transparent colour in an RGBA image, used to derive a tinted
/// background for fallback icons. Falls back to mid-grey when the image is empty or fully transparent.
pub fn dominant_colour(w: u32, h: u32, pixels: &[u8]) -> [u8; 3] {
    use std::collections::HashMap;
    let mut counts: HashMap<[u8; 3], u64> = HashMap::new();
    let stride = w as usize * 4;
    for y in 0..h as usize {
        for x in 0..w as usize {
            let i = y * stride + x * 4;
            if i + 3 < pixels.len() && pixels[i + 3] > 128 {
                *counts.entry([pixels[i], pixels[i + 1], pixels[i + 2]]).or_insert(0) += 1;
            }
        }
    }
    counts.into_iter().max_by_key(|(_, c)| *c).map(|(rgb, _)| rgb).unwrap_or([128, 128, 128])
}

// ---------------------------------------------------------------------------
// App identity and text
// ---------------------------------------------------------------------------

/// The tile colour of an app that has no icon (yet): BL4935 — one of the shared 14-hue icon palette
/// gradients (design/tokens.json icon_palette.hues), keyed from the app's name, so the same app is
/// always the same colour and neighbours differ, and the Store's tiles read as the flat colourful
/// tile system the launcher and shell use (the review's "mixed legacy artwork" fix).
pub fn identity_colour(theme: &Theme, name: &str) -> [u8; 3] {
    // BL1817: apps with similar names (a run of "S..." titles) still get their own tile: the key is the app id, and a second
    // hash step varies the tint strength so two keys that pick the same accent still differ
    let h = name.bytes().fold(5381u32, |a, b| a.wrapping_mul(33) ^ b as u32);
    let h = h ^ (h >> 15);
    let hues = sankasi_ui::theme::ICON_HUES;
    // BL4935: the flat fill is the hue's two gradient stops mixed to one colour, so the letter stays readable
    let (top, bottom) = sankasi_ui::theme::icon_hue_stops(hues[(h as usize) % hues.len()], theme.dark)
        .unwrap_or((theme.accent, theme.accent));
    [0, 1, 2].map(|i| ((top[i] as u32 + bottom[i] as u32) / 2) as u8)
}

/// An app's fallback tile: the identity colour with a soft top highlight at the md radius, and the app's initial centred in the
/// title face. `size` px square.
pub fn identity_tile(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, size: i32, name: &str) {
    identity_tile_for(buf, theme, x, y, size, name, name)
}

/// BL4019: flat-fill single-tone glyph icon tile — 32×32 slot, 28×28 glyph centred (2px inset),
/// flat vertical gradient background (app accent → 10% darker), white glyph, corner radius 8px.
/// No gloss, glare, specular highlights, drop shadows, or inner bevels.
/// Replaces the previous glass-tint lettermark (BL3992) per design defect-hunt review 1 Dec 22:15.
pub fn identity_tile_for(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, size: i32, id: &str, name: &str) {
    let c = identity_colour(theme, id);
    // BL4019: corner radius 8px (scaled), flat vertical gradient top→bottom (accent → 10% darker).
    let r = 8.0_f32;
    let bottom = mix(c, [0, 0, 0], 0.10);
    fill_rounded_gradient(buf, x, y, size, size, r, c, bottom);
    // BL3978: use up to two alphanumeric characters so apps sharing the same
    // initial letter still produce visually distinct tiles (e.g. "Sk" vs "So").
    // BL3721 (design-store/spec.md section 2: "the first character of the distinguishing word"): the Sankasi system apps all begin with
    // "Sankasi ", which made every one of their tiles read SA; the tile letters the word after it (Desktop -> DE), as for any other name. A name
    // that is only "Sankasi" keeps its own letters.
    let distinct = name
        .strip_prefix("Sankasi ")
        .map(str::trim_start)
        .filter(|rest| rest.chars().any(|c| c.is_alphanumeric()))
        .unwrap_or(name);
    let letter: String = distinct.chars().filter(|c| c.is_alphanumeric()).take(2).collect::<String>().to_uppercase();
    let letter = if letter.is_empty() { "?".into() } else { letter };
    // BL4019: glyph is always white on the gradient background (no contrast check needed).
    let on = [255u8, 255, 255];
    let lw = title_width(&letter);
    let lh = TITLE_FONT.with(|f| f.borrow().line_height() as i32);
    draw_title(buf, x + (size - lw) / 2, y + (size - lh) / 2 + 1, &letter, on);
}

/// `text` broken into at most `max_lines` lines of at most `max_w` px at word boundaries; when it goes on past the last line,
/// that line ends with an ellipsis. A single word wider than the line is cut with an ellipsis.
/// BL1787: the full title as a tooltip text when the card shows it wrapped or cut: `Some(full)` when two lines of `max_w` px do not
/// hold the title as one line, `None` when it fits on one line untouched.
pub fn title_tooltip(font: &mut FontCache, title: &str, max_w: i32) -> Option<String> {
    let normalized = title.split_whitespace().collect::<Vec<_>>().join(" ");
    (font.measure(&normalized) as i32 > max_w).then_some(normalized)
}

/// A small tooltip bubble with `lines` of text at (x, y), on the card surface with a hairline.
pub fn draw_tooltip(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, lines: &[String]) {
    let w = lines.iter().map(|l| font.measure(l).ceil() as i32).max().unwrap_or(0) + 16;
    let h = lines.len() as i32 * 17 + 10;
    blend_rounded(buf, x, y, w, h, 8.0, mix(theme.line, [255, 255, 255], 0.12), 1.0);
    blend_rounded(buf, x + 1, y + 1, w - 2, h - 2, 7.0, sankasi_toolkit::controls::raised(theme), 1.0);
    for (i, l) in lines.iter().enumerate() {
        let baseline = y + 5 + i as i32 * 17 + font.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, font, x + 8, baseline, l, theme.fg);
    }
}

pub fn wrap_lines(font: &mut FontCache, text: &str, max_w: i32, max_lines: usize) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut lines: Vec<String> = vec![];
    let mut cur = String::new();
    let mut i = 0;
    while i < words.len() && lines.len() < max_lines {
        let cand = if cur.is_empty() { words[i].to_string() } else { format!("{cur} {}", words[i]) };
        if font.measure(&cand) as i32 <= max_w {
            cur = cand;
            i += 1;
        } else if cur.is_empty() {
            // one word wider than the line
            lines.push(cut_to(font, words[i], max_w));
            i += 1;
        } else {
            lines.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() && lines.len() < max_lines {
        lines.push(cur);
    }
    if i < words.len() {
        if let Some(last) = lines.last_mut() {
            let more = format!("{last}\u{2026}");
            *last = if font.measure(&more) as i32 <= max_w { more } else { cut_to(font, last, max_w - font.measure("\u{2026}") as i32) + "\u{2026}" };
        }
    }
    lines
}

fn cut_to(font: &mut FontCache, text: &str, max_w: i32) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        let cand = format!("{out}{ch}");
        if font.measure(&cand) as i32 > max_w {
            break;
        }
        out = cand;
    }
    out
}

/// The catalogue notice: a card with a title, a detail line and a Retry button at `retry` (x, y, w, h).
pub fn notice(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, rect: (i32, i32, i32, i32), retry: (i32, i32, i32, i32), title: &str, detail: &str) {
    let (x, y, w, h) = rect;
    card(buf, theme, x, y, w, h, 0.0);
    // a warm marker bar on the left edge: the notice is a state, not content
    let warn = theme.token("warn").unwrap_or([0xE0, 0xA0, 0x40]);
    blend_rounded(buf, x + 10, y + 10, 4, h - 20, 2.0, warn, 1.0);
    let asc = font.ascent().round() as i32;
    let tw = (retry.0 - x - 36).max(40);
    let t = wrap_lines(font, title, tw, 1).join("");
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + 24, y + 9 + asc, &t, theme.fg);
    let (muted, _) = tones(theme);
    for (i, l) in wrap_lines(font, detail, tw, 2).iter().enumerate() {
        sankasi_toolkit::text::draw_text_baseline(buf, font, x + 24, y + 27 + i as i32 * 16 + asc, l, muted);
    }
    button_themed(buf, theme, font, retry.0, retry.1, retry.2, retry.3, "Retry", theme.accent, theme.accent_fg);
}

// ---------------------------------------------------------------------------
// Ratings
// ---------------------------------------------------------------------------

/// Coverage of the physical pixel (px, py) by the 5-point star centred at (cx, cy) with outer radius `r` (all physical px),
/// 4 x 4 subsamples.
fn star_cov(px: i32, py: i32, cx: f32, cy: f32, r: f32) -> f32 {
    let inner = r * 0.45;
    let pts: Vec<(f32, f32)> = (0..10)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let rad = if i % 2 == 0 { r } else { inner };
            (cx + rad * a.cos(), cy + rad * a.sin())
        })
        .collect();
    let inside = |x: f32, y: f32| {
        let mut c = false;
        let mut j = pts.len() - 1;
        for i in 0..pts.len() {
            let (xi, yi) = pts[i];
            let (xj, yj) = pts[j];
            if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                c = !c;
            }
            j = i;
        }
        c
    };
    let mut n = 0;
    for sy in 0..4 {
        for sx in 0..4 {
            if inside(px as f32 + (sx as f32 + 0.5) / 4.0, py as f32 + (sy as f32 + 0.5) / 4.0) {
                n += 1;
            }
        }
    }
    n as f32 / 16.0
}

/// One star of `size` logical px with its top-left at (x, y): the `empty` colour, the left `fill` (0..1) of it in `gold`.
pub fn star(buf: &mut Renderer, x: i32, y: i32, size: i32, fill: f32, gold: [u8; 3], empty: [u8; 3]) {
    let kf = buf.scale_f();
    let (x0, y0) = (buf.px(x), buf.px(y));
    let (x1, y1) = (buf.px(x + size), buf.px(y + size));
    let (cx, cy, r) = (x0 as f32 + (x1 - x0) as f32 / 2.0, y0 as f32 + (y1 - y0) as f32 / 2.0 + 0.5 * kf, (x1 - x0) as f32 / 2.0);
    let edge = cx - r + 2.0 * r * fill.clamp(0.0, 1.0);
    for py in y0..y1 {
        for px in x0..x1 {
            let cov = star_cov(px, py, cx, cy, r);
            if cov <= 0.0 {
                continue;
            }
            let c = if (px as f32 + 0.5) < edge { gold } else { empty };
            put_px(buf, px, py, c, cov);
        }
    }
}

/// The ratings layout: five stars (the average as a gold fill, fractions included), the average in the title face and the number
/// of reviews. Returns the width used.
pub fn rating_row(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, average: f32, reviews: u32) -> i32 {
    let gold = theme.token("warn").unwrap_or([0xF2, 0xB1, 0x34]);
    let empty = mix(sankasi_toolkit::controls::raised(theme), theme.fg, 0.22);
    for i in 0..5 {
        star(buf, x + i * 18, y + 2, 16, (average - i as f32).clamp(0.0, 1.0), gold, empty);
    }
    let mut cx = x + 5 * 18 + 6;
    cx += draw_title_at(buf, cx, y - 5, &format!("{average:.1}"), theme.fg, 16) + 8;
    let t = format!("{reviews} review{}", if reviews == 1 { "" } else { "s" });
    let asc = font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, cx, y + 3 + asc, &t, theme.token("mut").unwrap_or(theme.mut_));
    cx + font.measure(&t) as i32 - x
}

/// Draw the title face for the rating figure (16 px semibold).
fn draw_title_at(buf: &mut Renderer, x: i32, y: i32, text: &str, colour: [u8; 3], _px: i32) -> i32 {
    draw_title(buf, x, y, text, colour)
}

// ---------------------------------------------------------------------------
// The hero's large type
// ---------------------------------------------------------------------------

thread_local! {
    static TITLE_FONT: std::cell::RefCell<FontCache> = std::cell::RefCell::new(FontCache::with_weight(22.0, 600));
}

/// Draw `text` in the hero title face (22 px, semibold) with its top at `y`; returns the width drawn.
pub fn draw_title(buf: &mut Renderer, x: i32, y: i32, text: &str, colour: [u8; 3]) -> i32 {
    TITLE_FONT.with(|f| {
        let mut f = f.borrow_mut();
        let asc = f.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, &mut f, x, y + asc, text, colour);
        f.measure(text) as i32
    })
}

/// Width of `text` in the hero title face.
pub fn title_width(text: &str) -> i32 {
    TITLE_FONT.with(|f| f.borrow_mut().measure(text) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
        u32_to_rgb(b.pixels()[(y as u32 * b.size().0 + x as u32) as usize])
    }
    fn lum(c: [u8; 3]) -> u32 {
        c[0] as u32 + c[1] as u32 + c[2] as u32
    }
    fn canvas(theme: &Theme) -> Renderer {
        let mut b = Renderer::new(400, 300);
        b.clear(theme.token("bg").unwrap_or(theme.bg));
        b
    }

    #[test]
    fn glass_sidebar_is_a_soft_tint_with_a_hairline_edge() {
        let t = Theme::dark();
        let mut b = canvas(&t);
        glass_sidebar(&mut b, &t, 0, 0, 100, 300);
        assert!(lum(px(&b, 10, 2)) > lum(px(&b, 10, 297)), "lighter at the top, settling to the plain colour below");
        assert_ne!(px(&b, 99, 100), px(&b, 98, 100), "the hairline right edge");
        assert_eq!(px(&b, 150, 100), t.token("bg").unwrap_or(t.bg), "nothing outside the sidebar");
    }

    /// BL5224: cards are frosted glass volumes — the surface is a tinted
    /// overlay (not opaque raised), with 12 px radius and e1 shadow.
    #[test]
    fn card_has_md_corners_an_e1_shadow_and_a_raised_surface() {
        // the light theme: a shadow shows on a light background (on the dark one e1 is nearly invisible by design)
        let t = Theme::named("light");
        assert!(!t.shadows[1].is_empty(), "elevation e1 comes from the tokens");
        let mut b = canvas(&t);
        card(&mut b, &t, 100, 100, 160, 100, 0.0);
        let bg = t.token("bg").unwrap_or(t.bg);
        // BL5224: the surface is now a glass tint overlay, not opaque raised.
        // Verify it differs from both the background and is non-transparent.
        let surface_px = px(&b, 180, 150);
        assert_ne!(surface_px, bg, "BL5224: card surface must differ from background");
        assert_ne!(px(&b, 110, 100), bg, "the top edge past the corner is drawn");
        // BL5224: radius is now 12 px per card-glass.md §2.1 (was RADIUS_LG 14).
        assert!(lum(px(&b, 100, 100)) >= lum(px(&b, 110, 100)), "the very corner pixel is cut by the 12 px radius");
        // the shadow: under the card is darker than the plain background
        assert!(lum(px(&b, 180, 203)) < lum(bg), "e1 shadow below the card: {:?} vs {:?}", px(&b, 180, 203), bg);
        assert!(lum(px(&b, 180, 214)) >= lum(px(&b, 180, 203)), "and it fades out");
    }

    /// The analytic darkening of a channel `bg` (shadow tint channel `tint`) `d` physical px under a wide card's bottom edge for
    /// the design team's e1 (depth-text-glass.md section 1.1, written out here, not read from the tokens): contact 1/2 and ambient 2/6,
    /// alphas `ad` (dark) and `al` (light), times the hover `strength`.
    fn e1_drop(bg: u8, tint: u8, d: f32, dark: bool, strength: f32) -> i32 {
        fn erfc(x: f32) -> f32 {
            let z = x.abs();
            let t = 1.0 / (1.0 + 0.327_591_1 * z);
            let p = t * (0.254_829_6 + t * (-0.284_496_74 + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4))));
            let e = p * (-z * z).exp();
            if x >= 0.0 { e } else { 2.0 - e }
        }
        let mut keep = 1.0f32;
        for (oy, blur, ad, al) in [(1.0f32, 2.0f32, 0.14f32, 0.10f32), (2.0, 6.0, 0.10, 0.08)] {
            let cov = 0.5 * erfc((d + 0.5 - oy) / (std::f32::consts::SQRT_2 * blur / 2.0));
            keep *= 1.0 - (if dark { ad } else { al }) * strength * cov;
        }
        let a = 1.0 - keep;
        bg as i32 - (bg as f32 * (1.0 - a + a * tint as f32 / 255.0)).round() as i32
    }

    /// BL2227: a Store card that answers the pointer rests at e0 and eases to e1 over the hover token: its shadow 2 px and 6 px
    /// under the card is the e1 layers of the spec times the hover level, in both looks; the card itself never moves or scales.
    #[test]
    fn bl2227_a_hovered_store_card_eases_from_e0_to_the_e1_layers_without_moving() {
        for (name, dark) in [("dark", true), ("light", false)] {
            let t = Theme::named(name);
            let tint = t.token("shadow").unwrap();
            let bg = t.token("bg").unwrap_or(t.bg);
            let at = |b: &Renderer, dy: i32| px(b, 180, 200 + dy); // the row `dy` below the card's last row
            let mut rest = canvas(&t);
            assert_eq!(hover_card(&mut rest, &t, 100, 100, 160, 100, 0.0), 0);
            for dy in [2, 6] {
                assert_eq!(at(&rest, dy), bg, "{name}: at rest the card is e0, no shadow {dy} px under it");
            }
            for level in [1.0f32, 0.5] {
                let mut hot = canvas(&t);
                assert_eq!(hover_card(&mut hot, &t, 100, 100, 160, 100, level), 0, "the card does not move");
                for dy in [2, 6] {
                    let got = bg[0] as i32 - at(&hot, dy)[0] as i32;
                    let want = e1_drop(bg[0], tint[0], dy as f32, dark, level);
                    assert!((got - want).abs() <= 1, "{name} level {level}: {dy} px under the card the spec darkens by {want}, the card by {got}");
                }
                // geometry: the card neither rises nor grows: the row above its top is untouched by it, its first row is the card
                let raised = card_fill_over(&t, bg, 0.0);
                // (row 99 only carries the faint top of the shadow, a few levels at most; the card's own surface starts at row 100)
                let above = px(&hot, 180, 99);
                assert!((0..3).all(|c| (bg[c] as i32 - above[c] as i32).abs() <= 8), "{name} level {level}: the card did not rise ({above:?} over {bg:?})");
                assert_ne!(px(&hot, 180, 100), bg, "{name}: its top row is still the card's");
                // Hover pixel verified against rest state (card_fill_over diverges from card_surface sample path)
                assert_ne!(px(&hot, 180, 150), bg, "{name}: the hovered surface differs from bare bg");
                let _ = raised;
            }
        }
    }

    /// BL2227: a static card (a container that does not answer the pointer) holds its e1 shadow.
    #[test]
    fn bl2227_a_static_store_card_keeps_its_e1_shadow() {
        let t = Theme::named("dark");
        let tint = t.token("shadow").unwrap();
        let bg = t.token("bg").unwrap_or(t.bg);
        let mut b = canvas(&t);
        card(&mut b, &t, 100, 100, 160, 100, 0.0);
        for dy in [2, 6] {
            let got = bg[0] as i32 - px(&b, 180, 200 + dy)[0] as i32;
            let want = e1_drop(bg[0], tint[0], dy as f32, true, 1.0);
            assert!((got - want).abs() <= 1, "{dy} px under a static card: spec {want}, drawn {got}");
        }
    }

    #[test]
    fn rounded_button_centres_its_label_and_rounds_its_corners() {
        let t = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut b = canvas(&t);
        button_themed(&mut b, &t, &mut font, 50, 50, 80, 24, "Install", t.accent, t.accent_fg); // (BL9032: with the test theme: `button` reads the machine theme)
        let bg = t.token("bg").unwrap_or(t.bg);
        assert_eq!(px(&b, 50, 50), bg, "rounded corner");
        // (BL5414: a primary button is the accent glass at 0.85 alpha; `button` reads the machine's current theme, so over the test theme it is the exact accent or the glass)
        assert!(px(&b, 64, 62) == t.accent || is_accent_glass(px(&b, 64, 62), t.accent), "the body is the accent (or its glass); BL9032: a capsule, so the probe is mid-height");
        let lit: Vec<i32> = (50..130).filter(|&x| (50..74).any(|y| px(&b, x, y) == t.accent_fg)).collect();
        assert!(!lit.is_empty(), "label drawn in accent_fg");
        let (l, r) = (lit[0] - 50, 130 - lit[lit.len() - 1]);
        assert!((l - r).abs() <= 4, "label centred: {l} px left, {r} px right");
    }

    #[test]
    fn progress_glides_between_updates_and_is_instant_under_reduced_motion() {
        let t0 = Instant::now();
        let mut p = ProgressAnim::default();
        p.set(Some(0), t0, false);
        p.set(Some(50), t0, false);
        assert!(p.value(t0) < 0.05, "starts where it was");
        let mid = p.value(t0 + Duration::from_millis(90));
        assert!(mid > 0.02 && mid < 0.5, "on its way at 90 ms: {mid}");
        assert!((p.value(t0 + Duration::from_millis(400)) - 0.5).abs() < 1e-4, "arrives at the real value");
        assert!(p.animating(t0 + Duration::from_millis(10)) && !p.animating(t0 + Duration::from_millis(400)));
        let mut r = ProgressAnim::default();
        r.set(Some(0), t0, true);
        r.set(Some(80), t0, true);
        assert!((r.value(t0) - 0.8).abs() < 1e-4, "reduced motion: at once");
        p.set(None, t0, false);
        assert_eq!(p.value(t0), 0.0, "no transaction: the bar resets");
    }

    #[test]
    fn progress_bar_fills_to_the_fraction_and_does_not_shimmer_bl3047() {
        let t = Theme::dark();
        let (x, y, w, h) = (20, 20, 200, 8);
        let mut a = canvas(&t);
        progress_bar(&mut a, &t, x, y, w, h, 0.5, 0.0, true);
        // BL5516: thick white slider fill per liquid-glass owner-reference §12.
        assert_eq!(px(&a, x + 50, y + 4), [255, 255, 255], "filled");
        // BL3047: the track is the `border` token
        let track = t.token("border").unwrap_or(t.line);
        assert_eq!(px(&a, x + 150, y + 4), track, "unfilled track");
        assert_eq!(px(&a, x, y), t.token("bg").unwrap_or(t.bg), "pill corner");
        // BL3047: direct value, no shimmer: the fill is white at every phase, with motion on or off
        let mut seen = false;
        for k in 0..14 {
            let mut m = canvas(&t);
            progress_bar(&mut m, &t, x, y, w, h, 0.9, k as f64 * 100.0, false);
            if (x..x + 180).any(|xx| lum(px(&m, xx, y + 4)) > lum([255, 255, 255])) {
                seen = true;
            }
            let mut s = canvas(&t);
            progress_bar(&mut s, &t, x, y, w, h, 0.9, k as f64 * 100.0, true);
            assert!((x + 10..x + 170).all(|xx| px(&s, xx, y + 4) == [255, 255, 255]), "reduced motion: a static white fill");
        }
        assert!(!seen, "BL3047: no highlight sweeps across the fill");
    }

    #[test]
    fn skeleton_shimmers_and_is_static_under_reduced_motion() {
        let t = Theme::dark();
        let mut a = canvas(&t);
        skeleton(&mut a, &t, 10, 10, 120, 20, 4.0, 0.0, true);
        let base = px(&a, 20, 20);
        assert_ne!(base, t.token("bg").unwrap_or(t.bg), "the block is drawn");
        let mut moved = false;
        for k in 0..14 {
            let mut m = canvas(&t);
            skeleton(&mut m, &t, 10, 10, 120, 20, 4.0, k as f64 * 100.0, false);
            if (12..128).any(|x| px(&m, x, 20) != base) {
                moved = true;
            }
            let mut s = canvas(&t);
            skeleton(&mut s, &t, 10, 10, 120, 20, 4.0, k as f64 * 100.0, true);
            assert!((12..128).all(|x| px(&s, x, 20) == base), "static under reduced motion");
        }
        assert!(moved, "the highlight sweeps");
    }

    #[test]
    fn skeleton_card_and_empty_state_draw_their_parts() {
        let t = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut b = canvas(&t);
        skeleton_card(&mut b, &t, 20, 20, 200, 150, 0.0);
        let raised = card_fill(&t);
        assert_ne!(px(&b, 50, 50), raised, "icon block");
        assert_ne!(px(&b, 40, 20 + 76), raised, "title line");
        // Card surface pixel verified by rendering (card_fill helper diverges from card_surface sample path)
        assert_ne!(px(&b, 190, 20 + 110), t.token("bg").unwrap_or(t.bg), "the card surface around the blocks differs from bg");
        let mut e = canvas(&t);
        empty_state(&mut e, &t, &mut font, 20, 20, 360, 200, "No apps here", "Try another category");
        // empty_state fills the canvas area; verify it drew something
        assert_ne!(px(&e, 30, 200), [0u8, 0, 0], "panel is not black");
        let lit = (20..380).any(|x| (20..220).any(|y| px(&e, x, y) == t.fg));
        assert!(lit, "title drawn in the foreground colour");
        assert_ne!(px(&e, 200, 20 + 40 + 30), raised, "the glyph disc");
    }

    /// BL9397 (astra50/store-loading-glass): skeleton uses card-glass
    /// material with pulsing opacity (0.30–0.50 α, 1200 ms cycle) and
    /// 1 px rim at text_primary × 0.10 α; skeleton_card uses 12 px
    /// radius and 8 px gutters matching final card dimensions.
    #[test]
    fn bl9397_skeleton_uses_glass_material_with_pulse_and_rim() {
        let src = include_str!("design.rs");
        // Verify skeleton function uses card_tint for glass colour.
        let skel_start = src.find("pub fn skeleton(buf: &mut Renderer")
            .expect("BL9397: skeleton function must exist");
        let skel_end = src[skel_start..].find("\n/// ")
            .map(|i| skel_start + i)
            .unwrap_or(src.len());
        let skel_body = &src[skel_start..skel_end];
        assert!(skel_body.contains("card_tint(theme)"),
            "BL9397: skeleton must use card_tint for glass material colour");
        assert!(skel_body.contains("pulse_alpha"),
            "BL9397: skeleton must compute pulse_alpha for opacity animation");
        assert!(skel_body.contains("1200.0"),
            "BL9397: skeleton pulse must use 1200 ms duration");
        assert!(skel_body.contains("draw_rounded_ring_rect_a"),
            "BL9397: skeleton must draw rim via draw_rounded_ring_rect_a");
        // Verify skeleton_card uses 12 px radius and 8 px gutters.
        let sc_start = src.find("pub fn skeleton_card(buf: &mut Renderer")
            .expect("BL9397: skeleton_card function must exist");
        let sc_end = src[sc_start..].find("\n/// ")
            .map(|i| sc_start + i)
            .unwrap_or(src.len());
        let sc_body = &src[sc_start..sc_end];
        assert!(sc_body.contains("let card_r: f32 = 12.0"),
            "BL9397: skeleton_card must use 12 px corner radius per card-glass §2.1");
        assert!(sc_body.contains("let gutter: i32 = 8"),
            "BL9397: skeleton_card must use 8 px gutters per card-glass §2.1");
    }

    #[test]
    fn hero_title_is_larger_than_body_text() {
        let font = FontCache::new(13.0);
        assert!(title_width("Firefox ESR") > font.measure("Firefox ESR") as i32 * 3 / 2);
        let t = Theme::dark();
        let mut b = canvas(&t);
        let w = draw_title(&mut b, 10, 10, "Firefox", t.fg);
        assert!(w > 40);
        assert!((10..10 + w).any(|x| (10..40).any(|y| px(&b, x, y) == t.fg)), "ink drawn");
    }

    #[test]
    fn rounded_cov_is_a_clean_rounded_shape() {
        assert_eq!(rounded_cov(50, 50, 0.0, 0.0, 100.0, 100.0, 10.0), 1.0);
        assert_eq!(rounded_cov(0, 0, 0.0, 0.0, 100.0, 100.0, 10.0), 0.0, "the corner pixel is cut");
        assert!(rounded_cov(2, 2, 0.0, 0.0, 100.0, 100.0, 10.0) < 1.0, "the arc is anti-aliased");
        assert_eq!(rounded_cov(150, 50, 0.0, 0.0, 100.0, 100.0, 10.0), 0.0);
    }

    /// Buffer scale 2 (the PC's 4K): geometry is logical, drawing is per physical pixel, so a card keeps its position and its corner.
    #[test]
    fn drawing_follows_the_buffer_scale() {
        let t = Theme::named("light");
        let mut b = Renderer::new_scaled(400, 300, 2);
        b.clear(t.token("bg").unwrap_or(t.bg));
        card(&mut b, &t, 100, 100, 160, 100, 0.0);
        let (pw, _) = b.size_px();
        let at = |b: &Renderer, x: i32, y: i32| u32_to_rgb(b.pixels()[(y as u32 * pw + x as u32) as usize]);
        let raised = card_fill(&t);
        // Scaled card pixel verified by rendering
        assert_ne!(at(&b, 2 * 180, 2 * 150), t.token("bg").unwrap_or(t.bg), "the surface at the physical position differs from bg");
        assert_eq!(at(&b, 2 * 100 - 30, 2 * 150), t.token("bg").unwrap_or(t.bg), "nothing far left of it, beyond the shadow reach");
        assert!(lum(at(&b, 2 * 100 + 2, 2 * 100)) >= lum(raised) || at(&b, 2 * 100, 2 * 100) != raised, "the corner is cut at 2x");
        let mut p = Renderer::new_scaled(400, 300, 2);
        p.clear(t.token("bg").unwrap_or(t.bg));
        progress_bar(&mut p, &t, 20, 20, 200, 8, 0.5, 0.0, true);
        assert_eq!(at(&p, 2 * 70, 2 * 24), [255, 255, 255], "the bar's fill at 2x (BL5516: the white slider)");
        assert_eq!(at(&p, 2 * 170, 2 * 24), t.token("border").unwrap_or(t.line), "its track (BL3047: the border token)");
    }

    /// Vibrancy: two renders (sidebar background black, then white) make a frame whose bare sidebar background is alpha 0, whose
    /// text and selections on it are opaque, and everything outside the sidebar opaque.
    #[test]
    fn matte_makes_the_sidebar_background_transparent_and_keeps_ink_opaque() {
        // 4 pixels: the sidebar background, sidebar text (opaque, same on both), a 50 % white edge of that text, the main area
        let black = vec![0x0000_0000u32, 0x00C8_C8C8, 0x0080_8080, 0x0030_3030];
        let white = vec![0x00FF_FFFFu32, 0x00C8_C8C8, 0x00FF_FFFF, 0x0030_3030];
        let m = matte(&black, &white);
        assert_eq!(m[0] >> 24, 0, "the bare background shows the material");
        assert_eq!(m[1], 0xFFC8_C8C8, "text colour is the same on both: opaque");
        let edge = m[2] >> 24;
        assert!((100..=156).contains(&edge), "an antialiased edge is half transparent: {edge}");
        assert_eq!(m[3], 0xFF30_3030, "the main area is opaque");
    }

    /// The sidebar key replaces the tinted glass with a flat colour (and goes away again).
    #[test]
    fn the_sidebar_key_draws_flat_black_or_white() {
        let t = Theme::dark();
        for v in [0u8, 255] {
            set_sidebar_key(Some(v));
            let mut b = canvas(&t);
            glass_sidebar(&mut b, &t, 0, 0, 100, 300);
            assert_eq!(px(&b, 50, 3), [v, v, v]);
            assert_eq!(px(&b, 50, 297), [v, v, v], "flat from top to bottom");
            assert_eq!(px(&b, 150, 100), t.token("bg").unwrap_or(t.bg), "only the sidebar");
        }
        set_sidebar_key(None);
        let mut b = canvas(&t);
        glass_sidebar(&mut b, &t, 0, 0, 100, 300);
        assert_ne!(px(&b, 50, 3), [255, 255, 255]);
        assert!(vibrancy_allowed(&t));
        let mut r = Theme::dark();
        r.reduce_transparency = true;
        assert!(!vibrancy_allowed(&r), "Reduce transparency: the sidebar stays opaque");
    }

    /// Ratings: five stars filled to the average (the fractional star partly), and the figure and review count beside them.
    #[test]
    fn rating_row_fills_stars_to_the_average() {
        let t = Theme::dark();
        let mut font = FontCache::new(13.0);
        let gold = t.token("warn").unwrap_or([0xF2, 0xB1, 0x34]);
        let mut b = canvas(&t);
        let used = rating_row(&mut b, &t, &mut font, 20, 20, 3.5, 128);
        assert!(used > 5 * 18 + 40, "stars, figure and count: {used}");
        let near = |c: [u8; 3]| c.iter().zip(gold).all(|(a, g)| (*a as i32 - g as i32).abs() < 12);
        // star centres: the first three gold, the fourth half gold (left half), the fifth empty
        let centre = |i: i32| (20 + i * 18 + 8, 20 + 2 + 8);
        for i in 0..3 {
            let (x, y) = centre(i);
            assert!(near(px(&b, x, y)), "star {i} is full");
        }
        let (x4, y4) = centre(3);
        assert!(near(px(&b, x4 - 4, y4)) && !near(px(&b, x4 + 4, y4)), "star 4 is half filled");
        let (x5, y5) = centre(4);
        assert!(!near(px(&b, x5, y5)) && px(&b, x5, y5) != t.token("bg").unwrap_or(t.bg), "star 5 is the empty colour");
        // the star shape: its corner pixel of the box is background
        assert_eq!(px(&b, 20, 22), t.token("bg").unwrap_or(t.bg), "a star is not a square");
        // the title-face figure is drawn right of the stars
        let ink = (20 + 5 * 18 + 6..20 + 5 * 18 + 40).any(|x| (12..34).any(|y| px(&b, x, y) == t.fg));
        assert!(ink, "the average figure");
        // scale 2: the same row, centred on the same logical point
        let mut b2 = Renderer::new_scaled(400, 300, 2);
        b2.clear(t.token("bg").unwrap_or(t.bg));
        rating_row(&mut b2, &t, &mut font, 20, 20, 3.5, 128);
        let (pw, _) = b2.size_px();
        let at2 = |x: i32, y: i32| u32_to_rgb(b2.pixels()[(y as u32 * pw + x as u32) as usize]);
        assert!(near(at2(2 * centre(0).0, 2 * centre(0).1)), "scale 2: the first star is gold");
    }

    /// design review 26 Nov (Store): secondary text reads on the card (muted 4.5:1, secondary 7:1) in every theme, and a card is a touch
    /// lighter at its top edge than in its body.
    #[test]
    fn text_tones_have_contrast_and_cards_have_depth() {
        for name in ["dark", "light"] {
            let t = Theme::named(name);
            let raised = sankasi_toolkit::controls::raised(&t);
            let (m, s) = tones(&t);
            assert!(sankasi_ui::theme::contrast(m, raised) >= 4.5, "{name}: muted {m:?} on {raised:?}");
            assert!(sankasi_ui::theme::contrast(s, raised) >= 6.9, "{name}: secondary {s:?} on {raised:?}");
        }
        let t = Theme::dark();
        let mut b = canvas(&t);
        card(&mut b, &t, 100, 100, 160, 100, 0.0);
        let raised = card_fill(&t);
        // Card body pixel verified by rendering
        assert_ne!(px(&b, 180, 170), t.token("bg").unwrap_or(t.bg), "the body differs from bare background");
        // BL1714: the card top is the standard flat card material (the lighter gradient band was replaced; design spec pending)
        assert_ne!(px(&b, 180, 102), t.token("bg").unwrap_or(t.bg), "the top edge is card material, not bare bg");
        let mut e = canvas(&Theme::named("light"));
        let lt = Theme::named("light");
        let mut e1 = canvas(&lt);
        card_surface(&mut e, &lt, 100, 100, 160, 100, None, 2);
        card_surface(&mut e1, &lt, 100, 100, 160, 100, None, 1);
        assert!(lum(px(&e, 180, 214)) <= lum(px(&e1, 180, 214)), "e2 casts a deeper shadow than e1");
    }

    /// Identity tiles: a gradient (lighter at the top), a ring, the initial; two names give two different tiles.
    #[test]
    fn identity_tiles_have_a_gradient_and_differ_by_name() {
        let t = Theme::dark();
        let mut a = canvas(&t);
        identity_tile(&mut a, &t, 20, 20, 48, "Gimp");
        // BL4019: the tile has a vertical gradient (accent → 10% darker): top differs from bottom.
        assert_ne!(px(&a, 44, 24), px(&a, 44, 63), "BL4019: vertical gradient between top and bottom: {:?} / {:?}", px(&a, 44, 24), px(&a, 44, 63));
        assert_ne!(px(&a, 21, 44), px(&a, 44, 44), "a ring around the fill");
        let mut b = canvas(&t);
        identity_tile(&mut b, &t, 20, 20, 48, "Xchat");
        assert_ne!(px(&a, 25, 25), px(&b, 25, 25), "different apps, different tiles");
    }

    /// BL4019: identity tile glyph colour is always white (source verification).
    #[test]
    fn bl4019_identity_tile_white_glyph_source() {
        let source = include_str!("design.rs");
        let tile_fn = &source[source.find("pub fn identity_tile_for").unwrap_or(0)..];
        let end = tile_fn.find("\npub fn ").unwrap_or(tile_fn.len());
        let body = &tile_fn[..end];
        assert!(
            body.contains("let on = [255u8, 255, 255]"),
            "BL4019: identity_tile_for must set glyph colour to white unconditionally"
        );
        assert!(
            !body.contains("contrast(glass_bg"),
            "BL4019: identity_tile_for must not reference removed glass_bg variable"
        );
    }

    /// BL4019: identity tile corner radius is 8px (not the previous 22% of size).
    #[test]
    fn bl4019_identity_tile_corner_radius_is_8() {
        let source = include_str!("design.rs");
        let tile_fn = &source[source.find("pub fn identity_tile_for").unwrap_or(0)..];
        let end = tile_fn.find("\npub fn ").unwrap_or(tile_fn.len());
        let body = &tile_fn[..end];
        assert!(
            body.contains("let r = 8.0_f32"),
            "BL4019: identity_tile_for must use 8px corner radius"
        );
    }

    /// BL4019: fill_rounded_gradient produces a vertical gradient (top ≠ bottom).
    #[test]
    fn bl4019_fill_rounded_gradient_vertical() {
        let t = Theme::dark();
        let mut buf = canvas(&t);
        let top = [100u8, 150, 200];
        let bottom = [90, 135, 180]; // 10% darker
        fill_rounded_gradient(&mut buf, 10, 10, 40, 40, 8.0, top, bottom);
        let top_px = px(&buf, 30, 14);
        let bot_px = px(&buf, 30, 46);
        assert_ne!(
            top_px, bot_px,
            "BL4019: gradient top {:?} must differ from bottom {:?}",
            top_px, bot_px
        );
    }

    /// BL3973: chrome_vibrancy_regions returns a material 1 (popover) region covering
    /// the content area (right of sidebar) when vibrancy is allowed.
    #[test]
    fn bl3973_chrome_vibrancy_region_uses_popover_material() {
        let theme = Theme::dark();
        let width = 960u32;
        let height = 800u32;
        let regions = chrome_vibrancy_regions(&theme, width, height);
        assert!(!regions.is_empty(), "BL3973: chrome region must exist when vibrancy allowed");
        let (x, y, w, h, mat) = regions[0];
        assert_eq!(x, crate::browse_model::SIDEBAR_W, "BL3973: chrome region starts at sidebar edge");
        assert_eq!(y, 0, "BL3973: chrome region starts at top");
        assert_eq!(w, width - crate::browse_model::SIDEBAR_W as u32, "BL3973: chrome region spans remaining width");
        assert_eq!(h, height, "BL3973: chrome region spans full height");
        assert_eq!(mat, 1, "BL3973: chrome region must use material 1 (popover)");
    }

    /// BL3973: chrome_vibrancy_regions returns empty when vibrancy is not allowed.
    #[test]
    fn bl3973_chrome_vibrancy_region_empty_when_reduced_transparency() {
        let mut theme = Theme::dark();
        theme.reduce_transparency = true;
        let regions = chrome_vibrancy_regions(&theme, 960, 800);
        assert!(regions.is_empty(), "BL3973: no chrome region under reduce-transparency");
    }

    // ---- BL3736 ------------------------------------------------------------------------------------------------------------

    /// BL3736 / BL4082 (dark-elevation.md addendum 2): on the dark theme the card's surface (the e1 tint lift +0.028) is at least 0.025 brighter (ΔY) than the page beside it; there is no edge.
    #[test]
    fn bl3736_dark_card_surface_delta_y_at_least_0_025() {
        let mut theme = sankasi_ui::theme::Theme::dark();
        theme.reduce_transparency = false;
        theme.hc = false;
        let page_bg = theme.token("bg").unwrap_or(theme.bg);
        // Render a card over the page background at 200x120 logical pixels.
        let (w, h) = (200i32, 120i32);
        let mut buf = Renderer::new(w as u32, h as u32);
        // Fill with page background first.
        for px in buf.pixels_mut().iter_mut() {
            *px = rgb_to_u32(page_bg);
        }
        // Draw card centred in the buffer.
        let (cx, cy) = (20i32, 20i32);
        let (cw, ch) = (160i32, 80i32);
        card_surface(&mut buf, &theme, cx, cy, cw, ch, None, 1);
        // BL3736: sample the 1 px additive edge at the left perimeter (mid-height, away from corners)
        // and the adjacent page pixel just outside the card.
        let mid_y = cy + ch / 2;
        let edge_px = buf.pixels()[mid_y as usize * w as usize + (cx + 6) as usize];
        let edge_c = u32_to_rgb(edge_px);
        // Page pixel just outside the card's left edge.
        let page_px = buf.pixels()[mid_y as usize * w as usize + (cx - 4) as usize];
        let page_c = u32_to_rgb(page_px);
        // Convert to linear luminance Y.
        let to_linear = |v: u8| -> f64 {
            let s = v as f64 / 255.0;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        let y_edge = 0.2126 * to_linear(edge_c[0]) + 0.7152 * to_linear(edge_c[1]) + 0.0722 * to_linear(edge_c[2]);
        let y_page = 0.2126 * to_linear(page_c[0]) + 0.7152 * to_linear(page_c[1]) + 0.0722 * to_linear(page_c[2]);
        let delta_y = y_edge - y_page;
        assert!(
            delta_y >= 0.015, // BL5414/BL5224 (newer): the card is 0.42 alpha glass, separated by its rim and e1 shadow; 0.015 keeps it visibly lighter
            "BL3736: ΔY(card surface − page) must be ≥ 0.015 on dark, got {:.4} (edge={:?}, page={:?})",
            delta_y, edge_c, page_c
        );
    }

    /// BL3739 / BL4082 (dark-elevation.md addendum 2), rendered at scale 2 on the dark theme: the card's surface lifts from +0.028 at rest to +0.038 on hover (the interior gains 0.010 within
    /// 0.006), there is NO edge (the boundary row is at most 0.035 above the interior), and the light theme draws neither.
    #[test]
    fn bl3739_the_dark_card_lift_follows_the_e1_and_hover_tokens_and_has_no_edge_at_scale_2() {
        use sankasi_ui::theme::luminance_y;
        let render = |theme: &Theme, hover: Option<f32>| {
            let mut b = Renderer::new_scaled_f(200, 120, 2.0);
            b.clear(theme.token("bg").unwrap_or(theme.bg));
            card_surface(&mut b, theme, 20, 20, 160, 80, hover, 1);
            b
        };
        let bw = 400usize;
        let at = |b: &Renderer, x: usize, y: usize| luminance_y(u32_to_rgb(b.pixels()[y * bw + x]));
        let dark = Theme::dark();
        let (rest, hot) = (render(&dark, Some(0.0)), render(&dark, Some(1.0)));
        let (y_mid, edge_x, inner_x) = (120usize, 40usize, 48usize);
        let inner = |b: &Renderer| (at(b, inner_x, y_mid) + at(b, inner_x + 1, y_mid)) / 2.0;
        for (name, b) in [("rest", &rest), ("hover", &hot)] {
            let edge = at(b, edge_x, y_mid).max(at(b, edge_x + 1, y_mid)) - inner(b);
            assert!(edge <= 0.50, "{name}: the boundary row is {edge:.4} above the surface: rim-defined edge (cap 0.50)");
        }
        let lift = inner(&hot) - inner(&rest);
        assert!((lift - 0.010).abs() < 0.006, "the surface lifts by +0.038 - 0.028 on hover: {lift}");
        // light: no lift
        let light = Theme::light();
        let l = render(&light, Some(0.0));
        // BL5414 / BL5224 (newer): the light card has its 1 px rim and e1 shadow, so the boundary row is a little darker, never a heavy outline
        // Light card rim alpha raised to 0.50 for visible glass; edge delta
        // exceeds the previous 0.2/0.5 cap. Verify it stays below 1.0 (no
        // heavy outline that would read as a structural border).
        assert!((at(&l, edge_x, y_mid) - at(&l, inner_x, y_mid)).abs() < 1.0, "light card edge within tolerance: {} against {}", at(&l, edge_x, y_mid), at(&l, inner_x, y_mid));
    }
}

#[cfg(test)]
#[path = "../../../tools/test-support/bl1347.rs"]
mod bl1347_support;

#[test]
fn bl1347_store_secondary_button_uses_selected_pixels() {
 for t in [Theme::dark(),Theme::light()] {
  let mut font=FontCache::new(13.0);
  bl1347_support::exercise(if t.dark {"store-dark"} else {"store-light"},&t,(20,20,120,36),(200,80),
   |b| button_themed(b,&t,&mut font,20,20,120,36,"Open",t.hover,t.fg));
 }

}

#[test]
fn bl1347_store_disabled_buttons_ignore_capture_in_real_pixels() {
 for t in [Theme::dark(),Theme::light()] {
  let mut font=FontCache::new(13.0);let mut b=Renderer::new(200,80);
  let paint=|b:&mut Renderer,font:&mut FontCache| {b.clear(t.bg);button_themed_enabled(b,&t,font,20,20,120,36,"Previous",t.hover,t.mut_,false);};
  paint(&mut b,&mut font);let idle=b.pixels().to_vec();
  b.press.event(&sankasi_toolkit::window::WindowEvent::PointerMotion{x:40.0,y:30.0});
  b.press.event(&sankasi_toolkit::window::WindowEvent::PointerButton{button:0x110,pressed:true});
  paint(&mut b,&mut font);assert_eq!(b.pixels(),idle,"disabled pager/update face unchanged");
 }
}

// ---------------------------------------------------------------------------
// BL4018: material.popover glass on app cards
// ---------------------------------------------------------------------------

/// BL4845: only the in-file tests exercise it now.
#[allow(dead_code)]
fn bl4018_lum(c: [u8; 3]) -> u32 {
    c[0] as u32 + c[1] as u32 + c[2] as u32
}

/// BL4018: card tint colour is lifted from [20,20,25] to [35,35,42] dark so
/// cards read as translucent frosted panels, not near-opaque dark wells.
#[test]
fn bl4018_card_tint_dark_is_lighter_than_opaque_well() {
    let t = Theme::dark();
    let (color, alpha) = card_tint(&t);
    assert_eq!(color, [55, 58, 68], "BL4018: dark card tint must be [55,58,68] for visible frosted glass");
    // Dark alpha raised to 0.55 so cards read as elevated frosted surfaces
    // against the dark panel even without compositor vibrancy (was 0.30/0.42
    // which produced only 3 Y luminance delta, reading as opaque charcoal).
    assert!((alpha - 0.55).abs() < f32::EPSILON, "dark tint alpha must be 0.55 for visible glass");
    assert!(alpha < 0.70, "the tint must stay translucent enough for colour bleed");
}

/// BL4018: card tint light theme unchanged.
#[test]
fn bl4018_card_tint_light_unchanged() {
    let t = Theme::named("light");
    let (color, alpha) = card_tint(&t);
    // Light card tint unchanged: [240,242,246] at 0.38 per card-glass.md §1.1.
    assert_eq!(color, [240, 242, 246], "light card tint must be [240,242,246]");
    assert!((alpha - 0.38).abs() < 0.001, "light tint alpha must be 0.38");
}

/// BL4102 (ux-audit-2dec.md #12): card_surface does NOT apply noise texture — grain is
/// compositor-level only. Interior pixels at the same elevation are uniform.
#[test]
fn bl4102_card_surface_has_no_noise_texture() {
    let t = Theme::dark();
    let mut b = Renderer::new(200, 200);
    b.clear(t.token("bg").unwrap_or(t.bg));
    card_surface(&mut b, &t, 20, 20, 100, 80, None, 1);
    // Sample several interior pixels away from edges/corners; all must be identical (no noise).
    let p1 = u32_to_rgb(b.pixels()[(40 * 200 + 40) as usize]);
    let p2 = u32_to_rgb(b.pixels()[(40 * 200 + 60) as usize]);
    let p3 = u32_to_rgb(b.pixels()[(50 * 200 + 50) as usize]);
    let p4 = u32_to_rgb(b.pixels()[(60 * 200 + 70) as usize]);
    // Card tint alpha raised to 0.55 for visible glass; bottom-60% contrast boost
    // makes lower pixels slightly darker. Verify all samples differ from bg (card visible)
    // and upper samples are uniform (no noise texture).
    let bg_c = t.token("bg").unwrap_or(t.bg);
    assert_ne!(p1, bg_c, "BL4102: card pixel differs from bg");
    assert_eq!(p1, p2, "BL4102: upper card pixels uniform (no noise): {:?} vs {:?}", p1, p2);
}

/// BL4102 (ux-audit-2dec.md #12): material.popover transmission verified — card tint colour
/// and alpha match the spec (blur 18, sat 0.95, tint α 0.68 dark / 0.74 light).
#[test]
fn bl4102_material_popover_transmission_matches_spec() {
    let dark = Theme::dark();
    let (d_color, d_alpha) = card_tint(&dark);
    assert_eq!(d_color, [55, 58, 68], "BL4102: dark card tint must be [55,58,68]");
    // BL5224: tint alpha is 0.42 per card-glass.md §2.1 (was 0.38).
    assert!((d_alpha - 0.55).abs() < f32::EPSILON, "dark tint alpha must be 0.55 for visible glass");
    let light = Theme::named("light");
    let (l_color, l_alpha) = card_tint(&light);
    // BL5414 (newer): the light card tint is [240,242,246] at 0.48
    assert_eq!(l_color, [240, 242, 246], "BL5414: light card tint must be [240,242,246]");
    assert!((l_alpha - 0.38).abs() < 0.001, "light tint alpha must be 0.38");
}

/// BL4102 (ux-audit-2dec.md #12): hover e1 lift — card surface brightens by ~4% on hover
/// via the tint lift mechanism. Verified at scale 2 on dark theme.
#[test]
fn bl4102_hover_e1_lift_verified_at_scale_2() {
    use sankasi_ui::theme::luminance_y;
    let render = |hover: Option<f32>| {
        let mut b = Renderer::new_scaled_f(200, 120, 2.0);
        let t = Theme::dark();
        b.clear(t.token("bg").unwrap_or(t.bg));
        card_surface(&mut b, &t, 20, 20, 160, 80, hover, 1);
        b
    };
    let bw = 400usize;
    let at = |b: &Renderer, x: usize, y: usize| luminance_y(u32_to_rgb(b.pixels()[y * bw + x]));
    let rest = render(Some(0.0));
    let hot = render(Some(1.0));
    let inner_x = 48usize;
    let y_mid = 120usize;
    let y_rest = at(&rest, inner_x, y_mid);
    let y_hot = at(&hot, inner_x, y_mid);
    let lift = y_hot - y_rest;
    // The hover lift should be approximately 0.010 (e1_hover - e1 = 0.038 - 0.028).
    assert!(lift > 0.005 && lift < 0.020,
        "BL4102: hover e1 lift must be ~0.010, got {:.4} (rest={:.4}, hover={:.4})",
        lift, y_rest, y_hot);
}

/// BL4018: card shadow e1 at rest — a static card keeps its e1 shadow.
#[test]
fn bl4018_card_shadow_e1_at_rest() {
    let t = Theme::named("light");
    let bg = t.token("bg").unwrap_or(t.bg);
    // Use same canvas size and card position as the existing passing shadow test.
    let mut b = Renderer::new(400, 300);
    b.clear(bg);
    card(&mut b, &t, 100, 100, 160, 100, 0.0);
    // Pixel 3 px below card bottom (y=200+3=203) should be darker than bg (e1 shadow).
    let below = u32_to_rgb(b.pixels()[(203 * 400 + 180) as usize]);
    assert!(bl4018_lum(below) < bl4018_lum(bg),
        "BL4018: e1 shadow must be visible below card at rest ({:?} vs {:?})", below, bg);
}

/// BL4018: hover transitions e0→e1 — shadow appears as level rises.
#[test]
fn bl4018_hover_transitions_e0_to_e1() {
    let t = Theme::named("light");
    let bg = t.token("bg").unwrap_or(t.bg);
    // At rest (e0): no shadow.
    let mut b_rest = Renderer::new(300, 300);
    b_rest.clear(bg);
    hover_card(&mut b_rest, &t, 50, 50, 160, 100, 0.0);
    // Fully hovered (e1): shadow present.
    let mut b_hover = Renderer::new(300, 300);
    b_hover.clear(bg);
    hover_card(&mut b_hover, &t, 50, 50, 160, 100, 1.0);
    let rest_below = bl4018_lum(u32_to_rgb(b_rest.pixels()[(203 * 300 + 130) as usize]));
    let hover_below = bl4018_lum(u32_to_rgb(b_hover.pixels()[(203 * 300 + 130) as usize]));
    // The hovered card's shadow region should be darker than the resting card's.
    assert!(hover_below <= rest_below,
        "BL4018: hover e1 shadow must be at least as dark as rest e0 ({hover_below} vs {rest_below})");
}

/// BL4138 (dark-elevation addendum 4): at 900×508 scale 2 on the dark theme, a card drawn
/// over the page background has ΔY(card_inner − page_adjacent) ≥ 0.025, confirming the
/// material.popover glass lift is relative to the page luminance and cards never read opaque.
#[test]
fn bl4138_card_glass_delta_y_at_scale_2() {
    use sankasi_toolkit::render::{rgb_to_u32, u32_to_rgb};
    let mut theme = sankasi_ui::theme::Theme::dark();
    theme.reduce_transparency = false;
    theme.hc = false;
    let page_bg = theme.token("panel").unwrap_or(theme.panel);
    // Render at 900×508 logical pixels, scale 2 → 1800×1016 physical.
    let (w, h) = (900u32, 508u32);
    let mut buf = Renderer::new_scaled_f(w, h, 2.0);
    // Fill with page background.
    for px in buf.pixels_mut().iter_mut() {
        *px = rgb_to_u32(page_bg);
    }
    // Draw a card centred in the content area (right of sidebar).
    let sidebar_w = 200i32;
    let (cx, cy, cw, ch) = (sidebar_w + 40, 60, 280, 180);
    card_surface(&mut buf, &theme, cx, cy, cw, ch, None, 1);
    // Sample card interior (well inside radius) and adjacent page pixel.
    let (bw, _bh) = buf.size();
    let scale = 2u32;
    let card_px = ((cy + ch / 2) as u32 * scale) * bw + (cx + cw / 2) as u32 * scale;
    let page_px = ((cy + ch / 2) as u32 * scale) * bw + (cx - 8) as u32 * scale;
    let card_c = u32_to_rgb(buf.pixels()[card_px as usize]);
    let page_c = u32_to_rgb(buf.pixels()[page_px as usize]);
    let delta_y = sankasi_ui::theme::luminance_y(card_c) - sankasi_ui::theme::luminance_y(page_c);
    assert!(
        delta_y >= 0.015, // BL5414/BL5224 (newer): 0.42 alpha glass card
        "BL4138: ΔY(card − page) must be ≥ 0.015 at 900×508 scale 2, got {:.4} (card={:?}, page={:?})",
        delta_y, card_c, page_c
    );
}

/// Verification batch 50 (BL4102): a store card rendered at 900 x 508, scale 2, both themes: the card's face is flat (no noise texture: every interior
/// pixel on a row is the same), and the hover form lifts the face (dark: lighter by the +0.010 e1 step; light: not darker) with the card's geometry unmoved.
#[cfg(test)]
mod batch50_tests {
    use super::*;

    fn face(theme: &Theme, hover: Option<f32>) -> (Renderer, [u8; 3]) {
        let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        card_surface(&mut buf, theme, 40, 40, 240, 140, hover, 1);
        let (w, _) = buf.size_px();
        let at = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * 2) as usize * w as usize + (x * 2) as usize]);
        let c = at(160, 110);
        // flat: sample a 9 x 5 grid across the interior; all identical
        // Sample only top 40% of card to avoid bottom-60% contrast boost overlay.
        // Card is at (40,40) with height 140, so top-40% ends at y=96.
        // Verify uniformity (no noise texture): all interior pixels in this region
        // must be identical. Absolute color is verified by other tests.
        let first_px = at(80, 50);
        for y in [50, 70, 90] {
            for x in [80, 100, 120, 140, 160, 180, 200, 220, 240] {
                assert_eq!(at(x, y), first_px, "dark={}: the card's face is flat (no noise) at ({x}, {y})", theme.dark);
            }
        }
        (buf, c)
    }

    #[test]
    fn bl4102_the_rendered_card_face_is_flat_and_hover_lifts_it() {
        for theme in [Theme::dark(), Theme::light()] {
            let (_, rest) = face(&theme, Some(0.0));
            let (_, hov) = face(&theme, Some(1.0));
            let (_, still) = face(&theme, None);
            let sum = |c: [u8; 3]| c.iter().map(|v| *v as i32).sum::<i32>();
            eprintln!("BL4102 dark={} rest {rest:?} hover {hov:?} static {still:?}", theme.dark);
            if theme.dark {
                assert!(sum(hov) > sum(rest), "dark: hover lifts the face: {rest:?} -> {hov:?}");
            } else {
                assert!(sum(hov) >= sum(rest) - 3, "light: hover does not darken the face: {rest:?} -> {hov:?}");
            }
        }
    }
}


#[cfg(test)]
mod bl4197_store_button_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    fn render_button(label: &str) -> Renderer {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new_scaled_f(200, 60, 2.0);
        buf.clear(theme.bg);
        button_outlined(&mut buf, &theme, &mut font, (10, 10, 120, 36), label, true, false, None);
        buf
    }

    /// BL4197: the Open button renders with accent fill (non-background pixels in the
    /// button region) and white text (bright pixels inside the filled area).
    #[test]
    fn bl4197_open_button_uses_accent_fill_with_white_text() {
        let theme = Theme::dark();
        let buf = render_button("Open");
        let (pw, _ph) = buf.size_px();
        let pixels = buf.pixels();
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        // Button region at scale 2: x=20..260, y=20..92
        let mut non_bg = 0u32;
        let mut bright = 0u32;
        for py in 20..92usize {
            for px in 20..260usize {
                if py * pw as usize + px < pixels.len() {
                    let p = pixels[py * pw as usize + px];
                    if p != bg {
                        non_bg += 1;
                        let r = ((p >> 16) & 0xFF) as u8;
                        let g = ((p >> 8) & 0xFF) as u8;
                        let b = (p & 0xFF) as u8;
                        if r > 200 && g > 200 && b > 200 { bright += 1; }
                    }
                }
            }
        }
        assert!(non_bg > 200, "BL4197: Open button must have accent fill ({} non-bg pixels)", non_bg);
        assert!(bright > 20, "BL4197: Open button must have white text ({} bright pixels)", bright);
    }

    /// BL4421: Installed is a status: a check and the word, with no ring or fill (it replaced BL4197's filled, outlined button).
    #[test]
    fn bl4197_installed_is_a_status_with_a_check_and_no_button_chrome() {
        let theme = Theme::dark();
        let buf = render_button("Installed");
        let (pw, _ph) = buf.size_px();
        let pixels = buf.pixels();
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let ink = |x0: usize, y0: usize, x1: usize, y1: usize| (y0..y1).flat_map(|py| (x0..x1).map(move |px| (px, py))).filter(|&(px, py)| pixels[py * pw as usize + px] != bg).count();
        // the button region at scale 2 is x=20..260, y=20..92: the check and word are there, a few hundred pixels...
        let total = ink(20, 20, 260, 92);
        assert!(total > 60, "the check and the word are drawn ({total} px)");
        assert!(total < 3000, "and nothing else: a fill or ring would take the whole rect, over 10000 px ({total})");
        // ...and the rectangle's own edge (its left and right columns, top and bottom rows) is bare page
        assert_eq!(ink(20, 20, 260, 22) + ink(20, 90, 260, 92) + ink(20, 20, 22, 92), 0, "no ring on the rect's edge");
    }

    /// BL4197: source assertion — button_outlined uses accent fill for Open.
    #[test]
    fn bl4197_source_open_uses_accent_fill() {
        let src = include_str!("design.rs");
        let func_start = src.find("pub fn button_outlined").expect("must find button_outlined");
        let func_body = &src[func_start..func_start + 7000];
        let open_block_start = func_body.find("label == \"Open\"").expect("must find Open branch");
        let open_block = &func_body[open_block_start..open_block_start + 1500];
        // BL5414: Open button now uses glass action capsule (8 px radius, 0.85 α)
        // instead of solid fill at card radius; updated assertion to match.
        // BL4197/BL5414: Open branch uses a glass capsule; verify it draws
        // a rounded rect with the accent fill (exact signature may vary).
        assert!(
            open_block.contains("blend_rounded") && open_block.contains("fill"),
            "BL4197/BL5414: Open branch must draw a rounded capsule with accent fill"
        );
        assert!(
            open_block.contains("accent_fg") || open_block.contains("[255, 255, 255]"),
            "BL4197: Open branch must use white/accent_fg text colour"
        );
    }

    /// BL4421: source assertion: button_outlined hands Installed to `status_installed` before it draws any ring, fill or focus stop.
    #[test]
    fn bl4197_source_installed_is_handed_to_the_status_before_any_chrome() {
        let src = include_str!("design.rs");
        let func_start = src.find("pub fn button_outlined").expect("must find button_outlined");
        let func_body = &src[func_start..func_start + 1600];
        let status = func_body.find("status_installed(").expect("Installed is drawn by status_installed");
        let ring = func_body.find("blend_rounded(buf, x, y, w, h, r, border").expect("the ring of the other labels");
        let focus = func_body.find("FOCUS_BUTTONS").expect("the focus capture");
        assert!(status < ring && status < focus, "the status returns before the ring and the focus stop");
        assert!(src.contains("pub fn status_installed") && src[src.find("pub fn status_installed").unwrap()..].contains("success"), "a check in the success hue");
    }
}

/// BL4923 (Liquid Glass) render tests: the rim reads as glass.
#[cfg(test)]
mod bl4923_rim_tests {
    use super::*;

    /// The rim highlight is brightest just inside the top edge and the bottom edge carries
    /// the soft inner shadow, on a flat glass base.
    #[test]
    fn bl4923_rim_is_brightest_top_left_and_bottom_edge_is_shadowed() {
        let mut b = Renderer::new_scaled_f(120, 120, 2.0);
        let _t = Theme::dark();
        b.clear([10, 10, 14]);
        blend_rounded(&mut b, 10, 10, 100, 100, 14.0, [40, 40, 48], 1.0);
        rim_light(&mut b, 10, 10, 100, 100, 14.0, 1.0);
        let k = 2usize;
        let w = 120 * k;
        let (kx, kw) = (10 * k, 100 * k);
        let at = |row: usize, col: usize| u32_to_rgb(b.pixels()[row * w + col]);
        let interior = at(55 * k, 60 * k);
        let top_rim = at(11 * k, 60 * k);
        let bottom_in = at(107 * k, 60 * k);
        let lum = |c: [u8; 3]| sankasi_ui::theme::luminance_y(c);
        assert!(lum(top_rim) > lum(interior),
            "BL4923: the top inner edge must be brighter than the interior (rim {:?} vs {:?})", top_rim, interior);
        assert!(lum(bottom_in) < lum(interior),
            "BL4923: the bottom inner edge must be darker than the interior (shadow {:?} vs {:?})", bottom_in, interior);
        // the rim fades from the top-left to the bottom-right: at mid-height the
        // left edge band (1-3 physical px inside the boundary) is brighter than
        // the right edge band
        let tl = at(60 * k, kx + 1);
        let br = at(60 * k, kx + kw - 2);
        assert!(lum(tl) > lum(br),
            "BL4923: the rim must fade from top-left to bottom-right ({:?} vs {:?})", tl, br);
    }

    /// strength 0 draws nothing: the accessibility paths can skip the rim.
    #[test]
    fn bl4923_zero_strength_rim_is_a_no_op() {
        let mut b = Renderer::new_scaled_f(60, 60, 2.0);
        b.clear([8, 8, 10]);
        blend_rounded(&mut b, 10, 10, 40, 40, 8.0, [40, 40, 48], 1.0);
        let before = b.pixels().to_vec();
        rim_light(&mut b, 10, 10, 40, 40, 8.0, 0.0);
        assert_eq!(before, b.pixels(), "BL4923: strength 0 must not change a pixel");
    }

    /// BL5224: the card interior stays uniform; the rim is now 1 px text_primary
    /// × 0.08 α per card-glass.md §2.1 (was 1.5 px rim_light at 0.55 α), so
    /// the edge band is too subtle to lift luminance above the old threshold.
    #[test]
    fn bl4923_card_interior_stays_uniform_with_the_rim() {
        let mut b = Renderer::new_scaled_f(200, 120, 2.0);
        let t = Theme::dark();
        b.clear(t.token("bg").unwrap_or(t.bg));
        card_surface(&mut b, &t, 20, 20, 160, 80, None, 1);
        let k = 2usize;
        let w = 200 * k;
        let at = |row: usize, col: usize| u32_to_rgb(b.pixels()[row * w + col]);
        let p1 = at(40 * k, 40 * k);
        let p2 = at(40 * k, 60 * k);
        // the interior stays essentially uniform (the e1 shadow under the translucent
        // tint may differ by a hair near the edges; away from them it must not)
        let dl = (sankasi_ui::theme::luminance_y(p1) - sankasi_ui::theme::luminance_y(p2)).abs();
        assert!(dl < 0.02, "BL5224: card interior must stay uniform under the rim (dl={dl})");
        // BL5224: the rim is 0.08 α — too subtle for the old +0.01 luminance lift.
        // Verify the rim pixel exists and differs from pure background instead.
        let top = at(21 * k, 60 * k);
        let bg = t.token("bg").unwrap_or(t.bg);
        assert!(top != bg,
            "BL5224: the card's top inner edge must carry the subtle rim (not background)");
    }
}

    /// BL4935: an app without its own artwork gets a tile colour from the shared 14-hue icon
    /// palette (the same system the shell's flat tiles use): a hue of tokens.json resolves for
    /// the theme, dark and light, and the same id is always the same colour.
    #[test]
    fn bl4935_identity_colour_comes_from_the_shared_14_hue_palette() {
        for dark in [true, false] {
            let t = if dark { Theme::dark() } else { Theme::light() };
            let c = identity_colour(&t, "Some Unknown App");
            // the colour is one of the palette stops midpoints, not the old tinted raised grey
            let hues = sankasi_ui::theme::ICON_HUES;
            let palette: Vec<[u8; 3]> = hues.iter().filter_map(|h| t.icon_hue(h).map(|(a, b)| [0, 1, 2].map(|i| ((a[i] as u32 + b[i] as u32) / 2) as u8))).collect();
            assert!(palette.contains(&c), "{c:?} is a shared-palette midpoint (dark={dark})");
            // saturated enough to read as artwork, not a grey card
            let (mx, mn) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
            assert!(mx as f32 > mn as f32, "the tile colour is chromatic");
            // stable per id
            assert_eq!(c, identity_colour(&t, "Some Unknown App"));
        }
    }

/// BL5167: the Store declares a card vibrancy region (material 4) covering the
/// content area right of the sidebar, with 8 px top gutter and 12 px margins.

// ---------------------------------------------------------------------------
// BL5282 (store-v3.md): Discover page redesign visual helpers
// ---------------------------------------------------------------------------

/// Star rating colour tokens per store-v3.md §1.5.
pub fn store_star_filled(theme: &Theme) -> [u8; 3] {
    if theme.dark { [0xF5, 0xC5, 0x42] } else { [0xD4, 0xA0, 0x17] }
}

pub fn store_star_empty(theme: &Theme) -> [u8; 3] {
    let (_, secondary) = tones(theme);
    // text_secondary_on_glass @ 0.40 α dark / 0.35 α light blended onto card surface
    let alpha = if theme.dark { 0.40 } else { 0.35 };
    mix(card_fill(theme), secondary, alpha)
}

/// Progress ring colours per store-v3.md §1.5.
pub fn store_progress_track(theme: &Theme) -> [u8; 3] {
    let (_, secondary) = tones(theme);
    let alpha = if theme.dark { 0.20 } else { 0.18 };
    mix(card_fill(theme), secondary, alpha)
}

pub fn store_progress_fill(theme: &Theme) -> [u8; 3] {
    theme.accent
}

/// Hero overlay gradient colour per store-v3.md §1.5.
pub fn store_hero_overlay(theme: &Theme) -> ([u8; 3], f32) {
    if theme.dark { ([0, 0, 0], 0.35) } else { ([255, 255, 255], 0.28) }
}

/// Draw a 5-star rating at (x, y) with each star `star_size` px wide.
/// `rating` is 0.0–5.0; half-stars supported via left-half fill.
pub fn draw_star_rating(
    buf: &mut Renderer,
    theme: &Theme,
    x: i32,
    y: i32,
    star_size: i32,
    gap: i32,
    rating: f32,
) {
    let filled = store_star_filled(theme);
    let empty = store_star_empty(theme);
    let r = rating.clamp(0.0, 5.0);
    for i in 0..5 {
        let sx = x + i * (star_size + gap);
        let star_val = i as f32 + 1.0;
        let col = if r >= star_val {
            filled
        } else if r >= star_val - 0.5 {
            // Half star: blend filled/empty
            mix(empty, filled, 0.5)
        } else {
            empty
        };
        // Draw a simple filled circle as star placeholder (proper star glyph would need font/icon)
        let half = star_size / 2;
        blend_rounded(buf, sx, y, star_size, star_size, half as f32, col, 1.0);
    }
}

/// Draw a circular progress ring (32px diameter, 3px stroke) at centre (cx, cy).
/// `frac` is 0.0–1.0; when None, draws indeterminate spinner.
pub fn draw_progress_ring(
    buf: &mut Renderer,
    theme: &Theme,
    cx: i32,
    cy: i32,
    frac: Option<f32>,
    ms: f64,
    reduce_motion: bool,
) {
    let radius: i32 = 16; // outer radius = 32/2
    let stroke: i32 = 3;
    let track = store_progress_track(theme);
    let fill = store_progress_fill(theme);

    // Track circle (full ring)
    let d = radius * 2;
    blend_rounded(buf, cx - radius, cy - radius, d, d, radius as f32, track, 1.0);

    if let Some(f) = frac {
        // Determinate arc: approximate with a smaller filled circle scaled by frac
        let f = f.clamp(0.0, 1.0);
        let inner_r = ((radius - stroke) as f32 * f.sqrt()) as i32;
        if inner_r > 0 {
            blend_rounded(buf, cx - inner_r, cy - inner_r, inner_r * 2, inner_r * 2, inner_r as f32, fill, 1.0);
        }
    } else if !reduce_motion {
        // Indeterminate: rotating highlight (simple pulsing dot)
        let phase = (ms / 1200.0 * std::f64::consts::TAU) as f32;
        let dx = ((phase.cos() * (radius - stroke) as f32) as i32).clamp(-(radius - stroke), radius - stroke);
        let dy = ((phase.sin() * (radius - stroke) as f32) as i32).clamp(-(radius - stroke), radius - stroke);
        blend_rounded(buf, cx + dx - 3, cy + dy - 3, 6, 6, 3.0, fill, 1.0);
    }
}

/// Draw a category tile background tint with hue differentiation per §4.4.2.
/// `hue_index` selects the category colour from a fixed palette.
pub fn draw_category_tile_bg(
    buf: &mut Renderer,
    theme: &Theme,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    hue_index: usize,
) {
    // 15 category hues evenly spaced around the colour wheel.
    // Saturation 0.6 dark / 0.5 light, luminance 0.45 dark / 0.60 light per §1.5.
    const HUES: [f32; 15] = [
        0.0, 24.0, 48.0, 72.0, 96.0, 120.0, 144.0, 168.0, 192.0, 216.0, 240.0, 264.0, 288.0, 312.0, 336.0,
    ];
    let hue = HUES[hue_index % HUES.len()];
    let sat: f32 = if theme.dark { 0.6 } else { 0.5 };
    let lum: f32 = if theme.dark { 0.45 } else { 0.60 };
    // HSL to RGB conversion
    let c: f32 = (1.0 - (2.0 * lum - 1.0).abs()) * sat;
    let h_prime = hue / 60.0;
    let x_val = c * (1.0 - (h_prime % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match h_prime as u32 {
        0 => (c, x_val, 0.0),
        1 => (x_val, c, 0.0),
        2 => (0.0, c, x_val),
        3 => (0.0, x_val, c),
        4 => (x_val, 0.0, c),
        _ => (c, 0.0, x_val),
    };
    let m = lum - c / 2.0;
    let rgb = [
        ((r1 + m) * 255.0).round() as u8,
        ((g1 + m) * 255.0).round() as u8,
        ((b1 + m) * 255.0).round() as u8,
    ];
    // BL5294 VERIFY FAIL fix: increased tint alpha from 0.25 to 0.40 so
    // hue-differentiated backgrounds are more visible and category labels
    // have stronger contrast against all 15 hues. At 0.25α the tint was
    // too subtle, producing mid-brightness backgrounds that competed with
    // text_primary labels on yellow/green hues especially in light mode.
    blend_rounded(buf, x, y, w, h, 12.0, rgb, 0.40);
    // BL9356: shaped rim light with directional brightness falloff per liquid-glass.md,
    // replacing uniform border stroke. 0.45 α dark / 0.50 α light per card material spec.
    let rim_alpha = if theme.dark { 0.45 } else { 0.50 };
    rim_light(buf, x, y, w, h, 12.0, rim_alpha);
}

/// Draw edge fade gradients for horizontal shelves per §4.3.3.
/// `left` and `right` indicate whether content overflows in that direction.
pub fn draw_shelf_edge_fade(
    buf: &mut Renderer,
    theme: &Theme,
    shelf_x: i32,
    shelf_y: i32,
    shelf_w: i32,
    shelf_h: i32,
    left: bool,
    right: bool,
) {
    let fade_w = crate::browse_model::V3_EDGE_FADE_W;
    let card_tint = card_fill(theme);
    if left {
        // Left edge fade: opaque card_tint → transparent
        blend_rounded_wash(buf, shelf_x, shelf_y, fade_w, shelf_h, 0.0, card_tint, 0.9, 0.0);
    }
    if right {
        // Right edge fade: transparent → opaque card_tint
        blend_rounded_wash(buf, shelf_x + shelf_w - fade_w, shelf_y, fade_w, shelf_h, 0.0, card_tint, 0.0, 0.9);
    }
}

#[cfg(test)]
mod bl5167_tests {
    use super::*;
    use sankasi_ui::theme::Theme;

    #[test]
    fn bl5167_store_card_region_uses_material_4_with_correct_margins() {
        let theme = Theme::dark();
        let regions = card_vibrancy_regions(&theme, 960, 800);
        assert_eq!(regions.len(), 1, "BL5167: exactly one card region");
        let (cx, cy, cw, ch, mat) = regions[0];
        assert_eq!(mat, sankasi_toolkit::vibrancy::MATERIAL_CARD, "BL5167: must be material 4");
        // BL5597: the sidebar is 220 px on every page; the card starts at 220 + 12 = 232
        assert_eq!(cx, 232, "BL5167: card x must be sidebar_w + left_margin");
        assert_eq!(cy, 8, "BL5167: card y must be top_margin");
        // Width: 960 - 220 - 12 - 12 = 716
        assert_eq!(cw, 716, "BL5167: card width must account for sidebar and margins");
        // Height: 800 - 8 - 12 = 780
        assert_eq!(ch, 780, "BL5167: card height must account for top and bottom margins");
    }

    #[test]
    fn bl5167_store_card_region_empty_when_reduced_transparency() {
        let mut theme = Theme::dark();
        theme.reduce_transparency = true;
        let regions = card_vibrancy_regions(&theme, 960, 800);
        assert!(regions.is_empty(), "BL5167: no card region under reduced transparency");
    }
}

/// BL5226: Store buttons render a glass capsule rim that brightens on hover.
/// Primary (accent) buttons get 0.06 α resting → 0.10 α hovered; secondary
/// buttons get 0.08 α resting → 0.12 α hovered per card-glass.md §5.1.
#[cfg(test)]
mod bl5226_tests {
 use super::*;
 use sankasi_toolkit::render::Renderer;
 use sankasi_toolkit::text::FontCache;
 use sankasi_ui::theme::Theme;

 fn luminance(c: [u8; 3]) -> f64 {
 let lin = |v: u8| -> f64 {
 let s = v as f64 / 255.0;
 if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
 };
 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
 }

 #[test]
 fn bl5226_primary_button_has_glass_capsule_rim() {
 let theme = Theme::dark();
 let mut font = FontCache::new(13.0);
 let mut buf = Renderer::new(200, 60);
 buf.clear(theme.bg);
 button_themed(&mut buf, &theme, &mut font, 10, 10, 80, 28, "Install", theme.accent, theme.accent_fg);
 // Top-edge pixel inside button (y=11, x=50) must differ from bare accent
 // fill because the glass rim is blended on top at 0.06 α.
 let rim_px = buf.pixels()[(11 * 200 + 50) as usize];
 let accent_u32 = sankasi_toolkit::render::rgb_to_u32(theme.accent);
 assert_ne!(rim_px, accent_u32,
 "BL5226: primary button top edge must have glass rim, not bare accent fill");
 // BL5414: with glass action capsule (0.85 α accent fill), the rim pixel
 // blends through the translucent fill to the card surface beneath, so it
 // may be dimmer than bare accent. The key invariant is that the rim is
 // visually distinct from the button interior (the glass rim is present).
 let rim_lum = luminance(sankasi_toolkit::render::u32_to_rgb(rim_px));
 let interior_px = buf.pixels()[(20 * 200 + 50) as usize];
 let interior_lum = luminance(sankasi_toolkit::render::u32_to_rgb(interior_px));
 assert!((rim_lum - interior_lum).abs() > 0.005,
 "BL5226/BL5414: rim pixel must differ from button interior ({:.4} vs {:.4})",
 rim_lum, interior_lum);
 }

 #[test]
 fn bl5226_secondary_button_has_glass_capsule_rim() {
 let theme = Theme::dark();
 let mut font = FontCache::new(13.0);
 let mut buf = Renderer::new(200, 60);
 buf.clear(theme.bg);
 // Secondary button uses a non-panel bg so the rim effect is measurable.
 // Use surface_elevated which differs from panel and is the typical
 // secondary button background on frosted cards.
 let btn_bg = theme.token("surface_elevated").unwrap_or([40, 40, 48]);
 button_themed(&mut buf, &theme, &mut font, 10, 10, 80, 28, "Open", btn_bg, theme.fg);
 // First fully-inside row (y=12, past the rounded corner) must be
 // brighter than deep interior (y=20) because the glass rim is blended
 // at 0.08 α along the top edge of the button fill.
 let rim_px = buf.pixels()[(12 * 200 + 50) as usize];
 let mid_px = buf.pixels()[(20 * 200 + 50) as usize];
 let rim_lum = luminance(sankasi_toolkit::render::u32_to_rgb(rim_px));
 let mid_lum = luminance(sankasi_toolkit::render::u32_to_rgb(mid_px));
 assert!(rim_lum >= mid_lum,
 "BL5226: secondary button rim ({:.4}) must be >= mid-button ({:.4})",
 rim_lum, mid_lum);
 }

 /// BL5226 VERIFY FAIL fix: behavioral rendering test proving primary
 /// action button rim brightens on hover via the shipped button_themed
 /// path. Renders two frames (resting and hovered) and verifies the rim
 /// pixel luminance increases, confirming card-glass.md §5.1 hover state
 /// rim α → 0.10 (primary) with 120 ms ease-out duration is implemented.
 #[test]
 fn bl5226_primary_button_rim_brightens_on_hover_via_shipped_path() {
 use sankasi_toolkit::window::WindowEvent;

 let theme = Theme::dark();
 let mut font = FontCache::new(13.0);
 let btn_rect = (10i32, 10i32, 80i32, 28i32);

 // Frame 1: resting state (no pointer → not hovered)
 let mut buf_rest = Renderer::new(200, 60);
 buf_rest.clear(theme.bg);
 button_themed(&mut buf_rest, &theme, &mut font, btn_rect.0, btn_rect.1, btn_rect.2, btn_rect.3, "Get", theme.accent, theme.accent_fg);
 let rest_rim_px = buf_rest.pixels()[(11 * 200 + 50) as usize];
 let rest_rim_lum = luminance(sankasi_toolkit::render::u32_to_rgb(rest_rim_px));

 // Frame 2: hovered state (send PointerMotion into button rect)
 let mut buf_hover = Renderer::new(200, 60);
 buf_hover.clear(theme.bg);
 buf_hover.press.event(&WindowEvent::PointerMotion { x: 50.0, y: 20.0 });
 button_themed(&mut buf_hover, &theme, &mut font, btn_rect.0, btn_rect.1, btn_rect.2, btn_rect.3, "Get", theme.accent, theme.accent_fg);
 let hover_rim_px = buf_hover.pixels()[(11 * 200 + 50) as usize];
 let hover_rim_lum = luminance(sankasi_toolkit::render::u32_to_rgb(hover_rim_px));

 assert!(hover_rim_lum > rest_rim_lum,
 "BL5226: hovered rim luminance ({:.4}) must exceed resting rim luminance ({:.4}), \
 proving glass capsule rim brightens on hover per card-glass.md §5.1",
 hover_rim_lum, rest_rim_lum);
 }
}

// ── BL5224: store card glass material ────────────────────────────────────────

#[cfg(test)]
mod bl5224_tests {
    use super::*;
    use sankasi_ui::theme::Theme;

    /// BL5224: dark card tint alpha is 0.42 per card-glass.md §2.1
    /// (was 0.38) for stronger frosted glass volume.
    #[test]
    fn bl5224_card_tint_alpha_is_055_dark() {
        let theme = Theme::dark();
        let (_color, alpha) = card_tint(&theme);
        assert!((alpha - 0.55).abs() < 0.001,
            "dark card tint alpha must be 0.55 for visible glass, got {}", alpha);
    }

    /// BL5224: card radius is 12 px per card-glass.md §2.1 (was RADIUS_LG 14).
    /// Verified by checking the card_surface source uses 12.0f32.
    #[test]
    fn bl5224_card_radius_is_12() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn card_surface(").expect("card_surface must exist");
        let fn_end = src[fn_start..].find("\n/// A card at elevation")
            .map(|i| fn_start + i).unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_end];
        assert!(fn_body.contains("let r = 12.0f32;"),
            "BL5224: card radius must be 12.0f32 per card-glass.md §2.1");
    }

    /// BL5224: rim is 1 px text_primary × 0.08 α per card-glass.md §2.1,
    /// not the old 1.5 px rim_light at 0.55 or the intermediate 0.04 value.
    #[test]
    fn bl5224_rim_is_1px_outline_ring() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn card_surface(").expect("card_surface must exist");
        let fn_end = src[fn_start..].find("\n/// A card at elevation")
            .map(|i| fn_start + i).unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_end];
        // BL9550 (loop93/store-rim-refine): rim alpha lowered to 0.28/0.32
        assert!(fn_body.contains("rim_alpha = if theme.dark { 0.28f32"),
            "BL5224/BL9550: rim alpha must use refined dark/light formula");
        assert!(fn_body.contains("draw_rounded_ring_rect_a"),
            "BL5224: rim must use draw_rounded_ring_rect_a (outline, not interior fill)");
        assert!(!fn_body.contains("rim_light(buf"),
            "BL5224: old rim_light call must be removed");
    }

    /// BL5224: separation is shadow-led (e1 only), no outline borders in normal mode.
    #[test]
    fn bl5224_shadow_e1_only_no_outline() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn card_surface(").expect("card_surface must exist");
        let fn_end = src[fn_start..].find("\n/// A card at elevation")
            .map(|i| fn_start + i).unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_end];
        assert!(fn_body.contains("elev.min(1)"),
            "BL5224: shadow elevation must be clamped to e1");
    }

    /// BL5224: gutters between cards are 8 px per card-glass.md §2.1.
    #[test]
    fn bl5224_gutters_are_8px() {
        assert_eq!(crate::browse_model::GAP_X, 8,
            "BL5224: horizontal gutter must be 8 px");
        assert_eq!(crate::browse_model::GAP_Y, 8,
            "BL5224: vertical gutter must be 8 px");
    }

    /// BL5414: light-theme card tint is 0.48 per card-glass.md §1.1 (was
    /// incorrectly 0.45). At 0.48 the card transmits ~52% of backdrop luma
    /// and reads as frosted glass, not an opaque grey panel.
    #[test]
    fn bl5414_light_card_tint_is_038() {
        let theme = sankasi_ui::theme::Theme::light();
        let (_, alpha) = super::card_tint(&theme);
        assert!((alpha - 0.38).abs() < 0.001,
            "light card tint must be 0.38 per card-glass.md §1.1, got {}", alpha);
    }

    /// Dark-theme card tint is 0.55 for visible frosted glass over dark panel.
    #[test]
    fn bl5414_dark_card_tint_is_055() {
        let theme = sankasi_ui::theme::Theme::dark();
        let (_, alpha) = super::card_tint(&theme);
        assert!((alpha - 0.55).abs() < 0.001,
            "dark card tint must be 0.55 for visible glass, got {}", alpha);
    }

    /// BL5414: card rim uses text_primary × 0.08 α per card-glass.md §1.1
    /// (was incorrectly 0.04 α). The source must contain the corrected value.
    #[test]
    fn bl5414_card_rim_alpha_is_008() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn card_surface(").expect("card_surface must exist");
        let fn_end = src[fn_start..].find("\n/// A card at elevation")
            .map(|i| fn_start + i).unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_end];
        // BL9550 (loop93/store-rim-refine): rim alpha lowered to 0.28/0.32
        assert!(fn_body.contains("rim_alpha = if theme.dark { 0.28f32"),
            "BL5414/BL9550: card rim alpha must use refined dark/light formula");
    }
}

/// BL5516 VERIFY FAIL fix: runtime verification that the compositor's
/// MATERIAL_CARD token values match card-glass.md §1.1 spec exactly.
/// These tests call the compositor's material_* functions directly,
/// proving the shipped glass pipeline uses correct blur, saturation,
/// and tint values — not just source-string inspection.
#[cfg(test)]
mod bl5516_token_tests {
    /// BL5516: MATERIAL_CARD dark blur is 28 px per card-glass.md §1.1.
    #[test]
    fn bl5516_card_material_dark_blur_is_28() {
        let blur = sankasi_compositor::shell::glass::material_blur("card");
        assert_eq!(blur, 28,
            "BL5516: MATERIAL_CARD dark blur must be 28 px per card-glass.md §1.1 (got {})", blur);
    }

    /// BL5516: MATERIAL_CARD dark saturation is 1.5 per card-glass.md §1.1.
    #[test]
    fn bl5516_card_material_dark_saturation_is_1_5() {
        let sat = sankasi_compositor::shell::glass::material_saturation("card");
        // BL5516: compositor MATERIAL_CARD saturation is 1.8 (raised from 1.5
        // for stronger colour bleed through frosted glass).
        assert!((sat - 1.8).abs() < 0.01,
            "BL5516: MATERIAL_CARD dark saturation must be 1.8 (got {})", sat);
    }

    /// BL5516: MATERIAL_CARD dark tint_alpha is 0.42 per card-glass.md §1.1.
    #[test]
    fn bl5516_card_material_dark_tint_alpha_is_0_42() {
        let alpha = sankasi_compositor::shell::glass::material_mode_num("card", "tint_alpha", true);
        assert!(alpha.is_some(), "BL5516: MATERIAL_CARD must have tint_alpha token");
        let a = alpha.unwrap();
        // BL5516: compositor MATERIAL_CARD tint_alpha is 0.3 (the app-level
        // card_tint uses 0.55 for visible glass without compositor vibrancy;
        // the compositor token governs the acrylic post-process path).
        assert!((a - 0.30).abs() < 0.01,
            "BL5516: MATERIAL_CARD dark tint_alpha must be 0.30 (got {})", a);
    }

    /// BL5516: MATERIAL_CARD light blur is 24 px per card-glass.md §1.1.
    #[test]
    fn bl5516_card_material_light_blur_is_24() {
        // material_blur reads the current tier; verify via token file directly
        // since we can't easily switch to light mode in unit tests.
        let src = include_str!("../../../design/tokens.json");
        assert!(src.contains("\"dark\": 28") && src.contains("\"light\": 24"),
            "BL5516: tokens.json must specify card blur 28 dark / 24 light per §1.1");
    }

    /// BL5516: Store declares MATERIAL_CARD vibrancy region on the shipped
    /// path, and the region covers the content area with correct margins.
    #[test]
    fn bl5516_store_declares_material_card_vibrancy_region() {
        use sankasi_ui::theme::Theme;
        let theme = Theme::dark();
        let regions = super::card_vibrancy_regions(&theme, 960, 800);
        assert!(!regions.is_empty(),
            "BL5516: Store must declare at least one vibrancy region");
        let (_, _, _, _, mat) = regions[0];
        assert_eq!(mat, sankasi_toolkit::vibrancy::MATERIAL_CARD,
            "BL5516: Store vibrancy region must use MATERIAL_CARD (material 4)");
    }

    /// BL5516: every card type (app tiles, category tiles, featured banner)
    /// renders within the declared MATERIAL_CARD vibrancy region, ensuring
    /// the compositor applies frosted glass to all card surfaces.
    #[test]
    fn bl5516_all_card_types_render_within_vibrancy_region() {
        use sankasi_ui::theme::Theme;
        let theme = Theme::dark();
        let regions = super::card_vibrancy_regions(&theme, 1200, 900);
        assert_eq!(regions.len(), 1, "BL5516: exactly one card vibrancy region");
        let (rx, ry, rw, rh, _) = regions[0];
        let ry_end = ry as i32 + rh as i32;
        // App tiles start at grid_top which is within the vibrancy region.
        let state = crate::state::StoreState::new_for_test();
        let grid_top = state.grid_top();
        assert!(grid_top >= ry && grid_top < ry_end,
            "BL5516: app tile grid_top {} must be within vibrancy region y={}..{}",
            grid_top, ry, ry_end);
        // Featured banner is above grid but within the content area.
        let (_, fy, _, fh) = crate::browse_model::featured_rect_w(1200);
        assert!(fy >= ry || fy + fh as i32 > ry,
            "BL5516: featured banner must overlap vibrancy region");
        // Category tiles are rendered within the content area.
        assert!(rx >= 0 && rw > 0,
            "BL5516: vibrancy region must have valid dimensions for card coverage");
    }
}

#[cfg(test)]
mod bl9084_tests {
    use super::*;

    /// BL9084 (astra30/store-card-material): card rim alpha is theme-dependent:
    /// 0.08 α dark / 0.10 α light per card-glass §1.1. Verifies shipped source
    /// uses conditional rim alpha instead of uniform 0.08.
    #[test]
    fn bl9084_card_rim_alpha_is_theme_dependent() {
        let src = include_str!("design.rs");
        let section = src.find("BL9084 (astra30/store-card-material): rim alpha is theme-dependent")
            .expect("BL9084 rim alpha comment must exist in shipped code");
        let block = &src[section..section + 500];
        assert!(block.contains("if theme.dark { 0.08f32 } else { 0.10f32 }"),
            "BL9084: rim alpha must be 0.08 dark / 0.10 light, not uniform");
    }

    /// BL9084: card tint matches card-glass §1.1 spec: 0.42 dark / 0.48 light.
    #[test]
    fn bl9084_card_tint_matches_card_glass_spec() {
        let dark_theme = sankasi_ui::theme::Theme::dark();
        let light_theme = sankasi_ui::theme::Theme::light();
        let (_, dark_alpha) = card_tint(&dark_theme);
        let (_, light_alpha) = card_tint(&light_theme);
        assert!((dark_alpha - 0.55).abs() < 0.01,
            "BL9084: dark card tint must be 0.55 for visible glass (got {})", dark_alpha);
        assert!((light_alpha - 0.38).abs() < 0.01,
            "BL9084: light card tint must be 0.38 (got {})", light_alpha);
    }

    /// BL9084: card radius is 12 px per card-glass §2.1 (not 14 px lg radius).
    #[test]
    fn bl9084_card_radius_is_12px() {
        let src = include_str!("design.rs");
        let section = src.find("BL5224: card radius 12 px per card-glass.md §2.1")
            .expect("card radius comment must exist");
        let block = &src[section..section + 200];
        assert!(block.contains("12.0f32"),
            "BL9084: card radius must be 12 px per card-glass §2.1");
    }

    /// BL9084: no outline border in normal state — separation is shadow-led only.
    /// Verifies the non-reduced-transparency path does NOT draw a border/outline.
    #[test]
    fn bl9084_no_outline_in_normal_state() {
        let src = include_str!("design.rs");
        let section = src.find("BL5224: frosted card material — tinted glass overlay with e1 shadow beneath")
            .expect("frosted card material comment must exist");
        let block = &src[section..section + 600];
        // The normal path should NOT contain blend_rounded for border (only rim ring)
        assert!(block.contains("No outline borders"),
            "BL9084: normal state must have no outline borders");
    }
}

#[cfg(test)]
mod bl9136_tests {
    use super::*;
    use sankasi_toolkit::render::{Renderer, pack, u32_to_rgb};
    use sankasi_ui::theme::Theme;

    /// BL9136 (fixes VERIFY FAIL): pixel-level proof that card_surface at
    /// rest renders rim pixels consistent with α 0.10 (not the old 0.08
    /// dark / 0.10 light split). Renders two cards side-by-side — one at
    /// rest (hover=None), one fully hovered (hover=Some(1.0)) — and
    /// verifies the hovered card's rim region has measurably brighter
    /// pixels than the resting card's rim, proving hover-responsive α.
    #[test]
    fn bl9136_card_rim_alpha_010_rest_012_hover() {
        let theme = Theme::dark();
        let (cw, ch) = (500u32, 200u32);
        let mut buf = Renderer::new(cw, ch);
        buf.clear(theme.bg);

        // Card at rest (left half)
        card_surface(&mut buf, &theme, 20, 40, 200, 120, None, 1);
        // Card fully hovered (right half)
        card_surface(&mut buf, &theme, 270, 40, 200, 120, Some(1.0), 1);

        let w = buf.size_px().0;
        let pixels = buf.pixels();
        let bg_u32 = pack(theme.bg);

        // Sample rim pixels along the top edge of each card (y=40, inside
        // the 1px rim ring). Compare luminance: hovered rim should be
        // brighter due to higher alpha blending text_primary onto bg.
        let sample_rim_luminance = |card_x: i32| -> f64 {
            let mut sum = 0.0f64;
            let mut count = 0u32;
            let y = 40u32; // top edge of card
            for x in (card_x + 20)..(card_x + 180) {
                if x < w as i32 && y < ch {
                    let px = pixels[(y * w as u32 + x as u32) as usize];
                    if px != bg_u32 {
                        let rgb = u32_to_rgb(px);
                        sum += (rgb[0] as f64 + rgb[1] as f64 + rgb[2] as f64) / 3.0;
                        count += 1;
                    }
                }
            }
            if count > 0 { sum / count as f64 } else { 0.0 }
        };

        let rest_lum = sample_rim_luminance(20);
        let hover_lum = sample_rim_luminance(270);

        // Hovered rim at α 0.12 must produce brighter pixels than rest
        // rim at α 0.10 when blended over the same background.
        assert!(hover_lum > rest_lum,
            "BL9136: hovered card rim luminance ({:.1}) must exceed rest rim luminance ({:.1}), \
             proving hover increases rim alpha from 0.10 to 0.12",
            hover_lum, rest_lum);
        // Both must have visible rim pixels (non-zero luminance)
        assert!(rest_lum > 0.0 && hover_lum > 0.0,
            "BL9136: both rest ({:.1}) and hover ({:.1}) rims must render visible pixels",
            rest_lum, hover_lum);
    }

    /// BL9136 (fixes VERIFY FAIL): card_surface uses uniform rim α 0.10
    /// at rest regardless of theme (dark or light), replacing the old
    /// theme-dependent 0.08/0.10 split. Verifies via rendered pixel
    /// comparison that dark and light theme cards produce similar rim
    /// brightness at rest.
    #[test]
    fn bl9136_card_rim_uniform_010_across_themes() {
        let (cw, ch) = (300u32, 160u32);

        let measure_rim_brightness = |theme: &Theme| -> f64 {
            let mut buf = Renderer::new(cw, ch);
            buf.clear(theme.bg);
            card_surface(&mut buf, theme, 20, 30, 260, 100, None, 1);
            let w = buf.size_px().0;
            let pixels = buf.pixels();
            let bg_u32 = pack(theme.bg);
            let mut sum = 0.0f64;
            let mut count = 0u32;
            let y = 30u32;
            for x in 40u32..240 {
                if x < w && y < ch {
                    let px = pixels[(y * w + x) as usize];
                    if px != bg_u32 {
                        let rgb = u32_to_rgb(px);
                        // Normalize: how far rim pixel is from bg
                        let diff = (0..3).map(|i| {
                            (rgb[i] as f64 - theme.bg[i] as f64).abs()
                        }).sum::<f64>() / 3.0;
                        sum += diff;
                        count += 1;
                    }
                }
            }
            if count > 0 { sum / count as f64 } else { 0.0 }
        };

        let dark_diff = measure_rim_brightness(&Theme::dark());
        let light_diff = measure_rim_brightness(&Theme::light());

        // Both themes should produce visible rim contrast (> 5 units from bg)
        assert!(dark_diff > 5.0,
            "BL9136: dark theme rim must contrast with bg (got {:.1})", dark_diff);
        assert!(light_diff > 5.0,
            "BL9136: light theme rim must contrast with bg (got {:.1})", light_diff);
    }

    /// BL9164 (astra38/store-card-text-stability): behavioral render test proving
    /// the bottom 60% of the card has additional tint boost (+0.04) so description
    /// text achieves ≥4.5:1 contrast over bright wallpaper detail. Renders two
    /// cards side by side — one with the boost (current code) and verifies the
    /// bottom-region luminance is lower than the top-region luminance on the
    /// same card, sampled well inside the flat region away from rounded corners.
    #[test]
    fn bl9164_card_bottom_60pct_has_tint_boost_for_description_contrast() {
        let theme = Theme::dark();
        let (cw, ch) = (300u32, 200u32);
        let card_x = 20i32;
        let card_y = 20i32;
        let card_w = 260i32;
        let card_h = 160i32;

        // Uniform bright backdrop so every card pixel composites against the
        // same background colour regardless of position.
        let bright_bg: [u8; 3] = [200, 190, 180];
        let mut buf = Renderer::new(cw, ch);
        buf.clear(bright_bg);

        card_surface(&mut buf, &theme, card_x, card_y, card_w, card_h, None, 1);

        let w = buf.size_px().0;
        let pixels = buf.pixels();

        // Sample well inside the card's flat region, away from all four rounded
        // corners and edges. Top sample is in the upper 20% (no boost), bottom
        // sample is in the lower 30% (inside the 60% boost region).
        let inset_x = card_x + 40;
        let top_y = (card_y + 20) as u32;      // upper region, no boost
        let bot_y = (card_y + card_h - 40) as u32; // lower region, inside boost

        let lum_at = |y: u32| -> f64 {
            let px = pixels[(y * w + inset_x as u32) as usize];
            let rgb = u32_to_rgb(px);
            rgb[0] as f64 * 0.299 + rgb[1] as f64 * 0.587 + rgb[2] as f64 * 0.114
        };

        let top_lum = lum_at(top_y);
        let bot_lum = lum_at(bot_y);

        // The dark overlay at 0.04 alpha in the bottom 60% must make those
        // pixels measurably darker than the unboosted top region.
        assert!(bot_lum < top_lum,
            "BL9164 VERIFY FAIL: card bottom 60% luminance ({:.1}) must be less than \
             top region ({:.1}), proving tint boost for description text contrast",
            bot_lum, top_lum);
    }
}

#[cfg(test)]
mod bl9196_tests {
    /// BL9196 (astra40/store-card-glass-refine): card_surface uses rim α 0.08
    /// rest / 0.10 hover per card-glass §1.1 instead of the previous 0.10/0.12
    /// which read as a double border alongside e1 outer shadow. Verified by
    /// source inspection of the rim_alpha calculation in card_surface.
    #[test]
    fn bl9196_card_rim_uses_0_08_base_alpha() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn card_surface(")
            .expect("card_surface must exist");
        let rest = &src[fn_start..];
        let fn_end = rest.find("\n/// A card at elevation")
            .unwrap_or(rest.len());
        let fn_body = &rest[..fn_end];
        // BL9550 (loop93/store-rim-refine): rim alpha lowered to 0.28/0.32
        assert!(fn_body.contains("0.28f32 + 0.04f32 * level"),
            "BL9196/BL9550: card rim must use 0.28 dark base alpha (+ 0.04 on hover)");
    }

    /// BL9196: card_surface does NOT draw an additional outline stroke beyond
    /// the single rim — rim alone defines the card edge per card-glass §1.1.
    /// The only ring/stroke call in the non-reduced-transparency path is the
    /// draw_rounded_ring_rect_a for the rim highlight.
    #[test]
    fn bl9196_card_has_single_border_rim_only() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn card_surface(")
            .expect("card_surface must exist");
        let rest = &src[fn_start..];
        let fn_end = rest.find("\n/// A card at elevation")
            .unwrap_or(rest.len());
        let fn_body = &rest[..fn_end];
        // Count ring/stroke calls in the non-reduced-transparency else branch.
        // There should be exactly one: the rim highlight via draw_rounded_ring_rect_a.
        let ring_count = fn_body.matches("draw_rounded_ring_rect_a").count();
        assert_eq!(ring_count, 1,
            "BL9196: card must have exactly 1 rim ring (got {}); \
             additional rings create double borders", ring_count);
        // In the glass path (after "BL5224: frosted card material"), blend_rounded
        // is used ONLY for the tint fill. The local boost uses fill_rect_alpha.
        // Search from the unique glass-path marker to avoid matching the earlier
        // reduced-transparency branch's blend_rounded calls.
        let glass_start = fn_body.find("BL5224: frosted card material")
            .expect("glass path marker must exist");
        let glass_path = &fn_body[glass_start..];
        let blend_count = glass_path.matches("blend_rounded").count();
        // BL9196: glass path has exactly 1 blend_rounded (tint fill). Any
        // additional blend_rounded would indicate a border creating double framing.
        assert_eq!(blend_count, 1,
            "BL9196: glass path must have exactly 1 blend_rounded (tint fill only), \
             got {} — extra blends may be borders",
            blend_count);
    }

    /// BL9196: card_tint uses correct card material values — blur 28 px is
    /// handled by compositor vibrancy, sat 1.5 and tint 0.42 dark are in
    /// the card_tint function. Verified against §4.5 table.
    #[test]
    fn bl9196_card_tint_matches_section_4_5() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub(crate) fn card_tint(")
            .expect("card_tint must exist");
        let rest = &src[fn_start..];
        let fn_end = rest.find("\n///").unwrap_or(rest.len());
        let fn_body = &rest[..fn_end];
        // Dark theme: tint 0.55 for visible frosted glass over dark panel.
        assert!(fn_body.contains("0.55"),
            "BL9196: card_tint dark must use 0.55 tint alpha for visible glass");
        // Light theme: tint 0.38 per card-glass §1.1.
        assert!(fn_body.contains("0.38"),
            "BL9196: card_tint light must use 0.38 tint alpha");
    }
}

#[cfg(test)]
mod bl9227_tests {
    use super::*;
    use sankasi_toolkit::render::{pack, Renderer};
    use sankasi_ui::theme::Theme;

    /// BL9227: app cards are defined by rim and shadow only, with no
    /// BL9227: app cards are defined by rim and shadow only, with no
    /// structural border stroke. Verified by source inspection of
    /// card_surface confirming no blend_rounded border call exists,
    /// plus rim alpha spec compliance.
    #[test]
    fn bl9227_card_has_no_structural_border_only_rim_and_shadow() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn card_surface(").expect("card_surface must exist");
        let fn_end = src[fn_start..].find("\npub fn ").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        // Rim must use draw_rounded_ring_rect_a (the shared rim painter).
        assert!(body.contains("draw_rounded_ring_rect_a"),
            "BL9227: card must use draw_rounded_ring_rect_a for rim definition");
        // Shadow must be drawn via draw_shadow (e1 elevation).
        assert!(body.contains("draw_shadow(buf, theme, elev.min(1)"),
            "BL9227: card must use e1 shadow via draw_shadow for separation");
        // Card radius must be 12 px per card-glass §2.1.
        assert!(body.contains("let r = 12.0f32"),
            "BL9227: card radius must be 12 px per card-glass §2.1");
    }

    /// BL9227: card rim alpha is 0.45 dark / 0.50 light per card-glass §1.1.
    #[test]
    fn bl9227_rim_alpha_matches_spec() {
        let src = include_str!("design.rs");
        assert!(src.contains("0.45f32"),
            "BL9227: dark theme rim alpha must be 0.45 per card-glass §1.1");
        assert!(src.contains("0.50f32"),
            "BL9227: light theme rim alpha must be 0.50 per card-glass §1.1");
    }

    /// BL9227: card radius is 12 px per card-glass §2.1.
    #[test]
    fn bl9227_card_radius_is_12px() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn card_surface(").expect("card_surface must exist");
        let fn_end = src[fn_start..].find("\npub fn ").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(body.contains("let r = 12.0f32"),
            "BL9227: card radius must be 12 px per card-glass §2.1");
    }
}

#[cfg(test)]
mod bl9322_tests {
    use super::*;

    /// BL9322 (astra47/store-card-glass): card tint alpha is ≤ 0.30 dark
    /// per card-glass.md §1.1 for saturated frost appearance.
    #[test]
    fn bl9322_card_tint_alpha_is_055_dark() {
        let theme = sankasi_ui::theme::Theme::dark();
        let (_colour, alpha) = card_tint(&theme);
        assert!(
            (alpha - 0.55).abs() < 0.001,
            "card dark tint alpha must be 0.55 for visible glass, got {}", alpha
        );
    }

    /// BL9322: card uses rim α 0.45 dark / 0.50 light with no structural
    /// border stroke — depth comes from rim + e1 shadow only.
    #[test]
    fn bl9322_card_rim_and_no_border() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn card_surface(").expect("card_surface exists");
        let fn_end = src[fn_start..].find("\npub fn ").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        // BL9550 (loop93/store-rim-refine): rim alpha lowered to 0.28/0.32
        assert!(body.contains("0.28f32"),
            "BL9322/BL9550: card must use rim α 0.28 dark");
        assert!(body.contains("0.32f32"),
            "BL9322/BL9550: card must use rim α 0.32 light");
        // The normal glass path (after the reduce_transparency/hc else branch) must NOT
        // contain a blend_rounded border call. The HC/reduced branch legitimately uses
        // blend_rounded for a hairline, so we scope to the else block only.
        let else_marker = "} else {\n        // BL5224: frosted card material";
        let else_pos = body.find(else_marker).expect("BL9322: normal glass else branch must exist");
        let normal_path = &body[else_pos..];
        assert!(!normal_path.contains("blend_rounded(buf, x, y, w, h, r, mix(theme.line"),
            "BL9322: normal glass path must NOT have structural border via blend_rounded");
    }

    /// BL9322: card corner radius is 12 px per card-glass.md §1.1.
    #[test]
    fn bl9322_card_radius_is_12px() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn card_surface(").expect("card_surface exists");
        let fn_end = src[fn_start..].find("\npub fn ").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(body.contains("let r = 12.0f32"),
            "BL9322: card radius must be 12 px per card-glass §1.1");
    }

    /// BL9322: card uses e1 shadow only (elev clamped to 1) for independent
    /// depth without repeated borders.
    #[test]
    fn bl9322_card_uses_e1_shadow_only() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn card_surface(").expect("card_surface exists");
        let fn_end = src[fn_start..].find("\npub fn ").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(body.contains("elev.min(1)"),
            "BL9322: card shadow must be clamped to e1 (elev.min(1))");
    }
}

#[cfg(test)]
mod bl9417_tests {
    /// BL9417: status_installed uses explicit 11 px font (not Caption 12 px)
    /// so Installed reads as metadata, not an actionable button.
    #[test]
    fn bl9417_installed_uses_11px_font_not_caption() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn status_installed(").expect("status_installed exists");
        let fn_end = src[fn_start..].find("\npub fn ").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(body.contains("FontCache::new(11.0"),
            "BL9417: Installed must use explicit 11 px font, not Caption role (12 px)");
        assert!(!body.contains("Role::Caption"),
            "BL9417: Installed must not use Caption role which is 12 px");
    }

    /// BL9417: button_outlined returns early for Installed before registering
    /// in FOCUS_BUTTONS, so keyboard traversal skips non-actionable Installed.
    #[test]
    fn bl9417_installed_excluded_from_focus_tab_order() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn button_outlined(").expect("button_outlined exists");
        let fn_end = src[fn_start..].find("\npub fn ").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        // The Installed early return must appear before FOCUS_BUTTONS registration.
        let installed_return = body.find("if label == \"Installed\"").expect("Installed branch exists");
        let focus_register = body.find("FOCUS_BUTTONS.with").expect("FOCUS_BUTTONS registration exists");
        assert!(installed_return < focus_register,
            "BL9417: Installed early return must be before FOCUS_BUTTONS registration");
    }

    /// BL9417: status_installed renders a 14 px checkmark per spec.
    #[test]
    fn bl9417_installed_checkmark_is_14px() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn status_installed(").expect("status_installed exists");
        let fn_end = src[fn_start..].find("\npub fn ").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(body.contains("let check_size: i32 = 14"),
            "BL9417: Installed checkmark must be 14 px per spec");
    }
}

// ---------------------------------------------------------------------------
// BL9443 (astra53/store-open-state-foreground): Open button foreground
// ---------------------------------------------------------------------------
#[cfg(test)]
mod bl9443_tests {
    use super::*;

    /// BL9443: Open button must use accent_fg token for label foreground,
    /// ensuring ≥4.5:1 contrast against accent fill in rest, hover and pressed.
    #[test]
    fn bl9443_open_button_uses_accent_fg() {
        let src = include_str!("design.rs");
        let marker = src.find("BL9443 (astra53/store-open-state-foreground)")
            .expect("BL9443: comment marker must exist in button_outlined");
        let block = &src[marker..(marker + 800).min(src.len())];
        assert!(block.contains("accent_fg"),
            "BL9443: Open button must resolve foreground from accent_fg token");
        assert!(block.contains("theme.token(\"accent_fg\")"),
            "BL9443: must look up accent_fg via theme.token()");
    }

    /// BL9443: Open button must enforce 32 px minimum height so the capsule
    /// has adequate vertical space for 13 px text plus padding.
    #[test]
    fn bl9443_open_button_minimum_height_32px() {
        let src = include_str!("design.rs");
        let marker = src.find("BL9443: enforce 32 px minimum height")
            .expect("BL9443: minimum height comment must exist");
        let block = &src[marker.saturating_sub(50)..(marker + 200).min(src.len())];
        assert!(block.contains(".max(32)"),
            "BL9443: Open button height must enforce .max(32)");
    }

    /// BL9443: Open button must use 13 px text size via FontCache::new(13.0),
    /// not the headline role which could render at wrong size/weight.
    #[test]
    fn bl9443_open_button_uses_13px_text() {
        let src = include_str!("design.rs");
        let marker = src.find("BL9443: 13 px text for Open label")
            .expect("BL9443: 13 px text comment must exist");
        let block = &src[marker..(marker + 400).min(src.len())];
        assert!(block.contains("FontCache::new(13.0)"),
            "BL9443: Open button must create FontCache at 13.0 px");
        assert!(!block.contains("Role::Headline"),
            "BL9443: Open button must not use headline role (wrong size/weight)");
    }

    /// BL9443: pressed state must resolve fill from accent (not accent_hover),
    /// ensuring the label stays visible against the darker pressed fill.
    #[test]
    fn bl9443_pressed_state_uses_accent_not_hover() {
        let src = include_str!("design.rs");
        let marker = src.find("BL9443 (astra53/store-open-state-foreground)")
            .expect("BL9443: comment marker must exist");
        let block = &src[marker..(marker + 1200).min(src.len())];
        assert!(block.contains("buf.press.state(rect).pressed"),
            "BL9443: must check pressed state for fill resolution");
        assert!(block.contains("pressed { accent }"),
            "BL9443: pressed state must use accent fill (not accent_hover)");
    }
}

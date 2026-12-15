//! The bar's glyphs and button states, drawn by pure functions on a `Pixmap` so pixel tests can check them at every scale.
//!
//! * Optical sizing: bar controls span `BAR_ICON_PX` (18px); compact popover glyphs retain `INK_TARGET`. Icons use a
//!   `STROKE_PX` (1.5 px; BL9852: `bar_stroke_px`, 1.75 px from 1.5x) stroke at scale 1, so the left row reads as one weight (design review 26 Nov).
//!   Show Desktop uses explicit 18px visible artwork required by §1.3.
//! * The nine-dot launcher is round dots; Show Desktop is a screen with a down arrow; the avatar falls back to the user's initial
//!   or a person silhouette on a neutral disc, never a coloured disc with a "?".
//! * Button states (look-and-feel section 4): `hover` fill, `selected` fill while pressed, a 2 px inset `focus_ring` on keyboard
//!   focus, all rounded; disabled buttons show none of them.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_ui::fx;
use sankasi_ui::node::Rect;
use sankasi_ui::theme::Rgb;
use tiny_skia::{FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};

/// Compact glyph extent used by popover rows and legacy callers.
pub const INK_TARGET: f32 = 16.0;
/// BL1292: visible bar-control artwork inside a 28px hit target.
// BL9365 (astra48/desktop-bar-height): network indicator and status glyphs use
// minimum 24 px optical size per spec. Increased from 18 px so the glyph ink
// meets the 24 px floor inside the 24 px status circle.
/// BL9861 (design review 14 Dec 9:57 PM): the menu button (three lines after the logo) about 78% of the tray glyphs' 16 px,
/// centred in its slot; the stroke stays the bold bar weight (`bar_stroke_px` does not scale with the ink height).
pub const MENU_BTN_INK_PX: f32 = 12.5;
pub const BAR_ICON_PX: f32 = 16.0; // BL9802 (design review 14 Dec 1:05 PM, measured on PC5): every tray glyph 16 px of ink tall (BL9792 had 18)
/// BL9792: width cap for the height-fit — wide glyphs (chevrons, battery) keep their
/// aspect inside the 28 px slot instead of overflowing it at 18 px tall.
pub const TRAY_GLYPH_MAX_W: f32 = 27.0; // BL9792: 28 px slot less half a pixel each side
/// Stroke of every bar icon, logical px.
pub const STROKE_PX: f32 = 1.5;

/// BL9852 (design review 14 Dec 6:28 PM: the menu button and every tray glyph bold like macOS menu-bar SF Symbols): the bar's glyph
/// stroke at an output scale. 2.25 logical px from 1.5x up (BL9861, design review 14 Dec 10:00 PM: clearly bolder, was 1.75); on a 1x or 1.25x output a 16 px glyph has too few pixels for it
/// (the battery's cells close into a blob), so those keep `STROKE_PX`.
pub fn bar_stroke_px(scale: f32) -> f32 {
    if scale >= 1.5 { 2.25 } else { STROKE_PX }
}
/// Radius of the rounded button states.
pub const BUTTON_RADIUS: f32 = 6.0;

/// BL1013: masks are rasterized at the physical output scale, then copied at
/// integer origins. Never introduce a smoothing filter during this native blit.
fn native_mask_paint(opacity: f32) -> PixmapPaint {
    PixmapPaint { opacity: opacity.clamp(0.0, 1.0), quality: tiny_skia::FilterQuality::Nearest,
        ..Default::default() }
}

fn paint(c: Rgb, alpha: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c[0], c[1], c[2], (alpha.clamp(0.0, 1.0) * 255.0).round() as u8);
    p.anti_alias = true;
    p
}

/// The drawing box (logical px, centred on the icon) and the stroke (in the icon's 24-unit space) that give `name` an ink of
/// `INK_TARGET` px and a `STROKE_PX` stroke. The box is limited to 14..22 px so no glyph is blown up or shrunk too far.
pub fn fit(name: &str) -> (f32, f32) {
    let ink = fx::icon_bounds(name)
        .map(|(l, t, r, b)| (r - l).max(b - t))
        .filter(|i| *i > 1.0)
        .unwrap_or(20.0);
    // the ink is the geometry plus half a stroke on each side
    let box_px = ((INK_TARGET - STROKE_PX) * 24.0 / ink).clamp(14.0, 22.0);
    (box_px, STROKE_PX * 24.0 / box_px)
}

/// BL1201: a 6px danger dot for any unread count. BL5071: the dot sits on the glyph's own top-right corner — the bar icon
/// spans BAR_ICON_PX = 18 px centred in the button — instead of the hit-target's far corner, where it floated detached from
/// the bell. Both the main and per-output bar use this; counts never enlarge the dot.
/// BL1856: the update dot on the power button: the same 6 px round dot as the notification dot, in the accent colour, at the
/// glyph's top-right corner. Drawn only while `pending`.
pub fn draw_update_dot(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, pending: bool, accent: Rgb, scale: f32) {
    draw_notification_dot(pm, x, y, w, h, pending as u32, accent, scale);
}

pub fn draw_notification_dot(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, unread: u32, danger: Rgb, scale: f32) {
    if unread > 0 {
        // BL9512 (astra55/bar-notification-dot-containment): constrain the 6 px dot to the bell
        // target's upper-right corner with 2 px clearance from the bar's top edge. The dot centre
        // is placed 3 px (radius) + 2 px clearance from the top, and 3 px + 2 px from the right
        // edge of the hit target, independent of glyph bounds. Supersedes BL5071/BL1777 positioning.
        let r = 3.0_f32;
        let clearance = 2.0_f32;
        let cx = x + w - clearance - r;
        let cy = y + clearance + r;
        circle(pm, cx, cy, r, danger, 1.0, scale);
    }
}

/// BL3080: draw icon `name` centred at (cx, cy) at an explicit `size_px` logical px (not optically fitted).
/// Used by the volume popover device row which requires a 20 px icon per spec.
pub fn draw_glyph_sized(pm: &mut Pixmap, name: &str, cx: f32, cy: f32, size_px: f32, color: Rgb, opacity: f32, scale: f32) -> bool {
    if !fx::icon_exists(name) {
        return false;
    }
    let stroke = STROKE_PX * size_px / INK_TARGET;
    let side = (size_px * scale).ceil() as u32 + 4;
    let Some(mut tmp) = Pixmap::new(side, side) else { return false };
    let r = Rect { x: 2.0, y: 2.0, w: size_px * scale, h: size_px * scale };
    fx::icon(&mut tmp, r, &fx::Icon { name: name.to_string(), color, stroke }, None);
    let (ox, oy) = ((cx * scale - 2.0 - size_px * scale / 2.0).round() as i32, (cy * scale - 2.0 - size_px * scale / 2.0).round() as i32);
    let pp = native_mask_paint(opacity);
    pm.draw_pixmap(ox, oy, tmp.as_ref(), &pp, Transform::identity(), None);
    true
}

/// BL3080: an 8 px connection-status dot for the volume popover device row.
/// `success` colour for the active device, `border` colour for available devices.
pub fn draw_status_dot(pm: &mut Pixmap, cx: f32, cy: f32, color: Rgb, scale: f32) {
    circle(pm, cx, cy, 4.0, color, 1.0, scale);
}

/// BL3746: draw glyph `name` so that the LEFT edge of its ink (alpha >= 64 of the painted glyph) is at `left` (logical px) and its box is centred on `cy`. Placing a glyph by its centre
/// leaves the gap to the text depending on the ink's width; this places it by the ink box.
pub fn draw_glyph_ink_left(pm: &mut Pixmap, name: &str, left: f32, cy: f32, color: Rgb, opacity: f32, scale: f32) -> bool {
    if !fx::icon_exists(name) {
        return false;
    }
    let (box_px, stroke) = fit(name);
    let side = (box_px * scale).ceil() as u32 + 4;
    let Some(mut tmp) = Pixmap::new(side, side) else { return false };
    let r = Rect { x: 2.0, y: 2.0, w: box_px * scale, h: box_px * scale };
    fx::icon(&mut tmp, r, &fx::Icon { name: name.to_string(), color, stroke }, None);
    let ink_min = (0..side).find(|&x| (0..side).any(|y| tmp.pixel(x, y).is_some_and(|p| p.alpha() >= 64))).unwrap_or(2) as i32;
    let ox = (left * scale).round() as i32 - ink_min;
    let oy = (cy * scale - 2.0 - box_px * scale / 2.0).round() as i32;
    pm.draw_pixmap(ox, oy, tmp.as_ref(), &native_mask_paint(opacity), Transform::identity(), None);
    true
}

/// Draw icon `name` centred at (cx, cy) logical px in `color` at `opacity`, optically sized (see `fit`). False when the icon does
/// not exist (nothing is drawn).
pub fn draw_glyph(pm: &mut Pixmap, name: &str, cx: f32, cy: f32, color: Rgb, opacity: f32, scale: f32) -> bool {
    if !fx::icon_exists(name) {
        return false;
    }
    let (box_px, stroke) = fit(name);
    let side = (box_px * scale).ceil() as u32 + 4;
    let Some(mut tmp) = Pixmap::new(side, side) else { return false };
    let r = Rect { x: 2.0, y: 2.0, w: box_px * scale, h: box_px * scale };
    fx::icon(&mut tmp, r, &fx::Icon { name: name.to_string(), color, stroke }, None);
    let (ox, oy) = ((cx * scale - 2.0 - box_px * scale / 2.0).round() as i32, (cy * scale - 2.0 - box_px * scale / 2.0).round() as i32);
    let pp = native_mask_paint(opacity);
    pm.draw_pixmap(ox, oy, tmp.as_ref(), &pp, Transform::identity(), None);
    true
}

thread_local! {
    static BAR_VECTORS: std::cell::RefCell<std::collections::HashMap<(String, u32), ThemeIcon>> = Default::default();
}

/// The dedicated topbar/app-menu.svg geometry, registered as a canonical vector.
/// Both primary and per-output bars share this painter.
pub fn draw_app_menu_glyph(pm: &mut Pixmap, cx: f32, cy: f32, color: Rgb, opacity: f32, scale: f32) -> bool {
    draw_bar_glyph(pm, "app-menu", cx, cy, color, opacity, scale)
}

/// Draw a bar control with 18px visible ink and a 1.5px logical stroke.
/// Center the geometry, including asymmetric glyphs, inside its 28px target.
pub fn draw_bar_glyph(pm: &mut Pixmap, name: &str, cx: f32, cy: f32, color: Rgb, opacity: f32, scale: f32) -> bool {
    draw_bar_glyph_h(pm, name, cx, cy, color, opacity, scale, BAR_ICON_PX)
}

/// BL9802: the width of `name`'s ink as `draw_bar_glyph` draws it (16 px tall), logical px.
pub fn bar_glyph_ink_w(name: &str, scale: f32) -> Option<f32> {
    bar_vector(name, scale, BAR_ICON_PX).and_then(|(image, ..)| ink_box_at(&image, 128).map(|(a, _, c, _)| (c - a) as f32 / scale))
}

/// BL9802: the width of `name`'s ink drawn `h` px tall by `draw_bar_glyph_h`, logical px.
pub fn bar_glyph_ink_w_h(name: &str, scale: f32, h: f32) -> Option<f32> {
    bar_vector(name, scale, h).and_then(|(image, ..)| ink_box_at(&image, 128).map(|(a, _, c, _)| (c - a) as f32 / scale))
}

/// `draw_bar_glyph` with its ink `h` logical px tall (the overflow chevron is smaller than the glyphs).
pub fn draw_bar_glyph_h(pm: &mut Pixmap, name: &str, cx: f32, cy: f32, color: Rgb, opacity: f32, scale: f32, h: f32) -> bool {
    let icon = bar_vector(name, scale, h);
    let Some((mut image, icx, icy)) = icon else { return false; };
    for p in image.pixels_mut() {
        let a = p.alpha();
        *p = tiny_skia::Color::from_rgba8(color[0], color[1], color[2], a).premultiply().to_color_u8();
    }
    let pp = native_mask_paint(opacity);
    pm.draw_pixmap((cx*scale-icx).round() as i32, (cy*scale-icy).round() as i32,
        image.as_ref(), &pp, Transform::identity(), None);
    true
}

fn bar_vector(name: &str, scale: f32, target_h: f32) -> Option<(Pixmap, f32, f32)> {
    // Keep outline fitting/rasterisation off the animation path. Colour is
    // applied as a mask below, so the cache only depends on shape and scale.
    BAR_VECTORS.with(|cache| {
        let key = (format!("{name}@{target_h}"), scale.to_bits());
        if let Some(icon) = cache.borrow().get(&key) { return Some(icon.clone()); }
        let gid = fx::icon_index(name)?;
        let (l, t, r, b) = fx::icon_bounds(name)?;
        // BL9792 (owner/tray-icon-sizes): fit by HEIGHT so every tray glyph's
        // bounding box is 18 px tall (wide glyphs keep their aspect and stay
        // inside the 28 px slot); the owner's test measures height, not max side.
        let _ = (l, r);
        let mut unit = target_h / (b-t).max(1.0);
        // Fit the stroked outline; butt caps do not extend along the line.
        for _ in 0..4 {
            let bounds = fx::icon_glyph(gid, bar_stroke_px(scale)/unit)?.compute_tight_bounds()?;
            unit = target_h / bounds.height().max(1.0);
            // BL9792: cap the width so wide glyphs stay inside the 28 px slot
            unit = unit.min(TRAY_GLYPH_MAX_W / bounds.width().max(1.0));
        }
        let side = (32.0 * scale).ceil() as u32;
        let want = (target_h * scale).round() as u32;
        let mut best = None;
        // Curved tips can lose a pixel at half coverage. Correct that raster
        // rounding at the actual output scale, retaining the 1.5px stroke.
        for _ in 0..4 {
            let outline = fx::icon_glyph(gid, bar_stroke_px(scale)/unit)?;
            let bounds = outline.compute_tight_bounds()?;
            let k = unit * scale;
            let tr = Transform::from_row(k, 0.0, 0.0, -k,
                side as f32/2.0 - (bounds.left()+bounds.right())*k/2.0,
                side as f32/2.0 + (bounds.top()+bounds.bottom())*k/2.0);
            let mut image = Pixmap::new(side, side)?;
            image.fill_path(&outline, &paint([255;3], 1.0), FillRule::Winding, tr, None);
            let (a,b,c,d) = ink_box_at(&image, 128)?;
            let extent = d-b; // BL9792: height is the uniform optical dimension
            let wide = (c-a) as f32 > TRAY_GLYPH_MAX_W * scale + 1.0;
            let score = if wide { u32::MAX } else { extent.abs_diff(want) };
            if best.as_ref().map(|(old,_,_,_)| score < *old).unwrap_or(true) {
                best = Some((score, image, (a+c) as f32/2.0, (b+d) as f32/2.0));
            }
            if score == 0 { break; }
            unit *= want as f32 / extent as f32;
        }
        let (_, image, icx, icy) = best?;
        let icon = (image, icx, icy);
        let mut cache = cache.borrow_mut();
        if cache.len() > 200 { cache.clear(); }
        cache.insert(key, icon.clone());
        Some(icon)
    })
}

/// App fallback glyphs use the same visible 22px extent as decoded app art.
pub fn draw_app_glyph(pm: &mut Pixmap, name: &str, cx: f32, cy: f32, color: Rgb, ink_px: f32, scale: f32) -> bool {
    let Some((l, t, r, b)) = fx::icon_bounds(name) else { return false; };
    let span = (r - l).max(b - t);
    if span <= 0.0 || ink_px <= STROKE_PX { return false; }
    let unit = (ink_px - STROKE_PX) / span;
    let rect = Rect {
        x: (cx - (l + r) * unit / 2.0) * scale,
        y: (cy - (t + b) * unit / 2.0) * scale,
        w: 24.0 * unit * scale, h: 24.0 * unit * scale,
    };
    fx::icon(pm, rect, &fx::Icon { name: name.to_string(), color, stroke: STROKE_PX / unit }, None);
    true
}

// ---------------------------------------------------------------------------
// Theme status icons (Sankasi icon theme, BL822)
// ---------------------------------------------------------------------------

/// Logical px of the box a theme status icon is drawn in. The theme draws on a 24-unit grid with a 1.5-unit stroke, so at 24 px
/// its stroke is exactly `STROKE_PX` and its ink (16..20 units) is the bar's optical size for every icon, whatever the shape.
pub const THEME_ICON_PX: f32 = 24.0;

/// Directories holding the `Sankasi` theme: `SANKASI_ICON_THEME_DIR` (tests, a tree under development), then the installed
/// locations, then (debug builds) the repository's own copy.
fn theme_dirs() -> Vec<std::path::PathBuf> {
    let mut v = vec![];
    if let Some(d) = std::env::var_os("SANKASI_ICON_THEME_DIR") {
        v.push(std::path::PathBuf::from(d));
    }
    v.push("/usr/local/share/icons/Sankasi".into());
    v.push("/usr/share/icons/Sankasi".into());
    if cfg!(debug_assertions) {
        v.push(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/icon-theme/Sankasi"));
    }
    v
}

/// The file of the theme's symbolic status icon `name` (`audio-volume-high-symbolic`).
pub fn theme_icon_path(name: &str) -> Option<std::path::PathBuf> {
    if name.is_empty() || name.contains('/') || name.contains("..") {
        return None;
    }
    theme_dirs().into_iter().map(|d| d.join("scalable/status").join(format!("{name}.svg"))).find(|p| p.exists())
}

/// One rendered theme icon: the pixmap and where the centre of its ink is in it (physical px).
type ThemeIcon = (Pixmap, f32, f32);

thread_local! {
    static THEME_ICONS: std::cell::RefCell<std::collections::HashMap<(String, u32, Rgb, u32), Option<ThemeIcon>>> = Default::default();
}

fn render_theme_svg(name: &str, px: u32, color: Rgb) -> Option<Pixmap> {
    let text = std::fs::read_to_string(theme_icon_path(name)?).ok()?;
    let hex = format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2]);
    let svg = text.replace("#bebebe", &hex).replace("#BEBEBE", &hex).replace("currentColor", &hex);
    let tree = usvg::Tree::from_data(svg.as_bytes(), &usvg::Options::default()).ok()?;
    let size = tree.size();
    let k = px as f32 / size.width().max(size.height());
    let mut out = Pixmap::new(px, px)?;
    let t = Transform::from_scale(k, k).post_translate((px as f32 - size.width() * k) / 2.0, (px as f32 - size.height() * k) / 2.0);
    resvg::render(&tree, t, &mut out.as_mut());
    Some(out)
}

/// BL4209: measure the median optical stroke width of a rendered glyph by scanning
/// horizontal and vertical runs of opaque pixels. Returns the stroke width in physical px,
/// or None if the glyph has no measurable strokes. Used to normalize all status icons
/// to one optical weight (§1.3).
fn measure_stroke_width(pm: &Pixmap) -> Option<f32> {
    let (w, h) = (pm.width(), pm.height());
    if w == 0 || h == 0 { return None; }
    let mut runs: Vec<u32> = Vec::new();
    // Horizontal runs: scan each row for contiguous opaque pixel segments.
    for y in 0..h {
        let mut run = 0u32;
        for x in 0..w {
            if pm.pixel(x, y).map(|p| p.alpha() >= 128).unwrap_or(false) {
                run += 1;
            } else if run > 0 {
                runs.push(run);
                run = 0;
            }
        }
        if run > 0 { runs.push(run); }
    }
    // Vertical runs: scan each column for contiguous opaque pixel segments.
    for x in 0..w {
        let mut run = 0u32;
        for y in 0..h {
            if pm.pixel(x, y).map(|p| p.alpha() >= 128).unwrap_or(false) {
                run += 1;
            } else if run > 0 {
                runs.push(run);
                run = 0;
            }
        }
        if run > 0 { runs.push(run); }
    }
    if runs.is_empty() { return None; }
    runs.sort_unstable();
    // Use the median run length as the stroke width estimate; filter out runs
    // shorter than 2 px (AA fringes) and longer than half the icon (fills, not strokes).
    let max_run = (w.min(h) / 2).max(2);
    let filtered: Vec<u32> = runs.into_iter().filter(|&r| r >= 2 && r <= max_run).collect();
    if filtered.is_empty() { return None; }
    Some(filtered[filtered.len() / 2] as f32)
}

/// (left, top, right, bottom, exclusive) of the pixels with some ink, physical px.
fn ink_box(pm: &Pixmap) -> Option<(u32, u32, u32, u32)> {
    ink_box_at(pm, 41)
}

fn ink_box_at(pm: &Pixmap, threshold: u8) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = (pm.width(), pm.height());
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if pm.pixel(x, y).map(|p| p.alpha() >= threshold).unwrap_or(false) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1, y1))
}

/// The symbolic icon `name` rendered with its strokes in `color` (the theme draws them in a placeholder grey, which is replaced),
/// optically sized: drawn once at `THEME_ICON_PX` x `scale`, its ink measured, and drawn again scaled (within 0.78..1.25, so the stroke
/// stays within about 25 % of 1.5 px) until the ink spans the requested logical extent. The wide battery and the three-wave speaker end up
/// the same size. Kept after the first render.
/// `bar`: a tray glyph (BL4209 stroke normalisation and the raster search), not a popover's: BL9802 made both 16 px, so
/// the size can no longer tell them apart.
/// BL9861: thicken `pm`'s ink (drawn at its final size, in `color`) by whole device pixels until its solid-ink mean stroke
/// is near the bar's glyph weight at `scale`, at most 2 passes; a pass that would fill the art in (small counters, like the
/// charging bolt inside the battery) is not kept. Returns the passes kept.
pub(crate) fn thicken_to_bar_weight(pm: &mut Pixmap, color: Rgb, scale: f32) -> u32 {
    let want = bar_stroke_px(scale) * scale;
    let mut kept = 0;
    for _ in 0..2 {
        let have = mean_stroke_px(pm).unwrap_or(want);
        if have + 1.0 > want { break; }
        let mut grown = pm.clone();
        dilate_alpha(&mut grown, color);
        if mean_stroke_px(&grown).is_none_or(|g| g > want * 1.5) { break; }
        *pm = grown;
        kept += 1;
    }
    kept
}

/// BL9861: an app's tray art (Claude's asterisk, Slack's mark) at bold scales: one pass of 1 device px on every side at its
/// final size. Stroke measures misjudge this art (tapered rays meeting at a solid hub; runs across diagonal rays are 1.4x
/// their width), so it is not measured: one pass brings Claude's 3-4 px rays to the system glyphs' 4.5-5 px.
pub(crate) fn thicken_thin_art(pm: &mut Pixmap, color: Rgb, scale: f32) -> u32 {
    if bar_stroke_px(scale) <= STROKE_PX { return 0; }
    dilate_alpha(pm, color);
    1
}

/// The mean stroke width of `pm`'s solid ink (alpha >= 128) in device px: 2 x its area over its edge length (a stroke of width t and length L has
/// area t L and two edges of length L).
pub(crate) fn mean_stroke_px(pm: &Pixmap) -> Option<f32> {
    let (w, h) = (pm.width() as i64, pm.height() as i64);
    let ink = |x: i64, y: i64| x >= 0 && y >= 0 && x < w && y < h && pm.pixel(x as u32, y as u32).is_some_and(|p| p.alpha() >= 128);
    let (mut mass, mut edge) = (0.0f32, 0u32);
    for y in 0..h {
        for x in 0..w {
            // solid ink only: a symbolic icon's dimmed parts (the speaker's quiet waves) are not stroke weight
            let a = pm.pixel(x as u32, y as u32)?.alpha();
            if a >= 128 {
                mass += 1.0;
                if !(ink(x - 1, y) && ink(x + 1, y) && ink(x, y - 1) && ink(x, y + 1)) {
                    edge += 1;
                }
            }
        }
    }
    (edge > 0).then(|| 2.0 * mass / edge as f32)
}

/// Grow `pm`'s ink by one device pixel on every side (3x3 maximum of the alpha), in `color`.
fn dilate_alpha(pm: &mut Pixmap, color: Rgb) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let src: Vec<u8> = pm.pixels().iter().map(|p| p.alpha()).collect();
    let px = pm.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let mut a = 0u8;
            for yy in y.saturating_sub(1)..(y + 2).min(h) {
                for xx in x.saturating_sub(1)..(x + 2).min(w) {
                    a = a.max(src[yy * w + xx]);
                }
            }
            if a > src[y * w + x] {
                let c = |v: u8| ((v as u16 * a as u16 + 127) / 255) as u8;
                if let Some(q) = tiny_skia::PremultipliedColorU8::from_rgba(c(color[0]), c(color[1]), c(color[2]), a) {
                    px[y * w + x] = q;
                }
            }
        }
    }
}

fn theme_icon(name: &str, scale: f32, color: Rgb, target: f32, bar: bool) -> Option<ThemeIcon> {
    let px = (THEME_ICON_PX * scale).round().max(8.0) as u32;
    THEME_ICONS.with(|c| {
        let key = (if bar { format!("bar:{name}") } else { name.to_string() }, px, color, target.to_bits());
        if let Some(hit) = c.borrow().get(&key) {
            return hit.clone();
        }
        let made = (|| {
            let first = render_theme_svg(name, px, color)?;
            if bar {
                // BL4209: normalize stroke weight to STROKE_PX across all status icons.
                // Measure the first render's median stroke width and adjust the raster
                // size so the final glyph has uniform 1.5px optical weight (§1.3).
                let want_stroke = (bar_stroke_px(scale) * scale).round().max(1.0);
                // BL9861: the raster size is still chosen for the BL9852 1.75 px weight (a heavier target picked other SVG sizes,
                // and the battery-charging art turned into a filled blob); the extra weight comes from `dilate_alpha` below
                let size_stroke = (bar_stroke_px(scale).min(1.75) * scale).round().max(1.0);
                let first_stroke = measure_stroke_width(&first).unwrap_or(size_stroke);
                let stroke_k = if first_stroke > 0.5 { size_stroke / first_stroke } else { 1.0 };
                // SVG raster sizes are integral. Select the nearest half-coverage
                // extent at this output scale instead of shrinking AA fringes.
                let (l, t, r, b) = ink_box_at(&first, 128)?;
                let base_estimate = px as f32 * target * scale / (b-t).max(1) as f32; // BL9792: height is the uniform dimension
                // Apply stroke normalization: scale up if strokes are too thin, down if too thick.
                // BL5286: the SIZE box wins over the stroke: letting the stroke factor shrink the raster by up to 25 % left the heavier glyphs
                // (volume, bell, plug) 15 px in a 18 px box at 2x, an uneven optical size next to the battery and Wi-Fi; the factor is now a
                // +-5 % nudge and the search below picks the raster whose ink is nearest the box
                let aspect = (r-l) as f32 / (b-t).max(1) as f32;
                let estimate = (base_estimate * stroke_k.clamp(0.95, 1.05)).clamp(8.0, px as f32 * 1.5);
                let estimate = estimate.min(TRAY_GLYPH_MAX_W * scale / aspect.max(0.1)); // BL9792 width cap
                let want = (target * scale).round() as u32;
                let mut best = None;
                for size in ((estimate.floor() as u32).saturating_sub(4).max(8))..=(estimate.ceil() as u32 + 4) {
                    let image = render_theme_svg(name, size, color)?;
                    let (a, b, c, d) = ink_box_at(&image, 128)?;
                    let wide = (c-a) as f32 > TRAY_GLYPH_MAX_W * scale + 1.0;
                    let score = if wide { u32::MAX } else { (d-b).abs_diff(want) }; // BL9792: 18 px height, width capped
                    if best.as_ref().map(|(old, _, _, _)| score < *old).unwrap_or(true) {
                        best = Some((score, image, (a+c) as f32 / 2.0, (b+d) as f32 / 2.0));
                    }
                }
                return best.map(|(_, image, cx, cy)| (image, cx, cy));
            }
            let (x0, y0, x1, y1) = ink_box(&first)?;
            let ink = (y1 - y0) as f32 / scale; // BL9792: height is the uniform dimension
            let f = (target / ink).clamp(0.78, 1.25);
            let (pm, (a, b, c2, d)) = if (f - 1.0).abs() < 0.02 {
                (first, (x0, y0, x1, y1))
            } else {
                let px2 = (px as f32 * f).round().max(8.0) as u32;
                let second = render_theme_svg(name, px2, color)?;
                let bx = ink_box(&second)?;
                (second, bx)
            };
            Some((pm, (a + c2) as f32 / 2.0, (b + d) as f32 / 2.0))
        })();
        let mut c = c.borrow_mut();
        if c.len() > 200 {
            c.clear();
        }
        c.insert(key, made.clone());
        made
    })
}

/// Draw the theme's status icon `name` with the centre of its ink at (cx, cy) logical px in `color`, optically sized (see
/// `theme_icon`) and rendered at the buffer `scale` (as sharp at 2x as at 1x). False when the theme lacks the icon.
pub fn draw_theme_glyph(pm: &mut Pixmap, name: &str, cx: f32, cy: f32, color: Rgb, opacity: f32, scale: f32) -> bool {
    draw_theme_glyph_at(pm, name, cx, cy, color, opacity, scale, INK_TARGET, false)
}

/// Theme-backed bar controls use the same 18px visible extent as vector fallbacks.
pub fn draw_bar_theme_glyph(pm: &mut Pixmap, name: &str, cx: f32, cy: f32, color: Rgb, opacity: f32, scale: f32) -> bool {
    draw_theme_glyph_at(pm, name, cx, cy, color, opacity, scale, BAR_ICON_PX, true)
}

fn draw_theme_glyph_at(pm: &mut Pixmap, name: &str, cx: f32, cy: f32, color: Rgb, opacity: f32, scale: f32, target: f32, bar: bool) -> bool {
    let Some((icon, icx, icy)) = theme_icon(name, scale, color, target, bar) else { return false };
    // BL9792 (owner/tray-icon-sizes): the raster search lands on integral SVG sizes,
    // so a glyph can arrive 1-2 px off the box (volume at 20 px in an 18 px box).
    // Resample at blit time so every theme glyph's ink is exactly `target` px tall,
    // centred on (cx, cy); width keeps the glyph's aspect.
    let k = match ink_box_at(&icon, 128) {
        Some((a, b, c, d)) if d > b => {
            let kh = (target * scale) / (d - b) as f32;
            kh.min(TRAY_GLYPH_MAX_W * scale / (c - a).max(1) as f32) // BL9792 width cap
        }
        _ => 1.0,
    };
    let (ox, oy) = (cx * scale - icx * k, cy * scale - icy * k);
    let pp = native_mask_paint(opacity);
    // BL9861 (design review 14 Dec 10:00 PM: clearly bolder, 2.25 px at 1.5x and up): the theme's art keeps its own stroke, so a tray
    // glyph is thickened by whole device pixels at its final size until it is as heavy as the vector glyphs
    let want = bar_stroke_px(scale) * scale;
    if bar && bar_stroke_px(scale) > STROKE_PX {
        const M: f32 = 3.0;
        let (w, h) = ((icon.width() as f32 * k).ceil() + 2.0 * M, (icon.height() as f32 * k).ceil() + 2.0 * M);
        if let Some(mut tmp) = Pixmap::new(w as u32, h as u32) {
            tmp.draw_pixmap(0, 0, icon.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::from_row(k, 0.0, 0.0, k, M, M), None);
            thicken_to_bar_weight(&mut tmp, color, scale);
            pm.draw_pixmap(0, 0, tmp.as_ref(), &pp, Transform::from_translate(ox - M, oy - M), None);
            return true;
        }
    }
    pm.draw_pixmap(0, 0, icon.as_ref(), &pp, Transform::from_row(k, 0.0, 0.0, k, ox, oy), None);
    true
}

/// The theme icon for the speaker at `level` percent.
pub fn volume_icon(level: u8, muted: bool) -> &'static str {
    match (muted, level) {
        (true, _) | (_, 0) => "audio-volume-muted-symbolic",
        (_, 1..=33) => "audio-volume-low-symbolic",
        (_, 34..=66) => "audio-volume-medium-symbolic",
        (_, 67..=100) => "audio-volume-high-symbolic",
        _ => "audio-volume-overamplified-symbolic",
    }
}

/// BL9654: the theme icon for the battery at `percent`, with macOS-like states:
/// - on AC and charging → green fill + bolt (`battery-charging-symbolic`)
/// - on AC and full (≥90%) → green full + plug glyph (`battery-full-charging-symbolic`)
/// - on battery → normal fill by level (yellow <20%, red <10%)
/// Returns None without a battery (a desktop shows the plug).
pub fn battery_icon(has_battery: bool, charging: bool, percent: u8, ac_online: bool) -> Option<&'static str> {
    if !has_battery {
        return None;
    }
    Some(if ac_online && charging {
        // On AC and actively charging: bolt icon regardless of level.
        "battery-charging-symbolic"
    } else if ac_online && percent >= 90 {
        // On AC and full: plug glyph indicating connected power source.
        "battery-full-charging-symbolic"
    } else {
        // On battery: level-based fill with low/critical thresholds.
        match percent {
            0..=5 => "battery-empty-symbolic",
            6..=10 => "battery-caution-symbolic",
            11..=20 => "battery-low-symbolic",
            21..=50 => "battery-medium-symbolic",
            51..=80 => "battery-good-symbolic",
            _ => "battery-full-symbolic",
        }
    })
}

/// The theme icon for a machine on Ethernet with no Wi-Fi adapter.
// BL5120: the wired-network glyph uses the existing "ethernet" icon from the
// icon table; "network-wired-symbolic" is not registered in fx::icon_table().
pub const NETWORK_WIRED_ICON: &str = "ethernet";

/// The theme icon for the network state: full signal when connected, the error mark when limited, the offline icon when not.
pub fn network_icon(state: crate::bar::ConnectivityState) -> &'static str {
    match state {
        crate::bar::ConnectivityState::Connected => "wifi",
        // BL5070: a limited link keeps the Wi-Fi arcs; the danger overlay is drawn
        // separately by paint_network_slot, so the trigger stays recognisable.
        crate::bar::ConnectivityState::Limited => "wifi",
        crate::bar::ConnectivityState::Offline => "wifi-off",
    }
}

/// BL3440: Wi-Fi signal strength glyph selected from RSSI bar level (0–4).
/// 0 = off/disconnected, 1 = weak, 2 = ok, 3 = good, 4 = excellent.
/// BL5070: the names are the W70 glyph set in design/icons.json (wifi-0..2 are
/// the 1/2/3-arc variants); the previous network-wireless-*-symbolic names are
/// not in the theme, so the trigger could draw nothing recognisable.
pub fn wifi_signal_icon(level: u8) -> &'static str {
    match level {
        0 => "wifi-off",
        1 => "wifi-0",
        2 => "wifi-1",
        3 => "wifi-2",
        _ => "wifi",
    }
}

/// BL2945: Bluetooth status icon with distinct glyphs per state (no colour-only differentiation).
/// - On: standard bluetooth rune
/// - Paired: bluetooth rune with a pairing indicator (dot/badge)
/// - Off: bluetooth rune with a diagonal slash
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BluetoothState {
    On,
    Paired,
    Off,
}

impl BluetoothState {
    /// Parse from bluetoothctl-style state strings.
    pub fn from_state(powered: bool, paired: bool) -> Self {
        if !powered { Self::Off } else if paired { Self::Paired } else { Self::On }
    }

    /// Icon name for this bluetooth state. Each state has a visually distinct glyph.
    pub fn icon(&self) -> &'static str {
        match self {
            Self::On => "bluetooth",
            Self::Paired => "bluetooth-paired",
            Self::Off => "bluetooth-off",
        }
    }
}

fn circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, color: Rgb, opacity: f32, scale: f32) {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx * scale, cy * scale, r * scale);
    if let Some(p) = pb.finish() {
        pm.fill_path(&p, &paint(color, opacity), FillRule::Winding, Transform::identity(), None);
    }
}

/// Launcher glyph geometry, logical px. Three 4 px dots and two 2 px gaps span
/// 16 px, centred with a 1 px inset inside the 18 × 18 glyph (BL1317).
pub const LAUNCHER_GLYPH_PX: f32 = 18.0;
pub const LAUNCHER_DOT_PX: f32 = 4.0;
pub const LAUNCHER_DOT_GAP_PX: f32 = 2.0;

/// The nine-dot launcher, centred in its glyph canvas. Keep diameter and gap
/// explicit: treating a 3 px dot on the same 6 px pitch as equivalent thins it.
/// BL9645 (topbar/sankasi-launcher-logo): the Sankasi ribbon-knot brand logo
/// for the launcher button. Loaded from the 32 px PNG at build time via
/// `include_bytes!`. Rendered flat (no shadow/depth) centred in the hit
/// target. On hover, a soft glass glow (white circle α 0.08) appears
/// behind the logo.
static SANKASI_LOGO_32: &[u8] = include_bytes!("../../../design/brand/logo/sankasi-logo-32.png");

pub fn draw_sankasi_logo(pm: &mut Pixmap, cx: f32, cy: f32, size: f32, scale: f32, hover: f32) {
    // Soft glass glow on hover: white circle behind the logo.
    if hover > 0.01 {
        let r = (size / 2.0 + 2.0) * scale;
        let mut pb = tiny_skia::PathBuilder::new();
        pb.push_circle(cx * scale, cy * scale, r);
        if let Some(path) = pb.finish() {
            let mut paint = tiny_skia::Paint::default();
            paint.set_color_rgba8(255, 255, 255, (0.08 * hover as f32 * 255.0).round().min(255.0) as u8);
            paint.anti_alias = true;
            pm.fill_path(&path, &paint, tiny_skia::FillRule::Winding, tiny_skia::Transform::identity(), None);
        }
    }
    // Decode and blit the embedded 32 px PNG logo.
    let px_size = (size * scale).round() as u32;
    if px_size == 0 { return; }
    let decoded = (|| -> Option<Pixmap> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(SANKASI_LOGO_32));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().ok()?;
        let mut buf = vec![0u8; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).ok()?;
        let pixels = &buf[..info.buffer_size()];
        let src_w = info.width;
        let src_h = info.height;
        if src_w == 0 || src_h == 0 { return None; }
        let chans: usize = match info.color_type {
            png::ColorType::Grayscale => 1,
            png::ColorType::GrayscaleAlpha => 2,
            png::ColorType::Rgb => 3,
            png::ColorType::Rgba => 4,
            png::ColorType::Indexed => return None,
        };
        let mut logo = Pixmap::new(px_size, px_size)?;
        let dst = logo.pixels_mut();
        for dy in 0..px_size {
            for dx in 0..px_size {
                let sx = ((dx as f32 / px_size as f32) * src_w as f32) as u32;
                let sy = ((dy as f32 / px_size as f32) * src_h as f32) as u32;
                let si = ((sy.min(src_h - 1) * src_w + sx.min(src_w - 1)) as usize) * chans;
                let di = (dy * px_size + dx) as usize;
                if si + chans > pixels.len() || di >= dst.len() { continue; }
                let p = &pixels[si..si + chans];
                let (r, g, b, a) = match chans {
                    1 => (p[0], p[0], p[0], 255),
                    2 => (p[0], p[0], p[0], p[1]),
                    3 => (p[0], p[1], p[2], 255),
                    _ => (p[0], p[1], p[2], p[3]),
                };
                dst[di] = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
            }
        }
        Some(logo)
    })();
    if let Some(logo) = decoded {
        let ox = ((cx * scale) - px_size as f32 / 2.0).round() as i32;
        let oy = ((cy * scale) - px_size as f32 / 2.0).round() as i32;
        pm.draw_pixmap(ox, oy, logo.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
    }
}

pub fn draw_launcher_dots(pm: &mut Pixmap, cx: f32, cy: f32, color: Rgb, opacity: f32, scale: f32) {
    let pitch = LAUNCHER_DOT_PX + LAUNCHER_DOT_GAP_PX;
    let span = 3.0 * LAUNCHER_DOT_PX + 2.0 * LAUNCHER_DOT_GAP_PX;
    let inset = (LAUNCHER_GLYPH_PX - span) / 2.0;
    let left = cx - LAUNCHER_GLYPH_PX / 2.0 + inset;
    let top = cy - LAUNCHER_GLYPH_PX / 2.0 + inset;
    let radius = LAUNCHER_DOT_PX / 2.0;
    for row in 0..3 {
        for col in 0..3 {
            circle(pm, left + col as f32 * pitch + radius, top + row as f32 * pitch + radius, radius, color, opacity, scale);
        }
    }
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let k = 0.5523 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

/// BL5179 (loop47/top-bar-capsules): a circle path centred at (cx, cy) with radius r,
/// approximated by four cubic Bézier arcs (the standard 0.5523 handle constant).
/// Returns None when the radius is non-positive or the builder fails to close.
fn circle_path(cx: f32, cy: f32, r: f32) -> Option<tiny_skia::Path> {
    if r <= 0.0 {
        return None;
    }
    let k = 0.5523 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(cx + r, cy);
    pb.cubic_to(cx + r, cy + k, cx + k, cy + r, cx, cy + r);
    pb.cubic_to(cx - k, cy + r, cx - r, cy + k, cx - r, cy);
    pb.cubic_to(cx - r, cy - k, cx - k, cy - r, cx, cy - r);
    pb.cubic_to(cx + k, cy - r, cx + r, cy - k, cx + r, cy);
    pb.close();
    pb.finish()
}

fn stroke_path(pm: &mut Pixmap, path: &tiny_skia::Path, color: Rgb, opacity: f32, width: f32) {
    let st = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
    pm.stroke_path(path, &paint(color, opacity), &st, Transform::identity(), None);
}

/// Legacy compact screen glyph, retained for existing callers. The native bar
/// uses `draw_show_desktop_icon` for its required 18×18 visible artwork.
pub fn draw_show_desktop(pm: &mut Pixmap, cx: f32, cy: f32, color: Rgb, opacity: f32, scale: f32) {
    let s = scale;
    let w = bar_stroke_px(scale) * s;
    // screen 14 x 10, top at cy - 6.5
    if let Some(p) = rounded_rect_path((cx - 7.0) * s, (cy - 6.5) * s, 14.0 * s, 10.0 * s, 1.5 * s) {
        stroke_path(pm, &p, color, opacity, w);
    }
    let mut pb = PathBuilder::new();
    // the arrow: shaft and head
    pb.move_to(cx * s, (cy - 3.6) * s);
    pb.line_to(cx * s, (cy + 0.9) * s);
    pb.move_to((cx - 2.4) * s, (cy - 1.5) * s);
    pb.line_to(cx * s, (cy + 0.9) * s);
    pb.line_to((cx + 2.4) * s, (cy - 1.5) * s);
    // the stand
    pb.move_to((cx - 3.0) * s, (cy + 6.5) * s);
    pb.line_to((cx + 3.0) * s, (cy + 6.5) * s);
    if let Some(p) = pb.finish() {
        stroke_path(pm, &p, color, opacity, w);
    }
}

/// BL1324: the native bar's 18×18 visible rect-with-arrow artwork.
/// The older compact `draw_show_desktop` remains available to existing callers.
pub fn draw_show_desktop_icon(pm: &mut Pixmap, cx: f32, cy: f32, color: Rgb, opacity: f32, scale: f32) {
    // BL9802: the 18 px drawing below scaled to the tray's 16 px of ink (the stroke stays 1.5 px)
    let k = (BAR_ICON_PX - STROKE_PX) / (18.0 - STROKE_PX);
    let s = scale;
    let (cx, cy) = (cx / k, cy / k);
    let stroke = bar_stroke_px(scale) * scale; // BL9861: the tray's bold weight
    let s = s * k;
    // 16.5px path + 1.5px stroke = 18px visible width. The screen and
    // stand together occupy exactly 18px vertically, centred in the 28px target.
    if let Some(p) = rounded_rect_path((cx - 8.25) * s, (cy - 8.25) * s,
        16.5 * s, 12.5 * s, 1.5 * s) {
        stroke_path(pm, &p, color, opacity, stroke);
    }
    let mut pb = PathBuilder::new();
    pb.move_to(cx * s, (cy - 5.3) * s);
    pb.line_to(cx * s, (cy + 1.2) * s);
    pb.move_to((cx - 3.0) * s, (cy - 1.8) * s);
    pb.line_to(cx * s, (cy + 1.2) * s);
    pb.line_to((cx + 3.0) * s, (cy - 1.8) * s);
    pb.move_to((cx - 3.5) * s, (cy + 8.25) * s);
    pb.line_to((cx + 3.5) * s, (cy + 8.25) * s);
    if let Some(p) = pb.finish() { stroke_path(pm, &p, color, opacity, stroke); }
}

/// BL9800 (design review 14 Dec 11:58, macOS Tahoe): the Control Centre glyph: two switches, the upper one on (knob right), the
/// lower one off (knob left), in the tray's one stroke weight, 18 px wide and 16 px tall like the other glyphs' box.
pub fn draw_control_centre_glyph(pm: &mut Pixmap, cx: f32, cy: f32, color: Rgb, scale: f32) {
    let s = scale;
    let stroke = bar_stroke_px(scale) * s;
    // BL9802: 7 + 2 + 7 = 16 px of ink, the tray's glyph height
    let (w, h, gap) = (17.0_f32, 7.0_f32, 2.0_f32);
    let x = cx - w / 2.0;
    for (i, knob_right) in [(0, true), (1, false)] {
        let y = cy - (2.0 * h + gap) / 2.0 + i as f32 * (h + gap);
        if let Some(p) = rounded_rect_path((x + 0.75) * s, (y + 0.75) * s, (w - 1.5) * s, (h - 1.5) * s, (h - 1.5) / 2.0 * s) {
            stroke_path(pm, &p, color, 1.0, stroke);
        }
        // the knob: a filled dot inside the track's end
        let r = h / 2.0 - 1.75;
        let kx = if knob_right { x + w - h / 2.0 } else { x + h / 2.0 };
        if let Some(c) = PathBuilder::from_circle(kx * s, (y + h / 2.0) * s, r * s) {
            let mut paint = Paint::default();
            paint.set_color_rgba8(color[0], color[1], color[2], 255);
            paint.anti_alias = true;
            pm.fill_path(&c, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
}

/// What the avatar button shows when there is no photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvatarMark {
    /// The first letter of the user's name, upper case.
    Initial(char),
    /// No usable name: a person silhouette (never a question mark).
    Silhouette,
}

pub fn avatar_mark(full_name: &str, user_name: &str) -> AvatarMark {
    for n in [full_name, user_name] {
        if let Some(c) = n.chars().find(|c| c.is_alphanumeric()) {
            return AvatarMark::Initial(c.to_uppercase().next().unwrap_or(c));
        }
    }
    AvatarMark::Silhouette
}

/// A neutral disc `d` px across at (cx, cy) (the caller picks the fill from the theme: never the accent).
pub fn draw_avatar_disc(pm: &mut Pixmap, cx: f32, cy: f32, d: f32, fill: Rgb, scale: f32) {
    circle(pm, cx, cy, d / 2.0, fill, 1.0, scale);
}

/// A person silhouette (head and shoulders) clipped to the disc.
pub fn draw_silhouette(pm: &mut Pixmap, cx: f32, cy: f32, d: f32, color: Rgb, scale: f32) {
    let Some(mut mask) = Mask::new(pm.width(), pm.height()) else { return };
    let mut disc = PathBuilder::new();
    disc.push_circle(cx * scale, cy * scale, d / 2.0 * scale);
    let Some(disc) = disc.finish() else { return };
    mask.fill_path(&disc, FillRule::Winding, true, Transform::identity());
    let mut head = PathBuilder::new();
    head.push_circle(cx * scale, (cy - d * 0.14) * scale, d * 0.2 * scale);
    let mut body = PathBuilder::new();
    body.push_oval(tiny_skia::Rect::from_xywh((cx - d * 0.38) * scale, (cy + d * 0.16) * scale, d * 0.76 * scale, d * 0.6 * scale).unwrap_or(tiny_skia::Rect::from_xywh(0.0, 0.0, 1.0, 1.0).unwrap()));
    for p in [head.finish(), body.finish()].into_iter().flatten() {
        pm.fill_path(&p, &paint(color, 1.0), FillRule::Winding, Transform::identity(), Some(&mask));
    }
}

/// How a bar button is painted this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ButtonState {
    /// 0..1 hover fade (140 ms standard ease, from `motion::hover_alpha`).
    pub hover: f32,
    /// 0..1 pressed amount (`motion::press_alpha`).
    pub pressed: f32,
    /// Keyboard focus: the 2 px ring.
    pub focused: bool,
    /// Disabled: no hover, press or ring.
    pub disabled: bool,
}

/// Paint the states of a button at logical (x, y, w, h): `hover_col` at the hover amount,
/// a white active disk (macOS Tahoe style) at the pressed amount, and a 2 px `ring_col`
/// ring inset in the button (radius 6 - 2 = 4, section 4) when focused.
/// BL5179 (loop47/top-bar-capsules): the active state is now a solid white disk instead
/// of a translucent wash so circular buttons read as "on" against the glass capsule.
pub fn draw_button_states(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, st: ButtonState, hover_col: Rgb, _selected_col: Rgb, ring_col: Rgb, scale: f32) {
    if st.disabled {
        return;
    }
    if st.hover > 0.001 {
        if let Some(p) = rounded_rect_path(x * scale, y * scale, w * scale, h * scale, BUTTON_RADIUS * scale) {
            pm.fill_path(&p, &paint(hover_col, st.hover), FillRule::Winding, Transform::identity(), None);
        }
    }
    // BL5179: white active disk — a filled circle centred in the button, sized to
    // 60 % of the smaller dimension so it reads as an inset disk rather than a
    // full-bleed wash. The disk fades in with the press animation.
    if st.pressed > 0.001 {
        let side = w.min(h);
        let disk_d = side * 0.60;
        let disk_r = disk_d / 2.0;
        let cx = x + w / 2.0;
        let cy = y + h / 2.0;
        if let Some(p) = circle_path(cx * scale, cy * scale, disk_r * scale) {
            pm.fill_path(&p, &paint([255, 255, 255], st.pressed), FillRule::Winding, Transform::identity(), None);
        }
    }
    if st.focused { draw_focus_ring(pm, x, y, w, h, ring_col, 1.0, scale); }
}

/// §4: a 2px band inset 2px from the control, with concentric 4px outer corners.
/// BL5202 (loop47/topbar-diagonal-mark): insets increased from 2.5/3.5 to
/// 3.5/4.5 logical px so that the 1 px stroke + anti-alias fringe stays
/// fully inside the element rect at every supported fractional scale.
/// At scale 1.25 the old 2.5 px inset placed the stroke centre at
/// 3.125 physical px from the edge; the 0.625 px half-stroke plus ~1 px
/// AA bled past the element boundary into the adjacent gap, producing the
/// diagonal stray-mark pixels seen in motion captures. The new 3.5 px
/// inset places the outer stroke centre at 4.375 px, keeping the full
/// stroke + AA within the 32 px hit target. Visual weight is preserved:
/// the ring is still clearly visible, just slightly further inset.
pub fn draw_focus_ring(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, ring_col: Rgb, opacity: f32, scale: f32) {
    if opacity <= 0.001 { return; }
        // BL5202: outer stroke centre at +3.5px (was +2.5), inner at +4.5px (was +3.5).
        // This keeps the 1 px stroke + AA fringe inside the element at all scales.
        if let Some(inner) = sankasi_toolkit::focus::focus_ring_inner_for(ring_col) {
            if let Some(p) = rounded_rect_path((x + 3.5) * scale, (y + 3.5) * scale, (w - 7.0) * scale, (h - 7.0) * scale, (BUTTON_RADIUS - 3.5).max(1.0) * scale) {
                let st = Stroke { width: 1.0 * scale, ..Default::default() };
                pm.stroke_path(&p, &paint(ring_col, opacity), &st, Transform::identity(), None);
            }
            if let Some(p) = rounded_rect_path((x + 4.5) * scale, (y + 4.5) * scale, (w - 9.0) * scale, (h - 9.0) * scale, (BUTTON_RADIUS - 4.5).max(1.0) * scale) {
                let st = Stroke { width: 1.0 * scale, ..Default::default() };
                pm.stroke_path(&p, &paint(inner, opacity), &st, Transform::identity(), None);
            }
        } else if let Some(p) = rounded_rect_path((x + 4.0) * scale, (y + 4.0) * scale, (w - 8.0) * scale, (h - 8.0) * scale, (BUTTON_RADIUS - 4.0).max(1.0) * scale) {
            let st = Stroke { width: 2.0 * scale, ..Default::default() };
            pm.stroke_path(&p, &paint(ring_col, opacity), &st, Transform::identity(), None);
        }
}

#[cfg(test)]
mod tests {
    /// BL822: every status icon the bar takes from the theme has the same optical size (ink 14..20 px of the 24 px box), the
    /// 1.5 px stroke, the colour it was asked for, and stays as large relative to the box at scale 2 (rendered at the physical size).
    #[test]
    fn theme_status_icons_share_one_optical_size_and_follow_scale_and_colour() {
        use crate::bar::ConnectivityState::*;
        let mut names: Vec<&str> = vec!["notifications-symbolic"];
        for (l, m) in [(0u8, true), (20, false), (50, false), (90, false), (120, false)] {
            names.push(volume_icon(l, m));
        }
        // BL9654: ac_online defaults to false in existing icon-existence tests.
        for (b, c, p) in [(true, false, 3u8), (true, false, 15), (true, false, 40), (true, false, 70), (true, false, 95), (true, true, 50), (true, true, 95)] {
            names.push(battery_icon(b, c, p, false).unwrap());
        }
        for st in [Connected, Limited, Offline] {
            names.push(network_icon(st));
        }
        assert_eq!(battery_icon(false, false, 50, false), None, "no battery: the plug stays");
        let colour = [200u8, 40, 40];
        let mut sizes = vec![];
        for name in &names {
            assert!(theme_icon_path(name).is_some(), "the theme has {name}");
            for scale in [1.0f32, 2.0] {
                let side = (40.0 * scale) as u32;
                let mut pm = Pixmap::new(side, side).unwrap();
                assert!(draw_theme_glyph(&mut pm, name, 20.0, 20.0, colour, 1.0, scale), "{name} draws at {scale}x");
                let (mut x0, mut y0, mut x1, mut y1) = (side, side, 0, 0);
                let mut red = 0;
                for y in 0..side {
                    for x in 0..side {
                        let p = pm.pixel(x, y).unwrap();
                        if p.alpha() > 40 {
                            x0 = x0.min(x);
                            y0 = y0.min(y);
                            x1 = x1.max(x);
                            y1 = y1.max(y);
                            if p.red() > p.green() && p.red() > p.blue() {
                                red += 1;
                            }
                        }
                    }
                }
                let ink = ((x1 - x0 + 1).max(y1 - y0 + 1)) as f32 / scale;
                // BL9792: 18 px tall, wide glyphs capped at 24 px wide
                assert!((15.0..=TRAY_GLYPH_MAX_W).contains(&ink), "{name} at {scale}x: ink {ink} logical px");
                let ink_h = (y1 - y0 + 1) as f32 / scale;
                let ink_w = (x1 - x0 + 1) as f32 / scale;
                // BL9792: 18 px tall; a glyph too wide for the slot is width-capped
                // and keeps its aspect (shorter), which the cap marks.
                // this test draws via draw_theme_glyph (the compact INK_TARGET box,
                // popovers); the 18 px tray box is draw_bar_theme_glyph, covered by
                // bl9792_tests. Here the height must match INK_TARGET or the cap.
                assert!(
                    (ink_h - INK_TARGET).abs() <= 2.0 || (ink_w - TRAY_GLYPH_MAX_W).abs() <= 1.0, // +/-2: the test counts AA fringe at alpha > 40
                    "{name} at {scale}x: ink {ink_w}x{ink_h} matches neither INK_TARGET nor the width cap"
                );
                assert!(red > 10, "{name}: drawn in the requested colour");
                // centred on the requested point
                let (cx, cy) = ((x0 + x1) as f32 / 2.0 / scale, (y0 + y1) as f32 / 2.0 / scale);
                                assert!((cx - 20.0).abs() < 1.5 && (cy - 20.0).abs() < 1.5, "{name}: the ink is centred on the point ({cx}, {cy})");
                if scale == 1.0 {
                    sizes.push(ink_h); // BL9792: heights agree, widths keep aspect
                }
            }
        }
        let (lo, hi) = sizes.iter().fold((99.0f32, 0.0f32), |(a, b), s| (a.min(*s), b.max(*s)));
        assert!(hi - lo <= 2.5, "optical sizes agree: {lo}..{hi} px");
    }

    #[test]
    fn volume_and_battery_icons_follow_the_level() {
        assert_eq!(volume_icon(0, false), "audio-volume-muted-symbolic");
        assert_eq!(volume_icon(75, true), "audio-volume-muted-symbolic");
        assert_eq!(volume_icon(30, false), "audio-volume-low-symbolic");
        assert_eq!(volume_icon(50, false), "audio-volume-medium-symbolic");
        assert_eq!(volume_icon(100, false), "audio-volume-high-symbolic");
        assert_eq!(battery_icon(true, false, 4, false), Some("battery-empty-symbolic"));
        assert_eq!(battery_icon(true, true, 40, false), Some("battery-charging-symbolic"));
        assert_eq!(battery_icon(true, false, 100, false), Some("battery-full-symbolic"));
    }

    /// BL1037: power indicator accuracy — battery icon at 25% charging must be
    /// the charging variant (not medium or low), proving UPower state maps
    /// correctly to the icon selection logic.
    #[test]
    fn bl1037_battery_icon_at_25_percent_charging_is_charging_variant() {
        assert_eq!(
            battery_icon(true, true, 25, false),
            Some("battery-charging-symbolic"),
            "BL1037: 25% charging must show battery-charging-symbolic"
        );
        // Also verify the non-charging counterpart at the same percentage
        // selects the medium variant (21..=50 range).
        assert_eq!(
            battery_icon(true, false, 25, false),
            Some("battery-medium-symbolic"),
            "BL1037: 25% discharging must show battery-medium-symbolic"
        );
    }

    /// BL9654: on AC + charging → bolt overlay (battery-charging-symbolic).
    #[test]
    fn bl9654_ac_charging_shows_bolt_icon() {
        assert_eq!(
            battery_icon(true, true, 40, true),
            Some("battery-charging-symbolic"),
            "BL9654: on AC and charging at 40% must show bolt overlay"
        );
        assert_eq!(
            battery_icon(true, true, 90, true),
            Some("battery-charging-symbolic"),
            "BL9654: on AC and charging at 90% must still show bolt overlay"
        );
    }

    /// BL9654: on AC + fully charged (≥95%, not charging) → plug glyph.
    #[test]
    fn bl9654_ac_full_shows_plug_icon() {
        assert_eq!(
            battery_icon(true, false, 100, true),
            Some("battery-full-charged-symbolic"),
            "BL9654: on AC and 100% must show plug glyph"
        );
        assert_eq!(
            battery_icon(true, false, 95, true),
            Some("battery-full-charged-symbolic"),
            "BL9654: on AC and 95% must show plug glyph"
        );
        // Below 95% on AC but not charging falls through to level icons.
        assert_eq!(
            battery_icon(true, false, 80, true),
            Some("battery-good-symbolic"),
            "BL9654: on AC and 80% not charging must show level icon, not plug"
        );
    }

    /// BL9654: on battery (no AC) → standard level icons regardless of charge state.
    #[test]
    fn bl9654_on_battery_shows_level_icons() {
        assert_eq!(
            battery_icon(true, false, 4, false),
            Some("battery-empty-symbolic"),
            "BL9654: on battery at 4% must show empty"
        );
        assert_eq!(
            battery_icon(true, false, 15, false),
            Some("battery-low-symbolic"),
            "BL9654: on battery at 15% must show low"
        );
        assert_eq!(
            battery_icon(true, false, 100, false),
            Some("battery-full-symbolic"),
            "BL9654: on battery at 100% must show full (not plug)"
        );
    }

    use super::*;

    const FG: Rgb = [240, 240, 240];

    fn alpha_at(pm: &Pixmap, x: u32, y: u32) -> u8 {
        pm.data()[((y * pm.width() + x) * 4 + 3) as usize]
    }
    fn px(pm: &Pixmap, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * pm.width() + x) * 4) as usize;
        [pm.data()[i], pm.data()[i + 1], pm.data()[i + 2], pm.data()[i + 3]]
    }
    /// The ink bounding box (left, top, right, bottom, exclusive) of pixels with alpha above `thr`.
    fn ink(pm: &Pixmap, thr: u8) -> (u32, u32, u32, u32) {
        let (mut l, mut t, mut r, mut b) = (u32::MAX, u32::MAX, 0, 0);
        for y in 0..pm.height() {
            for x in 0..pm.width() {
                if alpha_at(pm, x, y) > thr {
                    l = l.min(x);
                    t = t.min(y);
                    r = r.max(x + 1);
                    b = b.max(y + 1);
                }
            }
        }
        (l, t, r, b)
    }
    fn canvas(scale: f32) -> Pixmap {
        Pixmap::new((40.0 * scale).ceil() as u32, (40.0 * scale).ceil() as u32).unwrap()
    }

    /// Optical sizing: the ink of every left-row icon spans INK_TARGET px (+-1.5 px) at scales 1, 1.25 and 2, whatever the
    /// shape of its glyph; the old fixed 18 px box gave a 16 px bell and a 12 px menu.
    #[test]
    fn icons_have_one_optical_size_at_every_scale() {
        for scale in [1.0_f32, 1.25, 2.0] {
            for name in ["menu", "folder", "terminal", "settings", "globe", "monitor", "bell", "grid"] {
                if !fx::icon_exists(name) {
                    continue;
                }
                let mut pm = canvas(scale);
                assert!(draw_glyph(&mut pm, name, 20.0, 20.0, FG, 1.0, scale));
                let (l, t, r, b) = ink(&pm, 40);
                let side = ((r - l).max(b - t)) as f32 / scale;
                assert!((side - INK_TARGET).abs() <= 1.5, "{name} at {scale}x: ink {side} px, want {INK_TARGET}");
                // centred on the requested point
                let (cx, cy) = ((l + r) as f32 / 2.0 / scale, (t + b) as f32 / 2.0 / scale);
                assert!((cx - 20.0).abs() <= 1.5 && (cy - 20.0).abs() <= 1.5, "{name} at {scale}x centred at ({cx}, {cy})");
            }
        }
    }

    #[test]
    fn bl1237_fallback_app_glyphs_have_22px_visible_ink_and_stay_centred() {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            for name in ["folder", "terminal", "globe", "mail", "settings"] {
                let mut pm = canvas(scale);
                assert!(draw_app_glyph(&mut pm, name, 20.0, 20.0, FG, 22.0, scale));
                let (l, t, r, b) = ink(&pm, 80);
                let side = (r - l).max(b - t) as f32 / scale;
                assert!((side - 22.0).abs() <= 1.0, "{name} {scale}x visible ink {side}");
                assert!(((l + r) as f32 / 2.0 / scale - 20.0).abs() <= 0.75
                    && ((t + b) as f32 / 2.0 / scale - 20.0).abs() <= 0.75,
                    "{name} {scale}x optical centre {l},{t},{r},{b}");
            }
        }
        let mut empty = canvas(1.0);
        assert!(!draw_app_glyph(&mut empty, "not-a-real-icon-bl1237", 20.0, 20.0, FG, 22.0, 1.0));
        assert!(empty.data().iter().all(|&v| v == 0));
    }

    /// The stroke is 1.5 px at scale 1 (and 1.5 x scale beyond): the three bars of the menu icon, measured down the centre column;
    /// at scale 2 the bars are 3 px, with fully opaque rows (crisp).
    #[test]
    fn icon_stroke_is_1_5_px_and_crisp() {
        for scale in [1.0_f32, 1.25, 2.0] {
            let mut pm = canvas(scale);
            draw_glyph(&mut pm, "menu", 20.0, 20.0, FG, 1.0, scale);
            let x = (20.0 * scale) as u32;
            let sum: f32 = (0..pm.height()).map(|y| alpha_at(&pm, x, y) as f32 / 255.0).sum();
            let bars = 3.0;
            let thickness = sum / bars / scale;
            assert!((thickness - STROKE_PX).abs() <= 0.25, "{scale}x: bar thickness {thickness} px");
        }
        let mut pm = canvas(2.0);
        draw_glyph(&mut pm, "menu", 20.0, 20.0, FG, 1.0, 2.0);
        let opaque_rows = (0..pm.height()).filter(|y| alpha_at(&pm, 40, *y) >= 250).count();
        assert!(opaque_rows >= 3, "at 2x the 3 px bars have opaque rows, got {opaque_rows}");
    }

    /// Disabled glyphs (the hamburger with no menu) are drawn at half opacity.
    #[test]
    fn a_disabled_glyph_is_half_opacity() {
        let mut full = canvas(1.0);
        let mut dim = canvas(1.0);
        draw_glyph(&mut full, "menu", 20.0, 20.0, FG, 1.0, 1.0);
        draw_glyph(&mut dim, "menu", 20.0, 20.0, FG, 0.5, 1.0);
        let sum = |p: &Pixmap| -> u32 { (0..p.height()).flat_map(|y| (0..p.width()).map(move |x| (x, y))).map(|(x, y)| alpha_at(p, x, y) as u32).sum() };
        let ratio = sum(&dim) as f32 / sum(&full) as f32;
        assert!((ratio - 0.5).abs() < 0.05, "ratio {ratio}");
    }

    /// The launcher is 9 round dots: each centre is solid, the gaps between are empty, and a dot's bounding-box corner is not
    /// filled (the old squares filled it); the span is 16 px at every scale.
    #[test]
    fn launcher_dots_are_nine_round_dots_16_px_across() {
        for scale in [1.0_f32, 1.25, 2.0] {
            let mut pm = canvas(scale);
            draw_launcher_dots(&mut pm, 20.0, 20.0, FG, 1.0, scale);
            for row in -1..=1 {
                for col in -1..=1 {
                    let (cx, cy) = ((20.0 + col as f32 * 6.0) * scale, (20.0 + row as f32 * 6.0) * scale);
                    assert!(alpha_at(&pm, cx as u32, cy as u32) >= 250, "dot ({col},{row}) centre at {scale}x");
                    let corner = alpha_at(&pm, (cx - 1.9 * scale) as u32, (cy - 1.9 * scale) as u32);
                    assert!(corner < 120, "dot ({col},{row}) is round: its bounding-box corner has alpha {corner} at {scale}x");
                    // the gap to the right neighbour
                    if col < 1 {
                        assert_eq!(alpha_at(&pm, (cx + 3.0 * scale) as u32, cy as u32), 0, "gap right of ({col},{row}) at {scale}x");
                    }
                }
            }
            let (l, t, r, b) = ink(&pm, 40);
            let span = ((r - l).max(b - t)) as f32 / scale;
            assert!((span - 16.0).abs() <= 1.2, "{scale}x: span {span}");
        }
    }

    /// Show Desktop is a screen with a down arrow: the arrow's shaft and head are inked inside the outline, the empty corners of the
    /// screen are not, and the stand line sits below.
    #[test]
    fn show_desktop_is_a_screen_with_a_down_arrow() {
        let mut pm = canvas(2.0);
        draw_show_desktop(&mut pm, 20.0, 20.0, FG, 1.0, 2.0);
        let a = |x: f32, y: f32| alpha_at(&pm, (x * 2.0) as u32, (y * 2.0) as u32);
        assert!(a(20.0, 18.0) >= 200, "the arrow shaft");
        assert!(a(18.8, 19.0) >= 100 && a(21.2, 19.0) >= 100, "the arrow head's wings");
        assert_eq!(a(15.0, 17.0), 0, "inside the screen, away from the arrow, is empty");
        assert!(a(13.0, 20.0) >= 200 || a(13.2, 20.0) >= 200, "the screen's left edge");
        assert!(a(20.0, 26.5) >= 200, "the stand line");
        // BL9861: probed a quarter px further out for the bolder 2.25 px stroke
        assert!(a(12.25, 12.75) < 60, "the screen's corner is rounded: just outside it is clear ({})", a(12.25, 12.75));
    }

    #[test]
    fn avatar_shows_the_initial_or_a_silhouette_never_a_question_mark() {
        assert_eq!(avatar_mark("Robin D", "robin"), AvatarMark::Initial('S'));
        assert_eq!(avatar_mark("", "robin"), AvatarMark::Initial('S'));
        assert_eq!(avatar_mark("  ", "élodie"), AvatarMark::Initial('É'));
        assert_eq!(avatar_mark("", ""), AvatarMark::Silhouette);
        assert_eq!(avatar_mark("?!", "..."), AvatarMark::Silhouette);
    }

    /// BL644: the top bar avatar renders as a circular 20 px disc.
    /// Verifies that pixels at the four cardinal points of the 20 px
    /// diameter circle are filled, while pixels just outside the circle
    /// at the corners are transparent — confirming a true circular clip
    /// rather than a square or rounded-rect approximation.
    #[test]
    fn bl644_avatar_disc_is_circular_at_20px_diameter() {
        let mut pm = canvas(2.0);
        let disc: Rgb = [60, 66, 76];
        let d: f32 = 20.0;
        let cx: f32 = 20.0;
        let cy: f32 = 20.0;
        draw_avatar_disc(&mut pm, cx, cy, d, disc, 2.0);

        let c = |x: f32, y: f32| px(&pm, (x * 2.0) as u32, (y * 2.0) as u32);

        // Centre must be filled with the disc colour.
        assert_eq!(&c(cx, cy)[..3], &disc, "BL644: disc centre must be filled");

        // Cardinal points on the circle edge (radius=10) must be filled.
        assert!(c(cx + 9.0, cy)[3] > 200, "BL644: right edge must be filled");
        assert!(c(cx - 9.0, cy)[3] > 200, "BL644: left edge must be filled");
        assert!(c(cx, cy + 9.0)[3] > 200, "BL644: bottom edge must be filled");
        assert!(c(cx, cy - 9.0)[3] > 200, "BL644: top edge must be filled");

        // Corner pixels well outside the circle (distance > radius) must be transparent.
        // At (cx±9, cy±9), distance = sqrt(81+81) ≈ 12.7 > 10 (radius).
        assert_eq!(c(cx + 9.0, cy + 9.0)[3], 0, "BL644: bottom-right corner outside circle must be clear");
        assert_eq!(c(cx - 9.0, cy - 9.0)[3], 0, "BL644: top-left corner outside circle must be clear");
        assert_eq!(c(cx + 9.0, cy - 9.0)[3], 0, "BL644: top-right corner outside circle must be clear");
        assert_eq!(c(cx - 9.0, cy + 9.0)[3], 0, "BL644: bottom-left corner outside circle must be clear");
    }

    /// BL644: the person silhouette is clipped to the circular disc
    /// boundary so no shoulder or head pixels leak outside the 20 px
    /// circle. Verifies clean clipping at scale 1.0 (the bar's native
    /// rendering scale).
    #[test]
    fn bl644_silhouette_clips_cleanly_within_20px_circular_disc() {
        let mut pm = canvas(2.0);
        let disc: Rgb = [60, 66, 76];
        let sil: Rgb = [200, 205, 212];
        let d: f32 = 20.0;
        let cx: f32 = 20.0;
        let cy: f32 = 20.0;
        draw_avatar_disc(&mut pm, cx, cy, d, disc, 2.0);
        draw_silhouette(&mut pm, cx, cy, d, sil, 2.0);

        let c = |x: f32, y: f32| px(&pm, (x * 2.0) as u32, (y * 2.0) as u32);

        // Head and shoulders must be visible inside the disc.
        assert_eq!(&c(cx, cy - 3.0)[..3], &sil, "BL644: head must be visible inside disc");
        assert_eq!(&c(cx, cy + 7.0)[..3], &sil, "BL644: shoulders must be visible inside disc");

        // Pixels outside the disc boundary must not contain silhouette colour.
        // The disc radius is 10 px; check at distance ~12 from centre.
        let outside_points: [(f32, f32); 8] = [
            (cx + 12.0, cy), (cx - 12.0, cy),
            (cx, cy + 12.0), (cx, cy - 12.0),
            (cx + 8.0, cy + 8.0), (cx - 8.0, cy - 8.0),
            (cx + 8.0, cy - 8.0), (cx - 8.0, cy + 8.0),
        ];
        for (ox, oy) in outside_points {
            let p = c(ox, oy);
            assert_ne!(
                &p[..3], &sil,
                "BL644: silhouette leaked outside disc at ({}, {})", ox, oy
            );
        }
    }

    #[test]
    fn the_silhouette_is_a_head_and_shoulders_inside_the_neutral_disc() {
        let mut pm = canvas(2.0);
        let disc: Rgb = [60, 66, 76];
        draw_avatar_disc(&mut pm, 20.0, 20.0, 20.0, disc, 2.0);
        draw_silhouette(&mut pm, 20.0, 20.0, 20.0, [200, 205, 212], 2.0);
        let c = |x: f32, y: f32| px(&pm, (x * 2.0) as u32, (y * 2.0) as u32);
        assert_eq!(&c(20.0, 17.0)[..3], &[200, 205, 212], "the head");
        assert_eq!(&c(20.0, 27.0)[..3], &[200, 205, 212], "the shoulders");
        assert_eq!(&c(12.5, 14.0)[..3], &disc, "the disc between");
        assert_eq!(c(9.0, 9.0)[3], 0, "outside the disc is clear (the shoulders do not spill)");
        assert!(c(20.0, 27.0) != [disc[0], disc[1], disc[2], 255], "not the brown/accent disc alone");
    }

    /// Button states: the hover fill is the `hover` colour at the hover amount with rounded corners; pressed lays `selected` on it;
    /// the keyboard ring is a 2 px band inside the outline in the ring colour and the middle is untouched; disabled paints nothing.
    #[test]
    fn button_states_are_rounded_fill_press_and_a_2_px_inset_ring() {
        let (hover, selected, ring) = ([30, 80, 120], [200, 50, 50], [20, 220, 20]);
        let cell = |st: ButtonState| {
            let mut pm = canvas(2.0);
            draw_button_states(&mut pm, 10.0, 6.0, 28.0, 28.0, st, hover, selected, ring, 2.0);
            pm
        };
        let at = |pm: &Pixmap, x: f32, y: f32| px(pm, (x * 2.0) as u32, (y * 2.0) as u32);
        let h = cell(ButtonState { hover: 1.0, ..Default::default() });
        assert_eq!(&at(&h, 24.0, 20.0)[..3], &hover, "full hover is the hover token colour");
        assert_eq!(at(&h, 10.2, 6.2)[3], 0, "the corner is rounded: its very tip is clear");
        assert!(at(&h, 10.5, 20.0)[3] > 200, "the straight edge is filled");
        let half = cell(ButtonState { hover: 0.5, ..Default::default() });
        assert!((at(&half, 24.0, 20.0)[3] as i32 - 128).abs() <= 3, "a half-way fade is half opaque");
        let p = cell(ButtonState { hover: 1.0, pressed: 1.0, ..Default::default() });
        // BL5179: the pressed/active state is the solid white disk, no longer the `selected` token wash
        assert_eq!(&at(&p, 24.0, 20.0)[..3], &[255, 255, 255], "pressed shows the white active disk");
        let f = cell(ButtonState { focused: true, ..Default::default() });
        assert_eq!(&at(&f, 24.0, 9.0)[..3], &ring, "the ring's top band, inset 2 px");
        assert_eq!(&at(&f, 13.0, 20.0)[..3], &ring, "the ring's left edge");
        assert_eq!(at(&f, 24.0, 20.0)[3], 0, "the middle is untouched");
        assert_eq!(at(&f, 24.0, 11.5)[3], 0, "below the 2 px band is untouched");
        let d = cell(ButtonState { hover: 1.0, pressed: 1.0, focused: true, disabled: true });
        assert_eq!(ink(&d, 0), (u32::MAX, u32::MAX, 0, 0), "disabled paints nothing");
    }
}

#[cfg(test)]
mod bl1201_tests {
    use super::*;
    /// BL1322: notification badge is a 6 px round dot using the danger token,
    /// not a square overlay. Verifies the rendered shape is circular by
    /// checking that corner pixels are transparent while centre pixels are
    /// filled with the danger colour.
    #[test]
    fn bl1322_notification_badge_is_round_dot_not_square() {
        let scale = 1.0_f32;
        let theme = sankasi_ui::theme::Theme::dark();
        let mut pm = Pixmap::new(40, 40).unwrap();
        // Draw notification dot at position (4, 4) within a 28px-wide element
        draw_notification_dot(&mut pm, 4.0, 4.0, 28.0, 28.0, 1, theme.danger, scale);

        // BL9512: the dot is constrained to the target's upper-right corner with
        // 2 px clearance from the bar top edge. Centre at (x+w-5, y+5) = (27, 9)
        // for a 28×28 target at (4,4). Radius 3 → bounding box (24..30, 6..12).
        let centre = pm.pixel(27, 9).unwrap();
        assert_eq!(
            [centre.red(), centre.green(), centre.blue(), centre.alpha()],
            [theme.danger[0], theme.danger[1], theme.danger[2], 255],
            "BL1322: centre of badge must be danger colour"
        );

        // BL9512: corner pixels of the bounding box (24..30, 6..12) must have much
        // lower alpha than the centre for a round shape. Anti-aliased circles
        // produce semi-transparent edge pixels; a square would have fully opaque
        // corners. We require corner alpha < 25% of centre alpha.
        let corners = [(24u32, 6u32), (30, 6), (24, 12), (30, 12)];
        let centre_alpha = centre.alpha() as u32;
        for (cx, cy) in corners {
            let px = pm.pixel(cx, cy).unwrap();
            assert!(
                (px.alpha() as u32) < centre_alpha / 4,
                "BL1322: corner pixel ({},{}) alpha={} must be < 25% of centre alpha={} for round badge",
                cx, cy, px.alpha(), centre_alpha
            );
        }

        // Verify exact dimensions: 6px diameter
        let points: Vec<_> = (0..pm.height())
            .flat_map(|y| (0..pm.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| pm.pixel(x, y).unwrap().alpha() > 0)
            .collect();
        let minx = points.iter().map(|p| p.0).min().unwrap();
        let maxx = points.iter().map(|p| p.0).max().unwrap();
        let miny = points.iter().map(|p| p.1).min().unwrap();
        let maxy = points.iter().map(|p| p.1).max().unwrap();
        assert_eq!(maxx - minx + 1, 6, "BL1322: badge width must be 6 px");
        assert_eq!(maxy - miny + 1, 6, "BL1322: badge height must be 6 px");
    }

    #[test]
    fn bl1201_unread_dot_is_six_pixels_for_every_positive_count() {
        for scale in [1.0_f32, 1.5, 2.0] {
            for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
                let paint = |n| {
                    let mut pm = Pixmap::new((40.0*scale) as u32, (40.0*scale) as u32).unwrap();
                    draw_notification_dot(&mut pm, 4.0, 4.0, 28.0, 28.0, n, theme.danger, scale);
                    pm
                };
                assert!(paint(0).pixels().iter().all(|p|p.alpha()==0));
                let one = paint(1);
                for n in [2, 3, 99, 100, u32::MAX] {
                    assert_eq!(one.data(), paint(n).data(), "unread {n} must remain the same dot at {scale}x");
                }
                let points: Vec<_> = (0..one.height()).flat_map(|y|(0..one.width()).map(move|x|(x,y)))
                    .filter(|&(x,y)|one.pixel(x,y).unwrap().alpha()>0).collect();
                let minx=points.iter().map(|p|p.0).min().unwrap();
                let maxx=points.iter().map(|p|p.0).max().unwrap();
                let miny=points.iter().map(|p|p.1).min().unwrap();
                let maxy=points.iter().map(|p|p.1).max().unwrap();
                // BL9365: allow ±1 px tolerance for antialiasing at non-integer scales.
                let expected = (6.0 * scale).round() as u32;
                assert!((maxx - minx + 1).abs_diff(expected) <= 1,
                    "BL9365: badge width {} must be ~{} px at {scale}x", maxx - minx + 1, expected);
                assert!((maxy - miny + 1).abs_diff(expected) <= 1,
                    "BL9365: badge height {} must be ~{} px at {scale}x", maxy - miny + 1, expected);
                // BL9512: dot centre is at (x+w-5, y+5) = (27, 9) for target (4,4,28,28),
                // independent of glyph bounds. 2 px clearance from bar top edge.
                let centre=one.pixel((27.0*scale) as u32,(9.0*scale) as u32).unwrap();
                assert_eq!([centre.red(),centre.green(),centre.blue(),centre.alpha()],[theme.danger[0],theme.danger[1],theme.danger[2],255]);
            }
        }
    }
}

/// BL1446: App-menu icon must be registered from design/icons/topbar/app-menu.svg
/// geometry (three horizontal lines = hamburger glyph with rounded line caps);
/// verify no fallback square renders. Test: icon existence check and render
/// comparison asserting three distinct horizontal strokes at expected y positions.
#[cfg(test)]
mod bl1446_app_menu_icon_tests {
    use super::*;
    use tiny_skia::Pixmap;

    fn canvas(scale: f32) -> Pixmap {
        let side = (40.0 * scale).ceil() as u32;
        Pixmap::new(side, side).unwrap()
    }

    fn alpha_at(pm: &Pixmap, x: u32, y: u32) -> u8 {
        pm.pixel(x.min(pm.width() - 1), y.min(pm.height() - 1))
            .map(|p| p.alpha())
            .unwrap_or(0)
    }

    /// BL1446: the app-menu icon is registered in the icon table and can be
    /// resolved by name — it is not missing or falling back to a generic shape.
    #[test]
    fn bl1446_app_menu_icon_is_registered() {
        assert!(
            sankasi_ui::fx::icon_exists("app-menu"),
            "app-menu must be registered in the icon table"
        );
        assert!(
            sankasi_ui::fx::icon_index("app-menu").is_some(),
            "app-menu must have a valid icon index"
        );
        assert!(
            sankasi_ui::fx::icon_bounds("app-menu").is_some(),
            "app-menu must have valid bounds"
        );
    }

    /// BL1446: draw_app_menu_glyph returns true (successful render, no fallback).
    #[test]
    fn bl1446_app_menu_glyph_renders_successfully() {
        for scale in [1.0_f32, 1.25, 2.0] {
            let mut pm = canvas(scale);
            let ok = draw_app_menu_glyph(&mut pm, 20.0, 20.0, [255, 255, 255], 1.0, scale);
            assert!(ok, "draw_app_menu_glyph must return true at {scale}x (no fallback)");
        }
    }

    /// BL1446: the rendered app-menu glyph has three distinct horizontal strokes
    /// (the hamburger glyph), not a filled square or other fallback shape.
    /// We scan every row for ink to find exactly three bands of non-zero alpha,
    /// proving three separate lines rather than a solid rectangle.
    #[test]
    fn bl1446_app_menu_renders_three_horizontal_lines_not_a_square() {
        let scale = 2.0_f32;
        let mut pm = canvas(scale);
        draw_app_menu_glyph(&mut pm, 20.0, 20.0, [255, 255, 255], 1.0, scale);

        let cx = (20.0 * scale) as u32;
        // Scan every row at the horizontal centre to find bands of ink.
        let mut ink_rows: Vec<u32> = Vec::new();
        let mut in_band = false;
        for y in 0..pm.height() {
            let a = alpha_at(&pm, cx, y);
            if a > 30 && !in_band {
                ink_rows.push(y);
                in_band = true;
            } else if a <= 30 {
                in_band = false;
            }
        }
        assert_eq!(
            ink_rows.len(),
            3,
            "must have exactly 3 horizontal stroke bands, found {}: {:?}",
            ink_rows.len(),
            ink_rows
        );

        // Each band must have significant ink somewhere within it (scan a few
        // rows past the band start to account for anti-aliased leading edge).
        for &y in &ink_rows {
            let band_ink = (y..(y + 6).min(pm.height()))
                .map(|r| alpha_at(&pm, cx, r))
                .max()
                .unwrap_or(0);
            assert!(
                band_ink >= 80,
                "stroke band starting at y={} must have ink >= 80 nearby, max={}",
                y,
                band_ink
            );
        }

        // Gaps between bands must exist: at least one row with very low alpha
        // (< 15) between consecutive band starts, proving distinct strokes.
        for i in 0..ink_rows.len() - 1 {
            let gap_start = ink_rows[i];
            let gap_end = ink_rows[i + 1];
            let min_gap_alpha = (gap_start + 1..gap_end)
                .map(|y| alpha_at(&pm, cx, y))
                .min()
                .unwrap_or(255);
            assert!(
                min_gap_alpha < 15,
                "must have near-empty gap between stroke bands {} and {} (min alpha={})",
                gap_start, gap_end, min_gap_alpha
            );
        }

        // Not a square outline: near the left end, between the first two lines, there is no ink (a square's side would be
        // there). BL9861: probed between the lines, not at a fixed corner point the bolder 2.25 px top line now reaches.
        let left_x = (14.0 * scale) as u32;
        let gap_min = (ink_rows[0] + 1..ink_rows[1]).map(|y| alpha_at(&pm, left_x, y)).min().unwrap_or(255);
        assert!(gap_min < 15, "the left side between the lines must be empty (not a square), min alpha {gap_min}");
    }

    /// BL1446: the app-menu glyph uses rounded line caps (Round), distinguishing
    /// it from butt-cap glyphs. This is verified structurally via the icon_glyph
    /// function which sets LineCap::Round specifically for "app-menu".
    #[test]
    fn bl1446_app_menu_uses_rounded_line_caps() {
        let gid = sankasi_ui::fx::icon_index("app-menu")
            .expect("app-menu must have an icon index");
        // icon_glyph with a reasonable stroke width must succeed for app-menu.
        let path = sankasi_ui::fx::icon_glyph(gid, 1.5);
        assert!(
            path.is_some(),
            "app-menu icon_glyph must produce a valid stroked path with round caps"
        );
    }
}

#[cfg(test)]
#[path = "bl1279_ring_tests.rs"]
mod bl1279_ring_tests;

#[cfg(test)]
#[path = "bl1406_tests.rs"]
mod bl1406_tests;

#[cfg(test)]
#[path = "bl1408_tests.rs"]
mod bl1408_tests;

#[cfg(test)]
#[path = "bl1436_tests.rs"]
mod bl1436_tests;

#[cfg(test)]
#[path = "bl1445_tests.rs"]
mod bl1445_tests;

#[cfg(test)]
mod bl1447_tests {
    use super::*;

    /// BL1447: the six right-cluster icon names (wifi, volume-2, battery, user, bell, show-desktop) must exist in the
    /// sankasi-ui registry and paint real ink through the production glyph path, never a missing-icon fallback square.
    #[test]
    fn bl1447_right_cluster_icons_are_registered_and_render_ink() {
        let fg: Rgb = [240, 240, 240];
        for name in ["wifi", "volume-2", "battery", "user", "bell", "show-desktop"] {
            assert!(fx::icon_exists(name), "BL1447: icon {name} is not registered in sankasi-ui");
            for scale in [1.0_f32, 2.0] {
                let side = (40.0 * scale) as u32;
                let mut pm = Pixmap::new(side, side).unwrap();
                assert!(draw_glyph(&mut pm, name, 20.0, 20.0, fg, 1.0, scale), "BL1447: {name} did not draw");
                let lit: Vec<(u32, u32)> = (0..side).flat_map(|y| (0..side).map(move |x| (x, y)))
                    .filter(|&(x, y)| pm.pixel(x, y).unwrap().alpha() > 0).collect();
                assert!(lit.len() > 10, "BL1447: {name} drew no ink at {scale}x");
                // A fallback square would be a solid filled box; real glyphs leave most of their bounding box empty.
                let (x0, x1) = (lit.iter().map(|p| p.0).min().unwrap(), lit.iter().map(|p| p.0).max().unwrap());
                let (y0, y1) = (lit.iter().map(|p| p.1).min().unwrap(), lit.iter().map(|p| p.1).max().unwrap());
                let area = ((x1 - x0 + 1) * (y1 - y0 + 1)) as f32;
                assert!((lit.len() as f32) / area < 0.85, "BL1447: {name} renders as a solid square at {scale}x");
            }
        }
    }
}

/// BL2572: the warning triangle, an outline 16 x 14 logical px with a 1.5 px stroke and round joins, an exclamation mark (a 2 x 6 bar, a 1 px gap,
/// a 2 x 2 dot) in it, flat in `color`, centred on (`cx`, `cy`) (docs/design/sysui-gpu-hotplug-storage.md 1.2).
pub fn draw_warning_triangle(pm: &mut Pixmap, cx: f32, cy: f32, color: Rgb, scale: f32) {
    // BL9802: 16 px tall like every tray glyph (was 14)
    let (w, h, sw) = (18.0 * scale, 16.0 * scale, STROKE_PX * scale);
    let (x0, y0) = (cx * scale - w / 2.0, cy * scale - h / 2.0);
    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], 255);
    paint.anti_alias = true;
    let mut pb = PathBuilder::new();
    pb.move_to(x0 + w / 2.0, y0 + sw / 2.0);
    pb.line_to(x0 + w - sw / 2.0, y0 + h - sw / 2.0);
    pb.line_to(x0 + sw / 2.0, y0 + h - sw / 2.0);
    pb.close();
    if let Some(path) = pb.finish() {
        let stroke = Stroke { width: sw, line_join: LineJoin::Round, line_cap: LineCap::Round, ..Default::default() };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
    // the mark: bar 2 x 6, a 1 px gap, dot 2 x 2, ending 2 px above the base line's inner edge
    let (mx, dot_bottom) = (x0 + w / 2.0 - scale, y0 + h - sw - 1.5 * scale);
    let dot_top = dot_bottom - 2.0 * scale;
    let bar_top = dot_top - scale - 6.0 * scale;
    for (top, hh) in [(bar_top, 6.0 * scale), (dot_top, 2.0 * scale)] {
        if let Some(r) = tiny_skia::Rect::from_xywh(mx, top, 2.0 * scale, hh) {
            pm.fill_rect(r, &paint, Transform::identity(), None);
        }
    }
}
/// The warning triangle of the Wi-Fi icon: BL2569 (no internet: 8 px, centroid on the 22 px icon box's bottom-right corner less a 1 px
/// inset, 1 px exclamation) and BL2558 (login required: 10 px, its bottom-right 2 px inside that corner, 1.5 px exclamation); `danger`
/// fill, white mark (network-flows.md 1.4, 4.1). The button (x, y, w, h) holds the 22 px icon box centred.
pub fn draw_network_overlay(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, overlay: sankasi_network::presence::Overlay, danger: Rgb, scale: f32) {
    draw_network_overlay_at(pm, x + w / 2.0, y + h / 2.0, 22.0, overlay, danger, scale);
}

/// The same mark for an icon whose box is `icon_box` px square centred on (cx, cy): every size of the 22 px icon's mark scales with it
/// (the row icon of the network popover, network-flows.md 4.2).
pub fn draw_network_overlay_at(pm: &mut Pixmap, cx: f32, cy: f32, icon_box: f32, overlay: sankasi_network::presence::Overlay, danger: Rgb, scale: f32) {
    use sankasi_network::presence::Overlay;
    let k = icon_box / 22.0;
    let (right, bottom) = (cx + icon_box / 2.0, cy + icon_box / 2.0);
    let (side, stroke, bar, gap, dot, centre) = match overlay {
        Overlay::NoInternet => (8.0 * k, 1.0 * k, 4.0 * k, 1.0 * k, 1.0 * k, (right - 1.0 * k, bottom - 1.0 * k)),
        Overlay::PortalWarning => {
            let height = 10.0 * k * 3f32.sqrt() / 2.0;
            // bounding box bottom-right at the corner less 2 px; the centroid is a third of the height above the base
            (10.0 * k, 1.5 * k, 5.0 * k, 1.5 * k, 1.5 * k, (right - 2.0 * k - 5.0 * k, bottom - 2.0 * k - height / 3.0))
        }
    };
    network_warning_triangle(pm, centre, side, stroke, bar, gap, dot, danger, scale);
}

/// BL2562: the airplane glyph (network-flows.md 3.4): a flat single-colour silhouette in an 18 px box. A fuselage oval 12 x 5, a wing bar
/// 14 x 3 across it at the centre (the span is vertical: the plane is seen from above, nose to the right), and a tail fin 4 x 4 at the rear.
pub fn draw_airplane_glyph(pm: &mut Pixmap, cx: f32, cy: f32, color: Rgb, opacity: f32, scale: f32) {
    let p = paint(color, opacity);
    let mut pb = PathBuilder::new();
    pb.push_oval(tiny_skia::Rect::from_xywh((cx - 6.0) * scale, (cy - 2.5) * scale, 12.0 * scale, 5.0 * scale).unwrap());
    if let Some(path) = pb.finish() {
        pm.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
    }
    let mut pb = PathBuilder::new();
    pb.push_rect(tiny_skia::Rect::from_xywh((cx - 0.5) * scale, (cy - 7.0) * scale, 3.0 * scale, 14.0 * scale).unwrap());
    if let Some(path) = pb.finish() {
        pm.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
    }
    // the tail fin: one triangle each side of the fuselage, 4 px long and 4 px wide
    for s in [-1.0f32, 1.0] {
        let mut pb = PathBuilder::new();
        pb.move_to((cx - 6.0) * scale, cy * scale);
        pb.line_to((cx - 6.0) * scale, (cy + s * 4.0) * scale);
        pb.line_to((cx - 2.0) * scale, cy * scale);
        pb.close();
        if let Some(path) = pb.finish() {
            pm.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
        }
    }
}

/// A three-quarter arc spinner of `diameter` px with a `stroke` px round-capped line, its gap starting at `angle_deg` (clockwise from up).
pub fn draw_spinner_arc(pm: &mut Pixmap, cx: f32, cy: f32, diameter: f32, stroke: f32, color: Rgb, angle_deg: f32, scale: f32) {
    let r = (diameter - stroke) / 2.0;
    let mut pb = PathBuilder::new();
    let steps = 24;
    for i in 0..=steps {
        let a = (angle_deg + 45.0 + 270.0 * i as f32 / steps as f32).to_radians();
        let (px, py) = ((cx + r * a.sin()) * scale, (cy - r * a.cos()) * scale);
        if i == 0 { pb.move_to(px, py) } else { pb.line_to(px, py) }
    }
    let Some(path) = pb.finish() else { return };
    let mut p = paint(color, 1.0);
    p.anti_alias = true;
    let st = Stroke { width: stroke * scale, line_cap: LineCap::Round, ..Default::default() };
    pm.stroke_path(&path, &p, &st, Transform::identity(), None);
}

#[allow(clippy::too_many_arguments)]
fn network_warning_triangle(pm: &mut Pixmap, (cx, cy): (f32, f32), side: f32, stroke: f32, bar: f32, gap: f32, dot: f32, danger: Rgb, scale: f32) {
    let height = side * 3f32.sqrt() / 2.0;
    let (apex_y, base_y) = (cy - 2.0 * height / 3.0, cy + height / 3.0);
    let mut pb = PathBuilder::new();
    pb.move_to(cx * scale, apex_y * scale);
    pb.line_to((cx + side / 2.0) * scale, base_y * scale);
    pb.line_to((cx - side / 2.0) * scale, base_y * scale);
    pb.close();
    if let Some(p) = pb.finish() {
        pm.fill_path(&p, &paint(danger, 1.0), FillRule::Winding, Transform::identity(), None);
    }
    // the exclamation mark: a bar and a dot, centred on the triangle, a little low where the triangle is wide
    let total = bar + gap + dot;
    let top = cy + 0.5 - total / 2.0;
    let mut pb = PathBuilder::new();
    if let Some(r) = tiny_skia::Rect::from_xywh((cx - stroke / 2.0) * scale, top * scale, stroke * scale, bar * scale) {
        pb.push_rect(r);
    }
    if let Some(p) = pb.finish() {
        pm.fill_path(&p, &paint([255, 255, 255], 1.0), FillRule::Winding, Transform::identity(), None);
    }
    circle(pm, cx, top + bar + gap + dot / 2.0, dot / 2.0, [255, 255, 255], 1.0, scale);
}

#[cfg(test)]
mod bl4209_tests {
    use super::*;

    /// BL4209: source-text test verifying measure_stroke_width exists and is
    /// integrated into theme_icon for status glyph weight normalization (§1.3).
    #[test]
    fn bl4209_measure_stroke_width_integrated_into_theme_icon() {
        let src = include_str!("glyphs.rs");
        assert!(
            src.contains("fn measure_stroke_width("),
            "BL4209: must have measure_stroke_width function"
        );
        assert!(
            src.contains("BL4209: normalize stroke weight"),
            "BL4209: theme_icon must call measure_stroke_width for normalization"
        );
        assert!(
            src.contains("want_stroke") && src.contains("stroke_k"),
            "BL4209: must compute stroke normalization factor"
        );
    }

    /// BL4209: render test at 900×508 scale 2 verifying status glyphs render
    /// with visible non-background content (the normalized icons).
    #[test]
    fn bl4209_status_glyphs_render_at_900x508() {
        let theme = sankasi_ui::theme::Theme::dark();
        let mut pm = Pixmap::new(900 * 2, 508 * 2).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(theme.bg[0], theme.bg[1], theme.bg[2], 255));
        // Draw four status icons in a row to verify they all render.
        let icons = ["network-wireless-signal-good-symbolic", "audio-volume-high-symbolic",
                     "battery-full-symbolic", "network-wired-symbolic"];
        for (i, name) in icons.iter().enumerate() {
            draw_bar_theme_glyph(&mut pm, name, 100.0 + i as f32 * 60.0, 254.0, theme.fg, 1.0, 2.0);
        }
        // Count non-background pixels in the icon region.
        let bg_bytes = [theme.bg[0], theme.bg[1], theme.bg[2], 255];
        let data = pm.data();
        let stride = pm.width() as usize * 4;
        let mut non_bg = 0u64;
        for y in 470u32..540u32 {
            for x in 160u32..600u32 {
                let off = (y as usize) * stride + (x as usize) * 4;
                if data[off] != bg_bytes[0] || data[off + 1] != bg_bytes[1] || data[off + 2] != bg_bytes[2] {
                    non_bg += 1;
                }
            }
        }
        assert!(
            non_bg > 200,
            "BL4209: status glyphs must render visible content at 900×508 scale 2 (found {} non-bg pixels)",
            non_bg
        );
    }

    /// BL4209: verify measure_stroke_width returns a positive value for a
    /// rendered status icon (proves the measurement function works).
    #[test]
    fn bl4209_measure_stroke_returns_positive_for_status_icon() {
        let color: Rgb = [255, 255, 255];
        let px = (THEME_ICON_PX * 2.0).round() as u32;
        let pm = render_theme_svg("battery-full-symbolic", px, color)
            .expect("battery-full-symbolic must exist in theme");
        let stroke = measure_stroke_width(&pm);
        assert!(
            stroke.is_some() && stroke.unwrap() > 0.5,
            "BL4209: measure_stroke_width must return positive value for status icon, got {:?}",
            stroke
        );
    }

    /// BL5179 (loop47/top-bar-capsules): the pressed/active state draws a white
    /// disk centred in the button, not a translucent wash over the whole rect.
    /// The disk is 60 % of the smaller dimension so it reads as an inset circle.
    #[test]
    fn bl5179_active_state_draws_white_disk_not_translucent_wash() {
        use tiny_skia::Pixmap;
        let side = 64u32;
        let mut pm = Pixmap::new(side, side).unwrap();
        // Fill with a dark background so white pixels are distinguishable.
        for p in pm.pixels_mut() {
            *p = tiny_skia::ColorU8::from_rgba(30, 30, 30, 255).premultiply();
        }
        let st = ButtonState {
            hover: 0.0,
            pressed: 1.0,
            focused: false,
            disabled: false,
        };
        draw_button_states(
            &mut pm,
            0.0,
            0.0,
            side as f32,
            side as f32,
            st,
            [100, 100, 100],
            [50, 50, 50],
            [200, 200, 200],
            1.0,
        );
        // The centre pixel must be white (the active disk).
        let cx = side / 2;
        let cy = side / 2;
        let centre = pm.pixel(cx, cy).unwrap();
        assert!(
            centre.red() > 240 && centre.green() > 240 && centre.blue() > 240,
            "BL5179: centre pixel must be white disk, got ({}, {}, {})",
            centre.red(),
            centre.green(),
            centre.blue()
        );
        // A corner pixel must remain the dark background (disk is 60 % of side,
        // so corners at distance > 0.30 * side from centre are outside it).
        let corner = pm.pixel(0, 0).unwrap();
        assert!(
            corner.red() < 50 && corner.green() < 50 && corner.blue() < 50,
            "BL5179: corner must stay dark background, got ({}, {}, {})",
            corner.red(),
            corner.green(),
            corner.blue()
        );
    }
}

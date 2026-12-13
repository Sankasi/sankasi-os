//! BL3253 (docs/design/store-page-camera-mute-glyphs.md Part 1): the app page's screenshot carousel (an 800 x 450 main image with arrows, a strip of
//! 120 x 68 thumbnails under it, at most eight) and the full-screen screenshot viewer. Geometry is plain functions; the drawing registers the
//! clickable parts in the state as it goes. Motion uses only look-and-feel section 9: the thumbnail cross-fade is `fast` (140 ms), the placeholder
//! fades over `light.fade` (120 ms), the viewer opens over `slow` (360 ms, scale 0.96 to 1) and closes over `instant` (80 ms).

use crate::state::{StoreState, ViewerHit};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::time::Instant;

pub type Rect = (i32, i32, i32, i32);

pub const MAIN_W: i32 = 800;
pub const THUMB_W: i32 = 120;
pub const THUMB_H: i32 = 68;
pub const THUMB_GAP: i32 = 8;
/// The thumbnail strip: 68 px and 8 px above and below.
pub const STRIP_H: i32 = 84;
pub const ARROW: i32 = 32;
pub const ARROW_INSET: i32 = 12;
pub const FADE_MS: f32 = 140.0;
pub const VIEWER_OPEN_MS: f32 = 360.0;
pub const VIEWER_CLOSE_MS: f32 = 80.0;
pub const VIEWER_MARGIN: i32 = 64;

/// The main image: 800 px wide (narrower in a narrow window, scaled in proportion), 16:9.
pub fn main_size(content_w: i32) -> (i32, i32) {
    let w = content_w.min(MAIN_W).max(1);
    (w, w * 9 / 16)
}

/// cubic-bezier(0.2, 0.8, 0.2, 1) at `t` (0 to 1): the standard curve.
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 || t >= 1.0 {
        return t;
    }
    let bez = |a: f32, b: f32, s: f32| 3.0 * (1.0 - s).powi(2) * s * a + 3.0 * (1.0 - s) * s * s * b + s.powi(3);
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(0.2, 0.2, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez(0.8, 1.0, (lo + hi) / 2.0)
}

/// How many thumbnails the strip shows at once (all of them up to what fits in `w`).
pub fn thumbs_fit(w: i32) -> usize {
    (((w + THUMB_GAP) / (THUMB_W + THUMB_GAP)).max(1)) as usize
}

/// The first thumbnail shown so that the selected one is in view.
pub fn thumb_first(n: usize, selected: usize, fit: usize) -> usize {
    if n <= fit {
        return 0;
    }
    selected.saturating_sub(fit / 2).min(n - fit)
}

fn mixc(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    sankasi_toolkit::anim::mix(a, b, t)
}

fn dt(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, text: &str, c: [u8; 3]) {
    let base = y + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, base, text, c);
}

fn centred(buf: &mut Renderer, font: &mut FontCache, r: Rect, text: &str, c: [u8; 3]) {
    let tw = font.measure(text) as i32;
    let lh = font.line_height().round() as i32;
    dt(buf, font, r.0 + (r.2 - tw) / 2, r.1 + (r.3 - lh) / 2, text, c);
}

/// The surface the placeholder and the images sit on: `border` at 20 % over the page.
fn placeholder(theme: &Theme) -> [u8; 3] {
    let page = theme.token("panel").unwrap_or(theme.panel);
    mixc(page, theme.token("border").unwrap_or(theme.line), 0.2)
}

// BL3736: removed custom shadow_e1 that used hardcoded 5% alpha black blend —
// on near-black dark pages ([9,11,15]) the 8-bit blend rounds to zero and no
// pixel changes. Now uses design::draw_shadow with the theme's e1 elevation
// layers (contact 1/2/0.18, ambient 4/12/0.16 on dark per dark-elevation.md
// addendum 2), which produces visible shadow even on dark backgrounds.

/// The image of screenshot `url` once it is in the cache: (w, h, rgba).
pub(crate) fn image_of(state: &StoreState, url: &str, target_w: u32) -> Option<std::rc::Rc<(u32, u32, Vec<u8>)>> {
    let cache = state.screenshot_cache.as_ref().filter(|_| !url.is_empty())?;
    let path = cache.get_or_fetch(url);
    if path.exists() {
        crate::icon_loader::load_icon_cached(&path, target_w)
    } else {
        None
    }
}

/// BL9006: decoded screenshots for the home page (hero and shelf cards). Decoding a multi-megabyte catalogue screenshot (the real Flathub and
/// DEP-11 originals are 2 to 4 MB PNGs) on the draw thread held the window's FIRST frame back for seconds: the loop-63 capture of a freshly
/// opened Store was blank charcoal. The decode now runs on a worker thread; until it lands the card shows its generated artwork, and the
/// window is woken to redraw when it does.
type Decoded = std::sync::Arc<(u32, u32, Vec<u8>)>;
static DECODED: std::sync::Mutex<Option<std::collections::HashMap<(std::path::PathBuf, u32), Option<Decoded>>>> = std::sync::Mutex::new(None);
static DECODING: std::sync::Mutex<Option<std::collections::HashSet<(std::path::PathBuf, u32)>>> = std::sync::Mutex::new(None);
static DECODE_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WAKE: std::sync::OnceLock<std::sync::Arc<std::sync::Mutex<std::os::unix::net::UnixStream>>> = std::sync::OnceLock::new();

/// The event loop's wake socket, so a finished decode redraws the window.
pub(crate) fn set_wake(w: std::sync::Arc<std::sync::Mutex<std::os::unix::net::UnixStream>>) { let _ = WAKE.set(w); }

/// True once after a background decode finished (the loop redraws).
pub(crate) fn take_decoded() -> bool { DECODE_DONE.swap(false, std::sync::atomic::Ordering::Relaxed) }

/// `image_of`, never decoding on the calling thread: the decoded picture once a worker has made it, else None (and the decode is started).
pub(crate) fn image_of_background(state: &StoreState, url: &str, target_w: u32) -> Option<Decoded> {
    let cache = state.screenshot_cache.as_ref().filter(|_| !url.is_empty())?;
    let path = cache.get_or_fetch(url);
    if !path.exists() { return None; }
    decoded_for(path, target_w)
}

/// The decoded picture at `path` once a worker has made it, else None (starting the decode on a worker thread, once).
pub(crate) fn decoded_for(path: std::path::PathBuf, target_w: u32) -> Option<Decoded> {
    let key = (path, target_w);
    if let Some(done) = DECODED.lock().ok()?.as_ref().and_then(|m| m.get(&key).cloned()) { return done; }
    {
        let mut d = DECODING.lock().ok()?;
        if !d.get_or_insert_with(Default::default).insert(key.clone()) { return None; }
    }
    std::thread::spawn(move || {
        let out = crate::icon_loader::load_icon_rgba(&key.0, key.1).map(std::sync::Arc::new);
        if let Ok(mut m) = DECODED.lock() {
            let m = m.get_or_insert_with(Default::default);
            if m.len() > 64 { m.clear(); }
            m.insert(key.clone(), out);
        }
        if let Ok(mut d) = DECODING.lock() { if let Some(d) = d.as_mut() { d.remove(&key); } }
        DECODE_DONE.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(w) = WAKE.get() {
            use std::io::Write;
            if let Ok(mut w) = w.lock() { let _ = w.write_all(&[1]); }
        }
    });
    None
}

/// The words in a slot that has no image (see `missing`).
fn missing_text(buf: &mut Renderer, state: &StoreState, theme: &Theme, font: &mut FontCache, url: &str, caption: &str, r: Rect) {
    let cache = state.screenshot_cache.as_ref().filter(|_| !url.is_empty());
    let failed = match cache.map(|c| c.status(url)) {
        Some(crate::screenshot_cache::FetchStatus::Failed(_)) => true,
        Some(crate::screenshot_cache::FetchStatus::Done) => {
            cache.unwrap().mark_undecodable(url);
            true
        }
        _ => cache.is_none() && url.is_empty(),
    };
    state.mark_shot_waiting(url);
    let (muted, _) = crate::design::tones(theme);
    let label = if failed { "Screenshot unavailable" } else if !caption.is_empty() { caption } else { "Loading screenshot\u{2026}" };
    let t = crate::design::wrap_lines(font, label, (r.2 - 24).max(8), 1).join("");
    centred(buf, font, r, &t, muted);
}

/// Draw the carousel with its top edge at `top` (content column `mx`, `mw` wide). Returns the y under it.
pub fn draw_carousel(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, state: &StoreState, app: &crate::store_core::AppInfo, mx: i32, mw: i32, top: i32, now: Instant) -> i32 {
    let shots = app.gallery_screenshots();
    state.shot_rects.borrow_mut().clear();
    state.thumb_rects.borrow_mut().clear();
    state.shot_arrows.borrow_mut().clear();
    if shots.is_empty() {
        crate::design::empty_state(buf, theme, font, mx, top, mw.min(MAIN_W), 160, "No screenshots", "The app's metadata has none.");
        return top + 160 + 16;
    }
    let n = shots.len();
    let sel = state.shot_selected.min(n - 1);
    let (iw, ih) = main_size(mw);
    let main = (mx, top, iw, ih);
    let ph = placeholder(theme);
    // BL3736: e1 shadow via design::draw_shadow (theme-driven elevation layers,
    // visible on dark pages unlike the old hardcoded 5% alpha blend).
    crate::design::draw_shadow(buf, theme, 1, main.0, main.1, main.2, main.3, 14.0, 1.0);
    crate::design::blend_rounded(buf, main.0, main.1, main.2, main.3, 14.0, ph, 1.0);
    let ss = &shots[sel];
    match image_of(state, &ss.url, iw as u32) {
        Some(rc) => {
            let (w, h, rgba) = &*rc;
            crate::ui_browse::blit_rgba_fit_rounded_alpha(buf, main.0, main.1, main.2 as u32, main.3 as u32, *w, *h, rgba, 14.0, 1.0);
            // the selection changed a moment ago: the picture before it fades out over the new one (fast, 140 ms)
            if let Some((prev, t0)) = state.shot_prev.get() {
                let u = now.saturating_duration_since(t0).as_secs_f32() * 1000.0 / FADE_MS;
                if u < 1.0 && prev < n && prev != sel && !theme.reduce_motion {
                    if let Some(prc) = image_of(state, &shots[prev].url, iw as u32) {
                        let (pw, phh, prgba) = &*prc;
                        crate::ui_browse::blit_rgba_fit_rounded_alpha(buf, main.0, main.1, main.2 as u32, main.3 as u32, *pw, *phh, prgba, 14.0, 1.0 - ease(u));
                    }
                }
            }
            // the placeholder fades out over light.fade when the image replaces it
            let opacity = state.shot_opacity(&ss.url, now);
            if opacity < 1.0 {
                crate::design::blend_rounded(buf, main.0, main.1, main.2, main.3, 14.0, ph, 1.0 - opacity);
            }
        }
        None => missing_text(buf, state, theme, font, &ss.url, &ss.caption, main),
    }
    state.shot_rects.borrow_mut().push((main, sel));
    // arrows: 32 x 32 pills, 12 px in from the frame, hidden at the ends (no wrap) and with a single screenshot
    if n > 1 {
        let page = theme.token("panel").unwrap_or(theme.panel);
        let ink = theme.token("text_primary").unwrap_or(theme.fg);
        for (dir, glyph) in [(-1i32, "\u{2039}"), (1, "\u{203A}")] {
            if (dir < 0 && sel == 0) || (dir > 0 && sel + 1 >= n) {
                continue;
            }
            let x = if dir < 0 { main.0 + ARROW_INSET } else { main.0 + iw - ARROW_INSET - ARROW };
            let r = (x, main.1 + ih / 2 - ARROW / 2, ARROW, ARROW);
            crate::design::blend_rounded(buf, r.0, r.1, r.2, r.3, 16.0, page, 0.8);
            crate::design::blend_rounded(buf, r.0, r.1, r.2, r.3, 16.0, theme.token("border").unwrap_or(theme.line), 0.0);
            centred(buf, font, (r.0, r.1 - 2, r.2, r.3), glyph, ink);
            state.shot_arrows.borrow_mut().push((r, dir));
        }
    }
    // the thumbnail strip: 120 x 68, 8 px apart, centred under the main image; more than fit: the ones around the selection
    let strip_top = top + ih;
    let fit = thumbs_fit(iw);
    let first = thumb_first(n, sel, fit);
    let shown = n.min(fit);
    let total = shown as i32 * THUMB_W + (shown as i32 - 1) * THUMB_GAP;
    let x0 = mx + (iw - total) / 2;
    let page = theme.token("panel").unwrap_or(theme.panel);
    let border = theme.token("border").unwrap_or(theme.line);
    let accent = theme.token("accent").unwrap_or(theme.accent);
    for k in 0..shown {
        let i = first + k;
        let r = (x0 + k as i32 * (THUMB_W + THUMB_GAP), strip_top + 8, THUMB_W, THUMB_H);
        let on = i == sel;
        // selected: a 2 px accent border (a shape, not only a colour); the others a 1 px outline at 40 %
        let (edge, bw) = if on { (accent, 2) } else { (mixc(page, border, 0.4), 1) };
        crate::design::blend_rounded(buf, r.0, r.1, r.2, r.3, 10.0, edge, 1.0);
        crate::design::blend_rounded(buf, r.0 + bw, r.1 + bw, r.2 - 2 * bw, r.3 - 2 * bw, 10.0 - bw as f32, ph, 1.0);
        let inner = (r.0 + bw, r.1 + bw, r.2 - 2 * bw, r.3 - 2 * bw);
        let t = &shots[i];
        match image_of(state, &t.url, (THUMB_W * 2) as u32) {
            Some(rc) => {
                let (w, h, rgba) = &*rc;
                crate::ui_browse::blit_rgba_fit_rounded_alpha(buf, inner.0, inner.1, inner.2 as u32, inner.3 as u32, *w, *h, rgba, 10.0 - bw as f32, 1.0);
                if i != sel {
                    let o = state.shot_opacity(&t.url, now);
                    if o < 1.0 {
                        crate::design::blend_rounded(buf, inner.0, inner.1, inner.2, inner.3, 10.0 - bw as f32, ph, 1.0 - o);
                    }
                }
            }
            None => {
                if i != sel {
                    state.mark_shot_waiting(&t.url);
                }
            }
        }
        state.thumb_rects.borrow_mut().push((r, i));
    }
    strip_top + STRIP_H + 16
}

// ---------------------------------------------------------------------------
// The full-screen viewer
// ---------------------------------------------------------------------------

/// The viewer's rectangles for a window `w` x `h`: (close, previous, next) and the area the image may use.
pub fn viewer_layout(w: i32, h: i32) -> (Rect, Rect, Rect, Rect) {
    let close = (w - 16 - ARROW, 16, ARROW, ARROW);
    let prev = (16, h / 2 - ARROW / 2, ARROW, ARROW);
    let next = (w - 16 - ARROW, h / 2 - ARROW / 2, ARROW, ARROW);
    let area = (VIEWER_MARGIN, VIEWER_MARGIN, (w - 2 * VIEWER_MARGIN).max(1), (h - 2 * VIEWER_MARGIN).max(1));
    (close, prev, next, area)
}

/// The scale of the viewer's image now: 0.96 to 1.0 over 360 ms opening, 1.0 to 0.96 over 80 ms closing; None once it is gone.
pub fn viewer_scale(state: &StoreState, now: Instant, reduce_motion: bool) -> Option<f32> {
    // Reduce Motion: it is there at once at full size, and gone at once (look-and-feel.md section 9: 0 ms)
    if reduce_motion {
        return state.lightbox_index.map(|_| 1.0);
    }
    if let Some((_, t0)) = state.lightbox_closing.get() {
        let u = now.saturating_duration_since(t0).as_secs_f32() * 1000.0 / VIEWER_CLOSE_MS;
        return if u >= 1.0 { None } else { Some(1.0 - 0.04 * u) };
    }
    state.lightbox_index?;
    let u = match state.lightbox_opened.get() {
        Some(t0) => now.saturating_duration_since(t0).as_secs_f32() * 1000.0 / VIEWER_OPEN_MS,
        None => 1.0,
    };
    Some(0.96 + 0.04 * ease(u))
}

pub fn draw_viewer(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, state: &StoreState, w: u32, h: u32) {
    let now = Instant::now();
    let idx = match (state.lightbox_closing.get(), state.lightbox_index) {
        (Some((i, _)), _) => i,
        (None, Some(i)) => i,
        _ => return,
    };
    let Some(app) = &state.selected_app else { return };
    let shots = app.gallery_screenshots();
    if idx >= shots.len() {
        return;
    }
    let Some(scale) = viewer_scale(state, now, theme.reduce_motion) else {
        state.lightbox_closing.set(None);
        return;
    };
    let (wi, hi) = (w as i32, h as i32);
    let (close, prev, next, area) = viewer_layout(wi, hi);
    // the overlay: the opaque pane at 92 % (fully opaque with Reduce Transparency)
    let surface = theme.token("surface").unwrap_or(theme.panel);
    let a = if theme.reduce_transparency { 1.0 } else { 0.92 };
    for p in buf.pixels_mut().iter_mut() {
        let o = [(*p >> 16) as u8, (*p >> 8) as u8, *p as u8];
        let m = mixc(o, surface, a);
        *p = ((m[0] as u32) << 16) | ((m[1] as u32) << 8) | m[2] as u32;
    }
    let ss = &shots[idx];
    let ink = theme.token("text_primary").unwrap_or(theme.fg);
    let mut image_rect = (area.0, area.1, area.2, area.3);
    match image_of(state, &ss.url, area.2 as u32) {
        Some(rc) => {
            let (iw, ih, rgba) = &*rc;
            // fit inside the area (never enlarged), then scaled about the middle
            let fit = (area.2 as f32 / *iw as f32).min(area.3 as f32 / *ih as f32).min(1.0);
            let (dw, dh) = ((*iw as f32 * fit * scale).round() as i32, (*ih as f32 * fit * scale).round() as i32);
            let (dx, dy) = (area.0 + (area.2 - dw) / 2, area.1 + (area.3 - dh) / 2);
            crate::ui_browse::blit_rgba_fit_rounded_alpha(buf, dx, dy, dw as u32, dh as u32, *iw, *ih, rgba, 10.0, 1.0);
            image_rect = (dx, dy, dw, dh);
        }
        None => {
            let r = (area.0 + area.2 / 4, area.1 + area.3 / 3, area.2 / 2, 60);
            missing_text(buf, state, theme, font, &ss.url, &ss.caption, r);
        }
    }
    // the controls: close (top right), previous and next at the edges (hidden at the ends)
    let mut hits: Vec<(Rect, ViewerHit)> = Vec::new();
    let pill = |buf: &mut Renderer, font: &mut FontCache, r: Rect, glyph: &str| {
        crate::design::blend_rounded(buf, r.0, r.1, r.2, r.3, 16.0, theme.token("panel").unwrap_or(theme.panel), 0.8);
        centred(buf, font, (r.0, r.1 - 2, r.2, r.3), glyph, ink);
    };
    pill(buf, font, close, "\u{00D7}");
    hits.push((close, ViewerHit::Close));
    if idx > 0 {
        pill(buf, font, prev, "\u{2039}");
        hits.push((prev, ViewerHit::Prev));
    }
    if idx + 1 < shots.len() {
        pill(buf, font, next, "\u{203A}");
        hits.push((next, ViewerHit::Next));
    }
    hits.push((image_rect, ViewerHit::Image));
    // the keyboard ring: the glass pair, on what has the focus
    if state.lightbox_closing.get().is_none() {
        let focus = state.viewer_focus.get();
        if let Some((r, _)) = hits.iter().find(|(_, hit)| *hit == focus && state.viewer_focus_shown.get()) {
            let radius = if r.2 == ARROW { 16.0 } else { 10.0 };
            sankasi_toolkit::focus::draw_focus_ring_themed(buf, r.0 as f32 - 2.0, r.1 as f32 - 2.0, r.2 as f32 + 4.0, r.3 as f32 + 4.0, radius, theme);
        }
    }
    *state.viewer_hits.borrow_mut() = hits;
    // the caption under the image
    if !ss.caption.is_empty() {
        let (muted, _) = crate::design::tones(theme);
        let cap = crate::design::wrap_lines(font, &ss.caption, area.2, 1).join("");
        let tw = font.measure(&cap) as i32;
        dt(buf, font, (wi - tw) / 2, (image_rect.1 + image_rect.3 + 10).min(hi - 24), &cap, muted);
    }
}

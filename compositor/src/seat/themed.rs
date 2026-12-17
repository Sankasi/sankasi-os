//! The pointer as the Sankasi XCursor theme draws it (design/icon-theme/Sankasi and Sankasi-Dark, loaded by the toolkit's
//! `cursor_theme`): the shape the pointer has now (the default arrow, the busy `progress` while an app starts, or what
//! the client under it asked for through wp_cursor_shape_v1), in the variant for the appearance (the dark pointer with a white
//! outline on light surfaces, the white one on dark), at the pointer size from Settings and the output scale, animated for
//! `wait` and `progress`. The compositor falls back to its vector arrow when the theme is off or has no such cursor.
//!
//! Globals, like `seat::cursor`'s size: the compositor draws the pointer from several places (GPU layer, CPU frame, damage
//! rectangles) that all need the same answer.

use sankasi_cursor::{self as cursor_theme, CursorImage};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// One frame of a cursor ready to blit: premultiplied RGBA, hot spot inside the image, both in physical pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
    pub xhot: i32,
    pub yhot: i32,
    /// how long this frame shows (ms); 0 for a still cursor
    pub delay_ms: u32,
}

#[cfg(not(test))]
static ENABLED: AtomicBool = AtomicBool::new(false);
static APPEARANCE_DARK: AtomicBool = AtomicBool::new(true);
static BUSY: AtomicBool = AtomicBool::new(false);
static DIRTY: AtomicBool = AtomicBool::new(false);
static LAST_FRAME: AtomicU64 = AtomicU64::new(u64::MAX);
static PIN: Mutex<Option<bool>> = Mutex::new(None);
static SHAPE: Mutex<Shape> = Mutex::new(Shape::Default);
static CACHE: Mutex<Option<HashMap<(String, u32, bool), Option<Arc<Vec<Sprite>>>>>> = Mutex::new(None);

/// What the client under the pointer asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// nothing asked: the default arrow
    Default,
    /// a named shape (CSS name: `text`, `pointer`, `ew-resize`, ...)
    Named(String),
    /// the client hid the pointer
    Hidden,
    /// Client bitmap; its hot spot is in surface coordinates, pixels at `buffer_scale`.
    Surface(Arc<Sprite>, u32),
}

/// Draw the themed pointer (the compositor turns this on at start; off, only the vector arrow is drawn).
pub fn set_enabled(on: bool) {
    #[cfg(test)]
    T_ENABLED.with(|c| c.set(on));
    #[cfg(not(test))]
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    #[cfg(test)]
    return T_ENABLED.with(|c| c.get());
    #[cfg(not(test))]
    ENABLED.load(Ordering::Relaxed)
}

// In tests the switch is per thread, so a test that turns the themed pointer on never changes what a vector-arrow test sees.
#[cfg(test)]
thread_local! {
    static T_ENABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The appearance the desktop wears (dark or light), which picks the pointer variant unless the theme name pins one.
pub fn set_appearance_dark(dark: bool) -> bool {
    let changed = APPEARANCE_DARK.swap(dark, Ordering::Relaxed) != dark;
    if changed {
        DIRTY.store(true, Ordering::Relaxed);
    }
    changed
}

/// The cursor theme name from desktop.json: `Sankasi` / `Sankasi-Dark` pin the variant; every other name (the old
/// `sankasi-light` / `sankasi-dark`, `default`, empty) means "follow the appearance". True when that changed the variant in force.
pub fn set_theme_name(name: &str) -> bool {
    let pin = match name.trim().to_ascii_lowercase().as_str() {
        "sankasi" => Some(false),
        "sankasi-dark" => Some(true),
        _ => None,
    };
    let mut g = PIN.lock().unwrap_or_else(|e| e.into_inner());
    let was = *g;
    *g = pin;
    was != pin
}

/// Whether the dark-appearance (white) pointer is drawn.
pub fn dark_variant() -> bool {
    (*PIN.lock().unwrap_or_else(|e| e.into_inner())).unwrap_or_else(|| APPEARANCE_DARK.load(Ordering::Relaxed))
}

/// The theme name the pointer is drawn from.
pub fn variant_name() -> &'static str {
    if dark_variant() {
        "Sankasi-Dark"
    } else {
        "Sankasi"
    }
}

/// The startup feedback is on (OR14): the pointer shows `progress`.
pub fn set_busy(busy: bool) {
    BUSY.store(busy, Ordering::Relaxed);
}

/// Whether the startup feedback is on, as the CPU frame (which has no `busy` argument) needs it.
pub fn busy_now() -> bool {
    BUSY.load(Ordering::Relaxed)
}

/// What the client under the pointer asked for. A change asks for a redraw (`take_dirty`).
pub fn set_client_shape(shape: Shape) {
    let mut g = SHAPE.lock().unwrap_or_else(|e| e.into_inner());
    if *g != shape {
        *g = shape;
        DIRTY.store(true, Ordering::Relaxed);
    }
}

/// BL9953 (owner: "resize cursors flicker/missing and edge grabs unreliable"): the shape the compositor draws over a
/// window's resize rim (the edge or corner's double arrow), set by the input handler on every pointer motion. It wins
/// over the client's named shape — the rim is outside the client's surface, so whatever the app asked for is not what
/// is under the pointer — and never over a hidden or bitmap pointer. A change asks for a redraw.
static RIM: Mutex<Option<&'static str>> = Mutex::new(None);

pub fn set_rim_shape(name: Option<&'static str>) {
    let mut g = RIM.lock().unwrap_or_else(|e| e.into_inner());
    if g.as_deref() != name {
        *g = name;
        DIRTY.store(true, Ordering::Relaxed);
    }
}

pub fn rim_shape() -> Option<&'static str> {
    *RIM.lock().unwrap_or_else(|e| e.into_inner())
}

/// True once after the shape, variant or size changed behind the compositor's back.
pub fn take_dirty() -> bool {
    DIRTY.swap(false, Ordering::Relaxed)
}

/// The XCursor name drawn now: `progress` while an app starts, else (BL9953) the compositor's rim shape over a window's
/// resize rim, else the client's shape, else `default`.
pub fn current_name(busy: bool) -> String {
    if busy {
        return "progress".into();
    }
    let shape = SHAPE.lock().unwrap_or_else(|e| e.into_inner());
    if !matches!(&*shape, Shape::Surface(..) | Shape::Hidden) {
        if let Some(rim) = rim_shape() {
            return rim.to_string();
        }
    }
    match &*shape {
        Shape::Named(n) => n.clone(),
        _ => "default".into(),
    }
}

/// The client hid the pointer.
pub fn hidden() -> bool {
    matches!(&*SHAPE.lock().unwrap_or_else(|e| e.into_inner()), Shape::Hidden)
}

fn clock_ms() -> u64 {
    static T0: OnceLock<Instant> = OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// The physical pointer size: `size` logical pixels at scale `k`.
pub fn want_px(size: u32, k: f32) -> u32 {
    ((size as f32 * k).round() as u32).max(1)
}

/// BGRA premultiplied frame of the theme -> an RGBA premultiplied sprite of exactly `want` px (bilinear when the theme's
/// nearest nominal size is not `want`), hot spot scaled with it.
fn to_sprite(img: &CursorImage, want: u32) -> Sprite {
    let mut rgba = Vec::with_capacity(img.argb.len());
    for p in img.argb.chunks_exact(4) {
        rgba.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
    }
    if img.width == want && img.height == want {
        return Sprite { rgba, w: img.width, h: img.height, xhot: img.xhot as i32, yhot: img.yhot as i32, delay_ms: img.delay_ms };
    }
    let f = want as f32 / img.width.max(1) as f32;
    let (nw, nh) = (want.max(1), ((img.height as f32 * f).round() as u32).max(1));
    let (Some(src), Some(mut dst)) = (
        tiny_skia::Pixmap::from_vec(rgba.clone(), tiny_skia::IntSize::from_wh(img.width, img.height).unwrap_or(tiny_skia::IntSize::from_wh(1, 1).unwrap())),
        tiny_skia::Pixmap::new(nw, nh),
    ) else {
        return Sprite { rgba, w: img.width, h: img.height, xhot: img.xhot as i32, yhot: img.yhot as i32, delay_ms: img.delay_ms };
    };
    let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
    dst.draw_pixmap(0, 0, src.as_ref(), &paint, tiny_skia::Transform::from_scale(f, f), None);
    Sprite {
        rgba: dst.take(),
        w: nw,
        h: nh,
        xhot: (img.xhot as f32 * f).round() as i32,
        yhot: (img.yhot as f32 * f).round() as i32,
        delay_ms: img.delay_ms,
    }
}

/// All frames of cursor `name` for the variant and pixel size (cached). None when the theme has no such cursor.
fn frames(name: &str, want: u32, dark: bool) -> Option<Arc<Vec<Sprite>>> {
    let key = (name.to_string(), want, dark);
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = g.get_or_insert_with(HashMap::new);
    if let Some(v) = cache.get(&key) {
        return v.clone();
    }
    let v = cursor_theme::load(name, want, 1, dark)
        .map(|f| Arc::new(f.iter().map(|i| to_sprite(i, want)).collect::<Vec<_>>()));
    if cache.len() > 256 {
        cache.clear();
    }
    cache.insert(key, v.clone());
    v
}

/// True when the Sankasi XCursor theme is not installed where the loader looks (`/usr/share/icons`, `XDG_DATA_HOME`, the repo's
/// `design/icon-theme` in a debug build): the tests that draw the pointer say so and skip instead of failing for a missing asset.
pub fn theme_missing() -> bool {
    cursor_theme::load("default", 24, 1, false).is_none()
}

/// Which frame of an animation shows `t_ms` after the start (a still cursor is frame 0).
pub fn frame_at(delays: &[u32], t_ms: u64) -> usize {
    let total: u64 = delays.iter().map(|&d| d as u64).sum();
    if delays.len() < 2 || total == 0 {
        return 0;
    }
    let mut t = t_ms % total;
    for (i, &d) in delays.iter().enumerate() {
        if t < d as u64 {
            return i;
        }
        t -= d as u64;
    }
    delays.len() - 1
}

/// The sprite to draw now for pointer size `size` at scale `k`, with the shape's fallback to the default arrow; None when
/// the themed pointer is off, hidden by the client, or the theme has neither.
pub fn current_sprite(size: u32, k: f32, busy: bool) -> Option<Arc<Sprite>> {
    if !enabled() || hidden() {
        return None;
    }
    // A client's bitmap already reflects its requested size. Only convert buffer
    // pixels to output pixels; Settings size is for compositor-owned shapes.
    if let Shape::Surface(src, buffer_scale) = &*SHAPE.lock().unwrap_or_else(|e| e.into_inner()) {
        let f = k / (*buffer_scale).max(1) as f32;
        let w = (src.w as f32 * f).round().max(1.0) as u32;
        let h = (src.h as f32 * f).round().max(1.0) as u32;
        let mut rgba = src.rgba.clone();
        if (w, h) != (src.w, src.h) {
            let image = tiny_skia::Pixmap::from_vec(rgba, tiny_skia::IntSize::from_wh(src.w, src.h)?)?;
            let mut dst = tiny_skia::Pixmap::new(w, h)?;
            dst.draw_pixmap(0, 0, image.as_ref(), &tiny_skia::PixmapPaint {
                quality: tiny_skia::FilterQuality::Bilinear, ..Default::default()
            }, tiny_skia::Transform::from_scale(w as f32 / src.w as f32, h as f32 / src.h as f32), None);
            rgba = dst.take();
        }
        return Some(Arc::new(Sprite {
            rgba, w, h, xhot: (src.xhot as f32 * k).round() as i32,
            yhot: (src.yhot as f32 * k).round() as i32, delay_ms: 0,
        }));
    }
    let want = want_px(size, k);
    let dark = dark_variant();
    let name = current_name(busy);
    let all = frames(&name, want, dark).or_else(|| frames("default", want, dark))?;
    let delays: Vec<u32> = all.iter().map(|s| s.delay_ms).collect();
    let i = frame_at(&delays, clock_ms());
    Some(Arc::new(all[i].clone()))
}

/// Whether the pointer shown now is animated, and when its next frame is due (ms from now); None for a still pointer.
pub fn next_frame_in(size: u32, k: f32, busy: bool) -> Option<u64> {
    if !enabled() || hidden() || matches!(&*SHAPE.lock().unwrap_or_else(|e| e.into_inner()), Shape::Surface(..)) {
        return None;
    }
    let all = frames(&current_name(busy), want_px(size, k), dark_variant())?;
    let delays: Vec<u32> = all.iter().map(|s| s.delay_ms).collect();
    let total: u64 = delays.iter().map(|&d| d as u64).sum();
    if delays.len() < 2 || total == 0 {
        return None;
    }
    let t = clock_ms() % total;
    let mut acc = 0u64;
    for &d in &delays {
        acc += d as u64;
        if t < acc {
            return Some(acc - t);
        }
    }
    Some(1)
}

/// True when the animated pointer is on another frame than at the last call (the compositor then redraws it).
pub fn frame_changed(size: u32, k: f32, busy: bool) -> bool {
    if next_frame_in(size, k, busy).is_none() {
        LAST_FRAME.store(u64::MAX, Ordering::Relaxed);
        return false;
    }
    let all = match frames(&current_name(busy), want_px(size, k), dark_variant()) {
        Some(a) => a,
        None => return false,
    };
    let delays: Vec<u32> = all.iter().map(|s| s.delay_ms).collect();
    let i = frame_at(&delays, clock_ms()) as u64;
    LAST_FRAME.swap(i, Ordering::Relaxed) != i
}

/// The pointer's image for the tip at physical (x, y) at scale `k`: top-left corner, premultiplied RGBA, size. The tip
/// (the hot spot) lands exactly on (x, y).
pub fn image_at(x: f64, y: f64, k: f32, size: u32, busy: bool) -> Option<((i32, i32), Vec<u8>, u32, u32)> {
    let s = current_sprite(size, k, busy)?;
    let at = (x.floor() as i32 - s.xhot, y.floor() as i32 - s.yhot);
    Some((at, s.rgba.clone(), s.w, s.h))
}

/// The box the pointer may touch (physical, may be partly outside the frame), for damage: None when not themed.
pub fn box_at(x: f64, y: f64, k: f32, size: u32, busy: bool) -> Option<(i32, i32, u32, u32)> {
    let s = current_sprite(size, k, busy)?;
    Some((x.floor() as i32 - s.xhot, y.floor() as i32 - s.yhot, s.w, s.h))
}

/// Blit premultiplied RGBA `src` (w x h) with its top-left at `at` over the premultiplied RGBA frame `dst` (fw x fh).
pub fn blit_over(dst: &mut [u8], fw: u32, fh: u32, at: (i32, i32), src: &[u8], w: u32, h: u32) {
    for sy in 0..h as i32 {
        let dy = at.1 + sy;
        if dy < 0 || dy >= fh as i32 {
            continue;
        }
        for sx in 0..w as i32 {
            let dx = at.0 + sx;
            if dx < 0 || dx >= fw as i32 {
                continue;
            }
            let so = ((sy as u32 * w + sx as u32) * 4) as usize;
            let a = src[so + 3] as u32;
            if a == 0 {
                continue;
            }
            let d = ((dy as u32 * fw + dx as u32) * 4) as usize;
            for c in 0..3 {
                dst[d + c] = (src[so + c] as u32 + dst[d + c] as u32 * (255 - a) / 255).min(255) as u8;
            }
            dst[d + 3] = (a + dst[d + 3] as u32 * (255 - a) / 255).min(255) as u8;
        }
    }
}

/// Forget cached sprites (a theme file changed).
pub fn clear_cache() {
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
pub(crate) fn test_guard() -> std::sync::MutexGuard<'static, ()> {
    static G: Mutex<()> = Mutex::new(());
    G.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
pub(crate) fn reset_for_test() {
    set_enabled(false);
    set_appearance_dark(true);
    set_theme_name("");
    set_busy(false);
    set_client_shape(Shape::Default);
    set_rim_shape(None);
    take_dirty();
    clear_cache();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Skip, saying why, when the cursor theme is not installed on this machine.
    macro_rules! skip_without_theme {
        () => {
            if crate::seat::themed::theme_missing() {
                eprintln!("skipped: the Sankasi cursor theme is not installed here (its cursors/ come from tools/icons/gen_cursors.py or the deb)");
                return;
            }
        };
    }

    fn on() -> std::sync::MutexGuard<'static, ()> {
        let g = test_guard();
        reset_for_test();
        set_enabled(true);
        g
    }

    #[test]
    fn old_names_follow_the_appearance_and_sankasi_names_pin_the_variant() {
        let _g = on();
        for old in ["ciyora-light", "ciyora-dark", "default", ""] {
            set_theme_name(old);
            set_appearance_dark(false);
            assert_eq!(variant_name(), "Sankasi", "{old} on a light desktop");
            set_appearance_dark(true);
            assert_eq!(variant_name(), "Sankasi-Dark", "{old} on a dark desktop");
        }
        set_theme_name("Sankasi");
        assert_eq!(variant_name(), "Sankasi", "pinned light even on a dark desktop");
        set_theme_name("sankasi-dark");
        set_appearance_dark(false);
        assert_eq!(variant_name(), "Sankasi-Dark", "pinned dark even on a light desktop");
        assert!(set_theme_name("ciyora-light"), "unpinning is a change");
        assert!(!set_theme_name("ciyora-dark"), "the two old names are the same thing");
    }

    #[test]
    fn an_appearance_change_asks_for_a_redraw() {
        let _g = on();
        set_appearance_dark(true);
        take_dirty();
        assert!(set_appearance_dark(false));
        assert!(take_dirty());
        assert!(!take_dirty(), "once");
        assert!(!set_appearance_dark(false));
        assert!(!take_dirty());
    }

    #[test]
    fn the_shape_is_busy_then_the_clients_then_the_default() {
        let _g = on();
        assert_eq!(current_name(false), "default");
        set_client_shape(Shape::Named("text".into()));
        assert!(take_dirty());
        assert_eq!(current_name(false), "text");
        assert_eq!(current_name(true), "progress", "startup feedback wins");
        set_client_shape(Shape::Hidden);
        assert!(hidden());
        assert!(current_sprite(24, 1.0, false).is_none(), "a hidden pointer draws nothing");
        set_client_shape(Shape::Default);
        assert!(!hidden());
    }

    /// BL9953: the compositor's rim shape (the resize double arrow over a window's rim) wins over the client's named
    /// shape, and never over a hidden or bitmap pointer.
    #[test]
    fn the_rim_shape_wins_over_the_clients_named_shape() {
        let _g = on();
        set_client_shape(Shape::Named("text".into()));
        set_rim_shape(Some("ew-resize"));
        assert!(take_dirty());
        assert_eq!(current_name(false), "ew-resize");
        assert!(!take_dirty(), "setting the same shape again is not a change");
        set_rim_shape(Some("ew-resize"));
        assert!(!take_dirty());
        set_rim_shape(None);
        assert!(take_dirty());
        assert_eq!(current_name(false), "text", "back to the client's shape");
        set_client_shape(Shape::Hidden);
        set_rim_shape(Some("ns-resize"));
        assert_eq!(current_name(false), "default", "a hidden pointer is not drawn over by the rim");
        set_rim_shape(None);
        set_client_shape(Shape::Default);
    }

    #[test]
    fn frames_follow_the_delays() {
        assert_eq!(frame_at(&[80, 80, 80], 0), 0);
        assert_eq!(frame_at(&[80, 80, 80], 79), 0);
        assert_eq!(frame_at(&[80, 80, 80], 80), 1);
        assert_eq!(frame_at(&[80, 80, 80], 241), 0, "loops");
        assert_eq!(frame_at(&[0], 500), 0, "a still pointer");
        assert_eq!(frame_at(&[], 5), 0);
    }

    #[test]
    fn the_pointer_is_24_or_48_logical_px_and_doubles_at_scale_2() {
        skip_without_theme!();
        let _g = on();
        for (size, k, want) in [(24u32, 1.0f32, 24u32), (48, 1.0, 48), (24, 2.0, 48), (48, 2.0, 96), (32, 1.0, 32)] {
            let s = current_sprite(size, k, false).unwrap_or_else(|| panic!("{size} at {k}"));
            assert_eq!((s.w, s.h), (want, want), "{size} logical at scale {k}");
        }
    }

    #[test]
    fn a_fractional_scale_gets_an_exact_size_with_the_hot_spot_scaled() {
        skip_without_theme!();
        let _g = on();
        let s = current_sprite(24, 1.25, false).unwrap();
        assert_eq!((s.w, s.h), (30, 30));
        let a = current_sprite(24, 1.0, false).unwrap();
        assert!((s.xhot as f32 - a.xhot as f32 * 1.25).abs() <= 1.0 && (s.yhot as f32 - a.yhot as f32 * 1.25).abs() <= 1.0);
        assert!(s.rgba.chunks_exact(4).any(|p| p[3] > 200), "not blank");
    }

    #[test]
    fn the_tip_lands_on_the_point_whatever_the_size() {
        skip_without_theme!();
        let _g = on();
        for (size, k) in [(24u32, 1.0f32), (48, 1.0), (24, 2.0), (32, 1.5)] {
            let (at, _, _, _) = image_at(100.0, 80.0, k, size, false).unwrap();
            let s = current_sprite(size, k, false).unwrap();
            assert_eq!((at.0 + s.xhot, at.1 + s.yhot), (100, 80), "{size}@{k}");
            assert!(s.xhot <= (size as f32 * k / 2.0) as i32, "the arrow's tip is near its top-left corner");
        }
    }

    fn body_brightness(dark: bool) -> u32 {
        set_appearance_dark(dark);
        let s = current_sprite(96, 1.0, false).unwrap();
        // the arrow body: opaque pixels, averaged (premultiplied alpha is 255 there)
        let (mut sum, mut n) = (0u32, 0u32);
        for p in s.rgba.chunks_exact(4).filter(|p| p[3] == 255) {
            sum += (p[0] as u32 + p[1] as u32 + p[2] as u32) / 3;
            n += 1;
        }
        assert!(n > 100);
        sum / n
    }

    #[test]
    fn the_variant_for_a_dark_desktop_is_the_lighter_pointer() {
        skip_without_theme!();
        let _g = on();
        let (light_desktop, dark_desktop) = (body_brightness(false), body_brightness(true));
        assert!(dark_desktop > light_desktop + 40, "dark desktop {dark_desktop} vs light desktop {light_desktop}");
    }

    #[test]
    fn busy_and_wait_pointers_animate_and_the_arrow_does_not() {
        skip_without_theme!();
        let _g = on();
        assert!(next_frame_in(24, 1.0, true).is_some(), "progress animates");
        assert!(next_frame_in(24, 1.0, false).is_none(), "the arrow is still");
        set_client_shape(Shape::Named("wait".into()));
        let due = next_frame_in(32, 1.0, false).unwrap();
        assert!((1..=80).contains(&due), "next frame due in {due} ms");
        let all = frames("wait", 32, true).unwrap();
        assert_eq!(all.len(), 12);
        assert_ne!(all[0].rgba, all[3].rgba, "the frames differ");
    }

    #[test]
    fn a_shape_the_theme_lacks_falls_back_to_the_arrow() {
        skip_without_theme!();
        let _g = on();
        set_client_shape(Shape::Named("no-such-shape".into()));
        let s = current_sprite(24, 1.0, false).unwrap();
        let arrow = frames("default", 24, true).unwrap();
        assert_eq!(s.rgba, arrow[0].rgba);
    }

    #[test]
    fn off_means_no_sprite() {
        let _g = on();
        set_enabled(false);
        assert!(current_sprite(24, 1.0, false).is_none());
        assert!(image_at(1.0, 1.0, 1.0, 24, false).is_none());
    }

    // ---- BL2203: cursor HiDPI at fractional and 2× scales ---------------------------

    /// BL2203: the cursor image comes from the matching physical size at
    /// scale 1, 1.5 and 2 — the sprite dimensions equal
    /// `want_px(logical_size, scale)` for each scale.
    #[test]
    fn bl2203_cursor_image_matches_physical_size_at_scales_1_1_5_2() {
        skip_without_theme!();
        let _g = on();
        let logical_size = 24u32;
        for &(scale, expected_px) in &[(1.0f32, 24u32), (1.5, 36), (2.0, 48)] {
            let s = current_sprite(logical_size, scale, false)
                .unwrap_or_else(|| panic!("BL2203: no sprite at scale {scale}"));
            assert_eq!(
                (s.w, s.h),
                (expected_px, expected_px),
                "BL2203: cursor at scale {scale} must be {expected_px}px, got {}x{}",
                s.w,
                s.h
            );
            // The sprite must contain rendered content (not blank).
            let opaque = s.rgba.chunks_exact(4).filter(|p| p[3] > 128).count();
            assert!(
                opaque > 10,
                "BL2203: cursor at scale {scale} has only {opaque} opaque pixels"
            );
        }
    }

    /// BL2203: hotspots stay on the same logical pixel across scales —
    /// the hotspot in logical coordinates (xhot / scale, yhot / scale) is
    /// constant regardless of output scale.
    #[test]
    fn bl2203_hotspots_stay_on_same_logical_pixel_across_scales() {
        skip_without_theme!();
        let _g = on();
        let logical_size = 24u32;
        let s1 = current_sprite(logical_size, 1.0, false).unwrap();
        let logical_xhot = s1.xhot as f32;
        let logical_yhot = s1.yhot as f32;

        for &scale in &[1.5f32, 2.0] {
            let s = current_sprite(logical_size, scale, false)
                .unwrap_or_else(|| panic!("BL2203: no sprite at scale {scale}"));
            let got_xhot_logical = s.xhot as f32 / scale;
            let got_yhot_logical = s.yhot as f32 / scale;
            assert!(
                (got_xhot_logical - logical_xhot).abs() <= 1.0,
                "BL2203: xhot logical at scale {scale}: {got_xhot_logical} != {logical_xhot}"
            );
            assert!(
                (got_yhot_logical - logical_yhot).abs() <= 1.0,
                "BL2203: yhot logical at scale {scale}: {got_yhot_logical} != {logical_yhot}"
            );
        }
    }

    /// BL2203: a cursor crossing outputs of different scales switches size
    /// without a visible jump in position — `image_at` places the hotspot
    /// on the given physical coordinate at every scale, and converting
    /// back to logical yields the same logical position regardless of
    /// scale, proving no visible jump when the output scale changes.
    #[test]
    fn bl2203_cross_output_scale_switch_has_no_visible_position_jump() {
        skip_without_theme!();
        let _g = on();
        let logical_size = 24u32;
        // A fixed logical position the pointer sits at.
        let (log_x, log_y) = (200.0f64, 150.0f64);

        // At each scale, convert the logical position to physical, call
        // image_at with that physical position, and verify the hotspot
        // maps back to the same logical position.
        let mut logical_tips: Vec<(f32, f64)> = Vec::new();
        for &scale in &[1.0f32, 1.5, 2.0] {
            // Logical → physical.
            let phys_x = log_x * scale as f64;
            let phys_y = log_y * scale as f64;

            let (at, _, w, h) = image_at(phys_x, phys_y, scale, logical_size, false)
                .unwrap_or_else(|| panic!("BL2203: no image_at at scale {scale}"));
            let s = current_sprite(logical_size, scale, false).unwrap();

            // Tip in physical pixels = at + hotspot.
            let tip_phys_x = at.0 + s.xhot;
            let tip_phys_y = at.1 + s.yhot;

            // Physical → logical: must recover the original logical position.
            let tip_log_x = tip_phys_x as f64 / scale as f64;
            let tip_log_y = tip_phys_y as f64 / scale as f64;
            logical_tips.push((scale, tip_log_x));

            assert!(
                (tip_log_x - log_x).abs() < 1.0 && (tip_log_y - log_y).abs() < 1.0,
                "BL2203: tip at scale {scale} landed at logical ({tip_log_x}, {tip_log_y}), expected ({log_x}, {log_y})"
            );

            // Sprite dimensions must match the scale.
            let expected_px = want_px(logical_size, scale);
            assert_eq!(
                w, expected_px,
                "BL2203: sprite width at scale {scale} must be {expected_px}"
            );
            assert_eq!(
                h, expected_px,
                "BL2203: sprite height at scale {scale} must be {expected_px}"
            );
        }

        // All logical tips must agree (no jump when scale changes).
        let first_tip = logical_tips[0].1;
        for &(scale, tip) in &logical_tips[1..] {
            assert!(
                (tip - first_tip).abs() < 1.0,
                "BL2203: logical tip jumped from {first_tip} to {tip} between scales"
            );
        }
    }

    /// BL2203: `want_px` produces correct physical sizes for fractional
    /// and integer scales, including edge cases.
    #[test]
    fn bl2203_want_px_produces_correct_physical_sizes() {
        assert_eq!(want_px(24, 1.0), 24);
        assert_eq!(want_px(24, 1.5), 36);
        assert_eq!(want_px(24, 2.0), 48);
        assert_eq!(want_px(32, 1.5), 48);
        assert_eq!(want_px(48, 2.0), 96);
        // Minimum 1px even at tiny scale.
        assert_eq!(want_px(1, 0.1), 1);
    }

    #[test]
    fn blit_over_composites_premultiplied_and_clips() {
        let mut dst = vec![0, 0, 100, 255, 0, 0, 100, 255, 0, 0, 100, 255, 0, 0, 100, 255]; // 2x2 blue
        let src = vec![255, 255, 255, 255, 0, 0, 0, 128]; // 2x1: opaque white, half black
        blit_over(&mut dst, 2, 2, (0, 0), &src, 2, 1);
        assert_eq!(&dst[0..4], &[255, 255, 255, 255]);
        assert_eq!(dst[4 + 2], 49, "half transparent black halves the blue");
        assert_eq!(&dst[8..12], &[0, 0, 100, 255], "the row below is untouched");
        blit_over(&mut dst, 2, 2, (-5, -5), &src, 2, 1); // wholly outside: no panic
        blit_over(&mut dst, 2, 2, (1, 1), &src, 2, 1); // partly outside
    }
}

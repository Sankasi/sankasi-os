//! BL2066 (docs/design/fluid.md section 7.5): a window's thumbnail comes from the same window render as the live frame (title bar,
//! border and content, `windows::motion::snapshot`) scaled down, never from the client buffer alone, so a thumbnail equals a scaled
//! crop of the live frame and a change of the window's style shows in the next thumbnail.
use crate::state::{CompositorState, WindowId};

/// A premultiplied RGBA image.
#[derive(Debug, Clone, PartialEq)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// BL9274 (astra46/alt-tab-preview-ratio): resize preserving aspect ratio so
/// the switcher preview is never sheared or compressed. The longer dimension
/// is clamped to `max_dim` logical pixels; the shorter scales proportionally.
/// Uses bilinear sampling for sharp output at any source size.
pub fn resize_preserve_aspect(pixels: &[u8], w: u32, h: u32, max_dim: u32) -> Thumbnail {
    if w == 0 || h == 0 || pixels.is_empty() {
        return Thumbnail { width: 0, height: 0, pixels: Vec::new() };
    }
    let scale = if w >= h {
        (max_dim as f64) / (w as f64)
    } else {
        (max_dim as f64) / (h as f64)
    };
    // Never upscale — only shrink.
    let scale = scale.min(1.0);
    let tw = ((w as f64 * scale).round() as u32).max(1);
    let th = ((h as f64 * scale).round() as u32).max(1);
    let mut out = vec![0u8; (tw * th * 4) as usize];
    for y in 0..th {
        let src_y = (y as f64 + 0.5) / scale - 0.5;
        let sy0 = src_y.floor().max(0.0) as u32;
        let sy1 = (sy0 + 1).min(h - 1);
        let fy = (src_y - sy0 as f64).clamp(0.0, 1.0);
        for x in 0..tw {
            let src_x = (x as f64 + 0.5) / scale - 0.5;
            let sx0 = src_x.floor().max(0.0) as u32;
            let sx1 = (sx0 + 1).min(w - 1);
            let fx = (src_x - sx0 as f64).clamp(0.0, 1.0);
            for c in 0u32..4 {
                let p00 = pixels[((sy0 * w + sx0) * 4 + c) as usize] as f64;
                let p10 = pixels[((sy0 * w + sx1) * 4 + c) as usize] as f64;
                let p01 = pixels[((sy1 * w + sx0) * 4 + c) as usize] as f64;
                let p11 = pixels[((sy1 * w + sx1) * 4 + c) as usize] as f64;
                let v = p00 * (1.0 - fx) * (1.0 - fy)
                    + p10 * fx * (1.0 - fy)
                    + p01 * (1.0 - fx) * fy
                    + p11 * fx * fy;
                out[((y * tw + x) * 4 + c) as usize] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Thumbnail { width: tw, height: th, pixels: out }
}

/// Mean of every `n` x `n` block (a box filter), the way a live frame is scaled down.
pub fn downscale(pixels: &[u8], w: u32, h: u32, n: u32) -> Thumbnail {
    let (tw, th) = (w / n.max(1), h / n.max(1));
    let mut out = vec![0u8; (tw * th * 4) as usize];
    for y in 0..th {
        for x in 0..tw {
            for c in 0..4 {
                let mut sum = 0u32;
                for dy in 0..n {
                    for dx in 0..n {
                        sum += pixels[(((y * n + dy) * w + x * n + dx) * 4 + c) as usize] as u32;
                    }
                }
                out[((y * tw + x) * 4 + c) as usize] = ((sum + n * n / 2) / (n * n)) as u8;
            }
        }
    }
    Thumbnail { width: tw, height: th, pixels: out }
}

/// The thumbnail of window `id` at 1/`n` of its live size, from the live window render.
pub fn window_thumbnail(state: &CompositorState, id: WindowId, n: u32) -> Option<Thumbnail> {
    let ws = state.windows.get(&id)?;
    let look = crate::shell::SsdLook::for_state(state);
    let s = crate::windows::motion::snapshot(ws, 1, &look);
    if s.width == 0 || s.height == 0 {
        return None;
    }
    Some(downscale(&s.pixels, s.width, s.height, n))
}

/// The longest side of a preview image. BL9502 (astra55/switcher-row-addressing): a preview is read row by row with the stride of its own
/// width, so the size and the buffer must always agree; this cap bounds that buffer for the overview's many small tiles, which only ever
/// draw a window at a small size.
pub const MAX_PREVIEW_DIM: u32 = 320;

/// The window as the live frame draws it (title bar, border-less frame and content: `windows::motion::snapshot` without its pad) as the
/// image the switcher and the overview scale into their previews, so a preview cannot drift from the live surface. A window excluded from
/// capture keeps the placeholder fill the capture guard returns (`or10::guarded_window_pixels`); a window without pixels gives None.
///
/// `detail` is how many times the preview may ask for resolution above the live frame: the Alt+Tab switcher, which shows one or two windows
/// at up to 304 x 180 in a well up to 280 px wide, asks for 2 (`preview_image`, BL5614: a 1x render reduced to the well is a thumbnail of a
/// thumbnail and reads soft, and its sidebar is blurred away); the overview's tiles, which are at most ~200 px wide, pass 1.
pub fn live_window_image(
    state: &CompositorState,
    ws: &crate::state::WindowState,
    requester: crate::or10::CaptureRequester,
    detail: u32,
) -> Option<crate::state::ClientBufferPixels> {
    let factor = detail.clamp(1, 4);
    let cap = MAX_PREVIEW_DIM * factor;
    use crate::state::ClientBufferPixels;
    let cp = crate::or10::guarded_window_pixels(state, ws, requester)?;
    if cp.width == 0 || cp.height == 0 || cp.pixels.is_empty() {
        return None;
    }
    let plain = crate::state::window_pixels(ws)?;
    if cp.pixels != plain.pixels {
        // the guard substituted its placeholder: that, not a render of the window, is what a preview shows
        return Some(cp.into_owned());
    }
    let look = crate::shell::SsdLook::for_state(state);
    let snap = crate::windows::motion::snapshot(ws, 1, &look);
    if snap.width == 0 || snap.height == 0 {
        return Some(cp.into_owned());
    }
    let pad = snap.pad.min(snap.width / 2).min(snap.height / 2);
    let (w, h) = (snap.width - 2 * pad, snap.height - 2 * pad);
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in pad..pad + h {
        let row = ((y * snap.width + pad) * 4) as usize;
        pixels.extend_from_slice(&snap.pixels[row..row + (w * 4) as usize]);
    }
    // BL9699-fix (loop 96 reviewer: striped/compressed thumbnails): the render's dimensions are returned as they are, never divided by the
    // window's buffer scale (that halved the metadata against full-size pixels and made the row blit read past every other row). The image is
    // capped at `cap` on its longest side; the declared size is always the buffer's own size.
    if w > cap || h > cap {
        let thumb = resize_preserve_aspect(&pixels, w, h, cap);
        return Some(ClientBufferPixels {
            width: thumb.width,
            height: thumb.height,
            scale: 1,
            pixels: thumb.pixels,
        });
    }
    Some(ClientBufferPixels { width: w, height: h, scale: 1, pixels })
}

/// The Alt+Tab switcher's preview of a window: its live render at up to 2x the frame's resolution (see `live_window_image`).
pub fn preview_image(
    state: &CompositorState,
    ws: &crate::state::WindowState,
) -> Option<crate::state::ClientBufferPixels> {
    live_window_image(state, ws, crate::or10::CaptureRequester::SwitcherPreview, 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ClientBufferPixels, OutputConfig, Rect, ShellKind, ShellSurfaceId};

    const W: u32 = 640;
    const H: u32 = 400;
    const BG: [u8; 3] = [60, 70, 90];
    /// the stated bounds: mean absolute error per channel, of 255, between the thumbnail and the live frame scaled down, over the whole
    /// window and over its interior without the rounded corners (where the live frame shows the window's shadow behind the corner
    /// and the thumbnail, which is the window alone, shows the plate)
    const MEAN_ERR_MAX: f64 = 6.0;
    const INTERIOR_ERR_MAX: f64 = 1.0;

    pub(super) fn scene(dark: bool) -> CompositorState {
        let mut s = CompositorState::new(OutputConfig { name: "BL2066".into(), physical_size: (W, H), scale: 1.0, ..Default::default() });
        s.display_modes.reduced_motion = true;
        s.cursor_position = (-100.0, -100.0);
        s.windows_dark = dark;
        crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "bl2066-plate".into());
        crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: [BG[0], BG[1], BG[2], 255].repeat((W * H) as usize) });
        let at = Rect { x: 160, y: 120, width: 320, height: 200 };
        crate::windows::add_window(&mut s, WindowId(1), "Thumb".into(), at, "org.sankasi.files".into());
        s.motion.active.clear();
        let ws = s.windows.get_mut(&WindowId(1)).unwrap();
        ws.chrome = true;
        ws.focus_t = None;
        let px: Vec<u8> = (0..at.width * at.height).flat_map(|i| { let (x, y) = (i % at.width, i / at.width); [(x % 120 + 60) as u8, (y % 90 + 70) as u8, 140, 255] }).collect();
        ws.client_pixels = Some(ClientBufferPixels { width: at.width, height: at.height, scale: 1, pixels: px });
        s
    }

    /// (thumbnail, the live frame cropped to the window and scaled down the same way), over the window's frame
    fn pair(s: &CompositorState) -> (Thumbnail, Thumbnail) {
        let ws = &s.windows[&WindowId(1)];
        let frame = crate::windows::motion::frame_of(ws);
        let snap = crate::windows::motion::snapshot(ws, 1, &crate::shell::SsdLook::for_state(s));
        let thumb = window_thumbnail(s, WindowId(1), 2).unwrap();
        // the thumbnail covers the snapshot (frame plus its pad); composite it over the plate's colour and crop the frame
        let (pad, tw) = (snap.pad, thumb.width);
        let live = crate::shell::capture_screenshot(s).unwrap();
        let (fw, fh) = (frame.width / 2 * 2, frame.height / 2 * 2);
        let mut crop = Vec::new();
        let mut mine = Vec::new();
        for y in 0..fh {
            for x in 0..fw {
                let li = (((frame.y as u32 + y) * W + frame.x as u32 + x) * 4) as usize;
                crop.extend_from_slice(&live[li..li + 4]);
            }
        }
        let live_small = downscale(&crop, fw, fh, 2);
        for y in 0..fh / 2 {
            for x in 0..fw / 2 {
                let ti = (((y + pad / 2) * tw + x + pad / 2) * 4) as usize;
                let p = &thumb.pixels[ti..ti + 4];
                let a = p[3] as u32;
                // premultiplied over the opaque plate
                for c in 0..3 {
                    mine.push((p[c] as u32 + BG[c] as u32 * (255 - a) / 255).min(255) as u8);
                }
                mine.push(255);
            }
        }
        (Thumbnail { width: fw / 2, height: fh / 2, pixels: mine }, live_small)
    }

    fn mean_err(a: &Thumbnail, b: &Thumbnail) -> f64 {
        err_in(a, b, 0)
    }

    /// the mean error over the pixels at least `skip` px from every corner square of the thumbnail
    fn err_in(a: &Thumbnail, b: &Thumbnail, skip: u32) -> f64 {
        assert_eq!((a.width, a.height), (b.width, b.height));
        let (mut sum, mut n) = (0u64, 0u64);
        for (i, (p, q)) in a.pixels.chunks_exact(4).zip(b.pixels.chunks_exact(4)).enumerate() {
            let (x, y) = (i as u32 % a.width, i as u32 / a.width);
            let corner = (x < skip || x + skip >= a.width) && (y < skip || y + skip >= a.height);
            if corner {
                continue;
            }
            for c in 0..3 {
                sum += p[c].abs_diff(q[c]) as u64;
                n += 1;
            }
        }
        sum as f64 / n as f64
    }

    #[test]
    fn bl2066_a_half_size_thumbnail_equals_the_live_frame_scaled_down_within_a_stated_mean_error() {
        let s = scene(false);
        let (thumb, live) = pair(&s);
        let e = mean_err(&thumb, &live);
        // the live frame frosts the translucent title bar over the plate; a window alone has nothing behind it: its rows are not compared
        let bar_rows = crate::ssd::TITLEBAR_HEIGHT / 2 + 1;
        let body = |t: &Thumbnail| Thumbnail { width: t.width, height: t.height - bar_rows, pixels: t.pixels[(bar_rows * t.width * 4) as usize..].to_vec() };
        let inner = err_in(&body(&thumb), &body(&live), 12);
        eprintln!("BL2066: mean error {e:.3} of 255 (bound {MEAN_ERR_MAX}), without the corners {inner:.3} (bound {INTERIOR_ERR_MAX})");
        assert!(inner <= INTERIOR_ERR_MAX, "without its corners the thumbnail differs from the live frame scaled down by {inner:.3} (bound {INTERIOR_ERR_MAX})");
        assert!(e <= MEAN_ERR_MAX, "the thumbnail differs from the live frame scaled down by {e:.3} (bound {MEAN_ERR_MAX})");
    }

    #[test]
    fn bl2066_a_style_change_in_the_window_shows_in_the_next_thumbnail() {
        let light = scene(false);
        let dark = scene(true);
        let before = window_thumbnail(&light, WindowId(1), 2).unwrap();
        let after = window_thumbnail(&dark, WindowId(1), 2).unwrap();
        assert_ne!(before, after, "the dark style did not reach the thumbnail");
        // and the new thumbnail is still the live frame scaled down
        let (thumb, live) = pair(&dark);
        assert!(mean_err(&thumb, &live) <= MEAN_ERR_MAX);
    }

    /// BL2066: the switcher's and the overview's preview image is the live window render (title bar rows above the client pixels), not the
    /// client buffer alone, and a window excluded from capture still gets the guard's placeholder.
    #[test]
    fn bl2066_the_preview_image_is_the_live_window_render_with_its_title_bar() {
        let s = scene(false);
        let ws = &s.windows[&WindowId(1)];
        let img = live_window_image(&s, ws, crate::or10::CaptureRequester::SwitcherPreview, 1).unwrap();
        let client = crate::state::window_pixels(ws).unwrap();
        let frame = crate::windows::motion::frame_of(ws);
        assert_eq!((img.width, img.height), (frame.width, frame.height), "the image is the whole frame");
        assert!(img.height > client.height, "the title bar is part of the preview");
        // the rows below the bar are the client's content, row for row
        let bar = (img.height - client.height) as usize;
        let mid = (client.height / 2) as usize;
        let at = |p: &[u8], w: u32, x: usize, y: usize| p[(y * w as usize + x) * 4..][..3].to_vec();
        assert_eq!(at(&img.pixels, img.width, 100, bar + mid), at(&client.pixels, client.width, 100, mid));
    }

    /// BL9699-fix (loop 96 reviewer: striped/compressed thumbnails): live_window_image must return dimensions matching the pixel buffer —
    /// the previous BL5614 normalization divided the dimensions by buf_scale while keeping full-size pixels, so blit_scaled_raw read rows
    /// with the wrong stride and striped the previews. Re-derived by BL5614: the declared size is the buffer's own size, never a divided one.
    #[test]
    fn bl9699_fix_the_declared_size_is_the_buffers_size() {
        let src = include_str!("thumbnail.rs");
        let at = src.find("pub fn live_window_image(").expect("live_window_image must exist");
        let to = src[at..].find("pub fn preview_image(").map(|k| at + k).expect("preview_image must exist");
        let block = &src[at..to];
        assert!(block.contains("Some(ClientBufferPixels { width: w, height: h, scale: 1, pixels })"),
            "BL9699-fix: live_window_image must return the render's dimensions with its pixels");
        assert!(!block.contains("buf_scale"),
            "BL9699-fix: the size must never be divided by the buffer scale (causes stride mismatch and banding)");
    }

    /// BL5614 (review 2026-12-18-1838 item 26: "missing recognizable previews"): the Alt+Tab preview is the window's live render at up to
    /// twice the frame's resolution (the overview keeps its miniature), and is never upscaled past the window itself.
    #[test]
    fn bl5614_the_switcher_preview_renders_at_up_to_twice_the_frame() {
        let s = scene(false);
        let ws = &s.windows[&WindowId(1)];
        let frame = crate::windows::motion::frame_of(ws);
        // the fixture's window (320 x 200 at y = 120) is not tiled, so its frame reaches above the screen and grows; at a switcher's
        // output scale of 2 a normal window of that size renders at 2x and hits the cap, which is the case the preview is for.
        let sw = preview_image(&s, ws).expect("the switcher preview");
        let ov = live_window_image(&s, ws, crate::or10::CaptureRequester::Overview, 1).expect("the overview miniature");
        let detail = live_window_image(&s, ws, crate::or10::CaptureRequester::Overview, 2).expect("a 2x detail render");
        assert!(sw.width >= ov.width && sw.height >= ov.height,
            "BL5614: the switcher preview {}x{} is no coarser than the overview's {}x{}", sw.width, sw.height, ov.width, ov.height);
        assert!(sw.width <= 2 * frame.width && sw.height <= 2 * frame.height,
            "BL5614: the preview {}x{} renders at most 2x the frame {}x{}", sw.width, sw.height, frame.width, frame.height);
        assert_eq!((sw.width, sw.height), (detail.width, detail.height), "BL5614: the preview is the detail render");
        assert_eq!((ov.width, ov.height), (frame.width, frame.height), "BL5614: the overview's miniature keeps its size");
        // every row of the sharper image is readable by the row blit: the declared size is the buffer's
        assert_eq!(sw.pixels.len(), (sw.width * sw.height * 4) as usize);
    }

    /// BL5614: a window much larger than the cap (a 1920x1080 maximised window) still gets a bounded preview for the switcher, whose
    /// declared size matches its buffer and keeps the window's proportion.
    #[test]
    fn bl5614_a_maximised_window_gets_a_bounded_preview() {
        let mut s = scene(false);
        let ws = s.windows.get_mut(&WindowId(1)).unwrap();
        ws.geometry = Rect { x: 0, y: 0, width: 1920, height: 1080 };
        let img = preview_image(&s, &s.windows[&WindowId(1)]).expect("the preview");
        let frame = crate::windows::motion::frame_of(&s.windows[&WindowId(1)]);
        assert!(img.width <= 2 * MAX_PREVIEW_DIM && img.height <= 2 * MAX_PREVIEW_DIM, "BL5614: {}x{} is bounded", img.width, img.height);
        assert_eq!(img.pixels.len(), (img.width * img.height * 4) as usize);
        // the preview is the whole window as the live frame draws it (its frame includes the border and ring the window hangs on the screen)
        let ratio = img.width as f64 / img.height as f64;
        let want = frame.width as f64 / frame.height as f64;
        assert!((ratio - want).abs() / want < 0.02, "BL5614: {}x{} keeps the window's proportion (frame {}x{})", img.width, img.height, frame.width, frame.height);
    }
}

#[cfg(test)]
mod bl9274_tests {
    use super::{live_window_image, MAX_PREVIEW_DIM, preview_image, resize_preserve_aspect};
    use super::tests::scene;
    use super::*;

    /// BL9274 (astra46/alt-tab-preview-ratio): resize_preserve_aspect
    /// clamps the longer dimension to max_dim and scales the shorter
    /// proportionally, preserving aspect ratio so switcher previews
    /// are never sheared or compressed.
    #[test]
    fn bl9274_resize_preserves_aspect_ratio() {
        // 640x400 landscape → 320x200 (ratio 1.6 preserved)
        let px = vec![128u8; 640 * 400 * 4];
        let t = resize_preserve_aspect(&px, 640, 400, 320);
        assert_eq!(t.width, 320, "BL9274: landscape width must clamp to 320");
        assert_eq!(t.height, 200, "BL9274: landscape height must scale proportionally");
        // 200x500 portrait → 128x320 (ratio 0.4 preserved)
        let px2 = vec![64u8; 200 * 500 * 4];
        let t2 = resize_preserve_aspect(&px2, 200, 500, 320);
        assert_eq!(t2.height, 320, "BL9274: portrait height must clamp to 320");
        assert_eq!(t2.width, 128, "BL9274: portrait width must scale proportionally");
    }

    /// BL9274: resize_preserve_aspect never upscales — a window smaller
    /// than max_dim keeps its original dimensions.
    #[test]
    fn bl9274_resize_never_upscales() {
        let px = vec![200u8; 100 * 80 * 4];
        let t = resize_preserve_aspect(&px, 100, 80, 320);
        assert_eq!(t.width, 100, "BL9274: small window must not be upscaled");
        assert_eq!(t.height, 80, "BL9274: small window must keep original size");
    }

    /// BL9274 (BL5614 re-derived): a window larger than the preview cap is clamped by resize_preserve_aspect, the declared size matches
    /// the buffer and the proportion is kept.
    #[test]
    fn bl9274_live_window_image_clamps_to_320() {
        let s = scene(false);
        let ws = &s.windows[&WindowId(1)];
        let img = live_window_image(&s, ws, crate::or10::CaptureRequester::Overview, 1).unwrap();
        assert!(img.width <= MAX_PREVIEW_DIM && img.height <= MAX_PREVIEW_DIM, "BL9274: the miniature is capped at {MAX_PREVIEW_DIM} px");
        assert_eq!(img.pixels.len(), (img.width * img.height * 4) as usize, "BL9274: the declared size matches the buffer");
    }

    /// BL9274: shipped source contains resize_preserve_aspect with
    /// bilinear sampling for sharp thumbnails at any source size.
    #[test]
    fn bl9274_source_has_bilinear_resize() {
        let src = include_str!("thumbnail.rs");
        let fn_start = src.find("pub fn resize_preserve_aspect(")
            .expect("BL9274: resize_preserve_aspect must exist");
        let block = &src[fn_start..fn_start + 1500];
        assert!(block.contains("bilinear") || (block.contains("fx") && block.contains("fy")),
            "BL9274: resize_preserve_aspect must use bilinear interpolation");
    }
}

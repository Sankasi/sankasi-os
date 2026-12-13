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

/// The window as the live frame draws it (title bar, border-less frame and content: `windows::motion::snapshot` without its pad) as the
/// image the switcher and the overview scale into their previews, so a preview cannot drift from the live surface. A window excluded from
/// capture keeps the placeholder fill the capture guard returns (`or10::guarded_window_pixels`); a window without pixels gives None.
pub fn live_window_image(
    state: &CompositorState,
    ws: &crate::state::WindowState,
    requester: crate::or10::CaptureRequester,
) -> Option<crate::state::ClientBufferPixels> {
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
    // BL5614 (loop #8): normalize thumbnail dimensions by the window's buffer
    // scale so all app thumbnails represent the same logical size in the
    // switcher preview. Without this, a Terminal rendering at 2x scale
    // produces a thumbnail twice as large in physical pixels as a Files
    // window at 1x, causing inconsistent visual scale across apps.
    let buf_scale = ws.client_pixels.as_ref().map(|cb| cb.scale.max(1)).unwrap_or(1);
    let (lw, lh) = (w / buf_scale, h / buf_scale);
    Some(ClientBufferPixels { width: lw, height: lh, scale: 1, pixels })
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

    fn scene(dark: bool) -> CompositorState {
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
        let img = live_window_image(&s, ws, crate::or10::CaptureRequester::SwitcherPreview).unwrap();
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
}

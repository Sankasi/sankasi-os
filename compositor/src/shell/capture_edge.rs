//! MO41: the screen-capture edge highlight. When a screen capture frame is fulfilled the compositor shows a quick, low-opacity
//! highlight along the screen edge. Its duration, curve and peak alpha come from the motion token `screen_capture`
//! (`sankasi_motion::shell::ScreenCapture`); this only draws the strip. It never covers the screen: only a thin band at each edge.

use super::fill_rect_blend;
use crate::state::CompositorState;

/// Thickness of the edge band in logical pixels (geometry, not timing).
pub const EDGE_PX: u32 = 4;

/// The four edge bands (x, y, w, h) for a frame of `w` x `h` physical pixels at `scale`.
pub fn edge_bands(w: u32, h: u32, scale: u32) -> [(i32, i32, u32, u32); 4] {
    let t = (EDGE_PX * scale.max(1)).min(w / 2).min(h / 2);
    [
        (0, 0, w, t),
        (0, h as i32 - t as i32, w, t),
        (0, t as i32, t, h.saturating_sub(2 * t)),
        (w as i32 - t as i32, t as i32, t, h.saturating_sub(2 * t)),
    ]
}

/// The fraction of the frame the highlight covers (always well under a full-screen flash).
pub fn covered_fraction(w: u32, h: u32, scale: u32) -> f64 {
    let area: u64 = edge_bands(w, h, scale)
        .iter()
        .map(|b| b.2 as u64 * b.3 as u64)
        .sum();
    area as f64 / (w.max(1) as f64 * h.max(1) as f64)
}

/// Blend the highlight at `alpha` (0..1) over the frame edge.
pub fn paint(pixels: &mut [u8], w: u32, h: u32, scale: u32, accent: [u8; 3], alpha: f64) {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    if a == 0 {
        return;
    }
    for (x, y, bw, bh) in edge_bands(w, h, scale) {
        fill_rect_blend(
            pixels,
            w,
            h,
            x,
            y,
            bw,
            bh,
            [accent[0], accent[1], accent[2], a],
        );
    }
}

pub fn draw(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32) {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
        * 1000.0;
    let alpha = state.screen_capture_highlight.opacity(now_ms);
    if alpha <= 0.0 {
        return;
    }
    let hex = state
        .active_theme
        .colours
        .accent
        .trim_start_matches('#')
        .to_string();
    let p = |i: usize| {
        hex.get(i..i + 2)
            .and_then(|s| u8::from_str_radix(s, 16).ok())
    };
    let accent = match (p(0), p(2), p(4)) {
        (Some(r), Some(g), Some(b)) => [r, g, b],
        _ => [0, 102, 204],
    };
    paint(pixels, w, h, scale, accent, alpha);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_never_covers_the_screen() {
        for (w, h, s) in [(1920, 1080, 1), (3840, 2160, 2), (1280, 720, 1)] {
            assert!(covered_fraction(w, h, s) < 0.05, "{w}x{h}@{s}");
        }
    }

    #[test]
    fn peak_alpha_is_the_token_and_centre_stays_untouched() {
        let max = sankasi_motion::registry()
            .event("screen_capture")
            .and_then(|e| e.num("max_alpha"))
            .unwrap();
        assert!(max <= 0.25);
        let (w, h) = (100u32, 80u32);
        let mut px = vec![10u8; (w * h * 4) as usize];
        paint(&mut px, w, h, 1, [255, 255, 255], max);
        let centre = ((h / 2 * w + w / 2) * 4) as usize;
        assert_eq!(&px[centre..centre + 3], &[10, 10, 10]);
        assert!(
            px[0] > 10 && px[0] < 10 + (255.0 * max) as u8 + 2,
            "edge pixel low opacity"
        );
    }

    #[test]
    fn zero_alpha_draws_nothing() {
        let mut px = vec![7u8; 100 * 80 * 4];
        paint(&mut px, 100, 80, 1, [255, 255, 255], 0.0);
        assert!(px.iter().all(|b| *b == 7));
    }
}

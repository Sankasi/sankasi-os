//! Anti-aliased rounded shapes for the greeter card, avatar, field and button (the same signed-distance coverage the
//! compositor's lock screen uses, so the login and lock look match). Pixels are `0x00RRGGBB` as in `Renderer`.

use sankasi_toolkit::render::Renderer;

type Rgb = [u8; 3];

/// Coverage 0..1 of a rounded rectangle at the pixel centre (`x`, `y`): signed distance, one pixel wide edge.
pub fn rr_cov(x: f32, y: f32, r: (f32, f32, f32, f32), rad: f32) -> f32 {
    let rad = rad.min(r.2 / 2.0).min(r.3 / 2.0).max(0.0);
    let (cx, cy) = (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
    let (qx, qy) = ((x - cx).abs() - (r.2 / 2.0 - rad), (y - cy).abs() - (r.3 / 2.0 - rad));
    let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rad;
    (0.5 - d).clamp(0.0, 1.0)
}

fn blend(buf: &mut Renderer, x: u32, y: u32, c: Rgb, a: f32) {
    let (w, _) = buf.size_px();
    let p = &mut buf.pixels_mut()[(y * w + x) as usize];
    let m = |sh: u32, v: u8| ((((*p >> sh) & 0xFF) as f32) * (1.0 - a) + v as f32 * a).round() as u32;
    *p = (m(16, c[0]) << 16) | (m(8, c[1]) << 8) | m(0, c[2]);
}

fn bounds(buf: &Renderer, r: (f32, f32, f32, f32)) -> (u32, u32, u32, u32) {
    let (w, h) = buf.size_px();
    (
        (r.0 - 1.0).floor().max(0.0) as u32,
        (r.1 - 1.0).floor().max(0.0) as u32,
        ((r.0 + r.2 + 1.0).ceil().max(0.0) as u32).min(w),
        ((r.1 + r.3 + 1.0).ceil().max(0.0) as u32).min(h),
    )
}

/// Fill the rounded rectangle `r` (x, y, w, h) with `c` at `alpha`; `rad` of half the short side makes a pill or a disc.
pub fn fill_rr(buf: &mut Renderer, r: (f32, f32, f32, f32), rad: f32, c: Rgb, alpha: f32) {
    // SC5: the shape is given in logical pixels; coverage is computed per physical pixel at the exact scale
    let k = buf.scale_f();
    let (r, rad) = ((r.0 * k, r.1 * k, r.2 * k, r.3 * k), rad * k);
    let (x0, y0, x1, y1) = bounds(buf, r);
    for y in y0..y1 {
        for x in x0..x1 {
            let cov = rr_cov(x as f32 + 0.5, y as f32 + 0.5, r, rad) * alpha;
            if cov > 0.003 {
                blend(buf, x, y, c, cov);
            }
        }
    }
}

/// A `thick` px ring just inside the rounded rectangle (outer coverage minus inner).
pub fn stroke_rr(buf: &mut Renderer, r: (f32, f32, f32, f32), rad: f32, thick: f32, c: Rgb, alpha: f32) {
    let k = buf.scale_f();
    let (r, rad, thick) = ((r.0 * k, r.1 * k, r.2 * k, r.3 * k), rad * k, thick * k);
    let (x0, y0, x1, y1) = bounds(buf, r);
    let inner = (r.0 + thick, r.1 + thick, r.2 - 2.0 * thick, r.3 - 2.0 * thick);
    for y in y0..y1 {
        for x in x0..x1 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let cov = (rr_cov(fx, fy, r, rad) - rr_cov(fx, fy, inner, (rad - thick).max(0.0))).max(0.0) * alpha;
            if cov > 0.003 {
                blend(buf, x, y, c, cov);
            }
        }
    }
}

/// A logical rect on the physical grid of `buf` (edges at round(x * scale), so neighbours share an edge).
#[cfg(test)]
pub fn phys_rect(buf: &Renderer, rect: (i32, i32, u32, u32)) -> (i32, i32, u32, u32) {
    let (x0, y0) = (buf.px(rect.0), buf.px(rect.1));
    let (x1, y1) = (buf.px(rect.0 + rect.2 as i32), buf.px(rect.1 + rect.3 as i32));
    (x0, y0, (x1 - x0).max(0) as u32, (y1 - y0).max(0) as u32)
}

/// Round the corners of a card already painted over `saved` (the pixels of `rect` before it was painted, row-major):
/// outside the rounded shape the original backdrop is put back, blended at the anti-aliased edge.
#[cfg(test)]
pub fn round_card(buf: &mut Renderer, rect: (i32, i32, u32, u32), rad: f32, saved: &[u32]) {
    let (w, h) = buf.size_px();
    let rad = rad * buf.scale_f();
    let rect = phys_rect(buf, rect);
    let r = (rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32);
    for ry in 0..rect.3 as i32 {
        for rx in 0..rect.2 as i32 {
            let (x, y) = (rect.0 + rx, rect.1 + ry);
            if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
                continue;
            }
            let cov = rr_cov(x as f32 + 0.5, y as f32 + 0.5, r, rad);
            if cov >= 1.0 {
                continue;
            }
            let orig = saved[(ry as u32 * rect.2 + rx as u32) as usize];
            let idx = (y as u32 * w + x as u32) as usize;
            let cur = buf.pixels()[idx];
            let m = |sh: u32| ((((cur >> sh) & 0xFF) as f32) * cov + (((orig >> sh) & 0xFF) as f32) * (1.0 - cov)).round() as u32;
            buf.pixels_mut()[idx] = (m(16) << 16) | (m(8) << 8) | m(0);
        }
    }
}

/// The pixels of `rect` (clamped to the buffer; outside pixels read as 0), row-major, for `round_card`.
#[cfg(test)]
pub fn save_rect(buf: &Renderer, rect: (i32, i32, u32, u32)) -> Vec<u32> {
    let (w, h) = buf.size_px();
    let rect = phys_rect(buf, rect);
    let mut v = Vec::with_capacity((rect.2 * rect.3) as usize);
    for ry in 0..rect.3 as i32 {
        for rx in 0..rect.2 as i32 {
            let (x, y) = (rect.0 + rx, rect.1 + ry);
            v.push(if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 { 0 } else { buf.pixels()[(y as u32 * w + x as u32) as usize] });
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(r: &Renderer, x: u32, y: u32) -> Rgb {
        sankasi_toolkit::render::unpack(r.pixels()[(y * r.size().0 + x) as usize])
    }

    #[test]
    fn a_rounded_rect_has_a_clear_corner_and_solid_edges() {
        let mut r = Renderer::new(100, 80);
        r.clear([0, 0, 0]);
        fill_rr(&mut r, (10.0, 10.0, 80.0, 60.0), 20.0, [200, 100, 50], 1.0);
        assert_eq!(px(&r, 10, 10), [0, 0, 0], "square corner untouched");
        assert_eq!(px(&r, 50, 10), [200, 100, 50], "top edge solid");
        assert_eq!(px(&r, 10, 40), [200, 100, 50], "left edge solid");
        let edge = px(&r, 12, 12);
        assert!(edge[0] > 0 && edge[0] < 200 || edge == [0, 0, 0] || edge == [200, 100, 50]);
    }

    #[test]
    fn a_disc_is_round_and_a_ring_leaves_the_middle_alone() {
        let mut r = Renderer::new(80, 80);
        r.clear([0, 0, 0]);
        fill_rr(&mut r, (8.0, 8.0, 64.0, 64.0), 32.0, [10, 20, 30], 1.0);
        stroke_rr(&mut r, (8.0, 8.0, 64.0, 64.0), 32.0, 2.0, [250, 250, 250], 1.0);
        assert_eq!(px(&r, 40, 40), [10, 20, 30], "disc centre");
        assert_eq!(px(&r, 40, 9), [250, 250, 250], "ring at the rim");
        assert_eq!(px(&r, 9, 9), [0, 0, 0], "outside the circle");
    }

    #[test]
    fn round_card_puts_the_backdrop_back_in_the_corners_only() {
        let mut r = Renderer::new(60, 40);
        r.clear([5, 5, 5]);
        let rect = (10, 10, 40, 20);
        let saved = save_rect(&r, rect);
        r.fill_rect(10, 10, 40, 20, [100, 100, 100]);
        round_card(&mut r, rect, 8.0, &saved);
        assert_eq!(px(&r, 10, 10), [5, 5, 5], "corner back to the backdrop");
        assert_eq!(px(&r, 30, 20), [100, 100, 100], "inside unchanged");
        assert_eq!(px(&r, 30, 10), [100, 100, 100], "straight edge unchanged");
    }
}

//! Vector glyphs for the session actions (Suspend moon, Restart arrow, Shut Down power symbol), drawn per pixel with
//! anti-aliased coverage so they are crisp at any size and take their colour from the theme.

use sankasi_toolkit::render::{rgb_to_u32, u32_to_rgb, Renderer};

/// Test-only log of glyph draws: (glyph_name, colour). Cleared between tests.
#[cfg(test)]
thread_local! {
    pub static GLYPH_LOG: std::cell::RefCell<Vec<(&'static str, [u8; 3])>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glyph {
    Suspend,
    Restart,
    ShutDown,
}

/// Distance from p to the segment a-b.
fn seg_dist(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 == 0.0 { 0.0 } else { (((px - a.0) * dx + (py - a.1) * dy) / l2).clamp(0.0, 1.0) };
    ((px - a.0 - t * dx).powi(2) + (py - a.1 - t * dy).powi(2)).sqrt()
}

/// Coverage 0..1 of the glyph at pixel centre (px, py) for a glyph of radius `r` centred on (cx, cy), stroke `t`.
fn coverage(g: Glyph, px: f32, py: f32, cx: f32, cy: f32, r: f32, t: f32) -> f32 {
    let (x, y) = (px - cx, py - cy);
    let d = (x * x + y * y).sqrt();
    // angle measured from the top, clockwise, in degrees 0..360
    let ang = (x.atan2(-y).to_degrees() + 360.0) % 360.0;
    let aa = |sd: f32| (0.5 - sd).clamp(0.0, 1.0);
    match g {
        Glyph::ShutDown => {
            // ring open 40 degrees either side of the top, plus the vertical bar through the gap
            let ring = if ang > 40.0 && ang < 320.0 { aa((d - r).abs() - t / 2.0) } else { 0.0 };
            // round caps of the ring ends
            let cap = |a: f32| {
                let rad = a.to_radians();
                let (ex, ey) = (r * rad.sin(), -r * rad.cos());
                aa(((x - ex).powi(2) + (y - ey).powi(2)).sqrt() - t / 2.0)
            };
            let bar = aa(seg_dist(x, y, (0.0, -r - t * 0.2), (0.0, -r * 0.05)) - t / 2.0);
            ring.max(cap(40.0)).max(cap(320.0)).max(bar)
        }
        Glyph::Restart => {
            // 300 degree arc, gap at the upper right (from 20 to 80 degrees), arrow head at the gap's lower end
            let in_arc = !(20.0..80.0).contains(&ang);
            let ring = if in_arc { aa((d - r).abs() - t / 2.0) } else { 0.0 };
            let (sx, sy) = (r * 20f32.to_radians().sin(), -r * 20f32.to_radians().cos());
            let cap = aa(((x - sx).powi(2) + (y - sy).powi(2)).sqrt() - t / 2.0);
            // arrow head at 80 degrees, pointing along the circle direction (counter-clockwise: toward the top)
            let (hx, hy) = (r * 80f32.to_radians().sin(), -r * 80f32.to_radians().cos());
            let (tx, ty) = (-80f32.to_radians().cos(), -80f32.to_radians().sin()); // tangent toward decreasing angle
            let (nx, ny) = (-ty, tx);
            let hl = r * 0.62;
            let tip = (hx + tx * hl * 0.55, hy + ty * hl * 0.55);
            let b1 = (hx - nx * hl * 0.7 - tx * hl * 0.25, hy - ny * hl * 0.7 - ty * hl * 0.25);
            let b2 = (hx + nx * hl * 0.7 - tx * hl * 0.25, hy + ny * hl * 0.7 - ty * hl * 0.25);
            let head = aa(seg_dist(x, y, tip, b1).min(seg_dist(x, y, tip, b2)) - t / 2.0);
            ring.max(cap).max(head)
        }
        Glyph::Suspend => {
            // crescent moon: disc minus a disc shifted up and to the right
            let disc = aa(d - r);
            let (ox, oy) = (r * 0.55, -r * 0.45);
            let cut = ((x - ox).powi(2) + (y - oy).powi(2)).sqrt() - r * 0.88;
            disc.min(aa(-cut))
        }
    }
}

/// Draw `g` centred at (cx, cy) with radius `r` (the whole glyph spans about 2r) in colour `c`.
pub fn draw(buf: &mut Renderer, g: Glyph, cx: i32, cy: i32, r: f32, c: [u8; 3]) {
 #[cfg(test)]
 {
 let name = match g {
 Glyph::Suspend => "suspend",
 Glyph::Restart => "restart",
 Glyph::ShutDown => "shutdown",
 };
 GLYPH_LOG.with(|l| l.borrow_mut().push((name, c)));
 }
 let (bw, bh) = buf.size();
    let t = (r * 0.22).max(1.6);
    let m = (r + t + 2.0).ceil() as i32;
    let px = buf.pixels_mut();
    for y in (cy - m).max(0)..(cy + m).min(bh as i32) {
        for x in (cx - m).max(0)..(cx + m).min(bw as i32) {
            let cov = coverage(g, x as f32 + 0.5, y as f32 + 0.5, cx as f32, cy as f32, r, t);
            if cov <= 0.0 {
                continue;
            }
            let i = (y as u32 * bw + x as u32) as usize;
            let u = u32_to_rgb(px[i]);
            let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * cov).round() as u8;
            px[i] = rgb_to_u32([m(u[0], c[0]), m(u[1], c[1]), m(u[2], c[2])]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(g: Glyph) -> Vec<bool> {
        let mut b = Renderer::new(40, 40);
        b.clear([0, 0, 0]);
        draw(&mut b, g, 20, 20, 10.0, [255, 255, 255]);
        b.pixels().iter().map(|&p| u32_to_rgb(p)[0] > 128).collect()
    }

    #[test]
    fn each_glyph_draws_ink_and_they_differ() {
        let (a, b, c) = (ink(Glyph::Suspend), ink(Glyph::Restart), ink(Glyph::ShutDown));
        for v in [&a, &b, &c] {
            let n = v.iter().filter(|x| **x).count();
            assert!(n > 40 && n < 900, "glyph ink {n}");
        }
        assert_ne!(a, b);
        assert_ne!(b, c);
        assert_ne!(a, c);
    }

    #[test]
    fn power_symbol_has_a_bar_through_the_top_gap_and_an_open_ring() {
        let v = ink(Glyph::ShutDown);
        let at = |x: usize, y: usize| v[y * 40 + x];
        assert!(at(20, 13), "bar present above centre");
        assert!(at(20, 30), "ring bottom present");
        assert!(!at(28, 10), "gap beside the bar");
    }

    #[test]
    fn suspend_moon_is_a_crescent_not_a_disc() {
        let v = ink(Glyph::Suspend);
        assert!(v[20 * 40 + 13], "left body of the moon");
        assert!(!v[15 * 40 + 26], "the bite is empty");
    }

    #[test]
    fn glyphs_stay_inside_their_box() {
        for g in [Glyph::Suspend, Glyph::Restart, Glyph::ShutDown] {
            let v = ink(g);
            for i in 0..40usize {
                for edge in [(i, 0), (i, 39), (0, i), (39, i)] {
                    assert!(!v[edge.1 * 40 + edge.0]);
                }
            }
        }
    }
}

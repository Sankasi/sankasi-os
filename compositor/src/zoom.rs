//! BL2476: the screen magnifier. Super+Alt+= and Super+Alt+- step the magnification between 1.0x and 4.0x in 0.25x steps (Settings > Accessibility sets it live, BL2630); the
//! composed frame is cropped to a viewport centred on the pointer (kept inside the screen) and scaled back up to the whole output by
//! the compositor itself, at the last step before the display (never an X11 or client-side magnifier).
//!
//! The scaling is a bilinear resample with the horizontal source positions and weights worked out once per frame, so a frame costs
//! one pass over the output pixels.

/// One zoom step.
pub const STEP: f32 = 0.25;
/// No magnification, and the most the compositor magnifies.
pub const MIN: f32 = 1.0;
pub const MAX: f32 = 4.0;

/// The level after one step up (`up`) or down from `level`, on the 0.25 grid and inside `MIN..=MAX`.
pub fn step(level: f32, up: bool) -> f32 {
    let steps = ((level - MIN) / STEP).round() + if up { 1.0 } else { -1.0 };
    (MIN + steps * STEP).clamp(MIN, MAX)
}

/// The part of a `w` x `h` screen that is shown at `level`, centred on `centre` (pixels) and kept inside the screen:
/// `(x, y, width, height)`.
pub fn viewport(w: u32, h: u32, level: f32, centre: (f32, f32)) -> (u32, u32, u32, u32) {
    let level = level.clamp(MIN, MAX);
    let (vw, vh) = (((w as f32 / level).round() as u32).clamp(1, w), ((h as f32 / level).round() as u32).clamp(1, h));
    let x = (centre.0 - vw as f32 / 2.0).round().clamp(0.0, (w - vw) as f32) as u32;
    let y = (centre.1 - vh as f32 / 2.0).round().clamp(0.0, (h - vh) as f32) as u32;
    (x, y, vw, vh)
}

/// `a` and `b` mixed with weight `w` (0..=256) of `b`, all four channels of the packed pixels at once.
#[inline(always)]
fn mix(a: u32, b: u32, w: u32) -> u32 {
    let rb = ((a & 0x00FF_00FF) * (256 - w) + (b & 0x00FF_00FF) * w) >> 8;
    let ga = (((a >> 8) & 0x00FF_00FF) * (256 - w) + ((b >> 8) & 0x00FF_00FF) * w) & 0xFF00_FF00;
    (rb & 0x00FF_00FF) | ga
}

#[inline(always)]
fn pixel(row: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([row[i * 4], row[i * 4 + 1], row[i * 4 + 2], row[i * 4 + 3]])
}

/// Magnify `frame` (RGBA, `w` x `h`) in place: its viewport at `level` around `centre`, scaled to the whole frame.
/// Level 1.0 leaves it untouched. Only the viewport is read (a quarter of the frame at 2.0x); the work is shared between up to four
/// threads, a band of rows each.
pub fn apply(frame: &mut Vec<u8>, w: u32, h: u32, level: f32, centre: (f32, f32)) {
    if level <= MIN || w == 0 || h == 0 || frame.len() < (w as usize) * (h as usize) * 4 {
        return;
    }
    let (vx, vy, vw, vh) = viewport(w, h, level, centre);
    let (w, h, vw, vh, vx, vy) = (w as usize, h as usize, vw as usize, vh as usize, vx as usize, vy as usize);
    // the source column pair and weight (0..256) of every output column
    let kx = vw as f32 / w as f32;
    let cols: Vec<(usize, usize, u32)> = (0..w)
        .map(|x| {
            let f = ((x as f32 + 0.5) * kx - 0.5).clamp(0.0, (vw - 1) as f32);
            let x0 = f.floor() as usize;
            (vx + x0, vx + (x0 + 1).min(vw - 1), ((f - x0 as f32) * 256.0) as u32)
        })
        .collect();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 4);
    // every source row of the viewport, scaled across once (an output row mixes two of them)
    let mut rows = vec![0u32; vh * w];
    {
        let src: &[u8] = frame;
        let per = vh.div_ceil(threads).max(1);
        std::thread::scope(|scope| {
            for (band, chunk) in rows.chunks_mut(per * w).enumerate() {
                let cols = &cols;
                scope.spawn(move || {
                    for (i, row) in chunk.chunks_mut(w).enumerate() {
                        let r = band * per + i;
                        let line = &src[(vy + r) * w * 4..(vy + r + 1) * w * 4];
                        for (dst, &(x0, x1, wx)) in row.iter_mut().zip(cols.iter()) {
                            *dst = mix(pixel(line, x0), pixel(line, x1), wx);
                        }
                    }
                });
            }
        });
    }
    let ky = vh as f32 / h as f32;
    let mut out = vec![0u8; w * h * 4];
    let per = h.div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        for (band, chunk) in out.chunks_mut(per * w * 4).enumerate() {
            let rows = &rows;
            scope.spawn(move || {
                for (i, line) in chunk.chunks_mut(w * 4).enumerate() {
                    let y = band * per + i;
                    let f = ((y as f32 + 0.5) * ky - 0.5).clamp(0.0, (vh - 1) as f32);
                    let y0 = f.floor() as usize;
                    let wy = ((f - y0 as f32) * 256.0) as u32;
                    let top = &rows[y0 * w..(y0 + 1) * w];
                    let bottom = &rows[(y0 + 1).min(vh - 1) * w..((y0 + 1).min(vh - 1) + 1) * w];
                    for (px, (&a, &b)) in line.chunks_exact_mut(4).zip(top.iter().zip(bottom)) {
                        px.copy_from_slice(&mix(a, b, wy).to_le_bytes());
                    }
                }
            });
        }
    });
    *frame = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_go_in_quarters_between_one_and_four() {
        // BL2630: the magnifier goes to 4.0 (Settings > Accessibility offers 1.0 to 4.0)
        let mut level = MIN;
        for want in [1.25, 1.5, 1.75, 2.0, 2.25] {
            level = step(level, true);
            assert_eq!(level, want);
        }
        for _ in 0..20 {
            level = step(level, true);
        }
        assert_eq!(level, 4.0, "stops at the top");
        for want in [3.75, 3.5] {
            level = step(level, false);
            assert_eq!(level, want);
        }
        for _ in 0..20 {
            level = step(level, false);
        }
        assert_eq!(level, 1.0, "and at the bottom");
    }

    #[test]
    fn four_times_shows_a_quarter_of_the_screen_each_way() {
        assert_eq!(viewport(1920, 1080, 4.0, (960.0, 540.0)), (720, 405, 480, 270));
    }

    #[test]
    fn the_viewport_is_centred_on_the_pointer_and_stays_on_the_screen() {
        assert_eq!(viewport(1920, 1080, 2.0, (960.0, 540.0)), (480, 270, 960, 540), "centred");
        assert_eq!(viewport(1920, 1080, 2.0, (100.0, 50.0)), (0, 0, 960, 540), "the top left corner: kept inside");
        assert_eq!(viewport(1920, 1080, 2.0, (1900.0, 1070.0)), (960, 540, 960, 540), "the bottom right corner");
        assert_eq!(viewport(1920, 1080, 1.0, (10.0, 10.0)), (0, 0, 1920, 1080), "no zoom: all of it");
    }
}

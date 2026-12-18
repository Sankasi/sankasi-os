//! BL10012 (greeter/wallpaper-smeared-black-third, P0): the greeter login
//! wallpaper came out smeared sideways into a repeating pattern with the bottom
//! 37 % of the screen black (VERIFY FAIL of BL9996 on PC5, build be61ee3,
//! loop 162). Cause: in box_blur_rgba8 the vertical pass used the HEIGHT as the
//! row stride of the row-major buffer (`j * h + line`), so every column read
//! rows scattered across the whole buffer and only w/h of the rows were ever
//! written — at 2560x1600 that is 62.5 % of the rows, leaving the bottom 37 %
//! untouched black. These tests pin the shipped blur against an independent
//! reference at an aspect where the bug is unmistakable.

use super::ui::box_blur_rgba8;

fn grey(v: u32) -> u32 {
    (v << 16) | (v << 8) | v
}

/// An independent, obviously-correct separable box blur written straight from
/// the definition: for every pixel, average the window along its row, then
/// along its column, three times. Row-major indexing with the WIDTH as stride,
/// no shared code with the shipped implementation.
fn reference_box_blur(input: &[u32], w: usize, h: usize, r: usize) -> Vec<u32> {
    // One plane per colour channel: chans[c][y * w + x].
    let mut chans: [Vec<f32>; 3] = std::array::from_fn(|c| {
        let shift = 16 - 8 * c as u32;
        input.iter().map(|&p| ((p >> shift) & 0xFF) as f32).collect()
    });
    for _ in 0..3 {
        // horizontal
        for c in 0..3 {
            let mut d = vec![0.0f32; w * h];
            for y in 0..h {
                for x in 0..w {
                    let lo = x.saturating_sub(r);
                    let hi = (x + r).min(w - 1);
                    let mut acc = 0.0;
                    for xx in lo..=hi {
                        acc += chans[c][y * w + xx];
                    }
                    d[y * w + x] = acc / (hi - lo + 1) as f32;
                }
            }
            for i in 0..w * h {
                chans[c][i] = d[i];
            }
        }
        // vertical
        for c in 0..3 {
            let mut d = vec![0.0f32; w * h];
            for y in 0..h {
                for x in 0..w {
                    let lo = y.saturating_sub(r);
                    let hi = (y + r).min(h - 1);
                    let mut acc = 0.0;
                    for yy in lo..=hi {
                        acc += chans[c][yy * w + x];
                    }
                    d[y * w + x] = acc / (hi - lo + 1) as f32;
                }
            }
            for i in 0..w * h {
                chans[c][i] = d[i];
            }
        }
    }
    input
        .iter()
        .enumerate()
        .map(|(i, _)| {
            let rv = chans[0][i].round().clamp(0.0, 255.0) as u32;
            let gv = chans[1][i].round().clamp(0.0, 255.0) as u32;
            let bv = chans[2][i].round().clamp(0.0, 255.0) as u32;
            (rv << 16) | (gv << 8) | bv
        })
        .collect()
}

/// The shipped blur must equal the independent reference at an asymmetric size
/// (w != h — the bug only misfires when the two differ), on a pattern with
/// variation in BOTH axes so a transposed or strided read cannot hide.
#[test]
fn bl10012_box_blur_matches_reference_at_asymmetric_size() {
    let (w, h) = (97usize, 53usize);
    let input: Vec<u32> = (0..h)
        .flat_map(|y| (0..w).map(move |x| grey(((x * 7 + y * 13) % 256) as u32)))
        .collect();
    let expected = reference_box_blur(&input, w, h, 1);
    let mut actual = input.clone();
    box_blur_rgba8(&mut actual, w as u32, h as u32, 1);
    for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
        assert_eq!(a, e, "BL10012: pixel {} differs from the reference (got {:06x}, expected {:06x}) — the vertical pass stride is wrong", i, a, e);
    }
}

/// The PC5 symptom itself: a vertical split (top half bright, bottom half
/// dark) at the reported aspect must stay a vertical split — no sideways
/// repeating bands, and the bottom rows must keep their own colour instead of
/// coming out black.
#[test]
fn bl10012_vertical_split_stays_vertical_at_the_reported_aspect() {
    let (w, h) = (640usize, 400usize); // same 1.6 aspect as 2560x1600
    let input: Vec<u32> = (0..h)
        .flat_map(|y| (0..w).map(move |_| if y < h / 2 { grey(200) } else { grey(40) }))
        .collect();
    let mut actual = input.clone();
    box_blur_rgba8(&mut actual, w as u32, h as u32, 4);
    let at = |buf: &[u32], x: usize, y: usize| (buf[y * w + x] >> 16) & 0xFF;
    // Deep in the bottom half nothing smeared sideways can reach: still dark.
    for x in [3usize, 100, 320, 637] {
        let v = at(&actual, x, h - 3);
        assert!(v < 80, "BL10012: bottom-half pixel ({x},{}) is {} — the split smeared sideways", h - 3, v);
    }
    // And deep in the top half stays bright.
    for x in [3usize, 100, 320, 637] {
        let v = at(&actual, x, 2);
        assert!(v > 160, "BL10012: top-half pixel ({x},2) is {} — the split smeared sideways", v);
    }
    // No row of the output is a copy of a far-away row (the old bug repeated a
    // band of rows across the buffer): row 0 and row h-1 keep their own value.
    assert!(at(&actual, 320, 0) > 160 && at(&actual, 320, h - 1) < 80);
}

/// At the exact size from the defect report the whole buffer must be written:
/// every row carries the blur of its own neighbourhood (the buggy stride filled
/// only 62.5 % of the rows and left the rest black).
#[test]
fn bl10012_every_row_is_written_at_2560x1600_scale() {
    let (w, h) = (256usize, 160usize); // 1/10 of the reported 2560x1600
    let input: Vec<u32> = (0..h)
        .flat_map(|y| (0..w).map(move |x| grey(((x + y) % 200 + 20) as u32)))
        .collect();
    let mut actual = input.clone();
    box_blur_rgba8(&mut actual, w as u32, h as u32, 3);
    for y in 0..h {
        let row_dark = (0..w).all(|x| {
            let p = actual[y * w + x];
            ((p >> 16) & 0xFF) < 10 && ((p >> 8) & 0xFF) < 10 && (p & 0xFF) < 10
        });
        assert!(!row_dark, "BL10012: row {} is black — the blur never wrote it", y);
    }
}
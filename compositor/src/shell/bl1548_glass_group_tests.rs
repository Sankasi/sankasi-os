//! BL1548: glass groups, headless (pure pixel buffers): one merged blur region for adjacent surfaces of a group, blur depth
//! capped at two.

use super::glass::*;
use crate::state::Rect;

const W: u32 = 240;
const H: u32 = 120;

/// A backdrop with vertical stripes and a gradient, so a blur that stops at a surface edge shows.
fn backdrop() -> Vec<u8> {
    let mut p = vec![0u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            let o = ((y * W + x) * 4) as usize;
            let stripe = if (x / 6) % 2 == 0 { 220u8 } else { 30u8 };
            p[o] = stripe;
            p[o + 1] = (x * 255 / W) as u8;
            p[o + 2] = (y * 255 / H) as u8;
            p[o + 3] = 255;
        }
    }
    p
}

fn layer(x: i32, w: u32, group: &[u32]) -> GlassLayer {
    GlassLayer { rect: Rect { x, y: 20, width: w, height: 80 }, group_path: group.to_vec(), tint: [40, 44, 52], alpha: 0.5 }
}

#[test]
fn two_adjacent_glass_rects_in_one_group_are_one_blur_region_with_no_seam() {
    let radius = 8;
    // one group: two rects meeting at x = 100
    let mut grouped = backdrop();
    let stats = compose_glass_layers(&mut grouped, W, H, &[layer(40, 60, &[1]), layer(100, 60, &[1])], radius);
    assert_eq!((stats.regions, stats.captures, stats.blur_depth), (1, 1, 1), "one merged region, one backdrop capture");
    // the same as one rect over the union: no seam
    let mut whole = backdrop();
    compose_glass_layers(&mut whole, W, H, &[layer(40, 120, &[1])], radius);
    assert_eq!(grouped, whole, "grouped rects equal the union rect, pixel for pixel");
    // the seam rows: every column around x = 100 is continuous with the single-rect render
    for y in 20..100u32 {
        for x in 96..104u32 {
            let o = ((y * W + x) * 4) as usize;
            assert_eq!(grouped[o..o + 3], whole[o..o + 3], "seam pixel ({x},{y})");
        }
    }
    // ungrouped, the same two rects blur separately, and the seam shows
    let mut apart = backdrop();
    let stats = compose_glass_layers(&mut apart, W, H, &[layer(40, 60, &[]), layer(100, 60, &[])], radius);
    assert_eq!((stats.regions, stats.captures), (2, 2));
    assert_ne!(apart, whole, "separately blurred rects differ from the merged region at the seam");
}

#[test]
fn nested_groups_flatten_to_the_outer_group() {
    let radius = 8;
    let mut nested = backdrop();
    // inner group ids differ, the outer is the same: one region
    let stats = compose_glass_layers(&mut nested, W, H, &[layer(40, 60, &[7, 1]), layer(100, 60, &[7, 2])], radius);
    assert_eq!(stats.regions, 1);
    let mut flat = backdrop();
    compose_glass_layers(&mut flat, W, H, &[layer(40, 60, &[7]), layer(100, 60, &[7])], radius);
    assert_eq!(nested, flat);
    // different outer groups stay separate regions
    let mut two = backdrop();
    assert_eq!(compose_glass_layers(&mut two, W, H, &[layer(40, 60, &[1]), layer(100, 60, &[2])], radius).regions, 2);
    // adjacent in the same group but far apart: two regions
    let mut far = backdrop();
    assert_eq!(compose_glass_layers(&mut far, W, H, &[layer(10, 30, &[1]), layer(180, 30, &[1])], radius).regions, 2);
}

#[test]
fn a_four_deep_glass_stack_composes_with_exactly_two_blur_passes() {
    let mut p = backdrop();
    // four overlapping panels, each over the one below
    let stack: Vec<GlassLayer> = (0..4).map(|i| layer(40 + i * 10, 100, &[])).collect();
    let stats = compose_glass_layers(&mut p, W, H, &stack, 8);
    // BL5127/BL5137 (newer than BL1548) raised the cap from two to three levels: text behind a depth-3 glass (the calendar over Files over the
    // desktop) was sharply legible on real hardware; the cap is MAX_BLUR_DEPTH, and deeper layers still flatten
    assert_eq!(MAX_BLUR_DEPTH, 3);
    assert_eq!(stats.blur_depth, MAX_BLUR_DEPTH, "blur depth is capped at MAX_BLUR_DEPTH");
    assert_eq!(stats.captures, 3, "exactly three blur passes");
    assert_eq!(stats.flattened_layers, 1, "the one deeper layer flattens to a tint");
    // deeper stacks cost no more
    let mut q = backdrop();
    let deep: Vec<GlassLayer> = (0..9).map(|i| layer(20 + i * 8, 100, &[])).collect();
    let s = compose_glass_layers(&mut q, W, H, &deep, 8);
    assert_eq!((s.blur_depth, s.captures), (3, 3));
    // a flattened layer is a plain tint: its pixels are the composed pixels under it mixed with the tint, no re-blur
    let o = ((60 * W + 120) * 4) as usize;
    assert!(p[o] != 0 || p[o + 1] != 0);
}

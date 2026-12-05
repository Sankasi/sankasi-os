//! BL2439: Frost cache correctness — after a blur radius change, the cached
//! frost must be pixel-identical to a fresh blur of the same backdrop at the
//! new radius. This prevents popovers from showing stale frost when the
//! material or radius changes while the cache is warm.

use sankasi_compositor::shell::glass;
use sankasi_compositor::state::Rect;

/// Generate a non-uniform backdrop with sharp gradients so blur differences
/// are detectable at the pixel level.
fn make_backdrop(w: u32, h: u32) -> Vec<u8> {
    let mut px = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            // Diagonal gradient + checkerboard pattern for high-frequency detail
            let grad = ((x + y) % 256) as u8;
            let check = if (x / 8 + y / 8) % 2 == 0 { 200u8 } else { 50u8 };
            px[i] = grad;
            px[i + 1] = check;
            px[i + 2] = (255u8.wrapping_sub(grad)).wrapping_add(check / 2);
            px[i + 3] = 255;
        }
    }
    px
}

/// BL2439: blurred_region_cached with radius R2 after a prior call with R1
/// must produce pixel-identical output to a fresh blurred_region at R2.
#[test]
fn bl2439_radius_change_produces_fresh_blur_pixels() {
    let (w, h) = (128u32, 128u32);
    let backdrop = make_backdrop(w, h);
    let rect = Rect { x: 10, y: 10, width: 80, height: 80 };
    let key = 0xB124_3901u64;

    // Clear any prior cache state for this key.
    glass::clear_glass_cache();

    // Phase 1: cache a blur at radius 8.
    let (_clip1, _cached_r8) = glass::blurred_region_cached(key, &backdrop, w, h, rect, 8);

    // Phase 2: request the same key at radius 16 — must NOT return stale R8 pixels.
    let (clip2, cached_r16) = glass::blurred_region_cached(key, &backdrop, w, h, rect, 16);

    // Reference: fresh blur at radius 16 (no cache involved).
    let (fresh_clip, fresh_r16) = glass::blurred_region(&backdrop, w, h, rect, 16);

    assert_eq!(clip2.width, fresh_clip.width, "BL2439: clip width mismatch");
    assert_eq!(clip2.height, fresh_clip.height, "BL2439: clip height mismatch");
    assert_eq!(
        cached_r16.as_slice(),
        fresh_r16.as_slice(),
        "BL2439: cached blur at R=16 after R=8 must match fresh blur pixel-for-pixel"
    );
}

/// BL2439: reversing the radius direction (large → small) also produces
/// fresh-equivalent output, not stale large-radius pixels.
#[test]
fn bl2439_radius_decrease_produces_fresh_blur_pixels() {
    let (w, h) = (128u32, 128u32);
    let backdrop = make_backdrop(w, h);
    let rect = Rect { x: 10, y: 10, width: 80, height: 80 };
    let key = 0xB124_3902u64;

    glass::clear_glass_cache();

    // Cache at radius 20 first.
    let (_c1, _r20) = glass::blurred_region_cached(key, &backdrop, w, h, rect, 20);

    // Request radius 6 — must not return stale R=20 pixels.
    let (clip2, cached_r6) = glass::blurred_region_cached(key, &backdrop, w, h, rect, 6);
    let (fresh_clip, fresh_r6) = glass::blurred_region(&backdrop, w, h, rect, 6);

    assert_eq!(clip2.width, fresh_clip.width);
    assert_eq!(clip2.height, fresh_clip.height);
    assert_eq!(
        cached_r6.as_slice(),
        fresh_r6.as_slice(),
        "BL2439: cached blur at R=6 after R=20 must match fresh blur pixel-for-pixel"
    );
}

/// BL2439: requesting the same radius twice returns identical cached output
/// (cache hit path is correct).
#[test]
fn bl2439_same_radius_cache_hit_is_consistent() {
    let (w, h) = (128u32, 128u32);
    let backdrop = make_backdrop(w, h);
    let rect = Rect { x: 10, y: 10, width: 80, height: 80 };
    let key = 0xB124_3903u64;

    glass::clear_glass_cache();

    let (clip1, first) = glass::blurred_region_cached(key, &backdrop, w, h, rect, 12);
    let (clip2, second) = glass::blurred_region_cached(key, &backdrop, w, h, rect, 12);

    assert_eq!(clip1, clip2);
    assert_eq!(
        first.as_slice(),
        second.as_slice(),
        "BL2439: two cache hits at the same radius must return identical pixels"
    );
}

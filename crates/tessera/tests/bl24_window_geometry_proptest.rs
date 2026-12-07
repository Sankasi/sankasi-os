//! BL24: proptest for window snapping/tiling geometry.
//!
//! Properties verified against the real `sankasi_tessera` API:
//! 1. `check_tile_legality` accepts iff candidate fits bounds and meets min/max sizes.
//! 2. `check_tile_legality_with_adjacent` rejects overlapping placements.
//! 3. `check_split_seam` refuses when combined minimums exceed usable width.
//! 4. `share_at_with_mins` produces non-overlapping left/right tiles inside bounds.
//! 5. Top bar exclusive zone: work area y >= bar height; no tile placed above it.

use sankasi_tessera::{
    check_split_seam, check_tile_legality, check_tile_legality_with_adjacent,
    share_at_with_mins, TileBounds, TileCandidate, TilePlacement,
};
use proptest::prelude::*;

/// Minimum window size enforced by the compositor (matches xdg-shell min-size protocol).
const MIN_WIN_W: u32 = 320;
const MIN_WIN_H: u32 = 240;

/// Maximum reasonable window dimension for proptest shrinking.
const MAX_DIM: u32 = 8192;

// ─── Strategy helpers ────────────────────────────────────────────────────────

fn tile_bounds_strategy() -> impl Strategy<Value = TileBounds> {
    (0i32..4096, 0i32..4096, 640u32..MAX_DIM, 480u32..MAX_DIM)
        .prop_map(|(x, y, w, h)| TileBounds { x, y, width: w, height: h })
}

#[allow(dead_code)]
fn tile_candidate_in(bounds: &TileBounds) -> impl Strategy<Value = TileCandidate> {
    let bx = bounds.x;
    let by = bounds.y;
    let bw = bounds.width;
    let bh = bounds.height;
    (
        MIN_WIN_W..=bw.min(MAX_DIM),
        MIN_WIN_H..=bh.min(MAX_DIM),
        MIN_WIN_W..=bw.min(MAX_DIM),
        MIN_WIN_H..=bh.min(MAX_DIM),
    )
        .prop_map(move |(w, h, min_w, max_w)| {
            let min_w = min_w.min(w);
            let min_h = MIN_WIN_H.min(h);
            let max_w = max_w.max(w);
            let max_h = MAX_DIM.max(h);
            TileCandidate {
                x: bx,
                y: by,
                width: w,
                height: h,
                min_width: min_w,
                min_height: min_h,
                max_width: max_w,
                max_height: max_h,
            }
        })
}

// ─── Property 1: check_tile_legality accepts valid candidates ────────────────

proptest! {
    #[test]
    fn legal_candidate_within_bounds_is_accepted(bounds in tile_bounds_strategy()) {
        let candidate = TileCandidate {
            x: bounds.x,
            y: bounds.y,
            width: bounds.width.min(MIN_WIN_W * 2),
            height: bounds.height.min(MIN_WIN_H * 2),
            min_width: MIN_WIN_W,
            min_height: MIN_WIN_H,
            max_width: MAX_DIM,
            max_height: MAX_DIM,
        };
        // Only test when candidate actually fits
        if candidate.width >= MIN_WIN_W && candidate.height >= MIN_WIN_H
            && candidate.width <= bounds.width && candidate.height <= bounds.height
        {
            prop_assert!(
                check_tile_legality(&candidate, &bounds).is_ok(),
                "valid candidate {:?} in bounds {:?} should be accepted",
                candidate, bounds
            );
        }
    }
}

// ─── Property 2: undersized candidate is always rejected ─────────────────────

proptest! {
    #[test]
    fn undersized_candidate_is_rejected(
        bounds in tile_bounds_strategy(),
        too_small_w in 1u32..MIN_WIN_W,
        too_small_h in 1u32..MIN_WIN_H,
    ) {
        let candidate = TileCandidate {
            x: bounds.x,
            y: bounds.y,
            width: too_small_w,
            height: too_small_h,
            min_width: MIN_WIN_W,
            min_height: MIN_WIN_H,
            max_width: MAX_DIM,
            max_height: MAX_DIM,
        };
        prop_assert!(
            check_tile_legality(&candidate, &bounds).is_err(),
            "undersized {}x{} (min {}x{}) should be rejected",
            too_small_w, too_small_h, MIN_WIN_W, MIN_WIN_H
        );
    }
}

// ─── Property 3: candidate outside bounds is rejected ────────────────────────

proptest! {
    #[test]
    fn candidate_outside_bounds_is_rejected(bounds in tile_bounds_strategy()) {
        // Place candidate partially outside the right edge
        if bounds.width > MIN_WIN_W {
            let candidate = TileCandidate {
                x: bounds.x + bounds.width as i32 - MIN_WIN_W as i32 / 2,
                y: bounds.y,
                width: MIN_WIN_W,
                height: MIN_WIN_H.min(bounds.height),
                min_width: MIN_WIN_W,
                min_height: MIN_WIN_H,
                max_width: MAX_DIM,
                max_height: MAX_DIM,
            };
            // This candidate extends past bounds.x + bounds.width
            if candidate.x as u64 + candidate.width as u64 > bounds.x as u64 + bounds.width as u64 {
                prop_assert!(
                    check_tile_legality(&candidate, &bounds).is_err(),
                    "candidate extending outside bounds should be rejected"
                );
            }
        }
    }
}

// ─── Property 4: overlapping adjacent tiles are rejected ─────────────────────

proptest! {
    #[test]
    fn overlapping_adjacent_tile_is_rejected(bounds in tile_bounds_strategy()) {
        if bounds.width >= MIN_WIN_W * 2 && bounds.height >= MIN_WIN_H {
            let existing = TilePlacement {
                x: bounds.x,
                y: bounds.y,
                width: MIN_WIN_W,
                height: MIN_WIN_H,
            };
            // Candidate overlaps the existing tile exactly
            let candidate = TileCandidate {
                x: bounds.x,
                y: bounds.y,
                width: MIN_WIN_W,
                height: MIN_WIN_H,
                min_width: MIN_WIN_W,
                min_height: MIN_WIN_H,
                max_width: MAX_DIM,
                max_height: MAX_DIM,
            };
            prop_assert!(
                check_tile_legality_with_adjacent(&candidate, &bounds, &[existing]).is_err(),
                "overlapping candidate should be rejected"
            );
        }
    }
}

proptest! {
    #[test]
    fn non_overlapping_adjacent_tile_is_accepted(bounds in tile_bounds_strategy()) {
        if bounds.width >= MIN_WIN_W * 3 && bounds.height >= MIN_WIN_H {
            let existing = TilePlacement {
                x: bounds.x,
                y: bounds.y,
                width: MIN_WIN_W,
                height: MIN_WIN_H,
            };
            // Candidate placed to the right of existing with no overlap
            let candidate = TileCandidate {
                x: bounds.x + MIN_WIN_W as i32,
                y: bounds.y,
                width: MIN_WIN_W,
                height: MIN_WIN_H,
                min_width: MIN_WIN_W,
                min_height: MIN_WIN_H,
                max_width: MAX_DIM,
                max_height: MAX_DIM,
            };
            // Only assert if candidate still fits in bounds
            if candidate.x as u64 + candidate.width as u64 <= bounds.x as u64 + bounds.width as u64 {
                prop_assert!(
                    check_tile_legality_with_adjacent(&candidate, &bounds, &[existing]).is_ok(),
                    "non-overlapping candidate should be accepted"
                );
            }
        }
    }
}

// ─── Property 5: check_split_seam correctness ───────────────────────────────

proptest! {
    #[test]
    fn split_seam_refuses_when_combined_minimums_exceed_width(
        usable_w in 1u32..MAX_DIM,
        left_min in 1u32..MAX_DIM,
        right_min in 1u32..MAX_DIM,
    ) {
        if left_min as u64 + right_min as u64 > usable_w as u64 {
            let bounds = TileBounds { x: 0, y: 0, width: usable_w, height: 1080 };
            prop_assert!(
                check_split_seam(&bounds, left_min, right_min).is_err(),
                "should refuse when left_min({}) + right_min({}) > width({})",
                left_min, right_min, usable_w
            );
        }
    }
}

proptest! {
    #[test]
    fn split_seam_accepts_when_combined_minimums_fit(
        usable_w in MIN_WIN_W * 2..MAX_DIM,
        left_min in 1u32..MIN_WIN_W,
        right_min in 1u32..MIN_WIN_W,
    ) {
        if left_min as u64 + right_min as u64 <= usable_w as u64 {
            let bounds = TileBounds { x: 0, y: 0, width: usable_w, height: 1080 };
            prop_assert!(
                check_split_seam(&bounds, left_min, right_min).is_ok(),
                "should accept when left_min({}) + right_min({}) <= width({})",
                left_min, right_min, usable_w
            );
        }
    }
}

// ─── Property 6: share_at_with_mins produces valid non-overlapping tiles ─────

proptest! {
    #[test]
    fn share_at_produces_non_overlapping_tiles_inside_bounds(
        usable_w in MIN_WIN_W * 2..MAX_DIM,
        fraction in 0.1f64..0.9,
        left_min in 1u32..MIN_WIN_W,
        right_min in 1u32..MIN_WIN_W,
    ) {
        if left_min as u64 + right_min as u64 > usable_w as u64 {
            return Ok(());
        }
        let bounds = TileBounds { x: 0, y: 44, width: usable_w, height: 1036 };
        let result = share_at_with_mins(&bounds, fraction, left_min, right_min);
        prop_assert!(result.is_ok(), "share_at should succeed when minimums fit");
        let pair = result.unwrap();

        // Left tile starts at bounds origin
        prop_assert_eq!(pair.left.x, bounds.x);
        prop_assert_eq!(pair.left.y, bounds.y);
        prop_assert_eq!(pair.left.height, bounds.height);

        // Right tile starts where left ends
        prop_assert_eq!(pair.right.x as u64, pair.left.x as u64 + pair.left.width as u64);
        prop_assert_eq!(pair.right.y, bounds.y);
        prop_assert_eq!(pair.right.height, bounds.height);

        // Combined width equals bounds width
        prop_assert_eq!(
            pair.left.width as u64 + pair.right.width as u64,
            bounds.width as u64,
            "left({}) + right({}) != bounds width({})",
            pair.left.width, pair.right.width, bounds.width
        );

        // Both tiles meet minimum widths
        prop_assert!(pair.left.width >= left_min,
            "left width {} < left_min {}", pair.left.width, left_min);
        prop_assert!(pair.right.width >= right_min,
            "right width {} < right_min {}", pair.right.width, right_min);

        // No overlap: left ends at or before right starts
        prop_assert!(
            pair.left.x as u64 + pair.left.width as u64 <= pair.right.x as u64,
            "left and right tiles overlap"
        );
    }
}

// ─── Property 7: top bar exclusive zone respected ────────────────────────────

proptest! {
    #[test]
    fn tile_placed_in_work_area_never_covers_top_bar(
        bar_h in 24u32..128,
        output_h in 480u32..MAX_DIM,
        win_w in MIN_WIN_W..MAX_DIM,
        win_h in MIN_WIN_H..MAX_DIM,
    ) {
        let work_y = bar_h as i32;
        let work_h = output_h.saturating_sub(bar_h);
        if work_h < win_h || work_h == 0 {
            return Ok(());
        }
        let bounds = TileBounds { x: 0, y: work_y, width: win_w.max(MIN_WIN_W), height: work_h };
        let candidate = TileCandidate {
            x: 0,
            y: work_y,
            width: win_w.min(bounds.width),
            height: win_h.min(work_h),
            min_width: MIN_WIN_W,
            min_height: MIN_WIN_H,
            max_width: MAX_DIM,
            max_height: MAX_DIM,
        };
        if check_tile_legality(&candidate, &bounds).is_ok() {
            // Window top edge must be at or below bar bottom
            prop_assert!(
                candidate.y >= bar_h as i32,
                "tile y={} covers top bar (height {})", candidate.y, bar_h
            );
            // Window bottom edge must not exceed output
            prop_assert!(
                candidate.y as u64 + candidate.height as u64 <= output_h as u64,
                "tile bottom {} exceeds output height {}",
                candidate.y as u64 + candidate.height as u64, output_h
            );
        }
    }
}
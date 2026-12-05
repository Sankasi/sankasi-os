// SPDX-License-Identifier: Apache-2.0
//! Split view: two windows side by side that share one divider. The person drags the divider and both windows follow; closing one
//! gives the other the whole area again. Pane owns the pair and the ratio and asks for both geometries in one transaction.

use serde::{Deserialize, Serialize};

use crate::model::{Rect, WindowId};
use crate::protocol::Op;

/// The divider's width, logical pixels (the gap between the two windows; the drag handle is wider).
/// BL991: seamless 1 px divider between tiled windows (no gap, no overlap).
pub const DIVIDER: u32 = 1;
/// The narrowest either side may be, as a share of the width (per mille).
pub const MIN_SHARE: u16 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Split {
    pub left: WindowId,
    pub right: WindowId,
    /// The left window's share of the width less the divider, per mille.
    pub left_share: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Splits {
    pairs: Vec<Split>,
}

impl Split {
    /// The two rectangles inside `usable`: the left, the right, with the divider between them.
    pub fn rects(&self, usable: Rect) -> (Rect, Rect) {
        let inner = usable.width.saturating_sub(DIVIDER);
        let lw = (inner as u64 * self.left_share as u64 / 1000) as u32;
        let left = Rect {
            x: usable.x,
            y: usable.y,
            width: lw,
            height: usable.height,
        };
        let right = Rect {
            x: usable.x + (lw + DIVIDER) as i32,
            y: usable.y,
            width: inner - lw,
            height: usable.height,
        };
        (left, right)
    }

    /// The divider's rectangle: what the pointer grabs.
    pub fn divider(&self, usable: Rect) -> Rect {
        let (l, _) = self.rects(usable);
        Rect {
            x: l.x + l.width as i32,
            y: usable.y,
            width: DIVIDER,
            height: usable.height,
        }
    }

    /// The share that puts the divider's centre at `x`, kept between the minimum and its mirror.
    pub fn share_at(usable: Rect, x: i32) -> u16 {
        Self::pointer_share(usable, x).clamp(MIN_SHARE, 1000 - MIN_SHARE)
    }

    fn pointer_share(usable: Rect, x: i32) -> u16 {
        let inner = usable.width.saturating_sub(DIVIDER).max(1) as i64;
        let lw = (x as i64 - usable.x as i64 - DIVIDER as i64 / 2).clamp(0, inner);
        (lw * 1000 / inner) as u16
    }

    /// TS7: share clamped so neither side goes below its pixel minimum width.
    /// Returns `(clamped_share, limiting_side)` where `limiting_side` is `Some("left")` or `Some("right")`
    /// when a minimum prevented the raw share, or `None` when no clamping was needed.
    pub fn share_at_with_mins(
        usable: Rect,
        x: i32,
        left_min_w: u32,
        right_min_w: u32,
    ) -> (u16, Option<&'static str>) {
        let inner = usable.width.saturating_sub(DIVIDER).max(1);
        // Compare with the actual pointer, before applying the policy minimum,
        // so a refused drag still reports the side that stopped it. Round the
        // minima up so conversion back to whole pixels cannot undershoot them.
        let raw = Self::pointer_share(usable, x);
        let left_min_share = (left_min_w as u64 * 1000).div_ceil(inner as u64).min(1000) as u16;
        let right_min_share = (right_min_w as u64 * 1000).div_ceil(inner as u64).min(1000) as u16;
        let min_left = left_min_share.max(MIN_SHARE);
        let max_left = (1000u16.saturating_sub(right_min_share))
            .min(1000 - MIN_SHARE)
            .max(min_left);
        let clamped = raw.clamp(min_left, max_left);
        let limiting = if clamped != raw {
            if raw < min_left {
                Some("left")
            } else {
                Some("right")
            }
        } else {
            None
        };
        (clamped, limiting)
    }
}

impl Splits {
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    pub fn pairs(&self) -> &[Split] {
        &self.pairs
    }

    pub fn of(&self, id: WindowId) -> Option<&Split> {
        self.pairs.iter().find(|s| s.left == id || s.right == id)
    }

    pub fn partner(&self, id: WindowId) -> Option<WindowId> {
        self.of(id)
            .map(|s| if s.left == id { s.right } else { s.left })
    }

    /// Puts two windows side by side, `left` on the left, in equal halves. Either leaves a split it was in. False for one window.
    pub fn split(&mut self, left: WindowId, right: WindowId) -> bool {
        if left == right {
            return false;
        }
        self.remove(left);
        self.remove(right);
        self.pairs.push(Split {
            left,
            right,
            left_share: 500,
        });
        true
    }

    /// Ends the split `id` is in. True when there was one.
    pub fn remove(&mut self, id: WindowId) -> bool {
        let before = self.pairs.len();
        self.pairs.retain(|s| s.left != id && s.right != id);
        self.pairs.len() != before
    }

    /// Sets the left window's share (per mille, within the shares a divider may take) of the split `id` is in. False when `id` is in
    /// none or the share is already that.
    pub fn set_share(&mut self, id: WindowId, share: u16) -> bool {
        let share = share.clamp(MIN_SHARE, 1000 - MIN_SHARE);
        match self.pairs.iter_mut().find(|s| s.left == id || s.right == id) {
            Some(s) if s.left_share != share => {
                s.left_share = share;
                true
            }
            _ => false,
        }
    }

    /// Moves the divider of `id`'s split so its centre is at `x`. False when `id` is in none or it did not move.
    pub fn drag(&mut self, id: WindowId, usable: Rect, x: i32) -> bool {
        let share = Split::share_at(usable, x);
        match self
            .pairs
            .iter_mut()
            .find(|s| s.left == id || s.right == id)
        {
            Some(s) if s.left_share != share => {
                s.left_share = share;
                true
            }
            _ => false,
        }
    }

    /// Both geometries of `id`'s split in one transaction's ops (empty without a split).
    pub fn geometry_ops(&self, id: WindowId, usable: Rect) -> Vec<Op> {
        let Some(s) = self.of(id) else { return vec![] };
        let (l, r) = s.rects(usable);
        vec![
            Op::Geometry {
                id: s.left,
                rect: l,
            },
            Op::Geometry {
                id: s.right,
                rect: r,
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    include!("split_cx8_tests.rs");
    use super::*;

    #[test]
    fn pixel_minima_survive_share_rounding_and_report_the_refusing_side() {
        let u = Rect { x: 50, y: 20, width: 1000, height: 800 };
        for (pointer, side) in [(150, "left"), (1000, "right")] {
            let (share, limiting) = Split::share_at_with_mins(u, pointer, 200, 400);
            let (left, right) = Split { left: 1, right: 2, left_share: share }.rects(u);
            assert_eq!(limiting, Some(side));
            assert!(left.width >= 200, "left client must retain its pixel minimum");
            assert!(right.width >= 400, "right client must retain its pixel minimum");
            assert_eq!(left.width + DIVIDER + right.width, u.width);
        }
        assert_eq!(Split::share_at_with_mins(u, 550, 200, 400).1, None);
    }

    #[test]
    fn pixel_minimum_rounds_up_and_reports_both_refusal_edges() {
        let area = Rect { x: 50, y: 0, width: 1000, height: 800 };
        let (share, refusal) = Split::share_at_with_mins(area, 150, 200, 400);
        let split = Split { left: 1, right: 2, left_share: share };
        let (left, right) = split.rects(area);
        assert_eq!(refusal, Some("left"));
        assert!(left.width >= 200);
        assert!(right.width >= 400);
        let (share, refusal) = Split::share_at_with_mins(area, 1040, 100, 100);
        let split = Split { left: 1, right: 2, left_share: share };
        assert_eq!(refusal, Some("right"));
        assert_eq!(share, 1000 - MIN_SHARE);
        assert!(split.rects(area).1.width >= 100);
    }



    #[test]
    fn bl476_drag_reports_the_limit_and_respects_pixel_minima() {
        for (width, right_min) in [(1000, 401), (4001, 1001)] {
            let usable = Rect { x: 50, y: 20, width, height: 800 };
            for (x, limiting) in [
                (150, Some("left")),
                (usable.x + width as i32 - 100, Some("right")),
                (usable.x + width as i32 / 2, None),
            ] {
                let (share, side) = Split::share_at_with_mins(usable, x, 200, right_min);
                let split = Split { left: 1, right: 2, left_share: share };
                let (left, right) = split.rects(usable);
                assert_eq!(side, limiting, "pointer x={x}, width={width}");
                assert!(left.width >= 200, "left pane is {} px", left.width);
                assert!(right.width >= right_min, "right pane is {} px", right.width);
                assert_eq!(left.width + DIVIDER + right.width, usable.width);
            }
        }
    }

    #[test]
    fn minimum_widths_round_up_and_report_both_limits() {
        let usable = Rect { x: 37, y: 0, width: 1000, height: 800 };
        for (pointer, side) in [(usable.x + 100, "left"), (usable.x + 900, "right")] {
            let (share, limiting) = Split::share_at_with_mins(usable, pointer, 200, 400);
            let split = Split { left: 1, right: 2, left_share: share };
            let (left, right) = split.rects(usable);
            assert!(left.width >= 200, "left client minimum: {left:?}");
            assert!(right.width >= 400, "right client minimum: {right:?}");
            assert_eq!(limiting, Some(side));
            assert_eq!(left.width + DIVIDER + right.width, usable.width);
        }
    }

    #[test]
    fn dragging_past_minimum_reports_the_side_and_preserves_pixel_minimums() {
        let area = Rect { x: 0, y: 0, width: 1000, height: 800 };
        for (x, side) in [(100, "left"), (900, "right")] {
            let (share, limiting) = Split::share_at_with_mins(area, x, 200, 400);
            assert_eq!(limiting, Some(side));
            let split = Split { left: 1, right: 2, left_share: share };
            let (left, right) = split.rects(area);
            assert!(left.width >= 200, "left minimum: {left:?}");
            assert!(right.width >= 400, "right minimum: {right:?}");
            assert_eq!(left.width + DIVIDER + right.width, area.width);
        }
        assert_eq!(Split::share_at_with_mins(area, 500, 200, 400).1, None);
    }

    #[test]
    fn pixel_minima_survive_share_and_rectangle_rounding() {
        for width in [801, 1000, 1920, 3840] {
            let area = Rect { x: 37, y: 0, width, height: 800 };
            for x in [-100, 37, 137, 900, 5000] {
                let (share, _) = Split::share_at_with_mins(area, x, 201, 401);
                let (left, right) = Split { left: 1, right: 2, left_share: share }.rects(area);
                assert!(left.width >= 201, "width={width} x={x}: {left:?}");
                assert!(right.width >= 401, "width={width} x={x}: {right:?}");
                assert_eq!(left.width + right.width + DIVIDER, width);
            }
        }
    }

    #[test]
    fn the_generic_share_limit_reports_the_refusing_side() {
        let area = usable();
        assert_eq!(Split::share_at_with_mins(area, -100, 1, 1), (MIN_SHARE, Some("left")));
        assert_eq!(Split::share_at_with_mins(area, 5000, 1, 1), (1000 - MIN_SHARE, Some("right")));
    }

    fn usable() -> Rect {
        Rect { x: 0, y: 0, width: 1920, height: 1080 }
    }

    #[test]
    fn minimum_drag_refusal_preserves_both_clients_pixel_minima() {
        let area = Rect { x: 50, y: 32, width: 1000, height: 800 };
        for (x, side) in [(150, "left"), (950, "right")] {
            let (share, limiting) = Split::share_at_with_mins(area, x, 200, 400);
            let (left, right) = Split { left: 1, right: 2, left_share: share }.rects(area);
            assert_eq!(limiting, Some(side));
            assert!(left.width >= 200, "left client: {left:?}");
            assert!(right.width >= 400, "right client: {right:?}");
            assert_eq!(left.width + DIVIDER + right.width, area.width);
        }
        assert_eq!(Split::share_at_with_mins(area, 550, 200, 400).1, None);
    }

    #[test]
    fn dragging_the_divider_reports_the_minimum_and_honours_pixel_rounding() {
        let area = Rect { x: 17, y: 0, width: 1000, height: 800 };
        for (x, side) in [(17, "left"), (1017, "right")] {
            let (share, limiting) = Split::share_at_with_mins(area, x, 200, 400);
            let (left, right) = Split { left: 1, right: 2, left_share: share }.rects(area);
            assert_eq!(limiting, Some(side));
            assert!(left.width >= 200, "{left:?}");
            assert!(right.width >= 400, "{right:?}");
            assert_eq!(left.width + DIVIDER + right.width, area.width);
        }
    }

    /// BL991: adjacent tiled windows share a seamless 1 px divider with no gap or overlap. The left window's right edge
    /// (`l.x + l.width`) must equal the right window's left edge minus exactly `DIVIDER` pixels, and the two rects together
    /// plus the divider must span the full usable width with no pixel unaccounted for.
    #[test]
    fn bl991_seamless_divider_no_gap_no_overlap() {
        let mut splits = Splits::default();
        assert!(splits.split(1, 2));
        let s = splits.of(1).unwrap();
        let (l, r) = s.rects(usable());

        // No gap: left's right edge is exactly where the divider starts.
        assert_eq!(
            l.x + l.width as i32,
            r.x - DIVIDER as i32,
            "gap between left window and divider"
        );
        // No overlap: right window starts after the divider, not inside left's area.
        assert!(
            r.x >= l.x + l.width as i32 + DIVIDER as i32,
            "right window overlaps left or divider"
        );
        // Seamless: the divider occupies exactly DIVIDER pixels between the two windows.
        assert_eq!(
            r.x,
            l.x + l.width as i32 + DIVIDER as i32,
            "divider is not exactly {} px", DIVIDER
        );
        // Full coverage: left + divider + right == usable width, no pixel lost or doubled.
        assert_eq!(
            l.width + DIVIDER + r.width,
            usable().width,
            "tiled pair does not span the full usable width"
        );
    }

    /// BL991: the seam stays seamless at non-default shares (the drag moves the divider but never introduces a gap).
    #[test]
    fn bl991_seam_holds_at_asymmetric_shares() {
        let mut splits = Splits::default();
        splits.split(1, 2);
        let u = usable();
        for share in [MIN_SHARE, 350, 500, 650, 1000 - MIN_SHARE] {
            splits.set_share(1, share);
            let s = splits.of(1).unwrap();
            let (l, r) = s.rects(u);
            assert_eq!(
                l.x + l.width as i32 + DIVIDER as i32,
                r.x,
                "seam broken at left_share={}", share
            );
            assert_eq!(
                l.width + DIVIDER + r.width,
                u.width,
                "width not conserved at left_share={}", share
            );
        }
    }
}

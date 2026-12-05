//! Desktop pointer targets (§6). Visual glyphs may be smaller than their hit
//! area. Keep this separate from Rect::contains, which also clips/layouts content.
use crate::node::Rect;

pub const MIN_TARGET: f32 = 28.0;

pub fn target(rect: Rect) -> Rect {
    if ![rect.x, rect.y, rect.w, rect.h]
        .iter()
        .all(|v| v.is_finite())
        || rect.w <= 0.0
        || rect.h <= 0.0
    {
        return Rect::default();
    }
    let (w, h) = (rect.w.max(MIN_TARGET), rect.h.max(MIN_TARGET));
    let x = rect.x - (w - rect.w) / 2.0;
    let y = rect.y - (h - rect.h) / 2.0;
    // At the surface origin, put the added space inside the surface rather than
    // clipping a nominally 28px target to 22px. Negative scroll coordinates stay negative.
    Rect {
        x: if rect.x >= 0.0 { x.max(0.0) } else { x },
        y: if rect.y >= 0.0 { y.max(0.0) } else { y },
        w,
        h,
    }
}

pub fn contains(rect: Rect, x: f32, y: f32) -> bool {
    target(rect).contains(x, y)
}

pub fn rect_i32((x, y, w, h): (i32, i32, u32, u32)) -> (i32, i32, u32, u32) {
    let r = target(Rect {
        x: x as f32,
        y: y as f32,
        w: w as f32,
        h: h as f32,
    });
    let (x, y) = (r.x.floor() as i32, r.y.floor() as i32);
    (
        x,
        y,
        ((r.x + r.w).ceil() as i64 - x as i64).clamp(0, u32::MAX as i64) as u32,
        ((r.y + r.h).ceil() as i64 - y as i64).clamp(0, u32::MAX as i64) as u32,
    )
}

fn encloses(a: Rect, b: Rect) -> bool {
    a != b && a.x <= b.x && a.y <= b.y && a.x + a.w >= b.x + b.w && a.y + a.h >= b.y + b.h
}
fn distance(r: Rect, x: f32, y: f32) -> f32 {
    (x - x.clamp(r.x, r.x + r.w)).powi(2) + (y - y.clamp(r.y, r.y + r.h)).powi(2)
}

/// Resolve overlapping padded targets. A child (e.g. a tab's close button)
/// owns its padding inside a parent; a later overlay can still cover both. Otherwise, the nearest visible control
/// wins, so padding cannot steal a neighbour's painted pixels. Equal-distance
/// overlapping peers keep the usual last-drawn priority.
pub fn hit_index(rects: impl IntoIterator<Item = Rect>, x: f32, y: f32) -> Option<usize> {
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let mut best: Option<(usize, Rect)> = None;
    for (i, rect) in rects.into_iter().enumerate() {
        if !contains(rect, x, y) {
            continue;
        }
        let replace = match best {
            None => true,
            Some((_, previous)) if encloses(previous, rect) => true,
            Some((_, previous)) if encloses(rect, previous) => true,
            Some((_, previous)) => distance(rect, x, y) <= distance(previous, x, y),
        };
        if replace {
            best = Some((i, rect));
        }
    }
    best.map(|(i, _)| i)
}

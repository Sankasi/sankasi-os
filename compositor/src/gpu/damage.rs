//! Damage tracking for the layered GPU frame (owner PC, Vega 8 at 4K and 2x: the wallpaper alone cost 10 ms a frame, the
//! full-screen fill, with nothing on the desktop changing).
//!
//! A frame is a list of items (the background's shell surfaces, each window, each layer client above the windows, the
//! cursor), each with a key that changes when what it draws changes and the rectangle it occupies. The damage of a frame
//! is what differs from the frame before: for an item that changed, its old and new rectangles (a commit that changed only
//! some rows and columns: just those); for an item that came or went, its rectangle.
//!
//! The display buffers are drawn in turn, so the buffer being drawn holds a frame some frames back: its *age* (1: the
//! frame shown last, as `EGL_EXT_buffer_age` counts). It is drawn again where the last `age` frames' damage, this one's
//! included, lies. A buffer of unknown age (never drawn, older than the history, or a frame of unknown damage in
//! between) is drawn whole; a buffer the damage does not reach is not drawn at all.

use std::collections::VecDeque;

use crate::state::Rect;

/// Frames of damage kept: a buffer older than this is drawn whole.
const KEEP: usize = 8;
/// At most this many rectangles are drawn (each is a pass over the scene); more are merged.
pub const MAX_RECTS: usize = 4;

/// One thing in the frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Which thing (stable across frames).
    pub id: u64,
    /// Changes when what is drawn changes (including where).
    pub key: u64,
    /// What `key` was before the latest commit (for an item with none, `key` again).
    pub prev_key: u64,
    /// Where it is drawn (frame pixels).
    pub rect: Rect,
    /// When the only change since `prev_key` is one commit, the part of `rect` it changed.
    pub part: Option<Rect>,
}

/// What a frame draws again.
#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    /// Nothing: the buffer already shows the frame.
    Nothing,
    /// The whole frame.
    Full,
    /// These rectangles (clipped to the frame, few, not overlapping much).
    Rects(Vec<Rect>),
}

fn area(r: &Rect) -> u64 {
    r.width as u64 * r.height as u64
}

fn right(r: &Rect) -> i32 {
    r.x + r.width as i32
}

fn bottom(r: &Rect) -> i32 {
    r.y + r.height as i32
}

/// The smallest rectangle holding both.
pub fn bounding(a: Rect, b: Rect) -> Rect {
    let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
    let (x1, y1) = (right(&a).max(right(&b)), bottom(&a).max(bottom(&b)));
    Rect {
        x: x0,
        y: y0,
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
    }
}

pub fn contains(a: &Rect, b: &Rect) -> bool {
    a.x <= b.x && a.y <= b.y && right(a) >= right(b) && bottom(a) >= bottom(b)
}

/// `r` clipped to a `w` x `h` frame (possibly empty).
pub fn clip(r: Rect, w: u32, h: u32) -> Rect {
    let x0 = r.x.clamp(0, w as i32);
    let y0 = r.y.clamp(0, h as i32);
    let x1 = right(&r).clamp(0, w as i32);
    let y1 = bottom(&r).clamp(0, h as i32);
    Rect {
        x: x0,
        y: y0,
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
    }
}

/// `r` grown by `by` on every side.
pub fn grow(r: Rect, by: u32) -> Rect {
    Rect {
        x: r.x - by as i32,
        y: r.y - by as i32,
        width: r.width + 2 * by,
        height: r.height + 2 * by,
    }
}

/// Whether the two rectangles share a pixel.
pub fn touches(a: &Rect, b: &Rect) -> bool {
    a.width > 0
        && a.height > 0
        && b.width > 0
        && b.height > 0
        && a.x < right(b)
        && b.x < right(a)
        && a.y < bottom(b)
        && b.y < bottom(a)
}

/// `r` added to `list` (nothing for an empty one; nothing that is already inside; what it holds goes).
pub fn add(list: &mut Vec<Rect>, r: Rect) {
    if r.width == 0 || r.height == 0 || list.iter().any(|q| contains(q, &r)) {
        return;
    }
    list.retain(|q| !contains(&r, q));
    list.push(r);
}

/// Few rectangles that cover `list`: pieces that touch or would waste little as one are joined, then, while there are
/// more than `MAX_RECTS`, the pair that wastes least.
pub fn simplify(list: &[Rect]) -> Vec<Rect> {
    let mut v: Vec<Rect> = Vec::new();
    for r in list {
        add(&mut v, *r);
    }
    let waste = |a: &Rect, b: &Rect| area(&bounding(*a, *b)).saturating_sub(area(a) + area(b));
    loop {
        // pieces that overlap are joined first (the rectangles drawn never overlap: the cursor goes on top of each once),
        // then, while there are too many, the pair that wastes least
        let mut best: Option<(usize, usize, u64)> = None;
        let mut best_any: Option<(usize, usize, u64)> = None;
        for i in 0..v.len() {
            for j in i + 1..v.len() {
                let w = waste(&v[i], &v[j]);
                if best_any.is_none_or(|(_, _, bw)| w < bw) {
                    best_any = Some((i, j, w));
                }
                if touches(&v[i], &v[j]) && best.is_none_or(|(_, _, bw)| w < bw) {
                    best = Some((i, j, w));
                }
            }
        }
        let pick = best.or(if v.len() > MAX_RECTS { best_any } else { None });
        let Some((i, j, _)) = pick else { break };
        let b = bounding(v[i], v[j]);
        v.remove(j);
        v.remove(i);
        add(&mut v, b);
    }
    v
}

/// `parts` (from [`simplify`]) where one that reaches into any of `whole` takes it in whole. The parts still never overlap, so
/// each of `whole` lies inside one part or outside all of them.
pub fn take_in(mut parts: Vec<Rect>, whole: &[Rect]) -> Vec<Rect> {
    loop {
        let cut: Vec<Rect> = whole.iter().copied().filter(|w| parts.iter().any(|p| touches(p, w) && !contains(p, w))).collect();
        if cut.is_empty() {
            return parts;
        }
        parts.extend(cut);
        parts = simplify(&parts);
    }
}

/// What changed between two frames' item lists. Items are compared by position: an item at a place the other frame has
/// another in (a window raised, one that came or went) damages both.
pub fn diff(prev: &[Item], cur: &[Item]) -> Vec<Rect> {
    let mut out = Vec::new();
    for (_, r) in diff_by_item(prev, cur) {
        add(&mut out, r);
    }
    out
}

/// The same with the position in the current list of the item each rectangle comes from (0 for what came, went or moved
/// in the order: it counts as under everything), so a panel can tell what lies under it from what lies over it.
pub fn diff_by_item(prev: &[Item], cur: &[Item]) -> Vec<(usize, Rect)> {
    let mut out = Vec::new();
    for i in 0..prev.len().max(cur.len()) {
        match (prev.get(i), cur.get(i)) {
            (Some(p), Some(c)) if p.id == c.id => {
                if p.key == c.key && p.rect == c.rect {
                    continue;
                }
                if c.prev_key == p.key && p.rect == c.rect {
                    if let Some(part) = c.part {
                        out.push((i, part));
                        continue;
                    }
                }
                out.push((i, p.rect));
                out.push((i, c.rect));
            }
            (p, c) => {
                if let Some(p) = p {
                    out.push((0, p.rect));
                }
                if let Some(c) = c {
                    out.push((0, c.rect));
                }
            }
        }
    }
    out.retain(|(_, r)| r.width > 0 && r.height > 0);
    out
}

/// The damage of the frames last drawn, and for each display buffer the frame it was last brought up to.
#[derive(Debug, Default)]
pub struct History {
    /// Frames counted so far.
    frame: u64,
    /// Damage of the latest frames (newest last); None: unknown, the whole frame.
    ring: VecDeque<Option<Vec<Rect>>>,
    /// Per buffer: the frame it shows.
    shows: Vec<Option<u64>>,
}

impl History {
    /// Forget everything: every buffer is of unknown age (the scene was drawn some other way, or its size changed).
    pub fn reset(&mut self) {
        self.ring.clear();
        self.shows.clear();
    }

    /// A new frame with `damage` (None: unknown).
    pub fn push(&mut self, damage: Option<Vec<Rect>>) {
        self.frame += 1;
        self.ring.push_back(damage);
        while self.ring.len() > KEEP {
            self.ring.pop_front();
        }
    }

    /// The age of buffer `buf` for the frame just pushed: 1 when it shows the frame before, 0 when unknown.
    pub fn age(&self, buf: usize) -> usize {
        match self.shows.get(buf).copied().flatten() {
            Some(f) if f < self.frame => (self.frame - f) as usize,
            _ => 0,
        }
    }

    /// What buffer `buf` needs drawn for the frame just pushed, on a `w` x `h` screen, from its own age.
    pub fn plan(&self, buf: usize, w: u32, h: u32) -> Plan {
        self.plan_age(self.age(buf), w, h)
    }

    /// The same for a buffer of the given age (a driver that reports `EGL_EXT_buffer_age` gives it here; 0 is unknown).
    pub fn plan_age(&self, age: usize, w: u32, h: u32) -> Plan {
        if age == 0 || age > self.ring.len() {
            return Plan::Full;
        }
        let mut all: Vec<Rect> = Vec::new();
        for d in self.ring.iter().rev().take(age) {
            let Some(d) = d else { return Plan::Full };
            for r in d {
                add(&mut all, clip(*r, w, h));
            }
        }
        if all.is_empty() {
            return Plan::Nothing;
        }
        let v = simplify(&all);
        let covered: u64 = v.iter().map(area).sum();
        // most of the screen: one whole pass is cheaper than several scissored ones
        if covered * 4 >= (w as u64 * h as u64) * 3 {
            return Plan::Full;
        }
        Plan::Rects(v)
    }

    /// Buffer `buf` now shows the frame just pushed.
    pub fn drawn(&mut self, buf: usize) {
        if self.shows.len() <= buf {
            self.shows.resize(buf + 1, None);
        }
        self.shows[buf] = Some(self.frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, w: u32, h: u32) -> Rect {
        Rect {
            x,
            y,
            width: w,
            height: h,
        }
    }

    fn item(id: u64, key: u64, rect: Rect) -> Item {
        Item {
            id,
            key,
            prev_key: key,
            rect,
            part: None,
        }
    }

    #[test]
    fn an_unchanged_frame_has_no_damage() {
        let a = vec![item(1, 5, r(0, 0, 10, 10)), item(2, 6, r(20, 20, 5, 5))];
        assert!(diff(&a, &a.clone()).is_empty());
    }

    #[test]
    fn a_moved_item_damages_its_old_and_new_place() {
        let a = vec![item(1, 5, r(0, 0, 10, 10))];
        let b = vec![item(1, 6, r(50, 0, 10, 10))];
        assert_eq!(diff(&a, &b), vec![r(0, 0, 10, 10), r(50, 0, 10, 10)]);
    }

    #[test]
    fn a_commit_with_a_small_damage_damages_only_that() {
        let a = vec![item(1, 5, r(0, 0, 100, 100))];
        let mut c = item(1, 6, r(0, 0, 100, 100));
        c.prev_key = 5;
        c.part = Some(r(10, 20, 30, 4));
        assert_eq!(diff(&a, &[c.clone()]), vec![r(10, 20, 30, 4)]);
        // two commits since: the part is not the whole change
        c.prev_key = 4;
        assert_eq!(diff(&a, &[c]), vec![r(0, 0, 100, 100)]);
    }

    #[test]
    fn items_that_come_go_or_change_places_damage_their_rectangles() {
        let a = vec![item(1, 1, r(0, 0, 10, 10)), item(2, 2, r(100, 0, 10, 10))];
        let b = vec![item(2, 2, r(100, 0, 10, 10)), item(1, 1, r(0, 0, 10, 10))];
        let d = diff(&a, &b);
        assert!(d.contains(&r(0, 0, 10, 10)) && d.contains(&r(100, 0, 10, 10)));
        let c = vec![item(1, 1, r(0, 0, 10, 10))];
        assert_eq!(diff(&a, &c), vec![r(100, 0, 10, 10)]);
        assert_eq!(diff(&c, &a), vec![r(100, 0, 10, 10)]);
    }

    #[test]
    fn rectangles_are_joined_down_to_a_few() {
        let many: Vec<Rect> = (0..10).map(|i| r(i * 100, i * 50, 10, 10)).collect();
        assert!(simplify(&many).len() <= MAX_RECTS);
        // overlapping pieces become one (the rectangles drawn are disjoint)
        assert_eq!(
            simplify(&[r(0, 0, 10, 10), r(5, 0, 10, 10)]),
            vec![r(0, 0, 15, 10)]
        );
        let v = simplify(&[
            r(0, 0, 10, 10),
            r(8, 8, 10, 10),
            r(200, 0, 5, 5),
            r(0, 300, 5, 5),
        ]);
        for (i, a) in v.iter().enumerate() {
            for b in &v[i + 1..] {
                assert!(!touches(a, b), "{v:?}");
            }
        }
        // far apart small ones stay apart
        assert_eq!(simplify(&[r(0, 0, 10, 10), r(1000, 900, 10, 10)]).len(), 2);
    }

    #[test]
    fn age_one_draws_this_frames_damage_only() {
        let mut h = History::default();
        h.push(None);
        assert_eq!(h.plan(0, 1000, 1000), Plan::Full);
        h.drawn(0);
        h.push(Some(vec![r(5, 5, 10, 10)]));
        assert_eq!(h.age(0), 1);
        assert_eq!(h.plan(0, 1000, 1000), Plan::Rects(vec![r(5, 5, 10, 10)]));
    }

    #[test]
    fn age_two_accumulates_two_frames_of_damage() {
        let mut h = History::default();
        h.push(None);
        h.drawn(0);
        h.drawn(1);
        // frame 2 goes to buffer 0, frame 3 to buffer 1, frame 4 to buffer 0 again (age 2)
        h.push(Some(vec![r(0, 0, 10, 10)]));
        h.drawn(0);
        h.push(Some(vec![r(500, 500, 10, 10)]));
        h.drawn(1);
        h.push(Some(vec![r(200, 0, 10, 10)]));
        assert_eq!(h.age(0), 2);
        match h.plan(0, 1000, 1000) {
            Plan::Rects(v) => {
                for want in [r(500, 500, 10, 10), r(200, 0, 10, 10)] {
                    assert!(v.iter().any(|q| contains(q, &want)), "{v:?} lacks {want:?}");
                }
                assert!(
                    !v.iter().any(|q| touches(q, &r(0, 0, 10, 10))),
                    "frame 2's damage is already in buffer 0: {v:?}"
                );
            }
            p => panic!("{p:?}"),
        }
        // the explicit age gives the same plan, and age 3 reaches back to frame 2's damage too
        assert_eq!(h.plan_age(2, 1000, 1000), h.plan(0, 1000, 1000));
        match h.plan_age(3, 1000, 1000) {
            Plan::Rects(v) => assert!(v.iter().any(|q| touches(q, &r(0, 0, 10, 10)))),
            p => panic!("{p:?}"),
        }
    }

    #[test]
    fn unknown_age_or_unknown_damage_is_a_full_frame() {
        let mut h = History::default();
        h.push(Some(vec![r(0, 0, 1, 1)]));
        assert_eq!(h.plan_age(0, 100, 100), Plan::Full);
        assert_eq!(h.plan(3, 100, 100), Plan::Full, "a buffer never drawn");
        h.drawn(0);
        h.push(None);
        h.push(Some(vec![r(0, 0, 1, 1)]));
        assert_eq!(
            h.plan(0, 100, 100),
            Plan::Full,
            "a frame of unknown damage in between"
        );
        // older than the history
        for _ in 0..20 {
            h.push(Some(vec![]));
        }
        assert_eq!(h.plan(0, 100, 100), Plan::Full);
        h.reset();
        h.push(Some(vec![]));
        assert_eq!(h.plan(0, 100, 100), Plan::Full);
    }

    #[test]
    fn a_frame_nothing_changed_in_draws_nothing_and_a_huge_damage_draws_it_all() {
        let mut h = History::default();
        h.push(None);
        h.drawn(0);
        h.push(Some(vec![]));
        assert_eq!(h.plan(0, 100, 100), Plan::Nothing);
        h.drawn(0);
        h.push(Some(vec![r(0, 0, 100, 90)]));
        assert_eq!(h.plan(0, 100, 100), Plan::Full);
        // damage off the screen is nothing
        h.drawn(0);
        h.push(Some(vec![r(500, 500, 10, 10)]));
        assert_eq!(h.plan(0, 100, 100), Plan::Nothing);
    }
}

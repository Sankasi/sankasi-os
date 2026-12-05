//! BL3350: the motion of the bar launcher's folders, on the look-and-feel §9 tokens and nothing else.
//!
//! * a member dropped into a folder settles into the open panel: `fast`, 140 ms;
//! * the members left after one is dragged out reflow into their new places (the panel resizes with them): `base`, 220 ms,
//!   a layout adjustment and not a surface entering, so not `slow`;
//! * a folder whose last app is taken out goes away: `instant`, 80 ms.
//!
//! Reduce Motion cuts all three. The opening zoom of the panel is BL3349 (`slow`) and is not touched here. These are pure
//! timings and rects; `State` keeps the clocks and `draw` follows them.
use crate::launcher_grid as lg;
use crate::motion::{standard_ease, HOVER_FOCUS_MS, MINIMIZE_RESTORE_MS, PRESS_CLOSE_MS};
use std::time::Instant;

/// §9 `fast`: a member settling into an open folder.
pub const SETTLE_MS: f32 = HOVER_FOCUS_MS as f32;
/// §9 `base`: the members reflowing after one is dragged out.
pub const REFLOW_MS: f32 = MINIMIZE_RESTORE_MS as f32;
/// §9 `instant`: the folder going away with its last app.
pub const REMOVE_MS: f32 = PRESS_CLOSE_MS as f32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Settle,
    Reflow,
    Remove,
}

pub fn duration_ms(kind: Kind) -> f32 {
    match kind {
        Kind::Settle => SETTLE_MS,
        Kind::Reflow => REFLOW_MS,
        Kind::Remove => REMOVE_MS,
    }
}

/// Eased progress 0..1 after `elapsed_ms`; Reduce Motion is the end at once.
pub fn progress(kind: Kind, elapsed_ms: f32, reduce: bool) -> f32 {
    if reduce {
        return 1.0;
    }
    standard_ease((elapsed_ms / duration_ms(kind)).clamp(0.0, 1.0) as f64) as f32
}

pub type Rect = (f32, f32, f32, f32);

pub fn lerp_rect(a: Rect, b: Rect, p: f32) -> Rect {
    let l = |x: f32, y: f32| x + (y - x) * p;
    (l(a.0, b.0), l(a.1, b.1), l(a.2, b.2), l(a.3, b.3))
}

/// A member settling in starts a little small and grows to its size.
pub fn settle_scale(p: f32) -> f32 {
    0.9 + 0.1 * p.clamp(0.0, 1.0)
}

/// What is moving in the open folder: which kind, since when, and what the members looked like before.
#[derive(Clone, Debug)]
pub struct FolderMotion {
    pub kind: Kind,
    pub t0: Instant,
    /// Settle: the app that was dropped in.
    pub added: Option<String>,
    /// Reflow: for each member now, the place it had (None: it is new).
    pub from: Vec<Option<usize>>,
    /// Reflow: how many members the panel had.
    pub old_n: usize,
}

impl FolderMotion {
    /// `app_id` was dropped into the folder.
    pub fn settle(app_id: &str, now: Instant) -> FolderMotion {
        FolderMotion { kind: Kind::Settle, t0: now, added: Some(app_id.to_string()), from: vec![], old_n: 0 }
    }

    /// Members `old` became `new` (one was taken out): each remaining member moves from where it was.
    pub fn reflow(old: &[String], new: &[String], now: Instant) -> FolderMotion {
        FolderMotion { kind: Kind::Reflow, t0: now, added: None, from: new.iter().map(|id| old.iter().position(|o| o == id)).collect(), old_n: old.len() }
    }

    pub fn progress(&self, now: Instant, reduce: bool) -> f32 {
        progress(self.kind, now.saturating_duration_since(self.t0).as_secs_f32() * 1000.0, reduce)
    }

    pub fn active(&self, now: Instant, reduce: bool) -> bool {
        !reduce && now.saturating_duration_since(self.t0).as_secs_f32() * 1000.0 < duration_ms(self.kind)
    }
}

/// A folder that has just lost its last app: the empty panel that fades away.
#[derive(Clone, Debug)]
pub struct Closing {
    pub t0: Instant,
    pub name: String,
}

impl Closing {
    pub fn new(name: &str, now: Instant) -> Closing {
        Closing { t0: now, name: name.to_string() }
    }
    /// How much of the panel is left: 1 at the start, 0 after 80 ms.
    pub fn alpha(&self, now: Instant, reduce: bool) -> f32 {
        1.0 - progress(Kind::Remove, now.saturating_duration_since(self.t0).as_secs_f32() * 1000.0, reduce)
    }
    pub fn active(&self, now: Instant, reduce: bool) -> bool {
        !reduce && now.saturating_duration_since(self.t0).as_secs_f32() * 1000.0 < REMOVE_MS
    }
}

/// What the painter needs of a motion in flight: the kind, its eased progress, and what moved.
#[derive(Clone, Debug)]
pub struct MotionView {
    pub kind: Kind,
    pub p: f32,
    pub added: Option<String>,
    pub from: Vec<Option<usize>>,
    pub old_n: usize,
}

impl MotionView {
    pub fn of(m: &FolderMotion, now: Instant, reduce: bool) -> Option<MotionView> {
        m.active(now, reduce).then(|| MotionView { kind: m.kind, p: m.progress(now, reduce), added: m.added.clone(), from: m.from.clone(), old_n: m.old_n })
    }
}

/// The panel as drawn now: between the old size and the new one while the members reflow.
pub fn panel_at(pw: f32, ph: f32, n: usize, mv: Option<&MotionView>) -> Rect {
    let end = lg::folder_panel_rect(pw, ph, n);
    match mv {
        Some(m) if m.kind == Kind::Reflow => lerp_rect(lg::folder_panel_rect(pw, ph, m.old_n), end, m.p),
        _ => end,
    }
}

/// Member `i` as drawn now: while the members reflow it is between the place it had and the place it has.
pub fn member_rect_at(i: usize, pw: f32, ph: f32, n: usize, mv: Option<&MotionView>) -> Rect {
    let panel = lg::folder_panel_rect(pw, ph, n);
    let end = lg::folder_member_rect(i, panel);
    match mv {
        Some(m) if m.kind == Kind::Reflow => match m.from.get(i).copied().flatten() {
            Some(o) => lerp_rect(lg::folder_member_rect(o, lg::folder_panel_rect(pw, ph, m.old_n)), end, m.p),
            None => end,
        },
        _ => end,
    }
}

#[cfg(test)]
#[path = "launcher_motion_tests.rs"]
mod launcher_motion_tests;

#![cfg_attr(not(test), allow(dead_code))]
//! Keeping the toast stack clear of an open top-bar popover. The bar writes the popover's rectangle (logical px) to
//! `$XDG_RUNTIME_DIR/sankasi/bar-popover-rect` as `{"namespace":"sankasi-user-menu","x":1637,"y":32,"w":280,"h":311}` while a
//! popover is open and removes the file when it closes. The toast surface is anchored top-right; if the cards would overlap the
//! popover, the stack moves to its left (or below it when there is no room), gliding there with the motion tokens, and returns
//! when the file goes.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::time::{Duration, Instant};

/// Gap between the stack and the popover.
pub const GAP: i32 = 8;
/// Space inside the toast surface around the cards (layer_ui's MARGIN).
pub const INNER: i32 = 16;
/// The glide, ms: `motion.duration.fast`.
pub const GLIDE_MS: u64 = 140;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Parse the bar's file (None for anything unreadable or empty).
pub fn parse(text: &str) -> Option<PopRect> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let g = |k: &str| v.get(k).and_then(|n| n.as_f64()).map(|n| n.round() as i32);
    let r = PopRect { x: g("x")?, y: g("y")?, w: g("w")?, h: g("h")? };
    (r.w > 0 && r.h > 0).then_some(r)
}

/// The popover the bar has open now, if any.
pub fn read_rect() -> Option<PopRect> {
    let rt = std::env::var("XDG_RUNTIME_DIR").ok()?;
    parse(&std::fs::read_to_string(std::path::Path::new(&rt).join("sankasi/bar-popover-rect")).ok()?)
}

/// The margins (top, right) the anchored surface needs so its cards clear `pop`. The surface is `surface_w` x `surface_h` and
/// rests `bar_h` below the top and flush right (margins `(bar_h, 0)`); its cards sit `INNER` inside it.
pub fn margins(pop: Option<PopRect>, screen_w: i32, surface_w: i32, surface_h: i32, bar_h: i32) -> (i32, i32) {
    let rest = (bar_h, 0);
    let Some(p) = pop else { return rest };
    // the cards' box at rest
    let (cl, cr) = (screen_w - surface_w + INNER, screen_w - INNER);
    let (ct, cb) = (bar_h + INNER, bar_h + surface_h - INNER);
    let overlaps = p.x < cr && p.x + p.w > cl && p.y < cb && p.y + p.h > ct;
    if !overlaps {
        return rest;
    }
    // to its left: the cards' right edge `GAP` before the popover; the surface edge is INNER beyond that
    let right = screen_w - p.x + GAP - INNER;
    if screen_w - right - surface_w >= 0 && p.x - GAP - (surface_w - 2 * INNER) >= GAP {
        return (bar_h, right.max(0));
    }
    // no room beside it: below it
    (p.y + p.h + GAP - INNER, 0)
}

/// The primary output's logical width from the compositor's inspect report (None when it cannot be read).
pub fn screen_logical_width() -> Option<i32> {
    use std::io::Read;
    let rt = std::env::var("XDG_RUNTIME_DIR").ok()?;
    let mut s = std::os::unix::net::UnixStream::connect(std::path::Path::new(&rt).join("sankasi/compositor.sock")).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).ok()?;
    width_from_report(&buf)
}

pub fn width_from_report(report: &[u8]) -> Option<i32> {
    let v: serde_json::Value = serde_json::from_slice(report).ok()?;
    let w = v.pointer("/output/logical_w").or_else(|| v.pointer("/outputs/0/logical_w"))?.as_f64()?;
    (w > 0.0).then_some(w.round() as i32)
}

fn ease(t: f64) -> f64 {
    // standard ease-out for a margin glide (the shell's standard curve, cubic out here)
    1.0 - (1.0 - t).powi(3)
}

/// The margins gliding from where they were to where they now should be.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    from: (i32, i32),
    to: (i32, i32),
    started: Instant,
}

impl Glide {
    pub fn at_rest(m: (i32, i32), now: Instant) -> Self {
        Glide { from: m, to: m, started: now }
    }
    pub fn target(&self) -> (i32, i32) {
        self.to
    }
    /// The margins now.
    pub fn current(&self, now: Instant, reduce_motion: bool) -> (i32, i32) {
        if reduce_motion || self.from == self.to {
            return self.to;
        }
        let t = (now.saturating_duration_since(self.started).as_secs_f64() / Duration::from_millis(GLIDE_MS).as_secs_f64()).min(1.0);
        let e = ease(t);
        let l = |a: i32, b: i32| (a as f64 + (b - a) as f64 * e).round() as i32;
        (l(self.from.0, self.to.0), l(self.from.1, self.to.1))
    }
    pub fn running(&self, now: Instant, reduce_motion: bool) -> bool {
        !reduce_motion && self.from != self.to && now.saturating_duration_since(self.started) < Duration::from_millis(GLIDE_MS)
    }
    /// Head for `to`: from where the margins are now (a glide in progress turns round smoothly). No glide when `instant`
    /// (nothing is on screen to see it move).
    pub fn retarget(&mut self, to: (i32, i32), now: Instant, reduce_motion: bool, instant: bool) {
        if to == self.to {
            return;
        }
        let here = self.current(now, reduce_motion);
        self.from = if instant { to } else { here };
        self.to = to;
        self.started = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SW: i32 = 380;
    const SH: i32 = 296;
    const USER: PopRect = PopRect { x: 1637, y: 32, w: 280, h: 311 };

    #[test]
    fn the_bars_file_parses() {
        assert_eq!(parse(r#"{"namespace":"sankasi-user-menu","x":1637,"y":32,"w":280,"h":311}"#), Some(USER));
        assert_eq!(parse(r#"{"x":10.4,"y":32,"w":280.6,"h":311}"#).map(|r| (r.x, r.w)), Some((10, 281)));
        assert_eq!(parse(r#"{"x":1,"y":2,"w":0,"h":5}"#), None, "an empty rectangle");
        assert_eq!(parse("{}"), None);
        assert_eq!(parse("not json"), None);
    }

    #[test]
    fn no_popover_or_one_that_does_not_reach_the_cards_leaves_the_stack_at_rest() {
        assert_eq!(margins(None, 1920, SW, SH, 28), (28, 0));
        // a popover on the left of the bar (the app menu) is nowhere near the cards
        assert_eq!(margins(Some(PopRect { x: 40, y: 32, w: 240, h: 300 }), 1920, SW, SH, 28), (28, 0));
        // one that ends above the cards' top (a short tooltip-like popover)
        assert_eq!(margins(Some(PopRect { x: 1700, y: 28, w: 200, h: 12 }), 1920, SW, SH, 28), (28, 0));
        // one far below the stack
        assert_eq!(margins(Some(PopRect { x: 1700, y: 500, w: 200, h: 200 }), 1920, SW, SH, 28), (28, 0));
    }

    #[test]
    fn a_popover_over_the_cards_moves_the_stack_to_its_left() {
        let (top, right) = margins(Some(USER), 1920, SW, SH, 28);
        assert_eq!(top, 28, "stays at the top");
        // the cards' right edge (surface right - 16) is 8 px before the popover
        let cards_right = 1920 - right - INNER;
        assert_eq!(cards_right, USER.x - GAP);
        // and so the cards no longer overlap it
        let cards_left = 1920 - right - SW + INNER;
        assert!(cards_right <= USER.x && cards_left >= 0);
    }

    #[test]
    fn with_no_room_on_the_left_it_goes_below() {
        // a popover that starts at x = 200 on a 1000 px screen leaves 200 - 8 px: no room for 348 px cards
        let pop = PopRect { x: 200, y: 32, w: 780, h: 300 };
        let (top, right) = margins(Some(pop), 1000, SW, SH, 28);
        assert_eq!(right, 0);
        assert_eq!(top, 32 + 300 + GAP - INNER, "the cards start 8 px under it");
    }

    #[test]
    fn the_stack_glides_over_140_ms_and_turns_round_smoothly() {
        let t0 = Instant::now();
        let mut g = Glide::at_rest((28, 0), t0);
        g.retarget((28, 275), t0, false, false);
        assert_eq!(g.current(t0, false), (28, 0));
        let mid = g.current(t0 + Duration::from_millis(40), false);
        assert!(mid.1 > 0 && mid.1 < 275, "{mid:?}");
        assert!(g.running(t0 + Duration::from_millis(40), false));
        assert_eq!(g.current(t0 + Duration::from_millis(GLIDE_MS), false), (28, 275));
        assert!(!g.running(t0 + Duration::from_millis(GLIDE_MS), false));
        // sent back half way: it starts from where it is, not from the old end
        let t1 = t0 + Duration::from_millis(50);
        let here = g.current(t1, false);
        g.retarget((28, 0), t1, false, false);
        assert_eq!(g.current(t1, false), here);
        assert_eq!(g.current(t1 + Duration::from_millis(GLIDE_MS), false), (28, 0));
        // Reduce motion and an empty screen: no glide
        let mut r = Glide::at_rest((28, 0), t0);
        r.retarget((28, 275), t0, true, false);
        assert_eq!(r.current(t0, true), (28, 275));
        let mut i = Glide::at_rest((28, 0), t0);
        i.retarget((28, 275), t0, false, true);
        assert_eq!(i.current(t0, false), (28, 275), "nothing on screen: it just is there");
    }

    #[test]
    fn the_screen_width_comes_from_the_inspect_report() {
        assert_eq!(width_from_report(br#"{"output":{"logical_w":1920,"logical_h":1080}}"#), Some(1920));
        assert_eq!(width_from_report(br#"{"outputs":[{"logical_w":2560}]}"#), Some(2560));
        assert_eq!(width_from_report(b"{}"), None);
        assert_eq!(width_from_report(b"junk"), None);
    }
}

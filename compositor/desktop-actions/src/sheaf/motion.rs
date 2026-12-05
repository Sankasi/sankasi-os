//! Desktop sheaf motion bound to the state machine and the arc (desktop-sheaf.md section 5). Pure: given the machine's
//! state and elapsed time, the arc layout and where each card starts (the stack), it returns every card's pose. The
//! curves, timings and stagger come from the motion crate's `sheaf` tokens; nothing here repeats a number.

use super::arc::{ArcLayout, Point};
use super::state::{SheafMachine, SheafState};
use sankasi_motion::sheaf as tokens;

/// One card on screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardPose {
    pub index: usize,
    /// card centre, desktop points
    pub centre: Point,
    /// the card's rotation about its own centre, degrees: the arc's fan, zero for the card on the bisector
    pub rotation_deg: f64,
    pub opacity: f64,
}

/// The tablet's drawn scale and opacity (section 5.3): it contracts while the arc is open, it does not vanish.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabletPose {
    pub scale: f64,
    pub opacity: f64,
}

/// Everything the sheaf draws this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct SheafFrame {
    pub cards: Vec<CardPose>,
    pub tablet: TabletPose,
}

/// How far each backing edge sits from the one in front of it, points (desktop-sheaf.md section 3; the same number as the
/// tablet's `BACKING_OFFSET`, checked against it by a test in the compositor).
pub const BACKING_OFFSET_PT: f64 = 3.0;

/// Where card `i` starts (and returns to): the centre of the tablet's `i`-th backing edge (section 5.2), edge 0 being the
/// face. Edge `i` sits `3 * i` points above the face and is narrower on both sides, so its centre is `1.5 * i` points
/// above the face centre; past the third edge the stack continues at the same pitch, so no two cards ever coincide.
pub fn stack_position(face_centre: Point, i: usize) -> Point {
    Point { x: face_centre.x, y: face_centre.y - BACKING_OFFSET_PT / 2.0 * i as f64 }
}

/// [`stack_position`] for `n` cards.
pub fn stack_positions(face_centre: Point, n: usize) -> Vec<Point> {
    (0..n).map(|i| stack_position(face_centre, i)).collect()
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    Point { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t }
}

/// The poses of the sheaf's cards for the machine's current state. `from[i]` is where card `i` starts (and returns to):
/// its place in the stack. Gathered draws no cards; Unfurled draws them all in place.
pub fn sample(machine: &SheafMachine, layout: &ArcLayout, from: &[Point]) -> SheafFrame {
    if machine.reduced_motion() {
        return sample_reduced(machine, layout);
    }
    let n = layout.cards.len();
    assert!(from.len() >= n, "one stack position per card");
    let t = machine.elapsed_ms() as f64;
    let unfurled = match machine.state() {
        SheafState::Gathered => 0.0,
        SheafState::Unfurled => 1.0,
        SheafState::Unfurling => tokens::tablet_unfurled_fraction(tokens::Direction::Unfurl, t),
        SheafState::Gathering => tokens::tablet_unfurled_fraction(tokens::Direction::Gather, t),
    };
    let (scale, opacity) = tokens::tablet_pose(unfurled);
    let tablet = TabletPose { scale, opacity };
    let (dir, t) = match machine.state() {
        SheafState::Gathered => return SheafFrame { cards: Vec::new(), tablet },
        SheafState::Unfurled => (tokens::Direction::Unfurl, f64::INFINITY),
        SheafState::Unfurling => (tokens::Direction::Unfurl, t),
        SheafState::Gathering => (tokens::Direction::Gather, t),
    };
    let cards = layout
        .cards
        .iter()
        .map(|c| {
            let p = tokens::card_progress(dir, c.index, n, t);
            CardPose {
                index: c.index,
                centre: lerp(from[c.index], c.centre, p),
                rotation_deg: (c.angle_deg - layout.bisector.angle_deg()) * p,
                opacity: tokens::card_opacity(dir, c.index, n, t),
            }
        })
        .collect();
    SheafFrame { cards, tablet }
}

/// Reduce motion (section 5.5): every card at its final position and rotation from the first frame, cross-fading over
/// 140 ms with no stagger; the tablet keeps scale 1.00 and opacity 1.00. Rotation is geometry, not motion, so it stays.
fn sample_reduced(machine: &SheafMachine, layout: &ArcLayout) -> SheafFrame {
    let t = machine.elapsed_ms() as f64;
    let tablet = TabletPose { scale: 1.0, opacity: 1.0 };
    let opacity = match machine.state() {
        SheafState::Gathered => return SheafFrame { cards: Vec::new(), tablet },
        SheafState::Unfurled => 1.0,
        SheafState::Unfurling => tokens::reduced_card_opacity(tokens::Direction::Unfurl, t),
        SheafState::Gathering => tokens::reduced_card_opacity(tokens::Direction::Gather, t),
    };
    let cards = layout
        .cards
        .iter()
        .map(|c| CardPose { index: c.index, centre: c.centre, rotation_deg: c.angle_deg - layout.bisector.angle_deg(), opacity })
        .collect();
    SheafFrame { cards, tablet }
}

#[cfg(test)]
mod tests {
    use super::super::arc::{layout, Rect};
    use super::super::state::Intent;
    use super::*;

    const PITCH: f64 = 96.0;

    fn arc(n: usize) -> (Point, ArcLayout) {
        let anchor = Point { x: 960.0, y: 700.0 };
        (anchor, layout(anchor, Rect::new(0.0, 0.0, 1920.0, 1080.0), PITCH, n))
    }

    fn dist(a: Point, b: Point) -> f64 {
        ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
    }

    /// Run the machine at `hz` until it rests, calling `each` with the frame time (ms) and the pose frame. Returns the
    /// time of the first frame at which the machine is at rest.
    fn run(m: &mut SheafMachine, l: &ArcLayout, from: &[Point], hz: u32, mut each: impl FnMut(f64, &SheafFrame)) -> f64 {
        let mut prev_ms = 0u64;
        for k in 1.. {
            let now_ms = (k as f64 * 1000.0 / hz as f64).round() as u64;
            m.tick((now_ms - prev_ms) as u32);
            prev_ms = now_ms;
            each(now_ms as f64, &sample(m, l, from));
            if !m.is_transitioning() {
                return now_ms as f64;
            }
            assert!(k < 10_000);
        }
        unreachable!()
    }

    #[test]
    fn unfurl_and_gather_take_base_plus_capped_stagger_at_60_and_120_hz() {
        for hz in [60u32, 120] {
            let frame = 1000.0 / hz as f64;
            for n in [2usize, 5, 8, 12] {
                let (anchor, l) = arc(n);
                let from = vec![anchor; n];
                let mut m = SheafMachine::new();
                m.set_cards(n);
                let unfurl = 260.0 + (7.0 * (n as f64 - 1.0)).min(70.0);
                let gather = 190.0 + (5.0 * (n as f64 - 1.0)).min(50.0);
                assert_eq!(m.transition_ms(Intent::Unfurl) as f64, unfurl, "n={n}");
                assert_eq!(m.transition_ms(Intent::Gather) as f64, gather, "n={n}");
                m.toggle();
                let done = run(&mut m, &l, &from, hz, |_, _| {});
                assert!(done >= unfurl && done < unfurl + frame + 1.0, "{hz} Hz n={n}: unfurl finished at {done}, wanted {unfurl}");
                assert_eq!(m.state(), SheafState::Unfurled);
                m.toggle();
                let t_end = run(&mut m, &l, &from, hz, |_, _| {});
                assert!(t_end >= gather && t_end < gather + frame + 1.0, "{hz} Hz n={n}: gather finished at {t_end}, wanted {gather}");
                assert_eq!(m.state(), SheafState::Gathered);
                // gather is faster than unfurl
                assert!(gather < unfurl);
            }
        }
    }

    #[test]
    fn no_card_passes_its_final_radius_in_any_frame() {
        for hz in [60u32, 120] {
            for n in [2usize, 7, 12] {
                let (anchor, l) = arc(n);
                let from = vec![anchor; n];
                let mut m = SheafMachine::new();
                m.set_cards(n);
                m.toggle();
                let mut last = vec![0.0f64; n];
                run(&mut m, &l, &from, hz, |t, f| {
                    for c in &f.cards {
                        let d = dist(anchor, c.centre);
                        assert!(d <= l.radius + 1e-9, "{hz} Hz n={n} t={t} card {}: {d} > {}", c.index, l.radius);
                        assert!(d + 1e-9 >= last[c.index], "card {} moved back while unfurling at t={t}", c.index);
                        last[c.index] = d;
                    }
                });
                // at rest every card is exactly in place
                let f = sample(&m, &l, &from);
                for (c, want) in f.cards.iter().zip(&l.cards) {
                    assert!(dist(c.centre, want.centre) < 1e-9);
                }
                // and the same while gathering
                m.toggle();
                run(&mut m, &l, &from, hz, |t, f| {
                    for c in &f.cards {
                        assert!(dist(anchor, c.centre) <= l.radius + 1e-9, "gather overshoot at t={t}");
                    }
                });
            }
        }
    }

    #[test]
    fn stagger_runs_in_order_and_the_gather_reverses_it() {
        let n = 6;
        let (anchor, l) = arc(n);
        let from = vec![anchor; n];
        let mut m = SheafMachine::new();
        m.set_cards(n);
        m.toggle();
        m.tick(40);
        let f = sample(&m, &l, &from);
        let travelled: Vec<f64> = f.cards.iter().map(|c| dist(anchor, c.centre)).collect();
        assert!(travelled.windows(2).all(|w| w[0] > w[1]), "earlier cards are further along: {travelled:?}");
        m.tick(10_000);
        m.toggle();
        m.tick(40);
        let f = sample(&m, &l, &from);
        let left: Vec<f64> = f.cards.iter().map(|c| l.radius - dist(anchor, c.centre)).collect();
        assert!(left.windows(2).all(|w| w[0] < w[1]), "the last card goes first when gathering: {left:?}");
    }

    #[test]
    fn cards_are_dealt_from_the_backing_edges_and_never_coincide() {
        for hz in [60u32, 120] {
            for n in [2usize, 6, 12] {
                let (anchor, l) = arc(n);
                let face = Point { x: anchor.x, y: anchor.y };
                let from = stack_positions(face, n);
                let mut m = SheafMachine::new();
                m.set_cards(n);
                m.toggle();
                // frame 0: the machine has just started
                let f0 = sample(&m, &l, &from);
                assert_eq!(f0.cards.len(), n);
                for (i, c) in f0.cards.iter().enumerate() {
                    assert_eq!(c.centre, from[i], "card {i} starts at backing edge {i}");
                    assert_eq!(c.opacity, 0.0);
                }
                // no frame has two coincident cards, from the first frame to the last
                let mut frames = 0;
                run(&mut m, &l, &from, hz, |t, f| {
                    frames += 1;
                    for a in 0..n {
                        for b in a + 1..n {
                            assert!(dist(f.cards[a].centre, f.cards[b].centre) > 0.5, "{hz} Hz n={n} t={t}: cards {a} and {b} coincide");
                        }
                    }
                });
                assert!(frames > 10);
                // gathering starts from the arc and ends on the stack: both ends have n distinct cards (the gather curve and
                // stagger differ from the unfurl, so mid-gather paths are not an exact reversal of the deal)
                m.toggle();
                let first = sample(&m, &l, &from);
                for a in 0..n {
                    for b in a + 1..n {
                        assert!(dist(first.cards[a].centre, first.cards[b].centre) > 0.5);
                    }
                }
                m.tick(10_000);
                assert_eq!(m.state(), SheafState::Gathered);
            }
        }
    }

    #[test]
    fn opacity_in_the_frame_sequence_follows_the_ramp() {
        let n = 5;
        let (anchor, l) = arc(n);
        let from = stack_positions(anchor, n);
        let mut m = SheafMachine::new();
        m.set_cards(n);
        m.toggle();
        // card 0 starts at once: 45 percent of 260 ms is 117 ms
        m.tick(117);
        let f = sample(&m, &l, &from);
        assert_eq!(f.cards[0].opacity, 1.0);
        m.toggle();
        let mut m = SheafMachine::new();
        m.set_cards(n);
        m.toggle();
        m.tick(58); // 22.3 percent
        let f = sample(&m, &l, &from);
        assert!((f.cards[0].opacity - 0.5).abs() < 0.05, "{}", f.cards[0].opacity);
        // the last card, delayed by 28 ms, is behind
        assert!(f.cards[n - 1].opacity < f.cards[0].opacity);
    }

    #[test]
    fn the_tablet_is_055_scale_and_030_opacity_while_unfurled_and_1_when_gathered() {
        let n = 5;
        let (anchor, l) = arc(n);
        let from = stack_positions(anchor, n);
        let mut m = SheafMachine::new();
        m.set_cards(n);
        assert_eq!(sample(&m, &l, &from).tablet, TabletPose { scale: 1.0, opacity: 1.0 });
        m.toggle();
        let mut prev = 1.0;
        run(&mut m, &l, &from, 60, |_, f| {
            assert!(f.tablet.scale <= prev + 1e-12 && f.tablet.scale >= 0.55 - 1e-9, "contracts monotonically, never past 0.55");
            assert!(f.tablet.opacity >= 0.30 - 1e-9, "never vanishes");
            prev = f.tablet.scale;
        });
        let f = sample(&m, &l, &from);
        assert!((f.tablet.scale - 0.55).abs() < 1e-9 && (f.tablet.opacity - 0.30).abs() < 1e-9);
        m.toggle();
        run(&mut m, &l, &from, 60, |_, f| assert!(f.tablet.scale >= 0.55 - 1e-9));
        assert_eq!(sample(&m, &l, &from).tablet, TabletPose { scale: 1.0, opacity: 1.0 });
    }

    #[test]
    fn reduce_motion_cards_are_final_from_frame_0_and_cross_fade_over_140_ms() {
        for hz in [60u32, 120] {
            for n in [2usize, 6, 12] {
                let (anchor, l) = arc(n);
                let from = stack_positions(anchor, n);
                let mut m = SheafMachine::new();
                m.set_cards(n);
                m.set_reduced_motion(true);
                m.toggle();
                // the transition is the cross-fade, whatever the card count (stagger 0)
                assert_eq!(m.transition_ms(Intent::Unfurl), 140);
                // frame 0
                let f0 = sample(&m, &l, &from);
                for (c, want) in f0.cards.iter().zip(&l.cards) {
                    assert_eq!(c.centre, want.centre, "card {} at its final position", c.index);
                    assert!((c.rotation_deg - (want.angle_deg - l.bisector.angle_deg())).abs() < 1e-12, "rotation applied at frame 0");
                    assert_eq!(c.opacity, 0.0);
                }
                let mut prev = 0.0;
                let end = run(&mut m, &l, &from, hz, |t, f| {
                    for c in &f.cards {
                        assert_eq!(c.centre, l.cards[c.index].centre, "no interpolation at t={t}");
                        assert!((c.opacity - f.cards[0].opacity).abs() < 1e-12, "stagger 0: every card has the same opacity");
                    }
                    let o = f.cards[0].opacity;
                    assert!(o >= prev - 1e-12, "opacity only rises");
                    // linear in time: opacity = t / 140
                    assert!((o - (t / 140.0).min(1.0)).abs() < 1e-9, "t={t}: {o}");
                    prev = o;
                    assert_eq!(f.tablet, TabletPose { scale: 1.0, opacity: 1.0 }, "the tablet does not contract");
                });
                assert!(end >= 140.0 && end < 140.0 + 1000.0 / hz as f64 + 1.0, "{hz} Hz: finished at {end}");
                assert_eq!(prev, 1.0);
                // gathering fades out at the final positions
                m.toggle();
                let g0 = sample(&m, &l, &from);
                assert!(g0.cards.iter().all(|c| c.opacity == 1.0 && c.centre == l.cards[c.index].centre));
                run(&mut m, &l, &from, hz, |_, f| assert!(f.cards.iter().all(|c| c.centre == l.cards[c.index].centre)));
                assert!(sample(&m, &l, &from).cards.is_empty());
            }
        }
    }

    /// BL2061: toggling Reduce Motion while the arc is open does not change
    /// the current open state, but the next gather→unfurl transition uses
    /// 140 ms cross-fade with no stagger, tablet stays at scale 1.0, and
    /// rotation is preserved.
    #[test]
    fn bl2061_reduced_motion_toggle_while_open_applies_to_next_transition() {
        for n in [4usize, 8] {
            let (anchor, l) = arc(n);
            let from = stack_positions(anchor, n);
            let mut m = SheafMachine::new();
            m.set_cards(n);
            // Unfurl with full motion first.
            m.toggle();
            run(&mut m, &l, &from, 60, |_, _| {});
            assert!(!m.is_transitioning(), "BL2061: must be at rest after unfurl");

            // Capture the open arc state before toggling reduced motion.
            let open_before = sample(&m, &l, &from);
            assert_eq!(open_before.cards.len(), n, "BL2061: arc must have {n} cards before toggle");

            // Toggle reduced motion while the arc is open.
            m.set_reduced_motion(true);

            // Card geometry must be unchanged immediately after toggle.
            // The tablet pose may reflect the new reduced-motion setting
            // (scale 1.0 vs contracted 0.55) since set_reduced_motion is a
            // state change; the spec's "unchanged" refers to the arc cards.
            let open_after = sample(&m, &l, &from);
            for (before, after) in open_before.cards.iter().zip(open_after.cards.iter()) {
                assert_eq!(before.centre, after.centre,
                    "BL2061: card centre must not change at toggle time");
                assert!((before.opacity - after.opacity).abs() < 1e-12,
                    "BL2061: card opacity must not change at toggle time");
                assert!((before.rotation_deg - after.rotation_deg).abs() < 1e-12,
                    "BL2061: card rotation must not change at toggle time");
            }

            // Gather back to closed state.
            m.toggle();
            run(&mut m, &l, &from, 60, |_, _| {});
            assert!(!m.is_transitioning(), "BL2061: must be at rest after gather");

            // Unfurl again — this transition must use reduced motion.
            assert_eq!(m.transition_ms(Intent::Unfurl), 140,
                "BL2061: next unfurl must be 140 ms cross-fade");
            m.toggle();

            // Verify every frame of the reduced-motion unfurl:
            // - all cards at final positions from frame 0
            // - uniform opacity (no stagger)
            // - tablet does not contract (scale 1.0, opacity 1.0)
            // - rotation is applied
            let end = run(&mut m, &l, &from, 60, |t, f| {
                for c in &f.cards {
                    assert_eq!(c.centre, l.cards[c.index].centre,
                        "BL2061: card {} at final position at t={t}", c.index);
                    assert!((c.opacity - f.cards[0].opacity).abs() < 1e-12,
                        "BL2061: no stagger — uniform opacity at t={t}");
                }
                assert_eq!(f.tablet.scale, 1.0,
                    "BL2061: tablet must not contract at t={t}");
                assert_eq!(f.tablet.opacity, 1.0,
                    "BL2061: tablet opacity must stay 1.0 at t={t}");
            });
            assert!(end >= 140.0 && end < 140.0 + 1000.0 / 60.0 + 1.0,
                "BL2061: reduced-motion unfurl must finish at ~140 ms (got {end})");

            // Final frame: all cards fully opaque at final positions.
            let final_frame = sample(&m, &l, &from);
            for c in &final_frame.cards {
                assert!((c.opacity - 1.0).abs() < 1e-9,
                    "BL2061: card {} must be fully opaque at end", c.index);
                assert_eq!(c.centre, l.cards[c.index].centre,
                    "BL2061: card {} at final position at end", c.index);
            }
        }
    }
}

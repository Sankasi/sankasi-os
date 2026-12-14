//! Desktop sheaf motion (docs/design/desktop-sheaf.md section 5): the timings, the stagger, the easing, the dealt-card
//! progress and opacity, the contracted tablet and the Reduce motion form. Pure: it answers "where is card i of n, and how
//! opaque, `t` ms into the transition", with the numbers read from the `sheaf` table of `data/motion.json`. The geometry
//! (backing edges, the arc) is the caller's; this returns how far along the way from the one to the other a card is.

use serde_json::Value;
use std::sync::OnceLock;

/// One direction's timing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Phase {
    pub ms: f64,
    pub stagger_ms: f64,
    pub stagger_cap_ms: f64,
    /// `cubic-bezier(x1, y1, x2, y2)`; decelerates and never overshoots
    pub curve: [f64; 4],
}

impl Phase {
    /// Delay before card `slot` starts (slot 0 starts first): `min(stagger * slot, cap)`.
    pub fn delay_ms(&self, slot: usize) -> f64 {
        (self.stagger_ms * slot as f64).min(self.stagger_cap_ms)
    }

    /// Time from the first card starting to the last card arriving, for `n` cards: `ms + min(stagger * (n - 1), cap)`.
    pub fn total_ms(&self, n: usize) -> f64 {
        self.ms + self.delay_ms(n.saturating_sub(1))
    }

    /// The eased progress for linear progress `u` (0 to 1).
    pub fn ease(&self, u: f64) -> f64 {
        crate::Curve::Bezier(self.curve).eval(u)
    }
}

/// The sheaf motion tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheafTokens {
    pub unfurl: Phase,
    pub gather: Phase,
    /// the share of a card's own duration over which it fades (the first 45 percent when unfurling, the last when gathering)
    pub opacity_ramp: f64,
    pub tablet_scale_unfurled: f64,
    pub tablet_opacity_unfurled: f64,
    /// Reduce motion: the cross-fade length, ms
    pub reduced_fade_ms: f64,
}

fn phase(v: &Value, name: &str) -> Result<Phase, String> {
    let p = &v[name];
    let f = |k: &str| p[k].as_f64().ok_or_else(|| format!("sheaf.{name}.{k} is not a number"));
    let b = p["curve"]["bezier"].as_array().ok_or_else(|| format!("sheaf.{name}.curve.bezier missing"))?;
    if b.len() != 4 {
        return Err(format!("sheaf.{name}.curve.bezier needs 4 numbers"));
    }
    let mut curve = [0.0; 4];
    for (i, x) in b.iter().enumerate() {
        curve[i] = x.as_f64().ok_or_else(|| format!("sheaf.{name}.curve.bezier[{i}] is not a number"))?;
    }
    // no overshoot: the control points keep y within 0..1
    if !(0.0..=1.0).contains(&curve[1]) || !(0.0..=1.0).contains(&curve[3]) {
        return Err(format!("sheaf.{name}: the curve may not overshoot"));
    }
    Ok(Phase { ms: f("ms")?, stagger_ms: f("stagger_ms")?, stagger_cap_ms: f("stagger_cap_ms")?, curve })
}

/// Parse the `sheaf` table of a motion.json document.
pub fn parse(root: &Value) -> Result<SheafTokens, String> {
    let s = &root["sheaf"];
    let num = |v: &Value, what: &str| v.as_f64().ok_or_else(|| format!("sheaf.{what} is not a number"));
    Ok(SheafTokens {
        unfurl: phase(s, "unfurl")?,
        gather: phase(s, "gather")?,
        opacity_ramp: num(&s["opacity_ramp"], "opacity_ramp")?,
        tablet_scale_unfurled: num(&s["tablet"]["scale_unfurled"], "tablet.scale_unfurled")?,
        tablet_opacity_unfurled: num(&s["tablet"]["opacity_unfurled"], "tablet.opacity_unfurled")?,
        reduced_fade_ms: num(&s["reduced"]["fade_ms"], "reduced.fade_ms")?,
    })
}

/// The shipped tokens.
pub fn tokens() -> &'static SheafTokens {
    static T: OnceLock<SheafTokens> = OnceLock::new();
    T.get_or_init(|| {
        let root: Value = serde_json::from_str(crate::DATA).expect("motion.json parses");
        parse(&root).expect("motion.json sheaf table validates")
    })
}

/// Which way the sheaf is moving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Unfurl,
    Gather,
}

impl Direction {
    pub fn phase(self) -> Phase {
        match self {
            Direction::Unfurl => tokens().unfurl,
            Direction::Gather => tokens().gather,
        }
    }
}

/// Total length of a transition of `n` cards, ms (the longest card's delay plus the duration).
pub fn total_ms(dir: Direction, n: usize) -> f64 {
    dir.phase().total_ms(n)
}

/// The slot (order in the stagger) of card `i` of `n`: cards are dealt in order, and gathering reverses it, so the last
/// card dealt is the first to go back.
fn slot(dir: Direction, i: usize, n: usize) -> usize {
    match dir {
        Direction::Unfurl => i,
        Direction::Gather => n - 1 - i,
    }
}

/// The card's own linear time fraction (0 to 1) `t_ms` into the transition, after its stagger delay.
pub fn card_fraction(dir: Direction, i: usize, n: usize, t_ms: f64) -> f64 {
    let p = dir.phase();
    ((t_ms - p.delay_ms(slot(dir, i, n))) / p.ms).clamp(0.0, 1.0)
}

/// How far card `i` of `n` has travelled from the stack (0) to its place on the arc (1), `t_ms` into the transition. An
/// unfurl runs 0 to 1, a gather runs 1 to 0; the easing never overshoots, so it is always within 0..=1.
pub fn card_progress(dir: Direction, i: usize, n: usize, t_ms: f64) -> f64 {
    let eased = dir.phase().ease(card_fraction(dir, i, n, t_ms));
    match dir {
        Direction::Unfurl => eased,
        Direction::Gather => 1.0 - eased,
    }
}

/// Reduce motion (section 5.5): no interpolation and no stagger. Cards sit at their final positions (and keep their
/// rotation, which is the arc's geometry) and cross-fade over the reduced fade length: opacity 0 to 1 when unfurling, 1 to
/// 0 when gathering. The tablet does not contract.
pub fn reduced_card_opacity(dir: Direction, t_ms: f64) -> f64 {
    // BL5534 (astra29/motion-reduced-material): when reduced_fade_ms is 0 the
    // transition is instant — return final-state opacity immediately so no
    // intermediate cross-fade frames with grey planes are ever composed.
    let fade = tokens().reduced_fade_ms;
    if fade <= 0.0 {
        return match dir {
            Direction::Unfurl => 1.0,
            Direction::Gather => 0.0,
        };
    }
    let u = (t_ms / fade).clamp(0.0, 1.0);
    match dir {
        Direction::Unfurl => u,
        Direction::Gather => 1.0 - u,
    }
}

/// Length of a Reduce motion transition for any number of cards: the cross-fade, with no stagger.
pub fn reduced_total_ms() -> f64 {
    tokens().reduced_fade_ms
}

/// How far the tablet has contracted, 0 (gathered) to 1 (unfurled), `t_ms` into a transition (section 5.3): it follows the
/// transition's own curve over the base duration.
pub fn tablet_unfurled_fraction(dir: Direction, t_ms: f64) -> f64 {
    let p = dir.phase();
    let e = p.ease((t_ms / p.ms).clamp(0.0, 1.0));
    match dir {
        Direction::Unfurl => e,
        Direction::Gather => 1.0 - e,
    }
}

/// The tablet's `(scale, opacity)` at an unfurled fraction `u`: 1.00 / 1.00 gathered, 0.55 / 0.30 unfurled.
pub fn tablet_pose(u: f64) -> (f64, f64) {
    let t = tokens();
    let u = u.clamp(0.0, 1.0);
    (1.0 + (t.tablet_scale_unfurled - 1.0) * u, 1.0 + (t.tablet_opacity_unfurled - 1.0) * u)
}

/// A card's opacity `t_ms` into the transition (section 5.4): unfurling it fades 0 to 1 across the first 45 percent of its
/// own duration and then holds; gathering reverses it, holding 1 and fading to 0 across the last 45 percent. Linear in
/// time, so the position carries the motion.
pub fn card_opacity(dir: Direction, i: usize, n: usize, t_ms: f64) -> f64 {
    let ramp = tokens().opacity_ramp;
    let u = card_fraction(dir, i, n, t_ms);
    match dir {
        Direction::Unfurl => (u / ramp).clamp(0.0, 1.0),
        Direction::Gather => ((1.0 - u) / ramp).clamp(0.0, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_the_documented_numbers() {
        let t = tokens();
        assert_eq!((t.unfurl.ms, t.unfurl.stagger_ms, t.unfurl.stagger_cap_ms), (260.0, 7.0, 70.0));
        assert_eq!((t.gather.ms, t.gather.stagger_ms, t.gather.stagger_cap_ms), (190.0, 5.0, 50.0));
        assert_eq!(t.unfurl.curve, [0.22, 1.0, 0.30, 1.0]);
        assert_eq!(t.gather.curve, t.unfurl.curve);
        assert_eq!(t.opacity_ramp, 0.45);
        // BL5534 (astra29/motion-reduced-material): reduced fade is instant (0 ms) so
        // only the final-state glass material is ever shown — no intermediate
        // cross-fade frames with grey planes.
        assert_eq!((t.tablet_scale_unfurled, t.tablet_opacity_unfurled, t.reduced_fade_ms), (0.55, 0.30, 0.0));
    }

    #[test]
    fn totals_are_base_plus_capped_stagger() {
        for n in 1..=14usize {
            assert_eq!(total_ms(Direction::Unfurl, n), 260.0 + (7.0 * (n as f64 - 1.0)).min(70.0));
            assert_eq!(total_ms(Direction::Gather, n), 190.0 + (5.0 * (n as f64 - 1.0)).min(50.0));
        }
    }

    #[test]
    fn progress_decelerates_and_never_overshoots() {
        for dir in [Direction::Unfurl, Direction::Gather] {
            let mut prev = if dir == Direction::Unfurl { 0.0 } else { 1.0 };
            for ms in 0..=400 {
                let p = card_progress(dir, 3, 8, ms as f64);
                assert!((0.0..=1.0).contains(&p), "{dir:?} {ms}: {p}");
                assert!(if dir == Direction::Unfurl { p >= prev - 1e-12 } else { p <= prev + 1e-12 });
                prev = p;
            }
        }
        // the curve is front-loaded: more than half the way in the first quarter of a card's time
        assert!(card_progress(Direction::Unfurl, 0, 4, 65.0) > 0.5);
    }

    #[test]
    fn opacity_ramps_over_the_first_45_percent_of_a_cards_own_duration() {
        let p = Direction::Unfurl.phase();
        for slot in [0usize, 3, 11] {
            let start = p.delay_ms(slot);
            let at = |frac: f64| card_opacity(Direction::Unfurl, slot, 12, start + p.ms * frac);
            assert_eq!(at(0.0), 0.0);
            assert!((at(0.225) - 0.5).abs() < 0.05, "22.5 percent: {}", at(0.225));
            assert!((at(0.45) - 1.0).abs() < 1e-9);
            assert_eq!(at(0.8), 1.0);
            assert_eq!(at(1.0), 1.0);
            // a card that has not started is still invisible
            if slot > 0 {
                assert_eq!(card_opacity(Direction::Unfurl, slot, 12, start - 1.0), 0.0);
            }
        }
    }

    #[test]
    fn gather_reverses_the_ramp_over_the_last_45_percent() {
        let p = Direction::Gather.phase();
        // the first card to leave is the last one (slot 0 of the reversed order)
        let n = 6;
        let i = n - 1;
        let at = |frac: f64| card_opacity(Direction::Gather, i, n, p.ms * frac);
        assert_eq!(at(0.0), 1.0);
        assert!((at(0.55) - 1.0).abs() < 1e-9);
        assert!((at(0.775) - 0.5).abs() < 0.05);
        assert_eq!(at(1.0), 0.0);
    }

    #[test]
    fn the_tablet_contracts_to_055_and_030_and_comes_back() {
        assert_eq!(tablet_pose(0.0), (1.0, 1.0));
        let (s, o) = tablet_pose(1.0);
        assert!((s - 0.55).abs() < 1e-12 && (o - 0.30).abs() < 1e-12);
        assert_eq!(tablet_unfurled_fraction(Direction::Unfurl, 0.0), 0.0);
        assert!((tablet_unfurled_fraction(Direction::Unfurl, 260.0) - 1.0).abs() < 1e-9);
        assert!((tablet_unfurled_fraction(Direction::Gather, 0.0) - 1.0).abs() < 1e-9);
        assert!(tablet_unfurled_fraction(Direction::Gather, 190.0).abs() < 1e-9);
        // never below 0.55 nor above 1: it contracts, it does not vanish
        for ms in 0..=300 {
            let (s, o) = tablet_pose(tablet_unfurled_fraction(Direction::Unfurl, ms as f64));
            assert!((0.55 - 1e-9..=1.0).contains(&s) && (0.30 - 1e-9..=1.0).contains(&o));
        }
    }
}

#[cfg(test)]
mod bl5534_tests {
    use super::*;

    /// BL5534 (astra29/motion-reduced-material): reduced_card_opacity returns
    /// final-state opacity instantly when reduced_fade_ms is 0, so no
    /// intermediate cross-fade frames with grey planes are ever composed.
    #[test]
    fn bl5534_reduced_opacity_is_final_state_when_fade_is_zero() {
        // The shipped token has reduced_fade_ms = 0 (set by BL5534).
        assert_eq!(tokens().reduced_fade_ms, 0.0,
            "BL5534: reduced_fade_ms must be 0 for instant transition");
        // Unfurl: cards appear at full opacity immediately.
        assert_eq!(reduced_card_opacity(Direction::Unfurl, 0.0), 1.0,
            "BL5534: unfurl opacity must be 1.0 at t=0");
        // Gather: cards disappear immediately.
        assert_eq!(reduced_card_opacity(Direction::Gather, 0.0), 0.0,
            "BL5534: gather opacity must be 0.0 at t=0");
    }

    /// BL5534: shipped source guards against division-by-zero in
    /// reduced_card_opacity when reduced_fade_ms is 0.
    #[test]
    fn bl5534_source_guards_zero_fade_division() {
        let src = include_str!("sheaf.rs");
        let fn_start = src.find("pub fn reduced_card_opacity(dir: Direction, t_ms: f64)")
            .expect("BL5534: reduced_card_opacity must exist");
        let block = &src[fn_start..fn_start + 500];
        assert!(block.contains("fade <= 0.0"),
            "BL5534: reduced_card_opacity must guard against zero fade_ms");
    }

    /// BL5534: shipped motion token JSON has sheaf.reduced.fade_ms = 0.
    #[test]
    fn bl5534_token_json_has_zero_reduced_fade() {
        let json = include_str!("../data/motion.json");
        let v: serde_json::Value = serde_json::from_str(json)
            .expect("BL5534: motion.json must parse");
        let fade = v["sheaf"]["reduced"]["fade_ms"].as_f64()
            .expect("BL5534: sheaf.reduced.fade_ms must exist");
        assert_eq!(fade, 0.0,
            "BL5534: sheaf.reduced.fade_ms must be 0 in token JSON");
    }
}

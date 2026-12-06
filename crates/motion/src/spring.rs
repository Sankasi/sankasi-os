//! The spring solver (docs/design/fluid.md section 9.4).
//!
//! One physical spring (mass, stiffness, damping) with the four solver operations of rule 1: value at time, velocity at
//! time, an incremental step on a `{position, velocity}` state, and a computed settling time (rule 3: computed, never
//! guessed). All three damping regimes use their closed form, so `step(dt)` is exact for any `dt`: stepping 60 times by
//! 1/60 s lands on the same state as one jump of 1 s, which is what makes the motion frame-rate independent.
//!
//! The spring moves a value towards a `target`; the closed forms work on the displacement `y = position - target`.

use std::f64::consts::PI;

/// Fraction of the travelled distance that counts as "settled" (0.5 percent).
pub const SETTLE_BAND: f64 = 0.005;

/// Position and velocity of a spring-driven value.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SpringState {
    pub position: f64,
    pub velocity: f64,
}

impl SpringState {
    pub fn new(position: f64, velocity: f64) -> Self {
        SpringState { position, velocity }
    }
    /// At rest at `position`.
    pub fn at_rest(position: f64) -> Self {
        SpringState { position, velocity: 0.0 }
    }
}

/// The damping regime of a spring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Regime {
    Under,
    Critical,
    Over,
}

/// A physical spring: `m x'' = -k (x - target) - c x'`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    pub mass: f64,
    pub stiffness: f64,
    pub damping: f64,
    /// Whether the value may cross the target and settle from the other side (rule 2). When false the motion stops at
    /// the first instant it reaches the target (position = target, velocity = 0) and never goes past it.
    pub allow_overshoot: bool,
}

/// Distance from critical damping below which the critical closed form is used (the under/over forms divide by it).
const CRITICAL_EPS: f64 = 1e-9;

impl Spring {
    /// The physical parameterization. Mass and stiffness must be positive and damping non-negative.
    pub fn new(mass: f64, stiffness: f64, damping: f64) -> Self {
        assert!(mass > 0.0 && stiffness > 0.0 && damping >= 0.0, "spring needs mass > 0, stiffness > 0, damping >= 0");
        Spring { mass, stiffness, damping, allow_overshoot: true }
    }

    /// The same spring with the overshoot policy declared (rule 2).
    pub fn with_overshoot(mut self, allow: bool) -> Self {
        self.allow_overshoot = allow;
        self
    }

    /// Undamped angular frequency, rad/s.
    pub fn omega(&self) -> f64 {
        (self.stiffness / self.mass).sqrt()
    }

    /// Damping ratio (1 is critical).
    pub fn damping_ratio(&self) -> f64 {
        self.damping / (2.0 * (self.stiffness * self.mass).sqrt())
    }

    pub fn regime(&self) -> Regime {
        let z = self.damping_ratio();
        if (z - 1.0).abs() <= CRITICAL_EPS {
            Regime::Critical
        } else if z < 1.0 {
            Regime::Under
        } else {
            Regime::Over
        }
    }

    /// The state `t` seconds after starting from `from` and moving towards `target` (closed form).
    pub fn state_at(&self, from: SpringState, target: f64, t: f64) -> SpringState {
        let t = t.max(0.0);
        if !self.allow_overshoot {
            if let Some(tc) = self.first_crossing(from.position - target, from.velocity) {
                if t >= tc {
                    return SpringState::at_rest(target);
                }
            }
        }
        let (y, v) = self.displacement_at(from.position - target, from.velocity, t);
        SpringState { position: target + y, velocity: v }
    }

    /// Value at time `t` (see [`Spring::state_at`]).
    pub fn value_at(&self, from: SpringState, target: f64, t: f64) -> f64 {
        self.state_at(from, target, t).position
    }

    /// Velocity at time `t` (see [`Spring::state_at`]).
    pub fn velocity_at(&self, from: SpringState, target: f64, t: f64) -> f64 {
        self.state_at(from, target, t).velocity
    }

    /// Incremental step: advance `state` by `dt` seconds towards `target`. Exact for any `dt`.
    pub fn step(&self, state: SpringState, target: f64, dt: f64) -> SpringState {
        self.state_at(state, target, dt)
    }

    /// The first instant after the start at which the displacement reaches zero (the spring reaches the target), if it ever
    /// does. Closed form for each regime.
    pub fn first_crossing(&self, y0: f64, v0: f64) -> Option<f64> {
        const EPS: f64 = 1e-12;
        let w = self.omega();
        let z = self.damping_ratio();
        let t = match self.regime() {
            Regime::Under => {
                let wd = w * (1.0 - z * z).sqrt();
                let b = (v0 + z * w * y0) / wd;
                let phi = y0.atan2(b);
                (0..4).map(|n| (n as f64 * PI - phi) / wd).find(|t| *t > EPS)?
            }
            Regime::Critical => {
                let c = v0 + w * y0;
                if c == 0.0 {
                    return None;
                }
                -y0 / c
            }
            Regime::Over => {
                let s = w * (z * z - 1.0).sqrt();
                let (r1, r2) = (-z * w + s, -z * w - s);
                let c1 = (v0 - r2 * y0) / (r1 - r2);
                let c2 = y0 - c1;
                if c1 == 0.0 || -c2 / c1 <= 0.0 {
                    return None;
                }
                (-c2 / c1).ln() / (r1 - r2)
            }
        };
        (t.is_finite() && t > EPS).then_some(t)
    }

    /// Displacement and its rate `t` seconds after `(y0, v0)`.
    fn displacement_at(&self, y0: f64, v0: f64, t: f64) -> (f64, f64) {
        let w = self.omega();
        let z = self.damping_ratio();
        match self.regime() {
            Regime::Under => {
                let a = z * w;
                let wd = w * (1.0 - z * z).sqrt();
                let b = (v0 + a * y0) / wd;
                let e = (-a * t).exp();
                let (s, c) = (wd * t).sin_cos();
                let y = e * (y0 * c + b * s);
                let v = e * (-a * (y0 * c + b * s) + wd * (b * c - y0 * s));
                (y, v)
            }
            Regime::Critical => {
                let c = v0 + w * y0;
                let e = (-w * t).exp();
                (e * (y0 + c * t), e * (v0 - w * c * t))
            }
            Regime::Over => {
                let s = w * (z * z - 1.0).sqrt();
                let (r1, r2) = (-z * w + s, -z * w - s);
                let c1 = (v0 - r2 * y0) / (r1 - r2);
                let c2 = y0 - c1;
                let (e1, e2) = ((r1 * t).exp(), (r2 * t).exp());
                (c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
            }
        }
    }

    /// Time for a unit move (0 to 1, from rest) to enter, and stay inside, a band of [`SETTLE_BAND`] around the target.
    /// Computed from the closed form, never guessed (rule 3). Infinite for an undamped spring.
    pub fn settling_time(&self) -> f64 {
        self.settling_time_from(SpringState::at_rest(0.0), 1.0, SETTLE_BAND)
    }

    /// Time until `|position - target| <= band_abs` for good, starting from `from`.
    pub fn settling_time_from(&self, from: SpringState, target: f64, band_abs: f64) -> f64 {
        let free = self.settling_time_free(from, target, band_abs);
        if self.allow_overshoot {
            return free;
        }
        // a spring that may not cross stops at the target: it is settled no later than that instant
        match self.first_crossing(from.position - target, from.velocity) {
            Some(tc) => free.min(tc),
            None => free,
        }
    }

    fn settling_time_free(&self, from: SpringState, target: f64, band_abs: f64) -> f64 {
        let y0 = from.position - target;
        let v0 = from.velocity;
        let w = self.omega();
        let z = self.damping_ratio();
        if z <= 0.0 {
            return f64::INFINITY;
        }
        if y0.abs() <= band_abs && v0.abs() <= band_abs * w * 1e-3 {
            return 0.0;
        }
        // an upper bound after which the displacement envelope is inside the band
        let bound = |t: f64| -> f64 {
            match self.regime() {
                Regime::Under => {
                    let wd = w * (1.0 - z * z).sqrt();
                    let b = (v0 + z * w * y0) / wd;
                    (y0 * y0 + b * b).sqrt() * (-z * w * t).exp()
                }
                Regime::Critical => (-w * t).exp() * (y0.abs() + (v0 + w * y0).abs() * t),
                Regime::Over => {
                    let s = w * (z * z - 1.0).sqrt();
                    let (r1, r2) = (-z * w + s, -z * w - s);
                    let c1 = (v0 - r2 * y0) / (r1 - r2);
                    let c2 = y0 - c1;
                    (c1.abs() + c2.abs()) * (r1 * t).exp()
                }
            }
        };
        let mut t_hi = 1.0 / w;
        while bound(t_hi) > band_abs {
            t_hi *= 2.0;
            if t_hi > 1e9 {
                return f64::INFINITY;
            }
        }
        // scan back from the bound for the last instant outside the band, then bisect the crossing
        let period = 2.0 * PI / w;
        let h = (t_hi / 20000.0).min(period / 400.0);
        let mut t = t_hi;
        while t > 0.0 {
            let y = self.displacement_at(y0, v0, t).0;
            if y.abs() > band_abs {
                let (mut lo, mut hi) = (t, t + h);
                for _ in 0..60 {
                    let mid = 0.5 * (lo + hi);
                    if self.displacement_at(y0, v0, mid).0.abs() > band_abs {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                return 0.5 * (lo + hi);
            }
            t -= h;
        }
        0.0
    }
}

// ---- the four parameterizations (BL1530, section 9.4 table) -------------------------------------------------------
//
// Every parameterization converts to the one physical form above (unit mass for the three that name a period), so the
// solver has a single code path.

/// The largest perceptual bounce (damping ratio 0.01): a bounce of 1 would be an undamped spring that never settles.
pub const MAX_BOUNCE: f64 = 0.99;

impl Spring {
    /// Classic: `response` is the undamped period in seconds (2 pi / omega), `damping_ratio` 1 is critical. Mass is 1.
    pub fn classic(response: f64, damping_ratio: f64) -> Self {
        assert!(response > 0.0 && damping_ratio >= 0.0, "classic spring needs response > 0 and damping ratio >= 0");
        let w = 2.0 * PI / response;
        Spring::new(1.0, w * w, 2.0 * damping_ratio * w)
    }

    /// Back to classic `(response, damping ratio)`.
    pub fn to_classic(&self) -> (f64, f64) {
        (2.0 * PI * (self.mass / self.stiffness).sqrt(), self.damping_ratio())
    }

    /// Perceptual: `duration` is the response period and `bounce` runs from -1 (heavily damped) through 0 (critical, no
    /// overshoot) to just under 1 (very springy). Bounce 0 is damping ratio 1; positive bounce is `1 - bounce`,
    /// negative bounce is `1 / (1 + bounce)`.
    pub fn perceptual(duration: f64, bounce: f64) -> Self {
        Spring::classic(duration, bounce_to_damping_ratio(bounce))
    }

    /// Back to perceptual `(duration, bounce)`.
    pub fn to_perceptual(&self) -> (f64, f64) {
        let (response, zeta) = self.to_classic();
        (response, damping_ratio_to_bounce(zeta))
    }

    /// Outcome-first: a spring that is settled (inside [`SETTLE_BAND`], for good) after `settle_duration` seconds.
    /// For a fixed damping ratio the settling time scales as 1 / omega, so one solve at omega = 1 gives the answer.
    pub fn outcome_first(settle_duration: f64, damping_ratio: f64) -> Self {
        assert!(settle_duration > 0.0 && damping_ratio > 0.0, "outcome-first spring needs a duration and a damped ratio");
        let unit = Spring::new(1.0, 1.0, 2.0 * damping_ratio);
        let w = unit.settling_time() / settle_duration;
        Spring::new(1.0, w * w, 2.0 * damping_ratio * w)
    }
}

/// Perceptual bounce to damping ratio (bounce 0 is exactly 1).
pub fn bounce_to_damping_ratio(bounce: f64) -> f64 {
    let b = bounce.clamp(-MAX_BOUNCE, MAX_BOUNCE);
    if b >= 0.0 {
        1.0 - b
    } else {
        1.0 / (1.0 + b)
    }
}

/// Damping ratio to perceptual bounce (inverse of [`bounce_to_damping_ratio`]).
pub fn damping_ratio_to_bounce(zeta: f64) -> f64 {
    if zeta <= 1.0 {
        1.0 - zeta
    } else {
        1.0 / zeta - 1.0
    }
}

// ---- frame-rate independent stepping (BL1531, rule 1) --------------------------------------------------------------

impl Spring {
    /// Advance `frames` frames of `frame_dt` seconds each with the incremental step. The runtime advances springs this way
    /// every frame, so a refresh-rate change (30, 60, 120, 144 Hz) changes how often the state is sampled and nothing else.
    pub fn advance_frames(&self, mut state: SpringState, target: f64, frame_dt: f64, frames: u32) -> SpringState {
        for _ in 0..frames {
            state = self.step(state, target, frame_dt);
        }
        state
    }
}

// ---- overshoot and bounce policy (BL1532, rules 2 and 4) ----------------------------------------------------------

/// A spring token of Appendix B: response and damping ratio, whether it may cross its target, and the largest perceptual
/// bounce (`1 - damping ratio`) anything built from it may ask for. Window and chrome tokens have a cap of 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringToken {
    pub name: &'static str,
    pub response: f64,
    pub damping_ratio: f64,
    pub max_bounce: f64,
    pub allow_overshoot: bool,
}

/// The spring tokens of Appendix B. `direct.*` tokens never overshoot; `geometry.emphasis` keeps its 0.18 bounce.
pub const SPRING_TOKENS: [SpringToken; 6] = [
    SpringToken { name: "geometry.standard", response: 0.35, damping_ratio: 0.86, max_bounce: 0.0, allow_overshoot: false },
    SpringToken { name: "geometry.quick", response: 0.25, damping_ratio: 0.88, max_bounce: 0.0, allow_overshoot: false },
    SpringToken { name: "geometry.emphasis", response: 0.42, damping_ratio: 0.82, max_bounce: 0.18, allow_overshoot: true },
    SpringToken { name: "geometry.overview", response: 0.55, damping_ratio: 0.92, max_bounce: 0.0, allow_overshoot: false },
    SpringToken { name: "direct.track", response: 0.15, damping_ratio: 0.86, max_bounce: 0.0, allow_overshoot: false },
    // response only in the table: critically damped
    SpringToken { name: "spring.load", response: 0.2, damping_ratio: 1.0, max_bounce: 0.0, allow_overshoot: false },
];

/// Bounce instances declared in the shipped data, `(token, requested bounce)`; validated by `validate_data()`.
pub const DECLARED_BOUNCE_REQUESTS: &[(&str, f64)] = &[("geometry.emphasis", 0.18)];

/// A requested bounce that exceeded its token's cap and was clamped.
#[derive(Debug, Clone, PartialEq)]
pub struct BounceClamp {
    pub token: &'static str,
    pub requested: f64,
    pub applied: f64,
}

impl BounceClamp {
    pub fn message(&self) -> String {
        format!("{}: bounce {} exceeds the token cap, clamped to {}", self.token, self.requested, self.applied)
    }
}

impl SpringToken {
    pub fn named(name: &str) -> Option<&'static SpringToken> {
        SPRING_TOKENS.iter().find(|t| t.name == name)
    }

    /// The token's own spring.
    pub fn spring(&self) -> Spring {
        Spring::classic(self.response, self.damping_ratio).with_overshoot(self.allow_overshoot)
    }

    /// An instance of the token with a requested perceptual bounce (rule 4: bounded per token). A request above the cap
    /// is clamped and reported.
    pub fn with_bounce(&self, requested: f64) -> (Spring, Option<BounceClamp>) {
        let applied = requested.min(self.max_bounce);
        let clamp = (requested > self.max_bounce + 1e-12).then_some(BounceClamp { token: self.name, requested, applied });
        let spring = Spring::perceptual(self.response, applied).with_overshoot(self.allow_overshoot);
        (spring, clamp)
    }
}

/// Validate the spring token table and the declared bounce requests. Returns the token count and one message per clamped
/// request, or an error for a malformed table or an unknown token.
pub fn validate_spring_tokens(requests: &[(&str, f64)]) -> Result<(usize, Vec<String>), String> {
    for t in &SPRING_TOKENS {
        if !(t.response > 0.0 && t.damping_ratio > 0.0) {
            return Err(format!("spring token '{}': response and damping ratio must be positive", t.name));
        }
        if !(0.0..=MAX_BOUNCE).contains(&t.max_bounce) {
            return Err(format!("spring token '{}': max_bounce {} out of range", t.name, t.max_bounce));
        }
        if !t.allow_overshoot && t.max_bounce > 0.0 {
            return Err(format!("spring token '{}': cannot overshoot but allows bounce {}", t.name, t.max_bounce));
        }
        if t.name.starts_with("direct.") && (t.allow_overshoot || t.max_bounce > 0.0) {
            return Err(format!("spring token '{}': direct tokens never overshoot", t.name));
        }
    }
    let mut clamps = Vec::new();
    for (name, bounce) in requests {
        let token = SpringToken::named(name).ok_or_else(|| format!("bounce request for unknown spring token '{name}'"))?;
        if let (_, Some(c)) = token.with_bounce(*bounce) {
            clamps.push(c.message());
        }
    }
    Ok((SPRING_TOKENS.len(), clamps))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RK4 reference with a 1 ms step: (position, velocity) at each millisecond for `n` ms, 0 to 1 from rest.
    fn reference(s: &Spring, n: usize) -> Vec<(f64, f64)> {
        let (k, c, m) = (s.stiffness, s.damping, s.mass);
        let f = |x: f64, v: f64| (v, (-k * (x - 1.0) - c * v) / m);
        let h = 0.001;
        let (mut x, mut v) = (0.0f64, 0.0f64);
        let mut out = vec![(x, v)];
        for _ in 0..n {
            let (k1x, k1v) = f(x, v);
            let (k2x, k2v) = f(x + 0.5 * h * k1x, v + 0.5 * h * k1v);
            let (k3x, k3v) = f(x + 0.5 * h * k2x, v + 0.5 * h * k2v);
            let (k4x, k4v) = f(x + h * k3x, v + h * k3v);
            x += h / 6.0 * (k1x + 2.0 * k2x + 2.0 * k3x + k4x);
            v += h / 6.0 * (k1v + 2.0 * k2v + 2.0 * k3v + k4v);
            out.push((x, v));
        }
        out
    }

    fn regimes() -> [(Spring, Regime); 3] {
        let crit = 2.0 * 180.0f64.sqrt();
        [
            (Spring::new(1.0, 180.0, 12.0), Regime::Under),
            (Spring::new(1.0, 180.0, crit), Regime::Critical),
            (Spring::new(1.0, 180.0, 40.0), Regime::Over),
        ]
    }

    #[test]
    fn value_and_velocity_match_numeric_reference_in_all_regimes() {
        for (s, regime) in regimes() {
            assert_eq!(s.regime(), regime);
            let r = reference(&s, 3000);
            let from = SpringState::at_rest(0.0);
            for (i, (x, v)) in r.iter().enumerate() {
                let t = i as f64 * 0.001;
                let (gx, gv) = (s.value_at(from, 1.0, t), s.velocity_at(from, 1.0, t));
                assert!((gx - x).abs() < 1e-3, "{regime:?} value at {t}: {gx} vs {x}");
                assert!((gv - v).abs() < 1e-3, "{regime:?} velocity at {t}: {gv} vs {v}");
            }
        }
    }

    #[test]
    fn settling_time_matches_first_instant_inside_band() {
        for (s, regime) in regimes() {
            let r = reference(&s, 6000);
            // the first instant after which the numeric trajectory never leaves the band
            let last_out = r.iter().rposition(|(x, _)| (x - 1.0).abs() > SETTLE_BAND).unwrap();
            let numeric = (last_out + 1) as f64 * 0.001;
            let got = s.settling_time();
            assert!((got - numeric).abs() <= 0.02 * numeric, "{regime:?}: settling {got} vs numeric {numeric}");
        }
    }

    #[test]
    fn step_is_exact_for_any_dt_and_keeps_velocity_start() {
        let s = Spring::new(1.0, 180.0, 12.0);
        let from = SpringState::new(0.3, 2.0);
        let direct = s.state_at(from, 1.0, 0.5);
        let mut st = from;
        for _ in 0..50 {
            st = s.step(st, 1.0, 0.01);
        }
        assert!((st.position - direct.position).abs() < 1e-9);
        assert!((st.velocity - direct.velocity).abs() < 1e-9);
        // t = 0 returns the start
        let z = s.state_at(from, 1.0, 0.0);
        assert!((z.position - from.position).abs() < 1e-12 && (z.velocity - from.velocity).abs() < 1e-12);
    }

    #[test]
    fn undamped_never_settles_and_resting_at_target_is_zero() {
        assert!(Spring::new(1.0, 100.0, 0.0).settling_time().is_infinite());
        let s = Spring::new(1.0, 180.0, 12.0);
        assert_eq!(s.settling_time_from(SpringState::at_rest(1.0), 1.0, SETTLE_BAND), 0.0);
    }

    #[test]
    fn classic_round_trips_through_physical() {
        let s = Spring::classic(0.35, 0.86);
        let phys = Spring::new(s.mass, s.stiffness, s.damping);
        let (r, z) = phys.to_classic();
        assert!((r - 0.35).abs() < 1e-9 && (z - 0.86).abs() < 1e-9, "{r} {z}");
        assert!((Spring::classic(r, z).stiffness - s.stiffness).abs() < 1e-6);
    }

    #[test]
    fn outcome_first_settles_when_asked() {
        for (d, z) in [(0.6, 0.86), (0.6, 0.5), (0.6, 1.0), (0.3, 1.8), (1.2, 0.3)] {
            let s = Spring::outcome_first(d, z);
            assert!((s.settling_time() - d).abs() <= 0.01 * d, "{d} {z}: {}", s.settling_time());
            assert!((s.damping_ratio() - z).abs() < 1e-9);
        }
    }

    #[test]
    fn perceptual_bounce_maps_to_damping_ratio() {
        assert!((Spring::perceptual(0.4, 0.0).damping_ratio() - 1.0).abs() < 1e-12);
        assert!((Spring::perceptual(0.4, 0.18).damping_ratio() - 0.82).abs() < 1e-12);
        let (d, b) = Spring::perceptual(0.4, -0.5).to_perceptual();
        assert!((d - 0.4).abs() < 1e-9 && (b + 0.5).abs() < 1e-9);
        assert_eq!(Spring::perceptual(0.4, 0.0).regime(), Regime::Critical);
    }

    /// geometry.standard (response 0.35, damping 0.86) from 0 to 1 sampled by a display of `hz`: the state at t = 0.25 s
    /// (the last whole frame plus an exact partial step) and the state after 1 s.
    fn run_at(hz: u32) -> (SpringState, SpringState) {
        let s = Spring::classic(0.35, 0.86);
        let dt = 1.0 / hz as f64;
        let start = SpringState::at_rest(0.0);
        let whole = (0.25 / dt + 1e-9).floor() as u32;
        let at_quarter_frames = s.advance_frames(start, 1.0, dt, whole);
        let quarter = s.step(at_quarter_frames, 1.0, 0.25 - whole as f64 * dt);
        (quarter, s.advance_frames(start, 1.0, dt, hz))
    }

    #[test]
    fn motion_is_independent_of_refresh_rate() {
        let runs: Vec<_> = [30u32, 60, 120, 144].iter().map(|&h| run_at(h)).collect();
        for (q, e) in &runs[1..] {
            assert!((q.position - runs[0].0.position).abs() < 2e-3, "t=0.25 position {q:?} vs {:?}", runs[0].0);
            assert!((e.position - runs[0].1.position).abs() < 1e-3, "end position {e:?}");
            assert!((e.velocity - runs[0].1.velocity).abs() < 1e-3, "end velocity {e:?}");
        }
        // and they all equal the closed form
        let s = Spring::classic(0.35, 0.86);
        let truth = s.state_at(SpringState::at_rest(0.0), 1.0, 1.0);
        for (_, e) in &runs {
            assert!((e.position - truth.position).abs() < 1e-9 && (e.velocity - truth.velocity).abs() < 1e-9);
        }
        // the motion is real: at 0.25 s it is well on its way
        assert!(runs[0].0.position > 0.5 && runs[0].0.position < 1.0);
    }

    fn trajectory(s: &Spring, frames: u32) -> Vec<SpringState> {
        let mut st = SpringState::at_rest(0.0);
        let mut out = vec![st];
        for _ in 0..frames {
            st = s.step(st, 1.0, 1.0 / 120.0);
            out.push(st);
        }
        out
    }

    #[test]
    fn no_overshoot_never_exceeds_the_target() {
        let s = Spring::classic(0.35, 0.5).with_overshoot(false);
        let tr = trajectory(&s, 600);
        assert!(tr.iter().all(|p| p.position <= 1.0), "crossed the target");
        let last = tr.last().unwrap();
        assert_eq!((last.position, last.velocity), (1.0, 0.0));
        // value_at agrees with the stepped result
        assert!(s.value_at(SpringState::at_rest(0.0), 1.0, 3.0) <= 1.0);
        // and it is declared settled no later than when it reaches the target
        assert!(s.settling_time() <= s.first_crossing(-1.0, 0.0).unwrap() + 1e-12);
    }

    #[test]
    fn overshoot_allowed_crosses_once_and_settles() {
        let s = Spring::classic(0.35, 0.8).with_overshoot(true);
        let tr = trajectory(&s, 600);
        // count excursions beyond the target by more than the settle band: the single bounce
        let mut above = false;
        let mut excursions = 0;
        for p in &tr {
            let out = p.position > 1.0 + SETTLE_BAND;
            if out && !above {
                excursions += 1;
            }
            above = out;
        }
        assert_eq!(excursions, 1);
        assert!(tr.iter().map(|p| p.position).fold(0.0, f64::max) > 1.0 + SETTLE_BAND);
        let end = tr.last().unwrap();
        assert!((end.position - 1.0).abs() < 1e-3 && end.velocity.abs() < 1e-2);
        // the closed-form crossing time is where the trajectory reaches 1
        let tc = s.first_crossing(-1.0, 0.0).unwrap();
        assert!((s.value_at(SpringState::at_rest(0.0), 1.0, tc) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn first_crossing_in_each_regime() {
        let crit = 2.0 * 180.0f64.sqrt();
        for d in [12.0, crit, 40.0] {
            let s = Spring::new(1.0, 180.0, d);
            // from rest a spring that is not underdamped never crosses; with velocity past the target it crosses once
            let toward = s.first_crossing(-1.0, 0.0);
            if d >= crit - 1e-9 {
                assert!(toward.is_none(), "{d}");
            } else {
                assert!(toward.is_some());
            }
            let tc = s.first_crossing(-1.0, 40.0).expect("crosses with a strong push");
            let (y, _) = s.displacement_at(-1.0, 40.0, tc);
            assert!(y.abs() < 1e-9, "{d}: y at crossing {y}");
        }
    }

    #[test]
    fn bounce_is_clamped_to_the_token_cap_and_validate_data_reports_it() {
        let std = SpringToken::named("geometry.standard").unwrap();
        let (spring, clamp) = std.with_bounce(0.4);
        let clamp = clamp.expect("0.4 exceeds the cap of 0");
        assert_eq!((clamp.requested, clamp.applied), (0.4, 0.0));
        assert!((spring.damping_ratio() - 1.0).abs() < 1e-12 && !spring.allow_overshoot);
        let emph = SpringToken::named("geometry.emphasis").unwrap();
        let (sp, c) = emph.with_bounce(0.18);
        assert!(c.is_none() && sp.allow_overshoot && (sp.damping_ratio() - 0.82).abs() < 1e-12);
        assert!(emph.with_bounce(0.5).1.is_some());
        // through the token validator, and through validate_data
        let (n, clamps) = validate_spring_tokens(&[("geometry.standard", 0.4), ("geometry.emphasis", 0.18)]).unwrap();
        assert_eq!(n, SPRING_TOKENS.len());
        assert_eq!(clamps.len(), 1);
        assert!(clamps[0].contains("geometry.standard") && clamps[0].contains("clamped"));
        let summary = crate::validate_data_with_bounce_requests(&[("geometry.standard", 0.4)]).unwrap();
        assert_eq!(summary.spring_clamps.len(), 1);
        assert!(crate::validate_data().unwrap().spring_clamps.is_empty());
        assert!(validate_spring_tokens(&[("nope", 0.1)]).is_err());
    }

    #[test]
    fn window_and_direct_tokens_have_zero_bounce() {
        for t in &SPRING_TOKENS {
            if t.name != "geometry.emphasis" {
                assert_eq!(t.max_bounce, 0.0, "{}", t.name);
                assert!(!t.allow_overshoot, "{}", t.name);
            }
        }
        assert_eq!(SpringToken::named("geometry.emphasis").unwrap().max_bounce, 0.18);
    }
}

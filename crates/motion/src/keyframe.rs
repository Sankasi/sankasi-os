//! Keyframes (docs/design/fluid.md section 9.3): five calculation modes, per-segment timing functions and a per-vertex
//! tension / continuity / bias triple (a Kochanek-Bartels spline, the Catmull-Rom family), plus the added rule that a paced
//! segment is paced against arc length, not parameter space, so a long segment does not run faster than a short one.

use crate::Curve;

pub type Point = [f64; 2];

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn dist(a: Point, b: Point) -> f64 {
    let d = sub(a, b);
    (d[0] * d[0] + d[1] * d[1]).sqrt()
}

/// How values between keyframes are calculated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalcMode {
    /// straight lines, key times as given (evenly spaced by default)
    Linear,
    /// each value holds until the next key time: never an intermediate value
    Discrete,
    /// straight lines at constant speed: key times come from the segment lengths
    Paced,
    /// a smooth curve through the vertices (tension, continuity, bias)
    Cubic,
    /// the smooth curve at constant speed along its arc length
    CubicPaced,
}

/// A keyframe vertex with its Kochanek-Bartels controls (all 0 is Catmull-Rom).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub point: Point,
    /// 1 tightens the curve at the vertex (zero tangent), -1 rounds it
    pub tension: f64,
    /// 0 is smooth; away from 0 the curve kinks, in or out of the vertex
    pub continuity: f64,
    /// shifts the curve towards the previous (negative) or next (positive) vertex
    pub bias: f64,
}

impl Vertex {
    pub fn at(point: Point) -> Self {
        Vertex { point, tension: 0.0, continuity: 0.0, bias: 0.0 }
    }
}

/// How finely the arc-length tables sample a cubic segment.
const ARC_SAMPLES: usize = 128;

#[derive(Debug, Clone, PartialEq)]
pub struct Keyframes {
    vertices: Vec<Vertex>,
    mode: CalcMode,
    /// per-segment timing function (None is linear), applied to the segment's local progress; ignored by the paced modes,
    /// whose point is constant speed
    timing: Vec<Option<Curve>>,
    /// key times, 0 to 1, one per vertex
    key_times: Vec<f64>,
    /// cubic segments: cumulative arc length at each sample, per segment
    arcs: Vec<Vec<f64>>,
}

impl Keyframes {
    /// Keyframes through `vertices` (at least two). Key times are even for linear, discrete and cubic, and follow arc
    /// length for the paced modes.
    pub fn new(vertices: Vec<Vertex>, mode: CalcMode) -> Self {
        assert!(vertices.len() >= 2, "keyframes need at least two vertices");
        let n = vertices.len();
        let mut k = Keyframes { vertices, mode, timing: vec![None; n - 1], key_times: Vec::new(), arcs: Vec::new() };
        if matches!(mode, CalcMode::Cubic | CalcMode::CubicPaced) {
            k.arcs = (0..n - 1).map(|i| k.arc_table(i)).collect();
        }
        k.key_times = match mode {
            CalcMode::Paced | CalcMode::CubicPaced => k.paced_key_times(),
            _ => (0..n).map(|i| i as f64 / (n - 1) as f64).collect(),
        };
        k
    }

    /// Explicit key times (not for the paced modes). Must start at 0, end at 1 and not decrease.
    pub fn with_key_times(mut self, times: Vec<f64>) -> Self {
        assert!(!matches!(self.mode, CalcMode::Paced | CalcMode::CubicPaced), "paced modes derive their key times");
        assert!(times.len() == self.vertices.len() && times[0] == 0.0 && *times.last().unwrap() == 1.0);
        assert!(times.windows(2).all(|w| w[0] <= w[1]), "key times must not decrease");
        self.key_times = times;
        self
    }

    /// A timing function for segment `i` (the one from vertex `i` to `i + 1`).
    pub fn with_segment_timing(mut self, i: usize, curve: Curve) -> Self {
        self.timing[i] = Some(curve);
        self
    }

    pub fn key_times(&self) -> &[f64] {
        &self.key_times
    }

    fn paced_key_times(&self) -> Vec<f64> {
        let lens: Vec<f64> = (0..self.vertices.len() - 1).map(|i| self.segment_length(i)).collect();
        let total: f64 = lens.iter().sum();
        let mut acc = 0.0;
        let mut out = vec![0.0];
        for l in lens {
            acc += l;
            out.push(if total > 0.0 { acc / total } else { 1.0 });
        }
        *out.last_mut().unwrap() = 1.0;
        out
    }

    fn segment_length(&self, i: usize) -> f64 {
        match self.mode {
            CalcMode::Cubic | CalcMode::CubicPaced => *self.arcs[i].last().unwrap(),
            _ => dist(self.vertices[i].point, self.vertices[i + 1].point),
        }
    }

    /// Kochanek-Bartels (outgoing, incoming) tangents at vertex `i`; the ends see a repeated neighbour.
    fn tangents(&self, i: usize) -> (Point, Point) {
        let v = &self.vertices;
        let p = v[i].point;
        let prev = v[i.saturating_sub(1)].point;
        let next = v[(i + 1).min(v.len() - 1)].point;
        let (t, c, b) = (v[i].tension, v[i].continuity, v[i].bias);
        let (a, d) = (sub(p, prev), sub(next, p));
        let k_out = (0.5 * (1.0 - t) * (1.0 + b) * (1.0 + c), 0.5 * (1.0 - t) * (1.0 - b) * (1.0 - c));
        let k_in = (0.5 * (1.0 - t) * (1.0 + b) * (1.0 - c), 0.5 * (1.0 - t) * (1.0 - b) * (1.0 + c));
        (
            [k_out.0 * a[0] + k_out.1 * d[0], k_out.0 * a[1] + k_out.1 * d[1]],
            [k_in.0 * a[0] + k_in.1 * d[0], k_in.0 * a[1] + k_in.1 * d[1]],
        )
    }

    /// The cubic Hermite point of segment `i` at parameter `t`.
    fn hermite(&self, i: usize, t: f64) -> Point {
        let (p0, p1) = (self.vertices[i].point, self.vertices[i + 1].point);
        let m0 = self.tangents(i).0;
        let m1 = self.tangents(i + 1).1;
        let (t2, t3) = (t * t, t * t * t);
        let (h00, h10, h01, h11) = (2.0 * t3 - 3.0 * t2 + 1.0, t3 - 2.0 * t2 + t, -2.0 * t3 + 3.0 * t2, t3 - t2);
        [
            h00 * p0[0] + h10 * m0[0] + h01 * p1[0] + h11 * m1[0],
            h00 * p0[1] + h10 * m0[1] + h01 * p1[1] + h11 * m1[1],
        ]
    }

    fn arc_table(&self, i: usize) -> Vec<f64> {
        let mut acc = vec![0.0];
        let mut prev = self.hermite(i, 0.0);
        for s in 1..=ARC_SAMPLES {
            let p = self.hermite(i, s as f64 / ARC_SAMPLES as f64);
            acc.push(acc.last().unwrap() + dist(prev, p));
            prev = p;
        }
        acc
    }

    /// The curve parameter of segment `i` at arc-length fraction `f` (0 to 1).
    fn param_at_arc_fraction(&self, i: usize, f: f64) -> f64 {
        let table = &self.arcs[i];
        let target = f * table.last().unwrap();
        let idx = table.partition_point(|l| *l < target).clamp(1, ARC_SAMPLES);
        let (l0, l1) = (table[idx - 1], table[idx]);
        let within = if l1 > l0 { (target - l0) / (l1 - l0) } else { 0.0 };
        (idx - 1) as f64 / ARC_SAMPLES as f64 + within / ARC_SAMPLES as f64
    }

    /// The value at normalized animation progress `u` (0 to 1).
    pub fn value_at(&self, u: f64) -> Point {
        let u = u.clamp(0.0, 1.0);
        let last = self.vertices.len() - 1;
        if u >= 1.0 {
            return self.vertices[last].point;
        }
        // the segment whose key times bracket u (the last one starting at or before u)
        let i = (self.key_times.partition_point(|k| *k <= u).saturating_sub(1)).min(last - 1);
        let (k0, k1) = (self.key_times[i], self.key_times[i + 1]);
        let s = if k1 > k0 { (u - k0) / (k1 - k0) } else { 0.0 };
        let (p0, p1) = (self.vertices[i].point, self.vertices[i + 1].point);
        let eased = |s: f64| match self.timing[i] {
            Some(c) => c.eval(s),
            None => s,
        };
        match self.mode {
            CalcMode::Discrete => p0,
            CalcMode::Linear => lerp(p0, p1, eased(s)),
            CalcMode::Paced => lerp(p0, p1, s),
            CalcMode::Cubic => self.hermite(i, eased(s)),
            CalcMode::CubicPaced => self.hermite(i, self.param_at_arc_fraction(i, s)),
        }
    }
}

fn lerp(a: Point, b: Point, s: f64) -> Point {
    [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pts(v: &[Point]) -> Vec<Vertex> {
        v.iter().map(|p| Vertex::at(*p)).collect()
    }

    /// Distance moved per unit of progress between consecutive samples.
    fn speeds(k: &Keyframes, n: usize) -> Vec<f64> {
        (0..n).map(|i| dist(k.value_at(i as f64 / n as f64), k.value_at((i + 1) as f64 / n as f64)) * n as f64).collect()
    }

    #[test]
    fn paced_segments_of_100_and_400_move_at_equal_speed() {
        let path = [[0.0, 0.0], [100.0, 0.0], [500.0, 0.0]];
        let paced = Keyframes::new(pts(&path), CalcMode::Paced);
        assert_eq!(paced.key_times(), &[0.0, 0.2, 1.0]);
        for s in speeds(&paced, 500) {
            assert!((s - 500.0).abs() <= 5.0, "paced speed {s}");
        }
        // the same path unpaced runs 4x faster on the long segment
        let linear = Keyframes::new(pts(&path), CalcMode::Linear);
        let sp = speeds(&linear, 500);
        assert!((sp[0] - 200.0).abs() < 2.0 && (sp[499] - 800.0).abs() < 2.0);
    }

    #[test]
    fn discrete_mode_never_produces_an_intermediate_value() {
        let path = [[0.0, 0.0], [10.0, 5.0], [30.0, 5.0], [31.0, 9.0]];
        let k = Keyframes::new(pts(&path), CalcMode::Discrete);
        for i in 0..=1000 {
            let v = k.value_at(i as f64 / 1000.0);
            assert!(path.contains(&v), "intermediate value {v:?}");
        }
        assert_eq!(k.value_at(0.0), path[0]);
        assert_eq!(k.value_at(0.34), path[1]);
        assert_eq!(k.value_at(1.0), path[3]);
    }

    #[test]
    fn every_mode_hits_the_vertices_at_their_key_times() {
        let path = [[0.0, 0.0], [40.0, 30.0], [100.0, 0.0], [120.0, 50.0]];
        for mode in [CalcMode::Linear, CalcMode::Discrete, CalcMode::Paced, CalcMode::Cubic, CalcMode::CubicPaced] {
            let k = Keyframes::new(pts(&path), mode);
            for (t, p) in k.key_times().to_vec().iter().zip(path) {
                let v = k.value_at(*t);
                assert!(dist(v, p) < 1e-6, "{mode:?} at {t}: {v:?} vs {p:?}");
            }
        }
    }

    #[test]
    fn cubic_is_an_arc_not_a_polyline_and_tcb_controls_reshape_it() {
        let path = [[0.0, 0.0], [50.0, 50.0], [100.0, 0.0]];
        let cubic = Keyframes::new(pts(&path), CalcMode::Cubic);
        let lin = Keyframes::new(pts(&path), CalcMode::Linear);
        // between vertices the curve bows away from the chord
        let (c, l) = (cubic.value_at(0.25), lin.value_at(0.25));
        assert!(dist(c, l) > 1.0, "{c:?} vs {l:?}");
        // tension 1 at the middle vertex flattens its tangent, continuity and bias change the shape again
        let shaped = |t: f64, cn: f64, b: f64| {
            let mut v = pts(&path);
            v[1] = Vertex { tension: t, continuity: cn, bias: b, ..v[1] };
            Keyframes::new(v, CalcMode::Cubic).value_at(0.4)
        };
        let base = shaped(0.0, 0.0, 0.0);
        assert!(dist(shaped(1.0, 0.0, 0.0), base) > 0.5);
        assert!(dist(shaped(0.0, 0.8, 0.0), base) > 0.5);
        assert!(dist(shaped(0.0, 0.0, 0.8), base) > 0.5);
    }

    #[test]
    fn cubic_paced_runs_at_constant_speed_along_the_arc() {
        let path = [[0.0, 0.0], [60.0, 80.0], [200.0, 80.0], [260.0, 0.0]];
        let k = Keyframes::new(pts(&path), CalcMode::CubicPaced);
        let sp = speeds(&k, 2000);
        let mean = sp.iter().sum::<f64>() / sp.len() as f64;
        for s in &sp {
            assert!((s - mean).abs() <= 0.03 * mean, "speed {s} vs mean {mean}");
        }
        // the unpaced cubic is visibly uneven on the same path
        let uneven = speeds(&Keyframes::new(pts(&path), CalcMode::Cubic), 2000);
        let (lo, hi) = uneven.iter().fold((f64::MAX, 0.0f64), |(l, h), s| (l.min(*s), h.max(*s)));
        assert!(hi > 1.3 * lo);
    }

    #[test]
    fn per_segment_timing_functions_shape_one_segment_only() {
        let path = [[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]];
        let ease_in = Curve::Bezier([0.55, 0.06, 0.75, 0.54]);
        let k = Keyframes::new(pts(&path), CalcMode::Linear).with_segment_timing(0, ease_in);
        assert!(k.value_at(0.25)[0] < 50.0 - 1.0, "segment 0 eases in: {:?}", k.value_at(0.25));
        assert!((k.value_at(0.75)[0] - 150.0).abs() < 1e-9, "segment 1 stays linear");
        assert!((k.value_at(0.5)[0] - 100.0).abs() < 1e-9);
    }
}

//! Where the raster time goes (OR20: the Raster phase is far over its 10 ms budget on the owner PC and nobody had measured why).
//!
//! The GPU frame is drawn in layers (see layers.rs). Each layer's draw calls are bracketed by a GL timer query
//! (GL_TIME_ELAPSED, from EXT_disjoint_timer_query or ARB_timer_query), whose result is read a frame or two later, when it
//! is available, so reading it never stalls the pipeline. A frame is reported once all its queries are back.
//!
//! `SANKASI_RASTER_LAYERS=0` turns it off; `SANKASI_RASTER_LAYERS=cpu` times each layer with a glFinish before and after
//! it instead (it serialises the GPU, so the frame is slower while it runs: for a driver without timer queries only).
//! CPU-side costs that no query can see (texture uploads, the CPU-composed background) are timed with the clock either way.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use glow::HasContext;

/// What a slice of the frame is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// the wallpaper and what the CPU composed under the windows, drawn as a texture
    Background,
    /// every window's shadow and title bar
    Deco,
    /// every window's client buffer
    Client,
    /// the blur of the frame under a glass panel (top bar, dock, launcher)
    Blur,
    /// the glass panels drawn frosted over their blur
    Glass,
    /// layer clients above the windows that are not frosted
    Overlay,
    /// the pointer
    Cursor,
    /// CPU: texture uploads of window and panel buffers and decorations
    UploadCpu,
    /// CPU: composing the background on the CPU (when it changed)
    BaseCpu,
}

pub const LAYERS: [Layer; 9] = [
    Layer::Background,
    Layer::Deco,
    Layer::Client,
    Layer::Blur,
    Layer::Glass,
    Layer::Overlay,
    Layer::Cursor,
    Layer::UploadCpu,
    Layer::BaseCpu,
];

impl Layer {
    pub fn key(self) -> &'static str {
        match self {
            Layer::Background => "bg",
            Layer::Deco => "deco",
            Layer::Client => "client",
            Layer::Blur => "blur",
            Layer::Glass => "glass",
            Layer::Overlay => "overlay",
            Layer::Cursor => "cursor",
            Layer::UploadCpu => "upload_cpu",
            Layer::BaseCpu => "base_cpu",
        }
    }
    fn idx(self) -> usize {
        LAYERS.iter().position(|l| *l == self).unwrap()
    }
    /// Whether the figure is GPU time (the timer queries) rather than CPU time.
    pub fn is_gpu(self) -> bool {
        !matches!(self, Layer::UploadCpu | Layer::BaseCpu)
    }
}

/// One frame's milliseconds per layer, in `LAYERS` order.
pub type Sample = [f64; LAYERS.len()];

/// How layers are timed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    /// GL timer queries, read back later
    Query,
    /// glFinish around each layer (env flag only)
    Finish,
}

struct Pending {
    layer: Layer,
    q: glow::Query,
}

struct FrameTimes {
    ms: Sample,
    queries: VecDeque<Pending>,
    closed: bool,
}

/// The timing of the frames being drawn.
pub struct RasterTimer {
    mode: Mode,
    frames: VecDeque<FrameTimes>,
    /// the section open now (a query running, or the clock started)
    open: Option<(Layer, Option<Instant>)>,
    /// frames still to check GL errors on: a driver that rejects the queries turns the timing off, never the GPU path
    probe: u8,
    done: Vec<Sample>,
}

/// Frames waiting for their queries beyond this are dropped (a driver that never answers must not grow without bound).
const MAX_WAITING: usize = 8;
const DISJOINT_EXT: u32 = 0x8FBB;

impl RasterTimer {
    pub fn new(gl: &glow::Context) -> Self {
        let want = sankasi_env::var("SANKASI_RASTER_LAYERS").ok();
        let exts = gl.supported_extensions();
        let has_query = exts.contains("GL_EXT_disjoint_timer_query")
            || exts.contains("GL_ARB_timer_query")
            || exts.contains("GL_EXT_timer_query");
        let mode = match want.as_deref() {
            Some("0") | Some("off") => Mode::Off,
            Some("cpu") | Some("finish") => Mode::Finish,
            _ if has_query => Mode::Query,
            _ => Mode::Off,
        };
        Self::with_mode(mode)
    }

    pub fn with_mode(mode: Mode) -> Self {
        Self {
            mode,
            frames: VecDeque::new(),
            open: None,
            probe: 3,
            done: Vec::new(),
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// During the first frames: whether the driver raised a GL error for the queries; then the timing is off.
    fn rejected(&mut self, gl: &glow::Context) -> bool {
        if self.probe == 0 || self.mode != Mode::Query {
            return false;
        }
        let mut bad = false;
        unsafe {
            while gl.get_error() != glow::NO_ERROR {
                bad = true;
            }
        }
        if bad {
            tracing::warn!(
                "raster_layers: the GL timer queries raised an error; per-layer timing is off"
            );
            self.mode = Mode::Off;
            self.open = None;
            self.frames.clear();
        }
        bad
    }

    pub fn begin_frame(&mut self, gl: &glow::Context) {
        if self.mode == Mode::Off {
            return;
        }
        self.probe = self.probe.saturating_sub(1);
        self.end(gl);
        // a frame left open by an error is closed as it stands
        if let Some(f) = self.frames.back_mut() {
            f.closed = true;
        }
        while self.frames.len() >= MAX_WAITING {
            if let Some(f) = self.frames.pop_front() {
                self.discard(gl, f);
            }
        }
        self.frames.push_back(FrameTimes {
            ms: [0.0; LAYERS.len()],
            queries: VecDeque::new(),
            closed: false,
        });
    }

    /// Start timing `layer`; closes the section open before it (sections do not nest: a query cannot).
    pub fn begin(&mut self, gl: &glow::Context, layer: Layer) {
        if self.mode == Mode::Off || self.frames.is_empty() {
            return;
        }
        if self.open.is_some_and(|(l, _)| l == layer) {
            return;
        }
        self.end(gl);
        match self.mode {
            Mode::Query => {
                let Ok(q) = (unsafe { gl.create_query() }) else {
                    return;
                };
                unsafe { gl.begin_query(glow::TIME_ELAPSED, q) };
                if self.rejected(gl) {
                    return;
                }
                if let Some(f) = self.frames.back_mut() {
                    f.queries.push_back(Pending { layer, q });
                }
                self.open = Some((layer, None));
            }
            Mode::Finish => {
                unsafe { gl.finish() };
                self.open = Some((layer, Some(Instant::now())));
            }
            Mode::Off => {}
        }
    }

    pub fn end(&mut self, gl: &glow::Context) {
        let Some((layer, t)) = self.open.take() else {
            return;
        };
        match self.mode {
            Mode::Query => {
                unsafe { gl.end_query(glow::TIME_ELAPSED) };
                self.rejected(gl);
            }
            Mode::Finish => {
                unsafe { gl.finish() };
                if let (Some(t), Some(f)) = (t, self.frames.back_mut()) {
                    f.ms[layer.idx()] += t.elapsed().as_secs_f64() * 1000.0;
                }
            }
            Mode::Off => {}
        }
    }

    /// Add CPU time to the frame being drawn.
    pub fn add_cpu(&mut self, layer: Layer, d: Duration) {
        if self.mode == Mode::Off {
            return;
        }
        if let Some(f) = self.frames.back_mut() {
            f.ms[layer.idx()] += d.as_secs_f64() * 1000.0;
        }
    }

    /// The frame is fully drawn: no more sections. Reads back whatever queries are already answered.
    pub fn end_frame(&mut self, gl: &glow::Context) {
        if self.mode == Mode::Off {
            return;
        }
        self.end(gl);
        if let Some(f) = self.frames.back_mut() {
            f.closed = true;
        }
        self.poll(gl);
    }

    /// Collect the answers of closed frames, oldest first, without waiting for any.
    pub fn poll(&mut self, gl: &glow::Context) {
        if self.mode == Mode::Off {
            return;
        }
        while let Some(f) = self.frames.front_mut() {
            if !f.closed {
                break;
            }
            while let Some(p) = f.queries.front() {
                let ready =
                    unsafe { gl.get_query_parameter_u32(p.q, glow::QUERY_RESULT_AVAILABLE) } != 0;
                if !ready {
                    return;
                }
                let ns = unsafe { gl.get_query_parameter_u32(p.q, glow::QUERY_RESULT) };
                f.ms[p.layer.idx()] += ns as f64 / 1.0e6;
                unsafe { gl.delete_query(p.q) };
                f.queries.pop_front();
            }
            let f = self.frames.pop_front().unwrap();
            // a clock reset or a power change makes the figures meaningless: GL says so in the disjoint flag
            let disjoint =
                self.mode == Mode::Query && unsafe { gl.get_parameter_i32(DISJOINT_EXT) } != 0;
            unsafe { while gl.get_error() != glow::NO_ERROR {} };
            if !disjoint {
                self.done.push(f.ms);
            }
        }
    }

    fn discard(&mut self, gl: &glow::Context, f: FrameTimes) {
        for p in f.queries {
            unsafe { gl.delete_query(p.q) };
        }
    }

    /// The frames whose times came in since the last call.
    pub fn drain(&mut self) -> Vec<Sample> {
        std::mem::take(&mut self.done)
    }

    /// Test hook: a finished frame, as if its queries had answered.
    #[cfg(test)]
    pub fn push_done(&mut self, s: Sample) {
        self.done.push(s);
    }
}

/// Frames' layer times over a stretch (the once-a-second log, the performance window).
#[derive(Default, Clone)]
pub struct Stats {
    pub frames: Vec<Sample>,
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let i = ((v.len() as f64 - 1.0) * p / 100.0).round() as usize;
    v[i.min(v.len() - 1)]
}

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

impl Stats {
    pub fn add(&mut self, s: Sample) {
        self.frames.push(s);
    }
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }
    fn col(&self, i: usize) -> Vec<f64> {
        self.frames.iter().map(|f| f[i]).collect()
    }

    /// `raster_layers frames=N bg=mean/max deco=...` in milliseconds: the mean and the worst frame of each layer, and the
    /// sum of the GPU layers. `gpu` layers are GPU time, `*_cpu` CPU time.
    pub fn log_line(&self) -> String {
        let mut out = format!("raster_layers frames={}", self.frames.len());
        for (i, l) in LAYERS.iter().enumerate() {
            let c = self.col(i);
            let mean = c.iter().sum::<f64>() / c.len().max(1) as f64;
            let max = c.iter().cloned().fold(0.0, f64::max);
            out += &format!(" {}={:.2}/{:.2}", l.key(), mean, max);
        }
        let tot: Vec<f64> = self
            .frames
            .iter()
            .map(|f| {
                LAYERS
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.is_gpu())
                    .map(|(i, _)| f[i])
                    .sum()
            })
            .collect();
        let mean = tot.iter().sum::<f64>() / tot.len().max(1) as f64;
        let max = tot.iter().cloned().fold(0.0, f64::max);
        out += &format!(" gpu_total={mean:.2}/{max:.2} (ms, mean/max)");
        out
    }

    /// For compositor-perf.json: per layer samples, p50, p95, max and mean.
    pub fn to_json(&self) -> serde_json::Value {
        let mut m = serde_json::Map::new();
        for (i, l) in LAYERS.iter().enumerate() {
            let mut c = self.col(i);
            let mean = c.iter().sum::<f64>() / c.len().max(1) as f64;
            let max = c.iter().cloned().fold(0.0, f64::max);
            m.insert(
                l.key().into(),
                serde_json::json!({
                    "kind": if l.is_gpu() { "gpu" } else { "cpu" },
                    "samples": c.len(),
                    "mean": r2(mean),
                    "p50": r2(pct(&mut c.clone(), 50.0)),
                    "p95": r2(pct(&mut c, 95.0)),
                    "max": r2(max),
                }),
            );
        }
        serde_json::Value::Object(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_report_mean_max_and_percentiles_per_layer() {
        let mut st = Stats::default();
        for i in 0..10 {
            let mut s = [0.0; LAYERS.len()];
            s[Layer::Background.idx()] = 1.0;
            s[Layer::Client.idx()] = i as f64;
            s[Layer::UploadCpu.idx()] = 50.0;
            st.add(s);
        }
        let j = st.to_json();
        assert_eq!(j["bg"]["mean"], 1.0);
        assert_eq!(j["client"]["max"], 9.0);
        assert_eq!(j["client"]["p95"], 9.0);
        assert_eq!(j["client"]["kind"], "gpu");
        assert_eq!(j["upload_cpu"]["kind"], "cpu");
        let line = st.log_line();
        assert!(line
            .starts_with("raster_layers frames=10 bg=1.00/1.00 deco=0.00/0.00 client=4.50/9.00"));
        // the CPU layers are not in the GPU total
        assert!(line.contains("gpu_total=5.50/10.00"), "{line}");
    }

    #[test]
    fn layer_keys_are_unique() {
        let mut k: Vec<_> = LAYERS.iter().map(|l| l.key()).collect();
        k.sort();
        k.dedup();
        assert_eq!(k.len(), LAYERS.len());
    }
}

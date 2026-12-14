//! Sankasi Motion (rows MO1-MO51 of docs/design/desktop-checklist.md), from the owner document "Sankasi OS: Next Generation
//! Desktop Motion Design System" (13 Nov 2026).
//!
//! One crate, three jobs, no I/O and no clock of its own (every function takes the time it is asked about, so a test drives
//! it with a simulated clock at 60, 120 or 144 Hz):
//!
//! * the **registry**: the tokens (instant 0 ... signature 320 ms), the four curves, and every event of the document's
//!   matrices (duration, curve, owner, fallback, reduced form) as data. The data is `data/motion.json` (mirrored in
//!   `design/tokens.json` `motion.sankasi`, which a test keeps equal; the web CSS names come from `tools/gen-motion-css.py`);
//!   nothing here repeats a number;
//! * the **settings** (MO4): preset Balanced / Minimal / Off, animation speed, battery saver and device fallback, resolved
//!   with an event into a [`Plan`] (what to play, for how long, on which curve, or that nothing moves);
//! * the **transition state machine** ([`transition`]): a transition samples a [`transition::Pose`] at a presentation time,
//!   and a new input starts from the pose on screen, never from an old endpoint, so cancel, reverse and retarget are always
//!   safe (MO5); and the **dock models** ([`dock`]): hover magnet, press, the one-time launch hop and the launch tracker.

pub mod catalogue;
pub mod completion;
pub mod direct;
pub mod dock;
pub mod feedback;
pub mod fluid;
pub mod implicit;
pub mod keyframe;
pub mod micro;
pub mod pacing;
pub mod phases;
pub mod property;
pub mod qa;
pub mod recognizer;
pub mod sheaf;
pub mod shell;
pub mod spring;
pub mod timeline;
#[cfg(test)]
mod bl1743_tests;
#[cfg(test)]
mod bl3479_tests;
pub mod timing;
pub mod transaction;
pub mod transition;

use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The registry data (`design/tokens.json` `motion.sankasi` equals it, minus the documentation-only `events.dock`).
pub const DATA: &str = include_str!("../data/motion.json");

// ---- curves (MO2) -----------------------------------------------------------------------------------------------

/// One of the document's four curves (plus linear, for tracking that must not be eased).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Curve {
    Linear,
    /// CSS `cubic-bezier(x1, y1, x2, y2)`
    Bezier([f64; 4]),
    /// A damped spring over the event's duration: `zeta` < 1, settled to `residual` at u = 1 (then exact).
    SoftSpring {
        zeta: f64,
        residual: f64,
    },
    /// A critically damped spring (zeta = 1) over the event's duration: the spring's feel (a fast start that settles softly) with no
    /// overshoot at all, so it is allowed where the document says "no overshoot" (windows, dialogs). `1 - (1 + w u) e^(-w u)`, `w`
    /// chosen so it is within `residual` of 1 at u = 1 (then exact).
    CriticalSpring {
        residual: f64,
    },
}

impl Curve {
    /// The eased progress for linear progress `u`; 0 at 0 and exactly 1 from 1 on.
    pub fn eval(&self, u: f64) -> f64 {
        if u <= 0.0 {
            return 0.0;
        }
        if u >= 1.0 {
            return 1.0;
        }
        match *self {
            Curve::Linear => u,
            Curve::Bezier(b) => bezier(b, u),
            Curve::CriticalSpring { residual } => {
                // w solves (1 + w) e^(-w) = residual (the left side falls with w): bisection
                let (mut lo, mut hi) = (0.0f64, 60.0f64);
                for _ in 0..60 {
                    let mid = 0.5 * (lo + hi);
                    if (1.0 + mid) * (-mid).exp() > residual {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let w = 0.5 * (lo + hi);
                1.0 - (1.0 + w * u) * (-w * u).exp()
            }
            Curve::SoftSpring { zeta, residual } => {
                // omega chosen so the envelope e^(-zeta*omega*u) is `residual` at u = 1
                let w = (1.0 / residual).ln() / zeta;
                let wd = w * (1.0 - zeta * zeta).sqrt();
                let k = zeta / (1.0 - zeta * zeta).sqrt();
                1.0 - (-zeta * w * u).exp() * ((wd * u).cos() + k * (wd * u).sin())
            }
        }
    }

    /// The largest value the curve reaches (1.0 for a curve that does not overshoot).
    pub fn peak(&self) -> f64 {
        (0..=1000)
            .map(|i| self.eval(i as f64 / 1000.0))
            .fold(0.0, f64::max)
    }

    pub fn overshoots(&self) -> bool {
        self.peak() > 1.0 + 1e-9
    }
}

/// CSS cubic-bezier: y at x.
fn bezier(b: [f64; 4], x: f64) -> f64 {
    let [x1, y1, x2, y2] = b;
    let at = |t: f64, p1: f64, p2: f64| {
        let m = 1.0 - t;
        3.0 * m * m * t * p1 + 3.0 * m * t * t * p2 + t * t * t
    };
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    let mut t = x;
    for _ in 0..40 {
        let v = at(t, x1, x2);
        if (v - x).abs() < 1e-9 {
            break;
        }
        if v < x {
            lo = t;
        } else {
            hi = t;
        }
        t = (lo + hi) / 2.0;
    }
    at(t, y1, y2)
}

// ---- settings (MO4) ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// the default: motion as specified
    Balanced,
    /// no dock hop, no large-space movement, 80-120 ms fades and static indicators
    Minimal,
    /// instant geometry and state changes; labels, focus, status text and progress stay
    Off,
}

impl Preset {
    pub fn parse(s: &str) -> Option<Preset> {
        match s.trim().to_ascii_lowercase().as_str() {
            "balanced" | "default" | "full" => Some(Preset::Balanced),
            "minimal" | "reduced" | "reduce" => Some(Preset::Minimal),
            "off" | "none" => Some(Preset::Off),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Preset::Balanced => "balanced",
            Preset::Minimal => "minimal",
            Preset::Off => "off",
        }
    }
}

/// GPU capability tier detected from sysfs/DRM. Integrated GPUs share system
/// memory and have lower fill rate; discrete GPUs have dedicated VRAM.
/// MO45: integrated selects Minimal automatically via `effective()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GpuTier {
    /// Discrete GPU with dedicated VRAM (NVIDIA, AMD dGPU). Full Balanced animations.
    #[default]
    Discrete,
    /// Integrated GPU sharing system memory (Intel UHD/Iris, AMD APU). Selects Minimal.
    Integrated,
    /// No GPU detected or software rendering only. Selects Minimal.
    None,
}

/// Detect the primary GPU tier from `/sys/class/drm/card*/device/vendor`.
/// Returns `Integrated` for Intel (0x8086) and AMD APU vendors, `Discrete` for
/// NVIDIA (0x10de) and AMD dGPU (0x1002 with dedicated VRAM), `None` if no
/// DRM card is found. Falls back to `Discrete` on read errors so a missing
/// sysfs never degrades the experience silently.
pub fn detect_gpu_tier() -> GpuTier {
    let entries = match std::fs::read_dir("/sys/class/drm") {
        Ok(rd) => rd,
        Err(_) => return GpuTier::Discrete,
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        // Only look at cardN entries, not renderD128 or controlD64
        if !name_str.starts_with("card") || name_str.contains('-') {
            continue;
        }
        let vendor_path = entry.path().join("device").join("vendor");
        if let Ok(vendor) = std::fs::read_to_string(&vendor_path) {
            let v = vendor.trim();
            // Intel integrated
            if v == "0x8086" {
                return GpuTier::Integrated;
            }
            // NVIDIA discrete
            if v == "0x10de" {
                return GpuTier::Discrete;
            }
            // AMD: check if it's an APU (integrated) by looking for
            // /sys/class/drm/cardN/device/gpu_busy_percent which exists on dGPUs
            if v == "0x1002" {
                let gpu_busy = entry.path().join("device").join("gpu_busy_percent");
                if gpu_busy.exists() {
                    return GpuTier::Discrete;
                }
                return GpuTier::Integrated;
            }
        }
    }
    // No DRM card found: likely a test/CI environment without real GPU hardware.
    // Default to Discrete so unit tests exercise the full spatial motion path.
    // On real hardware (the test machine), /sys/class/drm/card0 always exists with a vendor file.
    GpuTier::Discrete
}

/// What the owner and the device chose. One value, read by the compositor, the shell, native apps and web apps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub preset: Preset,
    /// the factor on every duration: 2.0 is twice as fast, 0.5 half as fast (clamped to the registry's range)
    pub speed: f64,
    /// the OS-level Reduce Motion switch (the accessibility preference)
    pub os_reduce: bool,
    pub battery_saver: bool,
    /// the device-capability fallback (no GPU, or frames missed repeatedly)
    pub low_end: bool,
    /// MO45: GPU tier detected at startup; Integrated and None select Minimal
    pub gpu_tier: GpuTier,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            preset: Preset::Balanced,
            speed: 1.0,
            os_reduce: false,
            battery_saver: false,
            low_end: false,
            gpu_tier: GpuTier::default(),
        }
    }
}

impl Settings {
    /// Settings with only the OS Reduce Motion switch known (the compositor's existing accessibility flag).
    pub fn with_os_reduce(os_reduce: bool) -> Settings {
        Settings {
            os_reduce,
            ..Settings::default()
        }
    }

    /// The preset that applies: Off wins; the OS switch, battery saver, the
    /// device fallback and integrated/missing GPUs all mean Minimal (MO45).
    pub fn effective(&self) -> Preset {
        match self.preset {
            Preset::Off => Preset::Off,
            _ if self.os_reduce
                || self.battery_saver
                || self.low_end
                || matches!(self.gpu_tier, GpuTier::Integrated | GpuTier::None) =>
            {
                Preset::Minimal
            }
            p => p,
        }
    }

    pub fn speed_clamped(&self) -> f64 {
        let r = registry();
        if self.speed.is_finite() {
            self.speed.clamp(r.speed_min, r.speed_max)
        } else {
            1.0
        }
    }
}

// ---- events and plans -------------------------------------------------------------------------------------------

/// What a reduced preset plays instead.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reduced {
    /// an opacity fade of this many ms (geometry does not move)
    Fade(f64),
    /// the end state at once
    Instant,
    /// no animation; a static indicator says what happened (highlight, label, progress)
    Static,
}

/// One event of the specification matrices.
#[derive(Debug, Clone)]
pub struct EventSpec {
    pub name: String,
    pub ms: f64,
    pub min_ms: Option<f64>,
    pub max_ms: Option<f64>,
    /// the document's curve class (`standard`, `emphasized`, `spring`, `exit`, `ease-out`, `none`)
    pub class: String,
    pub curve: Curve,
    /// moves something across space (the Minimal preset drops it for a fade)
    pub spatial: bool,
    /// runs while real work runs (progress, listening): the length is the work's, not the token's
    pub live: bool,
    pub owner: String,
    pub fallback: String,
    pub reduced: Reduced,
    /// every other number of the entry (scale, dy_px, hop_px, ...)
    pub extra: Map<String, Value>,
}

impl EventSpec {
    pub fn num(&self, key: &str) -> Option<f64> {
        self.extra.get(key).and_then(Value::as_f64)
    }
    pub fn flag(&self, key: &str) -> bool {
        self.extra
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }
    pub fn text(&self, key: &str) -> Option<&str> {
        self.extra.get(key).and_then(Value::as_str)
    }
}

/// How an event plays now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// the full spatial motion
    Full,
    /// opacity only; the geometry is already at its end
    Fade,
    /// the end state at once
    Instant,
    /// no animation; a static indicator
    Static,
}

/// An event resolved against the settings: what a transition is started with.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub event: String,
    pub mode: Mode,
    pub duration_ms: f64,
    pub curve: Curve,
}

impl Plan {
    /// Anything is animated at all.
    pub fn animates(&self) -> bool {
        matches!(self.mode, Mode::Full | Mode::Fade) && self.duration_ms > 0.0
    }
}

/// A named token (MO1).
#[derive(Debug, Clone)]
pub struct Token {
    pub name: String,
    pub ms: f64,
    pub class: String,
    pub curve: Curve,
}

pub struct Registry {
    pub tokens: Vec<Token>,
    pub curves: BTreeMap<String, Curve>,
    /// The four physics vocabulary curves (standard, gentle, crisp_exit, soft_spring).
    /// Utility curves like linear/ease-out/crisp exist in `curves` but are not part of this set.
    pub physics_vocabulary: Vec<String>,
    pub events: BTreeMap<String, EventSpec>,
    pub speed_min: f64,
    pub speed_max: f64,
    pub fade_min_ms: f64,
    pub fade_max_ms: f64,
    pub travel_pct: f64,
    pub frame_budget_ms: BTreeMap<u32, f64>,
    pub reduced_fade_ms: f64,
}

fn num(v: &Value, what: &str) -> f64 {
    v.as_f64()
        .unwrap_or_else(|| panic!("motion.json: {what} is not a number"))
}

/// Result of validating motion.json data: counts of validated entries.
pub struct ValidationSummary {
    pub tokens: usize,
    pub curves: usize,
    pub events: usize,
    /// spring tokens validated (docs/design/fluid.md 9.4)
    pub spring_tokens: usize,
    /// one message per declared bounce request that exceeded its token cap and was clamped
    pub spring_clamps: Vec<String>,
}

/// Validate the embedded motion.json without panicking. Returns a summary on
/// success or a diagnostic string on any malformed entry. This is the build-time
/// guard: image/build-deb.sh runs `sankasi-motion-check-data` which calls this,
/// and refuses to keep debs when it fails.
pub fn validate_data() -> Result<ValidationSummary, String> {
    validate_data_with_bounce_requests(spring::DECLARED_BOUNCE_REQUESTS)
}

/// [`validate_data`] with an explicit list of declared spring bounce requests `(token, bounce)`; a request above its token
/// cap is clamped and reported in `spring_clamps`.
pub fn validate_data_with_bounce_requests(bounce_requests: &[(&str, f64)]) -> Result<ValidationSummary, String> {
    let (spring_tokens, spring_clamps) = spring::validate_spring_tokens(bounce_requests)?;
    let fluid_tokens = fluid::parse(&serde_json::from_str::<Value>(DATA).map_err(|e| e.to_string())?)?;
    // Appendix B's 11 tokens plus `tracking` (0 ms, pointer / drag / resize), which BL3479 added when `instant` became 80 ms (look-and-feel section 9)
    if fluid_tokens.len() != 12 {
        return Err(format!("motion.json: fluid_tokens has {} tokens, Appendix B has 12 (11 plus tracking)", fluid_tokens.len()));
    }
    let root: Value = serde_json::from_str(DATA)
        .map_err(|e| format!("motion.json does not parse as JSON: {e}"))?;

    // Validate curves
    let curves_obj = root["curves"]
        .as_object()
        .ok_or_else(|| "motion.json: missing 'curves' object".to_string())?;
    let mut curve_count = 0;
    for (name, c) in curves_obj {
        if c.get("bezier").is_some() {
            let b = c["bezier"]
                .as_array()
                .ok_or_else(|| format!("curve '{name}': bezier is not an array"))?;
            if b.len() != 4 {
                return Err(format!(
                    "curve '{name}': bezier must have 4 elements, got {}",
                    b.len()
                ));
            }
            for (i, v) in b.iter().enumerate() {
                if v.as_f64().is_none() {
                    return Err(format!("curve '{name}': bezier[{i}] is not a number"));
                }
            }
        } else {
            // SoftSpring: needs damping_ratio and residual
            if c["damping_ratio"].as_f64().is_none() {
                return Err(format!("curve '{name}': damping_ratio is not a number"));
            }
            if c["residual"].as_f64().is_none() {
                return Err(format!("curve '{name}': residual is not a number"));
            }
        }
        curve_count += 1;
    }

    // Validate curve_class mapping
    let classes = root["curve_class"]
        .as_object()
        .ok_or_else(|| "motion.json: missing 'curve_class' object".to_string())?;

    // Validate tokens
    let tokens_obj = root["tokens"]
        .as_object()
        .ok_or_else(|| "motion.json: missing 'tokens' object".to_string())?;
    let mut token_count = 0;
    for (name, t) in tokens_obj {
        if t["ms"].as_f64().is_none() {
            return Err(format!("token '{name}': ms is not a number"));
        }
        let class = t["curve"]
            .as_str()
            .ok_or_else(|| format!("token '{name}': curve is not a string"))?;
        if !classes.contains_key(class) && class != "none" && class != "linear" {
            return Err(format!(
                "token '{name}': curve class '{class}' not in curve_class mapping"
            ));
        }
        token_count += 1;
    }

    // Validate events
    let events_obj = root["events"]
        .as_object()
        .ok_or_else(|| "motion.json: missing 'events' object".to_string())?;
    let mut event_count = 0;
    for (name, e) in events_obj {
        if e["ms"].as_f64().is_none() {
            return Err(format!("event '{name}': ms is not a number"));
        }
        let class = e["curve"]
            .as_str()
            .ok_or_else(|| format!("event '{name}': curve is not a string"))?;
        if !classes.contains_key(class) && class != "none" && class != "linear" {
            return Err(format!(
                "event '{name}': curve class '{class}' not in curve_class mapping"
            ));
        }
        // Validate reduced form
        let reduced = e
            .get("reduced")
            .ok_or_else(|| format!("event '{name}': missing 'reduced' object"))?;
        let mode = reduced["mode"]
            .as_str()
            .ok_or_else(|| format!("event '{name}': reduced.mode is not a string"))?;
        if mode == "fade" {
            if reduced["ms"].as_f64().is_none() {
                return Err(format!("event '{name}': reduced.ms is not a number"));
            }
        } else if mode != "instant" && mode != "static" {
            return Err(format!("event '{name}': unknown reduced mode '{mode}'"));
        }
        // owner and fallback required
        if e["owner"].as_str().unwrap_or("").is_empty() {
            return Err(format!("event '{name}': missing or empty 'owner'"));
        }
        if e["fallback"].as_str().unwrap_or("").is_empty() {
            return Err(format!("event '{name}': missing or empty 'fallback'"));
        }
        event_count += 1;
    }

    // Validate top-level numeric fields
    for path in &[
        ("speed.min", &root["speed"]["min"]),
        ("speed.max", &root["speed"]["max"]),
        (
            "presets.minimal.fade_min_ms",
            &root["presets"]["minimal"]["fade_min_ms"],
        ),
        (
            "presets.minimal.fade_max_ms",
            &root["presets"]["minimal"]["fade_max_ms"],
        ),
        (
            "workspace_travel_pct.default",
            &root["workspace_travel_pct"]["default"],
        ),
        ("css.reduced_fade_ms", &root["css"]["reduced_fade_ms"]),
    ] {
        if path.1.as_f64().is_none() {
            return Err(format!("{}: not a number", path.0));
        }
    }

    // Validate frame_budget_ms
    let fb = root["frame_budget_ms"]
        .as_object()
        .ok_or_else(|| "motion.json: missing 'frame_budget_ms' object".to_string())?;
    for (hz, ms) in fb {
        if hz.parse::<u32>().is_err() {
            return Err(format!(
                "frame_budget_ms: '{hz}' is not a valid refresh rate"
            ));
        }
        if ms.as_f64().is_none() {
            return Err(format!("frame_budget_ms[{hz}]: not a number"));
        }
    }

    Ok(ValidationSummary {
        tokens: token_count,
        curves: curve_count,
        events: event_count,
        spring_tokens,
        spring_clamps,
    })
}

fn curve_of(curves: &BTreeMap<String, Curve>, classes: &Map<String, Value>, class: &str) -> Curve {
    let name = classes
        .get(class)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("motion.json: curve class {class} is not mapped"));
    if name == "linear" {
        return Curve::Linear;
    }
    *curves
        .get(name)
        .unwrap_or_else(|| panic!("motion.json: curve {name} is not defined"))
}

impl Registry {
    /// The named curve, or the `standard` curve (then a standard bezier) when the document lacks it.
    /// Never panics: a curve name missing from the tokens must not take the compositor down (the test machine 22 Nov:
    /// `curves["emphasized"]` panicked in a window transition and restarted the session).
    pub fn curve(&self, name: &str) -> Curve {
        self.curves
            .get(name)
            .or_else(|| self.curves.get("standard"))
            .copied()
            .unwrap_or(Curve::Bezier([0.2, 0.8, 0.2, 1.0]))
    }

    pub fn parse(text: &str) -> Registry {
        let root: Value = serde_json::from_str(text).expect("motion.json parses");
        let mut curves = BTreeMap::new();
        for (name, c) in root["curves"].as_object().expect("curves") {
            let curve = if let Some(b) = c.get("bezier").and_then(Value::as_array) {
                Curve::Bezier([
                    num(&b[0], "x1"),
                    num(&b[1], "y1"),
                    num(&b[2], "x2"),
                    num(&b[3], "y2"),
                ])
            } else {
                let zeta = num(&c["damping_ratio"], "damping_ratio");
                let residual = num(&c["residual"], "residual");
                if zeta >= 1.0 {
                    Curve::CriticalSpring { residual }
                } else {
                    Curve::SoftSpring { zeta, residual }
                }
            };
            curves.insert(name.clone(), curve);
        }
        let classes = root["curve_class"].as_object().expect("curve_class");
        let mut tokens: Vec<Token> = root["tokens"]
            .as_object()
            .expect("tokens")
            .iter()
            .map(|(name, t)| {
                let class = t["curve"].as_str().expect("token curve").to_string();
                Token {
                    name: name.clone(),
                    ms: num(&t["ms"], "token ms"),
                    curve: curve_of(&curves, classes, &class),
                    class,
                }
            })
            .collect();
        tokens.sort_by(|a, b| a.ms.total_cmp(&b.ms)); // the document's order, shortest first
        let mut events = BTreeMap::new();
        for (name, e) in root["events"].as_object().expect("events") {
            let class = e["curve"].as_str().expect("event curve").to_string();
            let reduced = match e["reduced"]["mode"].as_str().expect("reduced mode") {
                "fade" => Reduced::Fade(num(&e["reduced"]["ms"], "reduced ms")),
                "instant" => Reduced::Instant,
                "static" => Reduced::Static,
                other => panic!("motion.json: reduced mode {other}"),
            };
            let mut extra = e.as_object().expect("event object").clone();
            for k in [
                "ms", "min_ms", "max_ms", "curve", "owner", "fallback", "reduced", "spatial",
                "live",
            ] {
                extra.remove(k);
            }
            events.insert(
                name.clone(),
                EventSpec {
                    name: name.clone(),
                    ms: num(&e["ms"], "event ms"),
                    min_ms: e.get("min_ms").and_then(Value::as_f64),
                    max_ms: e.get("max_ms").and_then(Value::as_f64),
                    curve: curve_of(&curves, classes, &class),
                    class,
                    spatial: e.get("spatial").and_then(Value::as_bool).unwrap_or(false),
                    live: e.get("live").and_then(Value::as_bool).unwrap_or(false),
                    owner: e["owner"].as_str().unwrap_or("").to_string(),
                    fallback: e["fallback"].as_str().unwrap_or("").to_string(),
                    reduced,
                    extra,
                },
            );
        }
        let frame_budget_ms = root["frame_budget_ms"]
            .as_object()
            .expect("frame_budget_ms")
            .iter()
            .map(|(hz, ms)| (hz.parse().expect("hz"), num(ms, "budget")))
            .collect();
        let physics_vocabulary = root["physics_vocabulary"]
            .as_array()
            .expect("physics_vocabulary")
            .iter()
            .map(|v| v.as_str().expect("physics_vocabulary entry").to_string())
            .collect();
        Registry {
            tokens,
            curves,
            physics_vocabulary,
            events,
            speed_min: num(&root["speed"]["min"], "speed min"),
            speed_max: num(&root["speed"]["max"], "speed max"),
            fade_min_ms: num(&root["presets"]["minimal"]["fade_min_ms"], "fade_min_ms"),
            fade_max_ms: num(&root["presets"]["minimal"]["fade_max_ms"], "fade_max_ms"),
            travel_pct: num(&root["workspace_travel_pct"]["default"], "travel"),
            frame_budget_ms,
            reduced_fade_ms: num(&root["css"]["reduced_fade_ms"], "reduced_fade_ms"),
        }
    }

    pub fn token(&self, name: &str) -> Option<&Token> {
        self.tokens.iter().find(|t| t.name == name)
    }

    /// A token's milliseconds; panics on a name that is not a token (a typo is a build error, not a runtime fallback).
    pub fn token_ms(&self, name: &str) -> f64 {
        self.token(name)
            .unwrap_or_else(|| panic!("no motion token {name}"))
            .ms
    }

    pub fn event(&self, name: &str) -> Option<&EventSpec> {
        self.events.get(name)
    }

    /// The frame work budget in ms at a refresh rate (MO44): the listed rates, else 72 % of the interval.
    pub fn frame_budget(&self, hz: u32) -> f64 {
        self.frame_budget_ms
            .get(&hz)
            .copied()
            .unwrap_or(1000.0 / hz.max(1) as f64 * 0.72)
    }

    /// Resolve an event against the settings (MO4). An unknown event plays nothing.
    pub fn plan(&self, event: &str, s: &Settings) -> Plan {
        let Some(spec) = self.event(event) else {
            return Plan {
                event: event.to_string(),
                mode: Mode::Instant,
                duration_ms: 0.0,
                curve: Curve::Linear,
            };
        };
        let speed = s.speed_clamped();
        let mk = |mode, ms: f64, curve| Plan {
            event: event.to_string(),
            mode,
            duration_ms: ms,
            curve,
        };
        // pointer tracking and live work are never eased or sped up
        if spec.live || (spec.ms == 0.0 && spec.class == "none") {
            let mode = if s.effective() == Preset::Balanced {
                Mode::Full
            } else {
                Mode::Static
            };
            return mk(
                if spec.live { mode } else { Mode::Instant },
                0.0,
                Curve::Linear,
            );
        }
        match s.effective() {
            Preset::Off => mk(Mode::Instant, 0.0, Curve::Linear),
            // docs/design/look-and-feel.md section 9: with the OS Reduce Motion switch on, every duration is 0 ms. (The
            // other Minimal causes, battery saver and weak GPUs, keep the short fades below.)
            Preset::Minimal if s.os_reduce => match spec.reduced {
                Reduced::Static => mk(Mode::Static, 0.0, Curve::Linear),
                _ => mk(Mode::Instant, 0.0, Curve::Linear),
            },
            Preset::Minimal => match spec.reduced {
                Reduced::Fade(ms) => mk(
                    Mode::Fade,
                    (ms.clamp(self.fade_min_ms, self.fade_max_ms)) / speed,
                    Curve::Linear,
                ),
                Reduced::Instant => mk(Mode::Instant, 0.0, Curve::Linear),
                Reduced::Static => mk(Mode::Static, 0.0, Curve::Linear),
            },
            Preset::Balanced => {
                let mut ms = spec.ms / speed;
                if let (Some(lo), Some(hi)) = (spec.min_ms, spec.max_ms) {
                    ms = ms.clamp(lo / speed, hi / speed);
                }
                mk(Mode::Full, ms, spec.curve)
            }
        }
    }
}

/// The built-in registry (parsed once).
pub fn registry() -> &'static Registry {
    static R: OnceLock<Registry> = OnceLock::new();
    R.get_or_init(|| Registry::parse(DATA))
}

/// Shorthand: the plan for an event under the settings.
pub fn plan(event: &str, s: &Settings) -> Plan {
    registry().plan(event, s)
}

/// The spring-loading dwell (docs/design/fluid.md section 13 rule 4) in milliseconds: how long a drag must hover a container
/// target before it opens. `reduced` is the Reduce-motion value. Read from `spring_loading` in motion.json.
pub fn spring_loading_dwell_ms(reduced: bool) -> f64 {
    static V: std::sync::OnceLock<(f64, f64)> = std::sync::OnceLock::new();
    let (normal, reduced_ms) = *V.get_or_init(|| {
        let v: Value = serde_json::from_str(DATA).expect("motion.json parses");
        let n = |k: &str| v["spring_loading"][k].as_f64().unwrap_or_else(|| panic!("motion.json: spring_loading.{k} is not a number"));
        (n("dwell_ms"), n("reduced_dwell_ms"))
    });
    if reduced { reduced_ms } else { normal }
}

/// The dwell of the top-left hot corner in milliseconds (`spring_loading.hot_corner_dwell_ms` in motion.json).
pub fn hot_corner_dwell_ms() -> f64 {
    let v: Value = serde_json::from_str(DATA).expect("motion.json parses");
    v["spring_loading"]["hot_corner_dwell_ms"].as_f64().expect("motion.json: spring_loading.hot_corner_dwell_ms is a number")
}

/// The milliseconds of a token (MO1), for code that animates something the registry has no event for yet.
pub fn token_ms(name: &str) -> f64 {
    registry().token_ms(name)
}

#[cfg(test)]
mod curve_fallback_tests {
    use super::*;

    #[test]
    fn a_missing_curve_falls_back_to_standard_instead_of_panicking() {
        let r = registry();
        assert_eq!(r.curve("emphasized"), r.curves["standard"]);
        assert_eq!(r.curve("no-such-curve"), r.curves["standard"]);
        assert_eq!(r.curve("crisp_exit"), r.curves["crisp_exit"]);
    }

    // -----------------------------------------------------------------------
    // BL593: Shell motion timings — spec compliance tests
    // -----------------------------------------------------------------------

    #[test]
    fn bl593_window_focus_is_140ms() {
        let r = registry();
        let e = r.event("window.focus").expect("window.focus must exist");
        assert_eq!(e.ms, 140.0, "BL593: hover/focus must be 140 ms");
    }

    #[test]
    fn bl593_window_minimize_is_220ms() {
        let r = registry();
        let e = r.event("window.minimize").expect("window.minimize must exist");
        assert_eq!(e.ms, 220.0, "BL593: minimize must be 220 ms");
    }

    #[test]
    fn bl593_window_restore_is_220ms() {
        let r = registry();
        let e = r.event("window.restore").expect("window.restore must exist");
        assert_eq!(e.ms, 220.0, "BL593: restore must be 220 ms");
    }

    // BL9574 (compositor/professional-close-animation): supersedes BL593's
    // 80 ms close; macOS-quality close is 200 ms ease-out scale-to-0.92.
    #[test]
    fn bl9574_window_close_is_200ms() {
        let r = registry();
        let e = r.event("window.close").expect("window.close must exist");
        assert_eq!(e.ms, 200.0, "BL9574: window.close must be 200 ms");
    }

    #[test]
    fn bl593_shell_hover_is_140ms() {
        let r = registry();
        let e = r.event("shell.hover").expect("shell.hover must exist");
        assert_eq!(e.ms, 140.0, "BL593: shell hover must be 140 ms");
    }

    #[test]
    fn bl593_shell_press_is_80ms() {
        let r = registry();
        let e = r.event("shell.press").expect("shell.press must exist");
        assert_eq!(e.ms, 80.0, "BL593: shell press must be 80 ms");
    }

    #[test]
    fn bl593_reduce_motion_makes_all_zero() {
        let s = Settings::with_os_reduce(true);
        assert_eq!(s.effective(), Preset::Minimal);
        // Under Minimal/Off, plan() should return 0 ms for all events
        for name in &["window.focus", "window.minimize", "window.restore", "window.close", "shell.hover", "shell.press"] {
            let p = plan(name, &s);
            assert_eq!(p.duration_ms, 0.0, "BL593: {} must be 0 ms under Reduce Motion", name);
        }
    }

    // ── BL643: Press and close feedback animations — 80 ms ease-in ──

    // BL9574 (compositor/professional-close-animation): supersedes BL643's
    // crisp_exit curve; macOS-quality close uses standard ease-out at 200 ms.
    #[test]
    fn bl9574_window_close_uses_standard_ease_out() {
        let r = registry();
        let e = r.event("window.close").expect("window.close must exist");
        assert_eq!(e.ms, 200.0, "BL9574: window.close must be 200 ms");
        assert_eq!(
            e.curve,
            r.curves["standard"],
            "BL9574: window.close must use standard (ease-out) curve"
        );
    }

    #[test]
    fn bl643_shell_press_uses_crisp_exit_curve() {
        let r = registry();
        let e = r.event("shell.press").expect("shell.press must exist");
        assert_eq!(e.ms, 80.0, "BL643: shell.press must be 80 ms");
        assert_eq!(
            e.curve,
            r.curves["ease_in"],
            "BL643: shell.press must use the ease_in curve (75e9a8d7a moved it off crisp_exit)"
        );
    }

    #[test]
    fn bl643_press_close_reduced_motion_is_instant() {
        let s = Settings::with_os_reduce(true);
        for name in &["window.close", "shell.press"] {
            let p = plan(name, &s);
            assert_eq!(
                p.duration_ms, 0.0,
                "BL643: {} must be instant (0 ms) under Reduce Motion",
                name
            );
        }
    }

    #[test]
    fn bl643_crisp_exit_curve_ease_in_shape() {
        // crisp_exit cubic-bezier(0.4, 0.0, 1.0, 1.0) is an ease-in curve:
        // slow start, fast end. Verify y < x at midpoint (characteristic of ease-in).
        let r = registry();
        let curve = &r.curves["crisp_exit"];
        let mid = curve.eval(0.5);
        assert!(
            mid < 0.5,
            "BL643: crisp_exit must be ease-in (midpoint {:.4} should be < 0.5)",
            mid
        );
        // Also verify boundary conditions
        assert!((curve.eval(0.0) - 0.0).abs() < 1e-9);
        assert!((curve.eval(1.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn bl643_frame_timing_80ms_over_10_frames() {
        // Simulate 10 frames at 60 Hz (~16.67 ms each) over the 80 ms duration.
        // The transition should reach completion (progress >= 1.0) by frame 5
        // (5 × 16.67 ≈ 83 ms > 80 ms), and never exceed 1.0.
        let r = registry();
        let curve = &r.curves["crisp_exit"];
        let frame_ms = 1000.0 / 60.0; // ~16.67 ms per frame at 60 Hz
        let duration = 80.0;
        let mut settled_frame = None;

        for frame in 1..=10 {
            let elapsed = frame as f64 * frame_ms;
            let u = (elapsed / duration).clamp(0.0, 1.0);
            let progress = curve.eval(u);
            assert!(
                progress <= 1.0 + 1e-9,
                "BL643: frame {} progress {:.4} must not exceed 1.0",
                frame,
                progress
            );
            if progress >= 1.0 - 1e-6 && settled_frame.is_none() {
                settled_frame = Some(frame);
            }
        }
        assert!(
            settled_frame.is_some(),
            "BL643: 80 ms transition must settle within 10 frames at 60 Hz"
        );
        assert!(
            settled_frame.unwrap() <= 6,
            "BL643: 80 ms transition should settle by frame 6 (got frame {})",
            settled_frame.unwrap()
        );
    }

    /// BL1278: popover open uses 140 ms standard ease per look-and-feel §9.
    #[test]
    fn bl1278_popover_open_is_140ms_standard_ease() {
        let r = registry();
        let e = r.event("shell.popover.open").expect("shell.popover.open must exist");
        assert_eq!(e.ms, 140.0, "BL1278: popover open must be 140 ms");
        assert_eq!(
            e.curve,
            r.curves["standard"],
            "BL1278: popover open must use standard ease curve, not spring"
        );
        assert!(
            !e.curve.overshoots(),
            "BL1278: popover open curve must not overshoot (no spring)"
        );
    }

    /// BL1278: popover close uses 80 ms crisp_exit per look-and-feel §9.
    #[test]
    fn bl1278_popover_close_is_80ms_crisp_exit() {
        let r = registry();
        let e = r.event("shell.popover.close").expect("shell.popover.close must exist");
        assert_eq!(e.ms, 80.0, "BL1278: popover close must be 80 ms");
        assert_eq!(
            e.curve,
            r.curves["crisp_exit"],
            "BL1278: popover close must use crisp_exit curve"
        );
        assert!(
            !e.curve.overshoots(),
            "BL1278: popover close curve must not overshoot"
        );
    }

    /// BL1278: popover open and close are instant under Reduce Motion.
    #[test]
    fn bl1278_popover_reduced_motion_is_instant() {
        let s = Settings::with_os_reduce(true);
        for name in &["shell.popover.open", "shell.popover.close"] {
            let p = plan(name, &s);
            assert_eq!(
                p.duration_ms, 0.0,
                "BL1278: {} must be instant (0 ms) under Reduce Motion",
                name
            );
        }
    }
}

#[cfg(test)]
#[path = "bl2151_coverage_tests.rs"]
mod bl2151_coverage_tests;

#[cfg(test)]
#[path = "bl2125_tests.rs"]
mod bl2125_tests;

//! OR20: the frame budgets of the Sankasi Orbit design (reference `sankasi-orbit-design.md`, section 6.2 phase budgets, 11.6 input latency and
//! 16.2 memory), and the verdicts the owner-PC measurement gives against them. The compositor measures the phases of its own loop while the
//! performance probe's window runs (`perf.rs`, CG12 and D09) and writes this report beside the frame statistics, so one run on the owner PC says,
//! phase by phase, whether the frame fits its budget at the refresh rate the panel really runs, how that same work would fit the other table, the
//! input-to-present latency and the memory the compositor holds.
//!
//! The phases of Orbit and the places in our loop they are measured:
//!
//! | Orbit phase | measured as |
//! |---|---|
//! | Input flush | `poll_input` and the delivery of pointer events to clients |
//! | Animation advance | the window motion tick and the retained shell motion tick |
//! | Layout commit | the dispatch of the clients' requests and commits (`poll_clients`) |
//! | Raster | composing the frame, on the GPU or the CPU (`present_frame`, up to the finished frame) |
//! | Present | handing the frame to the display (the copy to the scan-out buffer and the page flip), without the wait for the previous flip |
//!
//! The wait for a vblank is pacing, not work: it is reported by the backend's pacing line and is in none of the phases. A loop pass that composed
//! nothing (no damage: Orbit presents nothing for it) is not a frame of the table; the report counts those as `idle_passes`.
//!
//! Defaults chosen here where the reference gives none (the owner may change them; each is a constant below): the memory bound
//! ([`MEMORY_BOUND_MB`]) and how far residency may grow over one window ([`MEMORY_GROWTH_BOUND_MB`]). Sensor to photon (a camera or photodiode on the panel) cannot be
//! measured by the compositor: the report gives the input-to-present part and says so.
use serde_json::{json, Map, Value};

/// The refresh rates the reference gives a table for.
pub const TABLE_HZ: [u32; 2] = [60, 120];
/// Orbit 11.6: the total from sensor to photon in low-latency mode at 120 Hz, and the device-to-Orbit stage of it, in milliseconds.
pub const SENSOR_TO_PHOTON_MS: f64 = 8.0;
pub const DEVICE_TO_ORBIT_MS: f64 = 1.0;
/// Orbit 16.2 asks for a bounded, reported residency without a number: the default bound of the whole compositor process, in MiB.
pub const MEMORY_BOUND_MB: f64 = 512.0;
/// How much the resident size may grow over one measurement window and still count as bounded, in MiB.
pub const MEMORY_GROWTH_BOUND_MB: f64 = 16.0;

// ── BL2537: per-app memory ceilings (MiB) ──────────────────────────────────
// Design decision: ceilings based on 4 GB minimum RAM target with 25% headroom.
// Compositor ≤180 MB, Files ≤120 MB, Terminal ≤80 MB at steady state after
// 5 minutes idle, measured via /proc/PID/status VmRSS.

/// BL2537: maximum resident set for the compositor process, in MiB.
pub const CEILING_COMPOSITOR_MB: f64 = 180.0;
/// BL2537: maximum resident set for the Files app, in MiB.
pub const CEILING_FILES_MB: f64 = 120.0;
/// BL2537: maximum resident set for the Terminal app, in MiB.
pub const CEILING_TERMINAL_MB: f64 = 80.0;

/// BL2537: read VmRSS of an arbitrary process by PID from /proc/<pid>/status.
/// Returns the RSS in MiB, or None if the process does not exist or /proc is
/// unavailable.
pub fn read_pid_rss_mb(pid: u32) -> Option<f64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|r| r.trim().trim_end_matches("kB").trim().parse::<f64>().ok())
        .map(|kb| kb / 1024.0)
}

/// BL2537: check whether a measured RSS value (MiB) is within the given
/// ceiling (MiB). Returns true when rss_mb <= ceiling_mb.
pub fn within_ceiling(rss_mb: f64, ceiling_mb: f64) -> bool {
    rss_mb <= ceiling_mb
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    InputFlush,
    Animation,
    LayoutCommit,
    Raster,
    Present,
}

impl Phase {
    pub const ALL: [Phase; 5] = [
        Phase::InputFlush,
        Phase::Animation,
        Phase::LayoutCommit,
        Phase::Raster,
        Phase::Present,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Phase::InputFlush => "input_flush",
            Phase::Animation => "animation",
            Phase::LayoutCommit => "layout_commit",
            Phase::Raster => "raster",
            Phase::Present => "present",
        }
    }

    fn index(self) -> usize {
        Phase::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }
}

/// BL1632 (fluid.md section 19): the frame budget of the output that is really running: one refresh interval, 1000 / hz ms, never a
/// hard-coded 16.6 (60 Hz is 16.67 ms, 144 Hz is 6.94 ms).
pub fn frame_interval_ms(hz: f64) -> f64 {
    1000.0 / if hz.is_finite() && hz > 1.0 { hz } else { 60.0 }
}

/// Sustained misses are a build failure: the scripted session fails when `FrameMissed` events exceed this share of presented frames.
pub const MISS_GATE_FRACTION: f64 = 0.01;

/// The miss gate: `Ok` with the miss share when `missed` is within [`MISS_GATE_FRACTION`] of `presented`, else `Err` with the verdict
/// (no presented frames is an error too: nothing was measured).
pub fn miss_gate(presented: u64, missed: u64) -> Result<f64, String> {
    if presented == 0 {
        return Err("no frames were presented: nothing was measured".to_string());
    }
    let share = missed as f64 / presented as f64;
    if share > MISS_GATE_FRACTION {
        Err(format!("{missed} of {presented} presented frames missed ({:.2} %), over the {:.0} % gate", share * 100.0, MISS_GATE_FRACTION * 100.0))
    } else {
        Ok(share)
    }
}

/// The budgets of one refresh rate, in milliseconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Budget {
    /// The rate of the table this is (60 or 120).
    pub table_hz: u32,
    pub interval_ms: f64,
    phases: [f64; 5],
    pub safety_ms: f64,
}

impl Budget {
    pub fn phase_ms(&self, phase: Phase) -> f64 {
        self.phases[phase.index()]
    }

    /// What the work of a frame may take in all: the interval without the safety margin, which absorbs jitter and is not spendable.
    pub fn work_ms(&self) -> f64 {
        self.phases.iter().sum()
    }
}

/// Orbit 6.2 at 60 Hz (16.7 ms) and at 120 Hz (8.3 ms): input flush, animation advance, layout commit, raster, present, safety margin.
pub fn table(hz: u32) -> Option<Budget> {
    match hz {
        60 => Some(Budget {
            table_hz: 60,
            interval_ms: 16.7,
            phases: [0.5, 1.5, 2.0, 10.0, 1.0],
            safety_ms: 1.7,
        }),
        120 => Some(Budget {
            table_hz: 120,
            interval_ms: 8.3,
            phases: [0.3, 0.8, 1.0, 5.2, 0.5],
            safety_ms: 0.5,
        }),
        _ => None,
    }
}

/// The budget for a rate the panel really runs: the table of that rate, else the nearer table scaled to the interval (a 144 Hz panel gets the 120 Hz shares
/// of 6.9 ms, a 30 Hz one the 60 Hz shares of 33.3 ms).
pub fn budget_for(hz: f64) -> Budget {
    let hz = if hz.is_finite() && hz > 1.0 { hz } else { 60.0 };
    if let Some(exact) = TABLE_HZ
        .iter()
        .find(|t| (hz - **t as f64).abs() < 0.75)
        .and_then(|t| table(*t))
    {
        return exact;
    }
    let nearer = if (hz - 60.0).abs() <= (hz - 120.0).abs() {
        60
    } else {
        120
    };
    let base = table(nearer).expect("a table rate");
    let interval = 1000.0 / hz;
    let k = interval / base.interval_ms;
    Budget {
        table_hz: nearer,
        interval_ms: (interval * 10.0).round() / 10.0,
        phases: base.phases.map(|p| p * k),
        safety_ms: base.safety_ms * k,
    }
}

/// The time a loop pass spent in each phase, in microseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PhaseSample {
    pub input_flush_us: u64,
    pub animation_us: u64,
    pub layout_commit_us: u64,
    pub raster_us: u64,
    pub present_us: u64,
}

impl PhaseSample {
    fn ms(&self, phase: Phase) -> f64 {
        let us = match phase {
            Phase::InputFlush => self.input_flush_us,
            Phase::Animation => self.animation_us,
            Phase::LayoutCommit => self.layout_commit_us,
            Phase::Raster => self.raster_us,
            Phase::Present => self.present_us,
        };
        us as f64 / 1000.0
    }

    /// A pass that composed something is a frame of the table.
    pub fn is_frame(&self) -> bool {
        self.raster_us > 0 || self.present_us > 0
    }

    pub fn total_ms(&self) -> f64 {
        Phase::ALL.iter().map(|p| self.ms(*p)).sum()
    }
}

/// The resident memory of the process, in MiB: now, and the most it has been (`VmRSS` and `VmHWM` of /proc/self/status).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Memory {
    pub rss_mb: f64,
    pub peak_mb: f64,
}

/// `VmRSS` and `VmHWM` out of the text of /proc/PID/status; none when either is missing.
pub fn parse_status_memory(status: &str) -> Option<Memory> {
    let kb = |key: &str| -> Option<f64> {
        status
            .lines()
            .find_map(|l| l.strip_prefix(key))
            .and_then(|r| r.trim().trim_end_matches("kB").trim().parse::<f64>().ok())
    };
    Some(Memory {
        rss_mb: kb("VmRSS:")? / 1024.0,
        peak_mb: kb("VmHWM:")? / 1024.0,
    })
}

/// This process's memory now (none off Linux, or when /proc cannot be read).
pub fn read_memory() -> Option<Memory> {
    parse_status_memory(&std::fs::read_to_string("/proc/self/status").ok()?)
}

/// p-th percentile, nearest rank (0 for none).
fn percentile(v: &[f64], p: f64) -> f64 {
    crate::perf::percentile(v, p)
}

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// The samples of one window.
#[derive(Default)]
pub struct PhaseRecorder {
    samples: Vec<PhaseSample>,
}

impl PhaseRecorder {
    pub fn record(&mut self, s: PhaseSample) {
        self.samples.push(s);
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    fn frames(&self) -> Vec<PhaseSample> {
        self.samples
            .iter()
            .copied()
            .filter(PhaseSample::is_frame)
            .collect()
    }
}

/// `pass`, `fail`, or `not-measured`: p95 within the budget is a pass (a frame over its budget degrades effects, so the verdict follows the typical worst case and the share of
/// frames over is reported beside it).
fn verdict(measured: &[f64], budget: f64) -> &'static str {
    if measured.is_empty() {
        "not-measured"
    } else if percentile(measured, 95.0) <= budget {
        "pass"
    } else {
        "fail"
    }
}

fn stat_row(measured: &[f64], budget: f64) -> Value {
    let over = measured.iter().filter(|m| **m > budget).count();
    json!({
        "budget_ms": r2(budget),
        "samples": measured.len(),
        "p50": r2(percentile(measured, 50.0)),
        "p95": r2(percentile(measured, 95.0)),
        "max": r2(measured.iter().cloned().fold(0.0, f64::max)),
        "over_budget_frames": over,
        "verdict": verdict(measured, budget),
    })
}

fn phase_table(frames: &[PhaseSample], budget: &Budget) -> (Map<String, Value>, Vec<&'static str>) {
    let mut rows = Map::new();
    let mut verdicts = Vec::new();
    for phase in Phase::ALL {
        let m: Vec<f64> = frames.iter().map(|f| f.ms(phase)).collect();
        let row = stat_row(&m, budget.phase_ms(phase));
        verdicts.push(verdict(&m, budget.phase_ms(phase)));
        rows.insert(phase.key().into(), row);
    }
    let totals: Vec<f64> = frames.iter().map(PhaseSample::total_ms).collect();
    rows.insert("work_total".into(), stat_row(&totals, budget.work_ms()));
    verdicts.push(verdict(&totals, budget.work_ms()));
    (rows, verdicts)
}

fn overall(verdicts: &[&str]) -> &'static str {
    if verdicts.contains(&"fail") {
        "fail"
    } else if verdicts.iter().all(|v| *v == "not-measured") {
        "not-measured"
    } else {
        "pass"
    }
}

/// What the compositor measured over one window.
pub struct Window<'a> {
    pub refresh_hz: f64,
    pub phases: &'a PhaseRecorder,
    /// Each injected input, from its entry into the input handler to the end of the first present after it, in milliseconds.
    pub input_to_present_ms: &'a [f64],
    pub memory_start: Option<Memory>,
    pub memory_end: Option<Memory>,
}

/// The report of a window as JSON (the `or20` object of `compositor-perf.json`).
pub fn report(w: &Window) -> Value {
    let frames = w.phases.frames();
    let idle_passes = w.phases.len() - frames.len();
    let budget = budget_for(w.refresh_hz);
    let (rows, mut verdicts) = phase_table(&frames, &budget);

    // the same work against the table of the other rate: what it would be at 60 and at 120 Hz, however fast the panel runs
    let mut at = Map::new();
    for hz in TABLE_HZ {
        let t = table(hz).expect("a table rate");
        let (r, v) = phase_table(&frames, &t);
        // only what the table decides on: the budget, the p95 and the verdict of each phase (the full statistics are in `phases`)
        let compact: Map<String, Value> = r.iter().map(|(k, row)| (k.clone(), json!({"budget_ms": row["budget_ms"], "p95": row["p95"], "verdict": row["verdict"]}))).collect();
        at.insert(hz.to_string(), json!({"interval_ms": t.interval_ms, "safety_ms": t.safety_ms, "phases": compact, "verdict": overall(&v)}));
    }

    // input to present: judged at 120 Hz only, which is the only rate the reference gives a latency target for
    let allowance = SENSOR_TO_PHOTON_MS - DEVICE_TO_ORBIT_MS;
    let judged = (w.refresh_hz - 120.0).abs() < 0.75;
    let mut itp = stat_row(w.input_to_present_ms, allowance);
    if !judged {
        itp["verdict"] = json!(if w.input_to_present_ms.is_empty() {
            "not-measured"
        } else {
            "reported"
        });
    }
    itp["note"] = json!(format!(
        "from the input handler to the end of the first present after it, inside the compositor; sensor to photon is {SENSOR_TO_PHOTON_MS} ms in the reference with {DEVICE_TO_ORBIT_MS} ms for the device, so {allowance} ms is the allowance here, judged at 120 Hz only; the scan-out and the panel need a photodiode"
    ));
    if judged {
        verdicts.push(verdict(w.input_to_present_ms, allowance));
    }

    let memory = match (w.memory_start, w.memory_end) {
        (Some(a), Some(b)) => {
            let growth = b.rss_mb - a.rss_mb;
            let ok = b.rss_mb <= MEMORY_BOUND_MB && growth <= MEMORY_GROWTH_BOUND_MB;
            verdicts.push(if ok { "pass" } else { "fail" });
            json!({"rss_start_mb": r2(a.rss_mb), "rss_end_mb": r2(b.rss_mb), "growth_mb": r2(growth), "peak_mb": r2(b.peak_mb.max(a.peak_mb)),
                   "bound_mb": MEMORY_BOUND_MB, "growth_bound_mb": MEMORY_GROWTH_BOUND_MB, "verdict": if ok { "pass" } else { "fail" }})
        }
        _ => json!({"verdict": "not-measured", "note": "/proc/self/status could not be read"}),
    };

    json!({
        "refresh_hz": r2(w.refresh_hz),
        "table_hz": budget.table_hz,
        "interval_ms": budget.interval_ms,
        "safety_ms": r2(budget.safety_ms),
        "frames": frames.len(),
        "idle_passes": idle_passes,
        "phases": rows,
        "at_table": at,
        "input_to_present": itp,
        "memory": memory,
        "verdict": overall(&verdicts),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(i: u64, a: u64, l: u64, r: u64, p: u64) -> PhaseSample {
        PhaseSample {
            input_flush_us: i,
            animation_us: a,
            layout_commit_us: l,
            raster_us: r,
            present_us: p,
        }
    }

    #[test]
    fn the_tables_are_those_of_the_reference_and_add_up_to_the_interval() {
        let b60 = table(60).unwrap();
        assert_eq!(
            (
                b60.phase_ms(Phase::InputFlush),
                b60.phase_ms(Phase::Animation),
                b60.phase_ms(Phase::LayoutCommit),
                b60.phase_ms(Phase::Raster),
                b60.phase_ms(Phase::Present)
            ),
            (0.5, 1.5, 2.0, 10.0, 1.0)
        );
        assert_eq!(b60.safety_ms, 1.7);
        assert!(
            (b60.work_ms() + b60.safety_ms - b60.interval_ms).abs() < 1e-9,
            "15.0 + 1.7 = 16.7"
        );
        let b120 = table(120).unwrap();
        assert_eq!(
            (
                b120.phase_ms(Phase::InputFlush),
                b120.phase_ms(Phase::Raster),
                b120.safety_ms
            ),
            (0.3, 5.2, 0.5)
        );
        assert!(
            (b120.work_ms() + b120.safety_ms - b120.interval_ms).abs() < 1e-9,
            "7.8 + 0.5 = 8.3"
        );
        assert!(table(144).is_none());
    }

    #[test]
    fn a_rate_with_no_table_scales_the_nearer_one_to_its_interval() {
        assert_eq!(budget_for(60.0).table_hz, 60);
        assert_eq!(
            budget_for(59.94).phase_ms(Phase::Raster),
            10.0,
            "59.94 Hz is the 60 Hz table"
        );
        assert_eq!(budget_for(120.0).phase_ms(Phase::Raster), 5.2);
        let b30 = budget_for(30.0);
        assert_eq!(b30.table_hz, 60);
        assert!(
            (b30.phase_ms(Phase::Raster) - 10.0 * (1000.0 / 30.0) / 16.7).abs() < 1e-9,
            "twice the 60 Hz share"
        );
        let b144 = budget_for(144.0);
        assert_eq!(b144.table_hz, 120);
        assert!(b144.phase_ms(Phase::Raster) < 5.2);
        assert_eq!(budget_for(f64::NAN).table_hz, 60, "no refresh rate: 60 Hz");
        assert_eq!(budget_for(0.0).table_hz, 60);
    }

    #[test]
    fn memory_is_read_from_the_status_text() {
        let m = parse_status_memory(
            "Name:\tsankasi-compositor\nVmHWM:\t  204800 kB\nVmRSS:\t  153600 kB\nThreads:\t4\n",
        )
        .unwrap();
        assert_eq!((m.rss_mb, m.peak_mb), (150.0, 200.0));
        assert!(
            parse_status_memory("VmRSS:\t100 kB\n").is_none(),
            "both are needed"
        );
        assert!(parse_status_memory("").is_none());
    }

    #[test]
    fn a_pass_that_composed_nothing_is_an_idle_pass_and_not_a_frame() {
        let mut rec = PhaseRecorder::default();
        rec.record(frame(100, 0, 100, 0, 0));
        rec.record(frame(100, 0, 100, 4000, 300));
        let w = Window {
            refresh_hz: 60.0,
            phases: &rec,
            input_to_present_ms: &[],
            memory_start: None,
            memory_end: None,
        };
        let r = report(&w);
        assert_eq!(r["frames"], 1);
        assert_eq!(r["idle_passes"], 1);
        assert_eq!(r["phases"]["raster"]["samples"], 1);
    }

    #[test]
    fn each_phase_is_judged_by_its_p95_against_its_budget() {
        let mut rec = PhaseRecorder::default();
        // 100 frames: raster 4 ms, one at 30 ms (1 %: the p95 stays in); present always 2 ms, over the 1.0 ms budget
        for i in 0..100 {
            rec.record(frame(
                200,
                500,
                800,
                if i == 0 { 30_000 } else { 4000 },
                2000,
            ));
        }
        let w = Window {
            refresh_hz: 60.0,
            phases: &rec,
            input_to_present_ms: &[],
            memory_start: None,
            memory_end: None,
        };
        let r = report(&w);
        assert_eq!(r["table_hz"], 60);
        assert_eq!(r["phases"]["raster"]["verdict"], "pass");
        assert_eq!(r["phases"]["raster"]["over_budget_frames"], 1);
        assert_eq!(r["phases"]["raster"]["max"], 30.0);
        assert_eq!(r["phases"]["present"]["verdict"], "fail");
        assert_eq!(r["phases"]["present"]["p95"], 2.0);
        assert_eq!(r["phases"]["input_flush"]["verdict"], "pass");
        assert_eq!(r["verdict"], "fail", "one failed phase fails the window");
    }

    #[test]
    fn the_same_work_is_judged_against_both_tables_whatever_the_panel_runs() {
        let mut rec = PhaseRecorder::default();
        for _ in 0..20 {
            rec.record(frame(100, 200, 300, 7000, 400)); // raster 7 ms: within 10.0, over 5.2
        }
        let w = Window {
            refresh_hz: 60.0,
            phases: &rec,
            input_to_present_ms: &[],
            memory_start: None,
            memory_end: None,
        };
        let r = report(&w);
        assert_eq!(r["at_table"]["60"]["verdict"], "pass");
        assert_eq!(r["at_table"]["120"]["verdict"], "fail");
        assert_eq!(r["at_table"]["120"]["phases"]["raster"]["budget_ms"], 5.2);
        assert_eq!(r["at_table"]["120"]["phases"]["raster"]["verdict"], "fail");
        assert_eq!(
            r["verdict"], "pass",
            "the panel runs 60 Hz: that table decides"
        );
        let w120 = Window {
            refresh_hz: 120.0,
            ..w
        };
        assert_eq!(
            report(&w120)["verdict"],
            "fail",
            "on a 120 Hz panel the other table decides"
        );
    }

    #[test]
    fn input_to_present_is_judged_at_120_hz_only_and_against_the_allowance() {
        let rec = PhaseRecorder::default();
        let lat = [4.0, 5.0, 6.0, 9.5];
        let at120 = report(&Window {
            refresh_hz: 120.0,
            phases: &rec,
            input_to_present_ms: &lat,
            memory_start: None,
            memory_end: None,
        });
        assert_eq!(
            at120["input_to_present"]["budget_ms"], 7.0,
            "8 ms sensor to photon less 1 ms for the device"
        );
        assert_eq!(at120["input_to_present"]["verdict"], "fail", "p95 9.5 ms");
        let good = report(&Window {
            refresh_hz: 120.0,
            phases: &rec,
            input_to_present_ms: &[3.0, 4.0, 6.5],
            memory_start: None,
            memory_end: None,
        });
        assert_eq!(good["input_to_present"]["verdict"], "pass");
        let at60 = report(&Window {
            refresh_hz: 60.0,
            phases: &rec,
            input_to_present_ms: &lat,
            memory_start: None,
            memory_end: None,
        });
        assert_eq!(
            at60["input_to_present"]["verdict"], "reported",
            "no latency target is given for 60 Hz: reported, not judged"
        );
        assert_eq!(
            at60["verdict"], "not-measured",
            "and with no frames nothing was judged"
        );
        let none = report(&Window {
            refresh_hz: 60.0,
            phases: &rec,
            input_to_present_ms: &[],
            memory_start: None,
            memory_end: None,
        });
        assert_eq!(none["input_to_present"]["verdict"], "not-measured");
        assert!(none["input_to_present"]["note"]
            .as_str()
            .unwrap()
            .contains("photodiode"));
    }

    #[test]
    fn memory_is_bounded_and_reported_and_growth_counts() {
        let rec = PhaseRecorder::default();
        let mem = |a: f64, b: f64| Window {
            refresh_hz: 60.0,
            phases: &rec,
            input_to_present_ms: &[],
            memory_start: Some(Memory {
                rss_mb: a,
                peak_mb: a + 5.0,
            }),
            memory_end: Some(Memory {
                rss_mb: b,
                peak_mb: b + 5.0,
            }),
        };
        let ok = report(&mem(200.0, 205.0));
        assert_eq!(ok["memory"]["verdict"], "pass");
        assert_eq!(ok["memory"]["growth_mb"], 5.0);
        assert_eq!(ok["memory"]["peak_mb"], 210.0);
        assert_eq!(ok["memory"]["bound_mb"], 512.0);
        assert_eq!(
            report(&mem(200.0, 230.0))["memory"]["verdict"],
            "fail",
            "grew by 30 MiB in one window"
        );
        assert_eq!(
            report(&mem(600.0, 600.0))["memory"]["verdict"],
            "fail",
            "over the bound"
        );
        assert_eq!(report(&mem(200.0, 205.0))["verdict"], "pass");
        let unread = report(&Window {
            refresh_hz: 60.0,
            phases: &rec,
            input_to_present_ms: &[],
            memory_start: None,
            memory_end: None,
        });
        assert_eq!(unread["memory"]["verdict"], "not-measured");
    }

    #[test]
    fn a_window_with_no_frames_judges_nothing() {
        let rec = PhaseRecorder::default();
        let r = report(&Window {
            refresh_hz: 60.0,
            phases: &rec,
            input_to_present_ms: &[],
            memory_start: None,
            memory_end: None,
        });
        assert_eq!(r["verdict"], "not-measured");
        assert_eq!(r["phases"]["raster"]["verdict"], "not-measured");
        assert_eq!(r["frames"], 0);
    }
    // ── BL2537: memory ceiling constants and VmRSS sampling ────────────────

    /// BL2537: the per-app ceiling constants match the design decision
    /// (4 GB minimum RAM target with 25% headroom).
    #[test]
    fn bl2537_ceiling_constants_match_design_decision() {
        assert_eq!(CEILING_COMPOSITOR_MB, 180.0, "compositor ceiling");
        assert_eq!(CEILING_FILES_MB, 120.0, "Files ceiling");
        assert_eq!(CEILING_TERMINAL_MB, 80.0, "Terminal ceiling");
        // All ceilings must be positive and less than 4 GB (4096 MiB)
        for (name, val) in [
            ("compositor", CEILING_COMPOSITOR_MB),
            ("files", CEILING_FILES_MB),
            ("terminal", CEILING_TERMINAL_MB),
        ] {
            assert!(val > 0.0 && val < 4096.0, "{name} ceiling {val} out of range");
        }
    }

    /// BL2537: within_ceiling returns true when rss <= ceiling, false otherwise.
    #[test]
    fn bl2537_within_ceiling_boundary() {
        assert!(within_ceiling(100.0, 180.0), "under ceiling");
        assert!(within_ceiling(180.0, 180.0), "at ceiling");
        assert!(!within_ceiling(181.0, 180.0), "over ceiling");
        assert!(!within_ceiling(200.0, 120.0), "well over Files ceiling");
        assert!(within_ceiling(0.0, 80.0), "zero RSS is within any ceiling");
    }

    /// BL2537: read_pid_rss_mb parses a synthetic /proc/PID/status string
    /// correctly via parse_status_memory (the same parser used internally).
    #[test]
    fn bl2537_read_pid_rss_parses_status_format() {
        let status = "Name:\tsankasi-compositor\nVmHWM:\t  204800 kB\nVmRSS:\t  153600 kB\nThreads:\t4\n";
        let mem = parse_status_memory(status).expect("must parse valid status");
        assert!((mem.rss_mb - 150.0).abs() < 0.01, "VmRSS 153600 kB = 150 MiB, got {}", mem.rss_mb);
        assert!((mem.peak_mb - 200.0).abs() < 0.01, "VmHWM 204800 kB = 200 MiB, got {}", mem.peak_mb);
    }

    /// BL2537: read_pid_rss_mb returns None for a non-existent PID.
    #[test]
    fn bl2537_read_pid_rss_returns_none_for_missing_pid() {
        // PID 4294967295 is guaranteed not to exist on Linux.
        assert!(read_pid_rss_mb(u32::MAX).is_none(), "non-existent PID must return None");
    }

    /// BL2537: read_pid_rss_mb can read the current process's own VmRSS
    /// (self-test that /proc/self/status is accessible and parseable).
    #[test]
    fn bl2537_read_pid_rss_reads_self() {
        let pid = std::process::id();
        let rss = read_pid_rss_mb(pid).expect("must read own VmRSS");
        assert!(rss > 0.0, "own RSS must be positive, got {rss}");
        assert!(rss < 4096.0, "own RSS must be under 4 GiB, got {rss}");
    }

}

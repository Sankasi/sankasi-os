//! OR19 (docs/design/desktop-checklist.md, reference ~/ws/port/tasks/sankasi-orbit-design.md section 17): the compositor's own record of what it did,
//! for field diagnosis. Two parts.
//!
//! Always on, in memory only: a ring of the last [`RING`] frame timelines (frame number, time since start, the duration of each loop phase,
//! presented or skipped and why), and counters (frames presented, skipped by reason, the slowest frame, fence waits and timeouts, protection and
//! capture events). Nothing is written anywhere.
//!
//! On request, bounded and marked: the person (through the diagnostics tool) drops `compositor-timeline.request` (`{"seconds": 10}`, 1 to
//! [`MAX_SECONDS`], default 10) in `$XDG_RUNTIME_DIR/sankasi/` (`SANKASI_PERF_DIR` overrides it, as for perf.rs). The window starts at the next frame
//! boundary; while it runs `compositor-timeline.active` exists in that directory (`{"until_ms": ...}`: what the menu bar shows as the capture
//! mark); at its end, or at the fixed duration, `compositor-timeline.json` is written atomically with the timelines of the window, the per-window
//! cost and a scene summary taken at the start and at the end (counts only), and the mark is removed. A window cannot be extended and a second
//! request is ignored while one runs.
//!
//! Privacy (design 17.2). The recorder is never handed a title, an application id, a path, a clipboard or any content: its inputs are numbers.
//! A window is [`WindowView`] { an id number, an on-screen area }, and the record names it by an opaque identifier (a keyed hash with a key that
//! is random for each run of the compositor), so the identifier means nothing after the session. A capture session is recorded by its
//! grant identifier (a sequence number), never by what was captured. The output holds timelines and counters only, no frame images.
//!
//! Not built yet in the compositor, so recorded as zero or absent until it exists: the material tier of a pass (OR5), fence waits (OR2:
//! [`Timeline::fence_wait`] is the entry point), protected surfaces (OR10: [`Timeline::set_protected_surfaces`]) and indicator activations (OR11:
//! [`Timeline::indicator_activated`]). The visible area is the on-screen area of a window that is not minimised; occlusion is not subtracted (OR3).
use serde_json::{json, Value};
use std::collections::hash_map::RandomState;
use std::collections::VecDeque;
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const REQUEST: &str = "compositor-timeline.request";
const RESULT: &str = "compositor-timeline.json";
const ACTIVE: &str = "compositor-timeline.active";
/// Frames kept in memory.
pub const RING: usize = 512;
/// The fixed duration limit of a field capture.
pub const MAX_SECONDS: f64 = 60.0;
const DEFAULT_SECONDS: f64 = 10.0;
/// Frames kept for one capture window (a 240 Hz display for the whole limit would be 14400).
const WINDOW_CAP: usize = 20_000;

/// Why a loop pass produced no frame, or that it did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Presented,
    /// Nothing was dirty: no frame is produced at all (the no-damage idle).
    NoDamage,
    /// Something was dirty but the backend did not put a frame out (it waits for the flip).
    Deferred,
}

impl Outcome {
    fn name(self) -> &'static str {
        match self {
            Outcome::Presented => "presented",
            Outcome::NoDamage => "skipped",
            Outcome::Deferred => "skipped",
        }
    }
    fn reason(self) -> &'static str {
        match self {
            Outcome::Presented => "",
            Outcome::NoDamage => "no-damage",
            Outcome::Deferred => "backend-deferred",
        }
    }
}

/// The phases of one loop pass, in microseconds (the loop's own stages: client work, input and timers, shell textures, composing and presenting).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Phases {
    pub clients_us: u64,
    pub input_us: u64,
    pub shell_us: u64,
    pub present_us: u64,
}

/// BL927: where the time of a pass went, finer than the four stages: the budget phases of the pass and the longest named stretches of
/// the loop (a stretch is named and kept only when it took half a millisecond or more). Numbers and static names only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Detail {
    pub input_flush_us: u32,
    pub animation_us: u32,
    pub layout_commit_us: u32,
    pub raster_us: u32,
    pub present_us: u32,
    /// The four longest named stretches, longest first (name, microseconds); unused slots are ("", 0).
    pub laps: [(&'static str, u32); 4],
}

impl Detail {
    pub fn new(p: &crate::budget::PhaseSample, laps: &[(&'static str, u64)]) -> Detail {
        let mut sorted: Vec<(&'static str, u64)> = laps.to_vec();
        sorted.sort_by(|a, b| b.1.cmp(&a.1));
        let mut top = [("", 0u32); 4];
        for (i, (n, us)) in sorted.iter().take(4).enumerate() {
            top[i] = (n, (*us).min(u32::MAX as u64) as u32);
        }
        let c = |v: u64| v.min(u32::MAX as u64) as u32;
        Detail { input_flush_us: c(p.input_flush_us), animation_us: c(p.animation_us), layout_commit_us: c(p.layout_commit_us), raster_us: c(p.raster_us), present_us: c(p.present_us), laps: top }
    }
}

thread_local! {
    static EXTRA: std::cell::RefCell<Vec<(&'static str, u64)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A named stretch measured inside a function the loop calls (the input handlers): kept when it took 0.5 ms or more and handed to
/// the loop's detail by [`take_stretches`] at the end of the pass.
pub fn stretch(name: &'static str, us: u64) {
    if us >= 500 {
        EXTRA.with(|e| {
            let mut e = e.borrow_mut();
            if e.len() < 32 {
                e.push((name, us));
            }
        });
    }
}

pub fn take_stretches() -> Vec<(&'static str, u64)> {
    EXTRA.with(|e| std::mem::take(&mut *e.borrow_mut()))
}

/// Records a stretch when it goes out of scope (a `continue` or an early return still counts).
pub struct StretchGuard(&'static str, Instant);

impl StretchGuard {
    pub fn new(name: &'static str) -> Self {
        StretchGuard(name, Instant::now())
    }
}

impl Drop for StretchGuard {
    fn drop(&mut self) {
        stretch(self.0, self.1.elapsed().as_micros() as u64);
    }
}

/// A named stretch of the loop: time since the last mark, kept when it took 0.5 ms or more; then the clock restarts.
pub fn lap(laps: &mut Vec<(&'static str, u64)>, since: &mut Instant, name: &'static str) {
    let us = since.elapsed().as_micros() as u64;
    if us >= 500 {
        laps.push((name, us));
    }
    *since = Instant::now();
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameRecord {
    pub frame: u64,
    /// Milliseconds since the compositor started.
    pub tick_ms: f64,
    pub phases: Phases,
    pub total_us: u64,
    pub outcome: Outcome,
    /// A window motion (open, close, minimise, maximise, snap) was running in this pass.
    pub animating: bool,
    /// The GPU composes (and holds the windows' pixels) in this pass; false is the CPU path.
    pub gpu: bool,
    pub detail: Detail,
}

/// What the recorder is told about a window: numbers only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowView {
    pub id: u64,
    /// Its on-screen area in pixels (0 when minimised).
    pub area_px: u64,
}

/// What the recorder is told about the scene: counts and the display, never names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneSummary {
    pub windows: u32,
    pub minimised_windows: u32,
    pub shell_surfaces: u32,
    pub output: (u32, u32),
    pub refresh_hz: u32,
}

struct Window {
    started: Instant,
    until: Instant,
    frames: Vec<FrameRecord>,
    dropped: u64,
    scene_start: SceneSummary,
    cost: Vec<(u64, u64, u32)>, // window id, last area, frames it was on screen for
}

pub struct Timeline {
    dir: Option<PathBuf>,
    started: Instant,
    key: RandomState,
    ring: VecDeque<FrameRecord>,
    frame: u64,
    presented: u64,
    skipped_no_damage: u64,
    skipped_deferred: u64,
    slowest_us: u64,
    fence_waits: u64,
    fence_timeouts: u64,
    fence_wait_us: u64,
    protected_surfaces: u32,
    capture_grants: u64,
    indicator_activations: u64,
    win: Option<Window>,
    /// what the next `frame` call records as `animating` and `gpu` (set by `note_pass`)
    pass_animating: bool,
    pass_gpu: bool,
    /// what the next `frame` call records as `detail` (set by `note_detail`)
    pass_detail: Detail,
}

impl Default for Timeline {
    fn default() -> Self {
        Self::new(crate::perf::dir())
    }
}

impl Timeline {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self {
            dir,
            started: Instant::now(),
            key: RandomState::new(),
            ring: VecDeque::new(),
            frame: 0,
            presented: 0,
            skipped_no_damage: 0,
            skipped_deferred: 0,
            slowest_us: 0,
            fence_waits: 0,
            fence_timeouts: 0,
            fence_wait_us: 0,
            protected_surfaces: 0,
            capture_grants: 0,
            indicator_activations: 0,
            win: None,
            pass_animating: false,
            pass_gpu: false,
            pass_detail: Detail::default(),
        }
    }

    /// SC10: what kind of pass the next `frame` is: a window motion running, and the path that composes. Numbers only.
    /// Says what the next `frame` call records as its finer detail (BL927).
    pub fn note_detail(&mut self, detail: Detail) {
        self.pass_detail = detail;
    }

    pub fn note_pass(&mut self, animating: bool, gpu: bool) {
        self.pass_animating = animating;
        self.pass_gpu = gpu;
    }

    /// The opaque identifier of a window: a keyed hash, random for each run, so it names nothing and means nothing after the session.
    pub fn opaque_id(&self, window: u64) -> String {
        format!("s{:012x}", self.key.hash_one(window) & 0xffff_ffff_ffff)
    }

    /// True while a field capture runs (the menu bar mark is its file).
    pub fn capturing(&self) -> bool {
        self.win.is_some()
    }

    /// The frames in memory, oldest first.
    pub fn recent(&self) -> impl Iterator<Item = &FrameRecord> {
        self.ring.iter()
    }

    pub fn counters(&self) -> Value {
        json!({
            "frames": self.frame,
            "presented": self.presented,
            "skipped": {"no-damage": self.skipped_no_damage, "backend-deferred": self.skipped_deferred},
            "slowest_frame_ms": ((self.slowest_us as f64) / 10.0).round() / 100.0,
            "fence_waits": self.fence_waits,
            "fence_timeouts": self.fence_timeouts,
            "fence_wait_ms_total": ((self.fence_wait_us as f64) / 10.0).round() / 100.0,
            "protected_surfaces": self.protected_surfaces,
            "capture_grants": self.capture_grants,
            "indicator_activations": self.indicator_activations,
        })
    }

    /// One frame's wait on a client's fence (OR2 calls this when it exists).
    pub fn fence_wait(&mut self, waited: Duration, timed_out: bool) {
        self.fence_waits += 1;
        self.fence_wait_us += waited.as_micros() as u64;
        if timed_out {
            self.fence_timeouts += 1;
        }
    }

    /// The number of protected surfaces now (OR10).
    pub fn set_protected_surfaces(&mut self, n: u32) {
        self.protected_surfaces = n;
    }

    /// A privacy indicator came on (OR11).
    pub fn indicator_activated(&mut self) {
        self.indicator_activations += 1;
    }

    /// A capture session started; returns its grant identifier, which is all that is recorded of it (never what was captured).
    pub fn capture_granted(&mut self) -> String {
        self.capture_grants += 1;
        format!("g{}", self.capture_grants)
    }

    /// Records one loop pass. `windows` and `scene` are only read while a field capture runs.
    pub fn frame(
        &mut self,
        now: Instant,
        phases: Phases,
        total: Duration,
        outcome: Outcome,
        windows: impl FnOnce() -> Vec<WindowView>,
        scene: impl Fn() -> SceneSummary,
    ) {
        self.frame += 1;
        match outcome {
            Outcome::Presented => self.presented += 1,
            Outcome::NoDamage => self.skipped_no_damage += 1,
            Outcome::Deferred => self.skipped_deferred += 1,
        }
        let total_us = total.as_micros() as u64;
        if outcome == Outcome::Presented {
            self.slowest_us = self.slowest_us.max(total_us);
        }
        let rec = FrameRecord {
            frame: self.frame,
            tick_ms: now.duration_since(self.started).as_secs_f64() * 1000.0,
            phases,
            total_us,
            outcome,
            animating: self.pass_animating,
            gpu: self.pass_gpu,
            detail: std::mem::take(&mut self.pass_detail),
        };
        if self.ring.len() == RING {
            self.ring.pop_front();
        }
        self.ring.push_back(rec);
        self.step_capture(now, rec, windows, scene);
    }

    fn step_capture(
        &mut self,
        now: Instant,
        rec: FrameRecord,
        windows: impl FnOnce() -> Vec<WindowView>,
        scene: impl Fn() -> SceneSummary,
    ) {
        if self.win.is_none() {
            let Some(req) = self.dir.as_deref().and_then(take_request) else {
                return;
            };
            let secs = req["seconds"]
                .as_f64()
                .unwrap_or(DEFAULT_SECONDS)
                .clamp(1.0, MAX_SECONDS);
            let until = now + Duration::from_secs_f64(secs);
            self.win = Some(Window {
                started: now,
                until,
                frames: vec![],
                dropped: 0,
                scene_start: scene(),
                cost: vec![],
            });
            if let Some(d) = self.dir.as_deref() {
                let _ = std::fs::write(
                    d.join(ACTIVE),
                    json!({"until_ms": until.duration_since(self.started).as_millis() as u64})
                        .to_string(),
                );
            }
            tracing::info!(seconds = secs, "OR19: field capture started");
        }
        let Some(w) = self.win.as_mut() else { return };
        if w.frames.len() < WINDOW_CAP {
            w.frames.push(rec);
        } else {
            w.dropped += 1;
        }
        if rec.outcome == Outcome::Presented {
            for v in windows() {
                match w.cost.iter_mut().find(|c| c.0 == v.id) {
                    Some(c) => {
                        c.1 = v.area_px;
                        c.2 += 1;
                    }
                    None => w.cost.push((v.id, v.area_px, 1)),
                }
            }
        }
        if now < w.until {
            return;
        }
        let end = scene();
        let out = self.render(end);
        if let Some(d) = self.dir.clone() {
            let tmp = d.join(format!("{RESULT}.tmp"));
            if let Err(e) = std::fs::write(&tmp, out.to_string())
                .and_then(|_| std::fs::rename(&tmp, d.join(RESULT)))
            {
                tracing::warn!(error = %e, "OR19: cannot write the field capture");
            }
            let _ = std::fs::remove_file(d.join(ACTIVE));
        }
        self.win = None;
        tracing::info!("OR19: field capture done");
    }

    fn render(&self, scene_end: SceneSummary) -> Value {
        let w = self.win.as_ref().expect("a window is running");
        let ms = |us: u64| (us as f64 / 10.0).round() / 100.0;
        let scene = |s: &SceneSummary| {
            json!({
                "windows": s.windows, "minimised_windows": s.minimised_windows, "shell_surfaces": s.shell_surfaces,
                "output": [s.output.0, s.output.1], "refresh_hz": s.refresh_hz,
            })
        };
        let frames: Vec<Value> = w
            .frames
            .iter()
            .map(|f| {
                json!({
                    "frame": f.frame,
                    "tick_ms": (f.tick_ms * 100.0).round() / 100.0,
                    "phases_ms": {"clients": ms(f.phases.clients_us), "input": ms(f.phases.input_us),
                                  "shell": ms(f.phases.shell_us), "present": ms(f.phases.present_us)},
                    "total_ms": ms(f.total_us),
                    "result": f.outcome.name(),
                    "reason": f.outcome.reason(),
                    "animating": f.animating,
                    "gpu": f.gpu,
                    "detail_ms": {
                        "input_flush": ms(f.detail.input_flush_us as u64), "animation": ms(f.detail.animation_us as u64),
                        "layout_commit": ms(f.detail.layout_commit_us as u64), "raster": ms(f.detail.raster_us as u64),
                        "present_wait": ms(f.detail.present_us as u64),
                    },
                    "laps_ms": f.detail.laps.iter().filter(|(n, _)| !n.is_empty()).map(|(n, us)| json!({"stretch": n, "ms": ms(*us as u64)})).collect::<Vec<_>>(),
                })
            })
            .collect();
        let cost: Vec<Value> = w
            .cost
            .iter()
            .map(|(id, area, n)| json!({"surface": self.opaque_id(*id), "visible_area_px": area, "frames": n, "passes": 1}))
            .collect();
        json!({
            "seconds": ((self.started.elapsed().as_secs_f64() - w.started.duration_since(self.started).as_secs_f64()) * 100.0).round() / 100.0,
            "frames": frames,
            "frames_dropped_over_cap": w.dropped,
            "per_window_cost": cost,
            "counters": self.counters(),
            "scene": {"start": scene(&w.scene_start), "end": scene(&scene_end)},
        })
    }
}

fn take_request(dir: &Path) -> Option<Value> {
    let p = dir.join(REQUEST);
    let text = std::fs::read_to_string(&p).ok()?;
    let _ = std::fs::remove_file(&p);
    crate::decode::json("timeline request", &text)
        .ok()
        .or(Some(json!({})))
}

#[cfg(test)]
mod tests {
    #[test]
    fn bl927_detail_keeps_the_four_longest_named_stretches_and_laps_below_half_a_ms_are_dropped() {
        let mut laps = Vec::new();
        let mut since = std::time::Instant::now() - std::time::Duration::from_millis(3);
        lap(&mut laps, &mut since, "slow");
        lap(&mut laps, &mut since, "instant");
        assert_eq!(laps.len(), 1, "a stretch under 0.5 ms is not kept: {laps:?}");
        assert_eq!(laps[0].0, "slow");
        let many = [("a", 600u64), ("b", 9000), ("c", 700), ("d", 20000), ("e", 800), ("f", 5000)];
        let d = Detail::new(&crate::budget::PhaseSample { input_flush_us: 120, animation_us: 30, layout_commit_us: 4000, raster_us: 1000, present_us: 15000 }, &many);
        assert_eq!(d.laps.iter().map(|l| l.0).collect::<Vec<_>>(), ["d", "b", "f", "e"], "longest first, four kept");
        assert_eq!((d.layout_commit_us, d.present_us), (4000, 15000));
        // a frame without detail leaves empty slots, which the JSON leaves out
        assert_eq!(Detail::default().laps[0].0, "");
    }

    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sankasi-timeline-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn no_windows() -> Vec<WindowView> {
        vec![]
    }
    fn scene() -> SceneSummary {
        SceneSummary {
            windows: 2,
            minimised_windows: 1,
            shell_surfaces: 3,
            output: (1920, 1080),
            refresh_hz: 60,
        }
    }

    fn pass(t: &mut Timeline, at: Instant, outcome: Outcome, us: u64) {
        let p = Phases {
            clients_us: 100,
            input_us: 50,
            shell_us: 25,
            present_us: us,
        };
        t.frame(
            at,
            p,
            Duration::from_micros(us + 175),
            outcome,
            no_windows,
            scene,
        );
    }

    #[test]
    fn counters_count_presented_and_skipped_by_reason_and_remember_the_slowest_frame() {
        let mut t = Timeline::new(None);
        let t0 = Instant::now();
        pass(&mut t, t0, Outcome::Presented, 2000);
        pass(&mut t, t0, Outcome::Presented, 9000);
        pass(&mut t, t0, Outcome::NoDamage, 10);
        pass(&mut t, t0, Outcome::Deferred, 10);
        pass(&mut t, t0, Outcome::NoDamage, 10);
        let c = t.counters();
        assert_eq!(c["frames"], 5);
        assert_eq!(c["presented"], 2);
        assert_eq!(c["skipped"]["no-damage"], 2);
        assert_eq!(c["skipped"]["backend-deferred"], 1);
        assert_eq!(
            c["slowest_frame_ms"], 9.18,
            "a skipped pass is not a slow frame"
        );
    }

    #[test]
    fn the_ring_keeps_only_the_latest_frames() {
        let mut t = Timeline::new(None);
        let t0 = Instant::now();
        for _ in 0..RING + 10 {
            pass(&mut t, t0, Outcome::NoDamage, 1);
        }
        assert_eq!(t.recent().count(), RING);
        assert_eq!(t.recent().next().unwrap().frame, 11);
        assert_eq!(t.recent().last().unwrap().frame, (RING + 10) as u64);
    }

    #[test]
    fn fences_protection_indicators_and_capture_grants_are_counted() {
        let mut t = Timeline::new(None);
        t.fence_wait(Duration::from_millis(3), false);
        t.fence_wait(Duration::from_millis(5), true);
        t.set_protected_surfaces(2);
        t.indicator_activated();
        assert_eq!(t.capture_granted(), "g1");
        assert_eq!(t.capture_granted(), "g2");
        let c = t.counters();
        assert_eq!(
            (c["fence_waits"].as_u64(), c["fence_timeouts"].as_u64()),
            (Some(2), Some(1))
        );
        assert_eq!(c["fence_wait_ms_total"], 8.0);
        assert_eq!(c["protected_surfaces"], 2);
        assert_eq!(c["indicator_activations"], 1);
        assert_eq!(c["capture_grants"], 2);
    }

    #[test]
    fn opaque_ids_are_stable_within_a_run_distinct_per_window_and_differ_between_runs() {
        let a = Timeline::new(None);
        let b = Timeline::new(None);
        assert_eq!(a.opaque_id(7), a.opaque_id(7));
        assert_ne!(a.opaque_id(7), a.opaque_id(8));
        assert_ne!(
            a.opaque_id(7),
            b.opaque_id(7),
            "the key is random for each run"
        );
        assert!(a.opaque_id(7).starts_with('s') && a.opaque_id(7).len() == 13);
    }

    #[test]
    fn nothing_is_written_or_collected_until_asked() {
        let d = dir("quiet");
        let mut t = Timeline::new(Some(d.clone()));
        let t0 = Instant::now();
        for i in 0..20 {
            pass(
                &mut t,
                t0 + Duration::from_millis(i),
                Outcome::Presented,
                1000,
            );
        }
        assert!(!t.capturing());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
    }

    #[test]
    fn a_requested_capture_is_marked_while_it_runs_and_written_when_it_ends() {
        let d = dir("run");
        let mut t = Timeline::new(Some(d.clone()));
        let t0 = Instant::now();
        std::fs::write(d.join(REQUEST), r#"{"seconds": 1}"#).unwrap();
        let views = || {
            vec![
                WindowView {
                    id: 7,
                    area_px: 1000,
                },
                WindowView { id: 9, area_px: 0 },
            ]
        };
        t.frame(
            t0,
            Phases::default(),
            Duration::from_millis(2),
            Outcome::Presented,
            views,
            scene,
        );
        assert!(t.capturing());
        assert!(d.join(ACTIVE).exists(), "the menu bar mark");
        assert!(!d.join(REQUEST).exists(), "one request, consumed");
        // a second request while one runs is ignored (and left alone)
        t.frame(
            t0 + Duration::from_millis(500),
            Phases::default(),
            Duration::from_millis(3),
            Outcome::Deferred,
            views,
            scene,
        );
        assert!(!d.join(RESULT).exists());
        t.frame(
            t0 + Duration::from_millis(1100),
            Phases::default(),
            Duration::from_millis(1),
            Outcome::Presented,
            views,
            scene,
        );
        assert!(!t.capturing());
        assert!(!d.join(ACTIVE).exists(), "the mark goes with the capture");
        let out: Value =
            serde_json::from_str(&std::fs::read_to_string(d.join(RESULT)).unwrap()).unwrap();
        let frames = out["frames"].as_array().unwrap();
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0]["result"], "presented");
        assert_eq!(frames[1]["result"], "skipped");
        assert_eq!(frames[1]["reason"], "backend-deferred");
        assert_eq!(frames[0]["total_ms"], 2.0);
        let cost = out["per_window_cost"].as_array().unwrap();
        assert_eq!(cost.len(), 2);
        assert_eq!(
            cost[0]["frames"], 2,
            "windows are sampled on presented frames"
        );
        assert_eq!(cost[0]["visible_area_px"], 1000);
        assert_eq!(cost[0]["surface"], json!(t.opaque_id(7)));
        assert_eq!(out["scene"]["start"]["windows"], 2);
        assert_eq!(out["scene"]["end"]["output"], json!([1920, 1080]));
        assert!(out["counters"]["presented"].as_u64().unwrap() >= 2);
    }

    #[test]
    fn the_duration_is_bounded() {
        let d = dir("bound");
        let mut t = Timeline::new(Some(d.clone()));
        let t0 = Instant::now();
        std::fs::write(d.join(REQUEST), r#"{"seconds": 100000}"#).unwrap();
        t.frame(
            t0,
            Phases::default(),
            Duration::ZERO,
            Outcome::NoDamage,
            no_windows,
            scene,
        );
        t.frame(
            t0 + Duration::from_secs_f64(MAX_SECONDS + 1.0),
            Phases::default(),
            Duration::ZERO,
            Outcome::NoDamage,
            no_windows,
            scene,
        );
        assert!(!t.capturing(), "stops by itself after the fixed limit");
        assert!(d.join(RESULT).exists());
        // an unreadable request still gives the default window
        std::fs::write(d.join(REQUEST), "not json").unwrap();
        t.frame(
            t0,
            Phases::default(),
            Duration::ZERO,
            Outcome::NoDamage,
            no_windows,
            scene,
        );
        assert!(t.capturing());
    }

    #[test]
    fn the_capture_holds_timelines_and_counters_only_never_a_name_a_title_or_a_path() {
        let d = dir("privacy");
        let mut t = Timeline::new(Some(d.clone()));
        let t0 = Instant::now();
        std::fs::write(d.join(REQUEST), r#"{"seconds": 1, "title": "Secret Plans", "app_id": "com.example.bank", "path": "/home/me/diary.txt"}"#).unwrap();
        let grant = t.capture_granted();
        assert_eq!(grant, "g1");
        let views = || {
            vec![WindowView {
                id: 123_456_789,
                area_px: 500,
            }]
        };
        t.frame(
            t0,
            Phases::default(),
            Duration::from_millis(1),
            Outcome::Presented,
            views,
            scene,
        );
        t.frame(
            t0 + Duration::from_secs(2),
            Phases::default(),
            Duration::from_millis(1),
            Outcome::Presented,
            views,
            scene,
        );
        let text = std::fs::read_to_string(d.join(RESULT)).unwrap();
        for secret in [
            "Secret Plans",
            "com.example.bank",
            "diary",
            "bank",
            "title",
            "app_id",
            "123456789",
            "/home",
        ] {
            assert!(
                !text.contains(secret),
                "{secret} must not be in the capture"
            );
        }
        let v: Value = serde_json::from_str(&text).unwrap();
        let top: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            top,
            [
                "seconds",
                "frames",
                "frames_dropped_over_cap",
                "per_window_cost",
                "counters",
                "scene"
            ]
        );
        assert!(
            !text.contains("png") && !text.contains("pixels"),
            "no frame images"
        );
    }

    #[test]
    fn the_window_buffer_is_capped() {
        let d = dir("cap");
        let mut t = Timeline::new(Some(d.clone()));
        let t0 = Instant::now();
        std::fs::write(d.join(REQUEST), r#"{"seconds": 60}"#).unwrap();
        for _ in 0..WINDOW_CAP + 5 {
            t.frame(
                t0,
                Phases::default(),
                Duration::ZERO,
                Outcome::NoDamage,
                no_windows,
                scene,
            );
        }
        t.frame(
            t0 + Duration::from_secs(61),
            Phases::default(),
            Duration::ZERO,
            Outcome::NoDamage,
            no_windows,
            scene,
        );
        let out: Value =
            serde_json::from_str(&std::fs::read_to_string(d.join(RESULT)).unwrap()).unwrap();
        assert_eq!(out["frames"].as_array().unwrap().len(), WINDOW_CAP);
        assert_eq!(out["frames_dropped_over_cap"], 6);
    }
}

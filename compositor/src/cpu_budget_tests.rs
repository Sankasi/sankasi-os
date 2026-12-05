//! BL1631 (docs/design/fluid.md section 19): the CPU budgets of the performance table, measured against the real entry points
//! (no reimplementation) and written as a JSON artifact per run.
//!
//! | metric | entry point measured | budget |
//! |---|---|---|
//! | `damage_recompute_200_surfaces` | `gpu::damage::diff` + `History::push/plan` + `DamageStats::record_composed` | 0.3 ms |
//! | `hit_test_500_surfaces` | `windows::window_at_point` | 0.5 ms |
//! | `frame_scheduling_decision` | `budget::budget_for` + `game_mode::should_present_frame` | 50 us |
//! | `surface_creation_shared_pool_hit` | `SurfaceHandles::ensure` on a known surface and `recreate` of a lost slot | 200 us |
//! | `spring_step_per_property` | `AnimatedProperty::advance` | 200 ns |
//!
//! Each metric is the median of many repetitions in this thread's CPU time, so a loaded test host cannot make a compliant
//! implementation look slow. A debug build is 20 to 40 times slower than the release build the budgets are written for, so
//! (as BL1760/BL1761) a debug run divides by `SK_BENCH_DEBUG_SCALE` (default 30) and records the scale in the artifact;
//! `cargo test --release` measures the budget as it is. `$SK_BENCH_OUT` names the artifact directory.

use crate::gpu::damage::{diff, History, Item};
use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_motion::property::AnimatedProperty;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
struct Budget {
    metric: &'static str,
    /// the budget, nanoseconds
    budget_ns: f64,
    /// what a round counts as (a recompute, a hit test, ...), for the artifact
    per: &'static str,
}

const BUDGETS: [Budget; 5] = [
    Budget { metric: "damage_recompute_200_surfaces", budget_ns: 300_000.0, per: "frame" },
    Budget { metric: "hit_test_500_surfaces", budget_ns: 500_000.0, per: "hit test" },
    Budget { metric: "frame_scheduling_decision", budget_ns: 50_000.0, per: "decision" },
    Budget { metric: "surface_creation_shared_pool_hit", budget_ns: 200_000.0, per: "creation" },
    Budget { metric: "spring_step_per_property", budget_ns: 200.0, per: "step" },
];

#[derive(Debug, Clone)]
struct Measured {
    metric: &'static str,
    median_ns: f64,
    budget_ns: f64,
}

fn cpu_scale() -> f64 {
    if cfg!(debug_assertions) {
        std::env::var("SK_BENCH_DEBUG_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(30.0)
    } else {
        1.0
    }
}

fn thread_cpu_ns() -> f64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: ts is a valid timespec for the duration of the call.
    let rc = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    assert_eq!(rc, 0);
    ts.tv_sec as f64 * 1e9 + ts.tv_nsec as f64
}

/// Deliberate slowness for the negative test: `extra` of busy CPU added to every call of `metric`.
#[derive(Clone, Copy)]
struct Slowed {
    metric: &'static str,
    extra: Duration,
}

fn spin(extra: Duration) {
    let until = Instant::now() + extra;
    while Instant::now() < until {
        std::hint::spin_loop();
    }
}

/// Median CPU time of one call, nanoseconds, over `rounds` rounds of `batch` calls each.
fn median_ns(metric: &'static str, slowed: Option<Slowed>, rounds: usize, batch: usize, units: usize, mut f: impl FnMut()) -> f64 {
    let rounds = if slowed.is_some() { 9 } else { rounds };
    let extra = slowed.filter(|s| s.metric == metric).map(|s| s.extra);
    let mut per_call: Vec<f64> = Vec::with_capacity(rounds);
    for _ in 0..rounds {
        let t0 = thread_cpu_ns();
        for _ in 0..batch {
            f();
            if let Some(extra) = extra {
                spin(extra * units as u32);
            }
        }
        per_call.push((thread_cpu_ns() - t0) / (batch * units) as f64 / cpu_scale());
    }
    per_call.sort_by(f64::total_cmp);
    per_call[per_call.len() / 2]
}

fn windows_state(n: u64) -> CompositorState {
    let mut st = CompositorState::new(OutputConfig { name: "HEADLESS-1".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, ..Default::default() });
    for i in 0..n {
        crate::windows::add_window(
            &mut st,
            WindowId(i + 1),
            format!("w{i}"),
            Rect { x: (i as i32 % 25) * 70, y: (i as i32 / 25) * 50, width: 300, height: 200 },
            "org.example.bench".into(),
        );
    }
    st
}

fn items(n: u64, shift: i32) -> Vec<Item> {
    (0..n)
        .map(|i| {
            // every tenth surface is animating: it moves each frame
            let moving = i % 10 == 0;
            let x = (i as i32 % 25) * 70 + if moving { shift } else { 0 };
            Item { id: i, key: if moving { 1000 + shift as u64 } else { i }, prev_key: if moving { 999 + shift as u64 } else { i }, rect: Rect { x, y: (i as i32 / 25) * 50, width: 300, height: 200 }, part: None }
        })
        .collect()
}

fn measure(slowed: Option<Slowed>) -> Vec<Measured> {
    let mut out = Vec::new();
    let mut push = |b: &Budget, median_ns: f64| out.push(Measured { metric: b.metric, median_ns, budget_ns: b.budget_ns });

    // damage recompute: 200 surfaces, 20 of them moving
    let (mut history, mut stats) = (History::default(), crate::damage_stats::DamageStats::default());
    let (frames_a, frames_b): (Vec<Vec<Item>>, Vec<Vec<Item>>) = ((0..8).map(|s| items(200, s)).collect(), (1..9).map(|s| items(200, s)).collect());
    let whole = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    let mut k = 0usize;
    push(&BUDGETS[0], median_ns(BUDGETS[0].metric, slowed, 41, 20, 1, || {
        let (prev, cur) = (&frames_a[k % 8], &frames_b[k % 8]);
        k += 1;
        let damage = diff(prev, cur);
        history.push(Some(damage.clone()));
        let plan = history.plan(0, 1920, 1080);
        history.drawn(0);
        stats.record_composed(damage.first().copied().unwrap_or(whole), whole);
        std::hint::black_box(plan);
    }));

    // hit test: 500 surfaces, a point near the bottom of the stack so most windows are visited
    let st = windows_state(500);
    let mut x = 5i32;
    push(&BUDGETS[1], median_ns(BUDGETS[1].metric, slowed, 41, 20, 1, || {
        x = (x + 37) % 1900;
        std::hint::black_box(crate::windows::window_at_point(&st, x, 5));
    }));

    // frame scheduling decision: the frame budget of the refresh rate and whether the cap lets this frame present
    let game = crate::state::GameModeState::default();
    let last = Instant::now();
    let mut hz = 60.0f64;
    push(&BUDGETS[2], median_ns(BUDGETS[2].metric, slowed, 41, 200, 1, || {
        hz = if hz > 143.0 { 60.0 } else { hz + 1.0 };
        std::hint::black_box((crate::budget::budget_for(hz), crate::game_mode::should_present_frame(&game, last)));
    }));

    // surface creation on a shared-pool hit: a known surface asked for again, and a lost slot recreated in place
    let mut pool = crate::surface_pool::SurfaceHandles::new();
    for i in 1..=200u64 {
        pool.ensure(i, 300, 200, 0);
    }
    let mut id = 0u64;
    push(&BUDGETS[3], median_ns(BUDGETS[3].metric, slowed, 41, 20, 1, || {
        id = id % 200 + 1;
        std::hint::black_box(pool.ensure(id, 300, 200, 0));
        if let Some(lost) = pool.lose(id) {
            std::hint::black_box(pool.recreate(lost.id, 300, 200));
        }
        pool.take_telemetry();
    }));

    // spring step: one property for one frame
    let spring = sankasi_motion::fluid::token("geometry.standard").and_then(|t| t.spring()).expect("geometry.standard is a spring");
    let mut props: Vec<AnimatedProperty> = (0..64).map(|i| AnimatedProperty::new(&format!("p{i}"), 0.0, spring.clone())).collect();
    let mut flip = 0.0f64;
    push(&BUDGETS[4], median_ns(BUDGETS[4].metric, slowed, 41, 10, 64, || {
        for p in props.iter_mut() {
            if p.is_at_rest() {
                flip = 400.0 - flip;
                p.animate_to(flip, spring.clone());
            }
            p.advance(1.0 / 60.0);
        }
    }));
    out
}

/// Ok, or an error naming every metric over its budget.
fn gate(measured: &[Measured]) -> Result<(), String> {
    let over: Vec<String> = measured
        .iter()
        .filter(|m| m.median_ns > m.budget_ns)
        .map(|m| format!("{} median {:.0} ns is over its budget of {:.0} ns", m.metric, m.median_ns, m.budget_ns))
        .collect();
    if over.is_empty() {
        Ok(())
    } else {
        Err(over.join("; "))
    }
}

fn artifact(measured: &[Measured], name: &str) -> std::path::PathBuf {
    let dir = std::env::var_os("SK_BENCH_OUT").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("{name}.json"));
    let v = serde_json::json!({
        "bench": "bl1631_cpu_budgets",
        "spec": "docs/design/fluid.md section 19",
        "build": if cfg!(debug_assertions) { "debug" } else { "release" },
        "debug_scale": cpu_scale(),
        "metrics": measured.iter().map(|m| {
            let b = BUDGETS.iter().find(|b| b.metric == m.metric).unwrap();
            serde_json::json!({ "metric": m.metric, "per": b.per, "median_ns": m.median_ns, "budget_ns": m.budget_ns, "pass": m.median_ns <= m.budget_ns })
        }).collect::<Vec<_>>(),
    });
    std::fs::write(&path, serde_json::to_vec_pretty(&v).unwrap()).expect("the bench artifact is written");
    path
}

#[test]
fn bl1631_every_cpu_budget_of_section_19_holds_and_the_run_is_recorded() {
    let measured = measure(None);
    let path = artifact(&measured, "bl1631_cpu_budgets");
    eprintln!("bench result: {}", path.display());
    let written: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let names: Vec<&str> = written["metrics"].as_array().unwrap().iter().map(|m| m["metric"].as_str().unwrap()).collect();
    assert_eq!(names, BUDGETS.iter().map(|b| b.metric).collect::<Vec<_>>(), "every metric of the table is in the artifact");
    if let Err(e) = gate(&measured) {
        panic!("{e}");
    }
}

#[test]
fn bl1631_a_slowed_implementation_fails_and_the_error_names_the_metric() {
    for b in BUDGETS.iter() {
        // spend the whole budget again, and more, in every call: 2x the budget at least
        let extra = Duration::from_nanos((b.budget_ns * 1.5 * cpu_scale()).max(2_000.0) as u64);
        let measured = measure(Some(Slowed { metric: b.metric, extra }));
        let err = gate(&measured).expect_err(&format!("{} slowed past its budget must fail the gate", b.metric));
        assert!(err.contains(b.metric), "the failure names the metric {}: {err}", b.metric);
        let others: Vec<&str> = BUDGETS.iter().map(|o| o.metric).filter(|m| *m != b.metric).collect();
        for o in others {
            assert!(!err.contains(o), "only the slowed metric fails ({} also reported): {err}", o);
        }
    }
}

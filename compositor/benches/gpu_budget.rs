//! BL1630: the GPU composition budget bench (docs/design/fluid.md section 19). Composes 4K scenes through the live GPU render path,
//! reads the GL timer queries, and exits non-zero when the median of 200 frames exceeds a budget by more than 10 %. A host without a
//! real GPU with timer queries (software GL, no EGL) reports "not measured" and exits 0, unless SANKASI_GPU_BENCH_STRICT=1.
use sankasi_compositor::perf::gpu_budget::{gate, measure, NotMeasured, CASES};

fn main() {
    let strict = sankasi_env::var("SANKASI_GPU_BENCH_STRICT").is_ok_and(|v| v == "1");
    let (mut failed, mut unmeasured) = (false, false);
    for case in CASES {
        match measure(&case) {
            Ok(frames) => {
                let verdict = gate(&frames, case.budget_ms);
                println!("{}", verdict.message(case.name));
                failed |= !verdict.is_pass();
            }
            Err(why) => {
                unmeasured = true;
                let why = match why {
                    NotMeasured::NoGl => "no EGL context".to_string(),
                    NotMeasured::SoftwareGl(r) => format!("software GL ({r}): timings say nothing about a GPU budget"),
                    NotMeasured::NoTimerQueries => "no GL timer queries".to_string(),
                };
                println!("{}: NOT MEASURED ({why})", case.name);
            }
        }
    }
    if failed || (strict && unmeasured) {
        std::process::exit(1);
    }
}

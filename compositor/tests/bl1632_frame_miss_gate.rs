//! BL1632: the budget derives from the output's refresh rate and sustained misses fail the build. Scripted headless session at 60 and
//! 144 Hz through the real `frame-miss-gate` binary; a forced stall run must exit non-zero.
use std::process::Command;

/// A small output: this test binary is an unoptimized build, so the scripted scene is kept tiny; the CI gate runs the release binary at
/// its default size.
const SIZE: &str = "64x36";

fn gate(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_frame-miss-gate")).args(args).output().expect("the gate runs");
    (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn the_budget_is_one_over_the_refresh_rate_of_the_actual_output() {
    assert!((sankasi_compositor::budget::frame_interval_ms(60.0) - 16.67).abs() < 0.005);
    assert!((sankasi_compositor::budget::frame_interval_ms(144.0) - 6.94).abs() < 0.005);
    assert!((sankasi_compositor::budget::frame_interval_ms(120.0) - 8.33).abs() < 0.005);
    // not a hard-coded 16.6: it follows whatever the panel runs
    assert_ne!(sankasi_compositor::budget::frame_interval_ms(144.0), sankasi_compositor::budget::frame_interval_ms(60.0));
}

#[test]
fn the_scripted_session_passes_at_60_and_144_hz_with_the_derived_budgets() {
    for (hz, budget) in [("60", "16.67"), ("144", "6.94")] {
        let (code, text) = gate(&["--hz", hz, "--seconds", "4", "--size", SIZE]);
        assert_eq!(code, 0, "{hz} Hz must pass the 1 % gate: {text}");
        assert!(text.contains(&format!("budget {budget} ms")), "{hz} Hz derives {budget} ms: {text}");
        assert!(text.contains("PASS"), "{text}");
    }
}

#[test]
fn a_forced_stall_run_exits_non_zero() {
    // every 10th frame held 40 ms: 10 % of the frames miss
    let (code, text) = gate(&["--hz", "60", "--seconds", "3", "--size", SIZE, "--stall-every", "10", "--stall-ms", "40"]);
    assert_ne!(code, 0, "a forced stall must fail the gate: {text}");
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("FAIL") && text.contains("over the 1 % gate"), "{text}");
    // bad usage is a different status, not a pass
    assert_eq!(gate(&["--bogus"]).0, 2);
}

#[test]
fn the_miss_gate_function_judges_one_percent() {
    use sankasi_compositor::budget::miss_gate;
    assert!(miss_gate(1000, 10).is_ok(), "exactly 1 % is within the gate");
    assert!(miss_gate(1000, 11).is_err());
    assert!(miss_gate(0, 0).is_err(), "nothing measured is not a pass");
}

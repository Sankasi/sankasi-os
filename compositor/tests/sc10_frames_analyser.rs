//! SC10: the analyser behind tools/pc3/check-sc10-animation-frames.sh counts dropped vblanks and slow frames in a field
//! capture. Run against synthetic captures here so the PC check's verdict means what it says.

use std::process::Command;

fn run(frames: &str, extra: &[&str]) -> Option<(i32, String)> {
    let dir = std::env::temp_dir().join(format!("sc10-an-{}-{}", std::process::id(), frames.len()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("capture.json");
    std::fs::write(
        &f,
        format!(r#"{{"frames": {frames}, "scene": {{"end": {{"output": [3840, 2160], "refresh_hz": 60}}}}}}"#),
    )
    .unwrap();
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../tools/pc3/sc10_frames.py");
    let out = Command::new("python3").arg("-I").arg(script).arg(&f).args(extra).output().ok()?;
    let _ = std::fs::remove_dir_all(&dir);
    Some((out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).to_string()))
}

fn frames(skip: std::ops::Range<usize>, total_ms: f64) -> String {
    let v: Vec<String> = (0..40)
        .filter(|i| !skip.contains(i))
        .map(|i| format!(r#"{{"frame": {i}, "tick_ms": {:.1}, "total_ms": {total_ms}, "result": "presented"}}"#, i as f64 * 16.7))
        .collect();
    format!("[{}]", v.join(","))
}

#[test]
fn a_smooth_run_passes_and_three_dropped_vblanks_in_a_row_fail_the_five_percent_allowance() {
    let Some((rc, out)) = run(&frames(0..0, 4.0), &[]) else { return };
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("dropped=0"), "{out}");
    let (rc, out) = run(&frames(10..13, 4.0), &[]).unwrap();
    assert_eq!(rc, 1, "{out}");
    assert!(out.contains("dropped=3"), "{out}");
    // a looser allowance accepts it
    let (rc, _) = run(&frames(10..13, 4.0), &["", "10"]).unwrap();
    assert_eq!(rc, 0);
}

/// Frames marked by the compositor: only the animating ones are judged, and an app's own commit pace is not an animation.
#[test]
fn only_animating_frames_are_judged() {
    // 30 animating frames on the refresh cadence, then an app committing every 40 ms (not animating)
    let mut v: Vec<String> = (0..30)
        .map(|i| format!(r#"{{"frame": {i}, "tick_ms": {:.1}, "total_ms": 5.0, "result": "presented", "animating": true, "gpu": true, "phases_ms": {{"clients": 1.0, "input": 0.0, "shell": 1.0, "present": 3.0}}}}"#, i as f64 * 16.7))
        .collect();
    v.extend((0..10).map(|i| format!(r#"{{"frame": {}, "tick_ms": {:.1}, "total_ms": 4.0, "result": "presented", "animating": false, "gpu": true}}"#, 100 + i, 800.0 + i as f64 * 40.0)));
    let Some((rc, out)) = run(&format!("[{}]", v.join(",")), &[]) else { return };
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("animating_frames=30") && out.contains("dropped=0") && out.contains("gpu_share=1.0"), "{out}");
    // the same animation with two frames missing is judged
    let v2: Vec<String> = (0..30)
        .filter(|i| !(10..12).contains(i))
        .map(|i| format!(r#"{{"frame": {i}, "tick_ms": {:.1}, "total_ms": 5.0, "result": "presented", "animating": true, "gpu": false}}"#, i as f64 * 16.7))
        .collect();
    let (rc, out) = run(&format!("[{}]", v2.join(",")), &[]).unwrap();
    assert_eq!(rc, 1, "{out}");
    assert!(out.contains("dropped=2") && out.contains("gpu_share=0.0"), "{out}");
}

#[test]
fn slow_frames_are_counted_against_the_refresh_interval() {
    let Some((_, out)) = run(&frames(0..0, 30.0), &[]) else { return };
    assert!(out.contains("slow=40"), "{out}");
}

#[test]
fn a_capture_with_too_few_frames_is_not_judged() {
    let Some((rc, out)) = run("[]", &[]) else { return };
    assert_eq!(rc, 2, "{out}");
}

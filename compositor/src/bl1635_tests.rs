//! BL1635: the frame inspector against the headless compositor with one deliberately slow client.
use super::bl1553_wl_tests::{fixture, pump_stage, settle, spawn_app, Cmd, APP};
use serde_json::Value;
use std::time::{Duration, Instant};

fn tool() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/sk-frame-inspect")
}

fn run_tool(args: &[&str]) -> std::process::Output {
    let out = std::process::Command::new("python3").arg(tool()).args(args).output().expect("python3 runs");
    assert!(out.status.success(), "sk-frame-inspect failed: {}", String::from_utf8_lossy(&out.stderr));
    out
}

#[test]
fn bl1635_the_frame_inspector_attributes_a_miss_to_the_slow_client_and_its_json_round_trips() {
    let (mut server, mut state) = fixture();
    let (cmd, stages, app) = spawn_app(&mut server);
    pump_stage(&mut server, &mut state, &stages, "mapped");
    settle(&mut state);
    // a generous budget so a loaded machine cannot make the prompt client late; the slow client sleeps well past it
    let budget = Duration::from_millis(400);

    // a frame whose client answers at once: no miss
    let start = Instant::now();
    server.state.frame_callback_at = Some(start);
    cmd.send(Cmd::SlowCommit(0)).unwrap();
    pump_stage(&mut server, &mut state, &stages, "slow");
    state.telemetry.frame("HEADLESS-1", budget, start, Duration::from_millis(2), start + Duration::from_millis(100));

    // a frame whose client sleeps 1200 ms before it commits: the miss is the client's, in its work stage
    let start = Instant::now();
    server.state.frame_callback_at = Some(start);
    cmd.send(Cmd::SlowCommit(1200)).unwrap();
    pump_stage(&mut server, &mut state, &stages, "slow");
    state.telemetry.frame("HEADLESS-1", budget, start, Duration::from_millis(2), Instant::now());

    // the report the inspect socket serves
    let surfaces = server.state.inspect_surfaces();
    let mut last = None;
    let report = crate::inspect::report(&state, &surfaces, crate::inspect::Bounds { max_depth: 4, max_breadth: 16 }, &mut last);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("report.json");
    std::fs::write(&file, report.to_string()).unwrap();
    let file = file.to_str().unwrap();

    // JSON: the last frame has one miss, the slow client's, at the client-work stage; the first has none
    let out = run_tool(&["--file", file, "--json", "-n", "5"]);
    let parsed: Value = serde_json::from_slice(&out.stdout).expect("the tool prints JSON");
    let frames = parsed["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 2);
    assert!(frames[0]["misses"].as_array().unwrap().is_empty(), "the fast frame has no miss");
    let misses = frames[1]["misses"].as_array().unwrap();
    assert_eq!(misses.len(), 1, "{misses:?}");
    assert_eq!(misses[0]["client"], APP, "the miss is the slow client's");
    assert_eq!(misses[0]["stage"], "client_work");
    assert!(frames[1]["stages"][0]["ms"].as_f64().unwrap() >= 1000.0, "the client's work stage shows its 1200 ms");
    // it round-trips: parsing and printing again changes nothing, and it equals what the ring holds
    let again: Value = serde_json::from_str(&parsed.to_string()).unwrap();
    assert_eq!(parsed, again);
    let ring_miss = state
        .telemetry
        .events()
        .find_map(|e| match e {
            crate::telemetry::Event::FrameMissed { deadline_ms, actual_ms, client, .. } => Some((*deadline_ms, *actual_ms, client.clone())),
            _ => None,
        })
        .expect("the ring holds the miss");
    // the tool prints milliseconds to the microsecond (six decimals), so the ring's f64 matches it to within half a microsecond
    let within_a_microsecond = |printed: f64, held: f64| (printed - held).abs() < 5e-7;
    assert!(within_a_microsecond(misses[0]["deadline_ms"].as_f64().unwrap(), ring_miss.0), "deadline {:?} vs {}", misses[0]["deadline_ms"], ring_miss.0);
    assert!(within_a_microsecond(misses[0]["actual_ms"].as_f64().unwrap(), ring_miss.1), "actual {:?} vs {}", misses[0]["actual_ms"], ring_miss.1);
    assert_eq!(ring_miss.2.as_deref(), Some(APP));

    // text: the timeline names the client
    let text = String::from_utf8(run_tool(&["--file", file, "-n", "5"]).stdout).unwrap();
    assert!(text.contains(&format!("MISS client_work attributed to {APP}")), "{text}");
    assert!(text.contains("server_composition") && text.contains("presentation"), "{text}");

    // the Chrome trace export
    let trace = dir.path().join("trace.json");
    run_tool(&["--file", file, "--export", trace.to_str().unwrap()]);
    let t: Value = serde_json::from_slice(&std::fs::read(&trace).unwrap()).unwrap();
    let ev = t["traceEvents"].as_array().unwrap();
    assert!(ev.iter().any(|e| e["name"] == "client_work" && e["ph"] == "X"));
    assert!(ev.iter().any(|e| e["name"] == "FrameMissed:client_work" && e["args"]["client"] == APP));

    cmd.send(Cmd::Quit).unwrap();
    app.join().unwrap();
}

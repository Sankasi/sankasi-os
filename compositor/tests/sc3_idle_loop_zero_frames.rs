//! BL1007 / SC2: measure the production compositor, not a formatter fed zeros.
//! Each isolated process must really compose at startup, then report five
//! consecutive one-second intervals with no composed or presented frames.
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const SETTLE_SECS: u64 = 6;
const WINDOW_SECS: usize = 5;
const PREFIX: &str = "row919: fps_log ";

fn field(line: &str, name: &str) -> Option<u64> {
    let prefix = format!("{name}=");
    let mut values = line
        .split_ascii_whitespace()
        .filter_map(|word| word.strip_prefix(&prefix));
    let value = values.next()?.parse().ok()?;
    // Duplicate fields must not hide a nonzero value behind a first zero.
    values.next().is_none().then_some(value)
}

fn idle_window(lines: &[String]) -> Result<(), String> {
    if lines.len() != WINDOW_SECS {
        return Err(format!(
            "expected five consecutive per-second samples, got {}",
            lines.len()
        ));
    }
    for (second, line) in lines.iter().enumerate() {
        if !line.starts_with(PREFIX) {
            return Err(format!("second {second}: not an fps_log record: {line}"));
        }
        for name in ["fps", "composed", "shown", "damage_px"] {
            match field(line, name) {
                Some(0) => {}
                value => {
                    return Err(format!(
                        "second {second}: {name} must be present and zero, got {value:?}: {line}"
                    ))
                }
            }
        }
        match field(line, "loops") {
            Some(1..=20) => {}
            value => return Err(format!("second {second}: idle loop must be live and at most 20 passes/sec, got {value:?}: {line}")),
        }
    }
    Ok(())
}

struct Process(Child);
impl Process {
    fn stop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        self.stop();
    }
}

fn measure_idle(mode: &str, gpu: bool) {
    let dir = tempfile::tempdir().unwrap();
    let runtime = dir.path().join("run");
    let home = dir.path().join("home");
    let xdg = dir.path().join("xdg");
    for path in [&runtime, &home, &xdg] {
        std::fs::create_dir_all(path).unwrap();
    }
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
    let fps_path = runtime.join("sankasi/fps_log");
    assert!(
        !fps_path.exists(),
        "evidence must come from this new process"
    );
    let diagnostic_path = dir.path().join("stderr.log");
    let mut diagnostic = std::fs::File::create(&diagnostic_path).unwrap();
    let mut process = Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-compositor"))
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("SANKASI_HEADLESS", "1")
            .env("SANKASI_TEST_OUTPUT", "1920x1080")
            .env("SANKASI_HEADLESS_COMPOSE", "1")
            .env("SANKASI_GPU", if gpu { "1" } else { "0" })
            // CI uses Mesa llvmpipe to execute the real offscreen GPU renderer.
            .env("SANKASI_GPU_ALLOW_SOFTWARE", if gpu { "1" } else { "0" })
            .env("SANKASI_NO_XWAYLAND", "1")
            .env("SANKASI_IDLE_WAIT_MS", "250")
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_CACHE_HOME", home.join(".cache"))
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("XDG_CONFIG_DIRS", &xdg)
            .env("XDG_DATA_DIRS", &xdg)
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("RUST_LOG", "warn")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start the production headless compositor"),
    );
    let stderr = process.0.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel::<(Instant, String)>();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let _ = writeln!(diagnostic, "{line}");
            if line.starts_with(PREFIX) {
                let _ = tx.send((Instant::now(), line));
            }
        }
    });

    let start = Instant::now();
    let settled = start + Duration::from_secs(SETTLE_SECS);
    let deadline = start + Duration::from_secs(35);
    let mut baseline = None;
    let mut samples = Vec::new();
    let mut observed = Vec::new();
    let mut last = start;
    while Instant::now() < deadline && samples.len() < WINDOW_SECS {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok((at, line)) => {
                observed.push(line.clone());
                if at >= settled {
                    if baseline.is_some() {
                        // Do not filter out malformed/nonzero intervals or search
                        // for a later quiet streak: every next record is measured.
                        samples.push(line);
                        last = at;
                    } else {
                        baseline = Some(at);
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let alive = process.0.try_wait().unwrap().is_none();
    process.stop();
    reader.join().unwrap();
    let diagnostics = std::fs::read_to_string(&diagnostic_path).unwrap();
    assert!(
        alive,
        "{mode}: compositor exited before the idle observation finished: {diagnostics}"
    );
    assert!(
        !observed.is_empty(),
        "{mode}: no fps_log evidence: {diagnostics}"
    );
    assert!(observed.iter().any(|line| field(line, "composed").is_some_and(|n| n > 0) && field(line, "shown").is_some_and(|n| n > 0)),
        "{mode}: startup must really compose and present; disabled instrumentation cannot pass: {observed:?}\n{diagnostics}");
    if gpu {
        assert!(observed.iter().any(|line| field(line, "frames").is_some_and(|n| n > 0)),
            "GPU fixture must exercise the actual GPU, not a silent CPU fallback: {observed:?}\n{diagnostics}");
    }
    idle_window(&samples).unwrap_or_else(|why| panic!("{mode}: {why}\n{diagnostics}"));
    let measured = last.duration_since(baseline.unwrap());
    assert!(
        measured >= Duration::from_secs(5),
        "{mode}: five complete real-time seconds are required, got {measured:?}"
    );

    // Compare with the fresh canonical file consumed by performance checks,
    // rather than accepting only synthetic stderr data or stale session logs.
    let persisted = std::fs::read_to_string(&fps_path).expect("fresh canonical fps_log");
    let rows: Vec<_> = persisted.lines().collect();
    let measured_rows: Vec<_> = samples.iter().map(String::as_str).collect();
    assert!(
        rows.windows(WINDOW_SECS).any(|rows| rows == measured_rows),
        "{mode}: observed window must be consecutive in the canonical fps_log: {persisted}"
    );
    eprintln!(
        "BL1007 {mode}: {measured:?}, five consecutive idle seconds:\n{}",
        samples.join("\n")
    );
    if let Some(root) = std::env::var_os("BL1007_EVIDENCE_DIR") {
        let root = std::path::PathBuf::from(root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(format!("{mode}-fps_log.txt")), persisted).unwrap();
        std::fs::write(
            root.join(format!("{mode}-window.txt")),
            format!("measured={measured:?}\n{}\n", samples.join("\n")),
        )
        .unwrap();
    }
}

#[test]
fn an_idle_compositor_composes_zero_frames_over_five_seconds() {
    measure_idle("cpu", false);
}

#[test]
fn bl1007_idle_gpu_composes_zero_frames_for_five_consecutive_seconds() {
    measure_idle("gpu", true);
}

#[test]
fn the_fps_field_reader_reads_the_log_line() {
    let l = "row919: fps_log fps=3 gpu frames=0 desktop_on_cpu=0 loops=12 composed=3 compose_ms=1 dirty commit=0 shown=2 damage_px=5";
    assert_eq!(field(l, "composed"), Some(3));
    assert_eq!(field(l, "shown"), Some(2));
    assert_eq!(field(l, "nope"), None);
    for bad in ["shown=0oops", "shown=-1", "shown=", "shown=0 shown=1"] {
        assert_eq!(field(bad, "shown"), None, "{bad}");
    }
}

#[test]
fn bl1007_window_gate_rejects_missing_or_nonzero_evidence_in_any_second() {
    let line = "row919: fps_log fps=0 gpu frames=0 loops=4 composed=0 shown=0 damage_px=0";
    let good = vec![line.to_string(); WINDOW_SECS];
    assert!(idle_window(&good).is_ok());
    assert!(
        idle_window(&good[..4]).is_err(),
        "four seconds are insufficient"
    );
    assert!(idle_window(&[]).is_err(), "no evidence cannot prove idle");
    for index in 0..WINDOW_SECS {
        for key in ["fps", "composed", "shown", "damage_px", "loops"] {
            let mut bad = good.clone();
            let value = if key == "loops" { "4" } else { "0" };
            bad[index] = line.replace(&format!("{key}={value}"), "");
            assert!(idle_window(&bad).is_err(), "second {index} missing {key}");
            bad[index] = line.replace(
                &format!("{key}={value}"),
                &format!("{key}={}", if key == "loops" { 21 } else { 1 }),
            );
            assert!(idle_window(&bad).is_err(), "second {index} non-idle {key}");
        }
    }
}

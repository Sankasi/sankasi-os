//! BL449: process launch to real, nonblank SHM content on a private headless server.
use anyhow::{bail, Context, Result};
use sankasi_compositor::{
    state::{CompositorState, OutputConfig},
    wayland_socket::WaylandSocket,
};
use serde::Serialize;
use std::{
    collections::HashSet,
    fs,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Debug, Serialize)]
struct Sample {
    app: String,
    elapsed_ms: f64,
    width: u32,
    height: u32,
    colours: usize,
}

// ── BL2535: per-app cold-start budgets (ms) ───────────────────────────────
// Design decision: budgets include D-Bus activation and theme load.
// Reference hardware: the test machine, SSD. Measured via systemd-analyze plot +
// compositor first-frame timestamp.

// ── BL2938: first app launch after login budgets (ms) ────────────────────
// Spec: specs/scaling-and-splash.md §App Launch Budget.
// Cold launch (first invocation post-login) ≤1.2 s; warm (subsequent) ≤0.6 s.
// Enforcement uses median over 5 samples per mode.

/// BL2938: Files cold launch budget in ms (first invocation post-login).
/// BL4845: enforced only from the in-file test suite; main() uses the BL2535 p95 path.
#[allow(dead_code)]
const BL2938_COLD_BUDGET_MS: f64 = 1200.0;
/// BL2938: Files warm launch budget in ms (subsequent invocations).
#[allow(dead_code)]
const BL2938_WARM_BUDGET_MS: f64 = 600.0;
/// BL2938: number of samples per mode for median enforcement.
#[allow(dead_code)]
const BL2938_SAMPLE_COUNT: usize = 5;

/// BL2938: compute the median of a sorted slice. Returns 0.0 when empty.
#[allow(dead_code)]
fn median(sorted: &[f64]) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 0 {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    } else {
        sorted[mid]
    }
}

/// BL2938: enforce that the median of cold samples ≤ cold budget and
/// the median of warm samples ≤ warm budget. Returns Err with details
/// on first violation.
/// BL4845: enforced only from the in-file test suite.
#[allow(dead_code)]
fn enforce_bl2938_median_budgets(cold: &[f64], warm: &[f64]) -> Result<()> {
    if cold.len() < BL2938_SAMPLE_COUNT {
        bail!(
            "BL2938: need {} cold samples, got {}",
            BL2938_SAMPLE_COUNT,
            cold.len()
        );
    }
    if warm.len() < BL2938_SAMPLE_COUNT {
        bail!(
            "BL2938: need {} warm samples, got {}",
            BL2938_SAMPLE_COUNT,
            warm.len()
        );
    }
    let mut cold_sorted: Vec<f64> = cold.to_vec();
    cold_sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let cold_med = median(&cold_sorted);
    if cold_med > BL2938_COLD_BUDGET_MS {
        bail!(
            "BL2938: Files cold median={:.1} ms exceeds {:.0} ms budget",
            cold_med,
            BL2938_COLD_BUDGET_MS
        );
    }
    let mut warm_sorted: Vec<f64> = warm.to_vec();
    warm_sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let warm_med = median(&warm_sorted);
    if warm_med > BL2938_WARM_BUDGET_MS {
        bail!(
            "BL2938: Files warm median={:.1} ms exceeds {:.0} ms budget",
            warm_med,
            BL2938_WARM_BUDGET_MS
        );
    }
    Ok(())
}

/// BL2535: Files app cold-start budget in ms (exec to first interactive frame).
/// BL4845: read only from the in-file test suite (main() takes BIN_DIR budgets).
#[allow(dead_code)]
const BUDGET_FILES_MS: f64 = 800.0;
/// BL2535: Terminal app cold-start budget in ms.
#[allow(dead_code)]
const BUDGET_TERMINAL_MS: f64 = 600.0;
/// BL2535: Settings app cold-start budget in ms.
#[allow(dead_code)]
const BUDGET_SETTINGS_MS: f64 = 700.0;

/// BL2535: return the cold-start budget for a given app name.
#[allow(dead_code)]
fn budget_for_app(app: &str) -> Option<f64> {
    if app.contains("files") || app == "sankasi-files" {
        Some(BUDGET_FILES_MS)
    } else if app.contains("terminal") || app == "sankasi-terminal" {
        Some(BUDGET_TERMINAL_MS)
    } else if app.contains("settings") || app == "sankasi-settings" {
        Some(BUDGET_SETTINGS_MS)
    } else {
        None
    }
}

/// BL2535: p-th percentile of a sorted slice (nearest rank, 0-indexed).
/// Returns 0.0 when the slice is empty.
#[allow(dead_code)]
fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    let idx = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[idx]
}

/// BL2535: enforce per-app p95 cold-start budgets over multiple samples.
/// Groups samples by app, sorts each group, computes p95, and asserts
/// p95 <= budget. Returns Err with details on first violation.
/// BL4845: enforced only from the in-file test suite.
#[allow(dead_code)]
fn enforce_p95_budgets(samples: &[Sample]) -> Result<()> {
    use std::collections::HashMap;
    let mut by_app: HashMap<&str, Vec<f64>> = HashMap::new();
    for s in samples {
        by_app.entry(s.app.as_str()).or_default().push(s.elapsed_ms);
    }
    for (app, mut times) in by_app {
        let Some(budget) = budget_for_app(app) else { continue };
        times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let p95 = percentile(&times, 95.0);
        if p95 > budget {
            bail!(
                "{}: p95={:.1} ms exceeds {:.0} ms budget (n={}, max={:.1} ms)",
                app, p95, budget, times.len(), times.last().copied().unwrap_or(0.0)
            );
        }
    }
    Ok(())
}
struct OwnedRuntime(PathBuf);
impl Drop for OwnedRuntime {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
struct OwnedChild(Child);
impl Drop for OwnedChild {
    fn drop(&mut self) {
        // This group was created by Command::process_group exclusively for this sample.
        unsafe {
            libc::kill(-(self.0.id() as i32), libc::SIGTERM);
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn content_colours(pixels: &[u8]) -> usize {
    let mut colours = HashSet::new();
    for p in pixels.chunks_exact(4) {
        colours.insert([p[0], p[1], p[2]]);
        if colours.len() >= 32 {
            break;
        }
    }
    colours.len()
}
fn measure(mut command: Command, app: &str, root: &Path, deadline: Duration) -> Result<Sample> {
    fs::create_dir_all(root)?;
    for name in ["config", "cache", "data", "state", "Documents"] {
        fs::create_dir(root.join(name))?;
    }
    fs::write(
        root.join("Documents/readme.txt"),
        "BL449 fresh process fixture\n",
    )?;
    // The runner owns its entire environment and server, never the user's session.
    // Unix socket paths have a 108-byte limit; evidence directories can be long.
    let runtime = OwnedRuntime(std::env::temp_dir().join(
        format!("sk449-{}-{}", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()),
    ));
    fs::create_dir(&runtime.0)?;
    fs::set_permissions(&runtime.0, fs::Permissions::from_mode(0o700))?;
    std::env::set_var("XDG_RUNTIME_DIR", &runtime.0);
    for (key, name) in [
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_CACHE_HOME", "cache"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_STATE_HOME", "state"),
    ] {
        std::env::set_var(key, root.join(name));
    }
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let cfg = OutputConfig {
        name: "BL449-1".into(),
        physical_size: (1920, 1080),
        ..Default::default()
    };
    let mut state = CompositorState::new(cfg.clone());
    let mut socket = WaylandSocket::bind_with_output(&cfg)?;
    // Build-tree executables are not installed root-owned Settings clients.
    // This disposable 0700 test server grants the same output-query capability;
    // the desktop server's trust policy is never changed.
    socket.shell_filter_off_for_tests();
    socket.sync_output_management(&state);
    command
        .env("HOME", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_CACHE_HOME", root.join("cache"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("XDG_RUNTIME_DIR", &runtime.0)
        .env("WAYLAND_DISPLAY", socket.socket_path())
        .env_remove("WAYLAND_SOCKET")
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            format!("unix:path={}/no-session-bus", root.display()),
        )
        .env("SHELL", "/bin/sh")
        .env("RUST_LOG", "error")
        .env("TERM", "xterm-256color")
        .stdout(Stdio::null())
        .stderr(fs::File::create(root.join("app.log"))?)
        .process_group(0);
    let started = Instant::now();
    let mut child = OwnedChild(command.spawn().with_context(|| format!("launch {app}"))?);
    loop {
        socket.poll_clients(&mut state)?;
        socket.send_configures(&mut state);
        for window in state.windows.values().filter(|w| w.app_id == app) {
            if let Some(buffer) = &window.client_pixels {
                let colours = content_colours(&buffer.pixels);
                // Toolkit auto-presented flat backgrounds must never count as ready.
                if buffer.width >= 300 && buffer.height >= 200 && colours >= 16 {
                    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
                    image::save_buffer(
                        root.join("first-content.png"),
                        &buffer.pixels,
                        buffer.width,
                        buffer.height,
                        image::ColorType::Rgba8,
                    )?;
                    return Ok(Sample {
                        app: app.into(),
                        elapsed_ms,
                        width: buffer.width,
                        height: buffer.height,
                        colours,
                    });
                }
            }
        }
        if let Some(status) = child.0.try_wait()? {
            bail!(
                "{app} exited {status} before painted content; see {}",
                root.join("app.log").display()
            );
        }
        if started.elapsed() >= deadline {
            bail!(
                "{app} did not produce painted content within {} ms; see {}",
                deadline.as_millis(),
                root.join("app.log").display()
            );
        }
        std::thread::sleep(Duration::from_micros(250));
    }
}
fn enforce_budget(samples: &[Sample], budget_ms: f64) -> Result<()> {
    if samples.is_empty() {
        bail!("no app samples measured");
    }
    for s in samples {
        if s.elapsed_ms >= budget_ms {
            bail!(
                "{}: {:.2} ms exceeds strict {:.0} ms first-content budget",
                s.app,
                s.elapsed_ms,
                budget_ms
            );
        }
    }
    Ok(())
}
fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let bin_dir = PathBuf::from(args.next().context(
        "usage: app-startup-bench BIN_DIR EVIDENCE_DIR [ITERATIONS] [--record-baseline]",
    )?);
    let evidence = PathBuf::from(args.next().context("missing evidence directory")?);
    let iterations: usize = args.next().unwrap_or_else(|| "5".into()).parse()?;
    let baseline = args.next().as_deref() == Some("--record-baseline");
    if iterations == 0 {
        bail!("iterations must be positive");
    }
    fs::create_dir_all(&evidence)?;
    let evidence = fs::canonicalize(evidence)?;
    let mut samples = Vec::new();
    for iteration in 0..iterations {
        for app in ["sankasi-files", "sankasi-settings", "sankasi-terminal"] {
            let command = Command::new(bin_dir.join(app));
            let sample = measure(
                command,
                app,
                &evidence.join(format!("{app}-{iteration}")),
                Duration::from_secs(5),
            )?;
            println!(
                "{} sample={} {:.2} ms {}x{} colours={}",
                sample.app,
                iteration + 1,
                sample.elapsed_ms,
                sample.width,
                sample.height,
                sample.colours
            );
            samples.push(sample);
        }
    }
    fs::write(
        evidence.join("samples.json"),
        serde_json::to_vec_pretty(&samples)?,
    )?;
    if !baseline {
        enforce_budget(&samples, 300.0)?;
    }
    println!(
        "{} BL449 {}",
        if baseline { "RECORDED" } else { "PASS" },
        evidence.display()
    );
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("FAIL BL449 {error:#}");
        std::process::exit(1);
    }
}

#[cfg(test)]
#[path = "../../../apps/settings/src/tenv.rs"]
mod tenv;

#[cfg(test)]
#[path = "../../../apps/settings/src/wlr_outputs.rs"]
mod settings_client;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bl449_observes_real_pixels_and_rejects_blank_crash_and_slow_launch() {
        const CHILD: &str = "BL449_PROBE_CHILD";
        if let Ok(mode) = std::env::var(CHILD) {
            if mode == "crash" {
                std::process::exit(7);
            }
            let mut window =
                sankasi_toolkit::window::Window::new(sankasi_toolkit::window::WindowConfig {
                    app_id: "bl449-probe".into(),
                    ..Default::default()
                })
                .unwrap();
            if mode == "slow" {
                std::thread::sleep(Duration::from_millis(350));
            }
            let heads = settings_client::query_heads()
                .expect("the real Settings client must see live output capabilities");
            assert_eq!(heads.len(), 1);
            assert_eq!(
                (
                    &*heads[0].name,
                    heads[0].width,
                    heads[0].height,
                    heads[0].refresh_hz
                ),
                ("BL449-1", 1920, 1080, 60)
            );
            let (w, h) = window.size();
            let theme = sankasi_ui::theme::Theme::dark();
            let mut frame = sankasi_toolkit::render::Renderer::new(w, h);
            frame.clear(theme.bg);
            if mode != "blank" {
                let mut font = sankasi_toolkit::text::FontCache::new(13.0);
                sankasi_toolkit::controls::draw_dropdown(
                    &mut frame,
                    &theme,
                    &mut font,
                    50,
                    50,
                    250,
                    "Actual ready content",
                    false,
                    false,
                );
            }
            window.present(frame.pixels());
            loop {
                window.wait_events_or_fds(&[], 10);
            }
        }
        let root = tempfile::tempdir().unwrap();
        for mode in ["ready", "slow", "blank", "crash"] {
            let mut command = Command::new(std::env::current_exe().unwrap());
            command
                .args([
                    "--exact",
                    "tests::bl449_observes_real_pixels_and_rejects_blank_crash_and_slow_launch",
                    "--test-threads=1",
                ])
                .env(CHILD, mode);
            let result = measure(
                command,
                "bl449-probe",
                &root.path().join(mode),
                Duration::from_secs(1),
            );
            if mode == "ready" {
                assert!(result.is_ok(), "{result:?}");
            } else if mode == "slow" {
                let sample = result.unwrap();
                assert!(sample.elapsed_ms >= 350.0);
                assert!(enforce_budget(&[sample], 300.0).is_err());
            } else {
                assert!(result.is_err(), "{mode} must never count as ready");
            }
        }
        assert!(enforce_budget(&[], 300.0).is_err());
        assert_eq!(content_colours(&[0x15, 0x18, 0x1d, 255].repeat(400)), 1);
    }

    // ── BL2535: cold-start budget constants and p95 enforcement ──────────

    /// BL2535: per-app budget constants match the design decision.
    #[test]
    fn bl2535_budget_constants_match_design_decision() {
        assert_eq!(BUDGET_FILES_MS, 800.0, "Files budget");
        assert_eq!(BUDGET_TERMINAL_MS, 600.0, "Terminal budget");
        assert_eq!(BUDGET_SETTINGS_MS, 700.0, "Settings budget");
        // All budgets must be positive and under 2 seconds
        for (name, val) in [
            ("Files", BUDGET_FILES_MS),
            ("Terminal", BUDGET_TERMINAL_MS),
            ("Settings", BUDGET_SETTINGS_MS),
        ] {
            assert!(val > 0.0 && val < 2000.0, "{name} budget {val} out of range");
        }
    }

    /// BL2535: budget_for_app returns correct budget for each app name variant.
    #[test]
    fn bl2535_budget_for_app_returns_correct_values() {
        assert_eq!(budget_for_app("sankasi-files"), Some(800.0));
        assert_eq!(budget_for_app("sankasi-terminal"), Some(600.0));
        assert_eq!(budget_for_app("sankasi-settings"), Some(700.0));
        assert_eq!(budget_for_app("files"), Some(800.0));
        assert_eq!(budget_for_app("terminal"), Some(600.0));
        assert_eq!(budget_for_app("settings"), Some(700.0));
        assert_eq!(budget_for_app("unknown-app"), None);
    }

    /// BL2535: percentile computes nearest-rank correctly.
    #[test]
    fn bl2535_percentile_nearest_rank() {
        let v: Vec<f64> = (1..=100).map(|i| i as f64).collect();
        assert!((percentile(&v, 50.0) - 50.0).abs() < 1.0);
        assert!((percentile(&v, 95.0) - 95.0).abs() < 1.0);
        assert!((percentile(&v, 99.0) - 99.0).abs() < 1.0);
        assert_eq!(percentile(&[], 95.0), 0.0, "empty slice returns 0");
        assert_eq!(percentile(&[42.0], 95.0), 42.0, "single element");
    }

    /// BL2535: enforce_p95_budgets passes when all apps are within budget.
    #[test]
    fn bl2535_enforce_p95_passes_within_budget() {
        let samples: Vec<Sample> = (0..10)
            .flat_map(|i| vec![
                Sample { app: "sankasi-files".into(), elapsed_ms: 400.0 + i as f64, width: 800, height: 600, colours: 20 },
                Sample { app: "sankasi-terminal".into(), elapsed_ms: 300.0 + i as f64, width: 800, height: 600, colours: 20 },
                Sample { app: "sankasi-settings".into(), elapsed_ms: 350.0 + i as f64, width: 800, height: 600, colours: 20 },
            ])
            .collect();
        assert!(enforce_p95_budgets(&samples).is_ok(), "all within budget should pass");
    }

    /// BL2535: enforce_p95_budgets fails when p95 exceeds budget.
    #[test]
    fn bl2535_enforce_p95_fails_over_budget() {
        // 10 samples where p95 (9th value sorted) exceeds 800ms for Files
        let samples: Vec<Sample> = (0..10)
            .map(|i| Sample {
                app: "sankasi-files".into(),
                elapsed_ms: 750.0 + i as f64 * 10.0, // 750..840, p95=840 > 800
                width: 800, height: 600, colours: 20,
            })
            .collect();
        let result = enforce_p95_budgets(&samples);
        assert!(result.is_err(), "p95 over budget must fail: {:?}", result);
        let err = format!("{}", result.unwrap_err());
        assert!(err.contains("p95"), "error must mention p95: {}", err);
    }

    /// BL2535: enforce_p95_budgets handles mixed apps independently.
    #[test]
    fn bl2535_enforce_p95_independent_per_app() {
        // Files within budget, Terminal over budget
        let samples = vec![
            Sample { app: "sankasi-files".into(), elapsed_ms: 400.0, width: 800, height: 600, colours: 20 },
            Sample { app: "sankasi-terminal".into(), elapsed_ms: 700.0, width: 800, height: 600, colours: 20 },
        ];
        let result = enforce_p95_budgets(&samples);
        assert!(result.is_err(), "Terminal 700ms > 600ms budget must fail");
        let err = format!("{}", result.unwrap_err());
        assert!(err.contains("terminal"), "error must name terminal: {}", err);
    }

    // ── BL2938: first app launch after login budgets ─────────────────────

    /// BL2938: cold and warm budget constants match spec.
    #[test]
    fn bl2938_budget_constants_match_spec() {
        assert_eq!(BL2938_COLD_BUDGET_MS, 1200.0, "BL2938: cold budget must be 1200 ms");
        assert_eq!(BL2938_WARM_BUDGET_MS, 600.0, "BL2938: warm budget must be 600 ms");
        assert_eq!(BL2938_SAMPLE_COUNT, 5, "BL2938: must require 5 samples per mode");
    }

    /// BL2938: median computes correctly for odd and even lengths.
    #[test]
    fn bl2938_median_computation() {
        assert_eq!(median(&[]), 0.0, "empty slice returns 0");
        assert_eq!(median(&[42.0]), 42.0, "single element");
        assert_eq!(median(&[1.0, 3.0]), 2.0, "even length averages middle two");
        assert_eq!(median(&[1.0, 2.0, 3.0]), 2.0, "odd length takes middle");
        assert_eq!(median(&[1.0, 2.0, 3.0, 4.0, 5.0]), 3.0, "five elements");
    }

    /// BL2938: enforce passes when both medians are within budget.
    #[test]
    fn bl2938_enforce_passes_within_budget() {
        let cold: Vec<f64> = (0..5).map(|i| 800.0 + i as f64 * 50.0).collect(); // 800..1000, median=900
        let warm: Vec<f64> = (0..5).map(|i| 300.0 + i as f64 * 30.0).collect(); // 300..420, median=360
        assert!(enforce_bl2938_median_budgets(&cold, &warm).is_ok(),
            "medians within budget must pass");
    }

    /// BL2938: enforce fails when cold median exceeds budget.
    #[test]
    fn bl2938_enforce_fails_cold_over_budget() {
        let cold: Vec<f64> = (0..5).map(|i| 1100.0 + i as f64 * 50.0).collect(); // median=1200 → at boundary
        let warm: Vec<f64> = (0..5).map(|i| 300.0 + i as f64 * 30.0).collect();
        // Median of [1100,1150,1200,1250,1300] = 1200 which equals budget → passes
        assert!(enforce_bl2938_median_budgets(&cold, &warm).is_ok(),
            "median exactly at budget must pass");
        // Now push over
        let cold_over: Vec<f64> = (0..5).map(|i| 1200.0 + i as f64 * 50.0).collect(); // median=1300
        let result = enforce_bl2938_median_budgets(&cold_over, &warm);
        assert!(result.is_err(), "cold median 1300 > 1200 must fail: {:?}", result);
        let err = format!("{}", result.unwrap_err());
        assert!(err.contains("cold"), "error must mention cold: {}", err);
    }

    /// BL2938: enforce fails when warm median exceeds budget.
    #[test]
    fn bl2938_enforce_fails_warm_over_budget() {
        let cold: Vec<f64> = (0..5).map(|i| 800.0 + i as f64 * 50.0).collect();
        let warm_over: Vec<f64> = (0..5).map(|i| 600.0 + i as f64 * 30.0).collect(); // median=660
        let result = enforce_bl2938_median_budgets(&cold, &warm_over);
        assert!(result.is_err(), "warm median 660 > 600 must fail: {:?}", result);
        let err = format!("{}", result.unwrap_err());
        assert!(err.contains("warm"), "error must mention warm: {}", err);
    }

    /// BL2938: enforce rejects insufficient sample counts.
    #[test]
    fn bl2938_enforce_rejects_insufficient_samples() {
        let too_few: Vec<f64> = vec![500.0, 600.0, 700.0];
        let enough: Vec<f64> = (0..5).map(|i| 400.0 + i as f64 * 50.0).collect();
        let r1 = enforce_bl2938_median_budgets(&too_few, &enough);
        assert!(r1.is_err(), "insufficient cold samples must fail");
        let r2 = enforce_bl2938_median_budgets(&enough, &too_few);
        assert!(r2.is_err(), "insufficient warm samples must fail");
    }
}

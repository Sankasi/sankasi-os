//! BL2460 (installer/errors, P2): Installer progress bar stall detection.
//!
//! If a step takes > 30 s with no progress event, the installer must show an
//! indeterminate spinner overlay and log a stall warning.
//!
//! Test: inject a delay longer than STALL_THRESHOLD_SECS into the extract-packages
//! step, assert the step transitions through Stalled status and the log contains
//! "stall:install-sankasi-packages".

use crate::install::{InstallConfig, InstallResult, InstallStep, Runner, StepStatus, STALL_THRESHOLD_SECS, run_with_progress_cb};
use std::time::Duration;

/// BL2460: a step that exceeds STALL_THRESHOLD_SECS is marked Stalled and logged.
#[test]
fn bl2460_stall_detection_logs_warning_when_step_exceeds_threshold() {
 // Use a delay just over the 30s threshold to trigger stall detection.
 // In CI this runs once; the delay is real but bounded.
 let delay = Duration::from_secs(STALL_THRESHOLD_SECS + 1);
 let mut runner = Runner::new(true).with_step_delay(delay);
 let cfg = InstallConfig::default();

 // Resume from step 6 ("Install Sankasi packages") to skip validation steps
 // that fail with an empty target_disk in dry-run mode.
 const PKG_STEP_INDEX: usize = 6;

 // Collect step status transitions.
 let mut transitions: Vec<(usize, StepStatus)> = Vec::new();
 let result = run_with_progress_cb(
 &mut runner,
 &cfg,
 Some(PKG_STEP_INDEX),
 &mut |i, status| transitions.push((i, status.clone())),
 );

 // Find the "Install Sankasi packages" step index.
 let pkg_step = result
 .steps
 .iter()
 .position(|s| s.name == "Install Sankasi packages")
 .expect("BL2460: 'Install Sankasi packages' step must exist");

 // The step must have transitioned through Stalled before Done.
 let stalled = transitions
 .iter()
 .any(|(i, s)| *i == pkg_step && matches!(s, StepStatus::Stalled));
 assert!(
 stalled,
 "BL2460: 'Install Sankasi packages' must transition to Stalled when exceeding {}s threshold",
 STALL_THRESHOLD_SECS
 );

 // The final status must be Done (the step completed successfully after stalling).
 assert_eq!(
 result.steps[pkg_step].status,
 StepStatus::Done,
 "BL2460: stalled step must complete as Done after successful execution"
 );

 // The runner's log must contain the stall warning for this step.
 let log_text = runner.log().join("\n");
 assert!(
 log_text.contains("stall:install-sankasi-packages"),
 "BL2460: log must contain stall warning for extract-packages step, got:\n{}",
 log_text
 );
}

/// BL2460: a step that completes within the threshold does NOT trigger stall detection.
#[test]
fn bl2460_no_stall_when_step_completes_within_threshold() {
 // No delay — steps complete instantly in dry-run mode.
 let mut runner = Runner::new(true);
 let cfg = InstallConfig::default();

 // Resume from step 6 ("Install Sankasi packages") to skip validation steps
 // that fail with an empty target_disk in dry-run mode.
 const PKG_STEP_INDEX: usize = 6;

 let mut transitions: Vec<(usize, StepStatus)> = Vec::new();
 let result = run_with_progress_cb(
 &mut runner,
 &cfg,
 Some(PKG_STEP_INDEX),
 &mut |i, status| transitions.push((i, status.clone())),
 );

 // No step should ever transition to Stalled.
 let any_stalled = transitions.iter().any(|(_, s)| matches!(s, StepStatus::Stalled));
 assert!(
 !any_stalled,
 "BL2460: no step should be Stalled when all complete within threshold"
 );

 // No stall warnings in the log.
 let log_text = runner.log().join("\n");
 assert!(
 !log_text.contains("stall:"),
 "BL2460: log must not contain stall warnings for fast steps, got:\n{}",
 log_text
 );

 // All steps must be Done.
 for step in &result.steps {
 assert_eq!(step.status, StepStatus::Done, "BL2460: step '{}' must be Done", step.name);
 }
}

/// BL2460: STALL_THRESHOLD_SECS is the documented 30 seconds.
#[test]
fn bl2460_stall_threshold_is_30_seconds() {
 assert_eq!(
 STALL_THRESHOLD_SECS, 30,
 "BL2460: STALL_THRESHOLD_SECS must be 30 per spec"
 );
}

/// BL2460: the Stalled variant appears in the progress log format.
#[test]
fn bl2460_stalled_status_appears_in_log_format() {
 let result = InstallResult {
 steps: vec![InstallStep {
 name: "Test step".into(),
 status: StepStatus::Stalled,
 }],
 failed_step_index: None,
 };
 let log = result.log_text();
 assert!(
 log.contains("STALLING"),
 "BL2460: Stalled status must render as 'STALLING' in log, got:\n{}",
 log
 );
}
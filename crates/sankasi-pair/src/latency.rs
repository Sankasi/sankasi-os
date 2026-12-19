//! BL10090: the latency test in Settings > Paired Computers.
//!
//! The row lists "test latency" as one of the pane's three jobs. A paired host that is slow to answer is a
//! host the owner should know about before they try to launch something, so this measures one round trip over
//! the same ssh path a launch uses — not a ping, which would say nothing about whether ssh can authenticate.

use std::time::{Duration, Instant};

/// How the round trip reads in the pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// Fast enough that a remote app feels local.
    Good,
    /// Usable, but the owner will notice.
    Fair,
    /// Slow enough that launching an app is a bad experience.
    Poor,
    /// The probe could not run at all.
    Unknown,
}

/// One measurement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measurement {
    /// Round-trip milliseconds, or `None` when the probe did not complete.
    pub rtt_ms: Option<u32>,
    pub quality: Quality,
    /// What went wrong, when it did. Shown under the host in the pane.
    pub error: Option<String>,
}

/// The threshold above which a host is called poor. 150 ms is roughly where a window drag starts to feel
/// remote over a home network.
pub const POOR_MS: u32 = 150;

/// The threshold above which a host is called fair.
pub const FAIR_MS: u32 = 60;

/// Classify a round trip.
pub fn quality(rtt_ms: u32) -> Quality {
    if rtt_ms <= FAIR_MS {
        Quality::Good
    } else if rtt_ms <= POOR_MS {
        Quality::Fair
    } else {
        Quality::Poor
    }
}

/// Build the argv of the probe.
///
/// It asks the host's forced command for `--latency`, an immediate empty reply: the point is the ssh round
/// trip and the authentication, not the work the remote command does. (`true` cannot be used: the paired key
/// is forced to the wrapper, which refuses anything that is not an allowlisted app - measured on the test machine -> pc6,
/// 19 Dec.) The same key and the same options a launch uses, so a probe that passes predicts a launch that
/// connects.
pub fn probe_argv(identity: &str, destination: &str) -> Vec<String> {
    let mut argv = vec!["ssh".to_string()];
    argv.push("-i".to_string());
    argv.push(identity.to_string());
    argv.extend([
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        "-o".to_string(),
        "ConnectTimeout=10".to_string(),
    ]);
    argv.push(destination.to_string());
    // The -- separator: OpenSSH parses a command starting with -- as its own option otherwise
    // (measured on the test machine -> pc6, 19 Dec; the same fix the --list-apps request needed).
    argv.push("--".to_string());
    argv.push("--latency".to_string());
    argv
}

/// Run a probe built by [`probe_argv`]. `spawn` is passed in so the tests can measure without a host.
pub fn measure<F>(argv: &[String], mut spawn: F) -> Measurement
where
    F: FnMut(&[String]) -> std::io::Result<()>,
{
    let started = Instant::now();
    match spawn(&argv) {
        Ok(()) => {
            let elapsed = started.elapsed();
            let rtt = elapsed.as_millis().min(u32::MAX as u128) as u32;
            Measurement {
                rtt_ms: Some(rtt),
                quality: quality(rtt),
                error: None,
            }
        }
        Err(e) => Measurement {
            rtt_ms: None,
            quality: Quality::Unknown,
            error: Some(e.to_string()),
        },
    }
}

/// Format a measurement for the pane.
pub fn describe(m: &Measurement) -> String {
    match m.rtt_ms {
        Some(rtt) => format!("{rtt} ms"),
        None => m
            .error
            .clone()
            .unwrap_or_else(|| "no measurement".to_string()),
    }
}

/// A duration rounded to whole milliseconds, for the tests and for the log.
pub fn as_ms(d: Duration) -> u32 {
    d.as_millis().min(u32::MAX as u128) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_thresholds() {
        assert_eq!(quality(0), Quality::Good);
        assert_eq!(quality(FAIR_MS), Quality::Good);
        assert_eq!(quality(FAIR_MS + 1), Quality::Fair);
        assert_eq!(quality(POOR_MS), Quality::Fair);
        assert_eq!(quality(POOR_MS + 1), Quality::Poor);
    }

    #[test]
    fn the_probe_asks_the_forced_command_for_latency_with_the_pairing_key() {
        let argv = probe_argv("/k", "ciyora@10.10.0.85");
        assert_eq!(argv[0], "ssh");
        assert_eq!(argv[1], "-i");
        assert_eq!(argv[2], "/k");
        assert!(argv.contains(&"BatchMode=yes".to_string()));
        // The paired key is forced to the wrapper, which refuses `true`; --latency is the wrapper's
        // own immediate-reply token (measured on the test machine -> pc6, 19 Dec).
        assert_eq!(argv.last().map(String::as_str), Some("--latency"));
        assert_eq!(argv[argv.len() - 2], "--");
        assert!(argv.contains(&"ciyora@10.10.0.85".to_string()));
    }

    fn argv() -> Vec<String> {
        probe_argv("/k", "ciyora@10.10.0.85")
    }

    #[test]
    fn a_successful_probe_reports_a_millisecond_count() {
        let a = argv();
        let m = measure(&a, |_argv| Ok(()));
        assert!(m.rtt_ms.is_some());
        assert_eq!(m.quality, Quality::Good, "a local probe should be good");
        assert!(m.error.is_none());
    }

    #[test]
    fn a_failing_probe_reports_the_error_not_a_time() {
        let a = argv();
        let m = measure(&a, |_argv| Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no route to host")));
        assert_eq!(m.rtt_ms, None);
        assert_eq!(m.quality, Quality::Unknown);
        assert_eq!(m.error.as_deref(), Some("no route to host"));
    }

    #[test]
    fn a_measurement_reads_as_milliseconds() {
        let a = argv();
        let ok = measure(&a, |_| Ok(()));
        assert_eq!(describe(&ok), format!("{} ms", ok.rtt_ms.unwrap()));
        let bad = measure(&a, |_| Err(std::io::Error::other("host key changed")));
        assert_eq!(describe(&bad), "host key changed");
    }

    #[test]
    fn an_error_without_a_message_still_reads() {
        let m = Measurement {
            rtt_ms: None,
            quality: Quality::Unknown,
            error: None,
        };
        assert_eq!(describe(&m), "no measurement");
    }

    #[test]
    fn a_duration_never_overflows_the_reported_count() {
        assert_eq!(as_ms(Duration::from_secs(3600)), 3_600_000);
        assert_eq!(as_ms(Duration::from_nanos(1_500_000)), 1);
    }
}
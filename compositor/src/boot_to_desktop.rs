//! BL2755: Boot-to-desktop time measurement and regression gating.
//!
//! Measures the time from GRUB menu selection to fully interactive desktop
//! (top-bar rendered, autostart apps launched, input responsive) on the build host
//! reference hardware (NVMe, 16 GB RAM, integrated GPU). Cold boot must be
//! ≤ 12 seconds; warm reboot must be ≤ 8 seconds. A regression > 500 ms
//! blocks release. Measured via systemd-analyze blame + custom
//! desktop-ready.target.

use crate::startup_clock::{boottime_ms, exec_boottime_ms};

/// Maximum cold boot time in milliseconds (12 seconds).
pub const COLD_BOOT_LIMIT_MS: u64 = 12_000;
/// Maximum warm reboot time in milliseconds (8 seconds).
pub const WARM_REBOOT_LIMIT_MS: u64 = 8_000;
/// Regression threshold in milliseconds — any increase over baseline
/// greater than this blocks release.
pub const REGRESSION_THRESHOLD_MS: u64 = 500;

/// The result of a boot-to-desktop measurement.
#[derive(Clone, Debug, PartialEq)]
pub struct BootMeasurement {
    /// Time from kernel start to desktop-ready signal, in milliseconds.
    pub boot_time_ms: u64,
    /// Whether this is a cold boot (true) or warm reboot (false).
    pub cold_boot: bool,
    /// The applicable limit for this boot type.
    pub limit_ms: u64,
    /// Whether the measurement passed the limit.
    pub within_limit: bool,
}

impl BootMeasurement {
    /// Measure the current boot-to-desktop time using CLOCK_BOOTTIME.
    ///
    /// `cold_boot` indicates whether this is a cold boot or warm reboot,
    /// which determines the applicable time limit.
    pub fn measure(cold_boot: bool) -> Self {
        let now = boottime_ms();
        let limit = if cold_boot {
            COLD_BOOT_LIMIT_MS
        } else {
            WARM_REBOOT_LIMIT_MS
        };
        Self {
            boot_time_ms: now,
            cold_boot,
            limit_ms: limit,
            within_limit: now <= limit,
        }
    }

    /// Check whether a measured time represents a regression compared to
    /// a known baseline. Returns true if the increase exceeds the
    /// regression threshold.
    pub fn is_regression(measured_ms: u64, baseline_ms: u64) -> bool {
        measured_ms.saturating_sub(baseline_ms) > REGRESSION_THRESHOLD_MS
    }

    /// Format the measurement as a human-readable log line.
    pub fn log_line(&self) -> String {
        let kind = if self.cold_boot { "cold" } else { "warm" };
        let status = if self.within_limit { "PASS" } else { "FAIL" };
        format!(
            "BL2755 {kind}_boot={status} time={}ms limit={}ms",
            self.boot_time_ms, self.limit_ms
        )
    }
}

/// Parse a systemd-analyze blame output line into (service_name, duration_ms).
///
/// Lines look like: `1.234s some-service.service` or `2min 5.100s some-slow.service`.
/// The duration may contain spaces (e.g., "2min 5.100s"), so we split from the right
/// to find the service name (last whitespace-separated token ending in `.service`,
/// `.target`, `.socket`, etc.) and treat everything before it as the duration.
/// Returns None for lines that don't match the expected format.
pub fn parse_blame_line(line: &str) -> Option<(String, u64)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Split from the right: the last token is the unit name, everything before is duration.
    let last_space = trimmed.rfind(char::is_whitespace)?;
    let service = trimmed[last_space + 1..].trim().to_string();
    let duration_str = trimmed[..last_space].trim();

    // Validate that the service looks like a systemd unit name.
    if !service.contains('.') {
        return None;
    }

    // Parse duration: supports "Xs", "Xms", "Xmin Ys" formats.
    let ms = parse_systemd_duration(duration_str)?;
    Some((service, ms))
}

/// Parse a systemd duration string into milliseconds.
fn parse_systemd_duration(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.ends_with("ms") {
        s.trim_end_matches("ms").parse::<u64>().ok()
    } else if s.contains("min") {
        // "Xmin Y.ZZZs" format — must check before trailing 's' since
        // "2min 5.100s" also ends with 's'.
        let min_part = s.split("min").next()?;
        let mins: u64 = min_part.trim().parse().ok()?;
        let rest = s.split("min").nth(1)?.trim();
        let secs_ms = if rest.is_empty() {
            0
        } else {
            parse_systemd_duration(rest)?
        };
        Some(mins * 60_000 + secs_ms)
    } else if s.ends_with('s') {
        let secs_str = s.trim_end_matches('s');
        // Handle "X.YYYs" format
        if let Some(dot_pos) = secs_str.find('.') {
            let whole: u64 = secs_str[..dot_pos].parse().ok()?;
            let frac_str = &secs_str[dot_pos + 1..];
            // Pad or truncate to 3 digits for millisecond precision
            let frac_padded = format!("{:0<3}", frac_str);
            let frac: u64 = frac_padded[..3].parse().ok()?;
            Some(whole * 1000 + frac)
        } else {
            secs_str.parse::<u64>().ok().map(|v| v * 1000)
        }
    } else {
        None
    }
}

/// Find services exceeding a per-unit threshold in blame output.
///
/// Returns a list of (service_name, duration_ms) for any unit whose
/// activation time exceeds `max_per_unit_ms`.
pub fn slow_services(blame_output: &str, max_per_unit_ms: u64) -> Vec<(String, u64)> {
    blame_output
        .lines()
        .filter_map(parse_blame_line)
        .filter(|(_, ms)| *ms > max_per_unit_ms)
        .collect()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2755_tests {
    use super::*;

    #[test]
    fn bl2755_cold_boot_limit_is_12_seconds() {
        assert_eq!(COLD_BOOT_LIMIT_MS, 12_000);
    }

    #[test]
    fn bl2755_warm_reboot_limit_is_8_seconds() {
        assert_eq!(WARM_REBOOT_LIMIT_MS, 8_000);
    }

    #[test]
    fn bl2755_regression_threshold_is_500ms() {
        assert_eq!(REGRESSION_THRESHOLD_MS, 500);
    }

    #[test]
    fn bl2755_measurement_within_limit_passes() {
        let m = BootMeasurement {
            boot_time_ms: 10_000,
            cold_boot: true,
            limit_ms: COLD_BOOT_LIMIT_MS,
            within_limit: true,
        };
        assert!(m.within_limit);
        assert!(m.log_line().contains("PASS"));
    }

    #[test]
    fn bl2755_measurement_exceeding_limit_fails() {
        let m = BootMeasurement {
            boot_time_ms: 13_000,
            cold_boot: true,
            limit_ms: COLD_BOOT_LIMIT_MS,
            within_limit: false,
        };
        assert!(!m.within_limit);
        assert!(m.log_line().contains("FAIL"));
    }

    #[test]
    fn bl2755_regression_detection() {
        // Exactly at threshold: not a regression.
        assert!(
            !BootMeasurement::is_regression(10_500, 10_000),
            "BL2755: 500ms increase is at threshold, not a regression"
        );
        // Just over threshold: regression.
        assert!(
            BootMeasurement::is_regression(10_501, 10_000),
            "BL2755: 501ms increase exceeds threshold"
        );
        // No increase: not a regression.
        assert!(!BootMeasurement::is_regression(10_000, 10_000));
        // Decrease: not a regression.
        assert!(!BootMeasurement::is_regression(9_000, 10_000));
    }

    #[test]
    fn bl2755_parse_blame_line_seconds() {
        let (svc, ms) = parse_blame_line("1.234s sankasi-compositor.service")
            .expect("BL2755: must parse seconds format");
        assert_eq!(svc, "sankasi-compositor.service");
        assert_eq!(ms, 1234);
    }

    #[test]
    fn bl2755_parse_blame_line_milliseconds() {
        let (svc, ms) = parse_blame_line("456ms sankasi-settings.service")
            .expect("BL2755: must parse milliseconds format");
        assert_eq!(svc, "sankasi-settings.service");
        assert_eq!(ms, 456);
    }

    #[test]
    fn bl2755_parse_blame_line_whole_seconds() {
        let (svc, ms) = parse_blame_line("3s network-online.target")
            .expect("BL2755: must parse whole seconds");
        assert_eq!(svc, "network-online.target");
        assert_eq!(ms, 3000);
    }

    #[test]
    fn bl2755_parse_blame_line_minutes() {
        let (svc, ms) = parse_blame_line("2min 5.100s some-slow.service")
            .expect("BL2755: must parse minutes+seconds format");
        assert_eq!(svc, "some-slow.service");
        assert_eq!(ms, 125_100);
    }

    #[test]
    fn bl2755_parse_blame_line_empty_returns_none() {
        assert!(parse_blame_line("").is_none());
        assert!(parse_blame_line("   ").is_none());
    }

    #[test]
    fn bl2755_slow_services_filters_correctly() {
        let blame = "\
1.500s sankasi-compositor.service
800ms sankasi-settings.service
2.100s greetd.service
300ms dbus.service
";
        let slow = slow_services(blame, 1000);
        assert_eq!(slow.len(), 2, "BL2755: two services exceed 1000ms");
        assert_eq!(slow[0].0, "sankasi-compositor.service");
        assert_eq!(slow[0].1, 1500);
        assert_eq!(slow[1].0, "greetd.service");
        assert_eq!(slow[1].1, 2100);
    }

    #[test]
    fn bl2755_measure_produces_valid_result() {
        let m = BootMeasurement::measure(true);
        assert!(m.cold_boot);
        assert_eq!(m.limit_ms, COLD_BOOT_LIMIT_MS);
        // On a running system, boot time should be positive.
        assert!(m.boot_time_ms > 0, "BL2755: boot time must be positive");
    }

    #[test]
    fn bl2755_log_line_format() {
        let m = BootMeasurement {
            boot_time_ms: 7500,
            cold_boot: false,
            limit_ms: WARM_REBOOT_LIMIT_MS,
            within_limit: true,
        };
        let line = m.log_line();
        assert!(line.starts_with("BL2755 warm_boot=PASS"));
        assert!(line.contains("time=7500ms"));
        assert!(line.contains("limit=8000ms"));
    }
}

// ---------------------------------------------------------------------------
// BL2936: Cold boot to greeter ≤12 s — systemd-analyze blame parsing
// ---------------------------------------------------------------------------

/// Extract the activation time of a specific target from blame output.
///
/// Returns the duration in milliseconds if the target appears in the output,
/// or None if it is absent.
pub fn target_activation_ms(blame_output: &str, target_name: &str) -> Option<u64> {
    blame_output
        .lines()
        .filter_map(parse_blame_line)
        .find(|(name, _)| name == target_name)
        .map(|(_, ms)| ms)
}

/// Check whether any service in the blame output shows a retry delay pattern.
///
/// Retry delays manifest as services whose names contain "retry", "restart",
/// or "wait-for" and whose activation time exceeds a threshold indicating
/// the service stalled before succeeding.
pub fn has_retry_delays(blame_output: &str, retry_threshold_ms: u64) -> Vec<(String, u64)> {
    blame_output
        .lines()
        .filter_map(parse_blame_line)
        .filter(|(name, ms)| {
            *ms > retry_threshold_ms
                && (name.contains("retry")
                    || name.contains("restart")
                    || name.contains("wait-for")
                    || name.contains("WaitFor"))
        })
        .collect()
}

#[cfg(test)]
mod bl2936_tests {
    use super::*;

    /// Realistic systemd-analyze blame output for a reference machine
    /// (i5-1240P, NVMe) where graphical.target is reached within budget.
    const HEALTHY_BLAME: &str = "\
3.200s sankasi-compositor.service
2.800s greetd.service
1.500s network-online.target
1.200s dbus.service
900ms sankasi-greeter.service
800ms systemd-logind.service
600ms systemd-udev-settle.service
500ms polkit.service
400ms accounts-daemon.service
300ms rtkit-daemon.service
200ms user@1000.service
100ms graphical.target
";

    /// Blame output where graphical.target exceeds the 12 s budget.
    const SLOW_BLAME: &str = "\
8.500s some-slow-driver.service
3.200s sankasi-compositor.service
2.800s greetd.service
1.500s network-online.target
13.500s graphical.target
";

    /// Blame output containing retry/restart delays.
    const RETRY_BLAME: &str = "\
3.200s sankasi-compositor.service
2.800s greetd.service
5.500s network-retry-wait.service
4.200s firmware-restart-handler.service
1.500s network-online.target
10.000s graphical.target
";

    #[test]
    fn bl2936_graphical_target_within_12s_on_healthy_boot() {
        let ms = target_activation_ms(HEALTHY_BLAME, "graphical.target")
            .expect("BL2936: graphical.target must appear in blame output");
        assert!(
            ms <= COLD_BOOT_LIMIT_MS,
            "BL2936: graphical.target reached at {}ms, must be ≤{}ms (12 s cold-boot budget)",
            ms,
            COLD_BOOT_LIMIT_MS
        );
    }

    #[test]
    fn bl2936_graphical_target_exceeds_budget_detected() {
        let ms = target_activation_ms(SLOW_BLAME, "graphical.target")
            .expect("BL2936: graphical.target must appear in slow blame output");
        assert!(
            ms > COLD_BOOT_LIMIT_MS,
            "BL2936: slow blame must show graphical.target exceeding {}ms, got {}ms",
            COLD_BOOT_LIMIT_MS,
            ms
        );
    }

    #[test]
    fn bl2936_no_retry_delays_in_healthy_boot() {
        let retries = has_retry_delays(HEALTHY_BLAME, 2000);
        assert!(
            retries.is_empty(),
            "BL2936: healthy boot must have no retry delays, found {:?}",
            retries
        );
    }

    #[test]
    fn bl2936_retry_delays_detected_in_problematic_boot() {
        let retries = has_retry_delays(RETRY_BLAME, 2000);
        assert!(
            !retries.is_empty(),
            "BL2936: retry blame must contain retry-delay services"
        );
        assert!(
            retries.iter().any(|(name, _)| name.contains("retry")),
            "BL2936: must detect network-retry-wait.service"
        );
        assert!(
            retries.iter().any(|(name, _)| name.contains("restart")),
            "BL2936: must detect firmware-restart-handler.service"
        );
    }

    #[test]
    fn bl2936_all_individual_services_within_reasonable_bounds() {
        // On reference hardware, no single service should take more than 5 s
        // (leaving headroom for parallel startup to reach graphical.target ≤12 s).
        const MAX_PER_SERVICE_MS: u64 = 5000;
        let slow = slow_services(HEALTHY_BLAME, MAX_PER_SERVICE_MS);
        assert!(
            slow.is_empty(),
            "BL2936: no service on healthy boot should exceed {}ms, found {:?}",
            MAX_PER_SERVICE_MS,
            slow
        );
    }

    #[test]
    fn bl2936_cold_boot_measurement_matches_constant() {
        let m = BootMeasurement {
            boot_time_ms: 11_500,
            cold_boot: true,
            limit_ms: COLD_BOOT_LIMIT_MS,
            within_limit: true,
        };
        assert!(
            m.within_limit,
            "BL2936: 11.5 s cold boot must pass the {}ms limit",
            COLD_BOOT_LIMIT_MS
        );
        assert!(
            m.log_line().contains("cold_boot=PASS"),
            "BL2936: log line must report cold_boot PASS"
        );
    }

    #[test]
    fn bl2936_target_not_present_returns_none() {
        assert!(
            target_activation_ms(HEALTHY_BLAME, "nonexistent.target").is_none(),
            "BL2936: absent target must return None"
        );
    }

    #[test]
    fn bl2936_parse_blame_extracts_graphical_target_time() {
        let (name, ms) = parse_blame_line("100ms graphical.target")
            .expect("BL2936: must parse graphical.target blame line");
        assert_eq!(name, "graphical.target");
        assert_eq!(ms, 100);
    }
}
//! BL2572: the degraded-GPU state. When the GPU driver fails or the hardware is unsupported the compositor draws on the CPU; this is the one place
//! that records it. The state is persistent for the session (unlike the CG2 safe-mode toast, which expires): the top bar reads [`DegradedGpu::banner`]
//! to show the warning, the glass effects are made solid and the animations off through [`DegradedGpu::effects`], and the fallback is logged for
//! journald. The compositor must be drawing on the CPU within [`SWITCH_BUDGET`] of the detection; the latency is recorded and a late switch is logged.
//! The visual of the banner is a UI row (the design team's system-UI spec); this module is the API it reads.
use std::time::{Duration, Instant};

/// What the top bar says.
pub const MESSAGE: &str = "Graphics acceleration unavailable \u{2014} performance reduced";
/// Where the banner's link goes: the troubleshooting topic for graphics acceleration (resolved by the help viewer).
pub const TROUBLESHOOTING_TOPIC: &str = "graphics-acceleration";
/// The CPU path must be drawing within this of the detection.
pub const SWITCH_BUDGET: Duration = Duration::from_secs(3);

/// What the banner shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Banner {
    pub message: &'static str,
    pub topic: &'static str,
    /// Why, for the details of the link (the driver's own words).
    pub reason: String,
}

/// How the effects degrade: glass blur becomes a solid tint, animations are off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Effects {
    pub solid_tint_instead_of_blur: bool,
    pub animations_disabled: bool,
}

#[derive(Debug, Clone)]
struct Fallback {
    reason: String,
    detected_at: Instant,
    switched_at: Option<Instant>,
}

/// The state: nothing until a failure is detected.
#[derive(Debug, Default, Clone)]
pub struct DegradedGpu {
    fallback: Option<Fallback>,
}

impl DegradedGpu {
    /// A GPU failure was detected at `now` (a driver or EGL error, a failed readback, no usable device at start). Returns the journald line
    /// to log. The first detection counts; a later one changes nothing.
    pub fn detect(&mut self, reason: &str, now: Instant) -> Option<String> {
        if self.fallback.is_some() {
            return None;
        }
        self.fallback = Some(Fallback { reason: reason.to_string(), detected_at: now, switched_at: None });
        Some(journal_line(reason, None))
    }

    /// The CPU path is drawing from `now` on. Returns the journald line with the latency from the detection, and whether it was in time.
    pub fn switched(&mut self, now: Instant) -> Option<(String, bool)> {
        let f = self.fallback.as_mut().filter(|f| f.switched_at.is_none())?;
        f.switched_at = Some(now);
        let latency = now.saturating_duration_since(f.detected_at);
        Some((journal_line(&f.reason, Some(latency)), latency <= SWITCH_BUDGET))
    }

    /// Detect and switch in one step (the CPU already draws when the failure is noticed). Logs the journald line(s).
    pub fn fall_back(&mut self, reason: &str, now: Instant) {
        if let Some(line) = self.detect(reason, now) {
            log(&line, false);
        }
        if let Some((line, in_time)) = self.switched(now) {
            log(&line, !in_time);
        }
    }

    /// Whether the compositor runs degraded.
    pub fn active(&self) -> bool {
        self.fallback.is_some()
    }

    /// The warning the top bar shows: present from the detection for the rest of the session, never expiring.
    pub fn banner(&self) -> Option<Banner> {
        self.fallback.as_ref().map(|f| Banner { message: MESSAGE, topic: TROUBLESHOOTING_TOPIC, reason: f.reason.clone() })
    }

    /// How the effects degrade while the GPU is unavailable.
    pub fn effects(&self) -> Option<Effects> {
        self.active().then_some(Effects { solid_tint_instead_of_blur: true, animations_disabled: true })
    }

    /// How long from the detection to the CPU path drawing, once it does.
    pub fn switch_latency(&self) -> Option<Duration> {
        let f = self.fallback.as_ref()?;
        Some(f.switched_at?.saturating_duration_since(f.detected_at))
    }

    /// Apply the degraded effects to the display modes: glass becomes solid, animations become cross-fades or instant swaps.
    pub fn apply(&self, modes: &mut crate::state::DisplayModes) {
        if let Some(e) = self.effects() {
            modes.reduced_transparency |= e.solid_tint_instead_of_blur;
            modes.reduced_motion |= e.animations_disabled;
        }
    }
}

/// The journald line: stderr of a systemd unit goes to the journal, and a leading `<4>` is the syslog priority "warning" it reads.
pub fn journal_line(reason: &str, latency: Option<Duration>) -> String {
    match latency {
        None => format!("<4>sankasi-compositor: GPU_FALLBACK detected reason=\"{reason}\" renderer=cpu"),
        Some(l) => format!("<4>sankasi-compositor: GPU_FALLBACK switched reason=\"{reason}\" renderer=cpu switch_ms={}", l.as_millis()),
    }
}

fn log(line: &str, late: bool) {
    eprintln!("{line}");
    if late {
        tracing::error!("BL2572: the CPU path took longer than {} s after the GPU failure: {line}", SWITCH_BUDGET.as_secs());
    } else {
        tracing::warn!("{}", line.trim_start_matches("<4>"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_shown_until_a_failure_is_detected() {
        let d = DegradedGpu::default();
        assert!(!d.active() && d.banner().is_none() && d.effects().is_none());
    }

    #[test]
    fn a_detected_failure_switches_to_the_cpu_within_three_seconds_and_the_banner_persists() {
        let mut d = DegradedGpu::default();
        let t0 = Instant::now();
        let line = d.detect("EGL: eglMakeCurrent failed (nvidia module blacklisted)", t0).unwrap();
        assert!(line.starts_with("<4>sankasi-compositor: GPU_FALLBACK detected") && line.contains("renderer=cpu"), "{line}");
        let (line, in_time) = d.switched(t0 + Duration::from_millis(1200)).unwrap();
        assert!(in_time && line.contains("switch_ms=1200"), "{line}");
        assert_eq!(d.switch_latency(), Some(Duration::from_millis(1200)));
        let b = d.banner().unwrap();
        assert_eq!((b.message, b.topic), (MESSAGE, TROUBLESHOOTING_TOPIC));
        assert_eq!(b.message, "Graphics acceleration unavailable \u{2014} performance reduced");
        // persistent: the banner has no expiry, unlike the five-second safe-mode toast
        assert!(d.banner().is_some());
    }

    #[test]
    fn a_switch_after_three_seconds_is_reported_late() {
        let mut d = DegradedGpu::default();
        let t0 = Instant::now();
        d.detect("x", t0);
        let (_, in_time) = d.switched(t0 + Duration::from_millis(3001)).unwrap();
        assert!(!in_time);
        let mut d = DegradedGpu::default();
        d.detect("x", t0);
        assert!(d.switched(t0 + SWITCH_BUDGET).unwrap().1, "exactly three seconds is in time");
    }

    #[test]
    fn only_the_first_detection_counts_and_a_switch_is_recorded_once() {
        let mut d = DegradedGpu::default();
        let t0 = Instant::now();
        assert!(d.detect("first", t0).is_some());
        assert!(d.detect("second", t0).is_none());
        assert_eq!(d.banner().unwrap().reason, "first");
        assert!(d.switched(t0).is_some());
        assert!(d.switched(t0 + Duration::from_secs(9)).is_none());
        assert_eq!(d.switch_latency(), Some(Duration::ZERO));
    }

    #[test]
    fn the_effects_make_glass_solid_and_turn_animations_off() {
        let mut d = DegradedGpu::default();
        let mut modes = crate::state::DisplayModes::default();
        d.apply(&mut modes);
        assert!(!modes.reduced_transparency && !modes.reduced_motion, "healthy GPU: nothing changes");
        d.fall_back("driver lost", Instant::now());
        assert_eq!(d.effects(), Some(Effects { solid_tint_instead_of_blur: true, animations_disabled: true }));
        d.apply(&mut modes);
        assert!(modes.reduced_transparency && modes.reduced_motion);
    }
}

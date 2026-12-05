//! BL2102: a test that re-executes a child and waits for it must not hard-code how long the machine takes (the bl387 failure
//! on a slow host). Every such deadline goes through `scaled`, which multiplies it by `SK_TEST_TIMEOUT_SCALE` (default 1), and a
//! wait that runs out says which stage it was waiting for.
use std::time::{Duration, Instant};

/// The factor from `SK_TEST_TIMEOUT_SCALE`: a positive number, 1 when unset or unreadable.
pub fn scale() -> f64 {
    parse_scale(std::env::var("SK_TEST_TIMEOUT_SCALE").ok().as_deref())
}

pub fn parse_scale(text: Option<&str>) -> f64 {
    text.and_then(|t| t.trim().parse::<f64>().ok()).filter(|s| s.is_finite() && *s > 0.0).unwrap_or(1.0).min(1000.0)
}

/// `d` times the scale.
pub fn scaled(d: Duration) -> Duration {
    scaled_by(d, scale())
}

pub fn scaled_by(d: Duration, factor: f64) -> Duration {
    Duration::from_secs_f64(d.as_secs_f64() * factor)
}

/// A deadline that remembers what it was waiting for.
pub struct Deadline {
    at: Instant,
    stage: String,
    waited: Duration,
}

pub fn deadline(stage: &str, d: Duration) -> Deadline {
    let waited = scaled(d);
    Deadline { at: Instant::now() + waited, stage: stage.to_string(), waited }
}

impl Deadline {
    pub fn expired(&self) -> bool {
        Instant::now() >= self.at
    }

    /// The text of a timeout: the stage, the time given and the scale in force.
    pub fn message(&self) -> String {
        timeout_message(&self.stage, self.waited, scale())
    }
}

pub fn timeout_message(stage: &str, waited: Duration, factor: f64) -> String {
    format!("timed out after {:.1}s (SK_TEST_TIMEOUT_SCALE={factor}) while waiting for: {stage}", waited.as_secs_f64())
}

/// Poll `ready` every 10 ms until it is true; on timeout the error names `stage`.
pub fn wait_until(stage: &str, d: Duration, mut ready: impl FnMut() -> bool) -> Result<(), String> {
    let dl = deadline(stage, d);
    loop {
        if ready() {
            return Ok(());
        }
        if dl.expired() {
            return Err(dl.message());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl2102_scale_three_triples_the_deadline_and_the_timeout_message_names_the_stage() {
        assert_eq!(scaled_by(Duration::from_secs(4), 3.0), Duration::from_secs(12));
        assert_eq!(scaled_by(Duration::from_millis(250), 3.0), Duration::from_millis(750));
        assert_eq!(parse_scale(Some("3")), 3.0);
        assert_eq!(parse_scale(Some(" 2.5 ")), 2.5);
        for bad in [None, Some(""), Some("fast"), Some("0"), Some("-2"), Some("NaN")] {
            assert_eq!(parse_scale(bad), 1.0, "{bad:?}");
        }
        let m = timeout_message("the mock udisks service to appear on the bus", Duration::from_secs(12), 3.0);
        assert!(m.contains("the mock udisks service to appear on the bus") && m.contains("12.0s") && m.contains("SK_TEST_TIMEOUT_SCALE=3"), "{m}");
        // a real wait that runs out reports its stage
        let e = wait_until("a child that never answers", Duration::from_millis(30), || false).unwrap_err();
        assert!(e.contains("a child that never answers"), "{e}");
        assert!(wait_until("immediately", Duration::from_secs(1), || true).is_ok());
    }
}

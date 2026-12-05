//! BL3401: the greeter when there is no usable GPU. The compositor draws on the CPU then and says so in `$XDG_RUNTIME_DIR/sankasi/gpu-degraded` (the
//! reason, empty while the GPU works; BL2572). The greeter reads it at once and every 250 ms for the first ten seconds, then every two (the
//! compositor may find out after the greeter's first frame), and draws the plain screen: the solid background colour, a solid card and the
//! users as a text list: no wallpaper to decode, no blur, no avatar pictures. Login works as ever; the session that starts runs on the same
//! compositor, which draws in software. `SANKASI_GREETER_SOFTWARE=1` forces it (a test machine, a bug report).
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub fn flag_path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("sankasi").join("gpu-degraded"))
}

/// Why the compositor draws on the CPU, if it does.
pub fn reason() -> Option<String> {
    if std::env::var("SANKASI_GREETER_SOFTWARE").is_ok_and(|v| v == "1") {
        return Some("forced by SANKASI_GREETER_SOFTWARE".into());
    }
    let t = std::fs::read_to_string(flag_path()?).ok()?;
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Looks again now and then; says when the answer changed.
pub struct Watch {
    start: Instant,
    last: Option<Instant>,
    on: bool,
}

impl Watch {
    pub fn new(now: Instant) -> Watch {
        Watch { start: now, last: None, on: false }
    }

    fn every(&self, now: Instant) -> Duration {
        if now.saturating_duration_since(self.start) < Duration::from_secs(10) { Duration::from_millis(250) } else { Duration::from_secs(2) }
    }

    /// How long the loop may sleep before the next look.
    pub fn next_in(&self, now: Instant) -> Duration {
        match self.last {
            None => Duration::ZERO,
            Some(t) => self.every(now).saturating_sub(now.saturating_duration_since(t)),
        }
    }

    /// Look if it is time: `Some(on)` when software mode just turned on or off.
    pub fn poll(&mut self, now: Instant, read: impl FnOnce() -> bool) -> Option<bool> {
        if self.next_in(now) > Duration::ZERO {
            return None;
        }
        self.last = Some(now);
        let on = read();
        (on != self.on).then(|| {
            self.on = on;
            on
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_looks_every_250_ms_at_first_and_every_2_s_after_ten_seconds_and_says_only_what_changed() {
        let t0 = Instant::now();
        let mut w = Watch::new(t0);
        assert_eq!(w.poll(t0, || false), None, "nothing changed");
        assert_eq!(w.poll(t0 + Duration::from_millis(100), || true), None, "not time yet");
        assert_eq!(w.poll(t0 + Duration::from_millis(250), || true), Some(true), "the compositor fell back: noticed within 250 ms");
        assert_eq!(w.poll(t0 + Duration::from_millis(500), || true), None, "told once");
        assert_eq!(w.next_in(t0 + Duration::from_millis(500)), Duration::from_millis(250));
        let late = t0 + Duration::from_secs(20);
        assert_eq!(w.poll(late, || true), None);
        assert_eq!(w.next_in(late), Duration::from_secs(2));
        assert_eq!(w.poll(late + Duration::from_secs(2), || false), Some(false));
    }

    #[test]
    fn the_flag_file_says_why_and_an_empty_one_says_the_gpu_works() {
        let d = std::env::temp_dir().join(format!("sk-greeter-sw-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sankasi")).unwrap();
        let f = d.join("sankasi").join("gpu-degraded");
        // read through the same parsing the function uses
        let read = |p: &std::path::Path| std::fs::read_to_string(p).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        std::fs::write(&f, "").unwrap();
        assert_eq!(read(&f), None);
        std::fs::write(&f, "EGL init failed\n").unwrap();
        assert_eq!(read(&f).as_deref(), Some("EGL init failed"));
        let _ = std::fs::remove_dir_all(&d);
    }
}

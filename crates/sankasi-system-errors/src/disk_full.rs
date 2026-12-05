//! BL2568: the disk-full banner. The root filesystem counts as full when under 1 MiB is free (what `df` shows as 100 %), the banner is
//! up within 5 seconds of that (the monitor is polled every 2 s) and stays until more than 1 GB is free, so a few freed bytes do not
//! make it flicker. The banner text carries the live free space.

use crate::Action;

/// Free space under this counts as a full disk.
pub const FULL_BELOW: u64 = 1_048_576;
/// The banner clears only when free space is more than this (1 GB).
pub const CLEAR_ABOVE: u64 = 1_000_000_000;
/// How often the monitor looks: twice inside the 5 seconds the banner must appear in.
pub const POLL_SECS: u64 = 2;
/// The filesystem watched and named in the banner.
pub const MOUNT: &str = "/";
/// The banner's one button.
pub const BUTTON: &str = "Open Storage Settings";

/// Bytes free to an ordinary user on the filesystem holding `path` (`f_bavail` x `f_frsize`), `None` when it cannot be read.
pub fn free_bytes(path: &str) -> Option<u64> {
    let c = std::ffi::CString::new(path).ok()?;
    let mut st = unsafe { std::mem::zeroed::<libc::statvfs>() };
    (unsafe { libc::statvfs(c.as_ptr(), &mut st) } == 0).then(|| st.f_bavail as u64 * st.f_frsize as u64)
}

/// "0 B", "512 kB", "1.5 MB", "2.0 GB": decimal units, as the Store and Settings show sizes.
pub fn format_free(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1_000_000_000.0)
    } else if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else if bytes >= 1_000 {
        format!("{} kB", bytes / 1_000)
    } else {
        format!("{bytes} B")
    }
}

/// The banner's words: "Disk full — 0 B free on /. Some apps may not work."
pub fn banner_text(free: u64) -> String {
    format!("Disk full \u{2014} {} free on {MOUNT}. Some apps may not work.", format_free(free))
}

/// What the banner's button does.
pub fn button_action() -> Action {
    Action::OpenStorageSettings { highlight_cleanup: true }
}

/// What a poll changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Nothing for the banner to do.
    None,
    /// The banner appears with these words.
    Shown(String),
    /// The banner is up and its words changed (the free space moved).
    Updated(String),
    /// The banner goes away.
    Hidden,
}

/// The banner's state: whether it is up, the words it shows and when the disk was last looked at.
#[derive(Clone, Debug, Default)]
pub struct Monitor {
    shown: Option<String>,
    last_poll: Option<u64>,
}

impl Monitor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the banner is up and with which words.
    pub fn banner(&self) -> Option<&str> {
        self.shown.as_deref()
    }

    /// Whether the disk is due to be looked at at `now` (seconds on any steady clock).
    pub fn due(&self, now: u64) -> bool {
        self.last_poll.map_or(true, |t| now.saturating_sub(t) >= POLL_SECS)
    }

    /// Feed one reading (`free` bytes at `now`). Appears below `FULL_BELOW`; once up it stays until `free` is above `CLEAR_ABOVE`.
    pub fn observe(&mut self, now: u64, free: u64) -> Change {
        self.last_poll = Some(now);
        match &self.shown {
            None if free < FULL_BELOW => {
                let t = banner_text(free);
                self.shown = Some(t.clone());
                Change::Shown(t)
            }
            Some(_) if free > CLEAR_ABOVE => {
                self.shown = None;
                Change::Hidden
            }
            Some(old) => {
                let t = banner_text(free);
                if *old == t {
                    Change::None
                } else {
                    self.shown = Some(t.clone());
                    Change::Updated(t)
                }
            }
            None => Change::None,
        }
    }

    /// Poll the real root filesystem if due.
    pub fn poll(&mut self, now: u64) -> Change {
        if !self.due(now) {
            return Change::None;
        }
        match free_bytes(MOUNT) {
            Some(free) => self.observe(now, free),
            None => Change::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_banner_words_are_exact() {
        assert_eq!(banner_text(0), "Disk full \u{2014} 0 B free on /. Some apps may not work.");
        assert_eq!(banner_text(512_000), "Disk full \u{2014} 512 kB free on /. Some apps may not work.");
        assert_eq!(BUTTON, "Open Storage Settings");
        assert_eq!(button_action(), Action::OpenStorageSettings { highlight_cleanup: true });
    }

    #[test]
    fn sizes_read_in_decimal_units() {
        assert_eq!(format_free(0), "0 B");
        assert_eq!(format_free(999), "999 B");
        assert_eq!(format_free(512_000), "512 kB");
        assert_eq!(format_free(1_500_000), "1.5 MB");
        assert_eq!(format_free(2_000_000_000), "2.0 GB");
    }

    #[test]
    fn a_full_disk_shows_the_banner_within_5_seconds_and_2_gb_free_clears_it() {
        let mut m = Monitor::new();
        // plenty free: nothing
        assert_eq!(m.observe(0, 50_000_000_000), Change::None);
        // the disk fills just after a poll: the next poll is due 2 s on, inside the 5 s the banner is allowed
        assert!(!m.due(1) && m.due(POLL_SECS));
        assert!(POLL_SECS < 5);
        assert_eq!(m.observe(2, 0), Change::Shown(banner_text(0)));
        assert_eq!(m.banner(), Some("Disk full \u{2014} 0 B free on /. Some apps may not work."));
        // files are deleted to 2 GB free: the banner goes away by itself
        assert_eq!(m.observe(4, 2_000_000_000), Change::Hidden);
        assert_eq!(m.banner(), None);
    }

    #[test]
    fn the_banner_stays_until_more_than_1_gb_is_free() {
        let mut m = Monitor::new();
        m.observe(0, 0);
        // some space came back: still up, with the words following the free space
        assert_eq!(m.observe(2, 600_000_000), Change::Updated(banner_text(600_000_000)));
        assert_eq!(m.observe(4, CLEAR_ABOVE), Change::Updated(banner_text(CLEAR_ABOVE)), "exactly 1 GB does not clear it");
        assert!(m.banner().is_some());
        assert_eq!(m.observe(6, CLEAR_ABOVE + 1), Change::Hidden);
        // the same reading twice changes nothing
        let mut m = Monitor::new();
        m.observe(0, 100);
        assert_eq!(m.observe(2, 100), Change::None);
    }

    #[test]
    fn the_threshold_is_under_1_mib_and_a_nearly_full_disk_does_not_trigger() {
        let mut m = Monitor::new();
        assert_eq!(m.observe(0, FULL_BELOW), Change::None, "1 MiB free is not full");
        assert!(matches!(m.observe(2, FULL_BELOW - 1), Change::Shown(_)));
        // free space between the two thresholds never shows a banner that is not up
        let mut m = Monitor::new();
        assert_eq!(m.observe(0, 500_000_000), Change::None);
    }

    #[test]
    fn polls_are_two_seconds_apart_and_the_real_root_can_be_read() {
        let mut m = Monitor::new();
        assert!(m.due(100));
        m.observe(100, u64::MAX);
        assert!(!m.due(101));
        assert!(m.due(102));
        assert_eq!(m.poll(101), Change::None, "not due: nothing is read");
        assert!(free_bytes("/").is_some(), "statvfs on / works");
        assert!(free_bytes("/definitely/not/here").is_none());
    }
}

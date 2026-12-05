//! BL715 (SC4): start-up measured from the process's own exec, not from some point inside `main`. The kernel records when the
//! process started (`starttime` in /proc/self/stat, clock ticks since boot); `CLOCK_BOOTTIME` is the same clock now. Logging
//! both at exec and at the first presented frame gives the check (tools/pc3/check-sc4-startup.sh) a monotonic launch to first
//! frame time that includes the loader, the early init and the display bring-up.

/// Milliseconds on `CLOCK_BOOTTIME` now (monotonic, counts suspend, the clock /proc starttime is on).
pub fn boottime_ms() -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: a valid timespec for the call
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut ts) };
    ts.tv_sec as u64 * 1000 + ts.tv_nsec as u64 / 1_000_000
}

/// `starttime` (field 22) of a /proc/<pid>/stat line in clock ticks. The command name may hold spaces and parentheses, so the
/// fields are counted after the last `)`.
pub fn starttime_ticks(stat: &str) -> Option<u64> {
    let rest = &stat[stat.rfind(')')? + 1..];
    // after the name: state is field 3, so starttime (22) is the 20th word
    rest.split_whitespace().nth(19)?.parse().ok()
}

/// When this process was exec'd, in milliseconds on `CLOCK_BOOTTIME`.
pub fn exec_boottime_ms() -> Option<u64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let ticks = starttime_ticks(&stat)?;
    // SAFETY: sysconf with a valid name
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if hz <= 0 {
        return None;
    }
    Some(ticks * 1000 / hz as u64)
}

/// The line logged at exec: the process start on the boot clock.
pub fn exec_line() -> String {
    match exec_boottime_ms() {
        Some(ms) => format!("SC4 exec_boottime_ms={ms}"),
        None => "SC4 exec_boottime_ms=unknown".to_string(),
    }
}

/// The line logged at the first presented frame: the same clock now, and the time since exec.
pub fn first_frame_line() -> String {
    let now = boottime_ms();
    match exec_boottime_ms() {
        Some(exec) => format!(
            "SC4 first_frame_boottime_ms={now} launch_to_first_frame_ms={}",
            now.saturating_sub(exec)
        ),
        None => format!("SC4 first_frame_boottime_ms={now} launch_to_first_frame_ms=unknown"),
    }
}

/// BL736: the first-frame line is written once, for the first frame that really reached the screen. The loop that used to
/// write it tested a per-second counter (`frames_presented == 1`, reset every second), so it fired every second and the
/// "first frame" kept growing with uptime. A latch cannot do that: it is set by the first presented frame and stays set.
#[derive(Debug, Default)]
pub struct FirstFrameLatch {
    logged: bool,
}

impl FirstFrameLatch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the first presented frame has been seen.
    pub fn logged(&self) -> bool {
        self.logged
    }

    /// Called once per loop pass with whether a frame was presented in it. The first time that is true, the line to log
    /// (the boot clock now and the time since exec); never again.
    pub fn note(&mut self, presented: bool) -> Option<String> {
        if self.logged || !presented {
            return None;
        }
        self.logged = true;
        Some(first_frame_line())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starttime_is_counted_after_a_command_name_with_spaces_and_parens() {
        let line = "4242 (sankasi (comp) x) S 1 4242 4242 0 -1 4194560 100 0 0 0 5 6 0 0 20 0 3 0 987654 1000 100 18446744073709551615 0 0 0 0 0 0 0 0 0 0 0 0 17 0 0 0 0 0 0";
        assert_eq!(starttime_ticks(line), Some(987654));
        assert_eq!(starttime_ticks("garbage"), None);
    }

    #[test]
    fn this_process_started_before_now_and_both_lines_carry_the_figures() {
        let exec = exec_boottime_ms().expect("/proc/self/stat is readable");
        let now = boottime_ms();
        assert!(exec <= now, "exec {exec} ms is not after now {now} ms");
        assert!(now - exec < 24 * 3600 * 1000, "a test process is not a day old");
        assert!(exec_line().starts_with("SC4 exec_boottime_ms="));
        let l = first_frame_line();
        assert!(l.contains("first_frame_boottime_ms=") && l.contains("launch_to_first_frame_ms="), "{l}");
        // monotonic: a later reading is never smaller
        assert!(boottime_ms() >= now);
    }

    #[test]
    fn bl736_the_first_frame_line_is_emitted_exactly_once_for_the_first_presented_frame() {
        let mut latch = FirstFrameLatch::new();
        // passes before anything reached the screen log nothing
        for _ in 0..5 {
            assert_eq!(latch.note(false), None);
        }
        let first = latch.note(true).expect("the first presented frame is logged");
        assert!(first.starts_with("SC4 first_frame_boottime_ms="), "{first}");
        // thousands of later passes, presented or not, across what used to be many one-second windows: no second line
        let mut lines = 0;
        for i in 0..5000 {
            if latch.note(i % 3 != 0).is_some() {
                lines += 1;
            }
        }
        assert_eq!(lines, 0, "the line is written once");
    }

    #[test]
    fn bl736_launch_to_first_frame_is_the_time_at_the_first_frame_not_at_a_later_one() {
        let mut latch = FirstFrameLatch::new();
        let line = latch.note(true).unwrap();
        let figure = |l: &str| -> u64 { l.split("launch_to_first_frame_ms=").nth(1).unwrap().trim().parse().unwrap() };
        let at_first = figure(&line);
        std::thread::sleep(std::time::Duration::from_millis(60));
        assert!(latch.note(true).is_none());
        // a later reading of the same clock is larger: this is what the per-second log kept printing
        assert!(figure(&first_frame_line()) >= at_first + 50);
    }
}

//! SC4/LT2: where the start-up time goes. Each phase of start-up records a named mark on the boot clock; the first
//! presented frame logs one line with the time of every phase since the one before, and since exec. The marks cost a
//! mutex and a push, so they stay in release builds: the test machine's session.log is the measurement.

use std::sync::Mutex;

static MARKS: Mutex<Vec<(&'static str, u64)>> = Mutex::new(Vec::new());

/// Records that the phase `name` has just finished (call it right after the work).
pub fn mark(name: &'static str) {
    mark_at(name, crate::startup_clock::boottime_ms());
}

fn mark_at(name: &'static str, ms: u64) {
    if let Ok(mut m) = MARKS.lock() {
        // a phase that repeats (a retry) keeps its first time
        if !m.iter().any(|(n, _)| *n == name) {
            m.push((name, ms));
        }
    }
}

/// The marks as `name=+delta_ms/total_ms`: the time since the previous mark (the first against `exec_ms`, the process start,
/// when known) and since exec (or since the first mark when exec is unknown).
pub fn format_marks(marks: &[(&'static str, u64)], exec_ms: Option<u64>) -> String {
    let origin = exec_ms.unwrap_or_else(|| marks.first().map(|m| m.1).unwrap_or(0));
    let mut prev = origin;
    let mut out = String::new();
    for (name, at) in marks {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&format!("{name}=+{}/{}", at.saturating_sub(prev), at.saturating_sub(origin)));
        prev = (*at).max(prev);
    }
    out
}

/// The line for the log: `SC4 phases_ms name=+d ...` in the order the phases finished.
pub fn summary_line() -> String {
    let marks = MARKS.lock().map(|m| m.clone()).unwrap_or_default();
    format!(
        "SC4 phases_ms {}",
        format_marks(&marks, crate::startup_clock::exec_boottime_ms())
    )
}


/// SC3: what the resident set is made of, from /proc/<pid>/smaps: totals by kind (anonymous heap, file-backed, shared) and
/// the biggest mappings by name, as one log line (`SC3 rss total_mib=.. anon=.. file=.. shmem=.. top: name=mib ...`). The
/// GPU driver's mappings (the NVIDIA libraries, the dmabuf/GBM buffers) are in "file" and "shmem" and show by name; the
/// heap is "[heap]" and the anonymous mappings (big buffers) are "anon".
pub fn rss_breakdown(smaps: &str, top: usize) -> String {
    use std::collections::HashMap;
    let kib = |l: &str| l.split_whitespace().nth(1).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let mut by_name: HashMap<String, u64> = HashMap::new();
    let (mut total, mut anon, mut shmem) = (0u64, 0u64, 0u64);
    let mut name = String::new();
    for l in smaps.lines() {
        let first = l.split_whitespace().next().unwrap_or("");
        if first.contains('-') && !first.ends_with(':') {
            // a mapping header: "addr-addr perms offset dev inode  path"
            let parts: Vec<&str> = l.split_whitespace().collect();
            name = match parts.get(5) {
                Some(p) => p.rsplit('/').next().unwrap_or(p).to_string(),
                None => "anon".to_string(),
            };
        } else if l.starts_with("Rss:") {
            let v = kib(l);
            total += v;
            *by_name.entry(name.clone()).or_default() += v;
        } else if l.starts_with("Anonymous:") {
            anon += kib(l);
        } else if l.starts_with("Shared_Clean:") || l.starts_with("Shared_Dirty:") {
            shmem += kib(l);
        }
    }
    let file = total.saturating_sub(anon);
    let mut v: Vec<_> = by_name.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let top: Vec<String> = v.iter().take(top).map(|(n, k)| format!("{n}={}", k / 1024)).collect();
    format!(
        "SC3 rss total_mib={} anon_mib={} file_or_shared_mib={} shared_pages_mib={} top: {}",
        total / 1024,
        anon / 1024,
        file / 1024,
        shmem / 1024,
        top.join(" ")
    )
}

/// The breakdown of this process now, None when /proc is not readable.
pub fn rss_line() -> Option<String> {
    let smaps = std::fs::read_to_string("/proc/self/smaps").ok()?;
    Some(rss_breakdown(&smaps, 8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deltas_are_against_the_previous_mark_and_the_first_against_exec() {
        let marks = [("a", 130), ("b", 150), ("c", 150)];
        assert_eq!(format_marks(&marks, Some(100)), "a=+30/30 b=+20/50 c=+0/50");
    }

    #[test]
    fn the_rss_breakdown_sums_by_mapping_name_and_kind() {
        let smaps = "\
55d0-55e0 r-xp 00000000 08:01 1 /usr/bin/sankasi-compositor
Rss:                1024 kB
Anonymous:             0 kB
Shared_Clean:          0 kB
55e0-5600 rw-p 00000000 00:00 0                  [heap]
Rss:                4096 kB
Anonymous:          4096 kB
7f00-7f90 rw-p 00000000 00:00 0
Rss:                9216 kB
Anonymous:          9216 kB
7fa0-7fb0 r--s 00000000 00:05 9 /dev/dri/card0
Rss:                2048 kB
Anonymous:             0 kB
Shared_Dirty:       2048 kB
";
        let l = rss_breakdown(smaps, 2);
        assert!(l.contains("total_mib=16"), "{l}");
        assert!(l.contains("anon_mib=13"), "{l}");
        assert!(l.contains("shared_pages_mib=2"), "{l}");
        assert!(l.contains("top: anon=9 [heap]=4"), "{l}");
    }

    #[test]
    fn a_repeated_phase_keeps_its_first_time() {
        mark_at("sc4_test_phase", 5);
        mark_at("sc4_test_phase", 9);
        let m = MARKS.lock().unwrap();
        assert_eq!(m.iter().filter(|(n, _)| *n == "sc4_test_phase").count(), 1);
    }
}

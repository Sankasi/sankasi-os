//! BL3288: background app throttling. An app none of whose windows can be seen (all minimised, or on a workspace that is not the active one)
//! has its CPU capped at 5 percent (cgroup v2 `cpu.max` 5000 of 100000 us) and its timer slack raised to 100 ms (`timerslack_ns`, so its
//! wake-ups coalesce). The moment one of its windows is shown again the caps are lifted: `release` is one write each, which is what makes
//! it inside one frame (16 ms) here; the instant (80 ms) token of look-and-feel section 9 is the look of the app's own state snap, not a
//! delay of the release. An app playing audio is exempt (the audio keeps its schedule). Nothing is ever stopped or frozen.
//! Needs a real session: a cgroup v2 subtree the user may write (systemd delegation: `Delegate=yes` on the session scope) and the audio
//! stream list from PipeWire to know who plays; the knobs here are tested against a fixture directory and, where the machine allows it, a
//! live cgroup.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The share of one CPU a background app keeps.
pub const BG_CPU_PERCENT: u32 = 5;
/// The cgroup v2 period.
pub const PERIOD_US: u32 = 100_000;
/// A background app's timer slack (the kernel's default is 50 us).
pub const BG_TIMER_SLACK_NS: u64 = 100_000_000;
pub const FG_TIMER_SLACK_NS: u64 = 50_000;
/// Foreground promotion must be done within a frame at 60 Hz.
pub const PROMOTE_BUDGET: std::time::Duration = std::time::Duration::from_millis(16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Foreground,
    Background,
}

/// What the compositor knows of one app (one process).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppView {
    pub pid: u32,
    /// some window of the app is not minimised and is on the active workspace
    pub visible: bool,
    /// the app is playing audio
    pub audio: bool,
}

pub fn level_of(v: &AppView) -> Level {
    if v.visible || v.audio {
        Level::Foreground
    } else {
        Level::Background
    }
}

/// How a level is put on a process.
pub trait Knobs {
    fn throttle(&mut self, pid: u32);
    fn release(&mut self, pid: u32);
}

#[derive(Debug, Default)]
pub struct Throttler {
    applied: HashMap<u32, Level>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub throttled: Vec<u32>,
    pub promoted: Vec<u32>,
}

impl Throttler {
    /// Bring every app to the level its view says. Only changes are written; an app that is gone is forgotten; promotions are done before
    /// throttles so the foreground never waits on the background.
    pub fn apply(&mut self, views: &[AppView], knobs: &mut impl Knobs) -> Changes {
        let live: HashSet<u32> = views.iter().map(|v| v.pid).collect();
        self.applied.retain(|pid, _| live.contains(pid));
        let mut ch = Changes::default();
        for v in views.iter().filter(|v| v.pid != 0 && level_of(v) == Level::Foreground) {
            if self.applied.insert(v.pid, Level::Foreground) == Some(Level::Background) {
                knobs.release(v.pid);
                ch.promoted.push(v.pid);
            }
        }
        for v in views.iter().filter(|v| v.pid != 0 && level_of(v) == Level::Background) {
            if self.applied.insert(v.pid, Level::Background) != Some(Level::Background) {
                knobs.throttle(v.pid);
                ch.throttled.push(v.pid);
            }
        }
        ch
    }

    pub fn level(&self, pid: u32) -> Level {
        self.applied.get(&pid).copied().unwrap_or(Level::Foreground)
    }
}

/// The real knobs: a cgroup v2 directory per throttled app under `root`, and the app's threads' timer slack.
pub struct CgroupKnobs {
    root: PathBuf,
}

impl CgroupKnobs {
    pub fn at(root: impl Into<PathBuf>) -> Self {
        CgroupKnobs { root: root.into() }
    }

    /// The cgroup this process runs in, if the user may create sub-groups there and has the cpu controller: None otherwise (the
    /// throttle is then inert and the log says so once).
    pub fn detect() -> Option<Self> {
        let me = std::fs::read_to_string("/proc/self/cgroup").ok()?;
        let rel = me.lines().find_map(|l| l.strip_prefix("0::"))?.trim().to_string();
        let dir = Path::new("/sys/fs/cgroup").join(rel.trim_start_matches('/'));
        let controllers = std::fs::read_to_string(dir.join("cgroup.subtree_control")).ok()?;
        if !controllers.split_whitespace().any(|c| c == "cpu") {
            return None;
        }
        let probe = dir.join("sankasi-bg");
        std::fs::create_dir_all(&probe).ok()?;
        Some(CgroupKnobs { root: probe })
    }

    fn group(&self, pid: u32) -> PathBuf {
        self.root.join(format!("app-{pid}"))
    }

    pub fn cpu_max_line(throttled: bool) -> String {
        if throttled {
            format!("{} {}", PERIOD_US * BG_CPU_PERCENT / 100, PERIOD_US)
        } else {
            format!("max {PERIOD_US}")
        }
    }

    fn set(&self, pid: u32, throttled: bool) {
        let g = self.group(pid);
        if std::fs::create_dir_all(&g).is_err() {
            return;
        }
        let _ = std::fs::write(g.join("cpu.max"), Self::cpu_max_line(throttled));
        let _ = std::fs::write(g.join("cgroup.procs"), pid.to_string());
        let slack = if throttled { BG_TIMER_SLACK_NS } else { FG_TIMER_SLACK_NS };
        if let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) {
            for t in tasks.flatten() {
                let _ = std::fs::write(t.path().join("timerslack_ns"), slack.to_string());
            }
        }
    }
}

impl Knobs for CgroupKnobs {
    fn throttle(&mut self, pid: u32) {
        self.set(pid, true);
    }
    fn release(&mut self, pid: u32) {
        self.set(pid, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Log(Vec<(char, u32)>);
    impl Knobs for Log {
        fn throttle(&mut self, pid: u32) {
            self.0.push(('t', pid));
        }
        fn release(&mut self, pid: u32) {
            self.0.push(('r', pid));
        }
    }

    fn v(pid: u32, visible: bool, audio: bool) -> AppView {
        AppView { pid, visible, audio }
    }

    #[test]
    fn the_levels_follow_visibility_and_audio() {
        assert_eq!(level_of(&v(1, true, false)), Level::Foreground);
        assert_eq!(level_of(&v(1, false, false)), Level::Background);
        assert_eq!(level_of(&v(1, false, true)), Level::Foreground, "audio playback exempts the app");
    }

    #[test]
    fn a_minimised_app_is_throttled_once_and_promoted_when_it_comes_back() {
        let (mut t, mut k) = (Throttler::default(), Log::default());
        assert_eq!(t.apply(&[v(10, true, false), v(20, true, false)], &mut k), Changes::default());
        assert!(k.0.is_empty(), "foreground apps are not touched");
        let ch = t.apply(&[v(10, true, false), v(20, false, false)], &mut k);
        assert_eq!(ch, Changes { throttled: vec![20], promoted: vec![] });
        t.apply(&[v(10, true, false), v(20, false, false)], &mut k);
        assert_eq!(k.0, vec![('t', 20)], "only the change is written");
        let ch = t.apply(&[v(10, true, false), v(20, true, false)], &mut k);
        assert_eq!(ch, Changes { throttled: vec![], promoted: vec![20] });
        assert_eq!(k.0, vec![('t', 20), ('r', 20)]);
        assert_eq!(t.level(20), Level::Foreground);
    }

    #[test]
    fn a_music_app_playing_audio_is_never_throttled_and_is_when_it_stops() {
        let (mut t, mut k) = (Throttler::default(), Log::default());
        t.apply(&[v(5, false, true)], &mut k);
        assert!(k.0.is_empty());
        t.apply(&[v(5, false, false)], &mut k);
        assert_eq!(k.0, vec![('t', 5)]);
    }

    #[test]
    fn a_gone_app_is_forgotten_and_pid_zero_is_ignored() {
        let (mut t, mut k) = (Throttler::default(), Log::default());
        t.apply(&[v(7, false, false), v(0, false, false)], &mut k);
        assert_eq!(k.0, vec![('t', 7)]);
        t.apply(&[], &mut k);
        t.apply(&[v(7, false, false)], &mut k);
        assert_eq!(k.0, vec![('t', 7), ('t', 7)], "a new process with the same pid starts afresh");
    }

    #[test]
    fn the_cgroup_values_are_5_percent_of_a_100_ms_period_and_unlimited_when_released() {
        assert_eq!(CgroupKnobs::cpu_max_line(true), "5000 100000");
        assert_eq!(CgroupKnobs::cpu_max_line(false), "max 100000");
        assert_eq!(BG_TIMER_SLACK_NS, 100_000_000);
    }

    #[test]
    fn the_fixture_cgroup_gets_the_caps_and_the_release_is_inside_a_frame() {
        let root = std::env::temp_dir().join(format!("bl3288-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut k = CgroupKnobs::at(&root);
        let pid = std::process::id();
        k.throttle(pid);
        let g = root.join(format!("app-{pid}"));
        assert_eq!(std::fs::read_to_string(g.join("cpu.max")).unwrap(), "5000 100000");
        assert_eq!(std::fs::read_to_string(g.join("cgroup.procs")).unwrap(), pid.to_string());
        let t = std::time::Instant::now();
        k.release(pid);
        assert!(t.elapsed() <= PROMOTE_BUDGET, "the release is one write: {:?}", t.elapsed());
        assert_eq!(std::fs::read_to_string(g.join("cpu.max")).unwrap(), "max 100000");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// With a real child process: its timer slack is raised and lowered (it needs no privilege for one's own process), and where the user may
    /// write a cgroup, the CPU it gets really falls to about 5 percent and comes back.
    #[test]
    fn a_live_child_has_its_timer_slack_and_cpu_capped_where_the_machine_allows() {
        let mut child = std::process::Command::new("sh").args(["-c", "while :; do :; done"]).spawn().unwrap();
        let pid = child.id();
        let mut k = CgroupKnobs::at(std::env::temp_dir().join(format!("bl3288-live-{pid}")));
        k.throttle(pid);
        let read_slack = |pid: u32| std::fs::read_to_string(format!("/proc/{pid}/timerslack_ns")).ok().and_then(|s| s.trim().parse::<u64>().ok());
        if let Some(now) = read_slack(pid) {
            assert_eq!(now, BG_TIMER_SLACK_NS, "timer slack raised to 100 ms");
            k.release(pid);
            assert_eq!(read_slack(pid), Some(FG_TIMER_SLACK_NS));
        } else {
            eprintln!("BL3288: this machine does not let the process read or set a child's timerslack_ns (needs a real session): not measured");
        }
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("bl3288-live-{pid}")));
        let Some(mut real) = CgroupKnobs::detect() else {
            eprintln!("BL3288: no writable cgroup v2 with the cpu controller here: the 5 percent cap is not measured (needs a delegated session)");
            let _ = child.kill();
            let _ = child.wait();
            return;
        };
        let cpu = |pid: u32| -> u64 {
            let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
            let f: Vec<&str> = s.rsplit(')').next().unwrap_or("").split_whitespace().collect();
            f.get(11).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0) + f.get(12).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0)
        };
        let share = |pid: u32| {
            let (a, t) = (cpu(pid), std::time::Instant::now());
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let ticks = cpu(pid) - a;
            ticks as f64 / 100.0 / t.elapsed().as_secs_f64() * 100.0
        };
        let before = share(pid);
        real.throttle(pid);
        std::thread::sleep(std::time::Duration::from_millis(200));
        let capped = share(pid);
        real.release(pid);
        std::thread::sleep(std::time::Duration::from_millis(100));
        let after = share(pid);
        let _ = child.kill();
        let _ = child.wait();
        eprintln!("BL3288 live cgroup: before {before:.0}%, capped {capped:.0}%, after release {after:.0}%");
        assert!(before > 50.0 && capped <= 8.0 && after > 50.0, "{before} {capped} {after}");
    }
}

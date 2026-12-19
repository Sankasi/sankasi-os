//! BL10091: the host's load, as Settings > Paired Computers shows it.
//!
//! The host half (`tools/sankasi-pair-host-setup.sh`) reads `/proc/loadavg` and `/proc/meminfo` and prints one
//! line; the wrapper passes a paired key's `sankasi-pair-host load` through to it. This module is the other
//! half: the argv that asks, the line as parsed, and what the pane says about it.
//!
//! Nothing here launches or refuses anything. The row asks Settings to show the load and to warn when the host
//! is overloaded; what "refuse" means is the launcher's decision, and it is left to the step that changes it, so
//! that a warning here can be read and tested without the launcher moving.

/// Where the host's load report is asked for. The helper prints it; the wrapper passes it through.
pub const LOAD_HELPER_ARG: &str = "/usr/lib/sankasi/sankasi-pair-host load";

/// The host's load, as its helper reported it.
#[derive(Debug, Clone, PartialEq)]
pub struct HostLoad {
    /// The name the owner gave the host, so a warning names it.
    pub name: String,
    /// Load averages over 1, 5 and 15 minutes.
    pub load: [f64; 3],
    /// CPUs the host counted.
    pub cpus: u32,
    /// Total memory, kB.
    pub mem_total_kb: u64,
    /// Memory available for new apps, kB.
    pub mem_available_kb: u64,
    /// The 1-minute load as a percentage of the CPU count.
    pub load_pct: u32,
}

/// The percentage a host is "overloaded" at: every core busy, plus 50 % of the queue waiting.
pub const BUSY_PCT: u32 = 150;

/// The percentage of available memory under which the pane warns: fewer than a quarter of it free.
pub const LOW_MEMORY_PCT: u32 = 25;

impl HostLoad {
    /// Parse a report line for the host called `name`.
    ///
    /// The line is `load1 load5 load15 cpus mem_total_kb mem_available_kb load_pct`.
    ///
    /// A line that is not seven fields, or carries a number this cannot read, is `None` rather than a guess:
    /// the pane then says the host could not be read, which is the truth.
    pub fn parse(name: &str, line: &str) -> Option<Self> {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() != 7 {
            return None;
        }
        let load = [f[0].parse().ok()?, f[1].parse().ok()?, f[2].parse().ok()?];
        let cpus: u32 = f[3].parse().ok()?;
        let mem_total_kb: u64 = f[4].parse().ok()?;
        let mem_available_kb: u64 = f[5].parse().ok()?;
        let load_pct: u32 = f[6].parse().ok()?;
        if cpus == 0 {
            return None;
        }
        Some(Self {
            name: name.to_string(),
            load,
            cpus,
            mem_total_kb,
            mem_available_kb,
            load_pct,
        })
    }

    /// The available memory as a percentage of the total, or 0 when the host reported no memory.
    pub fn mem_available_pct(&self) -> u32 {
        if self.mem_total_kb == 0 {
            return 0;
        }
        let pct = (self.mem_available_kb as u64 * 100) / self.mem_total_kb;
        u32::try_from(pct).unwrap_or(0)
    }

    /// The one-line summary Settings shows under the host's name.
    pub fn summary(&self) -> String {
        format!(
            "load {:.2} on {} cores ({:.0} %), {} % memory free",
            self.load[0],
            self.cpus,
            self.load_pct as f64,
            self.mem_available_pct()
        )
    }

    /// The warning, or `None` when the host has room to spare.
    ///
    /// The check is on the one-minute load against the core count and on the memory that is actually free:
    /// a host that is busy or nearly out of memory would leave a new window slow to appear or slow to draw.
    pub fn warning(&self) -> Option<String> {
        if self.load_pct >= BUSY_PCT {
            return Some(format!(
                "{} is busy ({} % of its {} cores); a new app may open slowly.",
                self.name,
                self.load_pct,
                self.cpus
            ));
        }
        if self.mem_available_pct() < LOW_MEMORY_PCT {
            return Some(format!(
                "{} has {} % of its memory free; a new app may open slowly.",
                self.name,
                self.mem_available_pct()
            ));
        }
        None
    }
}

/// The argv that asks a host for its load. The same shape as the latency probe: the paired key, batch mode,
/// and the helper's path - the `--` separator is not needed because the command does not start with a dash.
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
    argv.push(LOAD_HELPER_ARG.to_string());
    argv
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A report whose percentage the host would have computed: one-minute load against the core count.
    fn load(l1: f64, cpus: u32, total: u64, avail: u64) -> HostLoad {
        let pct = (l1 / cpus as f64 * 100.0) as u32;
        let line = format!("{l1} {l1} {l1} {cpus} {total} {avail} {pct}");
        HostLoad::parse("the build host", &line).expect("parses")
    }

    #[test]
    fn a_report_line_is_parsed() {
        let l = HostLoad::parse("the build host", "1.25 1.10 0.90 8 16777216 8388608 16").unwrap();
        assert_eq!(l.load, [1.25, 1.10, 0.90]);
        assert_eq!(l.cpus, 8);
        assert_eq!(l.mem_total_kb, 16_777_216);
        assert_eq!(l.mem_available_kb, 8_388_608);
        assert_eq!(l.load_pct, 16);
        assert_eq!(l.mem_available_pct(), 50);
    }

    #[test]
    fn a_short_line_a_bad_number_or_no_cores_is_no_report() {
        assert!(HostLoad::parse("the build host", "").is_none());
        assert!(HostLoad::parse("the build host", "1.0 1.0 1.0 4 8192").is_none());
        assert!(HostLoad::parse("the build host", "x 1.0 1.0 4 8192 4096 25").is_none());
        assert!(HostLoad::parse("the build host", "1.0 1.0 1.0 0 8192 4096 25").is_none());
    }

    #[test]
    fn a_quiet_host_gets_no_warning() {
        let l = load(0.4, 4, 16_000_000, 12_000_000);
        assert!(l.warning().is_none());
        assert_eq!(l.summary(), "load 0.40 on 4 cores (10 %), 75 % memory free");
    }

    #[test]
    fn a_host_with_every_core_busy_and_queue_is_overloaded() {
        let l = load(6.0, 4, 16_000_000, 12_000_000);
        assert_eq!(l.load_pct, 150);
        let w = l.warning().unwrap();
        assert!(w.starts_with("the build host is busy (150 %"), "{w}");
        assert!(w.contains("4 cores"), "{w}");
        // Exactly at the threshold it warns.
        assert!(load(3.0, 2, 16_000_000, 12_000_000).warning().is_some());
        // Just under it, no warning.
        assert!(load(2.9, 2, 16_000_000, 12_000_000).warning().is_none());
    }

    #[test]
    fn a_host_with_almost_no_free_memory_is_warned_about() {
        // Busy enough not to trip the load check, but only a tenth of the memory free.
        let l = load(0.5, 8, 16_000_000, 1_600_000);
        let w = l.warning().unwrap();
        assert!(w == "the build host has 10 % of its memory free; a new app may open slowly.", "{w}");
        assert_eq!(l.mem_available_pct(), 10);
        // A host that reported no memory at all reads as none free, not as a divide by zero.
        assert_eq!(load(0.0, 1, 0, 0).mem_available_pct(), 0);
    }

    #[test]
    fn the_load_argv_is_a_batched_ssh_to_the_helper() {
        let argv = probe_argv("/k/pc3-id", "debian@10.0.0.1");
        assert_eq!(
            argv,
            vec![
                "ssh",
                "-i",
                "/k/pc3-id",
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=10",
                "debian@10.0.0.1",
                "/usr/lib/sankasi/sankasi-pair-host load",
            ]
        );
    }
}

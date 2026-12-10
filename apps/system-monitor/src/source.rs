//! BL3260-BL3264: what the System Monitor window reads and does to the machine, behind one trait. `ProcReader` (the /proc reader, which
//! tests point at a fixture tree) is the real implementation; a test can also hand the window any scripted source.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::{ProcReader, ProcessInfo, ProcessSignal, SystemStats};

pub trait ProcSource {
    /// Every process now.
    fn processes(&self) -> Vec<ProcessInfo>;
    /// The machine-wide counters now.
    fn system_stats(&self) -> Result<SystemStats, String>;
    /// Send `sig` to `pid`.
    fn signal(&self, pid: u32, sig: ProcessSignal) -> Result<(), String>;
    /// BL2679: `sig` for a process that belongs to another user: polkit asks the person to authorise it. A source that cannot refuses.
    fn signal_authorised(&self, _pid: u32, _sig: ProcessSignal) -> Result<(), String> {
        Err("Authorisation is not available".to_string())
    }
    /// The user the monitor runs as (None: do not classify processes by owner).
    fn own_uid(&self) -> Option<u32> {
        None
    }
    /// How many CPU threads the machine has (the CPU column is a share of the whole machine).
    fn cpu_count(&self) -> usize {
        1
    }
}

impl ProcSource for ProcReader {
    fn processes(&self) -> Vec<ProcessInfo> {
        self.read_all_processes()
    }

    fn system_stats(&self) -> Result<SystemStats, String> {
        self.read_system_stats()
    }

    fn signal(&self, pid: u32, sig: ProcessSignal) -> Result<(), String> {
        self.send_signal(pid, sig)
    }

    fn signal_authorised(&self, pid: u32, sig: ProcessSignal) -> Result<(), String> {
        let pid_dir = std::path::Path::new(if self.is_live() { "/proc" } else { "" }).join(pid.to_string());
        if self.is_live() {
            // BL2679: pkexec runs kill as root after polkit has asked the person (the session's polkit agent shows the dialog)
            let name = if sig == ProcessSignal::ForceKill { "KILL" } else { "TERM" };
            let out = std::process::Command::new("pkexec").args(["/bin/kill", "-s", name, &pid.to_string()]).output().map_err(|e| format!("pkexec: {e}"))?;
            if out.status.success() {
                return Ok(());
            }
            let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
            // 126: not authorised, 127: the dialog was dismissed
            return Err(match out.status.code() {
                Some(126) | Some(127) => "Not authorised to end that process".to_string(),
                _ if why.is_empty() => "Could not end that process".to_string(),
                _ => why,
            });
        }
        let _ = pid_dir;
        self.send_signal(pid, sig)
    }

    fn own_uid(&self) -> Option<u32> {
        if self.is_live() {
            // SAFETY: getuid has no preconditions and cannot fail.
            Some(unsafe { libc::getuid() })
        } else {
            None
        }
    }

    fn cpu_count(&self) -> usize {
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
    }
}

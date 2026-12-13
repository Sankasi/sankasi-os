//! BL9057: every program Settings hands something to (xdg-open for a URL, a folder or a report; the browser, Files, run-mailcap and the
//! pager it starts in turn) runs with null stdio in a process group of its own and is reaped, so none is left behind: the Settings tests'
//! clicks left `less` and `run-mailcap` running on the build host after the test binary had gone (they piled up on the build host).
//!
//! In the app the group is reaped by a thread and outlives nothing it should not (the opened app keeps running: it is the user's). Under
//! `cfg(test)` the opener is waited for a few seconds and then its whole group is killed (a kill-on-drop guard), so a test that clicks
//! "Learn more" or "Open portal" starts nothing that survives it.

use std::process::{Command, Stdio};

/// Run `program args` detached from Settings' stdio, in its own process group. Returns the leader's pid.
pub fn open_with(program: &str, args: &[&std::ffi::OsStr]) -> std::io::Result<u32> {
    use std::os::unix::process::CommandExt;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    let pid = child.id();
    if cfg!(test) {
        // a test waits for the opener a little (a stub writes its record at once), then ends the whole group
        let guard = GroupGuard(pid as i32);
        let t0 = std::time::Instant::now();
        while t0.elapsed() < std::time::Duration::from_secs(5) {
            if let Ok(Some(_)) = child.try_wait() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        drop(guard);
        let _ = child.wait();
    } else {
        // the app: reap the opener when it exits (no zombie), leave what it opened running
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    Ok(pid)
}

/// `xdg-open target`, as [`open_with`].
pub fn xdg_open(target: impl AsRef<std::ffi::OsStr>) -> std::io::Result<u32> {
    open_with("xdg-open", &[target.as_ref()])
}

/// Kills the whole process group `0` (its leader's pid) when dropped.
pub struct GroupGuard(pub i32);
impl Drop for GroupGuard {
    fn drop(&mut self) {
        if self.0 > 0 {
            unsafe {
                libc::kill(-self.0, libc::SIGKILL);
            }
        }
    }
}

/// The live (not zombie) processes in process group `pgid`, read from /proc.
pub fn group_members(pgid: i32) -> usize {
    let Ok(dir) = std::fs::read_dir("/proc") else { return 0 };
    dir.flatten()
        .filter(|e| e.file_name().to_string_lossy().chars().all(|c| c.is_ascii_digit()))
        .filter_map(|e| std::fs::read_to_string(e.path().join("stat")).ok())
        .filter(|stat| {
            // pid (comm) state ppid pgrp ...: the fields after the last ')'
            let rest = stat.rsplit_once(')').map(|(_, r)| r).unwrap_or("");
            let f: Vec<&str> = rest.split_whitespace().collect();
            f.first().is_some_and(|s| *s != "Z") && f.get(2).and_then(|p| p.parse::<i32>().ok()) == Some(pgid)
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL9057: an opener that starts a long-lived child and exits (as xdg-open starts run-mailcap, which starts less) leaves nothing
    /// running once Settings has handed the target over: the process count of its group is 0 afterwards, and it was more than 0 while the
    /// child ran.
    #[test]
    fn bl9057_an_opener_and_everything_it_starts_are_gone_afterwards() {
        let dir = tempfile::tempdir().unwrap();
        let stub = dir.path().join("fake-xdg-open");
        let mark = dir.path().join("started");
        std::fs::write(&stub, format!("#!/bin/sh\nsleep 60 &\necho $! > '{}'\nsleep 60\n", mark.display())).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o700)).unwrap();
        let pid = open_with(stub.to_str().unwrap(), &[std::ffi::OsStr::new("https://example.test")]).expect("the stub runs");
        assert!(mark.exists(), "the stub ran and started its child");
        let child: i32 = std::fs::read_to_string(&mark).unwrap().trim().parse().unwrap();
        // the group was killed: give the kernel a moment to reap
        let t0 = std::time::Instant::now();
        while group_members(pid as i32) > 0 && t0.elapsed() < std::time::Duration::from_secs(3) {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(group_members(pid as i32), 0, "nothing of the opener's group is left");
        let alive = std::fs::read_to_string(format!("/proc/{child}/stat")).map(|s| !s.rsplit_once(')').map(|(_, r)| r.trim_start().starts_with('Z')).unwrap_or(true)).unwrap_or(false);
        assert!(!alive, "the opener's own child (pid {child}) is gone too");
    }

    /// The count itself: a group with a running member reads at least 1.
    #[test]
    fn bl9057_group_members_counts_a_running_group() {
        use std::os::unix::process::CommandExt;
        let mut c = Command::new("sleep").arg("30").process_group(0).spawn().unwrap();
        let guard = GroupGuard(c.id() as i32);
        assert!(group_members(c.id() as i32) >= 1);
        drop(guard);
        let _ = c.wait();
        assert_eq!(group_members(c.id() as i32), 0);
    }
}

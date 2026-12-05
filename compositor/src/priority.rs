//! CG5: the compositor runs at a raised scheduling priority, so a busy desktop (an app compiling, a browser) does
//! not delay frames and pointer input. A nice value, not a real-time class: a compositor that ever spins at a
//! real-time priority could stall the whole machine.
//!
//! In order: setpriority (the package gives the binary cap_sys_nice), else rtkit over D-Bus (the desktop's priority
//! broker, the way PipeWire gets its priority), else the default priority. Programs the compositor starts are set
//! back to the default (`normal_for_child`).

/// The nice value asked for: well above apps (0), below the kernel's own threads.
pub const NICE: i32 = -10;

/// Raise the calling thread (call first in main, before any thread starts, so they all inherit it). Returns how.
pub fn raise() -> String {
    if sankasi_env::var("SANKASI_NO_PRIORITY").is_ok_and(|v| v == "1") {
        return "default priority (SANKASI_NO_PRIORITY=1)".into();
    }
    // Linux: PRIO_PROCESS with 0 is the calling thread
    let r = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, NICE) };
    if r == 0 && current() == NICE {
        return format!("nice {NICE} (setpriority)");
    }
    let err = std::io::Error::last_os_error();
    match rtkit(NICE) {
        Ok(()) if current() <= NICE => format!("nice {} (rtkit)", current()),
        Ok(()) => format!("nice {} (rtkit gave less)", current()),
        Err(e) => format!("default priority (setpriority: {err}; rtkit: {e})"),
    }
}

/// The calling thread's nice value.
pub fn current() -> i32 {
    unsafe {
        *libc::__errno_location() = 0;
        libc::getpriority(libc::PRIO_PROCESS, 0)
    }
}

/// Ask rtkit (org.freedesktop.RealtimeKit1 on the system bus) to set this thread's nice value.
fn rtkit(nice: i32) -> Result<(), String> {
    let tid = unsafe { libc::syscall(libc::SYS_gettid) } as u64;
    // its own thread and runtime: the compositor's loop has not started a runtime yet
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        rt.block_on(async move {
            let conn = zbus::Connection::system()
                .await
                .map_err(|e| e.to_string())?;
            conn.call_method(
                Some("org.freedesktop.RealtimeKit1"),
                "/org/freedesktop/RealtimeKit1",
                Some("org.freedesktop.RealtimeKit1"),
                "MakeThreadHighPriority",
                &(tid, nice),
            )
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
        })
    })
    .join()
    .map_err(|_| "rtkit thread panicked".to_string())?
}

/// Start `cmd` at the default priority: an app or panel the compositor launches must not inherit its raised one.
pub fn normal_for_child(cmd: &mut std::process::Command) {
    child_at(cmd, 0);
}

/// OOM score adjustment of an app the compositor starts. The compositor keeps its own (the user manager's default), so when memory
/// runs out the kernel's OOM killer (and earlyoom, which also goes by it) takes an app window first, never the compositor or the
/// session: the test machine froze twice in 22 Nov with 28 apps open. Raising one's own value needs no privilege.
pub const APP_OOM_SCORE_ADJ: &str = "500";

/// Start `cmd` at the default priority and as the preferred victim of the OOM killer: for apps (and the helper that starts an app).
pub fn app_for_child(cmd: &mut std::process::Command) {
    normal_for_child(cmd);
    use std::os::unix::process::CommandExt;
    unsafe {
        cmd.pre_exec(|| {
            // only open/write/close: allowed between fork and exec; a failure leaves the default score, never stops the app
            let fd = libc::open(
                c"/proc/self/oom_score_adj".as_ptr(),
                libc::O_WRONLY | libc::O_CLOEXEC,
            );
            if fd >= 0 {
                let v = APP_OOM_SCORE_ADJ.as_bytes();
                libc::write(fd, v.as_ptr().cast(), v.len());
                libc::close(fd);
            }
            Ok(())
        });
    }
}

fn child_at(cmd: &mut std::process::Command, nice: i32) {
    use std::os::unix::process::CommandExt;
    unsafe {
        cmd.pre_exec(move || {
            // from the compositor's -10 back to 0 lowers the priority, which is always allowed
            libc::setpriority(libc::PRIO_PROCESS, 0, nice);
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The child sets its own nice value before it runs (from a parent at 5 to 12: a lower priority, which needs no
    /// privilege, as the compositor's -10 to 0).
    #[test]
    fn a_child_sets_its_own_priority_before_it_runs() {
        std::thread::spawn(|| {
            // Read the parent's actual nice before setting the child's; without CAP_SYS_NICE
            // we can only lower priority (raise nice), so pick a target above whatever we are.
            let parent_nice = current();
            let child_nice = parent_nice + 7;
            let mut cmd = std::process::Command::new("sh");
            cmd.args(["-c", "cut -d' ' -f19 /proc/self/stat"]);
            child_at(&mut cmd, child_nice);
            let out = cmd.output().unwrap();
            let got: i32 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap();
            assert_eq!(got, child_nice, "child nice should be {} (parent {})", child_nice, parent_nice);
        })
        .join()
        .unwrap();
    }

    /// An app the compositor starts is more killable than the compositor (its own score stays where it was).
    #[test]
    fn an_app_child_starts_with_a_raised_oom_score() {
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "cat /proc/self/oom_score_adj"]);
        app_for_child(&mut cmd);
        let out = cmd.output().unwrap();
        let got: i32 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap();
        let mine: i32 = std::fs::read_to_string("/proc/self/oom_score_adj")
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert_eq!(got, 500.max(mine));
    }
}

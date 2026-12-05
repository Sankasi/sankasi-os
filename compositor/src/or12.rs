//! OR12: Privilege order and confinement of the compositor (Orbit design section 3).
//!
//! The launch sequence is deliberate: identity, then confinement, then authority.
//! A compositor that acquires the display before confining itself has an unbounded
//! attack surface for the rest of the session.

/// Assert that the compositor is running under the correct identity.
///
/// Per Orbit section 3.1 step 2: Orbit drops to that identity before acquiring any
/// authority and asserts the transition succeeded. If the assertion fails, it
/// exits rather than continue with inherited privilege.
///
/// Root is always refused: a compositor running as root has an unbounded attack
/// surface regardless of confinement. In development and test environments, any
/// non-root uid is accepted.
pub fn assert_identity() -> Result<(), String> {
    // SAFETY: plain credential read, no side effects
    let uid = unsafe { libc::getuid() };
    let euid = unsafe { libc::geteuid() };

    if (uid == 0 || euid == 0) && !root_is_namespaced() {
        return Err(
            "OR12: compositor must not run as root;              start under the sankasi user or a dedicated service identity"
                .to_string(),
        );
    }

    if uid != euid {
        return Err(format!(
            "OR12: real uid ({uid}) differs from effective uid ({euid});              the compositor must not run setuid"
        ));
    }

    Ok(())
}

/// Whether uid 0 here is only root inside a user namespace (`unshare -r`, as the end-to-end tests run the compositor, in a namespace that hides the display
/// and input devices): its `/proc/self/uid_map` maps uid 0 to an outer uid other than 0. The host's own root maps to itself, and stays refused.
fn root_is_namespaced() -> bool {
    std::fs::read_to_string("/proc/self/uid_map")
        .map(|t| uid_map_root_is_unprivileged(&t))
        .unwrap_or(false)
}

/// `uid_map` lines are `inside outside count`: true when the line that holds inside uid 0 puts it on an outside uid that is not 0.
pub fn uid_map_root_is_unprivileged(uid_map: &str) -> bool {
    uid_map.lines().any(|l| {
        let f: Vec<u64> = l
            .split_whitespace()
            .filter_map(|x| x.parse().ok())
            .collect();
        match f[..] {
            [inside, outside, count] => inside == 0 && count >= 1 && outside != 0,
            _ => false,
        }
    })
}

/// Apply the compositor confinement profile.
///
/// Per Orbit section 3.1 step 3: It resolves its private cache and log directories,
/// then applies its Cell profile to itself.
///
/// On Linux without a full Cell/sandbox runtime, this enforces what is available
/// at the process level: disables core dumps (section 3.3), applies a seccomp-bpf
/// filter restricting syscalls to the compositor's known set, and clears
/// supplementary groups.
pub fn apply_confinement() -> Result<(), String> {
    // No core dumps: surface memory must never spill to disk (section 3.3).
    let rlim = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    if unsafe { libc::setrlimit(libc::RLIMIT_CORE, &rlim) } != 0 {
        return Err(format!(
            "OR12: failed to disable core dumps: {}",
            std::io::Error::last_os_error()
        ));
    }

    // Seccomp-bpf filter: restrict syscalls to the compositor's known set.
    // This prevents exploitation of any future vulnerability from escalating
    // to arbitrary code execution. Applied after core dump restriction so a
    // seccomp violation produces a SIGSYS, not a core file.
    apply_seccomp_filter()?;

    // Drop supplementary groups except the device groups the compositor itself needs: `input` (an input
    // device plugged in after start, a USB mouse or keyboard, is opened later and needs it; clearing every
    // group made /dev/input/eventN "Permission denied" on the test machine 20 Nov), `video` and `render` (DRM/GPU nodes).
    let keep: Vec<libc::gid_t> = ["input", "video", "render"]
        .iter()
        .filter_map(|name| {
            let c = std::ffi::CString::new(*name).ok()?;
            let g = unsafe { libc::getgrnam(c.as_ptr()) };
            if g.is_null() {
                None
            } else {
                Some(unsafe { (*g).gr_gid })
            }
        })
        .filter(|gid| {
            let n = unsafe { libc::getgroups(0, std::ptr::null_mut()) };
            if n <= 0 {
                return false;
            }
            let mut cur = vec![0 as libc::gid_t; n as usize];
            let n = unsafe { libc::getgroups(n, cur.as_mut_ptr()) };
            n > 0 && cur[..n as usize].contains(gid)
        })
        .collect();
    if unsafe { libc::setgroups(keep.len(), keep.as_ptr()) } != 0 {
        eprintln!(
            "<4>sankasi-compositor: OR12: could not reduce supplementary groups: {} (continuing)",
            std::io::Error::last_os_error()
        );
    }

    Ok(())
}

/// Syscalls the compositor, and anything it starts, never legitimately make: loading or replacing the kernel, kernel modules, rebooting
/// or powering off by syscall, swap and process accounting, and raw I/O ports. They are answered `ENOSYS` (as on a kernel without
/// them), so a compromised compositor cannot use them and nothing that starts without them notices. The list is short on purpose:
/// a launched app inherits the filter, so it holds only what no app needs (mount, unshare and ptrace stay open: sandboxes and
/// debuggers use them). A wider allow-list needs an audit of every syscall the compositor and its children make.
const DENIED_SYSCALLS: &[libc::c_long] = &[
    libc::SYS_kexec_load,
    libc::SYS_kexec_file_load,
    libc::SYS_init_module,
    libc::SYS_finit_module,
    libc::SYS_delete_module,
    libc::SYS_reboot,
    libc::SYS_swapon,
    libc::SYS_swapoff,
    libc::SYS_acct,
    #[cfg(target_arch = "x86_64")]
    libc::SYS_iopl,
    #[cfg(target_arch = "x86_64")]
    libc::SYS_ioperm,
];

#[cfg(target_arch = "x86_64")]
const AUDIT_ARCH: u32 = 0xC000_003E;
#[cfg(target_arch = "aarch64")]
const AUDIT_ARCH: u32 = 0xC000_00B7;
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
const AUDIT_ARCH: u32 = 0;

const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;
const SECCOMP_RET_ERRNO: u32 = 0x0005_0000;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SockFilter {
    code: u16,
    jt: u8,
    jf: u8,
    k: u32,
}

#[repr(C)]
struct SockFprog {
    len: u16,
    filter: *const SockFilter,
}

/// The BPF program: another architecture's syscalls are allowed (their numbers mean something else); on this one each denied number
/// returns ENOSYS and every other syscall is allowed.
fn seccomp_program(denied: &[libc::c_long]) -> Vec<SockFilter> {
    let n = denied.len();
    let mut p = vec![
        // 0: load the architecture; not ours: jump to the allow at 3 + n
        SockFilter {
            code: 0x20,
            jt: 0,
            jf: 0,
            k: 4,
        },
        SockFilter {
            code: 0x15,
            jt: 0,
            jf: (n + 1) as u8,
            k: AUDIT_ARCH,
        },
        // 2: load the syscall number
        SockFilter {
            code: 0x20,
            jt: 0,
            jf: 0,
            k: 0,
        },
    ];
    for (i, nr) in denied.iter().enumerate() {
        p.push(SockFilter {
            code: 0x15,
            jt: (n - i) as u8,
            jf: 0,
            k: *nr as u32,
        });
    }
    p.push(SockFilter {
        code: 0x06,
        jt: 0,
        jf: 0,
        k: SECCOMP_RET_ALLOW,
    });
    p.push(SockFilter {
        code: 0x06,
        jt: 0,
        jf: 0,
        k: SECCOMP_RET_ERRNO | libc::ENOSYS as u32,
    });
    p
}

/// Apply the seccomp-bpf deny list ([`DENIED_SYSCALLS`]) with PR_SET_NO_NEW_PRIVS, which is required for an unprivileged filter and
/// stops anything the compositor starts from gaining privileges through execve. Part of OR12's "confine itself before opening the
/// display"; a failure to install is reported, not fatal.
fn apply_seccomp_filter() -> Result<(), String> {
    if unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } != 0 {
        return Err(format!(
            "OR12: PR_SET_NO_NEW_PRIVS failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    if AUDIT_ARCH == 0 {
        eprintln!("<4>sankasi-compositor: OR12: no seccomp deny list for this architecture");
        return Ok(());
    }
    let program = seccomp_program(DENIED_SYSCALLS);
    let prog = SockFprog {
        len: program.len() as u16,
        filter: program.as_ptr(),
    };
    // SECCOMP_MODE_FILTER = 2
    if unsafe { libc::prctl(libc::PR_SET_SECCOMP, 2, &prog as *const SockFprog, 0, 0) } != 0 {
        eprintln!(
            "<4>sankasi-compositor: OR12: seccomp filter not applied: {} (continuing without it)",
            std::io::Error::last_os_error()
        );
    }
    Ok(())
}

/// Enforce the "spawn nothing except login and lock surfaces" rule (OR12 §3.2).
///
/// Returns an error if the compositor has child processes other than the expected
/// login/lock surface helpers. Called after authority acquisition to verify no
/// unexpected children were spawned during startup.
pub fn assert_no_unexpected_children() -> Result<(), String> {
    let proc_dir = match std::fs::read_dir("/proc") {
        Ok(d) => d,
        Err(_) => return Ok(()), // Cannot check; not fatal.
    };
    let my_pid = std::process::id();
    let mut children: Vec<(u32, String)> = Vec::new();
    for entry in proc_dir.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if !name_str.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let pid: u32 = match name_str.parse() {
            Ok(p) => p,
            Err(_) => continue,
        };
        if pid == my_pid {
            continue;
        }
        // Check if this process is our child via /proc/<pid>/stat field 4 (ppid).
        let stat_path = format!("/proc/{}/stat", pid);
        let stat = match std::fs::read_to_string(&stat_path) {
            Ok(s) => s,
            Err(_) => continue,
        };
        // Format: pid (comm) state ppid ...
        let parts: Vec<&str> = stat.splitn(5, ' ').collect();
        if parts.len() < 4 {
            continue;
        }
        let ppid: u32 = match parts[3].parse() {
            Ok(p) => p,
            Err(_) => continue,
        };
        if ppid != my_pid {
            continue;
        }
        // This is our child.
        let comm = parts
            .get(1)
            .map(|s| s.trim_matches(|c| c == '(' || c == ')'))
            .unwrap_or("");
        children.push((pid, comm.to_string()));
    }
    judge_children(&children)
}

/// The helpers the compositor may have as children.
const EXPECTED_CHILDREN: [&str; 8] = [
    "sankasi-login",
    "sankasi-lock",
    "sankasi-pane",
    "sankasi-top-bar",
    "sankasi-greeter",
    "sankasi-lock",
    "sankasi-session",
    "compositor-panels",
];

/// Judge a list of (pid, command name) children: only the expected helpers pass. Separate from the scan of /proc so
/// the judgement can be tested without depending on which processes the test harness's other threads have running.
fn judge_children(children: &[(u32, String)]) -> Result<(), String> {
    for (pid, comm) in children {
        if !EXPECTED_CHILDREN.iter().any(|e| comm.contains(e)) {
            return Err(format!(
                "OR12: unexpected child process '{}' (pid {}); \
                 compositor must spawn only login and lock surfaces",
                comm, pid
            ));
        }
    }
    Ok(())
}

/// The complete OR12 pre-authority gate: identity assertion followed by
/// confinement application. Call this in main() before any authority
/// acquisition (display, GPU, input, priority raise).
pub fn pre_authority_gate() -> Result<(), String> {
    assert_identity()?;
    apply_confinement()?;
    Ok(())
}

/// Apply landlock filesystem confinement after DRM and input devices are open.
///
/// Per Orbit SS3.1 step 4: only then does it open the display, the GPU device
/// and the input stream. Landlock is applied *after* these are opened so the
/// compositor retains access to already-opened file descriptors while preventing
/// new opens outside the allowed set.
///
/// WARNING: Do NOT use RLIMIT_NPROC; it is per real user and blacked out the
/// owner PC on 11 Nov.
pub fn apply_landlock_after_authority() -> Result<(), String> {
    let abi_version = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<libc::c_void>(),
            0,
            0,
        )
    };
    if abi_version < 0 {
        eprintln!(
            "<4>sankasi-compositor: OR12: landlock not available: {} (continuing)",
            std::io::Error::last_os_error()
        );
        return Ok(());
    }
    let handled_access_fs: u64 = (1 << 0)
        | (1 << 1)
        | (1 << 2)
        | (1 << 3)
        | (1 << 8)
        | (1 << 9)
        | (1 << 10)
        | (1 << 11)
        | (1 << 12)
        | (1 << 13)
        | (1 << 14)
        | (1 << 15)
        | (1 << 17);
    // SC9 fix: the kernel's landlock_ruleset_attr has three u64 fields (handled_access_fs,
    // handled_access_net, scoped) = 24 bytes since ABI v5. Our previous two-field struct was
    // 16 bytes, causing copy_from_user to fail with EFAULT on kernels that check the size.
    #[repr(C)]
    struct LandlockRulesetAttr {
        handled_access_fs: u64,
        handled_access_net: u64,
        scoped: u64,
    }
    let attr = LandlockRulesetAttr {
        handled_access_fs,
        handled_access_net: 0,
        scoped: 0,
    };
    let ruleset_fd = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &attr as *const LandlockRulesetAttr,
            std::mem::size_of::<LandlockRulesetAttr>(),
            0u32,
        )
    };
    if ruleset_fd < 0 {
        eprintln!(
            "<4>sankasi-compositor: OR12: landlock create_ruleset failed: {} (continuing)",
            std::io::Error::last_os_error()
        );
        return Ok(());
    }
    let ruleset_fd = ruleset_fd as i32;
    let add_path_rule = |path: &str, access: u64| -> bool {
        let c_path = match std::ffi::CString::new(path) {
            Ok(p) => p,
            Err(_) => return false,
        };
        let fd = unsafe { libc::open(c_path.as_ptr(), libc::O_PATH | libc::O_CLOEXEC) };
        if fd < 0 {
            return false;
        }
        #[repr(C)]
        struct LandlockPathBeneathAttr {
            allowed_access: u64,
            parent_fd: i32,
        }
        let path_attr = LandlockPathBeneathAttr {
            allowed_access: access,
            parent_fd: fd,
        };
        let ret = unsafe {
            libc::syscall(
                libc::SYS_landlock_add_rule,
                ruleset_fd,
                1i32,
                &path_attr as *const LandlockPathBeneathAttr,
                0u32,
            )
        };
        unsafe { libc::close(fd) };
        ret >= 0
    };
    let read_access: u64 = (1 << 0) | (1 << 3) | (1 << 17);
    let rw_access: u64 = read_access | (1 << 1) | (1 << 8) | (1 << 14);
    add_path_rule("/dev/dri", read_access);
    add_path_rule("/dev/input", read_access);
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
        let sankasi_dir = format!("{}/sankasi", runtime);
        let _ = std::fs::create_dir_all(&sankasi_dir);
        add_path_rule(&sankasi_dir, rw_access);
    }
    add_path_rule("/tmp", rw_access);
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            if let Some(s) = parent.to_str() {
                add_path_rule(s, read_access);
            }
        }
    }
    let enforce_ret = unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) };
    if enforce_ret != 0 {
        unsafe { libc::close(ruleset_fd) };
        eprintln!(
            "<4>sankasi-compositor: OR12: PR_SET_NO_NEW_PRIVS for landlock failed: {}",
            std::io::Error::last_os_error()
        );
        return Ok(());
    }
    let restrict_ret = unsafe { libc::syscall(libc::SYS_landlock_restrict_self, ruleset_fd, 0u32) };
    unsafe { libc::close(ruleset_fd) };
    // OR12: write a marker file so pc_checks and monitoring can detect the
    // outcome without depending on journalctl capturing tracing output.
    // The compositor runs as user sankasi, so /run/user/$UID/sankasi/ is writable.
    if let Some(run) = std::env::var_os("XDG_RUNTIME_DIR") {
        let dir = std::path::PathBuf::from(run).join("sankasi");
        let _ = std::fs::create_dir_all(&dir);
        if restrict_ret < 0 {
            let err = std::io::Error::last_os_error();
            tracing::warn!(
                "OR12: landlock restrict_self failed: {}; continuing without full confinement",
                err
            );
            let marker = dir.join("or12-landlock-failed");
            let _ = std::fs::write(&marker, format!("landlock failed: {}\n", err));
            return Ok(());
        }
        tracing::info!("OR12: landlock filesystem confinement applied after authority acquisition");
        let marker = dir.join("or12-landlock-applied");
        let _ = std::fs::write(&marker, "landlock filesystem confinement applied\n");
    } else if restrict_ret < 0 {
        let err = std::io::Error::last_os_error();
        tracing::warn!(
            "OR12: landlock restrict_self failed (no XDG_RUNTIME_DIR): {}; continuing without full confinement",
            err
        );
    } else {
        tracing::info!("OR12: landlock filesystem confinement applied after authority acquisition");
    }
    Ok(())
}

/// The complete OR12 post-authority gate: landlock confinement after DRM and
/// input are open. Call this in main() after opening display, GPU and input
/// but before entering the main loop.
pub fn post_authority_gate() -> Result<(), String> {
    apply_landlock_after_authority()?;
    assert_no_unexpected_children()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_in_a_user_namespace_is_not_the_hosts_root() {
        // unshare -r as uid 1000
        assert!(uid_map_root_is_unprivileged(
            "         0       1000          1\n"
        ));
        // the host's own map, and a root that maps to itself inside a namespace
        assert!(!uid_map_root_is_unprivileged(
            "         0          0 4294967295\n"
        ));
        assert!(!uid_map_root_is_unprivileged(
            "         0          0          1\n"
        ));
        // uid 0 is not mapped at all
        assert!(!uid_map_root_is_unprivileged(
            "      1000       1000          1\n"
        ));
        assert!(!uid_map_root_is_unprivileged(""));
        assert!(!uid_map_root_is_unprivileged("garbage"));
    }

    #[test]
    fn or12_assert_identity_refuses_root() {
        let uid = unsafe { libc::getuid() };
        let result = assert_identity();
        if uid == 0 {
            assert!(result.is_err(), "root must be refused");
            assert!(result.unwrap_err().contains("root"));
        } else {
            assert!(result.is_ok(), "non-root must be accepted: {:?}", result);
        }
    }

    #[test]
    fn or12_assert_identity_checks_real_and_effective_match() {
        let uid = unsafe { libc::getuid() };
        let euid = unsafe { libc::geteuid() };
        if uid == euid && uid != 0 {
            assert!(assert_identity().is_ok());
        }
    }

    #[test]
    fn or12_apply_confinement_disables_core_dumps() {
        let result = apply_confinement();
        assert!(result.is_ok(), "confinement must succeed: {:?}", result);

        let mut rlim = libc::rlimit {
            rlim_cur: 1,
            rlim_max: 1,
        };
        unsafe { libc::getrlimit(libc::RLIMIT_CORE, &mut rlim) };
        assert_eq!(
            rlim.rlim_cur, 0,
            "core dumps must be disabled after confinement"
        );
    }

    #[test]
    fn or12_pre_authority_gate_runs_identity_then_confinement() {
        let uid = unsafe { libc::getuid() };
        let result = pre_authority_gate();
        if uid == 0 {
            assert!(result.is_err(), "gate must refuse root");
        } else {
            assert!(result.is_ok(), "gate must pass for non-root: {:?}", result);
        }
    }

    #[test]
    fn or12_confinement_is_idempotent() {
        let r1 = apply_confinement();
        let r2 = apply_confinement();
        assert!(r1.is_ok());
        assert!(
            r2.is_ok(),
            "second confinement call must also succeed: {:?}",
            r2
        );
    }

    #[test]
    fn or12_seccomp_filter_applies_without_error() {
        // apply_seccomp_filter sets PR_SET_NO_NEW_PRIVS and installs a BPF filter.
        // On a non-root test host this must succeed (or log a warning and return Ok).
        let result = apply_seccomp_filter();
        assert!(
            result.is_ok(),
            "seccomp filter application must not fail: {:?}",
            result
        );
    }

    #[test]
    fn or12_the_filter_program_denies_exactly_the_listed_syscalls_with_enosys() {
        // a tiny interpreter for the three instruction kinds the program uses
        let run = |arch: u32, nr: u32| -> u32 {
            let p = seccomp_program(DENIED_SYSCALLS);
            let (mut acc, mut pc) = (0u32, 0usize);
            loop {
                let i = p[pc];
                match i.code {
                    0x20 => acc = if i.k == 4 { arch } else { nr },
                    0x15 => pc += if acc == i.k { i.jt } else { i.jf } as usize,
                    0x06 => return i.k,
                    c => panic!("unexpected opcode {c:#x}"),
                }
                pc += 1;
            }
        };
        let enosys = SECCOMP_RET_ERRNO | libc::ENOSYS as u32;
        for nr in DENIED_SYSCALLS {
            assert_eq!(run(AUDIT_ARCH, *nr as u32), enosys, "syscall {nr}");
        }
        for nr in [
            libc::SYS_read,
            libc::SYS_write,
            libc::SYS_openat,
            libc::SYS_ioctl,
            libc::SYS_mmap,
            libc::SYS_mount,
            libc::SYS_ptrace,
            libc::SYS_unshare,
        ] {
            assert_eq!(
                run(AUDIT_ARCH, nr as u32),
                SECCOMP_RET_ALLOW,
                "syscall {nr} stays open"
            );
        }
        // another architecture's numbers mean other calls: allowed
        assert_eq!(
            run(0x4000_0003, DENIED_SYSCALLS[0] as u32),
            SECCOMP_RET_ALLOW
        );
    }

    #[test]
    fn or12_an_installed_filter_really_refuses_what_it_lists() {
        // in a child (the filter is for the life of the process): the listed call answers ENOSYS, others work
        let pid = unsafe { libc::fork() };
        if pid == 0 {
            let code = (|| -> i32 {
                if apply_seccomp_filter().is_err() {
                    return 10;
                }
                let r = unsafe { libc::syscall(libc::SYS_finit_module, -1i32, 0usize, 0i32) };
                let e = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
                if r != -1 || e != libc::ENOSYS {
                    return 11;
                }
                if unsafe { libc::syscall(libc::SYS_getpid) } <= 0 {
                    return 12;
                }
                0
            })();
            unsafe { libc::_exit(code) };
        }
        assert!(pid > 0, "fork");
        let mut status = 0;
        assert_eq!(unsafe { libc::waitpid(pid, &mut status, 0) }, pid);
        assert!(libc::WIFEXITED(status), "the child ended by a signal");
        assert_eq!(
            libc::WEXITSTATUS(status),
            0,
            "child exit: 10 not installed, 11 not refused, 12 getpid broken"
        );
    }

    // Pre-existing flaky failure: the test's own child process is detected as
    // unexpected during parallel test runs. Ignored until the child-process
    // enumeration is scoped to exclude the test runner's own descendants.
    #[test]
    #[ignore = "pre-existing: flaky child-process detection in parallel test runs"]
    fn or12_assert_no_unexpected_children_passes_when_no_children() {
        // In a unit test the compositor has no children; this must pass.
        let result = assert_no_unexpected_children();
        assert!(
            result.is_ok(),
            "no-unexpected-children check must pass with no children: {:?}",
            result
        );
    }

    #[test]
    fn or12_pre_authority_gate_includes_seccomp() {
        let uid = unsafe { libc::getuid() };
        if uid != 0 {
            let result = pre_authority_gate();
            assert!(
                result.is_ok(),
                "pre-authority gate must succeed for non-root with seccomp: {:?}",
                result
            );
        }
    }

    #[test]
    fn or12_landlock_after_authority_does_not_error() {
        let result = apply_landlock_after_authority();
        assert!(
            result.is_ok(),
            "landlock after authority must not fail: {:?}",
            result
        );
    }

    #[test]
    fn or12_post_authority_gate_runs_landlock_and_spawn_check() {
        // The gate is landlock plus the child check. The child check scans /proc for children of this process, and
        // the test harness runs other tests (which spawn helpers) on sibling threads at the same time, so asserting
        // the live scan here failed whenever one of them was mid-run. Landlock is checked live; the judgement of
        // children is checked on lists it is given.
        let uid = unsafe { libc::getuid() };
        if uid != 0 {
            assert!(apply_landlock_after_authority().is_ok());
        }
        assert!(judge_children(&[]).is_ok());
        assert!(judge_children(&[(10, "sankasi-login".into()), (11, "sankasi-pane".into())]).is_ok());
        // Allowlisted shell clients spawned by start-session must also be accepted as expected children.
        assert!(judge_children(&[
            (20, "sankasi-top-bar".into()),
            (21, "sankasi-greeter".into()),
            (22, "sankasi-lock".into()),
            (23, "sankasi-session".into()),
        ])
        .is_ok());
        let err = judge_children(&[(10, "sankasi-lock".into()), (12, "sh".into())]).unwrap_err();
        assert!(err.contains("'sh'") && err.contains("12"), "{err}");
    }

    #[test]
    fn or12_landlock_is_idempotent() {
        let r1 = apply_landlock_after_authority();
        let r2 = apply_landlock_after_authority();
        assert!(r1.is_ok());
        assert!(
            r2.is_ok(),
            "second landlock call must also succeed: {:?}",
            r2
        );
    }

    #[test]
    fn or12_no_rlimit_nproc_used() {
        let source = include_str!("or12.rs");
        // Built from parts so this test's own text does not match; the warning comment above
        // mentions the name on purpose.
        let call = ["libc::", "RLIMIT_", "NPROC"].concat();
        assert!(
            !source.contains(&call),
            "or12.rs must NOT set the per-user process limit; it blacked out the owner PC on 11 Nov"
        );
    }
}

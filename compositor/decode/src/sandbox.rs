//! What the helper may do once it has started: read its stdin, write its stdout and stderr, allocate memory, exit.
//! Entered first thing in `main`, before any input is read:
//! 1. every inherited descriptor but 0, 1 and 2 is closed (the compositor holds the DRM device and input devices);
//! 2. no new privileges, ever (no setuid, no file capabilities);
//! 3. landlock: every file system access is handled and none is allowed, so no path opens, not even for reading;
//!    TCP and, where the kernel has it, signals and abstract sockets outside the process are refused too;
//! 4. limits: 2 GiB of address space, no file writes, no new processes, no core dumps, three descriptors;
//! 5. seccomp: only the system calls decoding needs; any other one fails with EPERM, a foreign ABI kills the process.
//!
//! A kernel without landlock (before 5.13) still gets 1, 2, 4 and 5; the self-test reports what was in force.

#[derive(Debug, Clone, Copy, Default)]
pub struct Report {
    pub fds_closed: bool,
    pub no_new_privs: bool,
    /// The landlock ABI in force, 0 when the kernel has none.
    pub landlock: i64,
    pub rlimits: bool,
    pub seccomp: bool,
}

/// How much a jailed process may use.
#[derive(Debug, Clone, Copy)]
pub struct Bounds {
    /// address space, bytes
    pub memory: u64,
    /// CPU seconds, 0 for no limit of its own
    pub cpu_secs: u64,
}

impl Default for Bounds {
    fn default() -> Self {
        Bounds {
            memory: 2 << 30,
            cpu_secs: 0,
        }
    }
}

pub fn enter() -> Report {
    enter_with(Bounds::default())
}

/// S10: the same jail with other bounds (platform/parser-jail).
pub fn enter_with(bounds: Bounds) -> Report {
    let mut r = Report {
        fds_closed: close_inherited(),
        ..Report::default()
    };
    // SAFETY: plain prctl calls with constant arguments
    r.no_new_privs = unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } == 0;
    r.landlock = landlock();
    r.rlimits = limits(bounds);
    r.seccomp = r.no_new_privs && seccomp();
    r
}

fn close_inherited() -> bool {
    // SAFETY: closes descriptors this process does not use; 0, 1 and 2 stay
    unsafe {
        if libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, 0u32) == 0 {
            return true;
        }
        for fd in 3..4096 {
            libc::close(fd);
        }
    }
    true
}

fn limits(bounds: Bounds) -> bool {
    let set = |res, v: u64| {
        let l = libc::rlimit {
            rlim_cur: v as libc::rlim_t,
            rlim_max: v as libc::rlim_t,
        };
        // SAFETY: setrlimit with a valid struct
        unsafe { libc::setrlimit(res, &l) == 0 }
    };
    let mut ok = set(libc::RLIMIT_AS, bounds.memory);
    if bounds.cpu_secs > 0 {
        ok &= set(libc::RLIMIT_CPU, bounds.cpu_secs);
    }
    ok &= set(libc::RLIMIT_FSIZE, 0);
    ok &= set(libc::RLIMIT_NPROC, 0);
    ok &= set(libc::RLIMIT_CORE, 0);
    ok &= set(libc::RLIMIT_MEMLOCK, 0);
    ok &= set(libc::RLIMIT_NOFILE, 3);
    ok
}

#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
    handled_access_net: u64,
    scoped: u64,
}

const LANDLOCK_CREATE_RULESET_VERSION: u32 = 1;

fn landlock() -> i64 {
    // SAFETY: landlock syscalls with a valid attribute struct of the size the ABI expects
    unsafe {
        let abi = libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<RulesetAttr>(),
            0usize,
            LANDLOCK_CREATE_RULESET_VERSION,
        );
        if abi < 1 {
            return 0;
        }
        // file system rights by ABI: v1 the first 13, v2 REFER, v3 TRUNCATE, v5 IOCTL_DEV
        let fs_bits = match abi {
            1 => 13,
            2 => 14,
            3 | 4 => 15,
            _ => 16,
        };
        let attr = RulesetAttr {
            handled_access_fs: (1u64 << fs_bits) - 1,
            // v4: TCP bind and connect
            handled_access_net: if abi >= 4 { 3 } else { 0 },
            // v6: abstract unix sockets and signals outside the process
            scoped: if abi >= 6 { 3 } else { 0 },
        };
        let size = match abi {
            1..=3 => 8,
            4 | 5 => 16,
            _ => 24,
        };
        let fd = libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &attr as *const RulesetAttr,
            size as usize,
            0u32,
        );
        if fd < 0 {
            return 0;
        }
        let ok = libc::syscall(libc::SYS_landlock_restrict_self, fd as i32, 0u32) == 0;
        libc::close(fd as i32);
        if ok {
            abi
        } else {
            0
        }
    }
}

#[cfg(target_arch = "x86_64")]
const AUDIT_ARCH: u32 = 0xC000_003E;
#[cfg(target_arch = "aarch64")]
const AUDIT_ARCH: u32 = 0xC000_00B7;

/// The system calls decoding needs: the pipe, memory, signals the runtime uses, time, randomness, exit.
fn allowed() -> Vec<libc::c_long> {
    let mut v = vec![
        libc::SYS_read,
        libc::SYS_write,
        libc::SYS_close,
        libc::SYS_mmap,
        libc::SYS_munmap,
        libc::SYS_mremap,
        libc::SYS_mprotect,
        libc::SYS_brk,
        libc::SYS_madvise,
        libc::SYS_rt_sigreturn,
        libc::SYS_rt_sigprocmask,
        libc::SYS_rt_sigaction,
        libc::SYS_sigaltstack,
        libc::SYS_futex,
        libc::SYS_getrandom,
        libc::SYS_clock_gettime,
        libc::SYS_clock_nanosleep,
        libc::SYS_nanosleep,
        libc::SYS_sched_yield,
        libc::SYS_sched_getaffinity,
        libc::SYS_newfstatat,
        libc::SYS_fstat,
        libc::SYS_statx,
        libc::SYS_lseek,
        libc::SYS_ppoll,
        libc::SYS_getpid,
        libc::SYS_gettid,
        // abort() raises SIGABRT on itself
        libc::SYS_tgkill,
        libc::SYS_exit,
        libc::SYS_exit_group,
    ];
    #[cfg(target_arch = "x86_64")]
    v.push(libc::SYS_poll);
    v
}

fn seccomp() -> bool {
    const LD_W_ABS: u16 = 0x20;
    const JEQ_K: u16 = 0x15;
    const RET_K: u16 = 0x06;
    let stmt = |code, k| libc::sock_filter {
        code,
        jt: 0,
        jf: 0,
        k,
    };
    let mut f = vec![
        // seccomp_data.arch
        stmt(LD_W_ABS, 4),
        libc::sock_filter {
            code: JEQ_K,
            jt: 1,
            jf: 0,
            k: AUDIT_ARCH,
        },
        stmt(RET_K, libc::SECCOMP_RET_KILL_PROCESS),
        // seccomp_data.nr
        stmt(LD_W_ABS, 0),
    ];
    for nr in allowed() {
        f.push(libc::sock_filter {
            code: JEQ_K,
            jt: 0,
            jf: 1,
            k: nr as u32,
        });
        f.push(stmt(RET_K, libc::SECCOMP_RET_ALLOW));
    }
    f.push(stmt(
        RET_K,
        libc::SECCOMP_RET_ERRNO | (libc::EPERM as u32 & libc::SECCOMP_RET_DATA),
    ));
    let prog = libc::sock_fprog {
        len: f.len() as u16,
        filter: f.as_mut_ptr(),
    };
    // SAFETY: a valid filter program; no_new_privs is already set
    unsafe {
        libc::prctl(
            libc::PR_SET_SECCOMP,
            libc::SECCOMP_MODE_FILTER as libc::c_ulong,
            &prog as *const libc::sock_fprog,
        ) == 0
    }
}

/// [`crate::Op::Selftest`]: try what the sandbox forbids, from inside it. Each is "denied" or "allowed".
pub fn selftest(r: &Report) -> String {
    let word = |ok: bool| if ok { "allowed" } else { "denied" };
    // SAFETY: plain libc calls; a successful fork's child exits at once
    let (open, socket, fork) = unsafe {
        let path = c"/etc/hostname";
        let fd = libc::open(path.as_ptr(), libc::O_RDONLY);
        if fd >= 0 {
            libc::close(fd);
        }
        let s = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
        if s >= 0 {
            libc::close(s);
        }
        let pid = libc::fork();
        if pid == 0 {
            libc::_exit(0);
        }
        (fd >= 0, s >= 0, pid > 0)
    };
    format!(
        "open={} socket={} fork={} landlock={} seccomp={} no_new_privs={} fds_closed={} rlimits={}",
        word(open),
        word(socket),
        word(fork),
        r.landlock,
        r.seccomp,
        r.no_new_privs,
        r.fds_closed,
        r.rlimits
    )
}

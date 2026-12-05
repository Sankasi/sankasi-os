//! Process confinement for index workers: a forked helper with a memory cap, CPU limit, no file writes, no
//! network, no exec (a seccomp filter) and a hard timeout. The same profile as the Files preview sandbox
//! (apps/files/src/sandbox.rs); kept here so the index crate has no dependency on the app.
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Timeout,
    TooLarge,
    Crashed(String),
    Spawn(String),
}

#[derive(Clone, Debug)]
pub struct Limits {
    pub memory_bytes: u64,
    pub timeout_ms: u64,
    pub max_output: usize,
    /// Allow `execve` (only for optional external tools such as OCR); everything else stays denied.
    pub allow_exec: bool,
}

/// Pid of the most recent helper started by this thread (tests check it is gone).
thread_local! {
    pub static LAST_PID: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

// ---- confinement ---------------------------------------------------------------------------------

const AUDIT_ARCH: u32 = if cfg!(target_arch = "x86_64") { 0xC000_003E } else { 0xC000_00B7 };

fn denied_syscalls(allow_exec: bool) -> Vec<i64> {
    let mut v = vec![
        libc::SYS_socket, libc::SYS_connect, libc::SYS_bind, libc::SYS_listen, libc::SYS_accept, libc::SYS_accept4,
        libc::SYS_sendto, libc::SYS_recvfrom, libc::SYS_sendmsg, libc::SYS_recvmsg, libc::SYS_sendmmsg, libc::SYS_recvmmsg,
        libc::SYS_socketpair, libc::SYS_ptrace, libc::SYS_mount, libc::SYS_umount2,
    ];
    if !allow_exec {
        v.extend([libc::SYS_execve, libc::SYS_execveat]);
    }
    v.sort_unstable();
    v
}

/// Install a seccomp filter that refuses network, exec, ptrace and mount syscalls with EPERM.
fn deny_dangerous_syscalls(allow_exec: bool) -> bool {
    const LD_W_ABS: u16 = 0x20; // BPF_LD | BPF_W | BPF_ABS
    const JEQ_K: u16 = 0x15; // BPF_JMP | BPF_JEQ | BPF_K
    const RET_K: u16 = 0x06; // BPF_RET | BPF_K
    let f = |code: u16, jt: u8, jf: u8, k: u32| libc::sock_filter { code, jt, jf, k };
    let deny = denied_syscalls(allow_exec);
    let mut prog = vec![
        f(LD_W_ABS, 0, 0, 4), // seccomp_data.arch
        f(JEQ_K, 1, 0, AUDIT_ARCH),
        f(RET_K, 0, 0, 0x0005_0000 | libc::EPERM as u32), // unknown ABI: refuse everything
        f(LD_W_ABS, 0, 0, 0), // seccomp_data.nr
    ];
    for nr in &deny {
        prog.push(f(JEQ_K, 0, 1, *nr as u32));
        prog.push(f(RET_K, 0, 0, 0x0005_0000 | libc::EPERM as u32));
    }
    prog.push(f(RET_K, 0, 0, 0x7fff_0000)); // allow the rest
    let fprog = libc::sock_fprog { len: prog.len() as u16, filter: prog.as_mut_ptr() };
    // SAFETY: plain prctl calls with a valid, live sock_fprog.
    unsafe {
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0
            && libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &fprog as *const _ as usize, 0, 0) == 0
    }
}

fn vm_size() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmSize:")).and_then(|l| l.split_whitespace().nth(1).and_then(|n| n.parse::<u64>().ok())))
        .map(|kb| kb * 1024)
        .unwrap_or(0)
}

/// Runs in the forked child, before any file is touched.
fn confine(l: &Limits) {
    let set = |res: libc::__rlimit_resource_t, v: u64| {
        let r = libc::rlimit { rlim_cur: v as libc::rlim_t, rlim_max: v as libc::rlim_t };
        // SAFETY: valid rlimit struct.
        unsafe { libc::setrlimit(res, &r) };
    };
    // The child inherits the parent's address space: the cap is on top of what is already mapped.
    set(libc::RLIMIT_AS, vm_size() + l.memory_bytes);
    set(libc::RLIMIT_CPU, l.timeout_ms / 1000 + 2);
    set(libc::RLIMIT_CORE, 0);
    set(libc::RLIMIT_FSIZE, 0);
    if !deny_dangerous_syscalls(l.allow_exec) {
        // Without the filter there is no sandbox: refuse to run the job.
        // SAFETY: _exit is async-signal-safe.
        unsafe { libc::_exit(113) };
    }
}

/// Run `job` in a confined, forked helper and collect what it writes. The helper is killed at the timeout.
pub fn run_sandboxed(l: &Limits, job: impl FnOnce() -> Vec<u8>) -> Result<Vec<u8>, Failure> {
    let mut fds = [0i32; 2];
    // SAFETY: fds has room for two descriptors.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(Failure::Spawn(std::io::Error::last_os_error().to_string()));
    }
    let (rd, wr) = (fds[0], fds[1]);
    // SAFETY: the child only runs the job and exits; glibc keeps malloc usable across fork.
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        unsafe {
            libc::close(rd);
            libc::close(wr);
        }
        return Err(Failure::Spawn(std::io::Error::last_os_error().to_string()));
    }
    if pid == 0 {
        // ---- helper process ----
        unsafe { libc::close(rd) };
        confine(l);
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
        let code = match out {
            Ok(bytes) => {
                let mut off = 0;
                while off < bytes.len() {
                    // SAFETY: valid buffer slice.
                    let n = unsafe { libc::write(wr, bytes[off..].as_ptr() as *const _, bytes.len() - off) };
                    if n <= 0 {
                        break;
                    }
                    off += n as usize;
                }
                if off == bytes.len() { 0 } else { 112 }
            }
            Err(_) => 101,
        };
        unsafe { libc::_exit(code) };
    }
    // ---- parent ----
    unsafe { libc::close(wr) };
    LAST_PID.with(|c| c.set(pid));
    let deadline = Instant::now() + Duration::from_millis(l.timeout_ms);
    let mut buf: Vec<u8> = Vec::new();
    let kill_and_reap = || unsafe {
        libc::kill(pid, libc::SIGKILL);
        let mut st = 0;
        libc::waitpid(pid, &mut st, 0);
    };
    let result = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            kill_and_reap();
            break Err(Failure::Timeout);
        }
        let mut p = libc::pollfd { fd: rd, events: libc::POLLIN, revents: 0 };
        // SAFETY: one valid pollfd.
        let ready = unsafe { libc::poll(&mut p, 1, left.as_millis().min(i32::MAX as u128) as i32) };
        if ready < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        if ready == 0 {
            continue; // deadline is re-checked at the top
        }
        let mut chunk = [0u8; 65536];
        // SAFETY: valid buffer.
        let n = unsafe { libc::read(rd, chunk.as_mut_ptr() as *mut _, chunk.len()) };
        if n > 0 {
            buf.extend_from_slice(&chunk[..n as usize]);
            if buf.len() > l.max_output {
                kill_and_reap();
                break Err(Failure::TooLarge);
            }
        } else if n == 0 {
            // EOF: the helper finished (or died).
            let mut st = 0;
            unsafe { libc::waitpid(pid, &mut st, 0) };
            if libc::WIFEXITED(st) && libc::WEXITSTATUS(st) == 0 {
                break Ok(std::mem::take(&mut buf));
            }
            let why = if libc::WIFSIGNALED(st) { format!("killed by signal {}", libc::WTERMSIG(st)) } else { format!("exit code {}", libc::WEXITSTATUS(st)) };
            break Err(Failure::Crashed(why));
        } else if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            kill_and_reap();
            break Err(Failure::Crashed("read error".into()));
        }
    };
    unsafe { libc::close(rd) };
    result
}


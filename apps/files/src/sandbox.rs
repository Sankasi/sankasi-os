//! BL1617: preview sandbox. Previews, thumbnails and archive listings treat file contents as hostile: they
//! run in a forked helper process with a memory cap, a CPU/time limit, no way to write files, no network
//! (a seccomp filter) and a hard timeout after which the helper is killed and the UI shows a placeholder.
//! Dangerous or sensitive data is never previewed automatically (see `risk_by_name` and `content_risk`),
//! and archive listings flag traversal paths (`../`, absolute) and zip bombs, which are never extracted.
use image::DynamicImage;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewKind {
    Image,
    Text,
    Archive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// Memory cap, CPU cap, no file writes, no network, no exec, no new privileges.
    Strict,
}

/// What the preview pipeline asks the helper to do (docs/design/files-browser-ux.txt p.26).
#[derive(Clone, Debug)]
pub struct PreviewRequest {
    pub file_ref: PathBuf,
    pub preview_kind: PreviewKind,
    /// Largest input and largest output the helper may handle.
    pub max_bytes: u64,
    pub sandbox_profile: Profile,
    pub timeout_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Timeout,
    TooLarge,
    Crashed(String),
    Spawn(String),
}

impl Failure {
    /// The placeholder text the UI shows instead of a preview.
    pub fn placeholder(&self) -> String {
        match self {
            Failure::Timeout => "Preview unavailable: the file took too long to open safely".into(),
            Failure::TooLarge => "Preview unavailable: the file is too large to preview safely".into(),
            Failure::Crashed(_) => "Preview unavailable: the file could not be opened safely".into(),
            Failure::Spawn(_) => "Preview unavailable".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Limits {
    pub memory_bytes: u64,
    pub timeout_ms: u64,
    pub max_output: usize,
}

impl Limits {
    /// UI defaults; `SANKASI_PREVIEW_TIMEOUT_MS` overrides the timeout.
    pub fn ui() -> Limits {
        let timeout_ms = crate::tenv::var("SANKASI_PREVIEW_TIMEOUT_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(5_000);
        Limits { memory_bytes: 1 << 30, timeout_ms, max_output: 512 << 20 }
    }
}

#[cfg(test)]
thread_local! {
    /// Pid of the most recent helper started by this thread (tests check it is gone).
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
    // BL2137: the thumbnail worker runs an external extractor (pdftoppm): that one exec is its job. Landlock then limits what the
    // extractor can read and write, and this filter keeps the network and the rest shut.
    if !allow_exec {
        v.push(libc::SYS_execve);
        v.push(libc::SYS_execveat);
    }
    v.sort_unstable();
    v
}

/// Install a seccomp filter that refuses network, exec, ptrace and mount syscalls with EPERM.
pub(crate) fn deny_dangerous_syscalls(allow_exec: bool) -> bool {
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

// ---- landlock (BL2137) ----------------------------------------------------------------------------

const SYS_LANDLOCK_CREATE_RULESET: libc::c_long = 444;
const SYS_LANDLOCK_ADD_RULE: libc::c_long = 445;
const SYS_LANDLOCK_RESTRICT_SELF: libc::c_long = 446;

pub const LL_EXECUTE: u64 = 1 << 0;
pub const LL_WRITE_FILE: u64 = 1 << 1;
pub const LL_READ_FILE: u64 = 1 << 2;
pub const LL_READ_DIR: u64 = 1 << 3;
const LL_REMOVE_DIR: u64 = 1 << 4;
const LL_REMOVE_FILE: u64 = 1 << 5;
const LL_MAKE_CHAR: u64 = 1 << 6;
const LL_MAKE_DIR: u64 = 1 << 7;
const LL_MAKE_REG: u64 = 1 << 8;
const LL_MAKE_SOCK: u64 = 1 << 9;
const LL_MAKE_FIFO: u64 = 1 << 10;
const LL_MAKE_BLOCK: u64 = 1 << 11;
const LL_MAKE_SYM: u64 = 1 << 12;
const LL_REFER: u64 = 1 << 13;
const LL_TRUNCATE: u64 = 1 << 14;
const LL_NET_BIND_TCP: u64 = 1 << 0;
const LL_NET_CONNECT_TCP: u64 = 1 << 1;
/// Every right that changes the file system; the "write" side of a ruleset.
pub const LL_ALL_WRITES: u64 = LL_WRITE_FILE | LL_REMOVE_DIR | LL_REMOVE_FILE | LL_MAKE_CHAR | LL_MAKE_DIR | LL_MAKE_REG | LL_MAKE_SOCK | LL_MAKE_FIFO | LL_MAKE_BLOCK | LL_MAKE_SYM | LL_REFER | LL_TRUNCATE;
/// What a file (not a directory) can be granted.
const LL_FILE_RIGHTS: u64 = LL_EXECUTE | LL_WRITE_FILE | LL_READ_FILE | LL_TRUNCATE;

#[repr(C)]
struct LlRulesetAttr {
    handled_access_fs: u64,
    handled_access_net: u64,
}

#[repr(C, packed)]
struct LlPathBeneath {
    allowed_access: u64,
    parent_fd: i32,
}

/// The kernel's Landlock ABI version (0 when there is none).
pub fn landlock_abi() -> i64 {
    // SAFETY: a version query takes no attribute.
    let v = unsafe { libc::syscall(SYS_LANDLOCK_CREATE_RULESET, std::ptr::null::<LlRulesetAttr>(), 0usize, 1u32) };
    if v < 0 { 0 } else { v as i64 }
}

/// A Landlock ruleset being built: the rights it handles (and so denies unless a rule grants them) and the paths that grant some back.
pub struct Ruleset {
    fd: i32,
    handled: u64,
}

impl Ruleset {
    /// A ruleset that handles `fs` rights (those the kernel knows) and, when it can, all TCP bind/connect.
    pub fn new(fs: u64) -> Option<Ruleset> {
        let abi = landlock_abi();
        if abi < 1 {
            return None;
        }
        let mut fs = fs;
        if abi < 2 {
            fs &= !LL_REFER;
        }
        if abi < 3 {
            fs &= !LL_TRUNCATE;
        }
        let net = if abi >= 4 { LL_NET_BIND_TCP | LL_NET_CONNECT_TCP } else { 0 };
        let attr = LlRulesetAttr { handled_access_fs: fs, handled_access_net: net };
        let size = if abi >= 4 { std::mem::size_of::<LlRulesetAttr>() } else { 8 };
        // SAFETY: a valid attribute of the stated size.
        let fd = unsafe { libc::syscall(SYS_LANDLOCK_CREATE_RULESET, &attr as *const LlRulesetAttr, size, 0u32) };
        if fd < 0 {
            return None;
        }
        Some(Ruleset { fd: fd as i32, handled: fs })
    }

    /// Grant `access` (limited to what the ruleset handles, and to file rights for a file) beneath `path`. A path that is not there
    /// grants nothing.
    pub fn allow(&mut self, path: &Path, access: u64) {
        use std::os::unix::ffi::OsStrExt;
        let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return };
        // SAFETY: a valid C string; the fd is closed below.
        let pfd = unsafe { libc::open(c.as_ptr(), libc::O_PATH | libc::O_CLOEXEC) };
        if pfd < 0 {
            return;
        }
        let is_dir = std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false);
        let mut access = access & self.handled;
        if !is_dir {
            access &= LL_FILE_RIGHTS;
        }
        let attr = LlPathBeneath { allowed_access: access, parent_fd: pfd };
        // SAFETY: a valid rule attribute for a ruleset fd we own.
        unsafe {
            libc::syscall(SYS_LANDLOCK_ADD_RULE, self.fd, 1u32, &attr as *const LlPathBeneath, 0u32);
            libc::close(pfd);
        }
    }

    /// Enforce on this process (and what it execs and forks): no new privileges, then the ruleset. False when the kernel refused.
    pub fn restrict_self(self) -> bool {
        // SAFETY: plain prctl and a ruleset fd we own.
        unsafe {
            let ok = libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0 && libc::syscall(SYS_LANDLOCK_RESTRICT_SELF, self.fd, 0u32) == 0;
            libc::close(self.fd);
            ok
        }
    }
}

/// The helper may write nowhere but `write_dirs` (and /dev/null) and open no TCP connection. Reads stay as they are. Without Landlock
/// in the kernel this is a no-op; the seccomp filter and the rlimits are still there.
fn landlock_no_writes_except(write_dirs: &[PathBuf]) {
    let Some(mut rs) = Ruleset::new(LL_ALL_WRITES) else { return };
    rs.allow(Path::new("/dev/null"), LL_WRITE_FILE);
    for d in write_dirs {
        rs.allow(d, LL_ALL_WRITES);
    }
    rs.restrict_self();
}

/// Runs in the forked child, before any file is touched.
fn confine(l: &Limits, write_dirs: &[PathBuf]) {
    let set = |res: libc::__rlimit_resource_t, v: u64| {
        let r = libc::rlimit { rlim_cur: v as libc::rlim_t, rlim_max: v as libc::rlim_t };
        // SAFETY: valid rlimit struct.
        unsafe { libc::setrlimit(res, &r) };
    };
    // The child inherits the parent's address space: the cap is on top of what is already mapped.
    set(libc::RLIMIT_AS, vm_size() + l.memory_bytes);
    set(libc::RLIMIT_CPU, l.timeout_ms / 1000 + 2);
    set(libc::RLIMIT_CORE, 0);
    // nothing may be written, except what a helper given a directory writes there, up to the output cap
    set(libc::RLIMIT_FSIZE, if write_dirs.is_empty() { 0 } else { l.max_output as u64 });
    landlock_no_writes_except(write_dirs);
    if !deny_dangerous_syscalls(false) {
        // Without the filter there is no sandbox: refuse to run the job.
        // SAFETY: _exit is async-signal-safe.
        unsafe { libc::_exit(113) };
    }
}

/// Run `job` in a confined, forked helper and collect what it writes. The helper is killed at the timeout.
pub fn run_sandboxed(l: &Limits, job: impl FnOnce() -> Vec<u8>) -> Result<Vec<u8>, Failure> {
    run_sandboxed_in(l, &[], job)
}

/// [`run_sandboxed`] where the helper may also write inside `write_dirs` (a thumbnail cache directory), and nowhere else.
pub fn run_sandboxed_in(l: &Limits, write_dirs: &[PathBuf], job: impl FnOnce() -> Vec<u8>) -> Result<Vec<u8>, Failure> {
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
        confine(l, write_dirs);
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
    #[cfg(test)]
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

// ---- risk gates ------------------------------------------------------------------------------------

/// Reasons a file is never previewed automatically, decided from its name, place and provenance alone
/// (nothing is read, so a hostile file cannot stall this check).
pub fn risk_by_name(path: &Path) -> Option<String> {
    if crate::provenance::is_quarantined(path) {
        return Some("Preview off: this file came from outside and is quarantined".into());
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let sensitive_dir = path.components().any(|c| matches!(c.as_os_str().to_str(), Some(".ssh" | ".gnupg")));
    if sensitive_dir
        || matches!(ext.as_str(), "pem" | "key" | "p12" | "pfx" | "kdbx" | "gpg" | "asc")
        || matches!(name.as_str(), ".env" | ".netrc" | ".pgpass" | "id_rsa" | "id_ed25519")
    {
        return Some("Preview off: sensitive file (keys, passwords)".into());
    }
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    if crate::index_status::parse_remote_mounts(&mounts).iter().any(|m| path.starts_with(&m.mount_point)) {
        return Some("Preview off: remote file (not previewed across a trust boundary)".into());
    }
    None
}

/// Reasons found by reading the first bytes: runs inside the helper.
fn content_risk(path: &Path) -> Option<String> {
    let mut head = vec![0u8; 256 * 1024];
    let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)).ok()?;
    head.truncate(n);
    if head.starts_with(b"\x7fELF") || head.starts_with(b"MZ") {
        return Some("Preview off: executable program".into());
    }
    if head.starts_with(b"%PDF") {
        let text = String::from_utf8_lossy(&head);
        for marker in ["/JavaScript", "/JS", "/Launch", "/EmbeddedFile", "/OpenAction", "/AA"] {
            if text.contains(marker) {
                return Some(format!("Preview off: PDF with active content ({marker})"));
            }
        }
    }
    None
}

// ---- archive listing -------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveItem {
    pub name: String,
    pub size: u64,
    /// `../`, an absolute path or a drive letter: extracting it could write outside the target folder.
    pub unsafe_path: bool,
    /// BL1676: where a symlink or hard link entry points (None for ordinary entries).
    pub link_target: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArchiveListing {
    pub entries: Vec<ArchiveItem>,
    pub total_uncompressed: u64,
    pub compressed: u64,
    pub bomb: bool,
    /// BL1676: the uncompressed total passes the size cap (100x the archive or 4 GB, whichever is lower).
    pub size_exceeded: bool,
    pub truncated: bool,
}

const MAX_ENTRIES: usize = 100_000;
const BOMB_ABSOLUTE: u64 = 4 << 30;
const BOMB_RATIO: u64 = 100;
/// Archives this small may still expand to a megabyte (a 200-byte zip of one text file is not a bomb).
const BOMB_FLOOR: u64 = 1 << 20;

/// BL1676: the most an archive of `compressed` bytes may expand to: 100x its size or 4 GB, whichever is lower.
pub fn size_cap(compressed: u64) -> u64 {
    compressed.saturating_mul(BOMB_RATIO).min(BOMB_ABSOLUTE).max(BOMB_FLOOR)
}

/// BL1676: whether a link entry `name` pointing at `target` leaves the folder the archive is extracted into.
pub fn link_escapes(name: &str, target: &str) -> bool {
    let t = target.replace('\\', "/");
    if t.starts_with('/') || t.chars().nth(1) == Some(':') {
        return true;
    }
    let n = name.replace('\\', "/");
    let mut depth: i64 = n.trim_end_matches('/').split('/').filter(|c| !c.is_empty() && *c != ".").count() as i64 - 1;
    for c in t.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                depth -= 1;
                if depth < 0 {
                    return true;
                }
            }
            _ => depth += 1,
        }
    }
    false
}

pub fn is_unsafe_path(name: &str) -> bool {
    let n = name.replace('\\', "/");
    n.starts_with('/') || n.split('/').any(|c| c == "..") || n.chars().nth(1) == Some(':')
}

impl ArchiveListing {
    fn finish(&mut self) {
        self.size_exceeded = self.total_uncompressed > size_cap(self.compressed);
        self.bomb = self.truncated || self.size_exceeded || self.entries.len() >= MAX_ENTRIES;
    }

    /// Why this archive must not be extracted or listed, if it must not.
    pub fn problem(&self) -> Option<String> {
        if let Some(e) = self.entries.iter().find(|e| e.unsafe_path) {
            return Some(format!("Archive withheld: it contains an unsafe path ({}) and was not extracted", e.name));
        }
        if let Some(e) = self.entries.iter().find(|e| e.link_target.as_deref().is_some_and(|t| link_escapes(&e.name, t))) {
            return Some(format!("Archive withheld: the link \u{201c}{}\u{201d} points outside the folder it would be extracted to ({}) and was not extracted", e.name, e.link_target.clone().unwrap_or_default()));
        }
        if self.entries.len() >= MAX_ENTRIES || self.truncated {
            return Some(format!("Archive withheld: it holds {} or more items (possible zip bomb) and was not extracted", MAX_ENTRIES));
        }
        if self.size_exceeded {
            return Some(format!("Archive withheld: it would expand to {} MB, more than {} MB (100 times its size, at most 4 GB), possible zip bomb. Extract again to confirm that you trust it", self.total_uncompressed >> 20, size_cap(self.compressed) >> 20));
        }
        if self.bomb {
            return Some("Archive withheld: it expands far beyond its size (possible zip bomb) and was not extracted".into());
        }
        None
    }

    fn encode(&self) -> Vec<u8> {
        let mut s = format!("{}\t{}\t{}\t{}\t{}\n", self.total_uncompressed, self.compressed, self.bomb as u8, self.truncated as u8, self.size_exceeded as u8);
        for e in &self.entries {
            s.push_str(&format!("{}\t{}\t{}\t{}\n", e.size, e.unsafe_path as u8, e.link_target.as_deref().unwrap_or("").replace(['\n', '\t'], " "), e.name.replace(['\n', '\t'], " ")));
        }
        s.into_bytes()
    }

    fn decode(bytes: &[u8]) -> Option<ArchiveListing> {
        let text = std::str::from_utf8(bytes).ok()?;
        let mut lines = text.lines();
        let h: Vec<&str> = lines.next()?.split('\t').collect();
        let mut l = ArchiveListing { total_uncompressed: h.first()?.parse().ok()?, compressed: h.get(1)?.parse().ok()?, bomb: *h.get(2)? == "1", truncated: *h.get(3)? == "1", size_exceeded: *h.get(4)? == "1", entries: vec![] };
        for line in lines {
            let mut f = line.splitn(4, '\t');
            let (size, unsafe_path, link, name) = (f.next()?, f.next()?, f.next()?, f.next()?);
            l.entries.push(ArchiveItem { name: name.to_string(), size: size.parse().ok()?, unsafe_path: unsafe_path == "1", link_target: (!link.is_empty()).then(|| link.to_string()) });
        }
        Some(l)
    }
}

fn octal(field: &[u8]) -> u64 {
    if field.first().is_some_and(|b| b & 0x80 != 0) {
        return field.iter().skip(1).fold(0u64, |a, b| a.saturating_mul(256).saturating_add(*b as u64));
    }
    field.iter().take_while(|b| **b != 0 && **b != b' ').fold(0u64, |a, b| a * 8 + (b - b'0') as u64)
}

fn cstr(b: &[u8]) -> String {
    String::from_utf8_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]).into_owned()
}

fn list_tar<R: Read>(mut r: R, scan_cap: u64) -> ArchiveListing {
    let mut l = ArchiveListing::default();
    let mut scanned = 0u64;
    let mut next_name: Option<String> = None;
    let mut next_link: Option<String> = None;
    let mut h = [0u8; 512];
    loop {
        if r.read_exact(&mut h).is_err() || h.iter().all(|b| *b == 0) {
            break;
        }
        let size = octal(&h[124..136]);
        let flag = h[156];
        let padded = size.div_ceil(512) * 512;
        if matches!(flag, b'L' | b'K' | b'x') && size <= 65536 {
            let mut data = vec![0u8; padded as usize];
            if r.read_exact(&mut data).is_err() {
                break;
            }
            data.truncate(size as usize);
            if flag == b'L' {
                next_name = Some(cstr(&data));
            } else if flag == b'K' {
                next_link = Some(cstr(&data));
            } else if let Some(p) = String::from_utf8_lossy(&data).split('\n').find_map(|rec| rec.split_once(' ').and_then(|(_, kv)| kv.strip_prefix("path=")).map(String::from)) {
                next_name = Some(p);
            }
            continue;
        }
        let name = next_name.take().unwrap_or_else(|| {
            let (n, p) = (cstr(&h[0..100]), cstr(&h[345..500]));
            if p.is_empty() { n } else { format!("{p}/{n}") }
        });
        let regular = matches!(flag, 0 | b'0');
        let item_size = if regular { size } else { 0 };
        l.total_uncompressed = l.total_uncompressed.saturating_add(item_size);
        let link_target = matches!(flag, b'1' | b'2').then(|| next_link.take().unwrap_or_else(|| cstr(&h[157..257])));
        l.entries.push(ArchiveItem { unsafe_path: is_unsafe_path(&name), name, size: item_size, link_target });
        scanned = scanned.saturating_add(padded);
        if scanned > scan_cap || l.entries.len() >= MAX_ENTRIES {
            l.truncated = true;
            break;
        }
        if std::io::copy(&mut (&mut r).take(padded), &mut std::io::sink()).is_err() {
            break;
        }
    }
    l
}

pub fn is_xz_tar(name: &str) -> bool {
    name.ends_with(".tar.xz") || name.ends_with(".txz")
}

pub fn is_bz2_tar(name: &str) -> bool {
    name.ends_with(".tar.bz2") || name.ends_with(".tbz2") || name.ends_with(".tbz")
}

/// BL1722: whether the sandboxed checker (and the bounded extractor) handles this archive name.
pub fn is_checked_archive(name: &str) -> bool {
    name.ends_with(".zip") || name.ends_with(".tar") || name.ends_with(".tar.gz") || name.ends_with(".tgz") || is_xz_tar(name) || is_bz2_tar(name) || name.ends_with(".xz") || name.ends_with(".bz2")
}

/// BL1722: a bare .xz or .bz2 holds one file. It is decompressed into nothing, counting bytes, and stopped one byte past
/// the size cap, so a bomb costs a bounded amount of time and memory.
fn list_single<R: Read>(r: R, name: &str, suffix: &str, compressed: u64) -> ArchiveListing {
    let cap = size_cap(compressed);
    let mut counted = 0u64;
    let mut sink = std::io::sink();
    let mut limited = r.take(cap.saturating_add(1));
    if let Ok(n) = std::io::copy(&mut limited, &mut sink) {
        counted = n;
    }
    let stem = name.strip_suffix(suffix).unwrap_or(name).to_string();
    let mut l = ArchiveListing::default();
    l.total_uncompressed = counted;
    l.entries.push(ArchiveItem { unsafe_path: is_unsafe_path(&stem), name: stem, size: counted, link_target: None });
    l
}

fn list_archive(path: &Path, max_bytes: u64) -> Result<ArchiveListing, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let compressed = file.metadata().map(|m| m.len()).unwrap_or(0);
    if compressed > max_bytes {
        return Err("archive is too large to list safely".into());
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut l = if name.ends_with(".zip") {
        let mut z = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        let mut l = ArchiveListing::default();
        for i in 0..z.len().min(MAX_ENTRIES) {
            let f = z.by_index_raw(i).map_err(|e| e.to_string())?;
            let n = f.name().to_string();
            let size = f.size();
            let is_link = f.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000);
            drop(f);
            l.total_uncompressed = l.total_uncompressed.saturating_add(size);
            let link_target = if is_link {
                z.by_index(i).ok().map(|lf| {
                    let mut t = String::new();
                    let _ = lf.take(4096).read_to_string(&mut t);
                    t
                })
            } else {
                None
            };
            l.entries.push(ArchiveItem { unsafe_path: is_unsafe_path(&n), name: n, size, link_target });
        }
        l.truncated = z.len() > MAX_ENTRIES;
        l
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        list_tar(flate2::read::GzDecoder::new(file), 256 << 20)
    } else if name.ends_with(".tar") {
        list_tar(file, 256 << 20)
    } else if is_xz_tar(&name) {
        list_tar(xz2::read::XzDecoder::new_multi_decoder(file), 256 << 20)
    } else if is_bz2_tar(&name) {
        list_tar(bzip2::read::MultiBzDecoder::new(file), 256 << 20)
    } else if name.ends_with(".xz") {
        list_single(xz2::read::XzDecoder::new_multi_decoder(file), &name, ".xz", compressed)
    } else if name.ends_with(".bz2") {
        list_single(bzip2::read::MultiBzDecoder::new(file), &name, ".bz2", compressed)
    } else {
        return Err("this archive type cannot be checked in the sandbox".into());
    };
    l.compressed = compressed;
    l.finish();
    Ok(l)
}

// ---- public entry points ---------------------------------------------------------------------------

#[derive(Debug)]
pub enum Outcome {
    Image(DynamicImage),
    /// `None` when the file is not text.
    Text(Option<Vec<String>>),
    Archive(ArchiveListing),
    /// Never previewed: the reason.
    Withheld(String),
    Failed(Failure),
}

impl Outcome {
    /// The placeholder to show when there is no preview.
    pub fn placeholder(&self) -> Option<String> {
        match self {
            Outcome::Withheld(r) => Some(r.clone()),
            Outcome::Failed(f) => Some(f.placeholder()),
            _ => None,
        }
    }
}

fn limits_for(req: &PreviewRequest) -> Limits {
    let mut l = Limits::ui();
    l.timeout_ms = req.timeout_ms;
    l.max_output = (req.max_bytes as usize).max(1 << 20);
    match req.sandbox_profile {
        Profile::Strict => l,
    }
}

fn encode_image(img: &DynamicImage) -> Vec<u8> {
    let (w, h) = (img.width(), img.height());
    let (tag, raw) = match img.as_rgb8() {
        Some(rgb) => (3u8, rgb.as_raw().clone()),
        None => (4u8, img.to_rgba8().into_raw()),
    };
    let mut out = vec![b'I', tag];
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&raw);
    out
}

fn decode_image(b: &[u8]) -> Option<DynamicImage> {
    let (tag, w, h) = (*b.get(1)?, u32::from_le_bytes(b.get(2..6)?.try_into().ok()?), u32::from_le_bytes(b.get(6..10)?.try_into().ok()?));
    let raw = b.get(10..)?.to_vec();
    match tag {
        3 => image::RgbImage::from_raw(w, h, raw).map(DynamicImage::ImageRgb8),
        4 => image::RgbaImage::from_raw(w, h, raw).map(DynamicImage::ImageRgba8),
        _ => None,
    }
}

/// Run one preview request in the sandbox.
pub fn preview(req: &PreviewRequest) -> Outcome {
    if let Some(why) = risk_by_name(&req.file_ref) {
        return Outcome::Withheld(why);
    }
    let limits = limits_for(req);
    let (path, max) = (req.file_ref.clone(), req.max_bytes);
    let kind = req.preview_kind;
    let mem = limits.memory_bytes;
    let bytes = match run_sandboxed(&limits, move || {
        let fail = |m: String| [b"E".as_slice(), m.as_bytes()].concat();
        if let Some(why) = content_risk(&path) {
            return [b"W".as_slice(), why.as_bytes()].concat();
        }
        match kind {
            PreviewKind::Image => {
                match std::fs::metadata(&path) {
                    Ok(m) if m.len() > max => return fail("file is too large to preview".into()),
                    Err(e) => return fail(e.to_string()),
                    _ => {}
                }
                let mut reader = match image::ImageReader::open(&path).and_then(|r| r.with_guessed_format()) {
                    Ok(r) => r,
                    Err(e) => return fail(e.to_string()),
                };
                let mut lim = image::Limits::default();
                lim.max_alloc = Some(mem / 2);
                reader.limits(lim);
                match reader.decode() {
                    Ok(img) => encode_image(&img),
                    Err(e) => fail(e.to_string()),
                }
            }
            PreviewKind::Text => match crate::preview::read_text_raw(&path) {
                Some(lines) => [b"T".as_slice(), lines.join("\n").as_bytes()].concat(),
                None => b"N".to_vec(),
            },
            PreviewKind::Archive => match list_archive(&path, max) {
                Ok(l) => [b"A".as_slice(), &l.encode()].concat(),
                Err(e) => fail(e),
            },
        }
    }) {
        Ok(b) => b,
        Err(f) => return Outcome::Failed(f),
    };
    match bytes.first() {
        Some(b'I') => decode_image(&bytes).map(Outcome::Image).unwrap_or(Outcome::Failed(Failure::Crashed("bad image".into()))),
        Some(b'T') => Outcome::Text(Some(if bytes.len() == 1 { vec![] } else { String::from_utf8_lossy(&bytes[1..]).split('\n').map(String::from).collect() })),
        Some(b'N') => Outcome::Text(None),
        Some(b'A') => ArchiveListing::decode(&bytes[1..]).map(Outcome::Archive).unwrap_or(Outcome::Failed(Failure::Crashed("bad listing".into()))),
        Some(b'W') => Outcome::Withheld(String::from_utf8_lossy(&bytes[1..]).into_owned()),
        Some(b'E') => Outcome::Failed(Failure::Crashed(String::from_utf8_lossy(&bytes[1..]).into_owned())),
        _ => Outcome::Failed(Failure::Crashed("empty result".into())),
    }
}

/// Decode an image in the sandbox (the drop-in for `image::open` on untrusted files). `Err` is placeholder text.
pub fn open_image(path: &Path) -> Result<DynamicImage, String> {
    let req = PreviewRequest { file_ref: path.to_path_buf(), preview_kind: PreviewKind::Image, max_bytes: 512 << 20, sandbox_profile: Profile::Strict, timeout_ms: Limits::ui().timeout_ms };
    match preview(&req) {
        Outcome::Image(i) => Ok(i),
        Outcome::Failed(Failure::Crashed(m)) => Err(format!("Preview unavailable: {m}")),
        other => Err(other.placeholder().unwrap_or_else(|| "Preview unavailable".into())),
    }
}

/// First lines of a text file, read in the sandbox. `Ok(None)` when it is not text; `Err` is placeholder text.
pub fn preview_text(path: &Path, mime: &str) -> Result<Option<Vec<String>>, String> {
    if !crate::preview::is_textual(path, mime) {
        return Ok(None);
    }
    let req = PreviewRequest { file_ref: path.to_path_buf(), preview_kind: PreviewKind::Text, max_bytes: 1 << 20, sandbox_profile: Profile::Strict, timeout_ms: Limits::ui().timeout_ms };
    match preview(&req) {
        Outcome::Text(t) => Ok(t),
        other => Err(other.placeholder().unwrap_or_else(|| "Preview unavailable".into())),
    }
}

/// Check an archive before it is listed or extracted: `Err` is the reason it must not be.
/// Every archive format Files extracts (zip, tar, tar.gz, tar.xz, tar.bz2, .xz, .bz2) is checked here first.
pub fn gate_archive(path: &Path) -> Result<(), String> {
    gate_archive_confirmed(path, false)
}

/// BL1676: like `gate_archive`, but `allow_large` lets an archive past the size cap (100x / 4 GB) through after the
/// person confirmed it. Unsafe paths, escaping links and the entry-count cap are never overridable.
pub fn gate_archive_confirmed(path: &Path, allow_large: bool) -> Result<(), String> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !is_checked_archive(&name) {
        return Ok(());
    }
    let req = PreviewRequest { file_ref: path.to_path_buf(), preview_kind: PreviewKind::Archive, max_bytes: 4 << 30, sandbox_profile: Profile::Strict, timeout_ms: Limits::ui().timeout_ms.max(10_000) };
    match preview(&req) {
        Outcome::Archive(l) => {
            let size_only = l.size_exceeded && !l.truncated && l.entries.len() < MAX_ENTRIES && !l.entries.iter().any(|e| e.unsafe_path || e.link_target.as_deref().is_some_and(|t| link_escapes(&e.name, t)));
            if allow_large && size_only { Ok(()) } else { l.problem().map_or(Ok(()), Err) }
        }
        Outcome::Withheld(r) => Err(r),
        Outcome::Failed(f) => Err(f.placeholder()),
        Outcome::Image(_) | Outcome::Text(_) => Ok(()),
    }
}

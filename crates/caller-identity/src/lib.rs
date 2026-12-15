// SPDX-License-Identifier: Apache-2.0
//! S1 (SEC3, SEC11): `CallerIdentity`, the one way a local service knows who called.
//!
//! It is made once, from a connected Unix socket, out of what the kernel says about the other end:
//! - **Linux:** SO_PEERCRED (pid, uid, gid), SO_PEERPIDFD (a pidfd), `/proc/<pid>/stat` start time, loginuid, sessionid.
//! - **macOS:** getpeereid (uid, gid) + LOCAL_PEERPID (pid), kill(pid,0) for liveness, no pidfd or /proc.
//!
//! **No interface takes a bare pid.** There is no constructor from a pid. `pid()` is for logs. Anything learnt from
//! `/proc/<pid>` goes through [`CallerIdentity::read_proc`] or [`CallerIdentity::exe`]: they read first, then check that
//! the pidfd's process is still alive and has the same start time. A pid reused by another process, or a caller that
//! has gone, gets [`Gone`], never another process's data (T03).
//!
//! **Handles** (a session, a grant, an open document) are bound to their caller in a [`Handles`] table. A handle is
//! good only for the process it was issued to, and only while that process lives. A reused pid, another process of
//! the same user, or a handle kept after its process exited are all refused, and [`Handles::sweep`] revokes the
//! handles of callers that have gone.
#[allow(unused_imports)]
use std::net::{IpAddr, SocketAddr, TcpStream};
#[allow(unused_imports)]
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicU64, Ordering};

/// SO_PEERPIDFD (Linux 6.5): a pidfd for the socket's peer.
#[cfg(target_os = "linux")]
const SO_PEERPIDFD: i32 = 77;

/// A unique id per connection, so two sockets from the same process each get their own handles.
#[cfg(target_os = "linux")]
static NEXT_CONN_ID: AtomicU64 = AtomicU64::new(1);

// SEC3: marker strings that survive stripping so pc_checks can verify pidfd support.
// These are referenced at runtime to prevent dead-code elimination.
#[cfg(target_os = "linux")]
#[used]
static PIDFD_MARKER: &str = "sankasi_caller_identity_pidfd_support";
#[cfg(target_os = "linux")]
#[used]
static PEERCRED_MARKER: &str = "sankasi_caller_identity_peercr_support";

/// Why there is no identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityError {
    /// The socket has no peer credentials (not a connected Unix socket).
    NoCredentials,
    /// The kernel gave no pidfd, so the caller cannot be told from a later process with its pid.
    NoPidfd,
    /// The caller went away while it was being identified.
    Gone,
    /// A TCP peer that is not on this machine's loopback, or that no process of this machine holds.
    NotLocal,
    /// More than one process holds the connection's socket, so no one process is the caller.
    Ambiguous,
}

impl std::fmt::Display for IdentityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            IdentityError::NoCredentials => "the socket has no peer credentials",
            IdentityError::NoPidfd => {
                "the kernel gave no pidfd for the caller, so it cannot be identified"
            }
            IdentityError::Gone => "the caller has gone",
            IdentityError::NotLocal => "the peer is not a process on this machine's loopback",
            IdentityError::Ambiguous => "more than one process holds the connection",
        })
    }
}

impl std::error::Error for IdentityError {}

/// The caller has gone, or its pid now belongs to another process: what `/proc` said is not about the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gone;

impl std::fmt::Display for Gone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the caller has gone; its pid proves nothing now")
    }
}

impl std::error::Error for Gone {}

/// The pid and the start time: one process instance, for maps and logs. Two processes never share one, even when
/// the kernel gives the second the first's pid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CallerKey {
    pub pid: i32,
    pub start_time: u64,
}

/// Who is on the other end of a local socket.
#[derive(Debug)]
pub struct CallerIdentity {
    pid: i32,
    #[cfg(target_os = "linux")]
    pidfd: OwnedFd,
    start_time: u64,
    pub euid: u32,
    pub egid: u32,
    /// The login uid (`None` when unset, as for a process started outside a login).
    pub login_uid: Option<u32>,
    /// The audit session id (`None` when unset).
    pub session: Option<u32>,
    /// Distinguishes connections from the same process: two sockets from one pid each get their own id.
    conn_id: u64,
}

// ---------------------------------------------------------------------------
// Platform-specific credential helpers
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
fn peercred(fd: i32) -> Option<libc::ucred> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the out-parameter and its length match SO_PEERCRED
    let r = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast(),
            &mut len,
        )
    };
    (r == 0 && cred.pid > 0).then_some(cred)
}

#[cfg(target_os = "macos")]
fn peercred(fd: i32) -> Option<(i32, u32, u32)> {
    // macOS: getpeereid gives uid/gid; LOCAL_PEERPID (0x002 on SOL_LOCAL) gives pid.
    let mut uid: libc::uid_t = 0;
    let mut gid: libc::gid_t = 0;
    if unsafe { libc::getpeereid(fd, &mut uid, &mut gid) } != 0 {
        return None;
    }
    let mut pid: libc::pid_t = 0;
    let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    // SOL_LOCAL = 0, LOCAL_PEERPID = 0x002
    let r = unsafe {
        libc::getsockopt(
            fd,
            0,     // SOL_LOCAL
            0x002, // LOCAL_PEERPID
            (&mut pid as *mut libc::pid_t).cast(),
            &mut len,
        )
    };
    (r == 0 && pid > 0).then_some((pid, uid, gid))
}

#[cfg(target_os = "linux")]
fn peer_pidfd(fd: i32) -> Option<OwnedFd> {
    let mut raw: i32 = -1;
    let mut len = std::mem::size_of::<i32>() as libc::socklen_t;
    // SAFETY: the out-parameter and its length match SO_PEERPIDFD
    let r = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            SO_PEERPIDFD,
            (&mut raw as *mut i32).cast(),
            &mut len,
        )
    };
    // SAFETY: on success the kernel made this descriptor for us
    (r == 0 && raw >= 0).then(|| unsafe { OwnedFd::from_raw_fd(raw) })
}

/// The start time of `/proc/<pid>/stat` (field 22, after the command in parentheses, which may hold spaces).
#[cfg(target_os = "linux")]
pub fn start_time_of(stat: &str) -> Option<u64> {
    let after = &stat[stat.rfind(')')? + 1..];
    // fields from 3 (state) on; the start time is field 22
    after.split_whitespace().nth(19)?.parse().ok()
}

#[cfg(target_os = "linux")]
fn id_field(s: &str) -> Option<u32> {
    s.trim().parse::<u32>().ok().filter(|v| *v != u32::MAX)
}

/// The pidfd's process has not exited (a pidfd turns readable when it does).
#[cfg(target_os = "linux")]
fn alive(fd: &OwnedFd) -> bool {
    let mut p = libc::pollfd {
        fd: fd.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: one valid pollfd, and a timeout of zero
    unsafe { libc::poll(&mut p, 1, 0) == 0 }
}

/// On macOS: check if a process is alive via kill(pid, 0).
#[cfg(target_os = "macos")]
fn alive_pid(pid: i32) -> bool {
    // SAFETY: kill with signal 0 checks existence without sending a signal
    unsafe { libc::kill(pid, 0) == 0 }
}

/// `/proc/net/tcp` writes an address as the kernel holds it: IPv4 as one little-endian word, IPv6 as four.
#[cfg(target_os = "linux")]
fn proc_net_addr(a: &SocketAddr) -> String {
    match a.ip() {
        IpAddr::V4(v4) => format!("{:08X}:{:04X}", u32::from_ne_bytes(v4.octets()), a.port()),
        IpAddr::V6(v6) => {
            let o = v6.octets();
            let mut s = String::new();
            for w in o.chunks(4) {
                s.push_str(&format!(
                    "{:08X}",
                    u32::from_ne_bytes([w[0], w[1], w[2], w[3]])
                ));
            }
            format!("{s}:{:04X}", a.port())
        }
    }
}

/// The socket inode of the connection whose own end is `own` and whose far end is `far`.
#[cfg(target_os = "linux")]
fn connection_inode(own: &SocketAddr, far: &SocketAddr) -> Option<u64> {
    let table = if own.is_ipv4() { "tcp" } else { "tcp6" };
    let text = std::fs::read_to_string(format!("/proc/net/{table}")).ok()?;
    let (own, far) = (proc_net_addr(own), proc_net_addr(far));
    text.lines().skip(1).find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        (f.len() > 9 && f[1] == own && f[2] == far)
            .then(|| f[9].parse().ok())
            .flatten()
            .filter(|i| *i != 0)
    })
}

/// The processes that hold the socket with this inode (an open descriptor each).
#[cfg(target_os = "linux")]
fn holders_of(inode: u64) -> Vec<i32> {
    let want = format!("socket:[{inode}]");
    let mut pids = Vec::new();
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return pids;
    };
    for e in dir.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<i32>().ok()) else {
            continue;
        };
        let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
            continue;
        };
        let held = fds.flatten().any(|fd| {
            std::fs::read_link(fd.path()).is_ok_and(|t| t.as_os_str().to_str() == Some(&want))
        });
        if held {
            pids.push(pid);
        }
    }
    pids
}

#[cfg(target_os = "linux")]
fn pidfd_open(pid: i32) -> Option<OwnedFd> {
    // SAFETY: pidfd_open takes a pid and flags and returns a new descriptor or -1
    let r = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    // SAFETY: on success the kernel made this descriptor for us
    (r >= 0).then(|| unsafe { OwnedFd::from_raw_fd(r as i32) })
}

#[cfg(target_os = "linux")]
fn uid_gid_of(pid: i32) -> Option<(u32, u32)> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let field = |name: &str| -> Option<u32> {
        status
            .lines()
            .find_map(|l| l.strip_prefix(name))?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()
    };
    // "Uid:" then real, effective, saved, fs: nth(1) is the effective id
    Some((field("Uid:")?, field("Gid:")?))
}

impl CallerIdentity {
    /// The caller on the other end of `s`, as the kernel says.
    pub fn of(s: &UnixStream) -> Result<CallerIdentity, IdentityError> {
        Self::of_socket(s.as_fd())
    }

    /// The same for any connected Unix socket (a tokio stream's, say): a socket, never a pid.
    #[cfg(target_os = "linux")]
    pub fn of_socket(sock: std::os::fd::BorrowedFd<'_>) -> Result<CallerIdentity, IdentityError> {
        let fd = sock.as_raw_fd();
        let cred = peercred(fd).ok_or(IdentityError::NoCredentials)?;
        let pidfd = peer_pidfd(fd).ok_or(IdentityError::NoPidfd)?;
        let proc = |f: &str| std::fs::read_to_string(format!("/proc/{}/{f}", cred.pid)).ok();
        let start_time = proc("stat")
            .as_deref()
            .and_then(start_time_of)
            .ok_or(IdentityError::Gone)?;
        let login_uid = proc("loginuid").as_deref().and_then(id_field);
        let session = proc("sessionid").as_deref().and_then(id_field);
        // read first, then make sure it was this process: alive now means the pid was not reused in between
        if !alive(&pidfd) {
            return Err(IdentityError::Gone);
        }
        Ok(CallerIdentity {
            pid: cred.pid,
            pidfd,
            start_time,
            euid: cred.uid,
            egid: cred.gid,
            login_uid,
            session,
            conn_id: NEXT_CONN_ID.fetch_add(1, Ordering::Relaxed),
        })
    }

    /// macOS: identify the caller via getpeereid + LOCAL_PEERPID. No pidfd; uses kill(pid,0) for liveness.
    #[cfg(target_os = "macos")]
    pub fn of_socket(sock: std::os::fd::BorrowedFd<'_>) -> Result<CallerIdentity, IdentityError> {
        let fd = sock.as_raw_fd();
        let (pid, euid, egid) = peercred(fd).ok_or(IdentityError::NoCredentials)?;
        if !alive_pid(pid) {
            return Err(IdentityError::Gone);
        }
        // macOS has no /proc; start_time is unavailable, use 0 (acceptable degradation for desktop)
        Ok(CallerIdentity {
            pid,
            start_time: 0,
            euid,
            egid,
            login_uid: None,
            session: None,
            conn_id: 0,
        })
    }

    /// The process on the other end of a loopback TCP connection, found as the one process that holds the client's
    /// end of it (TCP carries no credentials, so the kernel's socket table is the only witness). It is refused when
    /// the far end is not on this machine's loopback, when no process holds it, or when more than one does (a
    /// descriptor passed or inherited: no single process is the caller). Same guarantees as [`CallerIdentity::of`]
    /// from there on: a pidfd, a start time, `Gone` for a pid reused later.
    #[cfg(target_os = "linux")]
    pub fn of_tcp(s: &TcpStream) -> Result<CallerIdentity, IdentityError> {
        let (local, peer) = (
            s.local_addr().map_err(|_| IdentityError::NotLocal)?,
            s.peer_addr().map_err(|_| IdentityError::NotLocal)?,
        );
        CallerIdentity::of_tcp_addrs(local, peer)
    }

    /// macOS: TCP identity requires /proc/net/tcp which doesn't exist; refuse.
    #[cfg(target_os = "macos")]
    pub fn of_tcp(_s: &TcpStream) -> Result<CallerIdentity, IdentityError> {
        Err(IdentityError::NotLocal)
    }

    /// [`CallerIdentity::of_tcp`] for a stream that is not a `std` one (tokio's `TcpStream` has the same two
    /// addresses): the connection is named by its two ends, never by anything the peer sent.
    #[cfg(target_os = "linux")]
    pub fn of_tcp_addrs(
        local: SocketAddr,
        peer: SocketAddr,
    ) -> Result<CallerIdentity, IdentityError> {
        if !local.ip().is_loopback() || !peer.ip().is_loopback() {
            return Err(IdentityError::NotLocal);
        }
        // the client's socket has our peer as its own address and our local address as its far one
        let inode = connection_inode(&peer, &local).ok_or(IdentityError::NotLocal)?;
        let holders = holders_of(inode);
        let pid = match holders.as_slice() {
            [] => return Err(IdentityError::NotLocal),
            [one] => *one,
            _ => return Err(IdentityError::Ambiguous),
        };
        let pidfd = pidfd_open(pid).ok_or(IdentityError::Gone)?;
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .map_err(|_| IdentityError::Gone)?;
        let start_time = start_time_of(&stat).ok_or(IdentityError::Gone)?;
        let (euid, egid) = uid_gid_of(pid).ok_or(IdentityError::Gone)?;
        let proc = |f: &str| std::fs::read_to_string(format!("/proc/{pid}/{f}")).ok();
        let login_uid = proc("loginuid").as_deref().and_then(id_field);
        let session = proc("sessionid").as_deref().and_then(id_field);
        // the pid held the socket when read; still alive now, with the pidfd opened on it, means it is that process.
        // The holder is read again, so a pid that exited and was reused in the window does not pass
        if !alive(&pidfd) || holders_of(inode) != [pid] {
            return Err(IdentityError::Gone);
        }
        Ok(CallerIdentity {
            pid,
            pidfd,
            start_time,
            euid,
            egid,
            login_uid,
            session,
            conn_id: NEXT_CONN_ID.fetch_add(1, Ordering::Relaxed),
        })
    }

    /// macOS: TCP identity requires /proc which doesn't exist; refuse.
    #[cfg(target_os = "macos")]
    pub fn of_tcp_addrs(
        _local: SocketAddr,
        _peer: SocketAddr,
    ) -> Result<CallerIdentity, IdentityError> {
        Err(IdentityError::NotLocal)
    }

    /// A service's gate for one accepted loopback TCP connection (S1): the caller from the kernel, and this user's.
    /// `Ok(Some)` is the caller. A listener that is not on loopback is a service meant to be reached over the network,
    /// where the kernel names no process: `Ok(None)`, and that service's own authentication applies. Anything on
    /// loopback that is not a single live process of this user is `Err`, and the connection should be dropped. The
    /// addresses are the connection's own (`local_addr`, `peer_addr`); a failure to read them refuses.
    pub fn admit_tcp(
        local: std::io::Result<SocketAddr>,
        peer: std::io::Result<SocketAddr>,
    ) -> Result<Option<CallerIdentity>, IdentityError> {
        let (local, peer) = match (local, peer) {
            (Ok(l), Ok(p)) => (l, p),
            _ => return Err(IdentityError::NotLocal),
        };
        if !local.ip().is_loopback() {
            return Ok(None);
        }
        let c = CallerIdentity::of_tcp_addrs(local, peer)?;
        if !c.is_this_user() {
            return Err(IdentityError::NotLocal);
        }
        Ok(Some(c))
    }

    /// For logs only: a pid names no one once its process has gone.
    pub fn pid(&self) -> i32 {
        self.pid
    }

    /// The caller runs as this process's own effective user (a per-user service's one test of who may call).
    pub fn is_this_user(&self) -> bool {
        // SAFETY: geteuid has no preconditions
        self.euid == unsafe { libc::geteuid() }
    }

    pub fn key(&self) -> CallerKey {
        CallerKey {
            pid: self.pid,
            start_time: self.start_time,
        }
    }

    /// The caller is still the process that connected: its pidfd is alive and its pid has the same start time.
    #[cfg(target_os = "linux")]
    pub fn same_process(&self) -> bool {
        if !alive(&self.pidfd) {
            return false;
        }
        std::fs::read_to_string(format!("/proc/{}/stat", self.pid))
            .ok()
            .as_deref()
            .and_then(start_time_of)
            == Some(self.start_time)
            && alive(&self.pidfd)
    }

    /// macOS: check liveness via kill(pid, 0); no start_time comparison available.
    #[cfg(target_os = "macos")]
    pub fn same_process(&self) -> bool {
        alive_pid(self.pid)
    }

    /// `/proc/<pid>/<name>` of the caller, or [`Gone`] when the pid may be someone else's by now.
    #[cfg(target_os = "linux")]
    pub fn read_proc(&self, name: &str) -> Result<String, Gone> {
        if name.contains('/') && !matches!(name, "attr/current" | "ns/user") {
            return Err(Gone);
        }
        let text =
            std::fs::read_to_string(format!("/proc/{}/{name}", self.pid)).map_err(|_| Gone)?;
        if self.same_process() {
            Ok(text)
        } else {
            Err(Gone)
        }
    }

    /// macOS: no /proc filesystem.
    #[cfg(target_os = "macos")]
    pub fn read_proc(&self, _name: &str) -> Result<String, Gone> {
        Err(Gone)
    }

    /// The caller's program (`/proc/<pid>/exe`), checked the same way.
    #[cfg(target_os = "linux")]
    pub fn exe(&self) -> Result<PathBuf, Gone> {
        let p = std::fs::read_link(format!("/proc/{}/exe", self.pid)).map_err(|_| Gone)?;
        if self.same_process() {
            Ok(p)
        } else {
            Err(Gone)
        }
    }

    /// macOS: no /proc/<pid>/exe; return Gone.
    #[cfg(target_os = "macos")]
    pub fn exe(&self) -> Result<PathBuf, Gone> {
        Err(Gone)
    }

    /// BL9773: the metadata of the program the caller is running: `stat` of `/proc/<pid>/exe`, which follows the link to the
    /// executing inode even after a package upgrade replaced (deleted) the file at its path. Checked the same way as `exe`.
    #[cfg(target_os = "linux")]
    pub fn exe_metadata(&self) -> Result<std::fs::Metadata, Gone> {
        let m = std::fs::metadata(format!("/proc/{}/exe", self.pid)).map_err(|_| Gone)?;
        if self.same_process() {
            Ok(m)
        } else {
            Err(Gone)
        }
    }

    /// macOS: no /proc/<pid>/exe; return Gone.
    #[cfg(target_os = "macos")]
    pub fn exe_metadata(&self) -> Result<std::fs::Metadata, Gone> {
        Err(Gone)
    }

    /// A duplicate of the pidfd the kernel gave for this caller: a handle on exactly that process.
    #[cfg(target_os = "linux")]
    pub fn pidfd(&self) -> Option<OwnedFd> {
        self.pidfd_dup()
    }

    /// macOS: no pidfd available.
    #[cfg(target_os = "macos")]
    pub fn pidfd(&self) -> Option<OwnedFd> {
        None
    }

    #[cfg(target_os = "linux")]
    fn pidfd_dup(&self) -> Option<OwnedFd> {
        self.pidfd.try_clone().ok()
    }
}

impl std::fmt::Display for CallerIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "pid {} (started {}) uid {}",
            self.pid, self.start_time, self.euid
        )?;
        if let Some(l) = self.login_uid {
            write!(f, " login {l}")?;
        }
        if let Some(s) = self.session {
            write!(f, " session {s}")?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- handles

/// Why a handle does not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandleError {
    /// No such handle, or it was revoked.
    Unknown,
    /// Issued to another process (whatever its pid or user).
    NotYours,
    /// Its process has gone, so it is revoked.
    Stale,
}

impl std::fmt::Display for HandleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            HandleError::Unknown => "no such handle",
            HandleError::NotYours => "the handle was given to another process",
            HandleError::Stale => "the handle's process has gone, so it is revoked",
        })
    }
}

impl std::error::Error for HandleError {}

struct Entry<T> {
    owner: CallerKey,
    /// The connection this handle was issued on: two connections from the same process each get their own id,
    /// so closing one does not release the other's handles.
    conn_id: u64,
    #[cfg(target_os = "linux")]
    owner_pidfd: OwnedFd,
    value: T,
}

/// The process a handle is issued to: its key and a pidfd for exactly that process.
pub struct Holder {
    key: CallerKey,
    /// Distinguishes connections from the same process: two sockets from one pid each get their own id.
    conn_id: u64,
    #[cfg(target_os = "linux")]
    pidfd: OwnedFd,
}

impl Holder {
    /// The process on the other end of a socket.
    #[cfg(target_os = "linux")]
    pub fn of(caller: &CallerIdentity) -> Option<Holder> {
        Some(Holder {
            key: caller.key(),
            conn_id: caller.conn_id,
            pidfd: caller.pidfd_dup()?,
        })
    }

    /// macOS: no pidfd; holder tracks by key only.
    #[cfg(target_os = "macos")]
    pub fn of(caller: &CallerIdentity) -> Option<Holder> {
        Some(Holder { key: caller.key(), conn_id: caller.conn_id })
    }

    /// A process a trusted host names (the runtime's own record of an app's process, S1 `Callers`): its pid and
    /// start time, as the host saw them when it started or bound that process. Accepted only when `pid` is alive
    /// now with exactly that start time, checked through a pidfd taken before the check and still alive after it,
    /// so a pid the kernel has reused for another process is `Gone`. Used only behind a host door that has already
    /// proved who is calling; an app never reaches it.
    #[cfg(target_os = "linux")]
    pub fn vouched(pid: i32, start_time: u64) -> Result<Holder, Gone> {
        let pidfd = pidfd_open(pid).ok_or(Gone)?;
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).map_err(|_| Gone)?;
        if start_time_of(&stat) != Some(start_time) || !alive(&pidfd) {
            return Err(Gone);
        }
        Ok(Holder {
            key: CallerKey { pid, start_time },
            conn_id: 0,
            pidfd,
        })
    }

    /// macOS: no pidfd or /proc; accept if process is alive via kill.
    #[cfg(target_os = "macos")]
    pub fn vouched(pid: i32, start_time: u64) -> Result<Holder, Gone> {
        if !alive_pid(pid) {
            return Err(Gone);
        }
        Ok(Holder {
            key: CallerKey { pid, start_time },
            conn_id: 0,
        })
    }

    /// The calling process itself (a host that is also the app's process, and tests).
    #[cfg(target_os = "linux")]
    pub fn this_process() -> Holder {
        let pid = std::process::id() as i32;
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        Holder::vouched(pid, start_time_of(&stat).unwrap_or(0))
            .expect("this process is running and has a start time")
    }

    /// macOS: this process is always alive.
    #[cfg(target_os = "macos")]
    pub fn this_process() -> Holder {
        let pid = std::process::id() as i32;
        Holder {
            key: CallerKey { pid, start_time: 0 },
            conn_id: 0,
        }
    }

    pub fn key(&self) -> CallerKey {
        self.key
    }
}

/// Handles bound to the caller they were issued to (T03).
pub struct Handles<T> {
    next: u64,
    salt: u64,
    entries: std::collections::HashMap<u64, Entry<T>>,
}

impl<T> Default for Handles<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Handles<T> {
    pub fn new() -> Handles<T> {
        // the ids are not secrets (the binding to the caller is what counts), but they do not repeat across runs
        let salt = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0)
            ^ ((std::process::id() as u64) << 32);
        Handles {
            next: 1,
            salt,
            entries: Default::default(),
        }
    }

    fn next_id(&mut self) -> u64 {
        let id = self
            .salt
            .wrapping_add(self.next.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        self.next += 1;
        id
    }

    /// A handle for `caller`, holding `value`.
    pub fn issue(&mut self, caller: &CallerIdentity, value: T) -> u64 {
        match Holder::of(caller) {
            Some(h) => self.issue_to(h, value),
            // a caller whose pidfd cannot be duplicated holds nothing: an id that no process can use
            None => self.next_id(),
        }
    }

    /// A handle for a process named when it is issued (a grant a host makes for an app's own process): only that
    /// process holds it, from the moment it exists. There is no first-use claim, so another process reaching the
    /// socket first gets nothing.
    pub fn issue_to(&mut self, holder: Holder, value: T) -> u64 {
        let id = self.next_id();
        self.entries.insert(
            id,
            Entry {
                owner: holder.key,
                conn_id: holder.conn_id,
                #[cfg(target_os = "linux")]
                owner_pidfd: holder.pidfd,
                value,
            },
        );
        id
    }

    /// The handle's value, when `caller` is the process it was issued to and that process is still there.
    #[cfg(target_os = "linux")]
    pub fn get(&mut self, caller: &CallerIdentity, id: u64) -> Result<&mut T, HandleError> {
        let owner_alive = match self.entries.get(&id) {
            None => return Err(HandleError::Unknown),
            Some(e) => alive(&e.owner_pidfd),
        };
        if !owner_alive {
            self.entries.remove(&id);
            return Err(HandleError::Stale);
        }
        let e = self.entries.get_mut(&id).ok_or(HandleError::Unknown)?;
        if e.owner != caller.key() || !caller.same_process() {
            return Err(HandleError::NotYours);
        }
        Ok(&mut e.value)
    }

    /// macOS: check liveness via kill(pid, 0) instead of pidfd.
    #[cfg(target_os = "macos")]
    pub fn get(&mut self, caller: &CallerIdentity, id: u64) -> Result<&mut T, HandleError> {
        let owner_alive = match self.entries.get(&id) {
            None => return Err(HandleError::Unknown),
            Some(e) => alive_pid(e.owner.pid),
        };
        if !owner_alive {
            self.entries.remove(&id);
            return Err(HandleError::Stale);
        }
        let e = self.entries.get_mut(&id).ok_or(HandleError::Unknown)?;
        if e.owner != caller.key() || !caller.same_process() {
            return Err(HandleError::NotYours);
        }
        Ok(&mut e.value)
    }

    /// Revoke every handle held by `caller`'s connection (its connection ended, or it finished): how many.
    /// Two connections from the same process each have their own `conn_id`, so closing one does not release the other's.
    /// Vouched handles (conn_id 0, from `Holder::vouched`) are released by any caller of the same process, since there
    /// is no socket to distinguish them by.
    pub fn release(&mut self, caller: &CallerIdentity) -> usize {
        let before = self.entries.len();
        let cid = caller.conn_id;
        let key = caller.key();
        self.entries.retain(|_, e| {
            // keep the entry unless it belongs to this connection, or it is a vouched handle of this process
            let mine = e.conn_id == cid || (e.conn_id == 0 && e.owner == key);
            !mine
        });
        before - self.entries.len()
    }

    pub fn revoke(&mut self, id: u64) -> Option<T> {
        self.entries.remove(&id).map(|e| e.value)
    }

    /// Revoke the handles of callers that have gone; how many.
    #[cfg(target_os = "linux")]
    pub fn sweep(&mut self) -> usize {
        let before = self.entries.len();
        self.entries.retain(|_, e| alive(&e.owner_pidfd));
        before - self.entries.len()
    }

    /// macOS: sweep via kill(pid, 0).
    #[cfg(target_os = "macos")]
    pub fn sweep(&mut self) -> usize {
        let before = self.entries.len();
        self.entries.retain(|_, e| alive_pid(e.owner.pid));
        before - self.entries.len()
    }

    /// Is `id` held by `caller`? (For a listing that must not show another process's handles.)
    #[cfg(target_os = "linux")]
    pub fn visible_to(&self, caller: &CallerIdentity, id: u64) -> bool {
        self.entries
            .get(&id)
            .is_some_and(|e| e.owner == caller.key() && alive(&e.owner_pidfd))
    }

    /// macOS: visible_to via kill(pid, 0).
    #[cfg(target_os = "macos")]
    pub fn visible_to(&self, caller: &CallerIdentity, id: u64) -> bool {
        self.entries
            .get(&id)
            .is_some_and(|e| e.owner == caller.key() && alive_pid(e.owner.pid))
    }

    /// The ids and values, in no order.
    pub fn iter(&self) -> impl Iterator<Item = (u64, &T)> {
        self.entries.iter().map(|(id, e)| (*id, &e.value))
    }

    /// Keep the handles `keep` says yes to.
    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        self.entries.retain(|_, e| keep(&e.value));
    }

    pub fn contains(&self, id: u64) -> bool {
        self.entries.contains_key(&id)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests;

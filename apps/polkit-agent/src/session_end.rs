//! BL9931: the agent ends with its compositor.
//!
//! It opens a window only while it asks for a password, so it did not notice a compositor that went. When the session script was killed
//! before its clean-up (greetd restarted: every update of PC5), the agent, the loop that restarts it and the login session stayed for good.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

/// The compositor's socket in this environment; `None` outside a Wayland session.
pub fn socket(display: Option<&str>, runtime_dir: Option<&str>) -> Option<PathBuf> {
    let display = display.filter(|d| !d.is_empty())?;
    if display.starts_with('/') {
        return Some(display.into());
    }
    Some(Path::new(runtime_dir.filter(|d| !d.is_empty())?).join(display))
}

/// A descriptor that polls readable once the process that serves `socket` has ended. The connection is not kept: the compositor has no
/// idle client from it.
pub fn watch(socket: &Path) -> io::Result<OwnedFd> {
    let stream = UnixStream::connect(socket)?;
    let mut cred = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: `cred` and `len` describe a ucred, what SO_PEERCRED fills in.
    if unsafe { libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&mut cred as *mut libc::ucred).cast(), &mut len) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: pidfd_open takes a process id and flags and returns a new descriptor or -1.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, cred.pid, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the descriptor was just made and nothing else owns it.
    Ok(unsafe { OwnedFd::from_raw_fd(fd as i32) })
}

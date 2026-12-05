//! The compositor's capture door (`compositor-capture.sock`, capture.rs; the portal ops are answered by
//! compositor/src/portal_capture_door.rs): one JSON line out, one back. The compositor asks the person on its trusted
//! surface and takes the picture itself; this process only relays.
use serde_json::Value;
use std::path::{Path, PathBuf};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

/// Where the door is: `SANKASI_PORTAL_CAPTURE_SOCKET`, else `$XDG_RUNTIME_DIR/sankasi/compositor-capture.sock`.
pub fn default_path() -> Option<PathBuf> {
    sankasi_env::var_os("SANKASI_PORTAL_CAPTURE_SOCKET")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("sankasi/compositor-capture.sock")))
}

/// Send `request` and wait for the answer (the person may take a while: the door answers no after two minutes).
pub async fn call(path: &Path, request: &Value) -> Result<Value, String> {
    let conn = UnixStream::connect(path).await.map_err(|e| format!("the compositor's capture door is not there: {e}"))?;
    let (r, mut w) = conn.into_split();
    w.write_all(format!("{request}\n").as_bytes()).await.map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(r).read_line(&mut line).await.map_err(|e| e.to_string())?;
    serde_json::from_str(line.trim()).map_err(|e| format!("bad answer from the door: {e}"))
}

/// One message from a socket and the fd that came with it (SCM_RIGHTS), as the compositor's first reply of a `cast`.
#[cfg(feature = "pipewire")]
pub fn recv_with_fd(sock: &std::os::unix::net::UnixStream) -> std::io::Result<(Vec<u8>, Option<std::os::fd::OwnedFd>)> {
    use std::os::fd::{AsRawFd, FromRawFd, RawFd};
    let mut buf = vec![0u8; 1024];
    // SAFETY: one iovec over `buf` and a control buffer for one fd, both alive for the call
    unsafe {
        let mut iov = libc::iovec { iov_base: buf.as_mut_ptr() as *mut _, iov_len: buf.len() };
        let mut cbuf = vec![0u8; libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as u32) as usize];
        let mut msg: libc::msghdr = std::mem::zeroed();
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = cbuf.as_mut_ptr() as *mut _;
        msg.msg_controllen = cbuf.len() as _;
        let n = libc::recvmsg(sock.as_raw_fd(), &mut msg, libc::MSG_CMSG_CLOEXEC);
        if n < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut fd = None;
        let cm = libc::CMSG_FIRSTHDR(&msg);
        if !cm.is_null() && (*cm).cmsg_level == libc::SOL_SOCKET && (*cm).cmsg_type == libc::SCM_RIGHTS {
            let mut raw: RawFd = -1;
            std::ptr::copy_nonoverlapping(libc::CMSG_DATA(cm), &mut raw as *mut RawFd as *mut u8, std::mem::size_of::<RawFd>());
            fd = Some(std::os::fd::OwnedFd::from_raw_fd(raw));
        }
        buf.truncate(n as usize);
        Ok((buf, fd))
    }
}

//! Bound the initial socket connect as well as output-management dispatch.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::{
    io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{ffi::OsStrExt, net::UnixStream},
    },
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use wayland_client::Connection;

#[cfg(test)]
type TestConnector = Box<dyn Fn() -> io::Result<UnixStream>>;
#[cfg(test)]
thread_local! {
    static TEST_CONNECTOR: std::cell::RefCell<Option<TestConnector>> = const { std::cell::RefCell::new(None) };
}
/// Tests only: this thread connects through `connector` (its own socket pair to an in-process compositor) instead of the
/// environment, so no process-wide variable is needed (BL1728).
#[cfg(test)]
pub(crate) fn set_test_connector(connector: Option<TestConnector>) {
    TEST_CONNECTOR.with(|c| *c.borrow_mut() = connector);
}

pub(super) fn to_env() -> Result<Connection, String> {
    #[cfg(test)]
    if let Some(result) = TEST_CONNECTOR.with(|c| c.borrow().as_ref().map(|f| f())) {
        let stream = result.map_err(|e| format!("Display connection: {e}"))?;
        return Connection::from_socket(stream).map_err(|e| format!("Display connection: {e}"));
    }
    // The library consumes WAYLAND_SOCKET and sets CLOEXEC on that inherited
    // connected descriptor. Keep its exact ownership and validation semantics.
    if crate::tenv::var("WAYLAND_SOCKET").is_ok() {
        return Connection::connect_to_env().map_err(|e| format!("Display connection: {e}"));
    }
    let name = crate::tenv::var("WAYLAND_DISPLAY")
        .ok()
        .map(PathBuf::from)
        .ok_or("No display connection is available")?;
    let path = if name.is_absolute() {
        name
    } else {
        let root = crate::tenv::var("XDG_RUNTIME_DIR")
            .ok()
            .map(PathBuf::from)
            .filter(|root| root.is_absolute())
            .ok_or("No display runtime directory is available")?;
        root.join(name)
    };
    let stream = socket(&path, Duration::from_millis(100))
        .map_err(|e| format!("Display connection: {e}"))?;
    Connection::from_socket(stream).map_err(|e| format!("Display connection: {e}"))
}

pub(super) fn socket(path: &Path, timeout: Duration) -> io::Result<UnixStream> {
    let raw = unsafe {
        libc::socket(
            libc::AF_UNIX,
            libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
            0,
        )
    };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    let mut address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    address.sun_family = libc::AF_UNIX as _;
    let bytes = path.as_os_str().as_bytes();
    if bytes.contains(&0) || bytes.len() >= address.sun_path.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid display socket path",
        ));
    }
    for (destination, source) in address.sun_path.iter_mut().zip(bytes) {
        *destination = *source as _;
    }
    let length =
        (std::mem::offset_of!(libc::sockaddr_un, sun_path) + bytes.len() + 1) as libc::socklen_t;
    let connected = unsafe {
        libc::connect(
            fd.as_raw_fd(),
            &address as *const _ as *const libc::sockaddr,
            length,
        )
    };
    if connected < 0 {
        let error = io::Error::last_os_error();
        // AF_UNIX EAGAIN means a full listen backlog, not an established or
        // pending connection. Return immediately so the pane can use fallback
        // data; never hand an unconnected descriptor to the Wayland backend.
        if error.raw_os_error() != Some(libc::EINPROGRESS) {
            return Err(error);
        }
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "display connection timed out",
                ));
            }
            let mut poll = libc::pollfd {
                fd: fd.as_raw_fd(),
                events: libc::POLLOUT,
                revents: 0,
            };
            let ready = unsafe {
                libc::poll(
                    &mut poll,
                    1,
                    remaining.as_millis().clamp(1, i32::MAX as u128) as i32,
                )
            };
            if ready < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            if ready == 0 {
                continue;
            }
            let mut error: libc::c_int = 0;
            let mut size = std::mem::size_of_val(&error) as libc::socklen_t;
            if unsafe {
                libc::getsockopt(
                    fd.as_raw_fd(),
                    libc::SOL_SOCKET,
                    libc::SO_ERROR,
                    &mut error as *mut _ as *mut _,
                    &mut size,
                )
            } < 0
            {
                return Err(io::Error::last_os_error());
            }
            if error != 0 {
                return Err(io::Error::from_raw_os_error(error));
            }
            break;
        }
    }
    let stream = UnixStream::from(fd);
    stream.set_nonblocking(false)?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        ffi::OsString,
        io::{Read, Write},
        os::unix::{ffi::OsStringExt, net::UnixListener},
    };

    #[test]
    fn bl665_bounded_connect_preserves_normal_and_non_unicode_socket_paths() {
        let root = tempfile::tempdir().unwrap();
        for name in [
            OsString::from("wayland-0"),
            OsString::from_vec(b"wayland-\xff".to_vec()),
        ] {
            let path = root.path().join(name);
            let listener = UnixListener::bind(&path).unwrap();
            listener.set_nonblocking(true).unwrap();
            let mut client = socket(&path, Duration::from_millis(100)).unwrap();
            let (mut server, _) = listener.accept().unwrap();
            server
                .set_read_timeout(Some(Duration::from_secs(1)))
                .unwrap();
            client.write_all(b"live").unwrap();
            let mut bytes = [0; 4];
            server.read_exact(&mut bytes).unwrap();
            assert_eq!(&bytes, b"live");
            assert_ne!(
                unsafe { libc::fcntl(client.as_raw_fd(), libc::F_GETFD) } & libc::FD_CLOEXEC,
                0
            );
            assert_eq!(
                unsafe { libc::fcntl(client.as_raw_fd(), libc::F_GETFL) } & libc::O_NONBLOCK,
                0,
                "hand the Wayland backend the same blocking stream mode as connect_to_env"
            );
        }
    }
}

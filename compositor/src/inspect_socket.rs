//! DG3/DG12/DG15: a Unix socket at `$XDG_RUNTIME_DIR/sankasi/compositor.sock` that serves
//! the compositor's inspection report as JSON. Only created when `/etc/sankasi/test-input`
//! exists (the owner enables it with `sudo touch /etc/sankasi/test-input`). The socket is
//! mode 0600 so only the session user can connect. Each connection receives one full
//! inspect report JSON and is then closed.
//!
//! This is a diagnostic aid for PC checks; it is not part of the production desktop protocol.
//! The report content is built by the caller (main.rs) which has access to WaylandSocket;
//! this module only handles the Unix socket I/O.

use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;

/// BL1633: one connection to the telemetry stream: the events sent so far (a count of events ever recorded) and bytes the
/// peer has not yet taken.
struct Subscriber {
    stream: UnixStream,
    cursor: u64,
    pending: Vec<u8>,
}

/// A non-blocking listener for the inspect socket, or None when test-input is off.
pub struct InspectSocket {
    listener: UnixListener,
    path: PathBuf,
    /// BL1633: `telemetry.sock` beside it: every connection gets the telemetry ring as newline-delimited JSON, then each new event.
    stream_listener: Option<UnixListener>,
    stream_path: PathBuf,
    subscribers: Vec<Subscriber>,
}

/// BL1633: the most bytes held for a subscriber that is not reading; past it the subscriber is dropped.
const SUBSCRIBER_BACKLOG: usize = 1 << 20;

impl InspectSocket {
    /// Bind the inspect socket if `/etc/sankasi/test-input` exists. Returns None otherwise.
    pub fn bind_if_enabled() -> Option<Self> {
        if !std::path::Path::new("/etc/sankasi/test-input").exists() {
            return None;
        }
        let run = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/run/user/1000"));
        Self::bind_in(&run.join("sankasi"))
    }

    /// Bind the report socket and the telemetry stream socket in `dir`.
    pub fn bind_in(dir: &std::path::Path) -> Option<Self> {
        let _ = std::fs::create_dir_all(dir);
        let path = dir.join("compositor.sock");
        // Remove stale socket from a previous run.
        if path.exists() {
            let _ = std::fs::remove_file(&path);
        }
        let listener = match UnixListener::bind(&path) {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!(error = %e, "inspect socket: could not bind");
                return None;
            }
        };
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        if listener.set_nonblocking(true).is_err() {
            tracing::warn!("inspect socket: could not set non-blocking");
            return None;
        }
        tracing::info!(path = %path.display(), "inspect socket: listening (test-input enabled)");
        let stream_path = dir.join("telemetry.sock");
        let _ = std::fs::remove_file(&stream_path);
        let stream_listener = UnixListener::bind(&stream_path).ok().filter(|l| l.set_nonblocking(true).is_ok());
        if stream_listener.is_some() {
            let _ = std::fs::set_permissions(&stream_path, std::fs::Permissions::from_mode(0o600));
        }
        Some(Self { listener, path, stream_listener, stream_path, subscribers: Vec::new() })
    }

    /// BL1633: serve the telemetry stream: accept new subscribers, send each the events it has not had (as one JSON object per
    /// line), drop the ones that went away or stopped reading. Keeps `telemetry`'s subscriber count current, which is what
    /// makes it record. Cheap when nobody is connected: one non-blocking accept.
    pub fn pump_telemetry(&mut self, telemetry: &mut crate::telemetry::Telemetry) {
        if let Some(l) = &self.stream_listener {
            while let Ok((stream, _)) = l.accept() {
                if stream.set_nonblocking(true).is_ok() {
                    self.subscribers.push(Subscriber { stream, cursor: 0, pending: Vec::new() });
                }
            }
        }
        telemetry.set_subscribers(self.subscribers.len());
        if self.subscribers.is_empty() {
            return;
        }
        for sub in &mut self.subscribers {
            // a new subscriber starts at the oldest event the ring holds
            let (events, next) = telemetry.since(sub.cursor);
            for e in events {
                sub.pending.extend_from_slice(e.to_json().to_string().as_bytes());
                sub.pending.push(b'\n');
            }
            sub.cursor = next;
        }
        self.subscribers.retain_mut(|sub| {
            while !sub.pending.is_empty() {
                match sub.stream.write(&sub.pending) {
                    Ok(0) => return false,
                    Ok(n) => {
                        sub.pending.drain(..n);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => return false,
                }
            }
            sub.pending.len() <= SUBSCRIBER_BACKLOG
        });
        telemetry.set_subscribers(self.subscribers.len());
    }

    /// The telemetry stream's descriptor, so the idle wait wakes for a new subscriber.
    pub fn stream_wake_fd(&self) -> Option<std::os::fd::RawFd> {
        use std::os::unix::io::AsRawFd;
        self.stream_listener.as_ref().map(|l| l.as_raw_fd())
    }

    /// The listening descriptor, so the idle wait (D09) wakes when a PC check connects. Without it the loop skipped
    /// the socket while idle (SC3, 1d14b3cf) and every check reading it on a quiet desktop timed out (TB10, 25 Nov).
    pub fn wake_fd(&self) -> std::os::fd::RawFd {
        use std::os::unix::io::AsRawFd;
        self.listener.as_raw_fd()
    }

    /// Returns true when at least one client connection is pending on the socket.
    /// Use this to avoid building the expensive inspect report when nobody is listening;
    /// DG12 timed out because report generation blocked the event loop for >5 s on the test machine
    /// while no client was waiting, so the accept never happened within the check's deadline.
    pub fn has_pending(&self) -> bool {
        use std::os::unix::io::AsRawFd;
        let fd = self.listener.as_raw_fd();
        let mut pfd = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        // Non-blocking poll: returns immediately with POLLIN set when a connection is queued.
        unsafe { libc::poll(&mut pfd, 1, 0) > 0 && (pfd.revents & libc::POLLIN) != 0 }
    }

    /// Accept pending connections and serve the given report JSON. Non-blocking: returns
    /// immediately when no client is waiting. Called once per frame from the event loop.
    /// The `report_json` is built by the caller (which has access to WaylandSocket and state).
    pub fn poll(&self, report_json: &str) {
        loop {
            match self.listener.accept() {
                Ok((mut stream, _addr)) => {
                    // Serve the full report immediately without waiting for client data.
                    // DG12 PC check connects and reads without sending a request first;
                    // reading before writing would deadlock (server waits for client data,
                    // client waits for server data) and the check times out after 5 s.
                    // DG12: 5 s write timeout so large inspect reports on the test machine
                    // (many windows, deep a11y trees) are not truncated by a
                    // short deadline that causes the check to time out.
                    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(5)));
                    let _ = stream.write_all(report_json.as_bytes());
                    let _ = stream.flush();
                    // Close the stream so the client sees EOF and stops reading.
                    let _ = stream.shutdown(std::net::Shutdown::Write);
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
    }
}

impl Drop for InspectSocket {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_file(&self.stream_path);
    }
}

/// DG12: the inspect socket report bounds must stay within limits that keep
/// report generation under the PC check's 5 s read timeout. Full-depth trees
/// (max_depth 32, max_breadth 64) exceeded this on the test machine with many windows.
pub const INSPECT_SOCKET_MAX_DEPTH: u32 = 16;
pub const INSPECT_SOCKET_MAX_BREADTH: u32 = 32;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspect_socket_bounds_fit_dg12_timeout() {
        // The DG12 PC check reads the inspect socket with a 5 s timeout.
        // Report generation must complete well within that deadline even on
        // the test machine with many windows and deep accessibility trees. These bounds
        // were reduced from (32, 64) after DG12 timed out at the old values.
        assert!(
            INSPECT_SOCKET_MAX_DEPTH <= 16,
            "inspect socket max_depth must be ≤16 to avoid DG12 timeout; got {}",
            INSPECT_SOCKET_MAX_DEPTH
        );
        assert!(
            INSPECT_SOCKET_MAX_BREADTH <= 32,
            "inspect socket max_breadth must be ≤32 to avoid DG12 timeout; got {}",
            INSPECT_SOCKET_MAX_BREADTH
        );
    }
}

/// BL2052/BL1870: connect to a compositor's inspect socket and read its report (the compositor writes it and closes).
pub fn fetch(path: &std::path::Path) -> std::io::Result<serde_json::Value> {
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    let mut text = String::new();
    stream.read_to_string(&mut text)?;
    serde_json::from_str(&text).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

/// The default socket path of the running session.
pub fn default_path() -> PathBuf {
    let run = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/run/user/1000"));
    run.join("sankasi").join("compositor.sock")
}

//! BL2990: the kernel's uevents tell the compositor a monitor was plugged in or pulled out the moment it happens, so the connector scan
//! does not wait for its 2 s timer: the desktop has the new output within a few hundred milliseconds. The socket is the kernel's
//! NETLINK_KOBJECT_UEVENT group 1 (what udev reads); a message with `SUBSYSTEM=drm` and `HOTPLUG=1` (or a DRM device appearing or going)
//! is a connector change. The timer scan stays as the fallback where the socket cannot be opened.
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::time::{Duration, Instant};

/// After a connector change the scan runs this often for [`BURST`], because the monitor's modes appear a moment after its hot-plug line.
pub const BURST_EVERY: Duration = Duration::from_millis(150);
pub const BURST: Duration = Duration::from_millis(1500);

pub struct Uevent {
    fd: OwnedFd,
    /// BL3237: a GPU reset notice came in with the messages drained so far.
    gpu_reset: std::cell::Cell<bool>,
}

impl Uevent {
    /// The kernel's uevent socket, non-blocking. None where it cannot be opened (a sandbox, a container).
    pub fn open() -> Option<Uevent> {
        // SAFETY: plain socket(2) and bind(2) with a zeroed, then filled, sockaddr_nl
        unsafe {
            let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK, libc::NETLINK_KOBJECT_UEVENT);
            if fd < 0 {
                return None;
            }
            let fd = OwnedFd::from_raw_fd(fd);
            let mut addr: libc::sockaddr_nl = std::mem::zeroed();
            addr.nl_family = libc::AF_NETLINK as u16;
            addr.nl_groups = 1;
            let r = libc::bind(fd.as_raw_fd(), &addr as *const _ as *const libc::sockaddr, std::mem::size_of::<libc::sockaddr_nl>() as u32);
            (r == 0).then_some(Uevent { fd, gpu_reset: std::cell::Cell::new(false) })
        }
    }

    /// A socket that is not the kernel's (tests: one end of a datagram pair).
    pub fn from_fd(fd: OwnedFd) -> Uevent {
        Uevent { fd, gpu_reset: std::cell::Cell::new(false) }
    }

    pub fn raw_fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    /// BL3237: a GPU reset notice was among the messages drained since this was last asked (asking clears it).
    pub fn take_gpu_reset(&self) -> bool {
        self.gpu_reset.replace(false)
    }

    /// Read every message waiting; true when one of them is a DRM connector change.
    pub fn drain_drm_hotplug(&self) -> bool {
        let mut hit = false;
        let mut buf = [0u8; 8192];
        loop {
            // SAFETY: recv(2) into a stack buffer of the length given
            let n = unsafe { libc::recv(self.fd.as_raw_fd(), buf.as_mut_ptr() as *mut libc::c_void, buf.len(), libc::MSG_DONTWAIT) };
            if n <= 0 {
                return hit;
            }
            hit |= is_drm_hotplug(&buf[..n as usize]);
            if is_gpu_reset(&buf[..n as usize]) {
                self.gpu_reset.set(true);
            }
        }
    }
}

/// BL3237: the kernel's notice that the graphics engine was reset: `SUBSYSTEM=drm` with a `RESET=1` (i915) or `GPU_RESET=1` (amdgpu) property.
pub fn is_gpu_reset(msg: &[u8]) -> bool {
    let fields: Vec<&[u8]> = msg.split(|b| *b == 0).collect();
    let has = |k: &[u8]| fields.iter().any(|f| *f == k);
    has(b"SUBSYSTEM=drm") && (has(b"RESET=1") || has(b"GPU_RESET=1"))
}

/// A kernel uevent is `ACTION@DEVPATH\0KEY=VALUE\0...`. A monitor change is `SUBSYSTEM=drm` with `HOTPLUG=1`, or the `card` / connector
/// device itself added or removed.
pub fn is_drm_hotplug(msg: &[u8]) -> bool {
    let fields: Vec<&[u8]> = msg.split(|b| *b == 0).collect();
    let has = |k: &[u8]| fields.iter().any(|f| *f == k);
    if !has(b"SUBSYSTEM=drm") {
        return false;
    }
    has(b"HOTPLUG=1") || has(b"ACTION=add") || has(b"ACTION=remove")
}

/// Whether the connector scan runs now: when the fallback timer is up, when a uevent just came, or while a burst after one is still going
/// and its short timer is up.
pub fn scan_due(now: Instant, last_scan: Option<Instant>, kicked: bool, burst_until: Option<Instant>, every: Duration) -> bool {
    if kicked {
        return true;
    }
    let Some(last) = last_scan else { return true };
    let since = now.saturating_duration_since(last);
    if burst_until.is_some_and(|b| now < b) {
        return since >= BURST_EVERY;
    }
    since >= every
}

/// How long until the next scan the loop must wake for (during a burst only; the idle loop's own wake covers the 2 s timer).
pub fn wake_in(now: Instant, last_scan: Option<Instant>, burst_until: Option<Instant>) -> Option<Duration> {
    if !burst_until.is_some_and(|b| now < b) {
        return None;
    }
    let since = last_scan.map_or(BURST_EVERY, |l| now.saturating_duration_since(l));
    Some(BURST_EVERY.saturating_sub(since))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(parts: &[&str]) -> Vec<u8> {
        let mut v = Vec::new();
        for p in parts {
            v.extend_from_slice(p.as_bytes());
            v.push(0);
        }
        v
    }

    #[test]
    fn the_kernels_drm_hotplug_message_is_recognised_and_others_are_not() {
        assert!(is_drm_hotplug(&msg(&["change@/devices/pci0000:00/0000:00:02.0/drm/card0", "ACTION=change", "SUBSYSTEM=drm", "HOTPLUG=1", "CONNECTOR=92"])));
        assert!(is_drm_hotplug(&msg(&["add@/devices/x/drm/card1", "ACTION=add", "SUBSYSTEM=drm", "DEVNAME=/dev/dri/card1"])));
        assert!(!is_drm_hotplug(&msg(&["change@/devices/x/drm/card0", "ACTION=change", "SUBSYSTEM=drm", "LEASE=1"])), "a lease is not a monitor");
        assert!(!is_drm_hotplug(&msg(&["add@/devices/usb1", "ACTION=add", "SUBSYSTEM=usb"])));
        assert!(!is_drm_hotplug(b""));
        // a prefix of the key is not the key
        assert!(!is_drm_hotplug(&msg(&["ACTION=change", "SUBSYSTEM=drmx", "HOTPLUG=1"])));
    }

    #[test]
    fn a_message_on_the_socket_is_read_and_drained() {
        let mut fds = [0; 2];
        // SAFETY: a connected datagram pair
        assert_eq!(unsafe { libc::socketpair(libc::AF_UNIX, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0, fds.as_mut_ptr()) }, 0);
        let (a, b) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        let u = Uevent::from_fd(a);
        assert!(!u.drain_drm_hotplug(), "nothing yet");
        let send = |m: &[u8]| unsafe { libc::send(b.as_raw_fd(), m.as_ptr() as *const libc::c_void, m.len(), 0) };
        send(&msg(&["add@/devices/usb1", "SUBSYSTEM=usb"]));
        send(&msg(&["change@/x/drm/card0", "SUBSYSTEM=drm", "HOTPLUG=1"]));
        assert!(u.drain_drm_hotplug());
        assert!(!u.drain_drm_hotplug(), "drained");
    }

    #[test]
    fn a_uevent_scans_at_once_a_burst_scans_every_150_ms_and_otherwise_every_2_s() {
        let t0 = Instant::now();
        let every = Duration::from_secs(2);
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        // the plain timer
        assert!(!scan_due(at(1000), Some(t0), false, None, every));
        assert!(scan_due(at(2000), Some(t0), false, None, every));
        // a uevent: now, whatever the timer says: well inside 500 ms of the plug
        assert!(scan_due(at(10), Some(t0), true, None, every));
        // the burst after it: the monitor's modes may not be there yet
        let burst = Some(at(10) + BURST);
        assert!(!scan_due(at(100), Some(at(10)), false, burst, every));
        assert!(scan_due(at(170), Some(at(10)), false, burst, every));
        // after the burst the slow timer again
        assert!(!scan_due(at(2000), Some(at(1700)), false, burst, every));
        assert_eq!(wake_in(at(100), Some(at(10)), burst), Some(Duration::from_millis(60)));
        assert_eq!(wake_in(at(3000), Some(at(10)), burst), None);
    }
}

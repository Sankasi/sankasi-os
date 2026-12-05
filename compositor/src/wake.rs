//! D09: the main loop waits for events when idle. The doors (the consent service's, the folder picker's, Mesh's remote
//! control, screenshots) are threads that hand the loop their requests through channels; a channel does not wake a
//! `poll`. They call `poke()` after sending, and the loop waits on `fd()` too, so a request is looked at at once and
//! not at the end of the idle wait.
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::sync::OnceLock;

static EVENTFD: OnceLock<Option<OwnedFd>> = OnceLock::new();

fn efd() -> Option<&'static OwnedFd> {
    EVENTFD
        .get_or_init(|| {
            // SAFETY: eventfd(2) returns a new descriptor or -1
            let fd = unsafe { libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC) };
            // SAFETY: fd is a fresh descriptor that nothing else owns
            (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd) })
        })
        .as_ref()
}

/// The descriptor the main loop waits on (readable after a `poke`).
pub fn fd() -> Option<RawFd> {
    efd().map(|f| f.as_raw_fd())
}

/// Wake the main loop (from any thread). Cheap; many pokes before the loop looks are one wake.
pub fn poke() {
    if let Some(f) = efd() {
        let one: u64 = 1;
        // SAFETY: writes 8 bytes from a valid u64 to an eventfd
        unsafe {
            libc::write(f.as_raw_fd(), &one as *const u64 as *const libc::c_void, 8);
        }
    }
}

/// Reset it after the loop has been woken, so the next wait sleeps again.
pub fn drain() {
    if let Some(f) = efd() {
        let mut v: u64 = 0;
        // SAFETY: reads 8 bytes into a valid u64 from a non-blocking eventfd
        unsafe {
            libc::read(f.as_raw_fd(), &mut v as *mut u64 as *mut libc::c_void, 8);
        }
    }
}

/// D09: the idle wait. Sleep until one of `fds` is readable or `ms` have passed (a signal ends the wait early too).
/// Returns (anything woke it, something other than the poke descriptor at index `poke_from` and after did).
pub fn wait(fds: &[std::os::fd::RawFd], ms: i32, poke_from: usize) -> (bool, bool) {
    let mut p: Vec<libc::pollfd> = fds
        .iter()
        .map(|&fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        })
        .collect();
    // SAFETY: `p` is a valid array of `p.len()` pollfd structures for the duration of the call
    let n = unsafe { libc::poll(p.as_mut_ptr(), p.len() as libc::nfds_t, ms) };
    let by_device = p[..poke_from.min(p.len())].iter().any(|x| x.revents != 0);
    (n > 0, by_device)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the poke descriptor is one per process: the tests that use it take turns
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn the_idle_wait_says_whether_a_device_or_only_a_poke_woke_it() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        // two descriptors that stand for a client or a device, then the poke descriptor
        let mut a = [0i32; 2];
        // SAFETY: pipe2 fills two descriptors, closed below
        unsafe { libc::pipe2(a.as_mut_ptr(), libc::O_NONBLOCK) };
        let pk = fd().unwrap();
        drain();
        assert_eq!(wait(&[a[0], pk], 20, 1), (false, false), "a timeout");
        poke();
        assert_eq!(wait(&[a[0], pk], 1000, 1), (true, false), "a poke alone");
        drain();
        // SAFETY: writes one byte to the pipe's write end
        unsafe { libc::write(a[1], b"x".as_ptr() as *const libc::c_void, 1) };
        assert_eq!(wait(&[a[0], pk], 1000, 1), (true, true), "a device");
        // SAFETY: closing the two descriptors made above
        unsafe {
            libc::close(a[0]);
            libc::close(a[1]);
        }
    }

    #[test]
    fn a_poke_makes_the_descriptor_readable_and_drain_resets_it() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let fd = fd().unwrap();
        let ready = |ms| {
            let mut p = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: one valid pollfd
            unsafe { libc::poll(&mut p, 1, ms) > 0 }
        };
        drain();
        assert!(!ready(0));
        std::thread::spawn(poke).join().unwrap();
        assert!(ready(0));
        drain();
        assert!(!ready(0));
    }

    /// D09: an idle scene (five connected clients, none sending, no input) makes the loop wake once per idle wait and no more:
    /// every wait the loop makes ends by its timeout, and a client's connection descriptor stays unreadable until the client
    /// writes. Counted over a second with a 50 ms wait (a 250 ms wait in the compositor scales this to four wakes a second).
    #[test]
    fn an_idle_scene_of_five_clients_wakes_the_loop_only_by_the_idle_timeout() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let mut ends = Vec::new();
        let mut fds = Vec::new();
        for _ in 0..5 {
            let mut p = [0i32; 2];
            // SAFETY: socketpair fills two descriptors, closed below
            unsafe { libc::socketpair(libc::AF_UNIX, libc::SOCK_STREAM, 0, p.as_mut_ptr()) };
            fds.push(p[0]);
            ends.push(p[1]);
        }
        let from = fds.len();
        fds.push(fd().unwrap());
        drain();
        let start = std::time::Instant::now();
        let (mut passes, mut by_event) = (0u32, 0u32);
        while start.elapsed() < std::time::Duration::from_millis(1000) {
            let (woken, by_device) = wait(&fds, 50, from);
            passes += 1;
            by_event += u32::from(woken || by_device);
        }
        assert_eq!(by_event, 0, "nothing sent, so only the timeout ends a wait");
        assert!(passes <= 21, "{passes} wakes in a second for a 50 ms wait");
        // one client sends: that wait ends at once, by a device
        // SAFETY: writes one byte to a socket's other end
        unsafe { libc::write(ends[2], b"x".as_ptr() as *const libc::c_void, 1) };
        assert_eq!(wait(&fds, 1000, from), (true, true));
        for fd in fds[..from].iter().chain(ends.iter()) {
            // SAFETY: closing descriptors made above
            unsafe { libc::close(*fd) };
        }
    }
}

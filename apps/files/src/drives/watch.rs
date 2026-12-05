//! Off-thread discovery wakes idle Files through an eventfd, without pointer input.
use super::{udisks::Client, Drive};
use std::{
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
    sync::{mpsc, Arc},
    time::Duration,
};
pub struct Watch {
    wake: Arc<OwnedFd>,
    snapshots: mpsc::Receiver<Vec<Drive>>,
    refresh: mpsc::SyncSender<()>,
}
impl Watch {
    pub fn system() -> std::io::Result<Self> {
        Self::start(None, Duration::from_secs(1))
    }
    pub fn start(client: Option<Client>, interval: Duration) -> std::io::Result<Self> {
        let fd = unsafe { libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let wake = Arc::new(unsafe { OwnedFd::from_raw_fd(fd) });
        let (send, snapshots) = mpsc::channel();
        let (refresh, requests) = mpsc::sync_channel(1);
        let signal = wake.clone();
        std::thread::Builder::new()
            .name("files-udisks".into())
            .spawn(move || {
                let mut client = client;
                let mut previous: Option<Vec<Drive>> = None;
                loop {
                    if client.is_none() {
                        client = Client::system().ok();
                    }
                    let snapshot = match client.as_ref().map(Client::list) {
                        Some(Ok(drives)) => drives,
                        _ => {
                            client = None;
                            super::list_drives()
                        }
                    };
                    if previous.as_ref() != Some(&snapshot) {
                        previous = Some(snapshot.clone());
                        if send.send(snapshot).is_err() {
                            break;
                        }
                        let one = 1u64;
                        unsafe {
                            libc::write(signal.as_raw_fd(), &one as *const _ as *const _, 8);
                        }
                    }
                    match requests.recv_timeout(interval) {
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        _ => {}
                    }
                }
            })?;
        Ok(Self {
            wake,
            snapshots,
            refresh,
        })
    }
    pub fn fd(&self) -> RawFd {
        self.wake.as_raw_fd()
    }
    pub fn refresh(&self) {
        let _ = self.refresh.try_send(());
    }
    pub fn take(&self) -> Option<Vec<Drive>> {
        let mut count = 0u64;
        unsafe {
            libc::read(self.fd(), &mut count as *mut _ as *mut _, 8);
        }
        self.snapshots.try_iter().last()
    }
}

//! Background catalog download with a pollable wake-up descriptor for the UI.
use crate::store_core::catalog_cache::{CatalogCache, CatalogSnapshot};
use std::io::Write;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{self, Receiver};

pub struct CatalogRefresh {
    wake: UnixStream,
    result: Receiver<CatalogSnapshot>,
}

impl CatalogRefresh {
    pub fn start(cache: CatalogCache) -> std::io::Result<Self> {
        Self::start_with(move || cache.refresh())
    }

    /// The worker boundary also lets headless tests use the PackageKit fake.
    pub fn start_with(
        fetch: impl FnOnce() -> CatalogSnapshot + Send + 'static,
    ) -> std::io::Result<Self> {
        let (wake, mut sender) = UnixStream::pair()?;
        let (tx, result) = mpsc::channel();
        std::thread::Builder::new()
            .name("catalog-refresh".into())
            .spawn(move || {
                let snapshot = fetch();
                if tx.send(snapshot).is_ok() {
                    let _ = sender.write_all(&[1]);
                }
            })?;
        Ok(Self { wake, result })
    }

    pub fn fd(&self) -> RawFd {
        self.wake.as_raw_fd()
    }
    pub fn take_result(&self) -> Option<CatalogSnapshot> {
        self.result.try_recv().ok()
    }
}

/// Compute a monotonic deadline from the persisted successful catalog fetch.
/// Manual has no timer; reopening a fresh catalog does not reset its interval.
pub fn next_check(
    schedule: sankasi_updates::Schedule,
    last: Option<std::time::SystemTime>,
    wall: std::time::SystemTime,
    now: std::time::Instant,
) -> Option<std::time::Instant> {
    let interval = std::time::Duration::from_secs(schedule.interval_secs()?);
    let remaining = last
        .map(|last| interval.saturating_sub(wall.duration_since(last).unwrap_or_default()))
        .unwrap_or_default();
    Some(now + remaining)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn background_refresh_wakes_poll_and_delivers_real_cached_metadata() {
        use crate::store_core::catalog_cache::tests::{catalog, server};
        let directory = tempfile::tempdir().unwrap();
        let (url, server) = server(vec![Some(catalog("3"))]);
        let job = CatalogRefresh::start(CatalogCache {
            path: directory.path().join("catalog.gz"),
            url,
        })
        .unwrap();
        let start = Instant::now();
        let mut poll = libc::pollfd {
            fd: job.fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        assert_eq!(unsafe { libc::poll(&mut poll, 1, 5000) }, 1);
        let snapshot = job
            .take_result()
            .expect("poll wake must follow a published result");
        assert_eq!(snapshot.apps[0].version, "3");
        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(
            CatalogCache {
                path: directory.path().join("catalog.gz"),
                url: String::new()
            }
            .cached()
            .apps[0]
                .version,
            "3"
        );
        server.join().unwrap();
    }
}

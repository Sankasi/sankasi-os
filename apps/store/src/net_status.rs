//! BL3254: whether the computer is online, from NetworkManager's connectivity check (`CheckConnectivity`: 1 none, 2 portal, 3 limited, 4 full;
//! 0 unknown). The Store polls it off the window thread; the Reviews view reads the last answer. Unknown (no NetworkManager) decides nothing:
//! the reviews fall back to what their own request says. The check is behind `NetworkCheck` so the Store tests give it a fixture.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Connectivity {
    #[default]
    Unknown,
    None,
    Portal,
    Limited,
    Full,
}

impl Connectivity {
    pub fn from_nm(v: u32) -> Connectivity {
        match v {
            1 => Connectivity::None,
            2 => Connectivity::Portal,
            3 => Connectivity::Limited,
            4 => Connectivity::Full,
            _ => Connectivity::Unknown,
        }
    }

    fn to_u8(self) -> u8 {
        match self {
            Connectivity::Unknown => 0,
            Connectivity::None => 1,
            Connectivity::Portal => 2,
            Connectivity::Limited => 3,
            Connectivity::Full => 4,
        }
    }

    /// No way to the internet: nothing, behind a sign-in page, or a link that goes nowhere.
    pub fn is_offline(self) -> bool {
        matches!(self, Connectivity::None | Connectivity::Portal | Connectivity::Limited)
    }
}

pub trait NetworkCheck: Send + Sync {
    fn check(&self) -> Connectivity;
}

/// The real check: NetworkManager's `CheckConnectivity` over the system bus.
pub struct NetworkManagerCheck;

/// `busctl` prints `u 4` for a method that returns a u32.
pub fn parse_busctl(out: &str) -> Connectivity {
    let mut it = out.split_whitespace();
    match (it.next(), it.next().and_then(|v| v.parse::<u32>().ok())) {
        (Some("u"), Some(v)) => Connectivity::from_nm(v),
        _ => Connectivity::Unknown,
    }
}

impl NetworkCheck for NetworkManagerCheck {
    fn check(&self) -> Connectivity {
        let out = std::process::Command::new("busctl")
            .args(["--system", "call", "org.freedesktop.NetworkManager", "/org/freedesktop/NetworkManager", "org.freedesktop.NetworkManager", "CheckConnectivity"])
            .stdin(std::process::Stdio::null())
            .output();
        match out {
            Ok(o) if o.status.success() => parse_busctl(&String::from_utf8_lossy(&o.stdout)),
            _ => Connectivity::Unknown,
        }
    }
}

/// The last answer, shared with the polling thread.
#[derive(Clone, Default)]
pub struct NetMonitor {
    state: Arc<AtomicU8>,
}

impl NetMonitor {
    pub fn get(&self) -> Connectivity {
        Connectivity::from_nm(self.state.load(Ordering::Relaxed) as u32)
    }

    pub fn set(&self, c: Connectivity) {
        self.state.store(c.to_u8(), Ordering::Relaxed);
    }

    pub fn offline(&self) -> bool {
        self.get().is_offline()
    }

    /// Ask `check` now and every `every`; `on_change` runs when the answer changed (to wake the window).
    pub fn spawn(&self, check: Arc<dyn NetworkCheck>, every: std::time::Duration, on_change: impl Fn() + Send + 'static) {
        let me = self.clone();
        std::thread::spawn(move || loop {
            let c = check.check();
            if c != me.get() {
                me.set(c);
                on_change();
            }
            std::thread::sleep(every);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_manager_values_map_and_only_none_portal_and_limited_are_offline() {
        assert_eq!(parse_busctl("u 4\n"), Connectivity::Full);
        assert_eq!(parse_busctl("u 1"), Connectivity::None);
        assert_eq!(parse_busctl("u 3"), Connectivity::Limited);
        assert_eq!(parse_busctl("u 2"), Connectivity::Portal);
        assert_eq!(parse_busctl(""), Connectivity::Unknown);
        assert_eq!(parse_busctl("Failed to call method"), Connectivity::Unknown);
        assert!(!Connectivity::Full.is_offline() && !Connectivity::Unknown.is_offline());
        assert!([Connectivity::None, Connectivity::Portal, Connectivity::Limited].iter().all(|c| c.is_offline()));
    }

    #[test]
    fn the_monitor_follows_its_check_and_says_when_it_changed() {
        struct Fixture(std::sync::Mutex<Vec<Connectivity>>);
        impl NetworkCheck for Fixture {
            fn check(&self) -> Connectivity {
                let mut v = self.0.lock().unwrap();
                if v.len() > 1 { v.remove(0) } else { v[0] }
            }
        }
        let m = NetMonitor::default();
        assert_eq!(m.get(), Connectivity::Unknown);
        let (tx, rx) = std::sync::mpsc::channel();
        m.spawn(Arc::new(Fixture(std::sync::Mutex::new(vec![Connectivity::Full, Connectivity::None]))), std::time::Duration::from_millis(20), move || {
            let _ = tx.send(());
        });
        rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
        rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
        assert!(m.offline());
    }
}

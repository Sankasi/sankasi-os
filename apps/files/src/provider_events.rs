//! BL1765: provider events. Providers (a mounted share, an SFTP host, a drive, the index) emit typed events into one queue;
//! Files consumes them on its event loop: listings refresh, sidebar entries follow mounts, an expired sign-in shows an inline
//! "Sign in again" banner on that location (the view stays), and a rescan request reaches the index worker.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::model::FileModel;
use crate::network::Mount;
use crate::sidebar::Sidebar;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProviderEvent {
    Create(PathBuf),
    Modify(PathBuf),
    Delete(PathBuf),
    Move { from: PathBuf, to: PathBuf },
    Mount(Mount),
    Unmount(Mount),
    /// The provider's sign-in ran out for this location.
    AuthExpired(PathBuf),
    /// Contents under this folder changed behind Files' back: reindex just that scope.
    IndexRescan(PathBuf),
    /// BL1848: the person clicked "Open in Files" on a notification: show this folder.
    OpenLocation(PathBuf),
    /// BL2574: the person pressed Eject on a mounted drive's card: eject that drive, keeping the card (`card`) as the one that changes.
    EjectLocation { mount: PathBuf, card: u32 },
}

/// Where a provider adapter sends its events. Cloneable; safe to use from any thread.
#[derive(Clone)]
pub struct EventSink {
    tx: Sender<ProviderEvent>,
    wake: Arc<UnixStream>,
}

impl EventSink {
    pub fn emit(&self, e: ProviderEvent) {
        if self.tx.send(e).is_ok() {
            let _ = (&*self.wake).write(&[1]); // a full socket already wakes the loop
        }
    }
}

pub struct EventQueue {
    rx: Receiver<ProviderEvent>,
    wake: UnixStream,
}

pub fn channel_pair() -> (EventSink, EventQueue) {
    let (tx, rx) = channel();
    let (a, b) = UnixStream::pair().expect("socketpair");
    let _ = a.set_nonblocking(true);
    let _ = b.set_nonblocking(true);
    (EventSink { tx, wake: Arc::new(a) }, EventQueue { rx, wake: b })
}

impl EventQueue {
    pub fn fd(&self) -> RawFd {
        self.wake.as_raw_fd()
    }
    pub fn drain(&mut self) -> Vec<ProviderEvent> {
        let mut buf = [0u8; 256];
        while (&self.wake).read(&mut buf).is_ok_and(|n| n > 0) {}
        self.rx.try_iter().collect()
    }
}

/// How a person signs in again to a location: Ok means the provider accepted it.
pub type ReauthHook = Box<dyn Fn(&Path) -> Result<(), String>>;

impl FileModel {
    /// A sink providers can emit into.
    pub fn provider_sink(&self) -> EventSink {
        self.provider_sink.clone()
    }

    pub fn provider_fd(&self) -> RawFd {
        self.provider_queue.fd()
    }

    /// Apply every queued event. Returns whether anything visible changed (the loop then redraws).
    pub fn pump_provider_events(&mut self, sidebar: &mut Sidebar) -> bool {
        let events = self.provider_queue.drain();
        let mut changed = false;
        for e in events {
            changed |= self.apply_provider_event(e, sidebar);
        }
        changed
    }

    fn apply_provider_event(&mut self, e: ProviderEvent, sidebar: &mut Sidebar) -> bool {
        let here = self.current_path_str().to_string();
        let in_here = |p: &Path| p.parent().is_some_and(|d| d == Path::new(&here));
        match e {
            ProviderEvent::Create(p) | ProviderEvent::Modify(p) | ProviderEvent::Delete(p) => {
                if in_here(&p) || p == Path::new(&here) {
                    self.refresh();
                    return true;
                }
                false
            }
            ProviderEvent::Move { from, to } => {
                if in_here(&from) || in_here(&to) {
                    self.refresh();
                    return true;
                }
                false
            }
            ProviderEvent::Mount(m) => {
                // a mount that comes back is signed in again
                self.auth_expired.retain(|l| !l.starts_with(&m.path) && !m.path.starts_with(l));
                let _ = crate::network::remember(&m);
                sidebar.refresh_drives();
                true
            }
            ProviderEvent::Unmount(m) => {
                let _ = crate::network::forget(&m);
                sidebar.refresh_drives();
                if Path::new(&here).starts_with(&m.path) {
                    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
                    self.navigate_to(&home.to_string_lossy());
                    self.op_notice = Some(format!("\u{201c}{}\u{201d} was disconnected.", m.label));
                }
                true
            }
            ProviderEvent::AuthExpired(loc) => {
                if !self.auth_expired.contains(&loc) {
                    self.auth_expired.push(loc);
                }
                true
            }
            ProviderEvent::OpenLocation(p) => {
                if p.is_dir() {
                    self.navigate_to(&p.to_string_lossy());
                    return true;
                }
                false
            }
            ProviderEvent::EjectLocation { mount, card } => {
                match sidebar.drive_at(&mount) {
                    Some(drive) => {
                        self.eject_drive_flow_card(&drive, Some(card));
                        true
                    }
                    None => false,
                }
            }
            ProviderEvent::IndexRescan(scope) => {
                if let Some(svc) = self.index_override.clone().or_else(crate::index_service::global) {
                    svc.request_rescan(&scope);
                }
                false
            }
        }
    }

    /// The inline banner for the folder being shown, when its provider's sign-in expired.
    pub fn auth_banner(&self) -> Option<String> {
        let here = Path::new(self.current_path_str());
        let loc = self.auth_expired.iter().find(|l| here.starts_with(l))?;
        let name = loc.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| loc.to_string_lossy().to_string());
        Some(format!("Your sign-in to \u{201c}{name}\u{201d} expired. The view is kept; files here may be out of date."))
    }

    /// "Sign in again": runs the provider's sign-in; on success the banner goes and the listing is refreshed.
    pub fn sign_in_again(&mut self) {
        let here = PathBuf::from(self.current_path_str());
        let Some(loc) = self.auth_expired.iter().find(|l| here.starts_with(l)).cloned() else { return };
        let result = match &self.reauth_hook {
            Some(h) => h(&loc),
            None => {
                // the system mount service asks for the credentials again
                match crate::network::connections().into_iter().find(|m| loc.starts_with(&m.path)) {
                    Some(m) => {
                        self.open_network();
                        if let Some(crate::dialogs::ActiveDialog::Network(d)) = self.active_dialog.as_mut() {
                            d.address = m.uri;
                        }
                        return;
                    }
                    None => Err("Reconnect from Connect to Server".to_string()),
                }
            }
        };
        match result {
            Ok(()) => {
                self.auth_expired.retain(|l| *l != loc);
                self.error_message = None;
                self.refresh();
            }
            Err(e) => self.error_message = Some(format!("Could not sign in again: {e}")),
        }
    }
}

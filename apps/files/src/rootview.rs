//! BL1994 / BL1995: Browse as administrator through the privileged helper (`org.sankasi.FilesHelper1`). The helper asks
//! polkit; Files shows what it lists in the current view under the Root mode banner (BL1917), page after page without
//! blocking, and nothing in that view can write. Cancelling the authentication leaves the view as it was. The banner's
//! timer is the authorisation's own: five minutes from the grant, as polkit keeps it.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::model::FileModel;
use crate::rootmode::{self, RootSession};
use crate::model::Entry;
use sankasi_files_helper::{Client, ClientError, Page, PAGE_MAX};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::SystemTime;

/// The elevated listing being shown.
#[derive(Clone, Debug)]
pub struct RootView {
    pub path: PathBuf,
    pub total: u64,
    pub loaded: u64,
}

/// A call to the helper in flight (one page at a time).
pub struct RootCall {
    rx: Receiver<Result<Page, ClientError>>,
    cancel: Arc<AtomicBool>,
    path: PathBuf,
    /// Pages after the first are appended to the view; the first replaces the listing.
    first: bool,
}

#[cfg(test)]
thread_local! {
    /// Tests: the private bus the helper is on.
    pub(crate) static TEST_BUS: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

fn bus_address() -> Option<String> {
    #[cfg(test)]
    return TEST_BUS.with(|b| b.borrow().clone());
    #[cfg(not(test))]
    None
}

fn spawn_page(path: PathBuf, offset: u64, first: bool) -> RootCall {
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let (p2, address) = (path.clone(), bus_address());
    std::thread::spawn(move || {
        let _ = tx.send(Client::connect(address.as_deref()).and_then(|c| c.list_dir(&p2, offset, PAGE_MAX)));
    });
    RootCall { rx, cancel, path, first }
}

fn entry_of(dir: &std::path::Path, e: &sankasi_files_helper::EntryInfo) -> Entry {
    let is_dir = e.kind == "dir";
    Entry { name: e.name.clone(), path: dir.join(&e.name), is_dir, size: e.size, modified: SystemTime::UNIX_EPOCH, mime: if is_dir { "inode/directory".into() } else { mime_guess::from_path(&e.name).first().map(|m| m.to_string()).unwrap_or_else(|| "application/octet-stream".into()) } }
}

impl FileModel {
    /// The context action: ask the helper for the selected folder. Network and removable places are refused first.
    pub fn browse_as_root(&mut self) {
        let Some(path) = self.selected_entries().first().filter(|e| e.is_dir).map(|e| e.path.clone()) else { return };
        if let Err(rootmode::Refusal::Location(label)) = rootmode::check_location(&path) {
            self.error_message = Some(format!("Administrator browsing is not available on {label}."));
            return;
        }
        self.error_message = None;
        self.root_call = Some(spawn_page(path, 0, true));
    }

    pub fn root_pending(&self) -> bool {
        self.root_call.is_some()
    }

    /// Collect a page from the helper (the window loop calls this); `now` is the clock for the banner.
    pub fn poll_root(&mut self, now: u64) -> bool {
        let Some(call) = self.root_call.as_ref() else { return false };
        let result = match call.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err(ClientError::Transport("the call ended".into())),
        };
        let call = self.root_call.take().unwrap();
        if call.cancel.load(Ordering::SeqCst) {
            return true;
        }
        match result {
            Ok(page) => {
                let new: Vec<Entry> = page.entries.iter().map(|e| entry_of(&call.path, e)).collect();
                if call.first {
                    self.enter_root_view(&call.path, new, &page, now);
                } else if let Some(v) = self.root_view.as_mut() {
                    v.loaded += new.len() as u64;
                    self.append_root_entries(new);
                }
                if let Some(next) = page.next {
                    self.root_call = Some(spawn_page(call.path.clone(), next, false));
                }
            }
            // the person dismissed the prompt: the previous view stays exactly as it was
            Err(ClientError::Cancelled) => {}
            Err(ClientError::Unavailable) => self.error_message = Some("Administrator browsing is not installed on this system.".into()),
            Err(ClientError::Service { name, message }) => {
                // BL2463: permission denied shows a toast with a polkit retry action.
                if name == "NotAuthorized" {
                    let _ = crate::notify::permission_denied_with_retry("sankasi-files --browse-root");
                }
                self.error_message = Some(match name.as_str() {
                    "NotAuthorized" => "Administrator access was not authorised.".to_string(),
                    "CallerRefused" => "Administrator browsing refused this application.".to_string(),
                    _ => format!("Could not browse as administrator: {message}"),
                })
            }
            Err(ClientError::Transport(e)) => self.error_message = Some(format!("Could not browse as administrator: {}", crate::ops::redact(&e))),
            Err(ClientError::Stopped) => {}
        }
        true
    }

    fn enter_root_view(&mut self, path: &std::path::Path, entries: Vec<Entry>, page: &Page, now: u64) {
        self.show_root_listing(path, entries);
        self.root_view = Some(RootView { path: path.to_path_buf(), total: page.total, loaded: page.entries.len() as u64 });
        self.root_session = Some(RootSession::granted(format!("browsing {} as administrator", path.display()), path.to_path_buf(), now, page.auth_valid_secs));
    }

    /// Leave the elevated view (navigation, expiry, Escape on the banner).
    pub fn end_root_view(&mut self) {
        self.root_view = None;
        self.root_session = None;
        if let Some(c) = self.root_call.take() {
            c.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// Whether the elevated view is showing: nothing may be written, renamed, moved or deleted in it.
    pub fn root_read_only(&self) -> bool {
        self.root_view.is_some()
    }

    /// The refusal every write path gives while the elevated view is showing.
    pub(crate) fn refuse_in_root_view(&mut self) -> bool {
        if self.root_read_only() {
            self.error_message = Some("Administrator browsing is read-only: nothing can be changed here.".into());
            true
        } else {
            false
        }
    }
}

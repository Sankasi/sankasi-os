//! BL1933-BL1939 in the Files app: cloud accounts (WebDAV) as places, their files as availability-tracked rows (Online only,
//! Syncing, Available offline), placeholders that open on demand with progress and a Cancel, conflicts, quota, and the sync
//! pause / metered rules. The provider itself is `sankasi-files-cloud`; this is how the window reaches it. Visuals are
//! design-pending.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::availability::{Availability, AvailabilityProvider};
use crate::dialogs::{PanelDialog, PanelLine, Tone};
use sankasi_files_cloud::{Availability as Av, CloudProvider, Network, NetworkManager};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

thread_local! {
    static PROVIDERS: RefCell<Vec<Arc<CloudProvider>>> = const { RefCell::new(Vec::new()) };
    static QUOTA: RefCell<HashMap<String, (std::time::Instant, String)>> = RefCell::new(HashMap::new());
    /// The connection check of this window (a test sets its own; worker threads are handed the one in force when they start).
    static NETWORK: RefCell<Option<Arc<dyn Network + Send + Sync>>> = const { RefCell::new(None) };
}

static CONFLICTS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static SYNC_RUNNING: AtomicBool = AtomicBool::new(false);
static PENDING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static REFRESHED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// The connection check: NetworkManager's metered flag, or a test's stand-in.
pub fn network() -> Arc<dyn Network + Send + Sync> {
    NETWORK.with(|n| n.borrow().clone()).unwrap_or_else(|| Arc::new(NetworkManager))
}

pub fn set_network(n: Option<Arc<dyn Network + Send + Sync>>) {
    NETWORK.with(|c| *c.borrow_mut() = n);
}

pub fn providers() -> Vec<Arc<CloudProvider>> {
    PROVIDERS.with(|p| p.borrow().clone())
}

/// Register an account's provider with the window (availability states, capabilities, places).
pub fn register(p: Arc<CloudProvider>) {
    PROVIDERS.with(|v| v.borrow_mut().push(p.clone()));
    crate::availability::register(Rc::new(CloudAvail(p)));
}

pub fn clear() {
    PROVIDERS.with(|v| v.borrow_mut().clear());
    QUOTA.with(|q| q.borrow_mut().clear());
    CONFLICTS.lock().unwrap().clear();
    crate::availability::clear();
}

/// Open the saved accounts at start (their secrets come from the secret service).
pub fn load_accounts() {
    let accounts = sankasi_files_cloud::Accounts::standard(None, None);
    for a in accounts.list() {
        if let Some(p) = accounts.provider(&a, &sankasi_files_cloud::SecretTool) {
            register(Arc::new(p));
        }
    }
}

pub fn provider_for(path: &Path) -> Option<Arc<CloudProvider>> {
    PROVIDERS.with(|v| v.borrow().iter().find(|p| path.starts_with(p.tree_dir())).cloned())
}

pub fn covers(path: &Path) -> bool {
    provider_for(path).is_some()
}

/// The sidebar rows of the accounts: (label, folder).
pub fn places() -> Vec<(String, PathBuf)> {
    providers().iter().map(|p| (format!("Cloud: {}", p.account.id), p.tree_dir())).collect()
}

/// Going into a cloud folder lists it from the server first (a conditional request), so the placeholders are current.
pub fn on_enter(path: &Path) {
    if let Some(p) = provider_for(path) {
        if let Some(rel) = p.rel_of(path) {
            // the request runs on a worker thread: the window keeps working and reloads the folder when the list arrives
            PENDING.fetch_add(1, Ordering::SeqCst);
            let path = path.to_path_buf();
            std::thread::spawn(move || {
                let _ = p.refresh(&rel);
                REFRESHED.lock().unwrap().push(path);
                PENDING.fetch_sub(1, Ordering::SeqCst);
            });
        }
    }
}

/// Folder listings in flight.
pub fn pending() -> usize {
    PENDING.load(Ordering::SeqCst)
}

/// Whether the listing of `path` has arrived since it was asked for (consumed by the call).
pub fn take_refreshed(path: &Path) -> bool {
    let mut v = REFRESHED.lock().unwrap();
    let before = v.len();
    v.retain(|p| p != path);
    v.len() != before
}

struct CloudAvail(Arc<CloudProvider>);

impl AvailabilityProvider for CloudAvail {
    fn name(&self) -> String {
        format!("the cloud account {}", self.0.account.id)
    }
    fn covers(&self, path: &Path) -> bool {
        path.starts_with(self.0.tree_dir()) && path != self.0.tree_dir()
    }
    fn state(&self, path: &Path) -> Availability {
        match self.0.rel_of(path).map(|r| self.0.state(&r)) {
            Some(Av::Syncing) => Availability::Syncing,
            Some(Av::AvailableOffline) => Availability::AvailableOffline,
            _ => Availability::OnlineOnly,
        }
    }
    fn make_offline(&self, path: &Path) -> Result<(), String> {
        let rel = self.0.rel_of(path).ok_or("Not in this account.")?;
        self.0.pin(&rel);
        let p = self.0.clone();
        let net = network();
        std::thread::spawn(move || { p.run_queue(&*net); });
        Ok(())
    }
    fn free_up(&self, path: &Path) -> Result<(), String> {
        let rel = self.0.rel_of(path).ok_or("Not in this account.")?;
        self.0.free_up(&rel);
        Ok(())
    }
}

// ---- quota ----------------------------------------------------------------------------------------------------------

/// Decimal sizes the way a storage plan states them: "5 GB", "1.5 GB".
pub fn size_text(bytes: u64) -> String {
    let (v, unit) = if bytes >= 1_000_000_000 { (bytes as f64 / 1e9, "GB") } else if bytes >= 1_000_000 { (bytes as f64 / 1e6, "MB") } else { (bytes as f64 / 1e3, "kB") };
    if (v - v.round()).abs() < 0.05 { format!("{} {unit}", v.round() as u64) } else { format!("{v:.1} {unit}") }
}

/// "5 GB used of 15 GB" for the account `path` is in (read from the provider, kept for five minutes).
pub fn quota_text(path: &Path) -> Option<String> {
    let p = provider_for(path)?;
    let id = p.account.id.clone();
    if let Some((t, text)) = QUOTA.with(|q| q.borrow().get(&id).cloned()) {
        if t.elapsed().as_secs() < 300 { return Some(text); }
    }
    let q = p.quota().ok()?;
    let text = format!("{} used of {}", size_text(q.used), size_text(q.used + q.available));
    QUOTA.with(|c| c.borrow_mut().insert(id, (std::time::Instant::now(), text.clone())));
    Some(text)
}

// ---- opening a placeholder on demand ---------------------------------------------------------------------------------

pub enum Msg {
    Progress(u64, u64),
    Done(Result<PathBuf, String>),
    NeedsMeteredConfirmation,
}

pub struct CloudOpen {
    pub provider: Arc<CloudProvider>,
    pub path: PathBuf,
    pub name: String,
    pub cancel: Arc<AtomicBool>,
    pub rx: mpsc::Receiver<Msg>,
    pub progress: (u64, u64),
    /// Waiting for the person to accept a metered download.
    pub asking: bool,
    pub size: u64,
}

impl CloudOpen {
    /// Start downloading `path` (a placeholder) on a worker thread.
    pub fn start(path: &Path, confirmed: bool) -> Option<CloudOpen> {
        let provider = provider_for(path)?;
        let rel = provider.rel_of(path)?;
        let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (p, c) = (provider.clone(), cancel.clone());
        let net = network();
        std::thread::spawn(move || {
            let txp = tx.clone();
            let r = p.open(&rel, &*net, confirmed, &c, &mut |d, t| { let _ = txp.send(Msg::Progress(d, t)); });
            let _ = tx.send(match r {
                Ok(path) => Msg::Done(Ok(path)),
                Err(sankasi_files_cloud::OpenError::NeedsMeteredConfirmation) => Msg::NeedsMeteredConfirmation,
                Err(sankasi_files_cloud::OpenError::Download(sankasi_files_cloud::DownloadError::Cancelled)) => Msg::Done(Err(String::new())),
                Err(e) => Msg::Done(Err(format!("{e:?}"))),
            });
        });
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Some(CloudOpen { provider, path: path.to_path_buf(), name, cancel, rx, progress: (0, size), asking: false, size })
    }

    pub fn panel(&self) -> PanelDialog {
        if self.asking {
            return PanelDialog {
                title: format!("Download {}?", self.name),
                lines: vec![
                    PanelLine { text: "This connection is metered; downloading uses data.".into(), tone: Tone::Normal, action: None },
                    PanelLine { text: format!("{} ({})", self.name, size_text(self.size)), tone: Tone::Muted, action: None },
                ],
                footer: vec![("Download anyway".into(), crate::controls::Act::CloudConfirmMetered)],
            };
        }
        let (d, t) = self.progress;
        let pct = if t > 0 { d * 100 / t } else { 0 };
        PanelDialog {
            title: format!("Downloading {}", self.name),
            lines: vec![PanelLine { text: format!("{pct}% of {}", size_text(t)), tone: Tone::Normal, action: None }],
            footer: vec![("Cancel".into(), crate::controls::Act::CloudCancel)],
        }
    }
}

// ---- background sync, conflicts --------------------------------------------------------------------------------------

/// One pass over every account: run the queue and sync the pinned files; conflicts are left for the person.
pub fn sync_pass() {
    for p in providers() {
        p.run_queue(&*network());
        for rel in p.pinned_files() {
            if let Ok(sankasi_files_cloud::SyncOutcome::Conflict) = p.sync(&rel) {
                let mut c = CONFLICTS.lock().unwrap();
                if !c.iter().any(|(a, r)| *a == p.account.id && *r == rel) { c.push((p.account.id.clone(), rel)); }
            }
        }
    }
}

/// Run a pass on a worker thread unless one is already running.
pub fn sync_in_background() {
    if SYNC_RUNNING.swap(true, Ordering::SeqCst) { return; }
    let ps = providers();
    let net = network();
    std::thread::spawn(move || {
        for p in ps {
            p.run_queue(&*net);
            for rel in p.pinned_files() {
                if let Ok(sankasi_files_cloud::SyncOutcome::Conflict) = p.sync(&rel) {
                    let mut c = CONFLICTS.lock().unwrap();
                    if !c.iter().any(|(a, r)| *a == p.account.id && *r == rel) { c.push((p.account.id.clone(), rel)); }
                }
            }
        }
        SYNC_RUNNING.store(false, Ordering::SeqCst);
    });
}

pub fn take_conflict() -> Option<(String, String)> {
    let mut c = CONFLICTS.lock().unwrap();
    if c.is_empty() { None } else { Some(c.remove(0)) }
}

pub fn conflict_panel(id: &str, rel: &str) -> PanelDialog {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    PanelDialog {
        title: "Sync conflict".into(),
        lines: vec![
            PanelLine { text: format!("{name} changed here and online."), tone: Tone::Normal, action: None },
            PanelLine { text: "Nothing was overwritten. Keep both saves your version as a conflicted copy next to the online one.".into(), tone: Tone::Muted, action: None },
        ],
        footer: vec![("Keep both".into(), crate::controls::Act::CloudKeepBoth(id.to_string(), rel.to_string()))],
    }
}

pub fn keep_both(id: &str, rel: &str) -> Result<String, String> {
    let p = providers().into_iter().find(|p| p.account.id == id).ok_or("No such account.")?;
    p.keep_both(rel).map_err(|e| e.message())
}

// ---- the Cloud sync view ----------------------------------------------------------------------------------------------

pub fn sync_panel() -> PanelDialog {
    let mut lines = Vec::new();
    let mut footer = Vec::new();
    let ps = providers();
    if ps.is_empty() {
        lines.push(PanelLine { text: "No cloud accounts. Add one in Settings, Users, Online accounts.".into(), tone: Tone::Muted, action: None });
    }
    let metered = network().metered();
    for p in &ps {
        let quota = quota_text(&p.tree_dir()).unwrap_or_else(|| "quota unavailable".into());
        lines.push(PanelLine { text: format!("{} \u{b7} {quota}", p.account.id), tone: Tone::Normal, action: None });
        let state = if p.paused() { "Sync is paused".to_string() } else if metered && !p.allow_metered() { "Background downloads wait: this connection is metered".to_string() } else { format!("{} waiting to download", p.queued().len()) };
        lines.push(PanelLine { text: format!("   {state}"), tone: Tone::Muted, action: None });
        for h in p.history().iter().rev().take(4) {
            lines.push(PanelLine { text: format!("   {} \u{b7} {}", h.kind, h.rel), tone: Tone::Muted, action: None });
        }
        footer.push((if p.paused() { "Resume sync".to_string() } else { "Pause sync".to_string() }, crate::controls::Act::CloudPause(p.account.id.clone())));
        if metered {
            footer.push((if p.allow_metered() { "Stop using metered".to_string() } else { "Allow on metered".to_string() }, crate::controls::Act::CloudAllowMetered(p.account.id.clone())));
        }
    }
    PanelDialog { title: "Cloud sync".into(), lines, footer }
}

pub fn set_paused(id: &str, on: bool) {
    if let Some(p) = providers().into_iter().find(|p| p.account.id == id) { p.set_paused(on); }
}

pub fn toggle_pause(id: &str) {
    if let Some(p) = providers().into_iter().find(|p| p.account.id == id) { p.set_paused(!p.paused()); }
}

pub fn toggle_allow_metered(id: &str) {
    if let Some(p) = providers().into_iter().find(|p| p.account.id == id) { p.set_allow_metered(!p.allow_metered()); }
}

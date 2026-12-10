//! BL1675: extension capability manifests (files-browser-ux.txt p.23). An extension declares what it may do (read, write,
//! network, thumbnails, actions) and where it appears (preview, inspector, context action, location). The host grants only
//! what was declared: every call an extension makes goes through `HostApi`, which refuses and logs anything outside the
//! manifest, enforces an execution quota (an extension that runs past it is terminated and removed from its slots), and a
//! revoked extension disappears from every slot at once.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    Read,
    Write,
    Network,
    Thumbnails,
    Actions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Preview,
    Inspector,
    ContextAction,
    Location,
}

fn default_quota() -> u64 {
    500
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    #[serde(default)]
    pub slots: Vec<Slot>,
    /// Labels of the context-menu actions (slot `context_action`).
    #[serde(default)]
    pub actions: Vec<String>,
    /// How long one call may run, in milliseconds.
    #[serde(default = "default_quota")]
    pub quota_ms: u64,
}

impl Manifest {
    pub fn parse(json: &str) -> Result<Manifest, String> {
        let m: Manifest = serde_json::from_str(json).map_err(|e| format!("not a valid extension manifest: {e}"))?;
        m.validate()?;
        Ok(m)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() || self.name.trim().is_empty() {
            return Err("an extension needs an id and a name".into());
        }
        if (self.slots.contains(&Slot::ContextAction) || !self.actions.is_empty()) && !self.capabilities.contains(&Capability::Actions) {
            return Err(format!("{} uses a context action slot but does not declare the actions capability", self.name));
        }
        if self.quota_ms == 0 || self.quota_ms > 10_000 {
            return Err("the execution quota must be between 1 ms and 10 s".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApiError {
    /// The manifest did not declare it.
    Denied(Capability),
    /// The quota ran out (or the host ended the call).
    Quota,
    /// BL2036: the manifest declared it, but the person took the grant back.
    Revoked(Capability),
    Io(String),
}

impl ApiError {
    pub fn text(&self, who: &str) -> String {
        match self {
            ApiError::Denied(c) => format!("\u{201c}{who}\u{201d} is not allowed to {}: its manifest does not declare it.", cap_phrase(*c)),
            ApiError::Revoked(c) => format!("\u{201c}{who}\u{201d} lost its permission to {}: the grant was revoked.", cap_phrase(*c)),
            ApiError::Quota => format!("\u{201c}{who}\u{201d} ran past its time limit and was stopped."),
            ApiError::Io(e) => format!("\u{201c}{who}\u{201d} could not finish: {e}"),
        }
    }
}

fn cap_phrase(c: Capability) -> &'static str {
    match c {
        Capability::Read => "read files",
        Capability::Write => "change files",
        Capability::Network => "use the network",
        Capability::Thumbnails => "make thumbnails",
        Capability::Actions => "add actions",
    }
}

type Log = Arc<Mutex<Vec<String>>>;

/// Everything an extension can do goes through here.
pub struct HostApi {
    ext: String,
    declared: HashSet<Capability>,
    /// BL2036: the live grant: revoking removes from it, and the very next call sees that.
    granted: Arc<Mutex<HashSet<Capability>>>,
    deadline: Instant,
    cancel: Arc<AtomicBool>,
    log: Log,
    log_file: Option<PathBuf>,
}

fn record(log: &Log, file: &Option<PathBuf>, line: String) {
    if let Some(f) = file {
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(mut h) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
            use std::io::Write;
            let _ = writeln!(h, "{line}");
        }
    }
    log.lock().unwrap().push(line);
}

impl HostApi {
    fn gate(&self, cap: Capability, what: &str) -> Result<(), ApiError> {
        if self.declared.contains(&cap) && !self.granted.lock().unwrap().contains(&cap) {
            record(&self.log, &self.log_file, format!("refused: {} tried to {what} after the {cap:?} grant was revoked", self.ext));
            return Err(ApiError::Revoked(cap));
        }
        if self.cancel.load(Ordering::Relaxed) || Instant::now() > self.deadline {
            self.cancel.store(true, Ordering::Relaxed);
            return Err(ApiError::Quota);
        }
        if !self.declared.contains(&cap) {
            record(&self.log, &self.log_file, format!("denied: {} tried to {what} without the {cap:?} capability", self.ext));
            return Err(ApiError::Denied(cap));
        }
        Ok(())
    }

    pub fn read(&self, path: &Path) -> Result<Vec<u8>, ApiError> {
        self.gate(Capability::Read, &format!("read {}", path.display()))?;
        std::fs::read(path).map_err(|e| ApiError::Io(e.to_string()))
    }

    pub fn write(&self, path: &Path, data: &[u8]) -> Result<(), ApiError> {
        self.gate(Capability::Write, &format!("write {}", path.display()))?;
        std::fs::write(path, data).map_err(|e| ApiError::Io(e.to_string()))
    }

    /// Network access is declared and checked here; the host does not relay requests yet.
    pub fn request(&self, url: &str) -> Result<String, ApiError> {
        self.gate(Capability::Network, &format!("reach {}", crate::ops::redact(url)))?;
        Err(ApiError::Io("the host does not relay network requests yet".into()))
    }

    pub fn thumbnail(&self, path: &Path) -> Result<Option<PathBuf>, ApiError> {
        self.gate(Capability::Thumbnails, &format!("make a thumbnail of {}", path.display()))?;
        let mtime = std::fs::metadata(path).and_then(|m| m.modified()).map_err(|e| ApiError::Io(e.to_string()))?;
        Ok(crate::thumbnail_cache::generate(path, "image/png", mtime, crate::thumbnail_cache::Size::Normal))
    }

    /// A long loop calls this to learn it was stopped.
    pub fn alive(&self) -> bool {
        !self.cancel.load(Ordering::Relaxed) && Instant::now() <= self.deadline
    }
}

/// The code of an extension.
pub trait Extension: Send + Sync {
    fn run(&self, action: &str, paths: &[PathBuf], api: &HostApi) -> Result<String, ApiError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Enabled,
    Revoked,
    /// Stopped for overrunning its quota.
    Terminated,
}

/// BL2036: a handle on one extension's live grant and running calls. It is `Send` so the settings surface can revoke while a
/// call runs on its own thread.
#[derive(Clone)]
pub struct Grants {
    id: String,
    granted: Arc<Mutex<HashSet<Capability>>>,
    running: Arc<Mutex<Vec<(Arc<AtomicBool>, Arc<AtomicBool>)>>>,
    log: Log,
    log_file: Option<PathBuf>,
}

impl Grants {
    /// Take one capability back. New calls to it are refused at once and every call running now is cancelled.
    pub fn revoke(&self, cap: Capability) -> bool {
        let had = self.granted.lock().unwrap().remove(&cap);
        if had {
            for (cancel, revoked) in self.running.lock().unwrap().iter() {
                revoked.store(true, Ordering::Relaxed);
                cancel.store(true, Ordering::Relaxed);
            }
            record(&self.log, &self.log_file, format!("revoked: {} lost {cap:?}", self.id));
        }
        had
    }
}

/// One row of the extension list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub id: String,
    pub name: String,
    pub state: State,
    /// The capabilities granted right now.
    pub granted: Vec<Capability>,
}

impl Listed {
    pub fn line(&self) -> String {
        let caps = if self.granted.is_empty() { "no permissions".to_string() } else { self.granted.iter().map(|c| format!("{c:?}").to_lowercase()).collect::<Vec<_>>().join(", ") };
        format!("{}: {caps}", self.name)
    }
}

struct Entry {
    grants: Grants,
    manifest: Manifest,
    code: Arc<dyn Extension>,
    state: State,
}

#[derive(Default)]
pub struct Host {
    entries: Vec<Entry>,
    log: Log,
    log_file: Option<PathBuf>,
}

impl Host {
    pub fn new() -> Host {
        Host::default()
    }

    /// The host writes its log to `~/.local/state/sankasi/files-extensions.log` as well as keeping it in memory.
    pub fn with_log_file(mut self, file: PathBuf) -> Host {
        self.log_file = Some(file);
        self
    }

    pub fn log_lines(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    pub fn register(&mut self, manifest: Manifest, code: Arc<dyn Extension>) -> Result<(), String> {
        manifest.validate()?;
        self.entries.retain(|e| e.manifest.id != manifest.id);
        record(&self.log, &self.log_file, format!("loaded: {} with {:?} in {:?}", manifest.id, manifest.capabilities, manifest.slots));
        let grants = Grants { id: manifest.id.clone(), granted: Arc::new(Mutex::new(manifest.capabilities.iter().copied().collect())), running: Arc::default(), log: self.log.clone(), log_file: self.log_file.clone() };
        self.entries.push(Entry { grants, manifest, code, state: State::Enabled });
        Ok(())
    }

    pub fn state(&self, id: &str) -> Option<State> {
        self.entries.iter().find(|e| e.manifest.id == id).map(|e| e.state)
    }

    /// BL2036: the handle used to revoke one capability, also while a call is running.
    pub fn grants(&self, id: &str) -> Option<Grants> {
        self.entries.iter().find(|e| e.manifest.id == id).map(|e| e.grants.clone())
    }

    /// BL2036: every extension with the capabilities it holds now.
    pub fn list(&self) -> Vec<Listed> {
        self.entries
            .iter()
            .map(|e| {
                let live = e.grants.granted.lock().unwrap();
                Listed { id: e.manifest.id.clone(), name: e.manifest.name.clone(), state: e.state, granted: e.manifest.capabilities.iter().copied().filter(|c| live.contains(c)).collect() }
            })
            .collect()
    }

    /// Take the grant back: the extension leaves every slot at once.
    pub fn revoke(&mut self, id: &str) -> bool {
        match self.entries.iter_mut().find(|e| e.manifest.id == id && e.state == State::Enabled) {
            Some(e) => {
                e.state = State::Revoked;
                record(&self.log, &self.log_file, format!("revoked: {id}"));
                true
            }
            None => false,
        }
    }

    /// Enabled extensions that declared `slot`.
    pub fn in_slot(&self, slot: Slot) -> Vec<&Manifest> {
        self.entries.iter().filter(|e| e.state == State::Enabled && e.manifest.slots.contains(&slot)).map(|e| &e.manifest).collect()
    }

    /// (extension id, label) of every context action offered now.
    pub fn context_actions(&self) -> Vec<(String, String)> {
        self.entries
            .iter()
            .filter(|e| e.state == State::Enabled && e.manifest.slots.contains(&Slot::ContextAction) && e.manifest.capabilities.contains(&Capability::Actions))
            .flat_map(|e| e.manifest.actions.iter().map(|a| (e.manifest.id.clone(), a.clone())))
            .collect()
    }

    /// Run an action. It runs on its own thread with only the declared capabilities; past the quota it is stopped and the
    /// extension leaves its slots.
    pub fn run_action(&mut self, id: &str, action: &str, paths: &[PathBuf]) -> Result<String, String> {
        let Some(i) = self.entries.iter().position(|e| e.manifest.id == id && e.state == State::Enabled) else {
            return Err("That extension is not available.".into());
        };
        let (name, quota, code, declared, granted, running) = {
            let e = &self.entries[i];
            (e.manifest.name.clone(), Duration::from_millis(e.manifest.quota_ms), e.code.clone(), e.manifest.capabilities.iter().copied().collect::<HashSet<_>>(), e.grants.granted.clone(), e.grants.running.clone())
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let revoked = Arc::new(AtomicBool::new(false));
        running.lock().unwrap().push((cancel.clone(), revoked.clone()));
        let api = HostApi { ext: id.to_string(), declared, granted, deadline: Instant::now() + quota, cancel: cancel.clone(), log: self.log.clone(), log_file: self.log_file.clone() };
        let (tx, rx) = mpsc::channel();
        let (action_s, paths_v) = (action.to_string(), paths.to_vec());
        std::thread::spawn(move || {
            let _ = tx.send(code.run(&action_s, &paths_v, &api));
        });
        let result = rx.recv_timeout(quota + Duration::from_millis(50));
        running.lock().unwrap().retain(|(c, _)| !Arc::ptr_eq(c, &cancel));
        if revoked.load(Ordering::Relaxed) {
            // revoked mid-call: the call is cancelled and the extension is not blamed for it
            let lost = self.entries[i].manifest.capabilities.iter().copied().find(|c| !self.entries[i].grants.granted.lock().unwrap().contains(c));
            return Err(match (result, lost) {
                (Ok(Err(e @ ApiError::Revoked(_))), _) => e.text(&name),
                (_, Some(c)) => format!("\u{201c}{name}\u{201d} was stopped: its permission to {} was revoked.", cap_phrase(c)),
                _ => format!("\u{201c}{name}\u{201d} was stopped: a permission was revoked."),
            });
        }
        match result {
            Ok(Ok(text)) => Ok(text),
            Ok(Err(e @ ApiError::Revoked(_))) => Err(e.text(&name)),
            Ok(Err(ApiError::Quota)) | Err(mpsc::RecvTimeoutError::Timeout) => {
                cancel.store(true, Ordering::Relaxed);
                self.entries[i].state = State::Terminated;
                record(&self.log, &self.log_file, format!("terminated: {id} ran past its {} ms quota during {action:?}", quota.as_millis()));
                Err(ApiError::Quota.text(&name))
            }
            Ok(Err(e)) => Err(e.text(&name)),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                record(&self.log, &self.log_file, format!("crashed: {id} during {action:?}"));
                Err(format!("\u{201c}{name}\u{201d} stopped unexpectedly."))
            }
        }
    }
}
/// An extension's declared manifest.
#[derive(Clone, Debug)]
pub struct ExtensionManifest {
    pub id: String,
    pub name: String,
    pub capabilities: HashSet<Capability>,
    pub slots: HashSet<Slot>,
    /// Maximum number of operations before the extension is throttled.
    pub quota: u64,
}

/// Log entry for an extension operation.
#[derive(Clone, Debug)]
pub struct ExtensionLogEntry {
    pub extension_id: String,
    pub operation: String,
    pub denied: bool,
    pub reason: Option<String>,
    pub timestamp: Instant,
}

/// Runtime state for a loaded extension.
#[derive(Clone, Debug)]
pub struct ExtensionRuntime {
    pub manifest: ExtensionManifest,
    pub active: bool,
    pub operations_used: u64,
}

/// The extension host manages all loaded extensions, enforces capabilities
/// and quotas, and maintains the operation log.
pub struct ExtensionHost {
    extensions: HashMap<String, ExtensionRuntime>,
    log: Vec<ExtensionLogEntry>,
}

impl ExtensionHost {
    pub fn new() -> Self {
        Self {
            extensions: HashMap::new(),
            log: Vec::new(),
        }
    }

    /// Load an extension from its manifest. Returns Err if the id is duplicate.
    pub fn load(&mut self, manifest: ExtensionManifest) -> Result<(), String> {
        if self.extensions.contains_key(&manifest.id) {
            return Err(format!("extension '{}' already loaded", manifest.id));
        }
        self.extensions.insert(
            manifest.id.clone(),
            ExtensionRuntime {
                manifest,
                active: true,
                operations_used: 0,
            },
        );
        Ok(())
    }

    /// Revoke an extension: it disappears from all slots immediately.
    pub fn revoke(&mut self, id: &str) -> bool {
        if let Some(ext) = self.extensions.get_mut(id) {
            ext.active = false;
            self.log_entry(id, "revoke", false, None);
            true
        } else {
            false
        }
    }

    /// Check whether an extension has a given capability and is active.
    /// If the check fails, logs the denial and returns false.
    pub fn check_capability(&mut self, id: &str, cap: Capability) -> bool {
        // Determine the outcome first without holding a borrow across log_entry.
        let outcome: Option<String> = match self.extensions.get(id) {
            None => Some("not loaded".into()),
            Some(ext) if !ext.active => Some("revoked".into()),
            Some(ext) if !ext.manifest.capabilities.contains(&cap) => {
                Some("capability not declared".into())
            }
            Some(_) => None,
        };
        if let Some(reason) = outcome {
            self.log_entry(id, &format!("check:{:?}", cap), true, Some(reason));
            return false;
        }
        true
    }

    /// Record an operation against an extension's quota. Returns Ok(()) if
    /// within quota, Err with a denial reason if the quota is exceeded.
    /// The operation is logged regardless of outcome.
    pub fn record_operation(&mut self, id: &str, op: &str) -> Result<(), String> {
        // Check preconditions and mutate quota without overlapping borrows.
        let result: Result<Option<String>, String> = match self.extensions.get_mut(id) {
            None => Err("extension not loaded".into()),
            Some(ext) if !ext.active => Err("extension revoked".into()),
            Some(ext) => {
                ext.operations_used += 1;
                if ext.operations_used > ext.manifest.quota {
                    Err(format!(
                        "quota exceeded: {}/{}",
                        ext.operations_used, ext.manifest.quota
                    ))
                } else {
                    Ok(None)
                }
            }
        };
        match result {
            Err(reason) => {
                self.log_entry(id, op, true, Some(reason.clone()));
                Err(reason)
            }
            Ok(Some(reason)) => {
                self.log_entry(id, op, true, Some(reason.clone()));
                Err(reason)
            }
            Ok(None) => {
                self.log_entry(id, op, false, None);
                Ok(())
            }
        }
    }

    /// Get the list of active extensions registered for a given slot.
    pub fn active_in_slot(&self, slot: Slot) -> Vec<&ExtensionManifest> {
        self.extensions
            .values()
            .filter(|e| e.active && e.manifest.slots.contains(&slot))
            .map(|e| &e.manifest)
            .collect()
    }

    /// Get the operation log.
    pub fn log_entries(&self) -> &[ExtensionLogEntry] {
        &self.log
    }

    /// Get runtime state for an extension.
    pub fn get(&self, id: &str) -> Option<&ExtensionRuntime> {
        self.extensions.get(id)
    }

    fn log_entry(&mut self, id: &str, op: &str, denied: bool, reason: Option<String>) {
        self.log.push(ExtensionLogEntry {
            extension_id: id.to_string(),
            operation: op.to_string(),
            denied,
            reason,
            timestamp: Instant::now(),
        });
    }
}

// ---------------------------------------------------------------------------
// BL1675 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl1675_tests {
    use super::*;

    fn read_only_manifest() -> ExtensionManifest {
        let mut caps = HashSet::new();
        caps.insert(Capability::Read);
        let mut slots = HashSet::new();
        slots.insert(Slot::Preview);
        ExtensionManifest {
            id: "test-read-only".into(),
            name: "Test Read Only".into(),
            capabilities: caps,
            slots,
            quota: 100,
        }
    }

    fn full_manifest() -> ExtensionManifest {
        let mut caps = HashSet::new();
        caps.insert(Capability::Read);
        caps.insert(Capability::Write);
        caps.insert(Capability::Network);
        let mut slots = HashSet::new();
        slots.insert(Slot::Preview);
        slots.insert(Slot::Inspector);
        slots.insert(Slot::ContextAction);
        ExtensionManifest {
            id: "test-full".into(),
            name: "Test Full".into(),
            capabilities: caps,
            slots,
            quota: 50,
        }
    }

    /// BL1675: fixture extension requesting read only — attempting a write
    /// is denied and logged.
    #[test]
    fn bl1675_read_only_extension_write_denied_and_logged() {
        let mut host = ExtensionHost::new();
        host.load(read_only_manifest()).unwrap();

        // Read should succeed
        assert!(
            host.check_capability("test-read-only", Capability::Read),
            "BL1675: read capability must be granted"
        );

        // Write must be denied
        assert!(
            !host.check_capability("test-read-only", Capability::Write),
            "BL1675: write must be denied for read-only extension"
        );

        // Verify the denial was logged
        let denied: Vec<_> = host
            .log_entries()
            .iter()
            .filter(|e| e.denied && e.extension_id == "test-read-only")
            .collect();
        assert!(
            !denied.is_empty(),
            "BL1675: denied write must appear in log"
        );
        assert!(
            denied[0].reason.as_ref().unwrap().contains("not declared"),
            "BL1675: denial reason must mention undeclared capability"
        );
    }

    /// BL1675: quota overrun is denied and logged.
    #[test]
    fn bl1675_quota_overrun_denied_and_logged() {
        let mut host = ExtensionHost::new();
        let mut caps = HashSet::new();
        caps.insert(Capability::Read);
        let manifest = ExtensionManifest {
            id: "quota-test".into(),
            name: "Quota Test".into(),
            capabilities: caps,
            slots: HashSet::new(),
            quota: 3, // very low quota for testing
        };
        host.load(manifest).unwrap();

        // First 3 operations succeed
        for i in 0..3 {
            assert!(
                host.record_operation("quota-test", &format!("op{}", i)).is_ok(),
                "BL1675: operation {} must succeed within quota",
                i
            );
        }

        // 4th operation exceeds quota
        let result = host.record_operation("quota-test", "op3");
        assert!(
            result.is_err(),
            "BL1675: operation beyond quota must be denied"
        );
        assert!(
            result.unwrap_err().contains("quota exceeded"),
            "BL1675: error must mention quota exceeded"
        );

        // Verify quota denial was logged
        let quota_denials: Vec<_> = host
            .log_entries()
            .iter()
            .filter(|e| e.denied && e.extension_id == "quota-test")
            .collect();
        assert_eq!(
            quota_denials.len(),
            1,
            "BL1675: exactly one quota denial must be logged"
        );
        assert!(
            quota_denials[0].reason.as_ref().unwrap().contains("quota exceeded"),
            "BL1675: log reason must mention quota"
        );
    }

    /// BL1675: revoked extension disappears from slots immediately.
    #[test]
    fn bl1675_revoked_extension_disappears_from_slots() {
        let mut host = ExtensionHost::new();
        host.load(full_manifest()).unwrap();

        // Before revocation: extension is in Preview slot
        let preview_exts = host.active_in_slot(Slot::Preview);
        assert_eq!(
            preview_exts.len(),
            1,
            "BL1675: extension must be in Preview slot before revocation"
        );

        // Revoke
        assert!(host.revoke("test-full"), "BL1675: revoke must succeed");

        // After revocation: extension is gone from all slots
        let preview_after = host.active_in_slot(Slot::Preview);
        assert_eq!(
            preview_after.len(),
            0,
            "BL1675: revoked extension must disappear from Preview slot"
        );
        let inspector_after = host.active_in_slot(Slot::Inspector);
        assert_eq!(
            inspector_after.len(),
            0,
            "BL1675: revoked extension must disappear from Inspector slot"
        );

        // Capability checks also fail after revocation
        assert!(
            !host.check_capability("test-full", Capability::Read),
            "BL1675: capability check must fail after revocation"
        );
    }

    /// BL1675: operations on revoked extension are denied and logged.
    #[test]
    fn bl1675_operations_on_revoked_extension_denied() {
        let mut host = ExtensionHost::new();
        host.load(read_only_manifest()).unwrap();
        host.revoke("test-read-only");

        let result = host.record_operation("test-read-only", "read-file");
        assert!(
            result.is_err(),
            "BL1675: operation on revoked extension must fail"
        );
        assert!(
            result.unwrap_err().contains("revoked"),
            "BL1675: error must mention revoked"
        );
    }

    /// BL1675: host grants only declared capabilities.
    #[test]
    fn bl1675_only_declared_capabilities_granted() {
        let mut host = ExtensionHost::new();
        host.load(read_only_manifest()).unwrap();

        assert!(host.check_capability("test-read-only", Capability::Read));
        assert!(!host.check_capability("test-read-only", Capability::Write));
        assert!(!host.check_capability("test-read-only", Capability::Network));
        assert!(!host.check_capability("test-read-only", Capability::Thumbnails));
        assert!(!host.check_capability("test-read-only", Capability::Actions));
    }

    /// BL1675: unknown extension id is denied and logged.
    #[test]
    fn bl1675_unknown_extension_denied_and_logged() {
        let mut host = ExtensionHost::new();
        assert!(
            !host.check_capability("nonexistent", Capability::Read),
            "BL1675: unknown extension must be denied"
        );
        let denied: Vec<_> = host
            .log_entries()
            .iter()
            .filter(|e| e.denied && e.extension_id == "nonexistent")
            .collect();
        assert_eq!(denied.len(), 1, "BL1675: unknown extension denial must be logged");
        assert!(
            denied[0].reason.as_ref().unwrap().contains("not loaded"),
            "BL1675: reason must mention not loaded"
        );
    }

    /// BL1675: multiple extensions can coexist in different slots.
    #[test]
    fn bl1675_multiple_extensions_coexist_in_slots() {
        let mut host = ExtensionHost::new();
        host.load(read_only_manifest()).unwrap();
        host.load(full_manifest()).unwrap();

        let preview = host.active_in_slot(Slot::Preview);
        assert_eq!(preview.len(), 2, "BL1675: both extensions in Preview");

        let inspector = host.active_in_slot(Slot::Inspector);
        assert_eq!(inspector.len(), 1, "BL1675: only full extension in Inspector");

        let location = host.active_in_slot(Slot::Location);
        assert_eq!(location.len(), 0, "BL1675: no extensions in Location");
    }

    /// BL1675: log records successful operations too.
    #[test]
    fn bl1675_log_records_successful_operations() {
        let mut host = ExtensionHost::new();
        host.load(read_only_manifest()).unwrap();

        host.record_operation("test-read-only", "list-dir").unwrap();
        host.record_operation("test-read-only", "read-file").unwrap();

        let successes: Vec<_> = host
            .log_entries()
            .iter()
            .filter(|e| !e.denied && e.extension_id == "test-read-only")
            .collect();
        assert_eq!(
            successes.len(),
            2,
            "BL1675: successful operations must be logged"
        );
        assert_eq!(successes[0].operation, "list-dir");
        assert_eq!(successes[1].operation, "read-file");
    }
}

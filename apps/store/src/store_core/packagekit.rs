// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! PackageKit D-Bus backend trait and fake implementation for headless testing.
//!
//! The real backend (`dbus/`) implements this trait against the system PackageKit service.
//! Tests use `FakePackageKit` to verify install/remove/update flows without D-Bus or root.

use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Errors from PackageKit operations.
///
/// Each variant maps to a user-facing error message displayed in the store UI.
#[derive(Clone, Debug, PartialEq)]
pub enum PkError {
    /// Package not found in any configured repository.
    NotFound(String),
    /// Authentication was cancelled or denied by polkit.
    AuthCancelled,
    /// Network is unreachable or DNS resolution failed during download.
    NetworkDown(String),
    /// Package conflicts with an already-installed package (dependency/version conflict).
    PackageConflict(String),
    /// A transaction failed for another reason (message from PackageKit).
    TransactionFailed(String),
    /// D-Bus or connection error.
    ConnectionError(String),
}

impl PkError {
    /// Human-readable error message suitable for display in the store UI.
    pub fn user_message(&self) -> String {
        match self {
            PkError::NotFound(pkg) => format!("Package '{}' not found in any configured repository.", pkg),
            PkError::AuthCancelled => "Authentication was cancelled. The operation requires administrator privileges.".into(),
            PkError::NetworkDown(detail) => format!("Network error: {}. Check your internet connection and try again.", detail),
            PkError::PackageConflict(detail) => format!("Package conflict: {}. Try updating your system first.", detail),
            PkError::TransactionFailed(msg) => format!("Operation failed: {}", msg),
            PkError::ConnectionError(msg) => format!("Could not connect to package manager: {}", msg),
        }
    }

    /// Classify a pkcon stderr/stdout string into a specific PkError variant.
    pub fn classify_pkcon_output(stderr: &str, stdout: &str) -> Self {
        let combined = format!("{} {}", stderr, stdout).to_lowercase();
        if combined.contains("not found") || combined.contains("could not find") || combined.contains("no packages were found")
            || combined.contains("failed to find") || combined.contains("no such package") || combined.contains("not available") {
            // the caller fills in the package name
            PkError::NotFound(String::new())
        } else if combined.contains("cancelled") || combined.contains("not authorized") || combined.contains("authentication") {
            PkError::AuthCancelled
        } else if combined.contains("network") || combined.contains("resolve") || combined.contains("unreachable")
            || combined.contains("temporary failure") || combined.contains("no route") || combined.contains("connection refused") {
            PkError::NetworkDown(stderr.trim().to_string())
        } else if combined.contains("conflict") || combined.contains("depends on") || combined.contains("breaks")
            || combined.contains("cannot be installed") || combined.contains("dependency") {
            PkError::PackageConflict(stderr.trim().to_string())
        } else {
            PkError::TransactionFailed(stderr.trim().to_string())
        }
    }
}

pub type PkResult<T> = Result<T, PkError>;

/// Progress updates during an install/remove/update transaction.
#[derive(Clone, Debug, PartialEq)]
pub struct InstallProgress {
    /// Percentage 0–100, or None if indeterminate.
    pub percent: Option<u8>,
    /// Human-readable status string (e.g. "Downloading", "Installing").
    pub status: String,
}

/// BL2214: what removing a package would also remove (unused dependencies), what stays because others need it, and the space freed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemovePreview {
    /// Packages that go: the app itself first, then dependencies nothing else needs, each with its installed size in bytes.
    pub removed: Vec<(String, u64)>,
    /// Dependencies of the app that stay because another installed package still needs them.
    pub kept: Vec<String>,
}

impl RemovePreview {
    pub fn freed_bytes(&self) -> u64 {
        self.removed.iter().map(|(_, s)| *s).sum()
    }
}

/// BL2214/BL2215: how a removal is done. The default is a plain remove that keeps settings and user data.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RemoveOptions {
    /// Also remove dependencies nothing else needs (the previewed set).
    pub autoremove: bool,
    /// Also delete the package's system-wide configuration files ("Remove and delete settings").
    pub purge: bool,
}

/// BL2216: how a cancellable Update All ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateOutcome {
    /// Packages whose update finished.
    pub updated: Vec<String>,
    /// The package that was running when the cancel came and was aborted (None when it was allowed to finish).
    pub aborted: Option<String>,
    /// Packages not started: still listed as updates.
    pub pending: Vec<String>,
    pub cancelled: bool,
    /// BL3465: packages whose update failed, with the reason; the rest of the batch went on.
    pub failed: Vec<(String, String)>,
}

impl UpdateOutcome {
    /// "2 updated, 1 stopped part-way, 2 still pending" (or "5 updated" when nothing was cancelled).
    pub fn summary(&self) -> String {
        let mut parts = vec![format!("{} updated", self.updated.len())];
        if !self.failed.is_empty() {
            parts.push(format!("{} failed", self.failed.len()));
        }
        if self.aborted.is_some() {
            parts.push("1 stopped part-way".into());
        }
        if !self.pending.is_empty() {
            parts.push(format!("{} still pending", self.pending.len()));
        }
        let head = if self.cancelled { "Update cancelled: " } else { "" };
        format!("{head}{}", parts.join(", "))
    }
}

/// BL2220: the sizes PackageKit reports for a package, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PackageSizes {
    pub download: u64,
    pub installed: u64,
}

fn unsupported(what: &str) -> PkError {
    PkError::TransactionFailed(format!("{what} is not supported by this package manager backend"))
}

/// What the store needs from a package manager backend.
///
/// All methods are async because the real backend talks to D-Bus.
/// The fake backend is also async for API compatibility.
#[async_trait]
pub trait PackageKitBackend: Send + Sync {
    /// Check whether a package is currently installed.
    async fn is_installed(&self, package_name: &str) -> PkResult<bool>;

    /// Get the installed version of a package, or None if not installed.
    async fn installed_version(&self, package_name: &str) -> PkResult<Option<String>>;

    /// Install a package by name. Progress updates are sent to the callback.
    /// This triggers a polkit authentication prompt on the real backend.
    async fn install(
        &self,
        package_name: &str,
        progress: impl Fn(InstallProgress) + Send + Sync,
    ) -> PkResult<()>;

    /// Remove a package by name.
    async fn remove(
        &self,
        package_name: &str,
        progress: impl Fn(InstallProgress) + Send + Sync,
    ) -> PkResult<()>;

    /// Check for available updates. Returns a list of (package_name, new_version) pairs.
    async fn check_updates(&self) -> PkResult<Vec<(String, String)>>;

    /// Apply all pending updates.
    async fn update_all(
        &self,
        progress: impl Fn(InstallProgress) + Send + Sync,
    ) -> PkResult<()>;

    /// Refresh the package cache (apt update equivalent).
    async fn refresh_cache(&self) -> PkResult<()>;

    /// Enable or disable automatic security updates (unattended-upgrades).
    /// On real systems this writes /etc/apt/apt.conf.d/20auto-upgrades via pkexec.
    async fn set_auto_security_updates(&self, enabled: bool) -> PkResult<()>;

    /// Query whether automatic security updates are currently enabled.
    async fn is_auto_security_updates_enabled(&self) -> PkResult<bool>;

    /// BL180: cancel an in-progress install/remove/update transaction.
    /// Returns Ok(()) if cancellation was requested, Err if no transaction is active.
    /// The real backend sends a Cancel signal to the PackageKit transaction;
    /// the fake backend sets a flag checked on next progress callback.
    async fn cancel(&self) -> PkResult<()>;

    /// BL489: install a local .deb file by path.
    /// Returns metadata (name, version, size_bytes) extracted from the .deb header,
    /// or an error if the file is missing or corrupt. Callers inspect the archive
    /// before installation to display the repository-verification warning.
    /// Progress updates are sent to the callback during installation.
    async fn install_local_deb(
        &self,
        path: &str,
        progress: impl Fn(InstallProgress) + Send + Sync,
    ) -> PkResult<LocalDebInfo>;

    /// BL2214: resolve a removal without doing it (PackageKit's simulate-remove): what would go, what stays, the space freed.
    async fn simulate_remove(&self, _package_name: &str) -> PkResult<RemovePreview> {
        Err(unsupported("previewing a removal"))
    }

    /// BL2214/BL2215: remove with options (autoremove of unneeded dependencies, purge of configuration).
    async fn remove_with(
        &self,
        package_name: &str,
        options: RemoveOptions,
        progress: impl Fn(InstallProgress) + Send + Sync,
    ) -> PkResult<()> {
        if options == RemoveOptions::default() {
            return self.remove(package_name, progress).await;
        }
        Err(unsupported("removing with options"))
    }

    /// BL2216: update the named packages one at a time, in order. `cancel` is checked before each package starts and while one is
    /// running: the running package is aborted where the backend can, otherwise it finishes; the rest are left pending.
    async fn update_packages(
        &self,
        _names: &[String],
        _cancel: &std::sync::atomic::AtomicBool,
        _progress: impl Fn(InstallProgress) + Send + Sync,
    ) -> PkResult<UpdateOutcome> {
        Err(unsupported("updating selected packages"))
    }

    /// BL2220: download and installed size of a package (PackageKit get-details).
    async fn package_sizes(&self, _package_name: &str) -> PkResult<PackageSizes> {
        Err(unsupported("reading package sizes"))
    }
}

/// Metadata extracted from a local .deb file (BL489).
#[derive(Clone, Debug, PartialEq)]
pub struct LocalDebInfo {
    /// Package name from the control file.
    pub name: String,
    /// Version string from the control file.
    pub version: String,
    /// Installed size in bytes (from Installed-Size field), 0 when unknown.
    pub size_bytes: u64,
    /// Whether this package is from a configured repository.
    /// False for sideloaded .debs not in any apt source.
    pub from_configured_repo: bool,
}

/// BL489: Read metadata from a local .deb file's control section.
///
/// Parses the ar archive to extract `control.tar.gz/control` (or `control.tar.xz/control`)
/// and reads Package, Version, and Installed-Size fields. Checks whether the package
/// name appears in any configured apt source via `apt-cache showpkg`.
pub fn read_local_deb_metadata(path: &std::path::Path) -> Result<LocalDebInfo, String> {
    use std::process::Command;

    // Use dpkg-deb to extract control fields — it handles all compression formats.
    let output = Command::new("dpkg-deb")
        .args(["--show", "--showformat=${Package}\n${Version}\n${Installed-Size}", &path.to_string_lossy()])
        .output()
        .map_err(|e| format!("dpkg-deb not available: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("dpkg-deb failed: {}", stderr.trim()));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut lines = stdout.lines();
    let name = lines.next().unwrap_or("").trim().to_string();
    let version = lines.next().unwrap_or("").trim().to_string();
    let size_str = lines.next().unwrap_or("0").trim();
    // Installed-Size is in KiB per Debian policy; convert to bytes.
    let size_kb: u64 = size_str.parse().unwrap_or(0);
    let size_bytes = size_kb * 1024;

    if name.is_empty() {
        return Err("could not parse package name from .deb".into());
    }

    // Check if the package exists in any configured apt repository.
    let from_repo = Command::new("apt-cache")
        .args(["showpkg", &name])
        .output()
        .map(|o| o.status.success() && !o.stdout.is_empty())
        .unwrap_or(false);

    Ok(LocalDebInfo {
        name,
        version,
        size_bytes,
        from_configured_repo: from_repo,
    })
}

// ---------------------------------------------------------------------------
// Fake backend for headless tests
// ---------------------------------------------------------------------------

/// A fake PackageKit backend that simulates install/remove/update state in memory.
///
/// Pre-populate with `add_available()` and `set_installed()`, then drive the store
/// logic and assert on the resulting state via `installed_packages()`.
#[derive(Clone)]
pub struct FakePackageKit {
    state: Arc<Mutex<FakeState>>,
}

struct FakeState {
    /// Packages available for installation: name → version.
    available: HashMap<String, String>,
    /// Currently installed packages: name → version.
    installed: HashMap<String, String>,
    /// Pending updates: name → new_version.
    updates: Vec<(String, String)>,
    /// Whether automatic security updates are enabled.
    auto_security_updates: bool,
    /// If set, the next install/remove will fail with this error.
    next_error: Option<PkError>,
    /// BL180: when true, the next progress callback checks this and returns early,
    /// simulating a user-initiated cancel mid-transaction.
    cancelled: bool,
    /// Record of operations performed, for assertion.
    ops: Vec<FakeOp>,
    /// BL489: registered local .deb files keyed by path, returning metadata on install.
    local_debs: HashMap<String, LocalDebInfo>,
    /// BL1020: polkit prompt parameters recorded during install/remove/update_all.
    /// Each entry is (action_id, icon_name) — the values a real polkit agent would
    /// receive when PackageKit requests authentication. Tests assert these match
    /// the expected PackageKit action IDs and icon names.
    polkit_prompts: Vec<(String, String)>,
    /// BL2214: per package, the removal the fake resolves: (exclusive dependencies with sizes, shared dependencies, own size).
    removals: HashMap<String, (Vec<(String, u64)>, Vec<String>, u64)>,
    /// BL2216: whether a running update can be aborted (PackageKit allows it for some backends only).
    can_abort: bool,
    /// BL2220: sizes by package.
    sizes: HashMap<String, PackageSizes>,
    /// BL3465: packages whose update fails when `update_packages` reaches them.
    fail_packages: HashMap<String, PkError>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FakeOp {
    /// BL2214/BL2215: a removal with its options.
    RemoveWith { package: String, autoremove: bool, purge: bool },
    /// BL2216: one package updated by `update_packages`.
    UpdatePackage(String),
    Install(String),
    Remove(String),
    UpdateAll,
    RefreshCache,
    SetAutoSecurityUpdates(bool),
    /// BL489: local .deb install by path.
    InstallLocalDeb(String),
}

impl FakePackageKit {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeState {
                available: HashMap::new(),
                installed: HashMap::new(),
                updates: Vec::new(),
                auto_security_updates: false,
                next_error: None,
                cancelled: false,
                ops: Vec::new(),
                local_debs: HashMap::new(),
                polkit_prompts: Vec::new(),
                removals: HashMap::new(),
                can_abort: true,
                sizes: HashMap::new(),
                fail_packages: HashMap::new(),
            })),
        }
    }

    /// Register a package as available in the fake repository.
    pub fn add_available(&self, name: &str, version: &str) {
        let mut s = self.state.lock().unwrap();
        s.available.insert(name.to_string(), version.to_string());
    }

    /// Mark a package as already installed.
    pub fn set_installed(&self, name: &str, version: &str) {
        let mut s = self.state.lock().unwrap();
        s.installed.insert(name.to_string(), version.to_string());
    }

    /// Queue a pending update.
    pub fn add_update(&self, name: &str, new_version: &str) {
        let mut s = self.state.lock().unwrap();
        s.updates
            .push((name.to_string(), new_version.to_string()));
    }

    /// Make the next mutating operation fail with the given error.
    pub fn fail_next(&self, err: PkError) {
        let mut s = self.state.lock().unwrap();
        s.next_error = Some(err);
    }

    /// Snapshot of currently installed packages.
    pub fn installed_packages(&self) -> HashMap<String, String> {
        self.state.lock().unwrap().installed.clone()
    }

    /// Operations performed so far.
    pub fn operations(&self) -> Vec<FakeOp> {
        self.state.lock().unwrap().ops.clone()
    }

    /// BL1020: polkit prompt parameters recorded during install/remove/update_all.
    /// Each entry is (action_id, icon_name). Tests assert these match the expected
    /// PackageKit action IDs and freedesktop.org icon names.
    pub fn polkit_prompts(&self) -> Vec<(String, String)> {
        self.state.lock().unwrap().polkit_prompts.clone()
    }

    /// BL3465: make the update of `name` fail when a batch reaches it (the batch carries on with the others).
    pub fn fail_package(&self, name: &str, err: PkError) {
        self.state.lock().unwrap().fail_packages.insert(name.to_string(), err);
    }

    fn take_error(&self) -> Option<PkError> {
        self.state.lock().unwrap().next_error.take()
    }

    /// BL2214: register what removing `package` resolves to: its own installed size, the dependencies only it needs (installed
    /// and removed with it) and the ones other packages share (kept).
    pub fn set_removal(&self, package: &str, own_size: u64, exclusive: &[(&str, u64)], shared: &[&str]) {
        let mut s = self.state.lock().unwrap();
        s.removals.insert(package.to_string(), (exclusive.iter().map(|(n, z)| (n.to_string(), *z)).collect(), shared.iter().map(|n| n.to_string()).collect(), own_size));
        for (n, _) in exclusive {
            s.installed.entry(n.to_string()).or_insert_with(|| "1.0".into());
        }
        for n in shared {
            s.installed.entry(n.to_string()).or_insert_with(|| "1.0".into());
        }
    }

    /// BL2216: whether a running update can be aborted (default yes).
    pub fn set_can_abort(&self, can: bool) {
        self.state.lock().unwrap().can_abort = can;
    }

    /// BL2220: the sizes PackageKit reports for `package`.
    pub fn set_sizes(&self, package: &str, download: u64, installed: u64) {
        self.state.lock().unwrap().sizes.insert(package.to_string(), PackageSizes { download, installed });
    }

    /// BL489: register a local .deb file path with its metadata for testing.
    pub fn add_local_deb(&self, path: &str, info: LocalDebInfo) {
        let mut s = self.state.lock().unwrap();
        s.local_debs.insert(path.to_string(), info);
    }
}

impl Default for FakePackageKit {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl PackageKitBackend for FakePackageKit {
    async fn is_installed(&self, package_name: &str) -> PkResult<bool> {
        let s = self.state.lock().unwrap();
        Ok(s.installed.contains_key(package_name))
    }

    async fn installed_version(&self, package_name: &str) -> PkResult<Option<String>> {
        let s = self.state.lock().unwrap();
        Ok(s.installed.get(package_name).cloned())
    }

    async fn install(
        &self,
        package_name: &str,
        progress: impl Fn(InstallProgress) + Send + Sync,
    ) -> PkResult<()> {
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        // BL1020: record the polkit prompt parameters that a real PackageKit
        // transaction would send to the authentication agent. The action ID
        // for installing packages from configured repos is
        // org.freedesktop.packagekit.package-install; the icon name follows
        // the freedesktop.org naming convention.
        {
            let mut s = self.state.lock().unwrap();
            s.polkit_prompts.push((
                "org.freedesktop.packagekit.package-install".to_string(),
                "package-x-generic".to_string(),
            ));
        }
        let version = {
            let s = self.state.lock().unwrap();
            s.available
                .get(package_name)
                .cloned()
                .ok_or_else(|| PkError::NotFound(package_name.to_string()))?
        };
        // Simulate progress; check cancelled flag at each step (BL180).
        progress(InstallProgress {
            percent: Some(0),
            status: "Downloading".into(),
        });
        if self.state.lock().unwrap().cancelled {
            self.state.lock().unwrap().cancelled = false; // consume the cancel
            return Err(PkError::TransactionFailed("Cancelled by user".into()));
        }
        progress(InstallProgress {
            percent: Some(50),
            status: "Installing".into(),
        });
        if self.state.lock().unwrap().cancelled {
            self.state.lock().unwrap().cancelled = false; // consume the cancel
            return Err(PkError::TransactionFailed("Cancelled by user".into()));
        }
        progress(InstallProgress {
            percent: Some(100),
            status: "Finished".into(),
        });
        let mut s = self.state.lock().unwrap();
        s.cancelled = false; // reset for next transaction
        s.installed
            .insert(package_name.to_string(), version);
        s.ops.push(FakeOp::Install(package_name.to_string()));
        Ok(())
    }

    async fn remove(
        &self,
        package_name: &str,
        progress: impl Fn(InstallProgress) + Send + Sync,
    ) -> PkResult<()> {
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        let s = self.state.lock().unwrap();
        if !s.installed.contains_key(package_name) {
            return Err(PkError::NotFound(package_name.to_string()));
        }
        drop(s);
        progress(InstallProgress {
            percent: Some(50),
            status: "Removing".into(),
        });
        if self.state.lock().unwrap().cancelled {
            self.state.lock().unwrap().cancelled = false; // consume the cancel
            return Err(PkError::TransactionFailed("Cancelled by user".into()));
        }
        progress(InstallProgress {
            percent: Some(100),
            status: "Finished".into(),
        });
        let mut s = self.state.lock().unwrap();
        s.cancelled = false; // reset for next transaction
        s.installed.remove(package_name);
        s.ops.push(FakeOp::Remove(package_name.to_string()));
        Ok(())
    }

    async fn check_updates(&self) -> PkResult<Vec<(String, String)>> {
        let s = self.state.lock().unwrap();
        Ok(s.updates.clone())
    }

    async fn update_all(
        &self,
        progress: impl Fn(InstallProgress) + Send + Sync,
    ) -> PkResult<()> {
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        progress(InstallProgress {
            percent: Some(0),
            status: "Updating".into(),
        });
        if self.state.lock().unwrap().cancelled {
            self.state.lock().unwrap().cancelled = false; // consume the cancel
            return Err(PkError::TransactionFailed("Cancelled by user".into()));
        }
        let updates: Vec<_> = {
            let mut s = self.state.lock().unwrap();
            s.updates.drain(..).collect()
        };
        let mut s = self.state.lock().unwrap();
        for (name, ver) in updates {
            s.installed.insert(name, ver);
        }
        s.cancelled = false; // reset for next transaction
        s.ops.push(FakeOp::UpdateAll);
        progress(InstallProgress {
            percent: Some(100),
            status: "Finished".into(),
        });
        Ok(())
    }

    async fn refresh_cache(&self) -> PkResult<()> {
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        let mut s = self.state.lock().unwrap();
        s.ops.push(FakeOp::RefreshCache);
        Ok(())
    }

    async fn set_auto_security_updates(&self, enabled: bool) -> PkResult<()> {
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        let mut s = self.state.lock().unwrap();
        s.auto_security_updates = enabled;
        s.ops.push(FakeOp::SetAutoSecurityUpdates(enabled));
        Ok(())
    }

    async fn is_auto_security_updates_enabled(&self) -> PkResult<bool> {
        let s = self.state.lock().unwrap();
        Ok(s.auto_security_updates)
    }

    async fn cancel(&self) -> PkResult<()> {
        let mut s = self.state.lock().unwrap();
        s.cancelled = true;
        Ok(())
    }

    async fn install_local_deb(
        &self,
        path: &str,
        progress: impl Fn(InstallProgress) + Send + Sync,
    ) -> PkResult<LocalDebInfo> {
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        let info = {
            let s = self.state.lock().unwrap();
            s.local_debs
                .get(path)
                .cloned()
                .ok_or_else(|| PkError::NotFound(format!("local deb not found: {}", path)))?
        };
        progress(InstallProgress {
            percent: Some(0),
            status: "Reading package metadata".into(),
        });
        if self.state.lock().unwrap().cancelled {
            self.state.lock().unwrap().cancelled = false;
            return Err(PkError::TransactionFailed("Cancelled by user".into()));
        }
        progress(InstallProgress {
            percent: Some(50),
            status: "Installing local package".into(),
        });
        if self.state.lock().unwrap().cancelled {
            self.state.lock().unwrap().cancelled = false;
            return Err(PkError::TransactionFailed("Cancelled by user".into()));
        }
        progress(InstallProgress {
            percent: Some(100),
            status: "Finished".into(),
        });
        let mut s = self.state.lock().unwrap();
        s.cancelled = false;
        s.installed.insert(info.name.clone(), info.version.clone());
        s.ops.push(FakeOp::InstallLocalDeb(path.to_string()));
        Ok(info)
    }

    async fn simulate_remove(&self, package_name: &str) -> PkResult<RemovePreview> {
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        let s = self.state.lock().unwrap();
        if !s.installed.contains_key(package_name) {
            return Err(PkError::NotFound(package_name.to_string()));
        }
        let (exclusive, shared, own) = s.removals.get(package_name).cloned().unwrap_or((Vec::new(), Vec::new(), 0));
        let mut removed = vec![(package_name.to_string(), own)];
        removed.extend(exclusive);
        Ok(RemovePreview { removed, kept: shared })
    }

    async fn remove_with(
        &self,
        package_name: &str,
        options: RemoveOptions,
        progress: impl Fn(InstallProgress) + Send + Sync,
    ) -> PkResult<()> {
        // a failure leaves the package state untouched: nothing is removed before the transaction succeeds
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        let (exclusive, _, _) = {
            let s = self.state.lock().unwrap();
            if !s.installed.contains_key(package_name) {
                return Err(PkError::NotFound(package_name.to_string()));
            }
            s.removals.get(package_name).cloned().unwrap_or((Vec::new(), Vec::new(), 0))
        };
        progress(InstallProgress { percent: Some(50), status: "Removing".into() });
        if self.state.lock().unwrap().cancelled {
            self.state.lock().unwrap().cancelled = false;
            return Err(PkError::TransactionFailed("Cancelled by user".into()));
        }
        progress(InstallProgress { percent: Some(100), status: "Finished".into() });
        let mut s = self.state.lock().unwrap();
        s.installed.remove(package_name);
        if options.autoremove {
            for (n, _) in exclusive {
                s.installed.remove(&n);
            }
        }
        s.ops.push(FakeOp::RemoveWith { package: package_name.to_string(), autoremove: options.autoremove, purge: options.purge });
        Ok(())
    }

    async fn update_packages(
        &self,
        names: &[String],
        cancel: &std::sync::atomic::AtomicBool,
        progress: impl Fn(InstallProgress) + Send + Sync,
    ) -> PkResult<UpdateOutcome> {
        use std::sync::atomic::Ordering;
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        let can_abort = self.state.lock().unwrap().can_abort;
        let mut out = UpdateOutcome::default();
        for (i, name) in names.iter().enumerate() {
            if cancel.load(Ordering::SeqCst) {
                out.cancelled = true;
                out.pending = names[i..].to_vec();
                return Ok(out);
            }
            progress(InstallProgress { percent: Some((i * 100 / names.len().max(1)) as u8), status: format!("Updating {name}") });
            if cancel.load(Ordering::SeqCst) && can_abort {
                // the cancel came while this one was running and the backend can stop it
                out.cancelled = true;
                out.aborted = Some(name.clone());
                out.pending = names[i + 1..].to_vec();
                return Ok(out);
            }
            let mut s = self.state.lock().unwrap();
            if let Some(err) = s.fail_packages.remove(name) {
                drop(s);
                if matches!(err, PkError::AuthCancelled) {
                    // the person refused the password: asking again for each of the rest would be no better
                    out.pending = names[i..].to_vec();
                    return Ok(out);
                }
                out.failed.push((name.clone(), err.user_message()));
                continue;
            }
            if let Some(pos) = s.updates.iter().position(|(n, _)| n == name) {
                let (n, v) = s.updates.remove(pos);
                s.installed.insert(n, v);
            }
            s.ops.push(FakeOp::UpdatePackage(name.clone()));
            drop(s);
            out.updated.push(name.clone());
            if cancel.load(Ordering::SeqCst) && i + 1 < names.len() {
                // it could not be aborted, so it finished: stop here
                out.cancelled = true;
                out.pending = names[i + 1..].to_vec();
                return Ok(out);
            }
        }
        // a cancel that arrived during the last package changes nothing: everything was updated
        Ok(out)
    }

    async fn package_sizes(&self, package_name: &str) -> PkResult<PackageSizes> {
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        self.state.lock().unwrap().sizes.get(package_name).copied().ok_or_else(|| PkError::NotFound(package_name.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn install_marks_package_as_installed() {
        let pk = FakePackageKit::new();
        pk.add_available("gnome-calculator", "45.0");

        assert!(!pk.is_installed("gnome-calculator").await.unwrap());
        pk.install("gnome-calculator", |_| {}).await.unwrap();
        assert!(pk.is_installed("gnome-calculator").await.unwrap());
        assert_eq!(
            pk.installed_version("gnome-calculator")
                .await
                .unwrap()
                .as_deref(),
            Some("45.0")
        );
    }

    #[test]
    fn pkcon_words_are_classified_for_the_person() {
        let nf = PkError::classify_pkcon_output("", "Failed to resolve packages: Package 'zzz' not found");
        assert_eq!(nf, PkError::NotFound(String::new()), "a missing package is not a network problem");
        assert_eq!(PkError::classify_pkcon_output("Failed: not authorized", ""), PkError::AuthCancelled);
        assert!(matches!(PkError::classify_pkcon_output("Temporary failure in name resolution", ""), PkError::NetworkDown(_)));
    }

    #[tokio::test]
    async fn install_unknown_package_returns_not_found() {
        let pk = FakePackageKit::new();
        let result = pk.install("nonexistent", |_| {}).await;
        assert_eq!(result, Err(PkError::NotFound("nonexistent".into())));
    }

    #[tokio::test]
    async fn remove_uninstalls_package() {
        let pk = FakePackageKit::new();
        pk.add_available("gedit", "46.0");
        pk.set_installed("gedit", "45.0");

        pk.remove("gedit", |_| {}).await.unwrap();
        assert!(!pk.is_installed("gedit").await.unwrap());
    }

    #[tokio::test]
    async fn fail_next_causes_error() {
        let pk = FakePackageKit::new();
        pk.add_available("pkg", "1.0");
        pk.fail_next(PkError::AuthCancelled);

        let result = pk.install("pkg", |_| {}).await;
        assert_eq!(result, Err(PkError::AuthCancelled));
        // Package should NOT be installed after a failed install.
        assert!(!pk.is_installed("pkg").await.unwrap());
    }

    #[tokio::test]
    async fn update_all_applies_pending_updates() {
        let pk = FakePackageKit::new();
        pk.set_installed("firefox", "120.0");
        pk.add_update("firefox", "121.0");

        let updates = pk.check_updates().await.unwrap();
        assert_eq!(updates.len(), 1);

        pk.update_all(|_| {}).await.unwrap();
        assert_eq!(
            pk.installed_version("firefox").await.unwrap().as_deref(),
            Some("121.0")
        );
        // No more pending updates.
        assert!(pk.check_updates().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn operations_are_recorded() {
        let pk = FakePackageKit::new();
        pk.add_available("a", "1");
        pk.install("a", |_| {}).await.unwrap();
        pk.refresh_cache().await.unwrap();

        let ops = pk.operations();
        assert_eq!(ops.len(), 2);
        assert_eq!(ops[0], FakeOp::Install("a".into()));
        assert_eq!(ops[1], FakeOp::RefreshCache);
    }

    // -- AS4: automatic security updates toggle ---------------------------------

    #[tokio::test]
    async fn auto_security_updates_default_is_false() {
        let pk = FakePackageKit::new();
        assert!(!pk.is_auto_security_updates_enabled().await.unwrap());
    }

    #[tokio::test]
    async fn set_auto_security_updates_toggles_state() {
        let pk = FakePackageKit::new();

        pk.set_auto_security_updates(true).await.unwrap();
        assert!(pk.is_auto_security_updates_enabled().await.unwrap());

        pk.set_auto_security_updates(false).await.unwrap();
        assert!(!pk.is_auto_security_updates_enabled().await.unwrap());
    }

    #[tokio::test]
    async fn set_auto_security_updates_records_operation() {
        let pk = FakePackageKit::new();
        pk.set_auto_security_updates(true).await.unwrap();

        let ops = pk.operations();
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0], FakeOp::SetAutoSecurityUpdates(true));
    }

    #[tokio::test]
    async fn set_auto_security_updates_respects_fail_next() {
        let pk = FakePackageKit::new();
        pk.fail_next(PkError::AuthCancelled);

        let result = pk.set_auto_security_updates(true).await;
        assert_eq!(result, Err(PkError::AuthCancelled));
        // State must remain unchanged after a failed toggle.
        assert!(!pk.is_auto_security_updates_enabled().await.unwrap());
    }

    /// BL489: read_local_deb_metadata extracts name, version and size from a real .deb.
    #[test]
    fn bl489_read_local_deb_metadata_parses_control_fields() {
        // Use a known system .deb if available, otherwise skip gracefully.
        let candidates = [
            "/var/cache/apt/archives",
            "/tmp",
        ];
        let deb = candidates.iter()
            .flat_map(|dir| std::fs::read_dir(dir).ok())
            .flatten()
            .filter_map(|e| e.ok())
            .find(|e| {
                let p = e.path();
                p.extension().map(|ext| ext == "deb").unwrap_or(false)
            });
        let Some(deb_entry) = deb else {
            // No .deb on disk — verify the function returns an error for a missing file.
            let result = super::read_local_deb_metadata(std::path::Path::new("/nonexistent/file.deb"));
            assert!(result.is_err(), "must fail for missing .deb");
            return;
        };
        let info = super::read_local_deb_metadata(&deb_entry.path())
            .expect("read_local_deb_metadata must succeed for a valid .deb");
        assert!(!info.name.is_empty(), "package name must not be empty");
        assert!(!info.version.is_empty(), "version must not be empty");
        // Installed-Size may be 0 for meta-packages but the field must parse.
        assert!(info.size_bytes < u64::MAX / 1024, "size_bytes must be reasonable");
    }
}
// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! Flatpak backend trait and fake implementation for headless testing.
//!
//! Mirrors `PackageKitBackend` but targets `flatpak` CLI for install/remove/update
//! of Flatpak apps from Flathub or other remotes. The real backend (`dbus/flatpak.rs`)
//! shells out to `flatpak`; tests use `FakeFlatpak` to verify flows without D-Bus.

use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Errors from Flatpak operations.
#[derive(Clone, Debug, PartialEq)]
pub enum FlatpakError {
    /// Application not found in any configured remote.
    NotFound(String),
    /// Authentication was cancelled or denied.
    AuthCancelled,
    /// Network is unreachable or remote unavailable.
    NetworkDown(String),
    /// Runtime dependency missing or version conflict.
    RuntimeMissing(String),
    /// Transaction failed for another reason.
    TransactionFailed(String),
    /// flatpak CLI not found or connection error.
    ConnectionError(String),
}

impl FlatpakError {
    /// Human-readable error message suitable for display in the store UI.
    pub fn user_message(&self) -> String {
        match self {
            FlatpakError::NotFound(app) => format!("Flatpak app '{}' not found in any configured remote.", app),
            FlatpakError::AuthCancelled => "Authentication was cancelled. The operation requires administrator privileges.".into(),
            FlatpakError::NetworkDown(detail) => format!("Network error: {}. Check your internet connection and try again.", detail),
            FlatpakError::RuntimeMissing(detail) => format!("Required runtime missing: {}. Install the runtime first.", detail),
            FlatpakError::TransactionFailed(msg) => format!("Flatpak operation failed: {}", msg),
            FlatpakError::ConnectionError(msg) => format!("Could not connect to Flatpak: {}", msg),
        }
    }

    /// Classify flatpak CLI stderr/stdout into a specific error variant.
    pub fn classify_flatpak_output(stderr: &str, stdout: &str) -> Self {
        let combined = format!("{} {}", stderr, stdout).to_lowercase();
        if combined.contains("cancelled") || combined.contains("not authorized") || combined.contains("authentication") {
            FlatpakError::AuthCancelled
        } else if combined.contains("network") || combined.contains("resolve") || combined.contains("unreachable")
            || combined.contains("temporary failure") || combined.contains("no route") || combined.contains("connection refused")
            || combined.contains("can't load uri") {
            FlatpakError::NetworkDown(stderr.trim().to_string())
        } else if combined.contains("runtime") || combined.contains("dependency") || combined.contains("requires") {
            FlatpakError::RuntimeMissing(stderr.trim().to_string())
        } else if combined.contains("not installed") || combined.contains("not found") || combined.contains("no such ref") {
            FlatpakError::NotFound(stderr.trim().to_string())
        } else {
            FlatpakError::TransactionFailed(stderr.trim().to_string())
        }
    }
}

pub type FlatpakResult<T> = Result<T, FlatpakError>;

/// Progress updates during a Flatpak install/remove/update transaction.
#[derive(Clone, Debug, PartialEq)]
pub struct FlatpakProgress {
    /// Percentage 0–100, or None if indeterminate.
    pub percent: Option<u8>,
    /// Human-readable status string.
    pub status: String,
}

/// What the store needs from a Flatpak backend.
#[async_trait]
pub trait FlatpakBackend: Send + Sync {
    /// Check whether a Flatpak app is currently installed.
    async fn is_installed(&self, app_id: &str) -> FlatpakResult<bool>;

    /// Get the installed version of a Flatpak app, or None if not installed.
    async fn installed_version(&self, app_id: &str) -> FlatpakResult<Option<String>>;

    /// Install a Flatpak app by ID. Progress updates are sent to the callback.
    async fn install(
        &self,
        app_id: &str,
        progress: impl Fn(FlatpakProgress) + Send + Sync,
    ) -> FlatpakResult<()>;

    /// Remove a Flatpak app by ID.
    async fn remove(
        &self,
        app_id: &str,
        progress: impl Fn(FlatpakProgress) + Send + Sync,
    ) -> FlatpakResult<()>;

    /// Check for available Flatpak updates. Returns (app_id, new_version) pairs.
    async fn check_updates(&self) -> FlatpakResult<Vec<(String, String)>>;

    /// Apply all pending Flatpak updates.
    async fn update_all(
        &self,
        progress: impl Fn(FlatpakProgress) + Send + Sync,
    ) -> FlatpakResult<()>;

    /// List installed Flatpak apps as (app_id, name, version) tuples.
    async fn list_installed(&self) -> FlatpakResult<Vec<(String, String, String)>>;

    /// Check if flatpak CLI is available on this system.
    async fn is_available(&self) -> bool;
}

// ---------------------------------------------------------------------------
// Fake backend for headless tests
// ---------------------------------------------------------------------------

/// A fake Flatpak backend that simulates install/remove/update state in memory.
#[derive(Clone)]
pub struct FakeFlatpak {
    state: Arc<Mutex<FakeFlatpakState>>,
}

struct FakeFlatpakState {
    /// Apps available for installation: app_id → version.
    available: HashMap<String, String>,
    /// Currently installed apps: app_id → version.
    installed: HashMap<String, String>,
    /// Pending updates: app_id → new_version.
    updates: Vec<(String, String)>,
    /// If set, the next install/remove will fail with this error.
    next_error: Option<FlatpakError>,
    /// Record of operations performed, for assertion.
    ops: Vec<FakeFlatpakOp>,
    /// Whether the fake backend reports itself as available.
    available_flag: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FakeFlatpakOp {
    Install(String),
    Remove(String),
    UpdateAll,
}

impl FakeFlatpak {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeFlatpakState {
                available: HashMap::new(),
                installed: HashMap::new(),
                updates: Vec::new(),
                next_error: None,
                ops: Vec::new(),
                available_flag: true,
            })),
        }
    }

    /// Register an app as available in the fake remote.
    pub fn add_available(&self, app_id: &str, version: &str) {
        let mut s = self.state.lock().unwrap();
        s.available.insert(app_id.to_string(), version.to_string());
    }

    /// Mark an app as already installed.
    pub fn set_installed(&self, app_id: &str, version: &str) {
        let mut s = self.state.lock().unwrap();
        s.installed.insert(app_id.to_string(), version.to_string());
    }

    /// Queue a pending update.
    pub fn add_update(&self, app_id: &str, new_version: &str) {
        let mut s = self.state.lock().unwrap();
        s.updates.push((app_id.to_string(), new_version.to_string()));
    }

    /// Make the next mutating operation fail with the given error.
    pub fn fail_next(&self, err: FlatpakError) {
        let mut s = self.state.lock().unwrap();
        s.next_error = Some(err);
    }

    /// Set whether is_available() returns true.
    pub fn set_available(&self, available: bool) {
        let mut s = self.state.lock().unwrap();
        s.available_flag = available;
    }

    /// Snapshot of currently installed apps.
    pub fn installed_apps(&self) -> HashMap<String, String> {
        self.state.lock().unwrap().installed.clone()
    }

    /// Operations performed so far.
    pub fn operations(&self) -> Vec<FakeFlatpakOp> {
        self.state.lock().unwrap().ops.clone()
    }

    fn take_error(&self) -> Option<FlatpakError> {
        self.state.lock().unwrap().next_error.take()
    }
}

impl Default for FakeFlatpak {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl FlatpakBackend for FakeFlatpak {
    async fn is_installed(&self, app_id: &str) -> FlatpakResult<bool> {
        let s = self.state.lock().unwrap();
        Ok(s.installed.contains_key(app_id))
    }

    async fn installed_version(&self, app_id: &str) -> FlatpakResult<Option<String>> {
        let s = self.state.lock().unwrap();
        Ok(s.installed.get(app_id).cloned())
    }

    async fn install(
        &self,
        app_id: &str,
        progress: impl Fn(FlatpakProgress) + Send + Sync,
    ) -> FlatpakResult<()> {
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        let version = {
            let s = self.state.lock().unwrap();
            s.available
                .get(app_id)
                .cloned()
                .ok_or_else(|| FlatpakError::NotFound(app_id.to_string()))?
        };
        progress(FlatpakProgress { percent: Some(0), status: "Downloading".into() });
        progress(FlatpakProgress { percent: Some(50), status: "Installing".into() });
        progress(FlatpakProgress { percent: Some(100), status: "Finished".into() });
        let mut s = self.state.lock().unwrap();
        s.installed.insert(app_id.to_string(), version);
        s.ops.push(FakeFlatpakOp::Install(app_id.to_string()));
        Ok(())
    }

    async fn remove(
        &self,
        app_id: &str,
        progress: impl Fn(FlatpakProgress) + Send + Sync,
    ) -> FlatpakResult<()> {
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        let s = self.state.lock().unwrap();
        if !s.installed.contains_key(app_id) {
            return Err(FlatpakError::NotFound(app_id.to_string()));
        }
        drop(s);
        progress(FlatpakProgress { percent: Some(50), status: "Removing".into() });
        progress(FlatpakProgress { percent: Some(100), status: "Finished".into() });
        let mut s = self.state.lock().unwrap();
        s.installed.remove(app_id);
        s.ops.push(FakeFlatpakOp::Remove(app_id.to_string()));
        Ok(())
    }

    async fn check_updates(&self) -> FlatpakResult<Vec<(String, String)>> {
        let s = self.state.lock().unwrap();
        Ok(s.updates.clone())
    }

    async fn update_all(
        &self,
        progress: impl Fn(FlatpakProgress) + Send + Sync,
    ) -> FlatpakResult<()> {
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        progress(FlatpakProgress { percent: Some(0), status: "Updating".into() });
        let updates: Vec<_> = {
            let mut s = self.state.lock().unwrap();
            s.updates.drain(..).collect()
        };
        let mut s = self.state.lock().unwrap();
        for (id, ver) in updates {
            s.installed.insert(id, ver);
        }
        s.ops.push(FakeFlatpakOp::UpdateAll);
        progress(FlatpakProgress { percent: Some(100), status: "Finished".into() });
        Ok(())
    }

    async fn list_installed(&self) -> FlatpakResult<Vec<(String, String, String)>> {
        let s = self.state.lock().unwrap();
        Ok(s.installed
            .iter()
            .map(|(id, ver)| {
                // Derive a human name from the app_id: org.gimp.GIMP → GIMP
                let name = id.rsplit('.').next().unwrap_or(id).to_string();
                (id.clone(), name, ver.clone())
            })
            .collect())
    }

    async fn is_available(&self) -> bool {
        self.state.lock().unwrap().available_flag
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn install_marks_app_as_installed() {
        let fp = FakeFlatpak::new();
        fp.add_available("org.gimp.GIMP", "2.10.38");

        assert!(!fp.is_installed("org.gimp.GIMP").await.unwrap());
        fp.install("org.gimp.GIMP", |_| {}).await.unwrap();
        assert!(fp.is_installed("org.gimp.GIMP").await.unwrap());
        assert_eq!(
            fp.installed_version("org.gimp.GIMP").await.unwrap().as_deref(),
            Some("2.10.38")
        );
    }

    #[tokio::test]
    async fn install_unknown_app_returns_not_found() {
        let fp = FakeFlatpak::new();
        let result = fp.install("org.nonexistent.App", |_| {}).await;
        assert_eq!(result, Err(FlatpakError::NotFound("org.nonexistent.App".into())));
    }

    #[tokio::test]
    async fn remove_uninstalls_app() {
        let fp = FakeFlatpak::new();
        fp.add_available("org.videolan.VLC", "3.0.21");
        fp.set_installed("org.videolan.VLC", "3.0.20");

        fp.remove("org.videolan.VLC", |_| {}).await.unwrap();
        assert!(!fp.is_installed("org.videolan.VLC").await.unwrap());
    }

    #[tokio::test]
    async fn fail_next_causes_error() {
        let fp = FakeFlatpak::new();
        fp.add_available("org.test.App", "1.0");
        fp.fail_next(FlatpakError::AuthCancelled);

        let result = fp.install("org.test.App", |_| {}).await;
        assert_eq!(result, Err(FlatpakError::AuthCancelled));
        assert!(!fp.is_installed("org.test.App").await.unwrap());
    }

    #[tokio::test]
    async fn update_all_applies_pending_updates() {
        let fp = FakeFlatpak::new();
        fp.set_installed("org.mozilla.firefox", "132.0");
        fp.add_update("org.mozilla.firefox", "133.0");

        let updates = fp.check_updates().await.unwrap();
        assert_eq!(updates.len(), 1);

        fp.update_all(|_| {}).await.unwrap();
        assert_eq!(
            fp.installed_version("org.mozilla.firefox").await.unwrap().as_deref(),
            Some("133.0")
        );
        assert!(fp.check_updates().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn list_installed_returns_all_apps() {
        let fp = FakeFlatpak::new();
        fp.set_installed("org.gimp.GIMP", "2.10.38");
        fp.set_installed("org.videolan.VLC", "3.0.21");

        let installed = fp.list_installed().await.unwrap();
        assert_eq!(installed.len(), 2);
        assert!(installed.iter().any(|(id, _, _)| id == "org.gimp.GIMP"));
        assert!(installed.iter().any(|(id, _, _)| id == "org.videolan.VLC"));
    }

    #[tokio::test]
    async fn operations_are_recorded() {
        let fp = FakeFlatpak::new();
        fp.add_available("org.test.A", "1.0");
        fp.install("org.test.A", |_| {}).await.unwrap();

        let ops = fp.operations();
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0], FakeFlatpakOp::Install("org.test.A".into()));
    }

    #[tokio::test]
    async fn is_available_reflects_flag() {
        let fp = FakeFlatpak::new();
        assert!(fp.is_available().await);
        fp.set_available(false);
        assert!(!fp.is_available().await);
    }

    #[tokio::test]
    async fn classify_handles_auth_cancelled() {
        let err = FlatpakError::classify_flatpak_output("error: Authentication cancelled", "");
        assert_eq!(err, FlatpakError::AuthCancelled);
    }

    #[tokio::test]
    async fn classify_handles_network_error() {
        let err = FlatpakError::classify_flatpak_output("error: Can't load uri: Network unreachable", "");
        assert_eq!(err, FlatpakError::NetworkDown("error: Can't load uri: Network unreachable".into()));
    }

    #[tokio::test]
    async fn classify_handles_not_found() {
        let err = FlatpakError::classify_flatpak_output("error: No such ref 'org.foo.Bar'", "");
        assert_eq!(err, FlatpakError::NotFound("error: No such ref 'org.foo.Bar'".into()));
    }
}
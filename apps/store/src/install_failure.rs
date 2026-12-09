// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! BL3467: a failed install says what failed (an error code and a plain sentence), can be retried for 24 hours from where the download got to
//! (the partial files apt keeps are the checkpoint: a retry fetches the rest, not the whole package again), and after three failures in a row
//! offers "Report Issue", which opens Help with the diagnostics filled in. The package manager is behind `Installer`, so the tests use a fake.

use crate::store_core::packagekit::PkError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A failed install can be retried for this long.
pub const RETRY_WINDOW_SECS: u64 = 24 * 3600;
/// After this many failures in a row Report Issue is offered.
pub const REPORT_AFTER: u32 = 3;
/// The message shows on at most this many lines.
pub const MESSAGE_LINES: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub pkg: String,
    pub code: String,
    pub message: String,
    /// when the last attempt failed (epoch seconds)
    pub failed_at: u64,
    /// failures in a row, the last one included
    pub consecutive: u32,
    /// bytes of the package already fetched when it failed
    pub checkpoint_bytes: u64,
    pub total_bytes: u64,
}

impl Failure {
    pub fn retry_allowed(&self, now: u64) -> bool {
        now.saturating_sub(self.failed_at) <= RETRY_WINDOW_SECS
    }

    pub fn report_available(&self) -> bool {
        self.consecutive >= REPORT_AFTER
    }

    /// BL4902: plain language — no raw error code on screen; just the short sentence.
    /// (BL3467 kept the code in the saved diagnostics; it is no longer shown to the user.)
    pub fn headline(&self) -> String {
        self.message.clone()
    }

    /// The message with the internal code, for the saved diagnostics only.
    pub fn coded_headline(&self) -> String {
        format!("({}) {}", self.code, self.message)
    }

    /// What a retry will do, in words: "Resumes from 12.0 MiB of 40.0 MiB" (empty when nothing was fetched).
    pub fn resume_note(&self) -> String {
        if self.checkpoint_bytes == 0 {
            return String::new();
        }
        format!("Resumes from {} of {}", crate::updates::format_size(self.checkpoint_bytes), crate::updates::format_size(self.total_bytes.max(self.checkpoint_bytes)))
    }

    /// The diagnostics Report Issue hands to Help.
    pub fn diagnostics(&self, store_version: &str) -> String {
        serde_json::json!({
            "app": "Sankasi Store",
            "store_version": store_version,
            "package": self.pkg,
            "error_code": self.code,
            "error_message": self.message,
            "failed_at": self.failed_at,
            "consecutive_failures": self.consecutive,
            "downloaded_bytes": self.checkpoint_bytes,
            "total_bytes": self.total_bytes,
        })
        .to_string()
    }
}

/// BL3467: the command that opens Help on the report page with the diagnostics file.
pub fn help_command(diagnostics: &Path) -> Vec<String> {
    vec!["sankasi-help".into(), "--topic".into(), "report-issue".into(), "--diagnostics".into(), diagnostics.display().to_string()]
}

/// The error code the Store shows for a message the package manager gave (the worker only has the text).
pub fn code_from_message(m: &str) -> &'static str {
    let l = m.to_lowercase();
    if l.contains("network error") { "SK-NET-01" }
    else if l.contains("authentication") { "SK-AUTH-01" }
    else if l.contains("conflict") { "SK-DEP-01" }
    else if l.contains("not found") { "SK-PKG-404" }
    else if l.contains("d-bus") || l.contains("connection") { "SK-BUS-01" }
    else { "SK-TX-01" }
}

/// The error code the Store shows for a package manager error.
pub fn code_of(e: &PkError) -> &'static str {
    match e {
        PkError::NotFound(_) => "SK-PKG-404",
        PkError::AuthCancelled => "SK-AUTH-01",
        PkError::NetworkDown(_) => "SK-NET-01",
        PkError::PackageConflict(_) => "SK-DEP-01",
        PkError::TransactionFailed(_) => "SK-TX-01",
        PkError::ConnectionError(_) => "SK-BUS-01",
    }
}

/// Where the failures are remembered between runs.
pub struct Ledger {
    path: PathBuf,
    items: Vec<Failure>,
}

impl Ledger {
    pub fn load(path: impl Into<PathBuf>) -> Ledger {
        let path = path.into();
        let items = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Ledger { path, items }
    }

    /// `~/.local/state/sankasi/store-failures.json`.
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("XDG_STATE_HOME").filter(|b| !b.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state"));
        base.join("sankasi/store-failures.json")
    }

    fn save(&self) {
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&self.path, serde_json::to_string(&self.items).unwrap_or_default());
    }

    pub fn get(&self, pkg: &str) -> Option<&Failure> {
        self.items.iter().find(|f| f.pkg == pkg)
    }

    /// Forget what is older than the retry window.
    pub fn prune(&mut self, now: u64) {
        let before = self.items.len();
        self.items.retain(|f| f.retry_allowed(now));
        if self.items.len() != before {
            self.save();
        }
    }

    pub fn clear(&mut self, pkg: &str) {
        self.items.retain(|f| f.pkg != pkg);
        self.save();
    }

    /// Record a failure the worker reported: the count in a row continues from the last one.
    pub fn record_reported(&mut self, mut f: Failure) -> Failure {
        f.consecutive = self.get(&f.pkg).map(|p| p.consecutive).unwrap_or(0) + 1;
        self.record(f.clone());
        f
    }

    #[cfg(test)]
    pub fn force_for_test(&mut self, f: Failure) {
        self.record(f);
    }

    fn record(&mut self, f: Failure) {
        self.items.retain(|x| x.pkg != f.pkg);
        self.items.push(f);
        self.save();
    }
}

/// The package manager, as far as an install attempt needs it.
pub trait Installer {
    /// Install `pkg`; `resume_from` bytes are already in the cache.
    fn install(&mut self, pkg: &str, resume_from: u64) -> Result<(), PkError>;
    /// How much of `pkg` the cache holds now.
    fn checkpoint(&self, pkg: &str) -> u64;
    fn total_bytes(&self, pkg: &str) -> u64;
}

/// The bytes apt has fetched of `pkg`: its partial files under `partial_dir` (`/var/cache/apt/archives/partial`).
pub fn partial_bytes(partial_dir: &Path, pkg: &str) -> u64 {
    let prefix = format!("{pkg}_");
    std::fs::read_dir(partial_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

/// One attempt: on success the failure is forgotten; on failure it is recorded with its code, the checkpoint and the count in a row.
pub fn attempt(ledger: &mut Ledger, inst: &mut dyn Installer, pkg: &str, now: u64) -> Result<(), Failure> {
    ledger.prune(now);
    let previous = ledger.get(pkg).cloned();
    let resume = previous.as_ref().map(|f| f.checkpoint_bytes).unwrap_or(0).max(inst.checkpoint(pkg));
    match inst.install(pkg, resume) {
        Ok(()) => {
            ledger.clear(pkg);
            Ok(())
        }
        Err(e) => {
            let f = Failure {
                pkg: pkg.to_string(),
                code: code_of(&e).to_string(),
                message: e.user_message(),
                failed_at: now,
                consecutive: previous.map(|p| p.consecutive).unwrap_or(0) + 1,
                checkpoint_bytes: inst.checkpoint(pkg),
                total_bytes: inst.total_bytes(pkg),
            };
            ledger.record(f.clone());
            Err(f)
        }
    }
}

/// Retry: refused after the 24 hours.
pub fn retry(ledger: &mut Ledger, inst: &mut dyn Installer, pkg: &str, now: u64) -> Result<(), RetryError> {
    match ledger.get(pkg) {
        None => Err(RetryError::NothingToRetry),
        Some(f) if !f.retry_allowed(now) => Err(RetryError::TooLate),
        Some(_) => attempt(ledger, inst, pkg, now).map_err(RetryError::Failed),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RetryError {
    NothingToRetry,
    /// the failure is older than 24 hours
    TooLate,
    Failed(Failure),
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A package of `total` bytes that downloads `chunk` bytes per attempt and fails on the network `fail_times` times.
    struct Fake {
        total: u64,
        have: u64,
        fail_times: u32,
        fetched_per_attempt: Vec<u64>,
        chunk: u64,
    }

    impl Installer for Fake {
        fn install(&mut self, _pkg: &str, resume_from: u64) -> Result<(), PkError> {
            // the cache is the checkpoint: what is already there is not fetched again
            self.have = self.have.max(resume_from);
            let before = self.have;
            if self.fail_times > 0 {
                self.fail_times -= 1;
                self.have = (self.have + self.chunk).min(self.total - 1);
                self.fetched_per_attempt.push(self.have - before);
                return Err(PkError::NetworkDown("connection reset".into()));
            }
            self.fetched_per_attempt.push(self.total - self.have);
            self.have = self.total;
            Ok(())
        }

        fn checkpoint(&self, _pkg: &str) -> u64 {
            self.have
        }

        fn total_bytes(&self, _pkg: &str) -> u64 {
            self.total
        }
    }

    fn fake(fail_times: u32) -> Fake {
        Fake { total: 40_000_000, have: 0, fail_times, fetched_per_attempt: vec![], chunk: 12_000_000 }
    }

    fn ledger() -> (tempfile::TempDir, Ledger) {
        let d = tempfile::tempdir().unwrap();
        let l = Ledger::load(d.path().join("failures.json"));
        (d, l)
    }

    #[test]
    fn a_network_failure_mid_install_records_the_code_the_message_and_the_checkpoint() {
        let (_d, mut l) = ledger();
        let mut inst = fake(1);
        let f = attempt(&mut l, &mut inst, "firefox", 1000).unwrap_err();
        assert_eq!(f.code, "SK-NET-01");
        assert!(f.message.starts_with("Network error: connection reset"), "{}", f.message);
        assert_eq!((f.checkpoint_bytes, f.total_bytes, f.consecutive), (12_000_000, 40_000_000, 1));
        // BL4902: the headline is the plain message; the code lives in coded_headline()
        assert!(f.headline().starts_with("Network error"), "{}", f.headline());
        assert!(f.coded_headline().starts_with("(SK-NET-01) Network error"), "{}", f.coded_headline());

        assert_eq!(f.resume_note(), "Resumes from 12.0 MB of 40.0 MB");
    }

    #[test]
    fn retry_resumes_from_the_checkpoint_and_fetches_only_the_rest() {
        let (_d, mut l) = ledger();
        let mut inst = fake(1);
        attempt(&mut l, &mut inst, "firefox", 1000).unwrap_err();
        retry(&mut l, &mut inst, "firefox", 1100).unwrap();
        assert_eq!(inst.fetched_per_attempt, [12_000_000, 28_000_000], "the second attempt fetched the remaining 28 MB, not all 40");
        assert!(l.get("firefox").is_none(), "a success forgets the failure");
    }

    #[test]
    fn retry_is_available_for_24_hours_and_not_after() {
        let (_d, mut l) = ledger();
        let mut inst = fake(1);
        attempt(&mut l, &mut inst, "firefox", 1000).unwrap_err();
        let f = l.get("firefox").unwrap().clone();
        assert!(f.retry_allowed(1000 + RETRY_WINDOW_SECS));
        assert!(!f.retry_allowed(1000 + RETRY_WINDOW_SECS + 1));
        assert_eq!(retry(&mut l, &mut inst, "firefox", 1000 + RETRY_WINDOW_SECS + 1), Err(RetryError::TooLate));
        assert_eq!(retry(&mut l, &mut inst, "nothing", 1000), Err(RetryError::NothingToRetry));
    }

    #[test]
    fn three_failures_in_a_row_offer_report_issue_and_two_do_not() {
        let (_d, mut l) = ledger();
        let mut inst = fake(5);
        attempt(&mut l, &mut inst, "firefox", 1000).unwrap_err();
        assert!(!l.get("firefox").unwrap().report_available());
        retry(&mut l, &mut inst, "firefox", 1010).unwrap_err();
        assert!(!l.get("firefox").unwrap().report_available(), "two");
        match retry(&mut l, &mut inst, "firefox", 1020) {
            Err(RetryError::Failed(f)) => {
                assert_eq!(f.consecutive, 3);
                assert!(f.report_available(), "three");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_report_carries_the_diagnostics_and_a_success_in_between_resets_the_count() {
        let (_d, mut l) = ledger();
        let mut inst = fake(1);
        let f = attempt(&mut l, &mut inst, "firefox", 1000).unwrap_err();
        let d: serde_json::Value = serde_json::from_str(&f.diagnostics("1.2.3")).unwrap();
        assert_eq!(d["package"], "firefox");
        assert_eq!(d["error_code"], "SK-NET-01");
        assert_eq!(d["consecutive_failures"], 1);
        assert_eq!(d["downloaded_bytes"], 12_000_000);
        assert_eq!(d["store_version"], "1.2.3");
        retry(&mut l, &mut inst, "firefox", 1100).unwrap();
        let mut again = fake(1);
        let f2 = attempt(&mut l, &mut again, "firefox", 2000).unwrap_err();
        assert_eq!(f2.consecutive, 1, "after a success the count starts again");
    }

    #[test]
    fn the_ledger_survives_a_restart_and_forgets_what_is_over_24_hours_old() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("f.json");
        {
            let mut l = Ledger::load(&path);
            attempt(&mut l, &mut fake(1), "firefox", 1000).unwrap_err();
        }
        let mut l = Ledger::load(&path);
        assert_eq!(l.get("firefox").unwrap().consecutive, 1, "read back");
        l.prune(1000 + RETRY_WINDOW_SECS + 5);
        assert!(l.get("firefox").is_none());
        assert!(Ledger::load(&path).get("firefox").is_none(), "and the file says so");
    }

    #[test]
    fn partial_bytes_counts_the_package_files_apt_left_behind() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("firefox_130.0_amd64.deb"), vec![0u8; 5000]).unwrap();
        std::fs::write(d.path().join("firefox-esr_1.0_amd64.deb"), vec![0u8; 9000]).unwrap();
        std::fs::write(d.path().join("vim_9.0_amd64.deb"), vec![0u8; 700]).unwrap();
        assert_eq!(partial_bytes(d.path(), "firefox"), 5000, "firefox-esr is another package");
        assert_eq!(partial_bytes(d.path(), "gone"), 0);
    }

    #[test]
    fn every_error_has_its_own_code() {
        let codes: std::collections::HashSet<&str> = [PkError::NotFound("x".into()), PkError::AuthCancelled, PkError::NetworkDown("x".into()), PkError::PackageConflict("x".into()), PkError::TransactionFailed("x".into()), PkError::ConnectionError("x".into())].iter().map(code_of).collect();
        assert_eq!(codes.len(), 6);
    }
}

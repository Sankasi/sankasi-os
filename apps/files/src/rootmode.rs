//! BL1917: Root mode. An elevated browse session shows a persistent banner naming the elevated operation, ends after 5
//! minutes without activity, and is never granted for network or removable locations. The grant itself is polkit's, for that
//! exact operation (`org.sankasi.files.browse-root`).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::capabilities::{detect, ProviderKind};
use crate::perms::{AuthDecision, Authorizer};
use std::path::{Path, PathBuf};

pub const ACTION: &str = "org.sankasi.files.browse-root";
/// Idle time after which the session ends.
pub const IDLE_SECS: u64 = 5 * 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootSession {
    /// The elevated operation, as the banner names it.
    pub operation: String,
    pub path: PathBuf,
    last: u64,
    /// BL1995: when polkit stops keeping the authorisation (the banner's timer): five minutes from the grant, whatever the
    /// activity. None for a session without a helper behind it.
    hard_expiry: Option<u64>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Network and removable places never get a root session by default.
    Location(&'static str),
    Denied,
    Cancelled,
}

impl RootSession {
    pub fn banner_text(&self) -> String {
        format!("Root mode: {}", self.operation)
    }

    /// Activity keeps the session alive.
    pub fn touch(&mut self, now: u64) {
        self.last = now;
    }

    pub fn expired(&self, now: u64) -> bool {
        now.saturating_sub(self.last) >= IDLE_SECS || self.hard_expiry.is_some_and(|e| now >= e)
    }

    /// A session the helper granted: it lasts as long as the authorisation does (`valid_secs` from `now`).
    pub fn granted(operation: String, path: PathBuf, now: u64, valid_secs: u64) -> RootSession {
        RootSession { operation, path, last: now, hard_expiry: Some(now + valid_secs) }
    }

    /// BL1995: the moment the banner counts down to.
    pub fn expires_at(&self) -> u64 {
        let idle = self.last + IDLE_SECS;
        self.hard_expiry.map_or(idle, |h| h.min(idle))
    }
}

/// Network and removable places never get an elevated browse.
pub fn check_location(path: &Path) -> Result<(), Refusal> {
    let kind = detect(path);
    if kind != ProviderKind::Local {
        return Err(Refusal::Location(kind.label()));
    }
    Ok(())
}

/// Ask for a root browse session of `path`. Places that are not the local disk are refused before polkit is asked.
pub fn start(path: &Path, auth: &dyn Authorizer, now: u64) -> Result<RootSession, Refusal> {
    let kind = detect(path);
    if kind != ProviderKind::Local {
        return Err(Refusal::Location(kind.label()));
    }
    let operation = format!("browsing {} as administrator", path.display());
    let details = vec![("operation".to_string(), operation.clone()), ("path".to_string(), path.display().to_string())];
    match auth.decide(ACTION, &details) {
        AuthDecision::Yes => Ok(RootSession { operation, path: path.to_path_buf(), last: now, hard_expiry: None }),
        AuthDecision::No => Err(Refusal::Denied),
        AuthDecision::Cancelled => Err(Refusal::Cancelled),
    }
}

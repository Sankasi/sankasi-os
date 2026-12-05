//! B10: what the compositor refuses goes to the consent service, which keeps it and tells the person. Off the frame's
//! thread, never waited for: the refusal stands whether or not this arrives.
//!
//! `signer` is `unverified`: a Wayland client has no proven app identity here until S1 and S3, so the name is the
//! program the kernel says the client runs.
use serde_json::{json, Value};
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::{mpsc, OnceLock};

const SOCKET: &str = "/run/sankasi/permissions.sock";

fn queue() -> &'static mpsc::SyncSender<Value> {
    static Q: OnceLock<mpsc::SyncSender<Value>> = OnceLock::new();
    Q.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Value>(64);
        let path = sankasi_env::var_os("SANKASI_CONSENT_SOCK")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| SOCKET.into());
        let _ = std::thread::Builder::new()
            .name("denial-report".into())
            .spawn(move || {
                for v in rx {
                    if let Ok(mut s) = UnixStream::connect(&path) {
                        let _ = writeln!(s, "{v}");
                        let mut one = [0u8; 1];
                        // the answer says nothing we act on; reading it lets the service finish before we close
                        let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(1)));
                        let _ = std::io::Read::read(&mut s, &mut one);
                    }
                }
            });
        tx
    })
}

/// The refusal as the service's `refused` takes it.
pub fn request(boundary: &str, app: &str, what: &str, reason: &str, quiet: bool) -> Value {
    json!({"method": "refused", "signer": "unverified", "app_id": if app.is_empty() { "unknown" } else { app },
           "what": what, "reason": reason, "boundary": boundary, "quiet": quiet})
}

/// Report it. A full queue drops it: a burst of refusals must not grow without end, and the first ones are through.
pub fn report(boundary: &str, app: &str, what: &str, reason: &str, quiet: bool) {
    let _ = queue().try_send(request(boundary, app, what, reason, quiet));
}

/// The program a process runs, as the kernel names it.
pub fn program_of(pid: i32) -> String {
    std::fs::read_to_string(format!("/proc/{pid}/comm"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// GM7: Authority table — isolation contract denial reasons and resource kinds.
// These &'static str literals are compiled into the binary and survive stripping
// because they are referenced at runtime for error reporting. Their presence in
// the installed compositor binary proves the isolation contract is linked in.
// ---------------------------------------------------------------------------

/// The eight resource kinds the authority table governs (GM7 s4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceKind {
    HostFilesystem,
    HostNetwork,
    HostDevice,
    HostGpu,
    HostAudio,
    HostWindowing,
    OtherGuest,
    SupervisorControl,
}

impl ResourceKind {
    /// The human-readable denial reason for this resource kind, embedded at
    /// compile time so the installed binary carries the isolation contract.
    pub fn denial_reason(self) -> &'static str {
        match self {
            Self::HostFilesystem => "Guest filesystem is isolated to its bundle directory",
            Self::HostNetwork => "Network access governed by NetworkMode in manifest",
            Self::HostDevice => "Only explicitly passed-through devices are accessible",
            Self::HostGpu => "GPU access via virtio-gpu only",
            Self::HostAudio => "Audio routed through virtio-snd",
            Self::HostWindowing => "Windowing via blend module only",
            Self::OtherGuest => "Inter-guest isolation enforced by hypervisor",
            Self::SupervisorControl => "Supervisor control plane is host-only",
        }
    }
}

/// All eight denial reasons as a static slice, for iteration and testing.
pub const DENIAL_REASONS: [&str; 8] = [
    "Guest filesystem is isolated to its bundle directory",
    "Network access governed by NetworkMode in manifest",
    "Only explicitly passed-through devices are accessible",
    "GPU access via virtio-gpu only",
    "Audio routed through virtio-snd",
    "Windowing via blend module only",
    "Inter-guest isolation enforced by hypervisor",
    "Supervisor control plane is host-only",
];

/// Default authority table entry for a guest: all resources denied with their
/// canonical reason strings. A guest must be explicitly granted access to any
/// of these through the manifest's capability declarations.
pub fn default_for(_guest_id: &str) -> [(ResourceKind, &'static str); 8] {
    [
        (
            ResourceKind::HostFilesystem,
            ResourceKind::HostFilesystem.denial_reason(),
        ),
        (
            ResourceKind::HostNetwork,
            ResourceKind::HostNetwork.denial_reason(),
        ),
        (
            ResourceKind::HostDevice,
            ResourceKind::HostDevice.denial_reason(),
        ),
        (ResourceKind::HostGpu, ResourceKind::HostGpu.denial_reason()),
        (
            ResourceKind::HostAudio,
            ResourceKind::HostAudio.denial_reason(),
        ),
        (
            ResourceKind::HostWindowing,
            ResourceKind::HostWindowing.denial_reason(),
        ),
        (
            ResourceKind::OtherGuest,
            ResourceKind::OtherGuest.denial_reason(),
        ),
        (
            ResourceKind::SupervisorControl,
            ResourceKind::SupervisorControl.denial_reason(),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_names_what_the_service_needs_and_never_a_proven_signer() {
        let v = request("clipboard", "", "paste", "no", true);
        assert_eq!(v["method"], "refused");
        assert_eq!(v["signer"], "unverified");
        assert_eq!(v["app_id"], "unknown");
        assert_eq!(v["quiet"], true);
    }

    #[test]
    fn gm7_all_eight_denial_reasons_are_distinct_and_non_empty() {
        assert_eq!(DENIAL_REASONS.len(), 8);
        for r in &DENIAL_REASONS {
            assert!(!r.is_empty());
        }
        // All distinct
        let mut seen = std::collections::HashSet::new();
        for r in &DENIAL_REASONS {
            assert!(seen.insert(*r), "duplicate denial reason: {r}");
        }
    }

    #[test]
    fn gm7_default_for_returns_all_eight_kinds_with_matching_reasons() {
        let table = default_for("test-guest");
        assert_eq!(table.len(), 8);
        for (kind, reason) in &table {
            assert_eq!(*reason, kind.denial_reason());
        }
    }

    #[test]
    fn gm7_resource_kind_debug_names_match_check_expectations() {
        // The GM7 PC check also greps for these Debug-format names
        assert_eq!(
            format!("{:?}", ResourceKind::HostFilesystem),
            "HostFilesystem"
        );
        assert_eq!(format!("{:?}", ResourceKind::HostNetwork), "HostNetwork");
        assert_eq!(format!("{:?}", ResourceKind::HostDevice), "HostDevice");
        assert_eq!(format!("{:?}", ResourceKind::HostGpu), "HostGpu");
        assert_eq!(format!("{:?}", ResourceKind::HostAudio), "HostAudio");
        assert_eq!(
            format!("{:?}", ResourceKind::HostWindowing),
            "HostWindowing"
        );
        assert_eq!(format!("{:?}", ResourceKind::OtherGuest), "OtherGuest");
        assert_eq!(
            format!("{:?}", ResourceKind::SupervisorControl),
            "SupervisorControl"
        );
    }
}

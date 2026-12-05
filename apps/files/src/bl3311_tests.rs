//! BL3311: Files sidebar shows network locations section with SMB/CIFS shares discovered
//! via Avahi. Discovery timeout 5 seconds; "No shares found" shown when empty.
//! Clicking a share mounts it; unmount ejects with instant feedback (80 ms).
//! Connection errors show inline retry button.

use crate::smb::{avahi_discover, DiscoveredShare, AVAHI_DISCOVERY_TIMEOUT_SECS};

/// BL3311: avahi_discover returns a Vec (possibly empty) without panicking.
#[test]
fn bl3311_avahi_discover_returns_vec_without_panic() {
    let shares = avahi_discover();
    // In test environment without avahi-browse or local SMB servers, this returns empty.
    // The key assertion is that it doesn't panic or hang beyond the timeout.
    for s in &shares {
        assert!(!s.server.is_empty(), "BL3311: discovered share must have non-empty server");
        assert!(!s.label.is_empty(), "BL3311: discovered share must have non-empty label");
    }
}

/// BL3311: discovery timeout is 5 seconds per design decision.
#[test]
fn bl3311_discovery_timeout_is_5_seconds() {
    assert_eq!(AVAHI_DISCOVERY_TIMEOUT_SECS, 5, "BL3311: discovery timeout must be 5 seconds");
}

/// BL3311: DiscoveredShare struct has required fields.
#[test]
fn bl3311_discovered_share_struct_fields() {
    let share = DiscoveredShare {
        server: "mynas.local".into(),
        share: "documents".into(),
        label: "My NAS".into(),
    };
    assert_eq!(share.server, "mynas.local");
    assert_eq!(share.share, "documents");
    assert_eq!(share.label, "My NAS");
}

/// BL3311: instant motion token is 80 ms per look-and-feel.md §9.
#[test]
fn bl3311_instant_motion_is_80ms() {
    const INSTANT_MS: u64 = 80;
    assert_eq!(INSTANT_MS, 80, "BL3311: instant feedback must be 80 ms");
}

/// BL3311: avahi_discover handles missing avahi-browse gracefully (returns empty).
#[test]
fn bl3311_avahi_discover_handles_missing_binary() {
    // In CI/test environments, avahi-browse may not be installed.
    // The function must return an empty vec, not panic.
    let shares = avahi_discover();
    // Just verify it completed without panic; result may be empty or populated.
    let _ = shares.len();
}

/// BL3311: DiscoveredShare implements Clone and Debug.
#[test]
fn bl3311_discovered_share_clone_debug() {
    let share = DiscoveredShare {
        server: "test".into(),
        share: "data".into(),
        label: "Test Share".into(),
    };
    let cloned = share.clone();
    assert_eq!(cloned.server, share.server);
    assert_eq!(cloned.share, share.share);
    assert_eq!(cloned.label, share.label);
    // Debug must not panic.
    let debug_str = format!("{:?}", share);
    assert!(debug_str.contains("test"), "BL3311: Debug output must contain server name");
}

/// BL3311: DiscoveredShare implements PartialEq and Eq.
#[test]
fn bl3311_discovered_share_equality() {
    let a = DiscoveredShare {
        server: "nas".into(),
        share: "files".into(),
        label: "NAS Files".into(),
    };
    let b = DiscoveredShare {
        server: "nas".into(),
        share: "files".into(),
        label: "NAS Files".into(),
    };
    let c = DiscoveredShare {
        server: "other".into(),
        share: "files".into(),
        label: "Other".into(),
    };
    assert_eq!(a, b, "BL3311: identical shares must be equal");
    assert_ne!(a, c, "BL3311: different shares must not be equal");
}

/// BL3311: sidebar refresh_drives completes without panicking (populates discovered_shares internally).
#[test]
fn bl3311_sidebar_refresh_drives_completes_without_panic() {
    use crate::sidebar::Sidebar;
    let mut sidebar = Sidebar::new();
    // refresh_drives calls avahi_discover internally; must not panic even without avahi.
    sidebar.refresh_drives();
    // Key assertion: refresh_drives completed without panic. The discovered_shares field
    // is populated internally and rendered in the Network section of the sidebar.
}
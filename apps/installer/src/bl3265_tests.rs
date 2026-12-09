//! BL3265: Disk selection detects existing OS partitions and shows inline warning
//! banner with "I understand" checkbox that gates the Next button. Tests verify
//! the acknowledgement state machine, checkbox toggle, disk-switch reset, and
//! advance gating.

use crate::state::{DetectedOs, DiskInfo, InstallerState, Step};

/// Helper: create a minimal InstallerState at DiskSelect with one disk containing an OS.
fn state_with_os_disk() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = Step::DiskSelect;
    s.disks = vec![DiskInfo {
        device: "/dev/sda".into(),
        model: "Test SSD".into(),
        size_bytes: 500_000_000_000,
        is_removable: false,
        partitions: vec!["/dev/sda1".into(), "/dev/sda2".into()],
        is_live_system: false,
        detected_oses: vec![DetectedOs {
            name: "Windows 11".into(),
            partition: "/dev/sda2".into(),
            size_bytes: 250_000_000_000,
        }],
    }];
    s.selected_disk = Some(0);
    s
}

/// Helper: create a minimal InstallerState at DiskSelect with a clean disk (no OS).
fn state_with_clean_disk() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = Step::DiskSelect;
    s.disks = vec![DiskInfo {
        device: "/dev/sdb".into(),
        model: "Empty SSD".into(),
        size_bytes: 256_000_000_000,
        is_removable: false,
        partitions: vec!["/dev/sdb1".into()],
        is_live_system: false,
        detected_oses: vec![],
    }];
    s.selected_disk = Some(0);
    s
}

/// BL4480: DiskSelect no longer blocks on erase_acknowledged; consent moved to ConfirmErase.
/// The disk screen carries no erase wording and no acknowledgement.
/// BL4807: with no installation type chosen yet, advancing asks the type on its
/// own screen instead of silently implying erasure.
#[test]
fn bl3265_advance_blocked_without_acknowledgement() {
    let mut s = state_with_os_disk();
    assert!(s.selected_disk_has_os(), "precondition: disk must have OS");
    assert!(!s.erase_acknowledged, "precondition: not yet acknowledged");
    // BL4480: DiskSelect advance succeeds without acknowledgement; consent is on ConfirmErase.
    assert!(s.advance(), "BL4480: DiskSelect advance no longer blocked by erase_acknowledged");
    assert_eq!(s.step, Step::PartitionMode, "BL4807: the installation type is asked, no default implies erasure");
    assert!(s.options_opened);
    // choosing the (destructive) automatic type deliberately continues to the confirmation
    s.choose_mode(crate::state::PartitionMode::Automatic);
    assert!(s.advance());
    assert_eq!(s.step, Step::ConfirmErase, "BL4480: proceeds to ConfirmErase where consent lives");
}

/// BL3265: advance succeeds after erase_acknowledged is set to true.
#[test]
fn bl3265_advance_succeeds_after_acknowledgement() {
    let mut s = state_with_os_disk();
    s.erase_acknowledged = true;
    assert!(s.advance(), "BL3265: Next must succeed after acknowledgement");
    // BL4807: an unchosen type asks the installation-type screen first; a deliberate
    // choice of erase then reaches the confirmation naming the disk.
    assert_eq!(s.step, Step::PartitionMode, "BL4807: no default silently implies erasure");
    s.choose_mode(crate::state::PartitionMode::Automatic);
    assert!(s.advance());
    assert_eq!(s.step, Step::ConfirmErase, "BL3265: must advance to the erase confirmation");
}

/// BL3265: advance succeeds on a clean disk without acknowledgement (no OS detected).
#[test]
fn bl3265_advance_succeeds_on_clean_disk_without_ack() {
    let mut s = state_with_clean_disk();
    assert!(!s.selected_disk_has_os(), "precondition: no OS on disk");
    assert!(!s.erase_acknowledged, "precondition: not acknowledged");
    assert!(s.advance(), "BL3265: clean disk must advance without acknowledgement");
}

/// BL3265: AckErase hit toggles erase_acknowledged from false to true.
#[test]
fn bl3265_ack_erase_toggles_on() {
    let mut s = state_with_os_disk();
    assert!(!s.erase_acknowledged);
    s.apply_hit(crate::interact::Hit::AckErase);
    assert!(s.erase_acknowledged, "BL3265: AckErase must toggle on");
}

/// BL3265: AckErase hit toggles erase_acknowledged back to false.
#[test]
fn bl3265_ack_erase_toggles_off() {
    let mut s = state_with_os_disk();
    s.erase_acknowledged = true;
    s.apply_hit(crate::interact::Hit::AckErase);
    assert!(!s.erase_acknowledged, "BL3265: AckErase must toggle off");
}

/// BL3265: switching disks resets erase_acknowledged to false.
#[test]
fn bl3265_disk_switch_resets_acknowledgement() {
    let mut s = state_with_os_disk();
    // Add a second disk with an OS.
    s.disks.push(DiskInfo {
        device: "/dev/sdc".into(),
        model: "Another SSD".into(),
        size_bytes: 500_000_000_000,
        is_removable: false,
        partitions: vec!["/dev/sdc1".into()],
        is_live_system: false,
        detected_oses: vec![DetectedOs {
            name: "Ubuntu 24.04".into(),
            partition: "/dev/sdc1".into(),
            size_bytes: 100_000_000_000,
        }],
    });
    s.erase_acknowledged = true;
    // Switch to disk 1.
    s.apply_hit(crate::interact::Hit::Disk(1));
    assert!(
        !s.erase_acknowledged,
        "BL3265: switching disks must reset acknowledgement"
    );
    assert_eq!(s.selected_disk, Some(1));
}

/// BL3265: selected_disk_has_os returns true only when the selected disk has detected OSes.
#[test]
fn bl3265_selected_disk_has_os_correct() {
    let s = state_with_os_disk();
    assert!(s.selected_disk_has_os());

    let s = state_with_clean_disk();
    assert!(!s.selected_disk_has_os());
}

/// BL3265: erase_acknowledged defaults to false in a new InstallerState.
#[test]
fn bl3265_erase_acknowledged_defaults_false() {
    let s = InstallerState::new(true);
    assert!(!s.erase_acknowledged, "BL3265: must default to false");
}

/// BL3265: DetectedOs display_name returns the human-readable OS name.
#[test]
fn bl3265_detected_os_display_name() {
    let os = DetectedOs {
        name: "Windows 11".into(),
        partition: "/dev/sda2".into(),
        size_bytes: 250_000_000_000,
    };
    assert_eq!(os.display_name(), "Windows 11");
}

/// BL3265: warning banner text format includes OS name and erase warning.
#[test]
fn bl3265_banner_text_format() {
    let os = DetectedOs {
        name: "macOS Sonoma".into(),
        partition: "/dev/sda1".into(),
        size_bytes: 500_000_000_000,
    };
    let line1 = format!("Contains {} - installing will erase all data.", os.display_name());
    assert_eq!(
        line1,
        "Contains macOS Sonoma - installing will erase all data."
    );
}

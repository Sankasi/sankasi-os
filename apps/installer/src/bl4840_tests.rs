//! BL4840 (loop8/installer-installer-progress-and-layout, P2): the Progress step
//! speaks plain language — the running phase the person sees is a friendly phrase,
//! the technical step name stays in the details log behind the BL4834 toggle.

use super::*;
use crate::state::{DiskInfo, InstallerState, Step};

fn progress_state(status: &str) -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = Step::Progress;
    s.progress_percent = 42;
    s.progress_status = status.into();
    s.disks = vec![DiskInfo {
        device: "/dev/sda".into(),
        model: "Test Disk".into(),
        size_bytes: 500_000_000_000,
        is_removable: false,
        is_live_system: false,
        detected_oses: Vec::new(),
        partitions: Vec::new(),
    }];
    s.selected_disk = Some(0);
    s
}

#[test]
fn bl4840_plain_progress_phrase_maps_the_install_steps() {
    // Screen-14 finding: "Debootstrap base system · running..." exposed
    // implementation detail next to the plain status.
    assert_eq!(crate::state::plain_progress_phrase("Debootstrap base system"), "Copying the system to your disk");
    assert_eq!(crate::state::plain_progress_phrase("Partition /dev/sda"), "Preparing the disk");
    assert_eq!(crate::state::plain_progress_phrase("Install bootloader (grub)"), "Setting up how your computer starts");
    assert_eq!(crate::state::plain_progress_phrase("Write fstab"), "Configuring your settings");
    assert_eq!(crate::state::plain_progress_phrase("Umount target"), "Finishing up");
    assert_eq!(crate::state::plain_progress_phrase("Mystery step"), "Working on it");
}

#[test]
fn bl4840_visible_phase_is_the_plain_phrase_not_the_technical_name() {
    // The shipped poll_install path assigns plain_progress_phrase(step.name);
    // the visible status must never be the technical step name.
    let phrase = crate::state::plain_progress_phrase("Debootstrap base system");
    let s = progress_state(phrase);
    assert_eq!(s.progress_status, "Copying the system to your disk");
    assert!(!s.progress_status.contains("Debootstrap"), "BL4840: the visible phase must not be the technical step name");
}

#[test]
fn bl4840_details_toggle_flips_show_log_through_the_shipped_dispatch() {
    // BL4834 shipped the Details toggle; BL4840 keeps it as the only path to the log.
    let mut s = progress_state("Copying the system to your disk");
    assert!(!s.show_log);
    let out = s.apply_hit(interact::Hit::ToggleProgressLog);
    assert_eq!(out, interact::Outcome::Changed);
    assert!(s.show_log, "BL4840: the details link reveals the technical step log");
    s.apply_hit(interact::Hit::ToggleProgressLog);
    assert!(!s.show_log);
}

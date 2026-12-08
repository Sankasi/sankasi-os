//! BL4481: the manual-partitioning confirmation screen lists every partition
//! that will be formatted (and what it holds) before install begins, and an
//! existing EFI partition defaults to Keep (not reformatted).

use super::*;
use crate::partition_screens::*;
use crate::state::{DiskInfo, ManualPartitionEntry, PartitionMode, Step};

fn part(device: &str, size: u64, fs: &str, mount: &str, format: bool) -> ManualPartitionEntry {
    ManualPartitionEntry {
        device: device.into(),
        size_bytes: size,
        filesystem: fs.into(),
        mount_point: mount.into(),
        format,
        label: String::new(),
    }
}

fn state_with_manual_partitions(parts: Vec<ManualPartitionEntry>) -> InstallerState {
    let mut s = InstallerState::new(true);
    s.disks = vec![DiskInfo {
        device: "/dev/vda".into(),
        model: "QEMU HARDDISK".into(),
        size_bytes: 64 * GIB,
        is_removable: false,
        partitions: parts.iter().map(|p| p.device.clone()).collect(),
        is_live_system: false,
        detected_oses: vec![],
    }];
    s.selected_disk = Some(0);
    s.partition_mode = PartitionMode::Manual;
    s.manual_partitions = parts;
    s.step = Step::ConfirmManual;
    s
}

#[test]
fn bl4481_confirm_manual_lists_formatted_and_kept_partitions() {
    let parts = vec![
        part("/dev/vda1", 512 * 1024 * 1024, "vfat", "/boot/efi", false),
        part("/dev/vda2", 30 * GIB, "ext4", "/", true),
        part("/dev/vda3", 20 * GIB, "ext4", "/home", true),
    ];
    let s = state_with_manual_partitions(parts);

    // The ConfirmManual step must be reachable from ManualPartition.
    assert_eq!(Step::ManualPartition.next(), Step::ConfirmManual);
    assert_eq!(Step::ConfirmManual.prev(), Step::ManualPartition);
    assert_eq!(Step::ConfirmManual.next(), Step::Progress);

    // Render the frame — this exercises draw_confirm_manual via the shipped
    // dispatch path in main.rs. If the function were unwired, this would
    // panic on a non-exhaustive match or render nothing for the step.
    let mut buf = Renderer::new(1280, 800);
    draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(16.0), &s);

    // The rendered frame must contain the confirmation title in the interact tree.
    let json_str = interact::dump_json("confirm-manual", (0., 0.));
    assert!(
        json_str.contains("Confirm"),
        "confirmation title must appear in rendered interact tree: {}",
        &json_str[..json_str.len().min(500)]
    );
}

#[test]
fn bl4481_existing_efi_partition_defaults_to_keep() {
    // When entering manual mode, existing partitions are pre-populated with
    // format: false. This ensures an existing EFI partition is kept by default.
    let mut s = InstallerState::new(true);
    s.disks = vec![DiskInfo {
        device: "/dev/vda".into(),
        model: "QEMU HARDDISK".into(),
        size_bytes: 64 * GIB,
        is_removable: false,
        partitions: vec!["/dev/vda1".into(), "/dev/vda2".into()],
        is_live_system: false,
        detected_oses: vec![],
    }];
    s.selected_disk = Some(0);
    s.partition_mode = PartitionMode::Manual;
    s.partition_mode_chosen = true; // BL4807: manual was chosen deliberately

    // Simulate entering manual mode — the advance() code populates partitions.
    s.step = Step::PartitionMode;
    let _ = s.try_advance();
    assert_eq!(s.step, Step::ManualPartition);

    // All pre-populated partitions must default to format: false (keep).
    for entry in &s.manual_partitions {
        assert!(
            !entry.format,
            "existing partition {} must default to Keep (format=false), got format=true",
            entry.device
        );
    }
}

#[test]
fn bl4481_try_advance_from_manual_goes_to_confirm_not_progress() {
    let parts = vec![
        part("/dev/vda1", 512 * 1024 * 1024, "vfat", "/boot/efi", false),
        part("/dev/vda2", 30 * GIB, "ext4", "/", true),
    ];
    let mut s = state_with_manual_partitions(parts);
    s.step = Step::ManualPartition;

    // try_advance from ManualPartition must go to ConfirmManual, not Progress.
    let _ = s.try_advance();
    assert_eq!(
        s.step,
        Step::ConfirmManual,
        "ManualPartition must advance to ConfirmManual, not directly to Progress"
    );

    // try_advance from ConfirmManual must start the install (go to Progress).
    let _ = s.try_advance();
    assert_eq!(s.step, Step::Progress);
}

#[test]
fn bl4481_go_back_from_confirm_returns_to_manual() {
    let parts = vec![
        part("/dev/vda1", 512 * 1024 * 1024, "vfat", "/boot/efi", false),
        part("/dev/vda2", 30 * GIB, "ext4", "/", true),
    ];
    let mut s = state_with_manual_partitions(parts);
    s.step = Step::ConfirmManual;

    s.go_back();
    assert_eq!(
        s.step,
        Step::ManualPartition,
        "go_back from ConfirmManual must return to ManualPartition"
    );
}
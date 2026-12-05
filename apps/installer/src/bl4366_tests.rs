//! BL4366 (pc4-installer-partition-review): the manual partitioning screen shows the specific corrective message when EFI is
//! required and missing, and Next is not offered until the layout is valid (a root and a /boot/efi assigned).
use super::*;
use crate::interact::{self, Hit};
use crate::state::{ManualPartitionEntry, Step};

fn drawn(s: &InstallerState, w: u32, h: u32) -> Renderer {
    let theme = Theme::dark();
    let mut font = FontCache::new(16.0);
    let mut buf = Renderer::new(w, h);
    interact::clear_hits();
    draw_frame(&mut buf, &theme, &mut font, s);
    buf
}

fn has(h: &Hit, w: u32, hh: u32) -> bool {
    (0..hh as i32).step_by(2).any(|y| (0..w as i32).step_by(2).any(|x| interact::hit_at(x, y).as_ref() == Some(h)))
}

fn root_only() -> Vec<ManualPartitionEntry> {
    vec![ManualPartitionEntry { device: "/dev/vdb1".into(), size_bytes: 30 << 30, filesystem: "ext4".into(), mount_point: "/".into(), format: false, label: String::new() }]
}

#[test]
fn bl4366_missing_efi_shows_the_message_and_withholds_next() {
    let mut s = InstallerState::new(true);
    s.step = Step::ManualPartition;
    s.disks = vec![crate::state::DiskInfo { device: "/dev/vdb".into(), model: "Virtio disk".into(), size_bytes: 40 << 30, is_removable: false, partitions: vec!["/dev/vdb1".into()], is_live_system: false, detected_oses: vec![] }];
    s.selected_disk = Some(0);
    s.manual_partitions = root_only();
    let (w, hh) = (1280u32, 800u32);
    let _ = drawn(&s, w, hh);
    let json = interact::dump_json("ManualPartition", (0.0, 0.0));
    assert!(json.contains("Assign /boot/efi to a vfat EFI partition."), "the specific corrective message is displayed: {json}");
    assert!(!has(&Hit::Next, w, hh), "Next is not offered while /boot/efi is missing");
    // the same state blocks try_advance, and the error names what to fix
    assert!(!s.advance(), "advancement is blocked");
    assert_eq!(s.error_message.as_deref(), Some("A partition must be mounted at '/boot/efi' for UEFI boot."));
}

#[test]
fn bl4366_once_boot_efi_is_assigned_next_is_offered_and_advancement_succeeds() {
    let mut s = InstallerState::new(true);
    s.step = Step::ManualPartition;
    s.disks = vec![crate::state::DiskInfo { device: "/dev/vdb".into(), model: "Virtio disk".into(), size_bytes: 40 << 30, is_removable: false, partitions: vec!["/dev/vdb1".into(), "/dev/vdb2".into()], is_live_system: false, detected_oses: vec![] }];
    s.selected_disk = Some(0);
    s.manual_partitions = vec![
        ManualPartitionEntry { device: "/dev/vdb1".into(), size_bytes: 30 << 30, filesystem: "ext4".into(), mount_point: "/".into(), format: false, label: String::new() },
        ManualPartitionEntry { device: "/dev/vdb2".into(), size_bytes: 1 << 30, filesystem: String::new(), mount_point: String::new(), format: false, label: String::new() },
    ];
    let (w, hh) = (1280u32, 800u32);
    // assign /boot/efi through the shipped click path: cycling the second partition's mount point lands on it
    s.cycle_mount(1); // "" -> "/"
    s.cycle_mount(1); // "/" -> "/boot/efi" -> vfat
    assert_eq!(s.manual_partitions[1].mount_point, "/boot/efi");
    let _ = drawn(&s, w, hh);
    let json = interact::dump_json("ManualPartition", (0.0, 0.0));
    assert!(!json.contains("Assign /boot/efi"), "the corrective message is gone once assigned: {json}");
    assert!(json.contains("Root and EFI partitions are assigned."), "the quiet line shows when valid");
    assert!(has(&Hit::Next, w, hh), "Next is offered once the layout is valid");
    assert!(s.advance(), "advancement succeeds");
}

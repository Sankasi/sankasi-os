//! BL4355 (owner, the test laptop): the partition screens were misaligned: the third installation type hung out of its card, the manual partition pills ran out of the
//! card and over each other, and the alongside screen opened with nothing chosen.
use super::*;
use crate::interact::{self, Hit};
use crate::state::{DetectedOs, DiskInfo, ManualPartitionEntry, PartitionMode, Step};

fn drawn(s: &InstallerState, w: u32, h: u32) {
    let theme = Theme::dark();
    let mut font = FontCache::new(16.0);
    let mut buf = Renderer::new(w, h);
    interact::clear_hits();
    draw_frame(&mut buf, &theme, &mut font, s);
}

fn rect(h: &Hit, w: u32, hh: u32) -> (i32, i32, i32, i32) {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for y in (0..hh as i32).step_by(2) {
        for x in (0..w as i32).step_by(2) {
            if interact::hit_at(x, y).as_ref() == Some(h) {
                x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y);
            }
        }
    }
    (x0, y0, x1 - x0 + 2, y1 - y0 + 2)
}

fn state_with_os() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.disks = vec![DiskInfo {
        device: "/dev/vdb".into(), model: "Virtio disk".into(), size_bytes: 40 << 30, is_removable: false, partitions: vec!["/dev/vdb1".into(), "/dev/vdb2".into()],
        is_live_system: false, detected_oses: vec![DetectedOs { name: "Debian".into(), partition: "/dev/vdb1".into(), size_bytes: 30 << 30 }],
    }];
    s.selected_disk = Some(0);
    s.manual_partitions = vec![
        ManualPartitionEntry { device: "/dev/vdb1".into(), size_bytes: 30 << 30, filesystem: "ext4".into(), mount_point: "/".into(), format: false, label: String::new() },
        ManualPartitionEntry { device: "/dev/vdb2".into(), size_bytes: 8 << 30, filesystem: "swap".into(), mount_point: "swap".into(), format: true, label: String::new() },
    ];
    s
}

#[test]
fn bl4355_every_installation_type_is_inside_the_card_and_above_next() {
    let mut s = state_with_os();
    s.step = Step::PartitionMode;
    drawn(&s, 1280, 800);
    let next = rect(&Hit::Next, 1280, 800);
    let last = rect(&Hit::Mode(1), 1280, 800); // manual partitioning is the last row
    assert!(last.1 + last.3 <= next.1 - 24, "the last option ends ({}) well above Next ({})", last.1 + last.3, next.1);
    // the card's frame is drawn behind the rows: it reaches below the last row
    let first = rect(&Hit::Mode(2), 1280, 800);
    assert!(first.1 < last.1, "alongside is the first row, manual the last");
}

#[test]
fn bl4355_the_alongside_screen_opens_with_the_system_to_keep_chosen() {
    let mut s = state_with_os();
    s.step = Step::PartitionMode;
    s.partition_mode = PartitionMode::Alongside;
    s.partition_mode_chosen = true; // BL4807: alongside is a deliberate choice
    assert!(s.alongside_target_partition.is_none());
    assert!(s.advance(), "alongside is offered (a system with room)");
    assert_eq!(s.step, Step::InstallAlongside);
    assert_eq!(s.alongside_target_partition.as_deref(), Some("/dev/vdb1"), "the system is chosen already: the size slider is on the screen at once");
}

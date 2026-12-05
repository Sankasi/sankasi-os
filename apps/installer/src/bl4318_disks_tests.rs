//! BL4318 (the test laptop review, 3 Dec): the disk step offered /dev/sr0 (the QEMU DVD-ROM, 1024 MB) as the install target. The list holds real, writable disks only,
//! and never the medium the installer runs from.
use crate::state::{disk_model_label, enumerate_disks_in, live_medium_disk, offered_as_target, parent_disk};

fn fake_block(root: &std::path::Path, name: &str, gib: u64, ro: bool, model: &str) {
    let d = root.join(name);
    std::fs::create_dir_all(d.join("device")).unwrap();
    std::fs::write(d.join("size"), format!("{}\n", gib * 1024 * 1024 * 1024 / 512)).unwrap();
    std::fs::write(d.join("ro"), if ro { "1\n" } else { "0\n" }).unwrap();
    std::fs::write(d.join("removable"), "0\n").unwrap();
    std::fs::write(d.join("device/model"), format!("{model}\n")).unwrap();
}

fn tree() -> std::path::PathBuf {
    let t = std::env::temp_dir().join(format!("sk-bl4318-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    fake_block(&t, "sr0", 1, false, "QEMU DVD-ROM");
    fake_block(&t, "vda", 4, false, "live medium");
    fake_block(&t, "vdb", 20, false, "target disk");
    fake_block(&t, "sdc", 32, true, "write-protected card");
    fake_block(&t, "loop0", 2, false, "loop");
    t
}

#[test]
fn bl4318_the_list_holds_only_writable_non_optical_disks_and_never_the_live_medium() {
    let t = tree();
    let devices: Vec<String> = enumerate_disks_in(&t, Some("/dev/vda".into())).into_iter().map(|d| d.device).collect();
    assert_eq!(devices, vec!["/dev/vdb".to_string()], "only the real writable disk that is not the live medium is offered");
    // without knowing the live medium the DVD-ROM, the read-only card and the loop device are still not offered
    let devices: Vec<String> = enumerate_disks_in(&t, None).into_iter().map(|d| d.device).collect();
    assert_eq!(devices, vec!["/dev/vda".to_string(), "/dev/vdb".to_string()]);
    std::fs::remove_dir_all(&t).ok();
}

#[test]
fn bl4318_optical_floppy_and_read_only_devices_are_never_targets() {
    for n in ["sr0", "sr1", "scd0", "fd0", "zram0", "loop3", "ram0", "dm-0", "md0"] { assert!(!offered_as_target(n, false), "{n}"); }
    assert!(!offered_as_target("sda", true), "a read-only disk");
    for n in ["sda", "vda", "nvme0n1", "mmcblk0"] { assert!(offered_as_target(n, false), "{n}"); }
}

#[test]
fn bl4318_the_live_medium_is_found_from_the_mounts_of_the_stick() {
    let m = "/dev/mapper/x / ext4 rw 0 0\n/dev/sdb1 /run/live/medium iso9660 ro 0 0\n/dev/sda2 /home ext4 rw 0 0\n";
    assert_eq!(live_medium_disk(m), Some("/dev/sdb".into()));
    assert_eq!(live_medium_disk("/dev/nvme1n1p3 /run/live/medium ext4 ro 0 0\n"), Some("/dev/nvme1n1".into()));
    assert_eq!(live_medium_disk("/dev/vda /run/live/medium iso9660 ro 0 0\n"), Some("/dev/vda".into()), "an ISO attached as a whole disk");
    assert_eq!(live_medium_disk("/dev/sda2 /home ext4 rw 0 0\n"), None);
    assert_eq!(parent_disk("/dev/mmcblk0p1"), "/dev/mmcblk0");
    assert_eq!(parent_disk("/dev/sr0"), "/dev/sr0");
    assert_eq!(parent_disk("/dev/vdb"), "/dev/vdb");
}

#[test]
fn bl4318_a_disk_without_a_model_is_named_by_its_kind_not_unknown() {
    let t = tree();
    fake_block(&t, "vdd", 20, false, "");
    let d = enumerate_disks_in(&t, Some("/dev/vda".into())).into_iter().find(|d| d.device == "/dev/vdd").unwrap();
    assert_eq!(d.model, "Virtio disk");
    assert_eq!(disk_model_label("nvme0n1", "  \n"), "NVMe drive");
    assert_eq!(disk_model_label("sda", "Samsung SSD 970\n"), "Samsung SSD 970");
    assert_eq!(disk_model_label("sdb", "Unknown Disk"), "Disk");
    std::fs::remove_dir_all(&t).ok();
}

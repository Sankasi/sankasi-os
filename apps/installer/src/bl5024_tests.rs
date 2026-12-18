//! BL5024 (Slack tester, 8 Dec, VMware Workstation): "Choose where to install" flagged the VM's only
//! disk (VMware Virtual SCSI, 21 GB, /dev/sda) as the medium the installer runs from, although the ISO
//! sat on the virtual CD-ROM (/dev/sr0), so the machine could not be installed at all. The detection
//! must follow the device that actually backs the mounted live medium (and a loop-mounted squashfs
//! back to the device carrying its file), never size/transport heuristics; and the disk's full model
//! name must be shown, not a vendor/model fragment.
use crate::state::{disk_full_model, disk_model_label, enumerate_disks_in, live_medium_disk, live_medium_disk_with_backing};

fn fake_block(root: &std::path::Path, name: &str, gib: u64, ro: bool, vendor: &str, model: &str) {
    let d = root.join(name);
    std::fs::create_dir_all(d.join("device")).unwrap();
    std::fs::write(d.join("size"), format!("{}\n", gib * 1024 * 1024 * 1024 / 512)).unwrap();
    std::fs::write(d.join("ro"), if ro { "1\n" } else { "0\n" }).unwrap();
    std::fs::write(d.join("removable"), "0\n").unwrap();
    if !vendor.is_empty() {
        std::fs::write(d.join("device/vendor"), format!("{vendor}\n")).unwrap();
    }
    std::fs::write(d.join("device/model"), format!("{model}\n")).unwrap();
}

/// BL5024: a fake sr0 live medium (the boot ISO on the CD-ROM) plus the VM's only disk sda:
/// sda must be offered as a target, and sr0 must not appear at all.
#[test]
fn bl5024_sr0_live_medium_leaves_the_sda_target_installable() {
    let t = std::env::temp_dir().join(format!("sk-bl5024a-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    fake_block(&t, "sr0", 1, false, "VMware", "VMware Virtual SATA CDROM Drive");
    fake_block(&t, "sda", 21, false, "VMware", "Virtual disk");
    let disks = enumerate_disks_in(&t, Some("/dev/sr0".into()));
    let devices: Vec<String> = disks.iter().map(|d| d.device.clone()).collect();
    assert_eq!(devices, vec!["/dev/sda".to_string()], "BL5024: the VM's only disk is an installation destination when the ISO runs from sr0");
    let sda = &disks[0];
    assert!(!sda.is_live_system, "BL5024: sda is not the live medium");
    assert_eq!(sda.model, "VMware Virtual disk", "BL5024: the full model name, vendor joined, untruncated, got '{}'", sda.model);
    std::fs::remove_dir_all(&t).ok();
}

/// BL5024: a USB stick live medium plus an NVMe target: the NVMe drive is installable, the stick
/// (even though removable) is the excluded medium and nothing else is dropped by heuristic.
#[test]
fn bl5024_usb_live_medium_leaves_the_nvme_target_installable() {
    let t = std::env::temp_dir().join(format!("sk-bl5024b-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    fake_block(&t, "sdb", 16, false, "SanDisk", "Ultra USB");
    fake_block(&t, "nvme0n1", 500, false, "", "Samsung SSD 980 PRO 1TB");
    let disks = enumerate_disks_in(&t, Some("/dev/sdb".into()));
    let devices: Vec<String> = disks.iter().map(|d| d.device.clone()).collect();
    assert_eq!(devices, vec!["/dev/nvme0n1".to_string()], "BL5024: only the NVMe target is offered beside the USB live medium");
    assert_eq!(disks[0].model, "Samsung SSD 980 PRO 1TB");
    std::fs::remove_dir_all(&t).ok();
}

/// BL5024: a 21 GB removable-looking disk is NOT the live medium by its size or transport - only
/// the device that actually carries the mounted medium is excluded. Same tree, no live medium
/// known: both disks offered.
#[test]
fn bl5024_no_medium_known_means_no_disk_excluded() {
    let t = std::env::temp_dir().join(format!("sk-bl5024c-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    fake_block(&t, "sda", 21, false, "VMware", "Virtual disk");
    fake_block(&t, "sdb", 16, false, "SanDisk", "Ultra USB");
    let devices: Vec<String> = enumerate_disks_in(&t, None).iter().map(|d| d.device.clone()).collect();
    assert_eq!(devices, vec!["/dev/sda".to_string(), "/dev/sdb".to_string()], "BL5024: removability or size never excludes a disk");
    std::fs::remove_dir_all(&t).ok();
}

/// BL5024: the medium is read from /proc/mounts as before; a loop-mounted squashfs live root is
/// traced through the loop's backing file to the device carrying the ISO.
#[test]
fn bl5024_medium_from_mounts_and_loop_backing_file() {
    // the CD-ROM case: live-boot mounted the ISO from /dev/sr0
    let m = "/dev/sr0 /run/live/medium iso9660 ro 0 0\n/dev/sda2 /home ext4 rw 0 0\n";
    assert_eq!(live_medium_disk(m), Some("/dev/sr0".into()));
    // the USB stick case
    assert_eq!(live_medium_disk("/dev/sdb1 /run/live/medium vfat rw 0 0\n"), Some("/dev/sdb".into()));
    // a loop-backed squashfs: /dev/loop0 carries the live root, its backing file sits on the
    // ISO mounted at /run/live/medium, which is carried by sr0
    let m = "/dev/sr0 /run/live/medium iso9660 ro 0 0\n/dev/loop0 /run/live/rootfs squashfs ro 0 0\n";
    let backing = |n: &str| {
        if n == "loop0" {
            Some("/run/live/medium/live/filesystem.squashfs".to_string())
        } else {
            None
        }
    };
    assert_eq!(live_medium_disk_with_backing(m, backing), Some("/dev/sr0".into()), "BL5024: loop rootfs resolves to the device carrying the ISO");
    // an unresolvable loop (no backing file) must not exclude anything: no medium mount,
    // only the loop rootfs, so nothing can be traced
    let m = "/dev/loop0 /run/live/rootfs squashfs ro 0 0\n";
    assert_eq!(live_medium_disk_with_backing(m, |_| None), None);
    // no live medium at all
    assert_eq!(live_medium_disk("/dev/sda2 /home ext4 rw 0 0\n"), None);
}

/// BL5024: sysfs splits SCSI names into vendor and model; the shown name joins them and never
/// truncates, and never doubles the vendor.
#[test]
fn bl5024_full_model_joins_vendor_and_model_without_truncation() {
    assert_eq!(disk_full_model("VMware", "Virtual disk"), "VMware Virtual disk");
    assert_eq!(disk_full_model("SanDisk", "Ultra USB 3.0"), "SanDisk Ultra USB 3.0");
    assert_eq!(disk_full_model("", "Samsung SSD 980 PRO 1TB"), "Samsung SSD 980 PRO 1TB");
    assert_eq!(disk_full_model("VMware", ""), "VMware");
    // some kernels already fold the vendor into the model: no doubling
    assert_eq!(disk_full_model("VMware", "VMware Virtual disk"), "VMware Virtual disk");
    assert_eq!(disk_full_model("  ", "  "), "");
    // BL10054: virtio's vendor file holds the PCI vendor number; the disk is then named by its kind
    assert_eq!(disk_full_model("0x1af4\n", ""), "");
    assert_eq!(disk_model_label("vda", &disk_full_model("0x1af4\n", "")), "Virtio disk");
}

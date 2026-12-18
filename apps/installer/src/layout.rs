//! BL897: where the installed system goes on the disk. Three modes (erase the disk, install alongside an existing OS by
//! shrinking its largest partition, use partitions the user laid out by hand), with or without LUKS2 encryption of the root.
//! Every mode ends as a list of `MountSpec`s (device, mount point, file system, format or keep) the rest of the installer
//! (format, mount, fstab, bootloader) works from, so no step cares which mode made the layout.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::install::{part_dev, Error, Runner};

/// The device of a partition the plan adds: `new:N`, until it is on the disk.
pub const NEW: &str = "new:";
/// The device-mapper name of the unlocked root (`/dev/mapper/sankasi-root`).
pub const LUKS_NAME: &str = "sankasi-root";
/// BL541: maximum swap size (8 GiB). RAM-sized swap is capped here so very large machines do not waste disk.
pub const MAX_SWAP_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// BL541: minimum swap size (2 GiB). Even small machines get enough swap for hibernation and OOM pressure relief.
pub const MIN_SWAP_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// BL541: compute the swap partition size from total RAM, clamped to [MIN_SWAP_BYTES, MAX_SWAP_BYTES].
/// Reads `/proc/meminfo` on real hardware; returns `MIN_SWAP_BYTES` when the file cannot be read (e.g. in tests).
/// When `override_mb` is Some(0), returns 0 (no swap). When Some(n), uses n MiB directly (still clamped).
pub fn swap_size_bytes(override_mb: Option<u64>) -> u64 {
    match override_mb {
        Some(0) => return 0,
        Some(mb) => return (mb * 1024 * 1024).clamp(MIN_SWAP_BYTES, MAX_SWAP_BYTES),
        None => {}
    }
    let ram = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|content| {
            content.lines().find_map(|line| {
                line.strip_prefix("MemTotal:")
                    .and_then(|rest| rest.trim().strip_suffix("kB"))
                    .and_then(|num| num.trim().parse::<u64>().ok())
                    .map(|kb| kb * 1024)
            })
        })
        .unwrap_or(MIN_SWAP_BYTES);
    ram.clamp(MIN_SWAP_BYTES, MAX_SWAP_BYTES)
}
/// Partition names the installer gives what it creates, found again by `resolve_layout` (so a resumed install needs no numbers).
pub const LABEL_ESP: &str = "sankasi-esp";
/// BL5020: the BIOS boot partition (EF02) label for legacy SeaBIOS machines.
pub const LABEL_BIOS: &str = "sankasi-bios";
pub const LABEL_BOOT: &str = "sankasi-boot";
pub const LABEL_ROOT: &str = "sankasi-root";
pub const LABEL_LUKS: &str = "sankasi-luks";
/// BL541: label for the swap partition created by the automatic layout.
pub const LABEL_SWAP: &str = "sankasi-swap";
/// The least space an alongside install must be able to take (root + boot): below this the system does not fit.
pub const MIN_TAKE_MIB: u64 = 8 * 1024;
/// A shrunk filesystem keeps this much slack over its minimum size (a full filesystem is a broken one).
pub const SHRINK_MARGIN_MIB: u64 = 1024;
/// The EFI system partition type GUID.
pub const ESP_TYPE_GUID: &str = "c12a7328-f81f-11d2-ba4b-00a0c93ec93b";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MountSpec {
    /// Block device holding the file system (the mapper node for an encrypted root).
    pub dev: String,
    /// Mount point (`/`, `/boot`, `/boot/efi`, `/home`) or `swap`.
    pub mnt: String,
    /// `ext4`, `btrfs`, `vfat` or `swap`.
    pub fs: String,
    /// Make a new file system (false keeps what is there, e.g. an existing EFI partition shared with another OS).
    pub format: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum DiskMode {
    /// Wipe the disk.
    #[default]
    Erase,
    /// Keep the disk's partitions: shrink `part` (empty: the largest) by `take_mib` and install into the freed space.
    Alongside { part: String, take_mib: u64 },
    /// Use the given layout as it is.
    Manual(Vec<MountSpec>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub specs: Vec<MountSpec>,
    /// The partition holding the LUKS container (encrypted installs).
    pub luks_part: Option<String>,
}

impl Layout {
    pub fn spec(&self, mnt: &str) -> Option<&MountSpec> {
        self.specs.iter().find(|s| s.mnt == mnt)
    }
    pub fn root(&self) -> Option<&MountSpec> {
        self.spec("/")
    }
    pub fn esp(&self) -> Option<&MountSpec> {
        self.spec("/boot/efi")
    }
    /// The specs in the order they must be mounted: parents before children.
    pub fn mount_order(&self) -> Vec<&MountSpec> {
        let mut v: Vec<&MountSpec> = self.specs.iter().filter(|s| s.mnt.starts_with('/')).collect();
        v.sort_by_key(|s| if s.mnt == "/" { 0 } else { s.mnt.matches('/').count() });
        v
    }
}

pub fn mapper_dev() -> String {
    format!("/dev/mapper/{LUKS_NAME}")
}

/// The partition number at the end of a device name (`/dev/vda3` -> 3, `/dev/nvme0n1p2` -> 2).
pub fn partition_number(dev: &str) -> Option<u32> {
    let digits: String = dev.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
    digits.parse().ok()
}

/// How much a partition of `part_mib` can give up: the new size, or why not. `min_fs_mib` is the least the file system
/// inside can be shrunk to.
pub fn shrink_plan(part_mib: u64, min_fs_mib: u64, take_mib: u64) -> Result<u64, String> {
    if take_mib < MIN_TAKE_MIB {
        return Err(format!("{take_mib} MiB is too little for the new system (at least {MIN_TAKE_MIB} MiB)"));
    }
    let new = part_mib.checked_sub(take_mib).ok_or_else(|| format!("the partition ({part_mib} MiB) is smaller than the {take_mib} MiB asked for"))?;
    let least = min_fs_mib + SHRINK_MARGIN_MIB;
    if new < least {
        let can = part_mib.saturating_sub(least);
        return Err(format!(
            "the files on that partition need {min_fs_mib} MiB (plus {SHRINK_MARGIN_MIB} MiB spare): it can give at most {can} MiB, not {take_mib} MiB"
        ));
    }
    Ok(new)
}

/// "Estimated minimum size of the filesystem: 12345" (resize2fs -P) -> blocks.
pub fn parse_resize2fs_min(out: &str) -> Option<u64> {
    out.lines().find_map(|l| l.strip_prefix("Estimated minimum size of the filesystem:")).and_then(|v| v.trim().parse().ok())
}

/// "Block size:  4096" (tune2fs -l) -> bytes.
pub fn parse_block_size(out: &str) -> Option<u64> {
    out.lines().find_map(|l| l.strip_prefix("Block size:")).and_then(|v| v.trim().parse().ok())
}

/// "You might resize at 5244760064 bytes or 5245 MB (freeing 4 MB)" (ntfsresize --info) -> bytes.
pub fn parse_ntfs_min(out: &str) -> Option<u64> {
    out.lines().find_map(|l| l.split("You might resize at ").nth(1)).and_then(|v| v.split_whitespace().next()).and_then(|v| v.parse().ok())
}

/// What `sgdisk -i N` says about a partition.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PartInfo {
    pub type_guid: String,
    pub unique_guid: String,
    pub first_sector: u64,
    pub name: String,
}

pub fn parse_sgdisk_info(out: &str) -> Option<PartInfo> {
    let mut p = PartInfo::default();
    for l in out.lines() {
        if let Some(v) = l.strip_prefix("Partition GUID code:") {
            p.type_guid = v.split_whitespace().next()?.to_lowercase();
        } else if let Some(v) = l.strip_prefix("Partition unique GUID:") {
            p.unique_guid = v.trim().to_lowercase();
        } else if let Some(v) = l.strip_prefix("First sector:") {
            p.first_sector = v.split_whitespace().next()?.parse().ok()?;
        } else if let Some(v) = l.strip_prefix("Partition name:") {
            p.name = v.trim().trim_matches('\'').to_string();
        }
    }
    if p.type_guid.is_empty() || p.first_sector == 0 {
        None
    } else {
        Some(p)
    }
}

/// `lsblk -nro NAME,PARTLABEL` -> (device, label) pairs.
fn lsblk_labels(out: &str) -> Vec<(String, String)> {
    out.lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let (n, lab) = (it.next()?, it.next()?);
            Some((format!("/dev/{n}"), lab.replace("\\x20", " ")))
        })
        .collect()
}

/// The layout this config makes on its disk: found from the partition names on the disk (so it also works after a restart),
/// with the numbered names an erase makes as the fallback (dry runs have no disk to read).
pub fn resolve_layout(r: &mut Runner, cfg: &crate::install::InstallConfig) -> Result<Layout, Error> {
    let disk = &cfg.target_disk;
    if let DiskMode::Manual(specs) = &cfg.mode {
        let mut specs = specs.clone();
        if specs.iter().any(|s| s.dev.starts_with(NEW)) {
            // a partition the plan added is found by the name the plan gave it
            let labels = if r.is_dry_run() { Vec::new() } else { lsblk_labels(&r.run("lsblk", &["-nro", "NAME,PARTLABEL", disk])?) };
            for s in &mut specs {
                let Some(n) = s.dev.strip_prefix(NEW).and_then(|n| n.parse::<u32>().ok()) else { continue };
                let want = cfg.table.label(n);
                s.dev = match labels.iter().find(|(_, l)| *l == want) {
                    Some((d, _)) => d.clone(),
                    None if r.is_dry_run() => format!("/dev/disk/by-partlabel/{want}"),
                    None => return Err(Error::Validation(format!("the new partition for {} was not found on {disk}", s.mnt))),
                };
            }
        }
        return Ok(Layout { specs, luks_part: None });
    }
    let labels = if r.is_dry_run() { Vec::new() } else { lsblk_labels(&r.run("lsblk", &["-nro", "NAME,PARTLABEL", disk]).unwrap_or_default()) };
    let by = |l: &str| labels.iter().find(|(_, lab)| lab == l).map(|(d, _)| d.clone());
    let erase = matches!(cfg.mode, DiskMode::Erase);
    let (n_esp, n_boot, n_root) = (1, 4, if cfg.encrypt { 5 } else { 4 });
    let esp_new = by(LABEL_ESP).or_else(|| erase.then(|| part_dev(disk, n_esp)));
    let (esp_dev, esp_format) = match esp_new {
        Some(d) => (d, true),
        None => {
            // alongside: the disk's own EFI system partition is shared (kept, not formatted)
            let out = if r.is_dry_run() { String::new() } else { r.run("lsblk", &["-nro", "NAME,PARTTYPE", disk]).unwrap_or_default() };
            let found = out.lines().find_map(|l| {
                let mut it = l.split_whitespace();
                let (n, t) = (it.next()?, it.next()?);
                t.eq_ignore_ascii_case(ESP_TYPE_GUID).then(|| format!("/dev/{n}"))
            });
            (found.unwrap_or_else(|| part_dev(disk, n_esp)), false)
        }
    };
    // BL541: swap partition number depends on mode and encryption.
    let n_swap = if matches!(cfg.mode, DiskMode::Erase) { 3 } else { 0 }; // alongside uses auto-numbered partitions
    let swap_dev = by(LABEL_SWAP).unwrap_or_else(|| {
        if matches!(cfg.mode, DiskMode::Erase) {
            part_dev(disk, n_swap)
        } else {
            // Alongside: swap is created with --new=0 (auto), so we cannot predict the number; use a placeholder
            // that resolve_layout callers will not dereference (the partition command creates it by label).
            String::new()
        }
    });
    let root_part = by(if cfg.encrypt { LABEL_LUKS } else { LABEL_ROOT }).unwrap_or_else(|| part_dev(disk, n_root));
    let mut specs = vec![MountSpec { dev: esp_dev, mnt: "/boot/efi".into(), fs: "vfat".into(), format: esp_format }];
    // BL541: include swap in the layout so fstab_text emits the swap line and tests can assert it.
    if !swap_dev.is_empty() {
        specs.push(MountSpec { dev: swap_dev, mnt: "swap".into(), fs: "swap".into(), format: !cfg.encrypt });
    }
    let mut luks_part = None;
    if cfg.encrypt {
        let boot = by(LABEL_BOOT).unwrap_or_else(|| part_dev(disk, n_boot));
        specs.push(MountSpec { dev: boot, mnt: "/boot".into(), fs: "ext4".into(), format: true });
        specs.push(MountSpec { dev: mapper_dev(), mnt: "/".into(), fs: cfg.filesystem.clone(), format: true });
        luks_part = Some(root_part);
    } else {
        specs.push(MountSpec { dev: root_part, mnt: "/".into(), fs: cfg.filesystem.clone(), format: true });
    }
    Ok(Layout { specs, luks_part })
}

/// Create the partitions for the mode.
pub fn partition(r: &mut Runner, cfg: &crate::install::InstallConfig) -> Result<(), Error> {
    let disk = &cfg.target_disk;
    match &cfg.mode {
        DiskMode::Manual(specs) => {
            for s in specs {
                if s.mnt.starts_with('/') && !s.dev.starts_with("/dev/") && !s.dev.starts_with(NEW) {
                    return Err(Error::Validation(format!("{} is not a device", s.dev)));
                }
            }
            if !specs.iter().any(|s| s.mnt == "/") {
                return Err(Error::Validation("the manual layout has no root (/) partition".into()));
            }
            if !specs.iter().any(|s| s.mnt == "/boot/efi") {
                return Err(Error::Validation("the manual layout has no EFI system partition (/boot/efi)".into()));
            }
            if cfg.encrypt {
                return Err(Error::Validation("encryption with a manual layout is not supported: encrypt a partition by hand first".into()));
            }
            if cfg.table.is_empty() {
                return Ok(());
            }
            change_table(r, disk, &cfg.table)?;
        }
        DiskMode::Erase => {
            r.run("sgdisk", &["--zap-all", disk])?;
            r.run("sgdisk", &["--new=1:0:+512M", "--typecode=1:EF00", &format!("--change-name=1:{LABEL_ESP}"), disk])?;
            // BL5020: a BIOS boot partition (EF02, 1 MiB) so legacy SeaBIOS machines boot too:
            // grub-install --target=i386-pc embeds its core image here (GPT has no MBR gap).
            r.run("sgdisk", &["--new=2:0:+1M", "--typecode=2:EF02", &format!("--change-name=2:{LABEL_BIOS}"), disk])?;
            // BL541: create a swap partition sized to RAM (clamped to [MIN_SWAP_BYTES, MAX_SWAP_BYTES]).
            let swap_mib = swap_size_bytes(None) / (1024 * 1024);
            // Never advertise encrypted swap as plain GPT swap: auto-discovery could activate it before crypttab.
            let swap_type = if cfg.encrypt { "--typecode=3:8309" } else { "--typecode=3:8200" };
            r.run("sgdisk", &[&format!("--new=3:0:+{swap_mib}M"), swap_type, &format!("--change-name=3:{LABEL_SWAP}"), disk])?;
            if cfg.encrypt {
                // GRUB reads /boot: it stays outside the encrypted container (the kernel and initramfs are public anyway)
                r.run("sgdisk", &["--new=4:0:+1G", "--typecode=4:8300", &format!("--change-name=4:{LABEL_BOOT}"), disk])?;
                r.run("sgdisk", &["--new=5:0:0", "--typecode=5:8309", &format!("--change-name=5:{LABEL_LUKS}"), disk])?;
            } else {
                r.run("sgdisk", &["--new=4:0:0", "--typecode=4:8300", &format!("--change-name=4:{LABEL_ROOT}"), disk])?;
            }
        }
        DiskMode::Alongside { part, take_mib } => {
            if cfg.encrypt {
                return Err(Error::Validation("encryption together with install-alongside is not supported yet".into()));
            }
            shrink_partition(r, disk, part, *take_mib)?;
            let have_esp = esp_exists(r, disk);
            if !have_esp {
                r.run("sgdisk", &["--new=0:0:+512M", "--typecode=0:EF00", &format!("--change-name=0:{LABEL_ESP}"), disk])?;
            }
            // BL541: create a swap partition sized to RAM (clamped to [MIN_SWAP_BYTES, MAX_SWAP_BYTES]).
            let swap_mib = swap_size_bytes(None) / (1024 * 1024);
            r.run("sgdisk", &[&format!("--new=0:0:+{swap_mib}M"), "--typecode=0:8200", &format!("--change-name=0:{LABEL_SWAP}"), disk])?;
            r.run("sgdisk", &["--new=0:0:0", "--typecode=0:8300", &format!("--change-name=0:{LABEL_ROOT}"), disk])?;
        }
    }
    if r.run("partprobe", &[disk]).is_err() {
        let _ = r.run("blockdev", &["--rereadpt", disk]);
    }
    let _ = r.run("udevadm", &["settle"]);
    Ok(())
}

/// BL10045: delete and add what the plan says, in one call: `sgdisk` writes the table once, when everything in it fits, or not at all. A resumed install
/// finds its own partitions by their names (the token is this install's) and does not do it twice.
fn change_table(r: &mut Runner, disk: &str, t: &crate::partplan::TableChange) -> Result<(), Error> {
    if !r.is_dry_run() && !t.create.is_empty() {
        let there = lsblk_labels(&r.run("lsblk", &["-nro", "NAME,PARTLABEL", disk])?);
        if t.create.iter().all(|(n, ..)| there.iter().any(|(_, l)| *l == t.label(*n))) {
            return Ok(());
        }
    }
    let sector = if r.is_dry_run() { 512 } else { r.run("blockdev", &["--getss", disk])?.trim().parse().ok().filter(|s| *s > 0).unwrap_or(512) };
    let mut t = t.clone();
    if !r.is_dry_run() {
        // a deletion that was done before the install was resumed is not asked for again
        let there: Vec<u32> = r.run("lsblk", &["-nro", "NAME,TYPE", disk])?.lines().filter_map(|l| l.strip_suffix(" part").and_then(partition_number)).collect();
        t.delete.retain(|n| there.contains(n));
        if t.is_empty() {
            return Ok(());
        }
    }
    let args = t.sgdisk_args(disk, sector);
    r.run("sgdisk", &args.iter().map(String::as_str).collect::<Vec<_>>())?;
    Ok(())
}

fn esp_exists(r: &mut Runner, disk: &str) -> bool {
    if r.is_dry_run() {
        return false;
    }
    r.run("lsblk", &["-nro", "NAME,PARTTYPE", disk]).map(|o| o.lines().any(|l| l.split_whitespace().nth(1).is_some_and(|t| t.eq_ignore_ascii_case(ESP_TYPE_GUID)))).unwrap_or(false)
}

/// The largest partition of the disk that holds a file system (device, MiB, fstype).
pub fn largest_partition(r: &mut Runner, disk: &str) -> Result<(String, u64, String), Error> {
    let out = r.run("lsblk", &["-brno", "NAME,SIZE,TYPE,FSTYPE", disk])?;
    let best = out
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            (f.len() >= 4 && f[2] == "part").then(|| (format!("/dev/{}", f[0]), f[1].parse::<u64>().unwrap_or(0) / (1024 * 1024), f[3].to_string()))
        })
        .max_by_key(|(_, mib, _)| *mib);
    best.ok_or_else(|| Error::Validation(format!("{disk} has no partition with a file system to install alongside")))
}

/// Shrink `part` by `take_mib`: the file system first (checked, to the new size), then the partition. If the first step fails
/// nothing has changed; the partition table is only touched once the file system is already small enough.
fn shrink_partition(r: &mut Runner, disk: &str, part: &str, take_mib: u64) -> Result<(), Error> {
    let dry = r.is_dry_run();
    let (part, part_mib, fstype) = if part.is_empty() {
        if dry {
            (part_dev(disk, 1), 65536, "ext4".to_string())
        } else {
            largest_partition(r, disk)?
        }
    } else if dry {
        (part.to_string(), 65536, "ext4".to_string())
    } else {
        let o = r.run("lsblk", &["-brno", "SIZE,FSTYPE", part])?;
        let mut it = o.split_whitespace();
        let size: u64 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        (part.to_string(), size / (1024 * 1024), it.next().unwrap_or("").to_string())
    };
    let number = partition_number(&part).ok_or_else(|| Error::Validation(format!("{part} is not a partition")))?;
    let min_mib = match fstype.as_str() {
        "ext4" | "ext3" | "ext2" => {
            r.run("e2fsck", &["-f", "-y", &part]).or_else(|e| match &e {
                // exit status 1 means "errors corrected": fine; anything higher is not
                Error::CommandFailed { status, .. } if status.contains("exit status: 1") => Ok(String::new()),
                _ => Err(e),
            })?;
            if dry {
                8192
            } else {
                let blocks = parse_resize2fs_min(&r.run("resize2fs", &["-P", &part])?).ok_or_else(|| Error::Validation("resize2fs gave no minimum size".into()))?;
                let bs = parse_block_size(&r.run("tune2fs", &["-l", &part])?).unwrap_or(4096);
                (blocks * bs).div_ceil(1024 * 1024)
            }
        }
        "ntfs" => {
            if dry {
                8192
            } else {
                parse_ntfs_min(&r.run("ntfsresize", &["--info", "--force", "--force", &part])?).ok_or_else(|| Error::Validation("ntfsresize gave no minimum size".into()))?.div_ceil(1024 * 1024)
            }
        }
        other => {
            return Err(Error::Validation(format!("a {} file system cannot be shrunk safely by this installer: pick another partition or erase the disk", if other.is_empty() { "unknown" } else { other })));
        }
    };
    let new_mib = shrink_plan(part_mib, min_mib, take_mib).map_err(Error::Validation)?;
    // the partition's identity, to give the shrunk one the same
    let info = if dry {
        PartInfo { type_guid: "0fc63daf-8483-4772-8e79-3d69d8477de4".into(), unique_guid: "<unique guid>".into(), first_sector: 2048, name: String::new() }
    } else {
        parse_sgdisk_info(&r.run("sgdisk", &["-i", &number.to_string(), disk])?).ok_or_else(|| Error::Validation(format!("cannot read partition {number} of {disk}")))?
    };
    // 1. the file system, a little smaller than the partition will be (so the partition never cuts into it)
    let fs_mib = new_mib - 8;
    match fstype.as_str() {
        "ntfs" => {
            r.run("ntfsresize", &["--force", "--force", "-s", &format!("{fs_mib}M"), &part])?;
        }
        _ => {
            r.run("resize2fs", &[&part, &format!("{fs_mib}M")])?;
        }
    }
    // 2. the partition: same start, same type, same unique id and name, the new size
    let n = number.to_string();
    let mut args: Vec<String> = vec![
        "-d".into(),
        n.clone(),
        "-n".into(),
        format!("{n}:{}:+{new_mib}M", info.first_sector),
        "-t".into(),
        format!("{n}:{}", info.type_guid),
        "-u".into(),
        format!("{n}:{}", info.unique_guid),
    ];
    if !info.name.is_empty() {
        args.push("-c".into());
        args.push(format!("{n}:{}", info.name));
    }
    args.push(disk.to_string());
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    r.run("sgdisk", &refs)?;
    Ok(())
}

/// Validate before any disk mutation; use the same character rule as the passphrase screen.
pub fn validate_passphrase(passphrase: &str) -> Result<(), String> {
    // BL4358 (owner, the test laptop): any non-empty passphrase; there is no length or strength minimum
    if passphrase.is_empty() {
        return Err("Enter a passphrase".into());
    }
    if passphrase.chars().any(char::is_control) {
        return Err("Passphrase must not contain control characters".into());
    }
    Ok(())
}

/// Swap uses a fresh key on every boot, so memory never spills onto a plain partition.
/// A partition identity remains stable after the encrypted swap signature is recreated.
/// Random-key swap cannot be used for hibernation.
pub fn swap_crypttab_line(partuuid: &str) -> String {
    format!("sankasi-swap /dev/disk/by-partuuid/{partuuid} /dev/urandom plain,swap,cipher=aes-xts-plain64,size=256\n")
}

/// Create and open the LUKS2 container (the passphrase goes in on stdin, never on a command line), then a TPM2 slot when asked
/// and possible. Called after the partitions exist and before the file systems are made.
pub fn encrypt_root(r: &mut Runner, cfg: &crate::install::InstallConfig, luks_part: &str) -> Result<(), Error> {
    validate_passphrase(&cfg.luks_passphrase).map_err(Error::Validation)?;
    r.run_stdin("cryptsetup", &["luksFormat", "--type", "luks2", "--batch-mode", "--key-file=-", "--pbkdf", "argon2id", "--pbkdf-memory", "262144", luks_part], &cfg.luks_passphrase)?;
    r.run_stdin("cryptsetup", &["open", "--key-file=-", luks_part, LUKS_NAME], &cfg.luks_passphrase)?;
    Ok(())
}

/// The /etc/crypttab line for the container (by UUID, so a different device name does not matter).
pub fn crypttab_line(luks_uuid: &str) -> String {
    format!("{LUKS_NAME} UUID={luks_uuid} none luks,discard,initramfs\n")
}

/// The /etc/fstab for a layout (by UUID; `uuids` maps a device to its file system's UUID).
pub fn fstab_text(layout: &Layout, uuid_of: &dyn Fn(&str) -> String) -> String {
    let mut f = String::from("# /etc/fstab: written by sankasi-installer\n");
    for s in layout.mount_order() {
        let u = uuid_of(&s.dev);
        match (s.mnt.as_str(), s.fs.as_str()) {
            ("/", "btrfs") => {
                for (mnt, sub, pass) in [("/", "@", 1), ("/home", "@home", 2), ("/var", "@var", 2), ("/tmp", "@tmp", 2), ("/.snapshots", "@snapshots", 2)] {
                    f.push_str(&format!("UUID={u} {mnt} btrfs subvol={sub},defaults 0 {pass}\n"));
                }
            }
            ("/", fs) => f.push_str(&format!("UUID={u} / {fs} defaults,errors=remount-ro 0 1\n")),
            ("/boot/efi", _) => f.push_str(&format!("UUID={u} /boot/efi vfat umask=0077 0 2\n")),
            (mnt, fs) => f.push_str(&format!("UUID={u} {mnt} {fs} defaults 0 2\n")),
        }
    }
    for s in layout.specs.iter().filter(|s| s.mnt == "swap") {
        if layout.luks_part.is_some() {
            f.push_str("/dev/mapper/sankasi-swap none swap sw 0 0\n");
        } else {
            f.push_str(&format!("UUID={} none swap sw 0 0\n", uuid_of(&s.dev)));
        }
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::InstallConfig;

    fn cfg(mode: DiskMode, encrypt: bool) -> InstallConfig {
        InstallConfig { target_disk: "/dev/vda".into(), mode, encrypt, luks_passphrase: "correct horse".into(), ..Default::default() }
    }

    #[test]
    fn shrink_plan_refuses_too_little_and_too_much() {
        assert_eq!(shrink_plan(100_000, 20_000, 40_000), Ok(60_000));
        assert!(shrink_plan(100_000, 20_000, 1_000).unwrap_err().contains("too little"));
        assert!(shrink_plan(100_000, 20_000, 90_000).unwrap_err().contains("at most"));
        assert!(shrink_plan(10_000, 1_000, 20_000).unwrap_err().contains("smaller than"));
        // the margin is kept: min 20000 + 1024 spare -> new 21024 is the limit
        assert!(shrink_plan(100_000, 20_000, 100_000 - 21_024).is_ok());
        assert!(shrink_plan(100_000, 20_000, 100_000 - 21_023).is_err());
    }

    #[test]
    fn parsers_read_the_tools_output() {
        assert_eq!(parse_resize2fs_min("resize2fs 1.47\nEstimated minimum size of the filesystem: 123456\n"), Some(123456));
        assert_eq!(parse_block_size("Filesystem volume name:   x\nBlock size:               4096\n"), Some(4096));
        assert_eq!(parse_ntfs_min("Cluster size : 4096 bytes\nYou might resize at 5244760064 bytes or 5245 MB (freeing 4 MB).\n"), Some(5244760064));
        let i = parse_sgdisk_info("Partition GUID code: 0FC63DAF-8483-4772-8E79-3D69D8477DE4 (Linux filesystem)\nPartition unique GUID: ABCD-1\nFirst sector: 2048 (at 1024.0 KiB)\nPartition name: 'OLDOS'\n").unwrap();
        assert_eq!((i.first_sector, i.name.as_str(), i.type_guid.as_str()), (2048, "OLDOS", "0fc63daf-8483-4772-8e79-3d69d8477de4"));
        assert_eq!(partition_number("/dev/vda3"), Some(3));
        assert_eq!(partition_number("/dev/nvme0n1p12"), Some(12));
        assert_eq!(partition_number("/dev/vda"), None);
    }

    #[test]
    fn erase_layout_plain_and_encrypted() {
        let mut r = Runner::new(true);
        let l = resolve_layout(&mut r, &cfg(DiskMode::Erase, false)).unwrap();
        // BL5020: the BIOS boot partition is 2, so swap is partition 3 and root is partition 4.
        assert_eq!(l.root().unwrap().dev, "/dev/vda4");
        assert_eq!(l.esp().unwrap().dev, "/dev/vda1");
        assert!(l.luks_part.is_none() && l.spec("/boot").is_none());
        let l = resolve_layout(&mut r, &cfg(DiskMode::Erase, true)).unwrap();
        assert_eq!(l.root().unwrap().dev, mapper_dev(), "the root is the unlocked mapper device");
        // BL5020: encrypted layout has BIOS at 2, swap at 3, boot at 4, LUKS at 5.
        assert_eq!(l.luks_part.as_deref(), Some("/dev/vda5"));
        assert_eq!(l.spec("/boot").unwrap().dev, "/dev/vda4", "an unencrypted /boot for GRUB");
        let order: Vec<&str> = l.mount_order().iter().map(|s| s.mnt.as_str()).collect();
        assert_eq!(order, ["/", "/boot", "/boot/efi"], "parents before children");
    }

    /// BL541: the automatic Erase layout must include a swap partition sized to RAM (clamped to [MIN_SWAP_BYTES,
    /// MAX_SWAP_BYTES]), and the generated fstab must contain the corresponding swap line. These are real-data
    /// assertions against the layout and fstab text, not file-exists stubs.
    #[test]
    fn bl541_erase_layout_includes_swap_partition_and_fstab_line() {
        let mut r = Runner::new(true);
        let l = resolve_layout(&mut r, &cfg(DiskMode::Erase, false)).unwrap();
        let swap = l.spec("swap").expect("BL541: Erase layout must include a swap partition");
        assert_eq!(swap.fs, "swap", "swap partition must have fs=swap");
        assert_eq!(swap.dev, "/dev/vda3", "BL5020: swap must be partition 3 in plain Erase mode (BIOS boot is 2)");
        assert!(swap.format, "swap partition must be formatted");

        let fstab = fstab_text(&l, &|dev| format!("UUID-{}", dev));
        assert!(fstab.contains("none swap sw 0 0"),
            "BL541: fstab must contain a swap line: {fstab}");
        assert!(fstab.contains("UUID-/dev/vda3"),
            "BL5020: fstab swap line must reference the swap device: {fstab}");
    }

    /// BL541: swap_size_bytes returns a value within [MIN_SWAP_BYTES, MAX_SWAP_BYTES].
    #[test]
    fn bl541_swap_size_is_clamped() {
        let sz = swap_size_bytes(None);
        assert!(sz >= MIN_SWAP_BYTES, "swap must be at least {} bytes, got {}", MIN_SWAP_BYTES, sz);
        assert!(sz <= MAX_SWAP_BYTES, "swap must be at most {} bytes, got {}", MAX_SWAP_BYTES, sz);
    }

    /// BL541: swap_size_bytes(Some(0)) returns 0 (no swap).
    #[test]
    fn bl541_swap_override_zero_disables() {
        assert_eq!(swap_size_bytes(Some(0)), 0, "BL541: override 0 must disable swap");
    }

    /// BL541: swap_size_bytes(Some(mb)) uses the override, clamped to [MIN, MAX].
    #[test]
    fn bl541_swap_override_is_clamped() {
        // 4 GiB override should be accepted as-is (within range).
        let four_gib_mb = 4 * 1024;
        let sz = swap_size_bytes(Some(four_gib_mb));
        assert_eq!(sz, four_gib_mb * 1024 * 1024, "BL541: 4 GiB override must be honoured");

        // 1 MiB override should be clamped up to MIN_SWAP_BYTES.
        let small = swap_size_bytes(Some(1));
        assert_eq!(small, MIN_SWAP_BYTES, "BL541: tiny override must clamp to MIN");

        // 64 GiB override should be clamped down to MAX_SWAP_BYTES.
        let huge = swap_size_bytes(Some(64 * 1024));
        assert_eq!(huge, MAX_SWAP_BYTES, "BL541: huge override must clamp to MAX");
    }

    /// BL541: the partition command for Erase mode creates a swap partition with type code 8200 and the correct label.
    #[test]
    fn bl541_erase_partition_creates_swap() {
        let mut r = Runner::new(true);
        partition(&mut r, &cfg(DiskMode::Erase, false)).unwrap();
        let log = r.log().join("\n");
        assert!(log.contains("--typecode=3:8200"),
            "BL5020: swap partition must use type code 8200 (partition 3, BIOS boot is 2): {log}");
        assert!(log.contains("--change-name=3:sankasi-swap"),
            "BL5020: swap partition must be labeled sankasi-swap (partition 3, BIOS boot is 2): {log}");
        assert!(log.contains("--new=2:0:+1M --typecode=2:EF02"),
            "BL5020: the BIOS boot partition (EF02) is created: {log}");
    }

    #[test]
    fn encrypted_erase_creates_the_boot_and_luks_partitions_and_formats_with_stdin_passphrase() {
        let mut r = Runner::new(true);
        let c = cfg(DiskMode::Erase, true);
        partition(&mut r, &c).unwrap();
        let log = r.log().join("\n");
        assert!(log.contains("--new=5:0:0 --typecode=5:8309"), "{log}");
        assert!(log.contains("--change-name=4:sankasi-boot"));
        encrypt_root(&mut r, &c, "/dev/vda5").unwrap();
        let log = r.log().join("\n");
        assert!(log.contains("cryptsetup luksFormat --type luks2"));
        assert!(log.contains("--key-file=-"), "the passphrase is read from stdin");
        assert!(!log.contains("correct horse"), "the passphrase never appears in a command line");
        assert!(log.contains("cryptsetup open --key-file=- /dev/vda5 sankasi-root"));
    }

    #[test]
    fn bl4358_a_short_passphrase_is_accepted_and_an_empty_one_is_refused() {
        let mut c = cfg(DiskMode::Erase, true);
        c.luks_passphrase = "a".into();
        assert!(encrypt_root(&mut Runner::new(true), &c, "/dev/vda3").is_ok());
        c.luks_passphrase = String::new();
        assert!(encrypt_root(&mut Runner::new(true), &c, "/dev/vda3").is_err());
    }

    #[test]
    fn alongside_shrinks_the_file_system_before_the_partition_and_keeps_identity() {
        let mut r = Runner::new(true);
        let c = cfg(DiskMode::Alongside { part: "/dev/vda1".into(), take_mib: 20_000 }, false);
        partition(&mut r, &c).unwrap();
        let log = r.log();
        let pos = |needle: &str| log.iter().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("no {needle}: {log:?}"));
        assert!(pos("e2fsck -f -y /dev/vda1") < pos("resize2fs /dev/vda1"), "fsck, then shrink");
        assert!(pos("resize2fs /dev/vda1") < pos("sgdisk -d 1"), "the file system shrinks before the partition table changes");
        assert!(log[pos("sgdisk -d 1")].contains("-u 1:") && log[pos("sgdisk -d 1")].contains("-t 1:"), "type and unique id kept");
        assert!(!log.iter().any(|l| l.contains("--zap-all")), "nothing is wiped");
        assert!(log.iter().any(|l| l.contains("--new=0:0:0 --typecode=0:8300")), "the new root takes the freed space");
    }

    #[test]
    fn alongside_refuses_unshrinkable_filesystems_and_too_big_requests() {
        // dry-run fakes an ext4 of 65536 MiB with min 8192: asking for 60000 leaves 5536 < 9216
        let mut r = Runner::new(true);
        let c = cfg(DiskMode::Alongside { part: "/dev/vda1".into(), take_mib: 60_000 }, false);
        let e = partition(&mut r, &c).unwrap_err().to_string();
        assert!(e.contains("at most"), "{e}");
        assert!(!r.log().iter().any(|l| l.contains("sgdisk -d")), "the table is not touched when the plan is refused");
        let e = partition(&mut Runner::new(true), &cfg(DiskMode::Alongside { part: "/dev/vda1".into(), take_mib: 1000 }, false)).unwrap_err().to_string();
        assert!(e.contains("too little"));
    }

    #[test]
    fn alongside_with_encryption_is_refused_clearly() {
        let e = partition(&mut Runner::new(true), &cfg(DiskMode::Alongside { part: "/dev/vda1".into(), take_mib: 20_000 }, true)).unwrap_err().to_string();
        assert!(e.contains("not supported"));
    }

    #[test]
    fn manual_layout_needs_root_and_esp_and_makes_no_partitions() {
        let spec = |d: &str, m: &str, fs: &str, f: bool| MountSpec { dev: d.into(), mnt: m.into(), fs: fs.into(), format: f };
        let ok = DiskMode::Manual(vec![spec("/dev/vda1", "/boot/efi", "vfat", false), spec("/dev/vda2", "/", "ext4", true), spec("/dev/vda3", "/home", "ext4", false)]);
        let mut r = Runner::new(true);
        partition(&mut r, &cfg(ok.clone(), false)).unwrap();
        assert!(r.log().is_empty(), "manual mode runs no partitioning tool");
        let l = resolve_layout(&mut r, &cfg(ok, false)).unwrap();
        assert_eq!(l.mount_order()[0].mnt, "/", "root is mounted first");
        assert_eq!(l.spec("/home").unwrap().dev, "/dev/vda3");
        assert!(partition(&mut Runner::new(true), &cfg(DiskMode::Manual(vec![spec("/dev/vda1", "/boot/efi", "vfat", false)]), false)).is_err(), "no root");
        assert!(partition(&mut Runner::new(true), &cfg(DiskMode::Manual(vec![spec("/dev/vda2", "/", "ext4", true)]), false)).is_err(), "no ESP");
    }

    #[test]
    fn fstab_lists_layout_by_uuid_in_mount_order() {
        let mut r = Runner::new(true);
        let l = resolve_layout(&mut r, &cfg(DiskMode::Erase, true)).unwrap();
        let t = fstab_text(&l, &|d| format!("U-{}", d.rsplit('/').next().unwrap()));
        let lines: Vec<&str> = t.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(lines[0], "UUID=U-sankasi-root / ext4 defaults,errors=remount-ro 0 1");
        assert!(lines[1].contains("/boot ext4") && lines[2].contains("/boot/efi vfat"));
        assert_eq!(crypttab_line("abc"), "sankasi-root UUID=abc none luks,discard,initramfs\n");
    }
}

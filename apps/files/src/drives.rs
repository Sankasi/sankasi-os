//! USB and storage drive listing via udisks2 D-Bus interface.
//!
//! Enumerates block devices and filesystems through the udisks2 D-Bus API.
//! Falls back gracefully when D-Bus or udisks2 is unavailable (headless/test).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::PathBuf;
pub mod udisks;
pub mod watch;

/// A storage device shown in the sidebar (mounted or unmounted).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    pub label: String,
    pub mount_point: PathBuf,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub is_removable: bool,
    pub object_path: String,
    /// BL387: whether the drive is currently mounted. Unmounted drives
    /// show in the sidebar but require a click to mount before navigation.
    pub is_mounted: bool,
    /// BL387: block device path (e.g. /dev/sdb1) for mount/unmount/eject operations.
    pub device_path: String,
}

/// Stable control identity while the attached drive's capacity and label update.
#[derive(Clone,PartialEq)]
pub struct EjectTarget(pub Drive);
impl std::fmt::Debug for EjectTarget {
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {
        f.debug_tuple("Device").field(&self.0.object_path).finish()
    }
}

impl Drive {
    /// Usage fraction (0.0 .. 1.0) for the progress bar.
    pub fn usage_fraction(&self) -> f32 {
        if !self.is_mounted || self.total_bytes == 0 {
            0.0
        } else {
            (1.0 - (self.free_bytes as f32 / self.total_bytes as f32)).clamp(0.0, 1.0)
        }
    }

    /// Human-readable size string.
    pub fn size_label(&self) -> String {
        format_human_bytes(self.total_bytes)
    }

    /// BL2390: human-readable free space string with explicit "free" label.
    pub fn free_label(&self) -> String {
        format!("{} free", format_human_bytes(self.free_bytes))
    }

/// BL2390: human-readable used space string with explicit "used" label,
    /// replacing the ambiguous "X of Y" format per design review screen 10-files.
    pub fn used_label(&self) -> String {
        let used = self.total_bytes.saturating_sub(self.free_bytes);
        format!("{} used", format_human_bytes(used))
    }

    /// BL2390: combined storage summary showing both used and free with
    /// explicit labels and units, e.g., "37 GB used · 112 GB free".
    /// BL2415 (design sysui spec 3.3): the ring's accessible name, always available whatever the sidebar's width.
    pub fn storage_accessible_name(&self) -> String {
        let used = self.total_bytes.saturating_sub(self.free_bytes);
        format!("Storage: {} used, {} free", format_human_bytes(used), format_human_bytes(self.free_bytes))
    }

    pub fn storage_summary_label(&self) -> String {
        let used = self.total_bytes.saturating_sub(self.free_bytes);
        format!(
            "{} used · {} free",
            format_human_bytes(used),
            format_human_bytes(self.free_bytes)
        )
    }
}

/// List currently mounted drives via udisks2 D-Bus.
///
/// Returns an empty vec when D-Bus is unavailable (headless builds, CI).
/// In production this calls org.freedesktop.UDisks2 over the system bus.
pub fn list_drives() -> Vec<Drive> {
    // Try reading /proc/mounts + /sys/block as a D-Bus-free fallback that works
    // in headless test environments and on real systems alike.
    list_drives_from_sysfs()
}

/// Run `udisksctl <args>` and return its stdout, or an error string.
/// Under `cfg(test)` a thread-local scripted runner replaces the real binary
/// so tests never touch udisks.
fn run_udisksctl(args: &[&str]) -> Result<String, String> {
    #[cfg(test)]
    {
        if let Some(r) = test_runner::run(args) {
            return r;
        }
    }
    crate::debug::log(format!("udisksctl {:?}", args));
    let out = std::process::Command::new("udisksctl")
        .args(args)
        .output()
        .map_err(|e| format!("failed to run udisksctl: {}", e))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(format!(
            "udisksctl {} failed: {}",
            args.first().copied().unwrap_or(""),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// Name of the whole-disk block device for a device node path:
/// /dev/sdb1 -> sdb, /dev/loop0p1 -> loop0, /dev/nvme0n1p2 -> nvme0n1,
/// /dev/mmcblk0p1 -> mmcblk0, /dev/loop3 -> loop3.
pub fn base_block_name(device: &str) -> String {
    let name = device.strip_prefix("/dev/").unwrap_or(device);
    // Partition suffix "pN" after a name that itself ends in a digit.
    if let Some(i) = name.rfind('p') {
        let (head, tail) = name.split_at(i);
        if !head.is_empty()
            && head.ends_with(|c: char| c.is_ascii_digit())
            && tail.len() > 1
            && tail[1..].chars().all(|c| c.is_ascii_digit())
        {
            return head.to_string();
        }
    }
    // sdXN / vdXN / hdXN: strip trailing digits.
    if name.starts_with("sd") || name.starts_with("vd") || name.starts_with("hd") {
        return name.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
    }
    name.to_string()
}

/// True for loop devices (`/dev/loopN`, `/dev/loopNpM`).
pub fn is_loop_device(device: &str) -> bool {
    base_block_name(device).starts_with("loop")
}

/// Eject a drive: unmount it if mounted, then detach it. Loop devices are
/// released with `loop-delete`; other removable media are powered off
/// (a failure there is only logged after a successful unmount). Returns Ok once the drive is
/// unmounted and (for loop devices) deleted.
pub fn eject_drive(drive: &Drive) -> Result<(), String> {
    if drive.object_path.starts_with("/org/freedesktop/UDisks2/") {
        return udisks::Client::system()?.eject(drive);
    }
    let dev = if drive.device_path.is_empty() {
        block_device_for_mount(&drive.mount_point)
    } else {
        drive.device_path.clone()
    };
    crate::debug::log(format!("eject_drive dev={:?} mounted={} mount={:?}", dev, drive.is_mounted, drive.mount_point));
    if drive.is_mounted {
        run_udisksctl(&["unmount", "-b", &dev])?;
    }
    let whole = format!("/dev/{}", base_block_name(&dev));
    if is_loop_device(&dev) {
        run_udisksctl(&["loop-delete", "-b", &whole])?;
    } else if drive.is_removable {
        match run_udisksctl(&["power-off", "-b", &whole]) {
            Ok(_) => {}
            // After a successful unmount the eject has done its job; many sticks
            // (and all card readers) cannot be powered off. With nothing to
            // unmount, power-off is the whole operation, so its failure counts.
            Err(e) if drive.is_mounted => log::warn!("power-off {} failed (ignored): {}", whole, e),
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// BL1677: whether this drive is a locked LUKS device (shown with a lock badge; Unlock opens its passphrase dialog).
pub fn is_locked(d: &Drive) -> bool {
    !d.object_path.is_empty() && udisks::is_locked(&d.object_path)
}

/// BL1848: an application that keeps a volume busy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holder {
    pub pid: u32,
    /// The application's name (its process name).
    pub name: String,
}

/// Processes that have a file open, or their working folder, under `mount`.
pub fn open_holders(mount: &std::path::Path) -> Vec<Holder> {
    let mut out: Vec<Holder> = Vec::new();
    let me = std::process::id();
    let Ok(procs) = std::fs::read_dir("/proc") else { return out };
    for p in procs.flatten() {
        let Some(pid) = p.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        if pid == me {
            continue;
        }
        let dir = p.path();
        let mut holds = std::fs::read_link(dir.join("cwd")).map(|l| l.starts_with(mount)).unwrap_or(false);
        if !holds {
            if let Ok(fds) = std::fs::read_dir(dir.join("fd")) {
                holds = fds.flatten().any(|f| std::fs::read_link(f.path()).map(|l| l.starts_with(mount)).unwrap_or(false));
            }
        }
        if holds {
            let name = std::fs::read_to_string(dir.join("comm")).map(|s| s.trim().to_string()).unwrap_or_else(|_| format!("process {pid}"));
            out.push(Holder { pid, name });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.pid.cmp(&b.pid)));
    out
}

/// Whether an unmount failure means "something is using it".
pub fn is_busy_error(e: &str) -> bool {
    let t = e.to_lowercase();
    t.contains("busy") || t.contains("devicebusy")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EjectOutcome {
    Done,
    /// Unmounting failed because these applications use the volume.
    Busy(Vec<Holder>),
    Failed(String),
}

/// Eject like `eject_drive`, telling a busy volume apart (and naming who holds it).
pub fn eject_checked(drive: &Drive) -> EjectOutcome {
    match eject_drive(drive) {
        Ok(()) => EjectOutcome::Done,
        Err(e) if is_busy_error(&e) => EjectOutcome::Busy(open_holders(&drive.mount_point)),
        Err(e) => EjectOutcome::Failed(e),
    }
}

/// Mount an unmounted block device via udisksctl.
///
/// Returns the mount point path on success. The device must be a valid
/// block device with a recognizable filesystem (ext4, vfat, ntfs, etc.).
pub fn mount_drive(device: &str) -> Result<PathBuf, String> {
    let stdout = run_udisksctl(&["mount", "-b", device])?;
    // Parse mount point from stdout: "Mounted /dev/sdb1 at /media/user/LABEL."
    for line in stdout.lines() {
        if let Some(at_pos) = line.find(" at ") {
            let rest = &line[at_pos + 4..];
            let mount_str = rest.trim().trim_end_matches('.');
            return Ok(PathBuf::from(mount_str));
        }
    }
    Err(format!(
        "udisksctl mount succeeded but could not parse mount point from: {}",
        stdout.trim()
    ))
}

/// Unmount a mounted block device or mount point via udisksctl.
///
/// Accepts either a block device path (/dev/sdb1) or a mount point path.
pub fn unmount_drive(device_or_mount: &str) -> Result<(), String> {
 let status = std::process::Command::new("udisksctl")
 .args(["unmount", "-b", device_or_mount])
 .status()
 .map_err(|e| format!("failed to run udisksctl unmount: {}", e))?;

 if status.success() {
 Ok(())
 } else {
 // Try with -p (mount point) instead of -b (block device).
 let status2 = std::process::Command::new("udisksctl")
 .args(["unmount", "-p", device_or_mount])
 .status()
 .map_err(|e| format!("failed to run udisksctl unmount -p: {}", e))?;
 if status2.success() {
 Ok(())
 } else {
 Err(format!(
 "udisksctl unmount failed for {}: exit code {}",
 device_or_mount,
 status.code().unwrap_or(-1)
 ))
 }
 }
}

/// Find the block device path for a given mount point.
fn block_device_for_mount(mount: &PathBuf) -> String {
    // Parse /proc/mounts to find the device backing this mount.
    if let Ok(contents) = std::fs::read_to_string("/proc/mounts") {
        for line in contents.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 && parts[1] == mount.to_str().unwrap_or("") {
                return parts[0].to_string();
            }
        }
    }
    // Fallback: return the mount path itself (won't work but won't crash).
    mount.to_string_lossy().to_string()
}

/// The mount table drive enumeration reads. Production reads /proc/mounts; under `cfg(test)` it is a fixed fixture
/// (root only, so no drives) unless a test installs its own table, so results never depend on the build host (BL1624).
fn mount_table() -> Option<String> {
    #[cfg(test)]
    {
        Some(test_mounts::table())
    }
    #[cfg(not(test))]
    {
        std::fs::read_to_string("/proc/mounts").ok()
    }
}

#[cfg(test)]
pub(crate) mod test_mounts {
    //! Fixture mount table for tests (per thread). Default: only `/`, which the sidebar shows as "System".
    use std::cell::RefCell;
    thread_local! {
        static TABLE: RefCell<Option<String>> = const { RefCell::new(None) };
        static HOST: RefCell<bool> = const { RefCell::new(false) };
    }
    pub const DEFAULT: &str = "/dev/root / ext4 rw,relatime 0 0\nproc /proc proc rw 0 0\n";
    pub fn install(table: &str) {
        TABLE.with(|t| *t.borrow_mut() = Some(table.to_string()));
    }
    /// For the root-only loop-device integration test, which needs the real host table.
    pub fn use_host() {
        HOST.with(|h| *h.borrow_mut() = true);
    }
    pub fn is_host() -> bool {
        HOST.with(|h| *h.borrow())
    }
    pub fn table() -> String {
        if is_host() {
            return std::fs::read_to_string("/proc/mounts").unwrap_or_default();
        }
        TABLE.with(|t| t.borrow().clone()).unwrap_or_else(|| DEFAULT.to_string())
    }
}

/// Enumerate drives from sysfs + /proc/mounts without requiring D-Bus.
fn list_drives_from_sysfs() -> Vec<Drive> {
    let mut drives = Vec::new();

    // Read /proc/mounts for filesystem mounts.
    let mounts = match mount_table() {
        Some(s) => s,
        None => return drives,
    };

    for line in mounts.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        let device = parts[0];
        let mount_point = parts[1];
        let fs_type = parts[2];

        // Skip virtual/pseudo filesystems.
        if !is_real_filesystem(fs_type) {
            continue;
        }
        // Skip root filesystem (shown separately as "System" in sidebar).
        if mount_point == "/" {
            continue;
        }

        let mp = PathBuf::from(mount_point);
        if !mp.exists() {
            continue;
        }

        // Get space info via statvfs.
        let (total, free) = get_fs_space(&mp);
        if total == 0 {
            continue;
        }

        // Determine if removable by checking /sys/block/*/removable.
        let removable = is_removable_device(device);

        // Label: use mount point basename or device name.
        let label = mp
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| device.to_string());

        drives.push(Drive {
            label,
            mount_point: mp,
            total_bytes: total,
            free_bytes: free,
            is_removable: removable,
            object_path: device.to_string(),
            is_mounted: true,
            device_path: device.to_string(),
        });
    }

    // BL387: enumerate unmounted removable block devices from /sys/block.
    // These appear in the sidebar with is_mounted=false; clicking mounts them.
    let mounted_devices: Vec<String> = drives.iter().map(|d| d.device_path.clone()).collect();
    #[cfg(test)]
    let sys_block = if test_mounts::is_host() { std::fs::read_dir("/sys/block") } else { Err(std::io::ErrorKind::NotFound.into()) };
    #[cfg(not(test))]
    let sys_block = std::fs::read_dir("/sys/block");
    if let Ok(entries) = sys_block {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            // Skip virtual/loop/ram devices.
            if name_str.starts_with("loop") || name_str.starts_with("ram") || name_str.starts_with("dm-") {
                continue;
            }
            // Only include removable devices (USB sticks, SD cards).
            let removable_path = entry.path().join("removable");
            let is_removable = std::fs::read_to_string(&removable_path)
                .map(|s| s.trim() == "1")
                .unwrap_or(false);
            if !is_removable {
                continue;
            }
            // Check partitions (e.g. sdb1) or the whole device.
            let dev_base = format!("/dev/{}", name_str);
            let partition_glob = format!("/dev/{}*", name_str);
            for part_path in glob_paths(&partition_glob) {
                let part_str = part_path.to_string_lossy().to_string();
                // Skip if already mounted.
                if mounted_devices.iter().any(|m| m == &part_str) {
                    continue;
                }
                // Skip if no filesystem signature (blkid check would be ideal but
                // requires root; for now include all removable partitions and let
                // mount fail gracefully on click if there's no FS).
                let label = part_path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| name_str.to_string());
                drives.push(Drive {
                    label,
                    mount_point: PathBuf::new(), // empty until mounted
                    total_bytes: 0,
                    free_bytes: 0,
                    is_removable: true,
                    object_path: part_str.clone(),
                    is_mounted: false,
                    device_path: part_str,
                });
            }
            // If no partitions found, check the whole device.
            if !mounted_devices.iter().any(|m| m == &dev_base) {
                let has_partitions = !glob_paths(&partition_glob).is_empty();
                if !has_partitions {
                    drives.push(Drive {
                        label: name_str.to_string(),
                        mount_point: PathBuf::new(),
                        total_bytes: 0,
                        free_bytes: 0,
                        is_removable: true,
                        object_path: dev_base.clone(),
                        is_mounted: false,
                        device_path: dev_base,
                    });
                }
            }
        }
    }

    // Unmounted file-backed loop devices that carry a filesystem (an attached
    // disk image, e.g. `udisksctl loop-setup -f usb.img`), shown like a USB stick.
    let mounted_devices: Vec<String> = drives.iter().map(|d| d.device_path.clone()).collect();
    let root = SysRoot::real();
    for d in list_unmounted_loop_devices(&root) {
        if !mounted_devices.contains(&d.device_path) {
            drives.push(d);
        }
    }

    drives
}

/// Where sysfs, the udev database and device nodes live (injectable for tests).
pub struct SysRoot {
    pub sys_block: PathBuf,
    pub udev_data: PathBuf,
    pub dev: PathBuf,
}

impl SysRoot {
    pub fn real() -> Self {
        Self {
            sys_block: PathBuf::from("/sys/block"),
            udev_data: PathBuf::from("/run/udev/data"),
            dev: PathBuf::from("/dev"),
        }
    }
}

/// Backing file of loop device `name` (e.g. "loop0"), if it is attached.
pub fn loop_backing_file(sys_block: &std::path::Path, name: &str) -> Option<String> {
    let s = std::fs::read_to_string(sys_block.join(name).join("loop/backing_file")).ok()?;
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// Parse `E:KEY=VALUE` lines of a udev database entry.
pub fn parse_udev_props(contents: &str) -> std::collections::HashMap<String, String> {
    contents
        .lines()
        .filter_map(|l| l.strip_prefix("E:"))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// udev properties for the block device whose `dev` file (sysfs "major:minor") is at `sysfs_dev_file`.
fn udev_props_for(sysfs_dev_file: &std::path::Path, udev_data: &std::path::Path) -> std::collections::HashMap<String, String> {
    let Ok(majmin) = std::fs::read_to_string(sysfs_dev_file) else { return Default::default() };
    let Ok(data) = std::fs::read_to_string(udev_data.join(format!("b{}", majmin.trim()))) else { return Default::default() };
    parse_udev_props(&data)
}

fn sectors_to_bytes(path: &std::path::Path) -> u64 {
    std::fs::read_to_string(path).ok().and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0) * 512
}

/// Unmounted, attached loop devices (or their partitions) with a real
/// filesystem, as sidebar drives. The size comes from sysfs, the label from udev.
pub fn list_unmounted_loop_devices(root: &SysRoot) -> Vec<Drive> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(&root.sys_block) else { return out };
    let mut names: Vec<String> = rd
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with("loop"))
        .collect();
    names.sort();
    for name in names {
        if loop_backing_file(&root.sys_block, &name).is_none() {
            continue;
        }
        let base = root.sys_block.join(&name);
        // Partitions are sub-directories "loopNpM"; else the bare device.
        let mut parts: Vec<String> = std::fs::read_dir(&base)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| n.starts_with(&format!("{}p", name)))
                    .collect()
            })
            .unwrap_or_default();
        parts.sort();
        let candidates: Vec<(String, PathBuf)> = if parts.is_empty() {
            vec![(name.clone(), base.clone())]
        } else {
            parts.into_iter().map(|p| { let d = base.join(&p); (p, d) }).collect()
        };
        for (dev_name, sysdir) in candidates {
            let props = udev_props_for(&sysdir.join("dev"), &root.udev_data);
            let fs = props.get("ID_FS_TYPE").map(String::as_str).unwrap_or("");
            if !is_real_filesystem(fs) {
                continue;
            }
            let label = props
                .get("ID_FS_LABEL")
                .cloned()
                .filter(|l| !l.is_empty())
                .unwrap_or_else(|| dev_name.clone());
            let node = root.dev.join(&dev_name).to_string_lossy().to_string();
            out.push(Drive {
                label,
                mount_point: PathBuf::new(),
                total_bytes: sectors_to_bytes(&sysdir.join("size")),
                free_bytes: 0,
                is_removable: true,
                object_path: node.clone(),
                is_mounted: false,
                device_path: node,
            });
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod test_runner {
    //! Scripted `udisksctl` for tests (per thread).
    use std::cell::RefCell;

    thread_local! {
        static CALLS: RefCell<Vec<Vec<String>>> = RefCell::new(Vec::new());
        static ACTIVE: RefCell<bool> = RefCell::new(false);
        /// (subcommand, Ok(stdout) | Err(msg))
        static SCRIPT: RefCell<Vec<(String, Result<String, String>)>> = RefCell::new(Vec::new());
    }

    /// Start intercepting; unscripted subcommands succeed with empty output.
    pub fn install(script: Vec<(&str, Result<&str, &str>)>) {
        ACTIVE.with(|a| *a.borrow_mut() = true);
        CALLS.with(|c| c.borrow_mut().clear());
        SCRIPT.with(|s| {
            *s.borrow_mut() = script
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.map(String::from).map_err(String::from)))
                .collect()
        });
    }

    pub fn calls() -> Vec<Vec<String>> {
        CALLS.with(|c| c.borrow().clone())
    }

    pub fn run(args: &[&str]) -> Option<Result<String, String>> {
        if !ACTIVE.with(|a| *a.borrow()) {
            return None;
        }
        CALLS.with(|c| c.borrow_mut().push(args.iter().map(|s| s.to_string()).collect()));
        let sub = args.first().copied().unwrap_or("");
        // several entries for one subcommand answer in order; the last one keeps answering
        let hit = SCRIPT.with(|s| {
            let mut s = s.borrow_mut();
            let n = s.iter().filter(|(k, _)| k == sub).count();
            let i = s.iter().position(|(k, _)| k == sub)?;
            if n > 1 { Some(s.remove(i).1) } else { Some(s[i].1.clone()) }
        });
        Some(hit.unwrap_or(Ok(String::new())))
    }
}

/// Simple glob expansion for /dev paths without external dependencies.
fn glob_paths(pattern: &str) -> Vec<PathBuf> {
    let prefix = pattern.trim_end_matches('*');
    let dir = std::path::Path::new(prefix).parent().unwrap_or(std::path::Path::new("/dev"));
    let stem = std::path::Path::new(prefix)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with(&stem)
            })
            .map(|e| e.path())
            .collect(),
        Err(_) => vec![],
    }
}

/// Check if a filesystem type represents a real disk filesystem.
fn is_real_filesystem(fs_type: &str) -> bool {
    matches!(
        fs_type,
        "ext4" | "ext3" | "ext2"
            | "xfs"
            | "btrfs"
            | "ntfs"
            | "vfat"
            | "exfat"
            | "f2fs"
            | "iso9660"
            | "udf"
    )
}

/// Check if a block device is removable (USB stick, SD card, etc.).
fn is_removable_device(device: &str) -> bool {
    // Extract the block device name (e.g., /dev/sdb1 → sdb).
    let dev_name = base_block_name(device);
    // Loop devices backed by a file behave like removable media (attach/detach).
    if dev_name.starts_with("loop") {
        return loop_backing_file(std::path::Path::new("/sys/block"), &dev_name).is_some();
    }
    let removable_path = format!("/sys/block/{}/removable", dev_name);
    std::fs::read_to_string(&removable_path)
        .map(|s| s.trim() == "1")
        .unwrap_or(false)
}

/// Get total and free bytes for a filesystem using statvfs.
/// BL387: public wrapper for get_fs_space, used by sidebar mount-on-click
/// to refresh space info after mounting an unmounted drive.
pub fn get_fs_space_pub(path: &std::path::Path) -> (u64, u64) {
    // BL1624: tests get a fixed capacity so sidebar frames do not depend on the host's live disk usage.
    #[cfg(test)]
    {
        if get_fs_space(path).0 > 0 && !test_mounts::is_host() {
            return (1_000_000_000_000, 400_000_000_000);
        }
    }
    get_fs_space(path)
}

fn get_fs_space(path: &std::path::Path) -> (u64, u64) {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        let c_path = match CString::new(path.to_str().unwrap_or("/")) {
            Ok(p) => p,
            Err(_) => return (0, 0),
        };
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
        if rc == 0 {
            let total = stat.f_blocks as u64 * stat.f_frsize as u64;
            let free = stat.f_bavail as u64 * stat.f_frsize as u64;
            return (total, free);
        }
    }
    (0, 0)
}

/// Format bytes into human-readable form.
pub(crate) fn format_human_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    const TB: u64 = GB * 1024;
    if bytes >= TB {
        format!("{:.0} TB", bytes as f64 / TB as f64)
    } else if bytes >= GB {
        format!("{:.0} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.0} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.0} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_drives_does_not_panic() {
        // Should return a vec (possibly empty in CI/headless) without panicking.
        let _drives = list_drives();
    }

    #[test]
    fn drive_usage_fraction_bounds() {
        let d = Drive {
            label: "Test".into(),
            mount_point: PathBuf::from("/tmp"),
            total_bytes: 1000,
            free_bytes: 300,
            is_removable: false,
            object_path: "/dev/sda1".into(),
            is_mounted: true,
            device_path: "/dev/sda1".into(),
        };
        let frac = d.usage_fraction();
        assert!(frac >= 0.0 && frac <= 1.0, "usage fraction {} out of bounds", frac);
    }

    #[test]
    fn drive_zero_total_gives_zero_fraction() {
        let d = Drive {
            label: "Empty".into(),
            mount_point: PathBuf::from("/tmp"),
            total_bytes: 0,
            free_bytes: 0,
            is_removable: false,
            object_path: "".into(),
            is_mounted: true,
            device_path: "".into(),
        };
        assert_eq!(d.usage_fraction(), 0.0);
    }

    #[test]
    fn is_real_filesystem_filters_virtual() {
        assert!(is_real_filesystem("ext4"));
        assert!(is_real_filesystem("vfat"));
        assert!(!is_real_filesystem("proc"));
        assert!(!is_real_filesystem("sysfs"));
        assert!(!is_real_filesystem("tmpfs"));
        assert!(!is_real_filesystem("devtmpfs"));
    }
}
// ---------------------------------------------------------------------------
// BL270: FakeUDisks — deterministic mock for mount/unmount/eject without root
// ---------------------------------------------------------------------------

/// BL270: In-memory fake UDisks2 backend for testing mount/unmount/eject logic
/// without requiring real hardware, root privileges, or udisksctl.
#[cfg(test)]
pub struct FakeUDisks {
    /// Simulated block devices: device path → (label, fs_type, total_bytes).
    devices: std::collections::HashMap<String, (String, String, u64)>,
    /// Currently mounted devices: device path → mount point.
    mounted: std::collections::HashMap<String, PathBuf>,
    /// Ejected devices (cannot be remounted until re-plugged).
    ejected: std::collections::HashSet<String>,
}

#[cfg(test)]
impl FakeUDisks {
    pub fn new() -> Self {
        Self {
            devices: std::collections::HashMap::new(),
            mounted: std::collections::HashMap::new(),
            ejected: std::collections::HashSet::new(),
        }
    }

    /// Add a simulated removable block device.
    pub fn add_device(&mut self, device: &str, label: &str, fs_type: &str, total_bytes: u64) {
        self.devices.insert(device.to_string(), (label.to_string(), fs_type.to_string(), total_bytes));
        self.ejected.remove(device);
    }

    /// Remove a simulated device (simulates physical unplug).
    pub fn remove_device(&mut self, device: &str) {
        self.devices.remove(device);
        self.mounted.remove(device);
        self.ejected.remove(device);
    }

    /// Mount a device to a given mount point. Returns Err if already mounted, ejected, or unknown.
    pub fn mount(&mut self, device: &str, mount_point: PathBuf) -> Result<PathBuf, String> {
        if !self.devices.contains_key(device) {
            return Err(format!("unknown device: {}", device));
        }
        if self.ejected.contains(device) {
            return Err(format!("device {} was ejected; re-plug required", device));
        }
        if self.mounted.contains_key(device) {
            return Err(format!("device {} is already mounted", device));
        }
        self.mounted.insert(device.to_string(), mount_point.clone());
        Ok(mount_point)
    }

    /// Unmount a device. Returns Err if not mounted.
    pub fn unmount(&mut self, device: &str) -> Result<(), String> {
        if self.mounted.remove(device).is_none() {
            Err(format!("device {} is not mounted", device))
        } else {
            Ok(())
        }
    }

    /// Eject a device: unmounts if mounted, then marks as ejected.
    pub fn eject(&mut self, device: &str) -> Result<(), String> {
        if !self.devices.contains_key(device) {
            return Err(format!("unknown device: {}", device));
        }
        // Unmount first if mounted (eject implies unmount).
        let _ = self.mounted.remove(device);
        self.ejected.insert(device.to_string());
        Ok(())
    }

    /// List currently mounted drives from the fake state.
    pub fn list_drives(&self) -> Vec<Drive> {
        self.mounted.iter().map(|(dev, mp)| {
            let (label, _fs, total) = &self.devices[dev];
            Drive {
                label: label.clone(),
                mount_point: mp.clone(),
                total_bytes: *total,
                free_bytes: *total / 2, // Fake: 50% free.
                is_removable: true,
                object_path: dev.clone(),
                is_mounted: true,
                device_path: dev.clone(),
            }
        }).collect()
    }

    /// Check whether a device is currently mounted.
    pub fn is_mounted(&self, device: &str) -> bool {
        self.mounted.contains_key(device)
    }

    /// Check whether a device has been ejected.
    pub fn is_ejected(&self, device: &str) -> bool {
        self.ejected.contains(device)
    }
}

#[cfg(test)]
mod udisks2_tests {
 use super::*;

 #[test]
 fn mount_drive_returns_error_for_nonexistent_device() {
 let result = mount_drive("/dev/nonexistent_device_xyz");
 assert!(result.is_err(), "mount should fail for nonexistent device");
 let err = result.unwrap_err();
 assert!(
 err.contains("udisksctl") || err.contains("failed"),
 "error should mention udisksctl: {}",
 err
 );
 }

 #[test]
 fn unmount_drive_returns_error_for_nonexistent_device() {
 let result = unmount_drive("/dev/nonexistent_device_xyz");
 assert!(result.is_err(), "unmount should fail for nonexistent device");
 }

 #[test]
 fn eject_drive_returns_error_for_nonexistent_mount() {
 let drive = Drive {
 label: "Fake".into(),
 mount_point: PathBuf::from("/nonexistent/mount/xyz"),
 total_bytes: 0,
 free_bytes: 0,
 is_removable: true,
 object_path: "/dev/nonexistent".into(),
 is_mounted: false,
 device_path: "/dev/nonexistent".into(),
 };
 let result = eject_drive(&drive);
 assert!(result.is_err(), "eject should fail for nonexistent mount");
 }

 #[test]
 fn block_device_for_mount_finds_real_root() {
 // /proc/mounts always has / mounted; verify our parser finds it.
 let dev = block_device_for_mount(&PathBuf::from("/"));
 assert!(
 !dev.is_empty() && dev != "/",
 "should find a real block device for /, got: {}",
 dev
 );
 }

 #[test]
 fn block_device_for_mount_returns_fallback_for_unknown() {
 let dev = block_device_for_mount(&PathBuf::from("/nonexistent/mount/path"));
 // Fallback returns the path itself when not found in /proc/mounts.
 assert_eq!(dev, "/nonexistent/mount/path");
 }

 /// Integration test: create a loop device with ext4, mount via udisksctl,
 /// verify it appears in list_drives, unmount, and clean up.
 /// Requires root or CAP_SYS_ADMIN; skipped gracefully when unavailable.
 #[test]
 fn loop_device_mount_unmount_cycle() {
 test_mounts::use_host();
 // Check if we can create loop devices (requires root or capabilities).
 let tmp = tempfile::tempdir().unwrap();
 let img_path = tmp.path().join("test.img");

 // Create a 10MB disk image with ext4 filesystem.
 let dd_status = std::process::Command::new("dd")
 .args([
 "if=/dev/zero",
 &format!("of={}", img_path.display()),
 "bs=1M",
 "count=10",
 ])
 .stdout(std::process::Stdio::null())
 .stderr(std::process::Stdio::null())
 .status();

 if dd_status.map(|s| !s.success()).unwrap_or(true) {
 eprintln!("SKIP: cannot create disk image (dd failed)");
 return;
 }

 let mkfs_status = std::process::Command::new("mkfs.ext4")
 .args(["-F", "-q", &img_path.to_string_lossy()])
 .stdout(std::process::Stdio::null())
 .stderr(std::process::Stdio::null())
 .status();

 if mkfs_status.map(|s| !s.success()).unwrap_or(true) {
 eprintln!("SKIP: cannot create ext4 filesystem (mkfs.ext4 failed)");
 return;
 }

 // Set up loop device.
 let losetup_output = std::process::Command::new("losetup")
 .args(["--find", "--show", &img_path.to_string_lossy()])
 .output();

 let loop_dev = match losetup_output {
 Ok(o) if o.status.success() => {
 String::from_utf8_lossy(&o.stdout).trim().to_string()
 }
 _ => {
 eprintln!("SKIP: cannot create loop device (losetup failed, need root?)");
 return;
 }
 };

 // Mount via udisksctl.
 let mount_result = mount_drive(&loop_dev);
 match mount_result {
 Ok(mount_point) => {
 assert!(mount_point.exists(), "mount point should exist after mount");

 // Verify the drive appears in list_drives.
 let drives = list_drives();
 let found = drives.iter().any(|d| d.mount_point == mount_point);
 assert!(
 found,
 "mounted loop device should appear in list_drives at {:?}",
 mount_point
 );

 // Unmount.
 let unmount_result = unmount_drive(&loop_dev);
 assert!(
 unmount_result.is_ok(),
 "unmount should succeed: {:?}",
 unmount_result.err()
 );
 }
 Err(e) => {
 eprintln!("SKIP: udisksctl mount failed (need polkit?): {}", e);
 }
 }

 // Clean up loop device.
 let _ = std::process::Command::new("losetup")
 .args(["-d", &loop_dev])
 .status();
 }

 // -----------------------------------------------------------------------
 // BL270: FakeUDisks — deterministic mount/unmount/eject without root
 // -----------------------------------------------------------------------

 #[test]
 fn bl270_fake_mount_and_list_drives() {
 let mut fake = FakeUDisks::new();
 fake.add_device("/dev/sdb1", "USB Stick", "vfat", 8_000_000_000);

 let mp = fake.mount("/dev/sdb1", PathBuf::from("/media/user/USB_Stick")).unwrap();
 assert_eq!(mp, PathBuf::from("/media/user/USB_Stick"));
 assert!(fake.is_mounted("/dev/sdb1"));

 let drives = fake.list_drives();
 assert_eq!(drives.len(), 1);
 assert_eq!(drives[0].label, "USB Stick");
 assert_eq!(drives[0].total_bytes, 8_000_000_000);
 assert!(drives[0].is_removable);
 }

 #[test]
 fn bl270_fake_unmount_clears_mount_state() {
 let mut fake = FakeUDisks::new();
 fake.add_device("/dev/sdc1", "SD Card", "exfat", 32_000_000_000);
 fake.mount("/dev/sdc1", PathBuf::from("/media/user/SD_Card")).unwrap();
 assert!(fake.is_mounted("/dev/sdc1"));

 fake.unmount("/dev/sdc1").unwrap();
 assert!(!fake.is_mounted("/dev/sdc1"));
 assert!(fake.list_drives().is_empty());
 }

 #[test]
 fn bl270_fake_unmount_fails_when_not_mounted() {
 let mut fake = FakeUDisks::new();
 fake.add_device("/dev/sdd1", "External", "ntfs", 500_000_000_000);

 let result = fake.unmount("/dev/sdd1");
 assert!(result.is_err(), "unmount should fail when device is not mounted");
 assert!(result.unwrap_err().contains("not mounted"));
 }

 #[test]
 fn bl270_fake_eject_unmounts_and_marks_ejected() {
 let mut fake = FakeUDisks::new();
 fake.add_device("/dev/sde1", "Thumb Drive", "vfat", 16_000_000_000);
 fake.mount("/dev/sde1", PathBuf::from("/media/user/Thumb")).unwrap();
 assert!(fake.is_mounted("/dev/sde1"));

 fake.eject("/dev/sde1").unwrap();
 assert!(!fake.is_mounted("/dev/sde1"), "eject must unmount");
 assert!(fake.is_ejected("/dev/sde1"), "eject must mark as ejected");
 assert!(fake.list_drives().is_empty(), "ejected drive must not appear in list");
 }

 #[test]
 fn bl270_fake_cannot_mount_after_eject_until_replug() {
 let mut fake = FakeUDisks::new();
 fake.add_device("/dev/sdf1", "Ejected USB", "vfat", 4_000_000_000);
 fake.eject("/dev/sdf1").unwrap();

 let result = fake.mount("/dev/sdf1", PathBuf::from("/media/user/replug"));
 assert!(result.is_err(), "mount after eject should fail");
 assert!(result.unwrap_err().contains("ejected"));

 // Simulate re-plug: remove and re-add device.
 fake.remove_device("/dev/sdf1");
 fake.add_device("/dev/sdf1", "Ejected USB", "vfat", 4_000_000_000);
 assert!(!fake.is_ejected("/dev/sdf1"), "re-plug clears ejected state");

 let mp = fake.mount("/dev/sdf1", PathBuf::from("/media/user/replugged")).unwrap();
 assert_eq!(mp, PathBuf::from("/media/user/replugged"));
 }

 #[test]
 fn bl270_fake_double_mount_returns_error() {
 let mut fake = FakeUDisks::new();
 fake.add_device("/dev/sdg1", "Double Mount", "ext4", 64_000_000_000);
 fake.mount("/dev/sdg1", PathBuf::from("/media/user/first")).unwrap();

 let result = fake.mount("/dev/sdg1", PathBuf::from("/media/user/second"));
 assert!(result.is_err(), "double mount should fail");
 assert!(result.unwrap_err().contains("already mounted"));
 }

 #[test]
 fn bl270_fake_mount_unknown_device_returns_error() {
 let mut fake = FakeUDisks::new();
 let result = fake.mount("/dev/nonexistent", PathBuf::from("/mnt/nope"));
 assert!(result.is_err(), "mount of unknown device should fail");
 assert!(result.unwrap_err().contains("unknown device"));
 }

 #[test]
 fn bl270_fake_multiple_devices_independent_state() {
 let mut fake = FakeUDisks::new();
 fake.add_device("/dev/sda1", "Drive A", "ext4", 100_000_000_000);
 fake.add_device("/dev/sdb1", "Drive B", "vfat", 8_000_000_000);
 fake.add_device("/dev/sdc1", "Drive C", "ntfs", 500_000_000_000);

 fake.mount("/dev/sda1", PathBuf::from("/mnt/a")).unwrap();
 fake.mount("/dev/sdc1", PathBuf::from("/mnt/c")).unwrap();
 // sdb1 intentionally left unmounted.

 let drives = fake.list_drives();
 assert_eq!(drives.len(), 2, "only mounted drives should appear");
 assert!(fake.is_mounted("/dev/sda1"));
 assert!(!fake.is_mounted("/dev/sdb1"));
 assert!(fake.is_mounted("/dev/sdc1"));

 // Unmount one; others unaffected.
 fake.unmount("/dev/sda1").unwrap();
 assert_eq!(fake.list_drives().len(), 1);
 assert!(fake.is_mounted("/dev/sdc1"));
 }

 #[test]
 fn bl270_fake_drive_usage_fraction_correct() {
 let mut fake = FakeUDisks::new();
 fake.add_device("/dev/sdx1", "Usage Test", "ext4", 1000);
 fake.mount("/dev/sdx1", PathBuf::from("/mnt/usage")).unwrap();

 let drives = fake.list_drives();
 assert_eq!(drives.len(), 1);
 // Fake sets free_bytes = total / 2, so usage = 0.5.
 let frac = drives[0].usage_fraction();
 assert!((frac - 0.5).abs() < 0.01, "expected ~0.5 usage, got {}", frac);
 }
}

#[cfg(test)]
mod bl_usb_tests {
    use super::*;

    fn drive(dev: &str, mounted: bool, removable: bool) -> Drive {
        Drive {
            label: "USBTEST".into(),
            mount_point: if mounted { PathBuf::from("/run/media/u/USBTEST") } else { PathBuf::new() },
            total_bytes: 0,
            free_bytes: 0,
            is_removable: removable,
            object_path: dev.into(),
            is_mounted: mounted,
            device_path: dev.into(),
        }
    }

    #[test]
    fn base_block_name_handles_all_device_styles() {
        assert_eq!(base_block_name("/dev/sdb1"), "sdb");
        assert_eq!(base_block_name("/dev/sdb"), "sdb");
        assert_eq!(base_block_name("/dev/loop0"), "loop0");
        assert_eq!(base_block_name("/dev/loop12p3"), "loop12");
        assert_eq!(base_block_name("/dev/nvme0n1p2"), "nvme0n1");
        assert_eq!(base_block_name("/dev/mmcblk0p1"), "mmcblk0");
        assert_eq!(base_block_name("/dev/mmcblk0"), "mmcblk0");
        assert!(is_loop_device("/dev/loop7p1") && is_loop_device("/dev/loop7"));
        assert!(!is_loop_device("/dev/sdb1"));
    }

    #[test]
    fn parse_udev_props_reads_e_lines_only() {
        let p = parse_udev_props("S:disk/by-label/USBTEST\nE:ID_FS_TYPE=vfat\nE:ID_FS_LABEL=USBTEST\nG:systemd\n");
        assert_eq!(p.get("ID_FS_TYPE").map(String::as_str), Some("vfat"));
        assert_eq!(p.get("ID_FS_LABEL").map(String::as_str), Some("USBTEST"));
        assert_eq!(p.len(), 2);
    }

    fn fixture() -> (tempfile::TempDir, SysRoot) {
        let tmp = tempfile::tempdir().unwrap();
        let root = SysRoot {
            sys_block: tmp.path().join("sys/block"),
            udev_data: tmp.path().join("udev"),
            dev: PathBuf::from("/dev"),
        };
        std::fs::create_dir_all(&root.udev_data).unwrap();
        (tmp, root)
    }

    fn add_loop(root: &SysRoot, dir: &str, majmin: &str, backing: Option<&str>, size: u64, udev: Option<&str>) {
        let d = root.sys_block.join(dir);
        std::fs::create_dir_all(d.join("loop")).unwrap();
        if let Some(b) = backing {
            std::fs::write(d.join("loop/backing_file"), format!("{}\n", b)).unwrap();
        }
        std::fs::write(d.join("dev"), format!("{}\n", majmin)).unwrap();
        std::fs::write(d.join("size"), format!("{}\n", size)).unwrap();
        if let Some(u) = udev {
            std::fs::write(root.udev_data.join(format!("b{}", majmin)), u).unwrap();
        }
    }

    /// An attached FAT image shows up as an unmounted removable drive with its label and size.
    #[test]
    fn attached_loop_image_with_filesystem_is_listed() {
        let (_t, root) = fixture();
        add_loop(&root, "loop0", "7:0", Some("/tmp/usb.img"), 131072, Some("E:ID_FS_TYPE=vfat\nE:ID_FS_LABEL=USBTEST\n"));
        let ds = list_unmounted_loop_devices(&root);
        assert_eq!(ds.len(), 1);
        let d = &ds[0];
        assert_eq!(d.label, "USBTEST");
        assert_eq!(d.device_path, "/dev/loop0");
        assert!(!d.is_mounted && d.is_removable);
        assert_eq!(d.total_bytes, 131072 * 512);
    }

    /// Detached loops, loops without a filesystem and non-real filesystems are not listed.
    #[test]
    fn unattached_or_filesystemless_loops_are_skipped() {
        let (_t, root) = fixture();
        add_loop(&root, "loop1", "7:1", None, 100, Some("E:ID_FS_TYPE=vfat\n"));
        add_loop(&root, "loop2", "7:2", Some("/tmp/a"), 100, None);
        add_loop(&root, "loop3", "7:3", Some("/tmp/b"), 100, Some("E:ID_FS_TYPE=squashfs\n"));
        assert!(list_unmounted_loop_devices(&root).is_empty());
    }

    /// A label-less filesystem falls back to the device name; partitions are listed, not the bare device.
    #[test]
    fn loop_partitions_are_listed_instead_of_the_bare_device() {
        let (_t, root) = fixture();
        add_loop(&root, "loop4", "7:4", Some("/tmp/disk.img"), 1000, None);
        let p = root.sys_block.join("loop4/loop4p1");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("dev"), "259:1\n").unwrap();
        std::fs::write(p.join("size"), "900\n").unwrap();
        std::fs::write(root.udev_data.join("b259:1"), "E:ID_FS_TYPE=ext4\n").unwrap();
        let ds = list_unmounted_loop_devices(&root);
        assert_eq!(ds.len(), 1);
        assert_eq!(ds[0].device_path, "/dev/loop4p1");
        assert_eq!(ds[0].label, "loop4p1");
    }

    #[test]
    fn mount_drive_parses_the_mount_point_from_udisksctl() {
        test_runner::install(vec![("mount", Ok("Mounted /dev/loop0 at /run/media/sankasi/USBTEST.\n"))]);
        assert_eq!(mount_drive("/dev/loop0").unwrap(), PathBuf::from("/run/media/sankasi/USBTEST"));
        assert_eq!(test_runner::calls(), vec![vec!["mount", "-b", "/dev/loop0"]]);
    }

    #[test]
    fn mount_failure_is_reported() {
        test_runner::install(vec![("mount", Err("udisksctl mount failed: Not authorized"))]);
        let e = mount_drive("/dev/loop0").unwrap_err();
        assert!(e.contains("Not authorized"), "{e}");
    }

    /// Eject of a mounted loop drive: unmount, then release the loop device (whole device for partitions).
    #[test]
    fn eject_mounted_loop_unmounts_then_deletes_the_loop() {
        test_runner::install(vec![]);
        eject_drive(&drive("/dev/loop0p1", true, true)).unwrap();
        assert_eq!(
            test_runner::calls(),
            vec![vec!["unmount", "-b", "/dev/loop0p1"], vec!["loop-delete", "-b", "/dev/loop0"]]
        );
    }

    /// An unmounted loop drive is only released.
    #[test]
    fn eject_unmounted_loop_only_deletes_the_loop() {
        test_runner::install(vec![]);
        eject_drive(&drive("/dev/loop3", false, true)).unwrap();
        assert_eq!(test_runner::calls(), vec![vec!["loop-delete", "-b", "/dev/loop3"]]);
    }

    /// A USB stick is unmounted then powered off; a power-off failure does not fail the eject.
    #[test]
    fn eject_usb_stick_unmounts_and_powers_off() {
        test_runner::install(vec![("power-off", Err("busy"))]);
        eject_drive(&drive("/dev/sdb1", true, true)).unwrap();
        assert_eq!(
            test_runner::calls(),
            vec![vec!["unmount", "-b", "/dev/sdb1"], vec!["power-off", "-b", "/dev/sdb"]]
        );
    }

    /// If unmount fails (busy), nothing is detached and the error is returned.
    #[test]
    fn eject_stops_when_unmount_fails() {
        test_runner::install(vec![("unmount", Err("target is busy"))]);
        let e = eject_drive(&drive("/dev/loop0", true, true)).unwrap_err();
        assert!(e.contains("busy"), "{e}");
        assert_eq!(test_runner::calls().len(), 1, "no loop-delete after a failed unmount");
    }

    /// Fixed (non-removable) disks are only unmounted, never powered off.
    #[test]
    fn eject_fixed_disk_does_not_power_off() {
        test_runner::install(vec![]);
        eject_drive(&drive("/dev/sda2", true, false)).unwrap();
        assert_eq!(test_runner::calls(), vec![vec!["unmount", "-b", "/dev/sda2"]]);
    }
}

/// Prefer UDisks object identity over localized command output.
pub fn mount(drive: &Drive) -> Result<PathBuf,String> {
    if drive.object_path.starts_with("/org/freedesktop/UDisks2/") {
        udisks::Client::system()?.mount(&drive.object_path)
    } else { mount_drive(&drive.device_path) }
}

#[cfg(test)]
mod bl2266_tests {
    use super::*;

/// BL2390: with 100 GB total and 30 GB free, used_label() must say
    /// "~65 GB used" (explicit label), free_label() must say "~28 GB free",
    /// and storage_summary_label() must combine both with units.
    #[test]
    fn bl2266_storage_label_shows_used_and_free_with_explicit_labels() {
        let drive = Drive {
            label: "Test".into(),
            mount_point: PathBuf::from("/"),
            total_bytes: 100_000_000_000, // 100 GB
            free_bytes: 30_000_000_000,   // 30 GB
            is_removable: false,
            object_path: String::new(),
            is_mounted: true,
            device_path: String::new(),
        };
        let used = drive.used_label();
        let free = drive.free_label();
        let summary = drive.storage_summary_label();
        assert!(
            used.contains("used") && (used.contains("65") || used.contains("64")),
"BL2390: used_label must show '~X GB used', got: {}",
            used
        );
        assert!(
            !used.contains("of"),
"BL2390: used_label must not use ambiguous 'X of Y' format, got: {}",
            used
        );
        assert!(
            free.contains("free") && (free.contains("27") || free.contains("28")),
            "BL2390: free_label must show '~X GB free', got: {}",
            free
        );
        assert!(
            summary.contains("used") && summary.contains("free") && summary.contains("·"),
            "BL2390: storage_summary_label must show 'X used · Y free', got: {}",
            summary
        );
    }

    /// BL2390: render capture shows both "used" and "free" values with units
    /// in the storage row, confirming label text matches value semantics.
    #[test]
    fn bl2390_storage_row_shows_explicit_used_and_free_labels() {
        let drive = Drive {
            label: "System".into(),
            mount_point: PathBuf::from("/"),
            total_bytes: 149_000_000_000, // ~139 GB
            free_bytes: 112_000_000_000,  // ~104 GB
            is_removable: false,
            object_path: String::new(),
            is_mounted: true,
            device_path: String::new(),
        };
        let used = drive.used_label();
        let free = drive.free_label();
        // Both labels must contain explicit semantic words.
        assert!(used.ends_with("used"), "BL2390: used_label must end with 'used', got: {}", used);
        assert!(free.ends_with("free"), "BL2390: free_label must end with 'free', got: {}", free);
        // Both must contain size units (GB).
        assert!(used.contains("GB"), "BL2390: used_label must contain 'GB', got: {}", used);
        assert!(free.contains("GB"), "BL2390: free_label must contain 'GB', got: {}", free);
        // The combined display format should be unambiguous.
        let combined = format!("{} · {}", used, free);
        assert!(combined.contains("used") && combined.contains("free"),
            "BL2390: combined label must show both semantics: {}", combined);
    }
}

//! BL10074: what is on the disk, read from the machine rather than assumed.
//!
//! Two real probes: `lsblk` for the partitions (which ones are Sankasi's, which is Windows', which is the shared EFI
//! partition) and `efibootmgr -v` for the firmware's boot entries (so the removal can delete Sankasi's entry and make
//! Windows Boot Manager the default, and can say honestly whether anything would be left to boot).
//!
//! Both probes go through a [`Runner`], so a test — and the the build host VM harness — feeds them the text a real machine prints
//! and the same parser runs.

use std::fmt;
use std::io;
use std::process::Command;

/// Runs a program and returns its standard output. The real one is [`SystemRunner`]; tests use a canned one.
pub trait Runner: fmt::Debug {
    fn run(&self, program: &str, args: &[&str]) -> io::Result<String>;
}

/// The real probe: `lsblk` and `efibootmgr` from `PATH`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&self, program: &str, args: &[&str]) -> io::Result<String> {
        let out = Command::new(program).args(args).output()?;
        if !out.status.success() {
            return Err(io::Error::new(
                io::ErrorKind::Other,
                format!("{program} exited with {}", out.status),
            ));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

/// A runner that answers from a fixed table, keyed by the program and its arguments joined.
#[derive(Clone, Debug, Default)]
pub struct CannedRunner {
    pub answers: Vec<(String, String)>,
}

impl CannedRunner {
    pub fn new(answers: Vec<(&str, &str)>) -> Self {
        Self { answers: answers.into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() }
    }

    fn answer(&self, line: &str) -> Option<&str> {
        self.answers.iter().find(|(k, _)| k == line).map(|(_, v)| v.as_str())
    }
}

impl Runner for CannedRunner {
    fn run(&self, program: &str, args: &[&str]) -> io::Result<String> {
        let mut line = program.to_string();
        for a in args {
            line.push(' ');
            line.push_str(a);
        }
        self.answer(&line).map(str::to_string).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, format!("no canned answer for `{line}`"))
        })
    }
}

/// What a block device row is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A whole device (disk).
    Disk,
    /// A partition of a disk.
    Part,
    /// A device-mapper volume (a LUKS-mapped root, LVM, …).
    Crypto,
    /// A ROM or loop device — never touched by a removal.
    Other,
}

/// One row of `lsblk`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Partition {
    /// The kernel name, e.g. `sda3`.
    pub name: String,
    /// `/dev/<name>`.
    pub dev: String,
    /// Bytes.
    pub size: u64,
    pub kind: Kind,
    /// File system, or empty (`vfat`, `ntfs`, `ext4`, `crypto_LUKS`, `swap`, …).
    pub fstype: String,
    /// Mount point, or empty.
    pub mountpoint: String,
    /// The parent disk's name for a partition, or empty.
    pub parent: String,
}

impl Partition {
    /// `sda3` from `/dev/sda3` or `sda3`.
    pub fn kernel_name(path_or_name: &str) -> String {
        path_or_name.rsplit('/').next().unwrap_or(path_or_name).to_string()
    }
}

/// One line of `efibootmgr -v`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EfiEntry {
    /// The NVRAM number, e.g. `0001`.
    pub id: String,
    /// The label the firmware shows, e.g. `Windows Boot Manager`.
    pub label: String,
    /// The device the entry names, e.g. `/dev/sda1` (empty when the entry carries no device hint).
    pub device: String,
    /// The EFI file path inside the ESP, e.g. `\EFI\Microsoft\Boot\bootmgfw.efi`.
    pub file: String,
    /// Whether this is the entry the firmware tries first (`BootOrder`'s head).
    pub current: bool,
}

/// The boot order as the firmware reports it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BootOrder {
    pub order: Vec<String>,
    pub current: Option<String>,
}

/// What the machine holds: the disk Sankasi runs from, its partitions, and the firmware's entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiskLayout {
    /// The device Sankasi's root filesystem is on (`/dev/sda3`), or the mapped device for an encrypted root.
    pub root_device: String,
    /// The disk that holds it (`sda`).
    pub disk: String,
    /// Every row of `lsblk` for that disk, disks first.
    pub partitions: Vec<Partition>,
    /// The firmware's entries, in `BootOrder`.
    pub entries: Vec<EfiEntry>,
    pub order: BootOrder,
    /// Whether the machine boots UEFI (`/sys/firmware/efi` exists).
    pub uefi: bool,
    /// The mount point of the EFI system partition when it is mounted (usually `/boot/vfat/efi`).
    pub esp_mount: Option<String>,
    /// The root filesystem is a LUKS volume (`crypto_LUKS` under it, or a mapper device).
    pub encrypted: bool,
    /// The LUKS device holding the root, when encrypted.
    pub luks_device: Option<String>,
    /// Why the probe could not read the machine (empty when it could). A removal on an unknown layout refuses.
    pub error: Option<String>,
}

impl DiskLayout {
    /// The EFI system partition of `disk`, if `lsblk` shows one.
    pub fn esp(&self) -> Option<&Partition> {
        self.partitions.iter().find(|p| p.fstype == "vfat" && p.size <= 512 * 1024 * 1024)
    }

    /// Every partition of the disk that is not the shared ESP, the Windows partition or reserved firmware space.
    pub fn sankasi_partitions(&self) -> Vec<&Partition> {
        self.partitions
            .iter()
            .filter(|p| p.kind == Kind::Part)
            .filter(|p| !is_shared(p))
            .collect()
    }

    /// The Windows Boot Manager entry, when the firmware has one.
    pub fn windows_entry(&self) -> Option<&EfiEntry> {
        self.entries
            .iter()
            .find(|e| e.file.to_lowercase().contains("bootmgfw") || e.label.eq_ignore_ascii_case("windows boot manager"))
    }

    /// Sankasi's own entries: the ones whose file lives under a Sankasi directory, or whose label names Sankasi.
    pub fn sankasi_entries(&self) -> Vec<&EfiEntry> {
        self.entries
            .iter()
            .filter(|e| {
                let f = e.file.replace('/', "\\").to_lowercase();
                f.contains("\\efi\\sankasi") || f.contains("\\efi\\debian") || f.contains("\\efi\\boot\\bootx64.efi")
                    || e.label.to_lowercase().contains("sankasi")
            })
            .collect()
    }

    /// The partitions and entries a removal would delete.
    pub fn removal_scope(&self) -> RemovalScope {
        RemovalScope {
            partitions: self.sankasi_partitions().iter().map(|p| p.name.clone()).collect(),
            entries: self.sankasi_entries().iter().map(|e| e.id.clone()).collect(),
        }
    }
}

/// Whether a partition is shared with, or needed by, another operating system: never deleted.
fn is_shared(p: &Partition) -> bool {
    matches!(p.fstype.as_str(), "vfat" | "ntfs") || p.mountpoint == "/boot/efi" || p.mountpoint == "/boot/vfat/efi"
}

/// What a removal would take with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemovalScope {
    pub partitions: Vec<String>,
    pub entries: Vec<String>,
}

/// Read `lsblk`'s table. The columns are `NAME SIZE TYPE FSTYPE MOUNTPOINT`; a size is bytes (`lsblk -b`) or a
/// `lsblk -bP`-style suffixed number (`512M`, `232.9G`), and the tree glyphs are stripped. A partition's parent is the
/// disk row above it.
pub fn parse_lsblk(text: &str) -> Vec<Partition> {
    let mut out: Vec<Partition> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_start_matches(['│', '|', '├', '└', '├', '─', '`', '-', ' ', '\t']).trim();
        if line.is_empty() || line.starts_with("NAME") || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split_whitespace();
        let Some(name) = fields.next() else { continue };
        let name = name.to_string();
        let size = fields.next().map(parse_size).unwrap_or(0);
        let kind = match fields.next() {
            Some("disk") => Kind::Disk,
            Some("part") => Kind::Part,
            Some("crypt") | Some("crypto") => Kind::Crypto,
            Some("rom") | Some("loop") => Kind::Other,
            _ => Kind::Other,
        };
        let fstype = fields.next().unwrap_or("").to_string();
        let mountpoint = fields.next().unwrap_or("").to_string();
        let parent = if kind == Kind::Part {
            out.iter().rev().find(|p| p.kind == Kind::Disk).map(|d| d.name.clone()).unwrap_or_default()
        } else {
            String::new()
        };
        out.push(Partition {
            dev: format!("/dev/{name}"),
            name,
            size,
            kind,
            fstype,
            mountpoint,
            parent,
        });
    }
    out
}

/// A size as `lsblk` prints it: bytes, or a number with a `K`, `M`, `G`, `T` or `P` suffix (decimal, as `lsblk` does).
pub fn parse_size(text: &str) -> u64 {
    let (digits, suffix) = match text.chars().last() {
        Some(c) if matches!(c, 'K' | 'M' | 'G' | 'T' | 'P' | 'k') => (&text[..text.len() - 1], Some(c)),
        _ => (text, None),
    };
    let value: f64 = match digits.parse() {
        Ok(v) => v,
        Err(_) => return 0,
    };
    let mult = match suffix {
        Some('K') | Some('k') => 1_000f64,
        Some('M') => 1_000f64.powi(2),
        Some('G') => 1_000f64.powi(3),
        Some('T') => 1_000f64.powi(4),
        Some('P') => 1_000f64.powi(5),
        _ => 1f64,
    };
    (value * mult) as u64
}

/// Read `efibootmgr -v`. Understands `BootCurrent:`, `BootOrder:` and `BootNNNN* Label<TAB>HD(..)/File(\path)`.
pub fn parse_efibootmgr(text: &str) -> (Vec<EfiEntry>, BootOrder) {
    let mut entries = Vec::new();
    let mut order = BootOrder::default();
    for raw in text.lines() {
        let line = raw.trim_end();
        if let Some(rest) = line.strip_prefix("BootCurrent:") {
            let id = rest.trim().split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("").to_string();
            if !id.is_empty() {
                order.current = Some(id);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("BootOrder:") {
            order.order = rest
                .split(',')
                .map(|s| s.trim().trim_start_matches("0x").to_string())
                .filter(|s| !s.is_empty())
                .collect();
            continue;
        }
        // Boot0003* sankasi	HD(1,GPT,...)/File(\EFI\sankasi\shimx64.efi)
        let Some(head) = line.strip_prefix("Boot") else { continue };
        let Some((num, rest)) = head.split_once('*') else { continue };
        let id = num.trim().to_string();
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        // the label is separated from the device description by a tab (efibootmgr) or by the description itself
        let cut = rest.find("HD(").unwrap_or(rest.len());
        let (label, tail) = (rest[..cut].trim().to_string(), rest[cut..].to_string());
        let file = efi_file(&tail);
        let device = hd_device(&tail);
        let current = order.current.as_deref() == Some(id.as_str());
        entries.push(EfiEntry { id, label, device, file, current });
    }
    // BootOrder may be printed before BootCurrent; mark `current` once more now that both are known.
    if let Some(cur) = order.current.clone() {
        for e in entries.iter_mut() {
            e.current = e.id == cur;
        }
    }
    (entries, order)
}

/// The `/File(...)` part of an entry's description, with backslashes kept as the firmware prints them.
fn efi_file(tail: &str) -> String {
    let Some(start) = tail.find("/File(") else { return String::new() };
    let rest = &tail[start + "/File(".len()..];
    match rest.find(')') {
        Some(end) => rest[..end].to_string(),
        None => String::new(),
    }
}

/// The `HD(n,GPT,serial,start,size)` device hint of an entry: `/dev/sda1` when `n` is 1.
fn hd_device(tail: &str) -> String {
    let Some(start) = tail.find("HD(") else { return String::new() };
    let rest = &tail[start + 3..];
    let Some(end) = rest.find(')') else { return String::new() };
    let args: Vec<&str> = rest[..end].split(',').collect();
    let number: u32 = args.first().and_then(|s| s.parse().ok()).unwrap_or(0);
    match number {
        0 => String::new(),
        n => format!("/dev/sda{n}"),
    }
}

/// Probe the machine: the disk Sankasi runs from, its partitions and the firmware's entries.
pub fn probe(runner: &dyn Runner) -> DiskLayout {
    let mut layout = DiskLayout::default();
    let root = read_root_source(runner);
    match root {
        Ok(source) => {
            layout.disk = root_disk(&source);
            layout.root_device = source;
        }
        Err(e) => layout.error = Some(format!("could not read the root device: {e}")),
    }
    if !layout.disk.is_empty() {
        let ls = runner.run("lsblk", &["-b", "-o", "NAME,SIZE,TYPE,FSTYPE,MOUNTPOINT", &format!("/dev/{}", layout.disk)]);
        match ls {
            Ok(text) => layout.partitions = parse_lsblk(&text),
            Err(e) => layout.error = Some(format!("lsblk failed: {e}")),
        }
    }
    // the root itself, when it is a partition of another disk than the one lsblk was asked about
    if !layout.root_device.is_empty() && !layout.partitions.iter().any(|p| p.dev == layout.root_device) {
        let one = runner.run(
            "lsblk",
            &["-b", "-o", "NAME,SIZE,TYPE,FSTYPE,MOUNTPOINT", &layout.root_device],
        );
        if let Ok(text) = one {
            layout.partitions.extend(parse_lsblk(&text));
        }
    }
    layout.encrypted = layout.root_device.starts_with("/dev/mapper/")
        || layout.partitions.iter().any(|p| p.fstype == "crypto_LUKS" && p.dev == layout.root_device)
        || layout.partitions.iter().any(|p| p.fstype == "crypto_LUKS");
    layout.luks_device = if layout.encrypted {
        layout
            .partitions
            .iter()
            .find(|p| p.fstype == "crypto_LUKS")
            .map(|p| p.dev.clone())
            .or_else(|| layout.root_device.starts_with("/dev/mapper/").then(|| layout.root_device.clone()))
    } else {
        None
    };
    layout.esp_mount = layout.partitions.iter().find_map(|p| {
        (p.fstype == "vfat" && !p.mountpoint.is_empty()).then(|| p.mountpoint.clone())
    });
    layout.uefi = std::path::Path::new("/sys/firmware/efi/efivars").exists();
    let efi = runner.run("efibootmgr", &["-v"]);
    match efi {
        Ok(text) => {
            let (entries, order) = parse_efibootmgr(&text);
            layout.entries = entries;
            layout.order = order;
        }
        Err(e) => {
            // a BIOS machine has no efibootmgr; that is not an error worth refusing over, but it is recorded
            log::debug!("efibootmgr: {e}");
            if layout.uefi {
                layout.error = Some(format!("efibootmgr failed: {e}"));
            }
        }
    }
    layout
}

/// `findmnt -no SOURCE /` — the root's source device.
fn read_root_source(runner: &dyn Runner) -> io::Result<String> {
    let out = runner.run("findmnt", &["-n", "-o", "SOURCE", "/"])?;
    let source = out.trim().to_string();
    if source.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "findmnt printed nothing"));
    }
    Ok(source)
}

/// The disk a root device belongs to: the leading name and number of `/dev/sda3` is `sda`, `/dev/nvme0n1p2` is `nvme0n1`.
pub fn root_disk(source: &str) -> String {
    let name = Partition::kernel_name(source);
    // nvme0n1p2 -> nvme0n1 ; mmcblk0p1 -> mmcblk0 ; sda3 -> sda
    let mut trimmed = name.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
    if trimmed.ends_with('p') && name != trimmed {
        trimmed.pop();
    }
    if trimmed.is_empty() {
        name
    } else {
        trimmed
    }
}
//! BL10045: manual partitioning as a plan. The screen edits the plan; nothing on the disk changes until the install starts, when the engine does what
//! the plan says in one call of `sgdisk`: first the deletions, then the new partitions, each at the exact place the screen showed.
use crate::layout::MountSpec;

pub const MIB: u64 = 1 << 20;
pub const GIB: u64 = 1 << 30;
/// The EFI system partition the guidance asks for, and the least that is accepted (Windows makes one of 100 MB, and it can be shared).
pub const EFI_SIZE: u64 = 512 * MIB;
pub const EFI_LEAST: u64 = 96 * MIB;
/// The least a root partition is accepted with: what the whole-disk install asks for.
pub const ROOT_LEAST: u64 = 20 * GIB;
/// A gap smaller than this is alignment, not free space.
const GAP_LEAST: u64 = 8 * MIB;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    None,
    Root,
    Efi,
    Home,
    Swap,
}

impl Use {
    pub const ALL: [Use; 5] = [Use::None, Use::Root, Use::Efi, Use::Home, Use::Swap];
    pub fn label(self) -> &'static str {
        match self {
            Use::None => "Not used",
            Use::Root => "Sankasi system (/)",
            Use::Efi => "Startup (/boot/efi)",
            Use::Home => "Your files (/home)",
            Use::Swap => "Swap",
        }
    }
    pub fn mount(self) -> &'static str {
        match self {
            Use::None => "",
            Use::Root => "/",
            Use::Efi => "/boot/efi",
            Use::Home => "/home",
            Use::Swap => "swap",
        }
    }
    /// The formats that can do this job, the usual one first.
    pub fn formats(self) -> &'static [&'static str] {
        match self {
            Use::Efi => &["vfat"],
            Use::Swap => &["swap"],
            _ => &["ext4", "btrfs"],
        }
    }
    fn type_code(self) -> &'static str {
        match self {
            Use::Efi => "EF00",
            Use::Swap => "8200",
            _ => "8300",
        }
    }
}

pub fn format_label(fs: &str) -> String {
    match fs {
        "vfat" => "FAT32".into(),
        "ntfs" => "NTFS".into(),
        "swap" => "Swap".into(),
        "btrfs" => "Btrfs".into(),
        "" => "\u{2013}".into(),
        other => other.into(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// The device of a partition that is on the disk; None for one the plan adds.
    pub dev: Option<String>,
    /// The number of a new partition in the plan (1, 2, ...): its name on the disk is made of it.
    pub new: u32,
    pub name: String,
    pub start: u64,
    pub size: u64,
    pub fs: String,
    pub usage: Use,
    /// A new file system is made (what was there is lost).
    pub format: bool,
}

/// A row of the list: a partition (its index) or free space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Part(usize),
    Free { start: u64, size: u64 },
}

/// What the engine does to the partition table before it formats anything.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TableChange {
    /// Names this plan's partitions on the disk, so a resumed install finds its own and never another install's.
    pub token: String,
    pub delete: Vec<u32>,
    /// (number in the plan, first byte, size, type code)
    pub create: Vec<(u32, u64, u64, String)>,
}

impl TableChange {
    pub fn is_empty(&self) -> bool {
        self.delete.is_empty() && self.create.is_empty()
    }
    pub fn label(&self, n: u32) -> String {
        format!("sankasi-{}-{n}", self.token)
    }
    /// The arguments of the one `sgdisk` call. `sector` is the disk's logical sector size.
    pub fn sgdisk_args(&self, disk: &str, sector: u64) -> Vec<String> {
        let mut a: Vec<String> = self.delete.iter().map(|n| format!("--delete={n}")).collect();
        for (n, start, size, code) in &self.create {
            // number 0: the first free number, which the options after it that say 0 mean too
            a.push(format!("--new=0:{}:{}", start / sector, (start + size) / sector - 1));
            a.push(format!("--typecode=0:{code}"));
            a.push(format!("--change-name=0:{}", self.label(*n)));
        }
        a.push(disk.to_string());
        a
    }
}

/// The sheet that adds or edits a partition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    /// The partition being edited; None when adding.
    pub part: Option<usize>,
    /// Where a new partition (or the new size of one) may lie.
    pub start: u64,
    pub room: u64,
    pub size: u64,
    /// What is in the size field (GB).
    pub size_text: String,
    /// The size a new partition had before "EFI" made it small: another use gets it back.
    pub size_before: Option<u64>,
    pub usage: Use,
    pub fs: String,
    pub erase: bool,
    /// The open pop-up: 0 use, 1 format.
    pub popup: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Plan {
    pub disk: String,
    pub disk_size: u64,
    pub parts: Vec<Part>,
    pub deleted: Vec<Part>,
    pub selected: usize,
    pub sheet: Option<Sheet>,
    /// Partitions can be added and deleted: the disk has a GUID partition table.
    pub editable: bool,
    next_new: u32,
}

/// GB with one decimal where it is needed, as the size field shows it.
pub fn gb_text(bytes: u64) -> String {
    let v = bytes as f64 / 1e9;
    let t = format!("{v:.1}");
    t.strip_suffix(".0").map(String::from).unwrap_or(t)
}

impl Plan {
    pub fn new(disk: &str, disk_size: u64, mut parts: Vec<Part>, editable: bool) -> Self {
        parts.sort_by_key(|p| p.start);
        Self { disk: disk.into(), disk_size, parts, editable, next_new: 1, ..Default::default() }
    }

    /// Partitions and free space, in the order they lie on the disk.
    pub fn slots(&self) -> Vec<Slot> {
        let mut out = Vec::new();
        let mut at = MIB;
        // the last MiB holds the table's second copy
        let end = self.disk_size.saturating_sub(MIB);
        for (i, p) in self.parts.iter().enumerate() {
            let from = at.div_ceil(MIB) * MIB;
            if p.start >= from + GAP_LEAST {
                out.push(Slot::Free { start: from, size: (p.start - from) / MIB * MIB });
            }
            out.push(Slot::Part(i));
            at = at.max(p.start + p.size);
        }
        let from = at.div_ceil(MIB) * MIB;
        if end >= from + GAP_LEAST {
            out.push(Slot::Free { start: from, size: (end - from) / MIB * MIB });
        }
        out
    }

    pub fn current(&self) -> Option<Slot> {
        self.slots().get(self.selected).copied()
    }

    pub fn find(&self, u: Use) -> Option<&Part> {
        self.parts.iter().find(|p| p.usage == u)
    }

    /// Add is offered on free space: the chosen one, else the largest.
    pub fn free_to_use(&self) -> Option<(u64, u64)> {
        if !self.editable {
            return None;
        }
        if let Some(Slot::Free { start, size }) = self.current() {
            return Some((start, size));
        }
        self.slots().into_iter().filter_map(|s| if let Slot::Free { start, size } = s { Some((start, size)) } else { None }).max_by_key(|f| f.1)
    }

    /// Open the sheet for a new partition. What it proposes is what is still missing: the EFI partition, then root.
    pub fn open_add(&mut self) -> bool {
        let Some((start, room)) = self.free_to_use() else { return false };
        let usage = if self.find(Use::Efi).is_none() { Use::Efi } else if self.find(Use::Root).is_none() { Use::Root } else if self.find(Use::Home).is_none() { Use::Home } else { Use::None };
        let size = if usage == Use::Efi { EFI_SIZE.min(room) } else { room };
        self.selected = self.slots().iter().position(|s| matches!(s, Slot::Free { start: f, .. } if *f == start)).unwrap_or(self.selected);
        self.sheet = Some(Sheet { part: None, start, room, size, size_text: gb_text(size), size_before: None, usage, fs: usage.formats()[0].into(), erase: true, popup: None });
        true
    }

    /// Open the sheet for the chosen partition. The size of one that is on the disk stays; a new one can grow into the space behind it.
    pub fn open_edit(&mut self) -> bool {
        let Some(Slot::Part(i)) = self.current() else { return false };
        let p = &self.parts[i];
        let next = self.parts.iter().map(|q| q.start).filter(|s| *s > p.start).min().unwrap_or(self.disk_size.saturating_sub(MIB));
        let room = if p.dev.is_some() { p.size } else { (next - p.start) / MIB * MIB };
        self.sheet = Some(Sheet { part: Some(i), start: p.start, room, size: p.size, size_text: gb_text(p.size), size_before: None, usage: p.usage, fs: p.fs.clone(), erase: p.format, popup: None });
        true
    }

    /// Delete the chosen partition from the plan.
    pub fn remove(&mut self) -> bool {
        let Some(Slot::Part(i)) = self.current().filter(|_| self.editable) else { return false };
        let p = self.parts.remove(i);
        if p.dev.is_some() {
            self.deleted.push(p);
        }
        self.selected = self.selected.min(self.slots().len().saturating_sub(1));
        true
    }

    pub fn can_remove(&self) -> bool {
        self.editable && matches!(self.current(), Some(Slot::Part(_)))
    }

    /// The sheet's use changed: the format that goes with it, and whether the partition must be erased for it.
    pub fn sheet_use(&mut self, u: Use) {
        let kept = self.sheet.as_ref().and_then(|s| s.part).map(|i| self.parts[i].clone()).filter(|p| p.dev.is_some());
        let Some(s) = self.sheet.as_mut() else { return };
        s.usage = u;
        s.popup = None;
        if u == Use::None {
            if let Some(p) = kept {
                (s.fs, s.erase) = (p.fs, false);
                return;
            }
        }
        match kept {
            // a file system that already fits can be kept, and the EFI partition of another system is
            Some(p) if u.formats().contains(&p.fs.as_str()) => {
                s.fs = p.fs;
                s.erase = u == Use::Root;
            }
            _ => {
                s.fs = u.formats()[0].into();
                s.erase = true;
            }
        }
        if s.part.is_none() {
            let size = if u == Use::Efi {
                s.size_before.get_or_insert(s.size);
                Some(EFI_SIZE.min(s.room))
            } else {
                s.size_before.take()
            };
            if let Some(size) = size {
                s.size = size;
                s.size_text = gb_text(size);
            }
        }
    }

    pub fn sheet_fs(&mut self, fs: &str) {
        let kept = self.sheet.as_ref().and_then(|s| s.part).and_then(|i| self.parts[i].dev.is_some().then(|| self.parts[i].fs.clone()));
        if let Some(s) = self.sheet.as_mut() {
            s.popup = None;
            s.fs = fs.into();
            if kept.is_some_and(|k| k != fs) {
                s.erase = true;
            }
        }
    }

    /// The slider: `v` of 0..1 of the room.
    pub fn sheet_fraction(&mut self, v: f64) {
        if let Some(s) = self.sheet.as_mut().filter(|s| s.resizable(&self.parts)) {
            s.size = ((s.room as f64 * v.clamp(0.0, 1.0)) as u64 / MIB * MIB).clamp(MIB.min(s.room), s.room);
            s.size_text = gb_text(s.size);
        }
    }

    /// The size field, as typed (GB).
    pub fn sheet_size_typed(&mut self) {
        if let Some(s) = self.sheet.as_mut() {
            if let Ok(v) = s.size_text.trim().parse::<f64>() {
                // the last tenth of a GB that rounding shows but the disk does not have
                let want = (v.max(0.0) * 1e9) as u64;
                s.size = if want > s.room && want - s.room < 60_000_000 { s.room } else { want / MIB * MIB };
            } else {
                s.size = 0;
            }
        }
    }

    /// Why the sheet cannot be accepted.
    pub fn sheet_error(&self) -> Option<String> {
        let s = self.sheet.as_ref()?;
        if s.size > s.room {
            return Some(format!("Only {} GB is free here.", gb_text(s.room)));
        }
        let least = match s.usage {
            Use::Root => ROOT_LEAST,
            Use::Efi => EFI_LEAST,
            _ => 10 * MIB,
        };
        if s.size < least {
            return Some(match s.usage {
                Use::Root => "The Sankasi system needs at least 22 GB.".into(),
                Use::Efi => "The startup partition needs at least 0.1 GB; 0.5 GB is best.".into(),
                _ => "Enter a size in GB.".into(),
            });
        }
        if s.usage != Use::None && self.parts.iter().enumerate().any(|(i, p)| Some(i) != s.part && p.usage == s.usage) {
            return Some(format!("Another partition is already used for {}.", s.usage.label()));
        }
        None
    }

    /// Put the sheet's choices in the plan. False while something is wrong with them.
    pub fn accept(&mut self) -> bool {
        if self.sheet.is_none() || self.sheet_error().is_some() {
            return false;
        }
        let Some(s) = self.sheet.take() else { return false };
        let start = match s.part {
            Some(i) => {
                let p = &mut self.parts[i];
                (p.usage, p.fs) = (s.usage, s.fs);
                p.format = p.dev.is_none() || s.erase;
                if p.dev.is_none() {
                    p.size = s.size;
                    p.name = new_name(s.usage);
                }
                p.start
            }
            None => {
                let new = self.next_new;
                self.next_new += 1;
                self.parts.push(Part { dev: None, new, name: new_name(s.usage), start: s.start, size: s.size, fs: s.fs, usage: s.usage, format: true });
                self.parts.sort_by_key(|p| p.start);
                s.start
            }
        };
        self.selected = self.slots().iter().position(|x| matches!(x, Slot::Part(i) if self.parts[*i].start == start)).unwrap_or(0);
        true
    }

    /// What still has to be done before the plan can be installed.
    pub fn missing(&self) -> Option<&'static str> {
        match (self.find(Use::Efi), self.find(Use::Root)) {
            (None, _) => Some("Choose a startup partition (EFI, 512 MB)."),
            (_, None) => Some("Choose a partition for the Sankasi system (/)."),
            (_, Some(p)) if p.size < ROOT_LEAST => Some("The partition for the Sankasi system needs at least 22 GB."),
            _ => None,
        }
    }

    /// The partitions whose contents are lost, by name.
    pub fn losses(&self) -> Vec<String> {
        self.deleted.iter().chain(self.parts.iter().filter(|p| p.dev.is_some() && p.format)).map(|p| format!("{} ({})", p.name, crate::setup::size_words(p.size))).collect()
    }

    pub fn specs(&self) -> Vec<MountSpec> {
        self.parts
            .iter()
            .filter(|p| p.usage != Use::None)
            .map(|p| MountSpec { dev: p.dev.clone().unwrap_or_else(|| format!("new:{}", p.new)), mnt: p.usage.mount().into(), fs: p.fs.clone(), format: p.format })
            .collect()
    }

    pub fn table(&self, token: &str) -> TableChange {
        TableChange {
            token: token.into(),
            delete: self.deleted.iter().filter_map(|p| crate::layout::partition_number(p.dev.as_deref()?)).collect(),
            create: self.parts.iter().filter(|p| p.dev.is_none()).map(|p| (p.new, p.start, p.size, p.usage.type_code().to_string())).collect(),
        }
    }
}

impl Sheet {
    /// Only a partition the plan adds has a size to choose.
    pub fn resizable(&self, parts: &[Part]) -> bool {
        self.part.is_none_or(|i| parts[i].dev.is_none())
    }
}

fn new_name(u: Use) -> String {
    match u {
        Use::Root => "Sankasi",
        Use::Efi => "Startup",
        Use::Home => "Your files",
        Use::Swap => "Swap",
        Use::None => "New partition",
    }
    .into()
}

/// The name a partition is shown by: the system on it, its label, or what its type says it is.
pub fn part_name(os: Option<String>, label: &str, type_name: &str) -> String {
    os.or_else(|| (!label.trim().is_empty()).then(|| label.trim().to_string())).unwrap_or_else(|| match type_name {
        "EFI System" => "EFI system".into(),
        "Microsoft reserved" => "Windows reserved".into(),
        "Windows recovery environment" => "Windows recovery".into(),
        "Microsoft basic data" => "Data".into(),
        "Linux filesystem" => "Linux".into(),
        "Linux swap" => "Swap".into(),
        _ => "Partition".into(),
    })
}

/// The partitions of `disk` from `lsblk -J -b -o NAME,TYPE,START,SIZE,FSTYPE,LABEL,PARTTYPENAME,PTTYPE` (START is in 512-byte units).
pub fn from_lsblk(disk: &str, disk_size: u64, json: &str, oses: &[crate::state::DetectedOs]) -> Option<Plan> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let root = v["blockdevices"].as_array()?.first()?;
    let num = |x: &serde_json::Value| x.as_u64().or_else(|| x.as_str().and_then(|s| s.parse().ok())).unwrap_or(0);
    let text = |x: &serde_json::Value| x.as_str().unwrap_or("").to_string();
    let parts = root["children"].as_array().cloned().unwrap_or_default().iter().filter(|c| c["type"] == "part").map(|c| {
        let dev = format!("/dev/{}", text(&c["name"]));
        let os = oses.iter().find(|o| o.partition == dev).map(|o| o.display_name());
        Part { name: part_name(os, &text(&c["label"]), &text(&c["parttypename"])), dev: Some(dev), new: 0, start: num(&c["start"]) * 512, size: num(&c["size"]), fs: text(&c["fstype"]), usage: Use::None, format: false }
    }).collect();
    // BL10054: a blank disk (no table: pttype null) is as free as a GPT one; sgdisk writes a new GPT when it adds the partitions.
    // Only an MBR (dos) disk stays read-only.
    let table = text(&root["pttype"]);
    Some(Plan::new(disk, disk_size, parts, table == "gpt" || table.is_empty()))
}

/// Read the partitions of a disk (nothing is written).
pub fn read(disk: &crate::state::DiskInfo) -> Option<Plan> {
    let out = std::process::Command::new("lsblk").args(["-J", "-b", "-o", "NAME,TYPE,START,SIZE,FSTYPE,LABEL,PARTTYPENAME,PTTYPE", &disk.device]).output().ok()?;
    from_lsblk(&disk.device, disk.size_bytes, &String::from_utf8_lossy(&out.stdout), &disk.detected_oses)
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{"blockdevices":[{"name":"nvme0n1","type":"disk","start":null,"size":512110190592,"fstype":null,"label":null,"parttypename":null,"pttype":"gpt","children":[
        {"name":"nvme0n1p1","type":"part","start":2048,"size":104857600,"fstype":"vfat","label":null,"parttypename":"EFI System","pttype":"gpt"},
        {"name":"nvme0n1p2","type":"part","start":206848,"size":322122547200,"fstype":"ntfs","label":null,"parttypename":"Microsoft basic data","pttype":"gpt"}]}]}"#;

    /// BL10054: the VM's blank virtio disk: no table, no partitions. Add offers the EFI partition, then root, in the whole disk.
    #[test]
    fn a_blank_disk_can_be_partitioned() {
        let blank = r#"{"blockdevices":[{"name":"vda","type":"disk","start":null,"size":42949672960,"fstype":null,"label":null,"parttypename":null,"pttype":null}]}"#;
        let mut p = from_lsblk("/dev/vda", 40 * GIB, blank, &[]).unwrap();
        assert!(p.editable && p.parts.is_empty());
        let (start, size) = p.free_to_use().expect("the whole disk is free");
        assert_eq!(start, MIB);
        assert!(size > 39 * GIB, "{size}");
        assert!(p.open_add(), "Add is offered");
        // an MBR disk still is not
        let dos = blank.replace("\"pttype\":null", "\"pttype\":\"dos\"");
        assert!(!from_lsblk("/dev/vda", 40 * GIB, &dos, &[]).unwrap().editable);
    }

    fn plan() -> Plan {
        let os = crate::state::DetectedOs { name: "Windows 11".into(), partition: "/dev/nvme0n1p2".into(), size_bytes: 300 * GIB };
        from_lsblk("/dev/nvme0n1", 512_110_190_592, JSON, &[os]).unwrap()
    }

    #[test]
    fn the_disk_is_read_with_its_free_space() {
        let p = plan();
        assert_eq!((p.parts[0].name.as_str(), p.parts[1].name.as_str()), ("EFI system", "Windows 11"));
        let s = p.slots();
        assert_eq!(s.len(), 3);
        let Slot::Free { start, size } = s[2] else { panic!("{s:?}") };
        assert_eq!(start, p.parts[1].start + p.parts[1].size);
        assert!(start + size <= p.disk_size - MIB && size > 189 * GIB / 2);
    }

    #[test]
    fn adding_proposes_what_is_missing_and_stays_inside_the_free_space() {
        let mut p = plan();
        assert_eq!(p.missing(), Some("Choose a startup partition (EFI, 512 MB)."));
        // the EFI partition of Windows is shared, not erased
        p.selected = 0;
        assert!(p.open_edit());
        p.sheet_use(Use::Efi);
        assert!(!p.sheet.as_ref().unwrap().erase);
        assert!(p.accept());
        assert!(p.open_add());
        assert_eq!(p.sheet.as_ref().unwrap().usage, Use::Root);
        p.sheet.as_mut().unwrap().size_text = "900".into();
        p.sheet_size_typed();
        assert!(p.sheet_error().unwrap().starts_with("Only"));
        assert!(!p.accept());
        p.sheet_fraction(0.5);
        assert!(p.accept());
        assert_eq!(p.missing(), None);
        assert!(p.losses().is_empty(), "nothing of Windows is lost");
        assert_eq!(p.slots().len(), 4, "the rest is still free");
    }

    #[test]
    fn the_table_change_is_one_exact_call() {
        let mut p = plan();
        p.selected = 1;
        assert!(p.remove());
        assert_eq!(p.losses(), ["Windows 11 (322 GB)"]);
        p.selected = 0;
        p.open_edit();
        p.sheet_use(Use::Efi);
        p.accept();
        p.open_add();
        assert!(p.accept());
        let root = p.find(Use::Root).unwrap().clone();
        let a = p.table("ab12").sgdisk_args("/dev/nvme0n1", 512);
        assert_eq!(a, ["--delete=2".to_string(), format!("--new=0:{}:{}", root.start / 512, (root.start + root.size) / 512 - 1), "--typecode=0:8300".into(), "--change-name=0:sankasi-ab12-1".into(), "/dev/nvme0n1".into()]);
        let specs = p.specs();
        assert_eq!((specs[0].dev.as_str(), specs[0].format), ("/dev/nvme0n1p1", false));
        assert_eq!((specs[1].dev.as_str(), specs[1].format), ("new:1", true));
    }

    #[test]
    fn partitions_never_overlap_whatever_is_added() {
        let mut p = plan();
        for v in [0.2, 0.4, 0.9, 1.0] {
            if p.open_add() {
                p.sheet_use(Use::None);
                p.sheet_fraction(v);
                assert!(p.accept(), "{:?}", p.sheet_error());
            }
        }
        for w in p.parts.windows(2) {
            assert!(w[0].start + w[0].size <= w[1].start, "{w:?}");
        }
        assert!(p.parts.last().is_some_and(|l| l.start + l.size <= p.disk_size - MIB));
    }

    #[test]
    fn an_old_partition_table_is_not_edited() {
        let mut p = from_lsblk("/dev/sda", 1 << 40, &JSON.replace("\"gpt\"", "\"dos\""), &[]).unwrap();
        assert!(!p.editable && !p.open_add() && !p.remove());
        assert!(p.open_edit(), "what is there can still be used");
    }

    #[test]
    fn a_file_system_that_does_not_fit_the_use_is_made_anew() {
        let mut p = plan();
        p.selected = 1;
        p.open_edit();
        p.sheet_use(Use::Root);
        let s = p.sheet.as_ref().unwrap();
        assert!(s.erase && s.fs == "ext4");
        p.sheet_use(Use::None);
        let s = p.sheet.as_ref().unwrap();
        assert!(!s.erase && s.fs == "ntfs", "not used: left as it is");
    }
}

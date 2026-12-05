//! BL1671: mount info (files-browser-ux.txt p.19, Mounts: findmnt / lsblk). A typed adapter over
//! `/proc/self/mountinfo` gives every file and folder its volume provenance (device, filesystem, mount point,
//! mount options, read-only flag, removable) without running `findmnt` or `lsblk`. The Properties dialog and the
//! sidebar tooltip show the same one-line summary.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    pub id: u32,
    pub major_minor: String,
    /// The directory inside the source filesystem that is mounted (not "/" for a bind mount).
    pub root: String,
    pub mount_point: PathBuf,
    pub options: Vec<String>,
    pub fstype: String,
    pub source: String,
    pub super_options: Vec<String>,
}

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() + 0 && b[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c)) {
            let v = (b[i + 1] - b'0') as u32 * 64 + (b[i + 2] - b'0') as u32 * 8 + (b[i + 3] - b'0') as u32;
            out.push(v as u8);
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Mount {
    /// Parse one mountinfo line: `36 35 98:0 /mnt1 /mnt2 rw,noatime master:1 - ext3 /dev/root rw,errors=continue`.
    pub fn parse(line: &str) -> Option<Mount> {
        let f: Vec<&str> = line.split(' ').collect();
        let dash = f.iter().position(|x| *x == "-")?;
        if dash < 6 || f.len() < dash + 4 {
            return None;
        }
        Some(Mount {
            id: f[0].parse().ok()?,
            major_minor: f[2].to_string(),
            root: unescape(f[3]),
            mount_point: PathBuf::from(unescape(f[4])),
            options: f[5].split(',').map(String::from).collect(),
            fstype: f[dash + 1].to_string(),
            source: unescape(f[dash + 2]),
            super_options: f[dash + 3].split(',').map(String::from).collect(),
        })
    }

    /// Mounted read-only: either the mount or the filesystem says so.
    pub fn read_only(&self) -> bool {
        self.options.iter().any(|o| o == "ro") || self.super_options.iter().any(|o| o == "ro")
    }

    pub fn is_bind(&self) -> bool {
        self.root != "/" && !matches!(self.fstype.as_str(), "tmpfs" | "proc" | "sysfs" | "devtmpfs" | "cgroup2" | "overlay")
    }

    pub fn is_network(&self) -> bool {
        matches!(self.fstype.as_str(), "nfs" | "nfs4" | "cifs" | "smb3" | "smbfs" | "sshfs" | "fuse.sshfs" | "davfs" | "9p" | "ceph" | "glusterfs")
    }
}

/// What the volume under a path is, ready to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    pub device: String,
    pub filesystem: String,
    pub mount_point: PathBuf,
    pub options: String,
    pub read_only: bool,
    pub removable: bool,
    /// "bind mount of /srv/data", "network share" or "" for an ordinary volume.
    pub note: String,
}

impl Volume {
    /// The summary shown in Properties and in the sidebar tooltip.
    pub fn summary(&self) -> String {
        let mut s = format!("{} \u{b7} {} \u{b7} mounted at {} \u{b7} {}", self.device, self.filesystem, self.mount_point.display(), if self.read_only { "read-only" } else { "read-write" });
        if self.removable {
            s.push_str(" \u{b7} removable");
        }
        if !self.note.is_empty() {
            s.push_str(&format!(" \u{b7} {}", self.note));
        }
        s
    }

    /// The labelled lines of the Properties volume section.
    pub fn rows(&self) -> Vec<(&'static str, String)> {
        vec![
            ("DEVICE", self.device.clone()),
            ("FILESYSTEM", self.filesystem.clone()),
            ("MOUNT POINT", self.mount_point.display().to_string()),
            ("MOUNT OPTIONS", self.options.clone()),
            ("ACCESS", if self.read_only { "Read-only".into() } else { "Read-write".into() }),
            ("REMOVABLE", if self.removable { "Yes".into() } else { "No".into() }),
        ]
    }
}

#[derive(Clone)]
pub struct Mounts {
    list: Vec<Mount>,
    sys: PathBuf,
}

impl Mounts {
    pub fn from_text(text: &str, sys: PathBuf) -> Mounts {
        Mounts { list: text.lines().filter_map(Mount::parse).collect(), sys }
    }

    pub fn live() -> Mounts {
        let text = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
        Mounts::from_text(&text, PathBuf::from("/sys"))
    }

    pub fn all(&self) -> &[Mount] {
        &self.list
    }

    /// The mount holding `path`: the deepest mount point that is a prefix, the later of equals (it covers the earlier).
    pub fn mount_for(&self, path: &Path) -> Option<&Mount> {
        self.list.iter().filter(|m| path.starts_with(&m.mount_point)).max_by_key(|m| (m.mount_point.components().count(), self.index_of(m)))
    }

    fn index_of(&self, m: &Mount) -> u64 {
        self.list.iter().position(|x| x == m).unwrap_or(0) as u64
    }

    /// Whether the block device `maj:min` (or the disk a partition belongs to) is flagged removable in sysfs.
    fn removable(&self, maj_min: &str) -> bool {
        let dev = self.sys.join("dev/block").join(maj_min);
        let Ok(real) = std::fs::canonicalize(&dev) else { return false };
        let read = |p: &Path| std::fs::read_to_string(p.join("removable")).ok().map(|s| s.trim() == "1");
        // a partition has no `removable` of its own: ask the disk above it
        read(&real).or_else(|| real.parent().and_then(read)).unwrap_or(false)
    }

    pub fn volume_for(&self, path: &Path) -> Option<Volume> {
        let m = self.mount_for(path)?;
        let note = if m.is_bind() && !m.is_network() {
            format!("bind mount of {}", m.root)
        } else if m.is_network() {
            "network share".into()
        } else {
            String::new()
        };
        Some(Volume {
            device: m.source.clone(),
            filesystem: m.fstype.clone(),
            mount_point: m.mount_point.clone(),
            options: m.options.join(","),
            read_only: m.read_only(),
            removable: self.removable(&m.major_minor),
            note,
        })
    }
}

thread_local! {
    static CACHE: std::cell::RefCell<Option<(std::time::Instant, Mounts)>> = const { std::cell::RefCell::new(None) };
}

/// The volume under `path` from the live mount table (re-read at most every two seconds).
pub fn volume(path: &Path) -> Option<Volume> {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.as_ref().is_none_or(|(t, _)| t.elapsed().as_secs() >= 2) {
            *c = Some((std::time::Instant::now(), Mounts::live()));
        }
        c.as_ref().and_then(|(_, m)| m.volume_for(path))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = "\
22 1 259:2 / / rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw,errors=remount-ro\n\
23 22 0:21 / /run rw,nosuid,nodev shared:5 - tmpfs tmpfs rw,size=1620344k,mode=755\n\
40 22 259:2 /srv/data /data rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw,errors=remount-ro\n\
41 22 8:17 / /media/me/USB\\040DRIVE ro,nosuid,nodev,relatime shared:80 - vfat /dev/sdb1 ro,fmask=0022,dmask=0022\n\
42 22 0:50 / /mnt/share rw,relatime shared:90 - nfs4 server:/export/files rw,vers=4.2,proto=tcp\n\
43 22 259:2 / /home/me/Documents/overlay rw,relatime - ext4 /dev/nvme0n1p2 rw\n";

    fn db(sys: &Path) -> Mounts {
        Mounts::from_text(FIXTURE, sys.to_path_buf())
    }

    #[test]
    fn parses_bind_read_only_tmpfs_and_nfs_fixture_lines() {
        let d = tempfile::tempdir().unwrap();
        let m = db(d.path());
        assert_eq!(m.all().len(), 6);
        let v = m.volume_for(Path::new("/run/user/1000/x")).unwrap();
        assert_eq!((v.device.as_str(), v.filesystem.as_str(), v.read_only), ("tmpfs", "tmpfs", false));
        assert_eq!(v.mount_point, Path::new("/run"));
        assert_eq!(v.options, "rw,nosuid,nodev");
        assert_eq!(v.summary(), "tmpfs \u{b7} tmpfs \u{b7} mounted at /run \u{b7} read-write");
        let bind = m.volume_for(Path::new("/data/reports/q1.pdf")).unwrap();
        assert_eq!(bind.note, "bind mount of /srv/data");
        assert_eq!(bind.device, "/dev/nvme0n1p2");
        let ro = m.volume_for(Path::new("/media/me/USB DRIVE/photo.jpg")).unwrap();
        assert!(ro.read_only, "ro option on the mount");
        assert_eq!((ro.filesystem.as_str(), ro.device.as_str()), ("vfat", "/dev/sdb1"));
        assert_eq!(ro.mount_point, Path::new("/media/me/USB DRIVE"), "octal escapes decode");
        let nfs = m.volume_for(Path::new("/mnt/share/a")).unwrap();
        assert_eq!((nfs.filesystem.as_str(), nfs.device.as_str(), nfs.note.as_str()), ("nfs4", "server:/export/files", "network share"));
        let root = m.volume_for(Path::new("/etc/hostname")).unwrap();
        assert_eq!(root.mount_point, Path::new("/"));
        assert_eq!(root.summary(), "/dev/nvme0n1p2 \u{b7} ext4 \u{b7} mounted at / \u{b7} read-write");
        // a mount that covers another at the same place wins
        assert_eq!(m.mount_for(Path::new("/home/me/Documents/overlay/x")).unwrap().id, 43);
        assert!(Mount::parse("garbage").is_none());
    }

    #[test]
    fn removable_comes_from_sysfs_for_the_disk_or_its_partition() {
        let d = tempfile::tempdir().unwrap();
        // /sys/block/sdb/{removable,sdb1} with /sys/dev/block/8:17 -> partition dir
        let disk = d.path().join("devices/sdb");
        std::fs::create_dir_all(disk.join("sdb1")).unwrap();
        std::fs::write(disk.join("removable"), "1\n").unwrap();
        std::fs::create_dir_all(d.path().join("dev/block")).unwrap();
        std::os::unix::fs::symlink(disk.join("sdb1"), d.path().join("dev/block/8:17")).unwrap();
        let nvme = d.path().join("devices/nvme0n1");
        std::fs::create_dir_all(nvme.join("nvme0n1p2")).unwrap();
        std::fs::write(nvme.join("removable"), "0\n").unwrap();
        std::os::unix::fs::symlink(nvme.join("nvme0n1p2"), d.path().join("dev/block/259:2")).unwrap();
        let m = db(d.path());
        let usb = m.volume_for(Path::new("/media/me/USB DRIVE/x")).unwrap();
        assert!(usb.removable);
        assert!(usb.summary().ends_with("read-only \u{b7} removable"), "{}", usb.summary());
        assert!(!m.volume_for(Path::new("/etc")).unwrap().removable);
        assert_eq!(usb.rows().iter().find(|r| r.0 == "REMOVABLE").unwrap().1, "Yes");
        assert_eq!(usb.rows().iter().find(|r| r.0 == "ACCESS").unwrap().1, "Read-only");
    }

    #[test]
    fn the_live_mount_table_describes_a_temp_path_and_properties_and_sidebar_show_it() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("f.txt");
        std::fs::write(&file, "x").unwrap();
        let v = volume(&file).expect("the real mountinfo covers the temp path");
        assert!(file.starts_with(&v.mount_point), "{:?} under {:?}", file, v.mount_point);
        assert!(!v.filesystem.is_empty() && !v.device.is_empty());
        assert_eq!(v, Mounts::live().volume_for(&file).unwrap());
        // the Properties dialog for the file has the volume rows
        let mut model = crate::model::FileModel::new();
        model.navigate_to(d.path().to_str().unwrap());
        model.select_index(0);
        model.open_properties();
        let crate::dialogs::ActiveDialog::Properties(p) = model.active_dialog.as_ref().unwrap() else { panic!() };
        let rows = crate::view::properties_general_fields(p);
        for k in ["DEVICE", "FILESYSTEM", "MOUNT POINT", "MOUNT OPTIONS", "ACCESS", "REMOVABLE"] {
            assert!(rows.iter().any(|r| r.0 == k), "row {k}");
        }
        assert_eq!(rows.iter().find(|r| r.0 == "FILESYSTEM").unwrap().1, v.filesystem);
        // the sidebar tooltip for the storage row of "/" carries the same summary
        let sb = crate::sidebar::Sidebar::new();
        let tip = sb.tooltip_for_path(Path::new("/")).expect("tooltip for /");
        assert_eq!(tip, volume(Path::new("/")).unwrap().summary());
        // a folder that is itself a mount point shows its own volume
        let root_props = crate::dialogs::Properties::from_entry(&crate::model::Entry { name: "/".into(), path: "/".into(), is_dir: true, size: 0, modified: std::time::SystemTime::now(), mime: "inode/directory".into() });
        assert!(crate::view::properties_general_fields(&root_props).iter().any(|r| r.0 == "MOUNT POINT" && r.1 == "/"));
    }
}

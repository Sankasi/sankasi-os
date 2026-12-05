//! BL2135: the freedesktop Trash across volumes (files-browser-ux.txt p.12). A delete on another mounted filesystem goes to that
//! volume's own per-user Trash directory, not through a copy into the home Trash: `$topdir/.Trash/$uid` when `$topdir/.Trash`
//! exists (a real directory, not a symlink, sticky) and `$topdir/.Trash-$uid` otherwise, each holding `files/` and `info/`; the
//! `.trashinfo` records the path relative to the top directory, so the item goes back where it was wherever the volume is
//! mounted. A volume that cannot keep a Trash (FAT, exFAT, NTFS, optical media, or mounted read-only) has none: Delete there is
//! a permanent delete with a warning (`capabilities::no_trash_reason`).
use crate::mountinfo::Mounts;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

/// Filesystems that cannot hold a Trash directory with the owner-only permissions the spec asks for (no POSIX ownership or modes),
/// or that are read-only media.
pub const NO_TRASH_FS: &[&str] = &["vfat", "msdos", "exfat", "ntfs", "iso9660", "udf", "hfs", "hfsplus"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VolumeTrash {
    /// The top directory of the volume (its mount point).
    pub topdir: PathBuf,
    /// The Trash directory (holding `files/` and `info/`).
    pub base: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Home,
    Volume(VolumeTrash),
    Unsupported(String),
}

pub fn uid() -> u32 {
    // SAFETY: getuid has no preconditions
    unsafe { libc::getuid() }
}

#[cfg(test)]
thread_local! {
    static TEST_MOUNTS: std::cell::RefCell<Option<Mounts>> = const { std::cell::RefCell::new(None) };
}

/// Tests: stand a mount table in for the live one (a FAT volume, say).
#[cfg(test)]
pub fn set_test_mounts(m: Option<Mounts>) {
    TEST_MOUNTS.with(|t| *t.borrow_mut() = m);
}

thread_local! {
    static CACHE: std::cell::RefCell<Option<(std::time::Instant, Mounts)>> = const { std::cell::RefCell::new(None) };
}

/// Tests that own a Trash directory see no other volume unless they inject a mount table.
fn hermetic() -> bool {
    #[cfg(test)]
    {
        return crate::model::test_trash_base_set() && TEST_MOUNTS.with(|t| t.borrow().is_none());
    }
    #[allow(unreachable_code)]
    false
}

/// The mount table: the test one, else the live one (re-read at most every two seconds).
fn with_mounts<R>(f: impl FnOnce(&Mounts) -> R) -> R {
    #[cfg(test)]
    {
        let injected = TEST_MOUNTS.with(|t| t.borrow().clone());
        if let Some(m) = injected {
            return f(&m);
        }
    }
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.as_ref().is_none_or(|(t, _)| t.elapsed().as_secs() >= 2) {
            *c = Some((std::time::Instant::now(), Mounts::live()));
        }
        f(&c.as_ref().unwrap().1)
    })
}

fn dev_of(p: &Path) -> Option<u64> {
    std::fs::symlink_metadata(p).ok().map(|m| m.dev())
}

/// The device of the nearest existing ancestor (a Trash directory that is yet to be created).
fn nearest_dev(p: &Path) -> Option<u64> {
    p.ancestors().find_map(dev_of)
}

/// Why `path` (an item or a folder) is on a volume without a Trash, in words; None when it has one.
pub fn unsupported_reason(path: &Path, mounts: &Mounts) -> Option<String> {
    let abs = if path.is_absolute() { path.to_path_buf() } else { std::env::current_dir().ok()?.join(path) };
    let abs = std::fs::canonicalize(&abs).unwrap_or(abs);
    let m = mounts.mount_for(&abs)?;
    if NO_TRASH_FS.contains(&m.fstype.as_str()) {
        return Some(format!("This volume ({}) has no Trash, so deleted items cannot be recovered.", m.fstype));
    }
    if m.read_only() {
        return Some("This volume is read-only: nothing can be moved to a Trash there.".to_string());
    }
    None
}

pub fn unsupported_reason_live(path: &Path) -> Option<String> {
    with_mounts(|m| unsupported_reason(path, m))
}

/// The Trash directory of the volume whose top directory is `topdir`, created (owner-only) when it is not there yet.
pub fn ensure_volume_trash(topdir: &Path, uid: u32) -> std::io::Result<PathBuf> {
    let shared = topdir.join(".Trash");
    let usable_shared = std::fs::symlink_metadata(&shared).map(|m| m.is_dir() && !m.file_type().is_symlink() && m.mode() & 0o1000 != 0).unwrap_or(false);
    let base = if usable_shared { shared.join(uid.to_string()) } else { topdir.join(format!(".Trash-{uid}")) };
    for dir in [base.clone(), base.join("files"), base.join("info")] {
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Ok(base)
}

/// Where a delete of `abs` goes, given the mount table and the home Trash directory.
pub fn target(abs: &Path, mounts: &Mounts, uid: u32, home_base: &Path) -> Target {
    let (Some(item), Some(home)) = (dev_of(abs), nearest_dev(home_base)) else { return Target::Home };
    if item == home {
        return Target::Home;
    }
    if let Some(reason) = unsupported_reason(abs, mounts) {
        return Target::Unsupported(reason);
    }
    let Some(m) = mounts.mount_for(&std::fs::canonicalize(abs).unwrap_or_else(|_| abs.to_path_buf())) else { return Target::Home };
    let topdir = m.mount_point.clone();
    match ensure_volume_trash(&topdir, uid) {
        Ok(base) => Target::Volume(VolumeTrash { topdir, base }),
        // the volume cannot be written for a Trash (no permission at its top): the spec's fallback is the home Trash, by copy
        Err(_) => Target::Home,
    }
}

pub fn target_live(abs: &Path, home_base: &Path) -> Target {
    if hermetic() {
        return Target::Home;
    }
    with_mounts(|m| target(abs, m, uid(), home_base))
}

/// The Trash directory an item in a Trash's `files/` folder belongs to.
pub fn base_of(item: &Path) -> Option<PathBuf> {
    let files = item.parent()?;
    if files.file_name()? != "files" {
        return None;
    }
    files.parent().map(Path::to_path_buf)
}

/// The top directory of the volume a volume Trash directory belongs to (None for the home Trash, which has none).
pub fn topdir_of_base(base: &Path) -> Option<PathBuf> {
    let name = base.file_name()?.to_string_lossy().to_string();
    if name.starts_with(".Trash-") {
        return base.parent().map(Path::to_path_buf);
    }
    let shared = base.parent()?;
    if shared.file_name()? == ".Trash" {
        return shared.parent().map(Path::to_path_buf);
    }
    None
}

/// The Trash directories of the mounted volumes that have one for this user (excluding `home_base`).
pub fn volume_bases(mounts: &Mounts, uid: u32, home_base: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = vec![];
    for m in mounts.all() {
        if matches!(m.fstype.as_str(), "proc" | "sysfs" | "cgroup" | "cgroup2" | "devpts" | "devtmpfs" | "securityfs" | "debugfs" | "tracefs" | "configfs" | "fusectl" | "bpf" | "pstore" | "mqueue" | "hugetlbfs" | "autofs" | "binfmt_misc") {
            continue;
        }
        for base in [m.mount_point.join(".Trash").join(uid.to_string()), m.mount_point.join(format!(".Trash-{uid}"))] {
            if base != home_base && base.join("files").is_dir() && !out.contains(&base) {
                out.push(base);
            }
        }
    }
    out
}

/// The `files/` folders of every volume Trash (the Trash view lists them with the home Trash's).
pub fn volume_files_dirs() -> Vec<PathBuf> {
    if hermetic() {
        return vec![];
    }
    let home = crate::model::trash_base();
    with_mounts(|m| volume_bases(m, uid(), &home)).into_iter().map(|b| b.join("files")).collect()
}

pub fn volume_item_count() -> usize {
    volume_files_dirs().iter().map(|d| std::fs::read_dir(d).map(|rd| rd.flatten().count()).unwrap_or(0)).sum()
}

/// Empty the volume Trash directories (their `files/` and `info/`); how many items went.
pub fn empty_volumes() -> usize {
    if hermetic() {
        return 0;
    }
    let home = crate::model::trash_base();
    let mut n = 0;
    for base in with_mounts(|m| volume_bases(m, uid(), &home)) {
        if let Ok(rd) = std::fs::read_dir(base.join("files")) {
            for e in rd.flatten() {
                let p = e.path();
                let gone = if p.is_dir() && !std::fs::symlink_metadata(&p).map(|m| m.file_type().is_symlink()).unwrap_or(false) { std::fs::remove_dir_all(&p).is_ok() } else { std::fs::remove_file(&p).is_ok() };
                if gone {
                    n += 1;
                }
            }
        }
        if let Ok(rd) = std::fs::read_dir(base.join("info")) {
            for e in rd.flatten() {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    n
}

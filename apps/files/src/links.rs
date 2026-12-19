//! BL1663 / BL1664: symbolic links, hard links and inode information. Typed calls only (no shell strings).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Longest chain of links followed before it is called a loop.
pub const MAX_HOPS: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkState {
    Ok,
    /// The link points at something that does not exist.
    Dangling,
    /// The chain of links goes round (or is longer than `MAX_HOPS`).
    Loop,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkInfo {
    /// The text stored in the link, exactly as `readlink` prints it.
    pub stored: String,
    /// Where it ends up, when it ends anywhere.
    pub resolved: Option<PathBuf>,
    pub state: LinkState,
    pub hops: usize,
}

/// None when `path` is not a symbolic link.
pub fn link_info(path: &Path) -> Option<LinkInfo> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_symlink() {
        return None;
    }
    let stored = std::fs::read_link(path).ok()?.to_string_lossy().to_string();
    let mut cur = path.to_path_buf();
    let mut hops = 0;
    loop {
        let Ok(m) = std::fs::symlink_metadata(&cur) else {
            return Some(LinkInfo { stored, resolved: None, state: LinkState::Dangling, hops });
        };
        if !m.file_type().is_symlink() {
            return Some(LinkInfo { stored, resolved: Some(cur), state: LinkState::Ok, hops });
        }
        hops += 1;
        if hops > MAX_HOPS {
            return Some(LinkInfo { stored, resolved: None, state: LinkState::Loop, hops });
        }
        let Ok(t) = std::fs::read_link(&cur) else {
            return Some(LinkInfo { stored, resolved: None, state: LinkState::Dangling, hops });
        };
        cur = cur.parent().unwrap_or(Path::new("/")).join(t);
    }
}

impl LinkInfo {
    /// The row badge for a list: text plus a glyph, never colour alone.
    pub fn badge(&self) -> Option<&'static str> {
        match self.state {
            LinkState::Ok => None,
            LinkState::Dangling => Some("\u{26A0} broken link"),
            LinkState::Loop => Some("\u{26A0} link loop"),
        }
    }
    /// Lines for Properties, Advanced properties and the Developer view.
    pub fn lines(&self) -> Vec<String> {
        let mut v = vec![format!("Link target: {}", self.stored)];
        match (&self.state, &self.resolved) {
            (LinkState::Ok, Some(r)) => v.push(format!("Resolves to: {}", r.display())),
            (LinkState::Dangling, _) => v.push("\u{26A0} Broken link: the target does not exist".to_string()),
            _ => v.push(format!("\u{26A0} Link loop: more than {MAX_HOPS} links in a row, so it was not followed any further")),
        }
        v
    }
}

/// BL10064: is `path` a symbolic link (never follows it)? One `symlink_metadata` call, None-safe.
pub fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path).map(|m| m.file_type().is_symlink()).unwrap_or(false)
}

/// BL1663: the badge a list row shows for a broken link, or None for anything else (one cheap check for a plain file).
pub fn row_badge(path: &Path) -> Option<&'static str> {
    if !std::fs::symlink_metadata(path).ok()?.file_type().is_symlink() {
        return None;
    }
    link_info(path)?.badge()
}

/// The warning colour used by the dialogs' warning glyph.
pub const BADGE_RGB: [u8; 3] = [255, 116, 121];

/// Create a symbolic link `link` pointing at `target` (stored as given). Never replaces anything.
pub fn create_symlink(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

/// Point an existing link somewhere else, in one atomic step.
pub fn edit_target(link: &Path, new_target: &Path) -> std::io::Result<()> {
    if !std::fs::symlink_metadata(link)?.file_type().is_symlink() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a symbolic link"));
    }
    let dir = link.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".sankasi-link-{}", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    std::os::unix::fs::symlink(new_target, &tmp)?;
    std::fs::rename(&tmp, link).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// A target path written relative to the folder the link lives in, when that is simple.
pub fn relative_target(link_dir: &Path, target: &Path) -> PathBuf {
    let (a, b): (Vec<_>, Vec<_>) = (link_dir.components().collect(), target.components().collect());
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in common..a.len() {
        out.push("..");
    }
    for c in &b[common..] {
        out.push(c);
    }
    if out.as_os_str().is_empty() { PathBuf::from(".") } else { out }
}

/// A free name "Link to NAME", then "Link to NAME (2)", ...
pub fn link_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(format!("Link to {name}"));
    if std::fs::symlink_metadata(&first).is_err() {
        first
    } else {
        crate::ops::keep_both_path(&first, &|c| std::fs::symlink_metadata(c).is_ok())
    }
}

// ---------------------------------------------------------------------------
// BL1664: inode, link count, device, other names
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct InodeInfo {
    pub ino: u64,
    pub nlink: u64,
    pub dev: u64,
    /// Other paths with the same inode that were found within the budget.
    pub siblings: Vec<PathBuf>,
    /// False when the time budget ran out before every name could be found.
    pub complete: bool,
}

pub const SIBLING_BUDGET: Duration = Duration::from_secs(5);

/// Inode facts for `path`; the other names are looked for under `search_root`, on the same filesystem only, for at most `budget`.
pub fn inode_info(path: &Path, search_root: &Path, budget: Duration) -> std::io::Result<InodeInfo> {
    let m = std::fs::symlink_metadata(path)?;
    let (ino, nlink, dev) = (m.ino(), m.nlink(), m.dev());
    let mut info = InodeInfo { ino, nlink, dev, siblings: Vec::new(), complete: true };
    if nlink <= 1 || m.is_dir() {
        return Ok(info);
    }
    let start = Instant::now();
    let mut stack = vec![search_root.to_path_buf()];
    while let Some(d) = stack.pop() {
        if info.siblings.len() as u64 >= nlink - 1 {
            break;
        }
        if start.elapsed() > budget {
            info.complete = false;
            break;
        }
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(em) = e.metadata() else { continue }; // does not follow links
            if em.dev() != dev {
                continue; // another filesystem cannot hold this inode
            }
            if em.is_dir() {
                stack.push(e.path());
            } else if em.ino() == ino && e.path() != path {
                info.siblings.push(e.path());
            }
        }
    }
    info.siblings.sort();
    if (info.siblings.len() as u64) < nlink - 1 {
        info.complete = false;
    }
    Ok(info)
}

impl InodeInfo {
    /// What deleting one name does, in plain words.
    pub fn delete_explanation(&self) -> String {
        if self.nlink > 1 {
            format!("Deleting this name keeps the data: {} other name{} still link to it. The data is removed with the last name.", self.nlink - 1, if self.nlink == 2 { "" } else { "s" })
        } else {
            "Deleting this name removes the data: no other name links to it.".to_string()
        }
    }
    pub fn lines(&self) -> Vec<String> {
        let mut v = vec![
            format!("Inode: {}", self.ino),
            format!("Links: {}", self.nlink),
            format!("Device: {}:{}", libc_major(self.dev), libc_minor(self.dev)),
        ];
        for s in &self.siblings {
            v.push(format!("Also linked as: {}", s.display()));
        }
        if !self.complete && self.nlink > 1 {
            v.push("Other names: not all were found in the time allowed.".to_string());
        }
        v.push(self.delete_explanation());
        v
    }
}

fn libc_major(d: u64) -> u64 {
    ((d >> 8) & 0xfff) | ((d >> 32) & !0xfff)
}
fn libc_minor(d: u64) -> u64 {
    (d & 0xff) | ((d >> 12) & !0xff)
}

#[derive(Debug, PartialEq, Eq)]
pub enum LinkError {
    CrossDevice(String),
    IsFolder(String),
    Failed(String),
}

/// Hard-link `src` as `dst`. `dev_of` reads the device of a path (so tests can pretend the folders are on different drives).
pub fn create_hard_link(src: &Path, dst: &Path, dev_of: &dyn Fn(&Path) -> std::io::Result<u64>) -> Result<(), LinkError> {
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().to_string();
    if std::fs::symlink_metadata(src).map(|m| m.is_dir()).unwrap_or(false) {
        return Err(LinkError::IsFolder(format!("\u{201c}{}\u{201d} is a folder, and folders cannot have hard links. Make a symbolic link instead.", name(src))));
    }
    let dst_dir = dst.parent().unwrap_or(Path::new("."));
    let (a, b) = (dev_of(src).map_err(|e| LinkError::Failed(e.to_string()))?, dev_of(dst_dir).map_err(|e| LinkError::Failed(e.to_string()))?);
    if a != b {
        return Err(LinkError::CrossDevice(format!(
            "A hard link must be on the same filesystem as the original. \u{201c}{}\u{201d} is on a different drive from the destination, so make a symbolic link instead.",
            name(src)
        )));
    }
    std::fs::hard_link(src, dst).map_err(|e| {
        if e.raw_os_error() == Some(libc::EXDEV) {
            LinkError::CrossDevice("A hard link must be on the same filesystem as the original. Make a symbolic link instead.".to_string())
        } else {
            LinkError::Failed(e.to_string())
        }
    })
}

pub fn real_dev(p: &Path) -> std::io::Result<u64> {
    std::fs::metadata(p).map(|m| m.dev())
}

/// Everything the Advanced properties sheet says about one item.
pub fn advanced_lines(path: &Path, search_root: &Path) -> Vec<String> {
    let mut v = Vec::new();
    if let Some(l) = link_info(path) {
        v.extend(l.lines());
    }
    match inode_info(path, search_root, SIBLING_BUDGET) {
        Ok(i) => v.extend(i.lines()),
        Err(e) => v.push(format!("Could not read inode information: {e}")),
    }
    v
}

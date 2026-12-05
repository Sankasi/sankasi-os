//! BL1905: the duplicate finder (files-browser-ux.txt p.05, Find). Files in the scope are grouped by size first (a
//! file with a size of its own cannot have a twin), then by SHA-256 over the same-size candidates only. Nothing is
//! chosen for deletion: the view lists every group and the person selects what to remove; removal is the ordinary move
//! to Trash with its undo.
use crate::checksum::{hash_file, Algo};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub size: u64,
    pub hash: String,
    /// Two or more files with the same bytes, in path order.
    pub files: Vec<PathBuf>,
}

impl Group {
    /// What removing all but one copy would free.
    pub fn reclaimable(&self) -> u64 {
        self.size * (self.files.len() as u64 - 1)
    }
}

thread_local! {
    static UNAVAILABLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// BL2077: whether the duplicate finder can run here (the sidebar entry is absent while it cannot).
pub fn available() -> bool {
    !UNAVAILABLE.with(|u| u.get())
}

#[cfg(test)]
pub fn set_unavailable_for_test(off: bool) {
    UNAVAILABLE.with(|u| u.set(off));
}

/// Hashes already computed: (path, size, modified seconds) -> digest, so a rescan after a removal reads nothing twice.
pub type HashCache = HashMap<(PathBuf, u64, i64), String>;

fn walk(dir: &Path, out: &mut Vec<(PathBuf, u64, i64)>, budget: &mut usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        if *budget == 0 {
            return;
        }
        let Ok(ft) = e.file_type() else { continue };
        let p = e.path();
        if ft.is_symlink() {
            continue; // a link is not a second copy of what it points at
        }
        if ft.is_dir() {
            walk(&p, out, budget);
        } else if ft.is_file() {
            *budget -= 1;
            if let Ok(m) = e.metadata() {
                if m.len() > 0 {
                    let secs = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
                    out.push((p, m.len(), secs));
                }
            }
        }
    }
}

/// Every group of identical files under `scope`, the one that frees the most first.
pub fn find(scope: &Path, cache: &mut HashCache) -> Vec<Group> {
    let mut files = Vec::new();
    let mut budget = 500_000usize;
    walk(scope, &mut files, &mut budget);
    let mut by_size: HashMap<u64, Vec<(PathBuf, i64)>> = HashMap::new();
    for (p, size, mtime) in files {
        by_size.entry(size).or_default().push((p, mtime));
    }
    let (cancel, progress) = (AtomicBool::new(false), AtomicU64::new(0));
    let mut groups = Vec::new();
    for (size, same) in by_size.into_iter().filter(|(_, v)| v.len() > 1) {
        let mut by_hash: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for (p, mtime) in same {
            let key = (p.clone(), size, mtime);
            let digest = match cache.get(&key) {
                Some(d) => d.clone(),
                None => match hash_file(&p, Algo::Sha256, &cancel, &progress) {
                    Ok(Some(d)) => {
                        cache.insert(key, d.clone());
                        d
                    }
                    _ => continue, // unreadable: never counted as a duplicate
                },
            };
            by_hash.entry(digest).or_default().push(p);
        }
        for (hash, mut files) in by_hash.into_iter().filter(|(_, v)| v.len() > 1) {
            files.sort();
            groups.push(Group { size, hash, files });
        }
    }
    groups.sort_by(|a, b| b.reclaimable().cmp(&a.reclaimable()).then_with(|| a.files[0].cmp(&b.files[0])));
    groups
}

/// The one line above the list.
pub fn summary(groups: &[Group], scope: &Path) -> String {
    if groups.is_empty() {
        return format!("No duplicate files found in {}.", scope.display());
    }
    let total: u64 = groups.iter().map(Group::reclaimable).sum();
    let n = groups.len();
    format!("{n} group{} of duplicates in {}: removing all but one of each frees {}. Nothing is selected.", if n == 1 { "" } else { "s" }, scope.display(), crate::view::format_size(total))
}

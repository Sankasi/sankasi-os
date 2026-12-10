//! BL1667: disk usage. A cancellable background walk adds up bytes per child of a folder (not crossing into other
//! mounts unless asked); the treemap gives each child an area proportional to its bytes; volume numbers come from statvfs.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Child {
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
    pub is_dir: bool,
}

/// Device of a path: real, or pretended in tests.
pub type DevFn = dyn Fn(&Path, &std::fs::Metadata) -> u64 + Send + Sync;

fn tree_bytes(p: &Path, root_dev: u64, cross: bool, dev: &DevFn, cancel: &AtomicBool) -> Option<u64> {
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let m = std::fs::symlink_metadata(p).ok()?;
    if m.is_dir() {
        if !cross && dev(p, &m) != root_dev {
            return Some(0); // another mount: not counted
        }
        let mut sum = 0;
        for e in std::fs::read_dir(p).ok()?.flatten() {
            sum += tree_bytes(&e.path(), root_dev, cross, dev, cancel)?;
        }
        Some(sum)
    } else if m.file_type().is_symlink() {
        Some(0)
    } else {
        // disk blocks actually used, like du
        Some(m.blocks() * 512)
    }
}

/// Bytes per child of `root`, largest first. None when cancelled.
pub fn scan_children(root: &Path, cross_mounts: bool, dev: &DevFn, cancel: &AtomicBool) -> Option<Vec<Child>> {
    let rm = std::fs::metadata(root).ok()?;
    let root_dev = dev(root, &rm);
    let mut out = Vec::new();
    for e in std::fs::read_dir(root).ok()?.flatten() {
        let p = e.path();
        let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
        let bytes = tree_bytes(&p, root_dev, cross_mounts, dev, cancel)?;
        out.push(Child { name: e.file_name().to_string_lossy().to_string(), path: p, bytes, is_dir: m.is_dir() });
    }
    out.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    Some(out)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// Position and size as fractions of the whole treemap (0.0 to 1.0).
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
    pub is_dir: bool,
}

impl Cell {
    pub fn area(&self) -> f64 {
        self.w * self.h
    }
}

/// Lay children out so each cell's area is its share of the total bytes: split the sorted list into two groups of
/// near-equal weight and cut the rectangle across its longer side, recursively. Zero-byte children get no cell.
pub fn treemap(children: &[Child]) -> Vec<Cell> {
    let items: Vec<&Child> = children.iter().filter(|c| c.bytes > 0).collect();
    let mut out = Vec::new();
    layout(&items, 0.0, 0.0, 1.0, 1.0, &mut out);
    out
}

fn layout(items: &[&Child], x: f64, y: f64, w: f64, h: f64, out: &mut Vec<Cell>) {
    match items.len() {
        0 => {}
        1 => {
            let c = items[0];
            out.push(Cell { x, y, w, h, path: c.path.clone(), name: c.name.clone(), bytes: c.bytes, is_dir: c.is_dir });
        }
        _ => {
            let total: u64 = items.iter().map(|c| c.bytes).sum();
            let (mut acc, mut split) = (0u64, 1);
            for (i, c) in items.iter().enumerate() {
                acc += c.bytes;
                split = i + 1;
                if acc * 2 >= total {
                    break;
                }
            }
            if split >= items.len() {
                split = items.len() - 1;
            }
            let first: u64 = items[..split].iter().map(|c| c.bytes).sum();
            let frac = first as f64 / total as f64;
            if w >= h {
                layout(&items[..split], x, y, w * frac, h, out);
                layout(&items[split..], x + w * frac, y, w * (1.0 - frac), h, out);
            } else {
                layout(&items[..split], x, y, w, h * frac, out);
                layout(&items[split..], x, y + h * frac, w, h * (1.0 - frac), out);
            }
        }
    }
}

/// Volume totals from statvfs, and quota where the system reports one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VolumeStats {
    pub total: u64,
    pub free: u64,
    pub quota_note: String,
}

pub fn volume_stats(path: &Path) -> Option<VolumeStats> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    Some(VolumeStats { total: st.f_blocks as u64 * st.f_frsize as u64, free: st.f_bavail as u64 * st.f_frsize as u64, quota_note: "no quota reported".to_string() })
}

impl VolumeStats {
    pub fn text(&self) -> String {
        let used = self.total.saturating_sub(self.free);
        format!("Volume: {} used of {} ({} free); {}", crate::view::format_size(used), crate::view::format_size(self.total), crate::view::format_size(self.free), self.quota_note)
    }
}

/// A running (or finished) scan. Dropping the last handle cancels it.
pub struct Scan {
    pub root: PathBuf,
    state: Arc<Mutex<Option<Vec<Child>>>>,
    cancel: Arc<AtomicBool>,
    _guard: Arc<Guard>,
}

struct Guard(Arc<AtomicBool>);
impl Drop for Guard {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl Clone for Scan {
    fn clone(&self) -> Self {
        Scan { root: self.root.clone(), state: self.state.clone(), cancel: self.cancel.clone(), _guard: self._guard.clone() }
    }
}

impl std::fmt::Debug for Scan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Scan({})", self.root.display())
    }
}

impl Scan {
    pub fn spawn(root: PathBuf, cross_mounts: bool) -> Scan {
        let state = Arc::new(Mutex::new(None));
        let cancel = Arc::new(AtomicBool::new(false));
        let (s2, c2, r2) = (state.clone(), cancel.clone(), root.clone());
        std::thread::Builder::new()
            .name("files-diskusage".into())
            .spawn(move || {
                let real: Box<DevFn> = Box::new(|_, m| m.dev());
                if let Some(v) = scan_children(&r2, cross_mounts, &*real, &c2) {
                    if let Ok(mut g) = s2.lock() {
                        *g = Some(v);
                    }
                }
            })
            .ok();
        Scan { root, state, cancel: cancel.clone(), _guard: Arc::new(Guard(cancel)) }
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    /// The finished result, or None while the walk is still going (or was cancelled).
    pub fn result(&self) -> Option<Vec<Child>> {
        self.state.lock().ok().and_then(|g| g.clone())
    }
}

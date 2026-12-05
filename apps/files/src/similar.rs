//! BL1916: Find similar images, opt-in. Perceptual hashes (a 64-bit difference hash) are compared inside the chosen folder
//! only, and hashes are stored only for folders the person turned this on for.

use crate::dialogs::{PanelDialog, PanelLine, Tone};
use std::path::{Path, PathBuf};

/// Pictures this similar or more (in percent) are listed together.
pub const THRESHOLD: f32 = 85.0;

fn dir() -> PathBuf {
    let base = crate::tenv::var("XDG_CONFIG_HOME").ok().filter(|v| Path::new(v).is_absolute()).map(PathBuf::from).or_else(|| crate::tenv::var("HOME").ok().map(|h| PathBuf::from(h).join(".config"))).unwrap_or_else(|| PathBuf::from("/tmp/.config"));
    base.join("sankasi/files")
}

fn enabled_file() -> PathBuf { dir().join("similar-enabled.json") }
fn hashes_file() -> PathBuf { dir().join("similar-hashes.json") }

pub fn enabled_folders() -> Vec<PathBuf> {
    std::fs::read_to_string(enabled_file()).ok().and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok()).unwrap_or_default().into_iter().map(PathBuf::from).collect()
}

pub fn is_enabled(folder: &Path) -> bool {
    enabled_folders().iter().any(|f| f == folder)
}

/// Turn the feature on for `folder` (nothing else).
pub fn enable(folder: &Path) -> std::io::Result<()> {
    let mut all = enabled_folders();
    if !all.iter().any(|f| f == folder) {
        all.push(folder.to_path_buf());
    }
    std::fs::create_dir_all(dir())?;
    std::fs::write(enabled_file(), serde_json::to_string_pretty(&all.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>()).unwrap_or_default())
}

/// The stored hashes: folder -> file name -> hash.
pub fn stored_hashes() -> serde_json::Value {
    std::fs::read_to_string(hashes_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::json!({}))
}

/// A 64-bit difference hash: the picture shrunk to 9x8 greys, one bit per "is this pixel brighter than its right neighbour".
pub fn dhash(path: &Path) -> Option<u64> {
    let img = image::open(path).ok()?;
    let small = image::imageops::resize(&img.to_luma8(), 9, 8, image::imageops::FilterType::Triangle);
    let mut h = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            h <<= 1;
            if small.get_pixel(x, y)[0] > small.get_pixel(x + 1, y)[0] {
                h |= 1;
            }
        }
    }
    Some(h)
}

pub fn similarity(a: u64, b: u64) -> f32 {
    (64 - (a ^ b).count_ones()) as f32 / 64.0 * 100.0
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// Every member with its similarity to the first one, in percent.
    pub members: Vec<(PathBuf, f32)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ScanError {
    /// The folder was not turned on: nothing was read or stored.
    NotEnabled,
}

fn is_image(p: &Path) -> bool {
    matches!(p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(), Some("png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp"))
}

/// Compare the pictures directly inside `folder` (never its subfolders). Hashes are stored for it only when it is enabled.
pub fn scan(folder: &Path) -> Result<Vec<Group>, ScanError> {
    if !is_enabled(folder) {
        return Err(ScanError::NotEnabled);
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder).map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file() && is_image(p)).collect()).unwrap_or_default();
    files.sort();
    let hashed: Vec<(PathBuf, u64)> = files.into_iter().filter_map(|p| dhash(&p).map(|h| (p, h))).collect();
    let mut store = stored_hashes();
    let mut m = serde_json::Map::new();
    for (p, h) in &hashed {
        m.insert(p.file_name().unwrap_or_default().to_string_lossy().into_owned(), serde_json::Value::String(format!("{h:016x}")));
    }
    store[folder.to_string_lossy().as_ref()] = serde_json::Value::Object(m);
    let _ = std::fs::create_dir_all(dir());
    let _ = std::fs::write(hashes_file(), serde_json::to_string_pretty(&store).unwrap_or_default());
    // single-link grouping above the threshold
    let mut group_of: Vec<usize> = (0..hashed.len()).collect();
    for i in 0..hashed.len() {
        for j in i + 1..hashed.len() {
            if similarity(hashed[i].1, hashed[j].1) >= THRESHOLD {
                let (a, b) = (group_of[i], group_of[j]);
                for g in group_of.iter_mut().filter(|g| **g == b) {
                    *g = a;
                }
            }
        }
    }
    let mut groups = Vec::new();
    for g in 0..hashed.len() {
        let idx: Vec<usize> = (0..hashed.len()).filter(|i| group_of[*i] == g).collect();
        if idx.len() > 1 {
            let first = hashed[idx[0]].1;
            groups.push(Group { members: idx.into_iter().map(|i| (hashed[i].0.clone(), similarity(first, hashed[i].1))).collect() });
        }
    }
    Ok(groups)
}

/// The view: the groups with their percentages, or the question to turn it on.
pub fn panel(folder: &Path) -> PanelDialog {
    let title = format!("Similar images in {}", folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| folder.display().to_string()));
    match scan(folder) {
        Err(ScanError::NotEnabled) => PanelDialog {
            title,
            lines: vec![
                PanelLine { text: "Finding similar images compares a fingerprint of each picture in this folder.".into(), tone: Tone::Normal, action: None },
                PanelLine { text: "The fingerprints stay on this computer, and only for folders you turn this on for.".into(), tone: Tone::Muted, action: None },
            ],
            footer: vec![("Turn on for this folder".into(), crate::controls::Act::SimilarEnable(folder.to_string_lossy().into_owned()))],
        },
        Ok(groups) => {
            let mut lines = Vec::new();
            if groups.is_empty() {
                lines.push(PanelLine { text: "No similar pictures in this folder.".into(), tone: Tone::Muted, action: None });
            }
            for (n, g) in groups.iter().enumerate() {
                lines.push(PanelLine { text: format!("Group {}", n + 1), tone: Tone::Normal, action: None });
                for (p, pct) in &g.members {
                    lines.push(PanelLine { text: format!("   {} \u{b7} {:.0}% similar", p.file_name().unwrap_or_default().to_string_lossy(), pct), tone: Tone::Muted, action: None });
                }
            }
            PanelDialog { title, lines, footer: vec![] }
        }
    }
}

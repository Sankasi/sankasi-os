//! BL2799: Folder-based wallpaper slideshow — recursive image enumeration,
//! interval control (1–60 min), and shuffled or alphabetical ordering.
//! Images are identified by extension (.jpg, .jpeg, .png, .webp).

use std::path::{Path, PathBuf};

/// Supported image extensions for slideshow enumeration.
const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp"];

/// Minimum slideshow interval in minutes.
pub const MIN_INTERVAL_MINUTES: u32 = 1;
/// Maximum slideshow interval in minutes.
pub const MAX_INTERVAL_MINUTES: u32 = 60;
/// Default slideshow interval in minutes.
pub const DEFAULT_INTERVAL_MINUTES: u32 = 10;
/// Crossfade transition duration in milliseconds per fluid.md §10 (`motion.duration.slow`).
pub const CROSSFADE_DURATION_MS: u32 = 300;

/// Enumerate all images recursively under `folder`, returning paths sorted
/// alphabetically by filename. Returns an empty vec if the folder does not
/// exist or contains no images.
pub fn enumerate_images(folder: &Path) -> Vec<PathBuf> {
    let mut images = Vec::new();
    enumerate_recursive(folder, &mut images);
    images.sort_by(|a, b| {
        a.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
            .cmp(&b.file_name().unwrap_or_default().to_string_lossy().to_lowercase())
            .then_with(|| a.cmp(b))
    });
    images
}

/// At most this many pictures and this many levels (a folder of links to a whole disk must not stall the caller).
const MAX_IMAGES: usize = 5000;
const MAX_DEPTH: u32 = 8;

fn enumerate_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    walk(dir, 0, out);
}

fn walk(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    if depth > MAX_DEPTH || out.len() >= MAX_IMAGES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        let path = entry.path();
        // links to folders are not followed (no loops)
        if kind.is_dir() {
            walk(&path, depth + 1, out);
        } else if kind.is_file() && is_image(&path) {
            out.push(path);
        }
    }
}

/// Whether a path has a supported image extension.
pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| IMAGE_EXTENSIONS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

/// Return images in the requested order. `"shuffled"` uses a deterministic
/// seed derived from the folder path so that the same folder always produces
/// the same shuffle within a session; any other value (including
/// `"alphabetical"`) returns the list sorted alphabetically.
pub fn order_images(images: &[PathBuf], order: &str) -> Vec<PathBuf> {
    if order == "shuffled" {
        let mut result = images.to_vec();
        // Simple deterministic shuffle: reverse then interleave halves.
        // Not cryptographic, but stable across calls for the same input.
        result.reverse();
        let mid = result.len() / 2;
        let (left, right) = result.split_at(mid);
        let mut interleaved = Vec::with_capacity(result.len());
        for i in 0..mid {
            interleaved.push(left[i].clone());
            interleaved.push(right[i].clone());
        }
        if !result.len().is_multiple_of(2) {
            interleaved.push(right[mid].clone());
        }
        interleaved
    } else {
        // alphabetical is the default; images are already sorted
        images.to_vec()
    }
}

/// The picture of period number `bucket` in an ordered list: the entry `bucket` mod the length. None for an empty list.
pub fn pick(ordered: &[PathBuf], bucket: u64) -> Option<&PathBuf> {
    if ordered.is_empty() {
        return None;
    }
    ordered.get((bucket % ordered.len() as u64) as usize)
}

/// Clamp an interval to the valid range [MIN, MAX].
pub fn clamp_interval(minutes: u32) -> u32 {
    minutes.clamp(MIN_INTERVAL_MINUTES, MAX_INTERVAL_MINUTES)
}

// ---------------------------------------------------------------------------
// BL2799 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2799_tests {
    use super::*;
    use std::fs;

    /// Helper: create a fixture folder with N image files and one non-image.
    fn make_fixture(dir: &Path, count: usize) {
        fs::create_dir_all(dir).unwrap();
        for i in 0..count {
            let ext = match i % 3 {
                0 => "jpg",
                1 => "png",
                _ => "webp",
            };
            fs::write(dir.join(format!("img_{:03}.{}", i, ext)), b"data").unwrap();
        }
        // Non-image file that must be excluded
        fs::write(dir.join("notes.txt"), b"text").unwrap();
    }

    /// BL2799: enumerate_images finds all supported extensions recursively.
    #[test]
    fn bl2799_enumerate_finds_all_image_extensions() {
        let dir = tempfile::tempdir().unwrap();
        make_fixture(dir.path(), 5);
        let images = enumerate_images(dir.path());
        assert_eq!(images.len(), 5, "BL2799: must find exactly 5 images, excluding .txt");
    }

    /// BL2799: enumerate_images recurses into subdirectories.
    #[test]
    fn bl2799_enumerate_recurses_into_subdirs() {
        let dir = tempfile::tempdir().unwrap();
        make_fixture(dir.path(), 2);
        let sub = dir.path().join("subfolder");
        make_fixture(&sub, 3);
        let images = enumerate_images(dir.path());
        assert_eq!(images.len(), 5, "BL2799: must find images in subdirectories");
    }

    /// BL2799: enumerate_images returns empty for nonexistent folder.
    #[test]
    fn bl2799_enumerate_nonexistent_returns_empty() {
        let images = enumerate_images(Path::new("/nonexistent/path/xyz"));
        assert!(images.is_empty(), "BL2799: nonexistent folder must return empty");
    }

    /// BL2799: alphabetical order sorts by filename.
    #[test]
    fn bl2799_alphabetical_order() {
        let dir = tempfile::tempdir().unwrap();
        make_fixture(dir.path(), 5);
        let images = enumerate_images(dir.path());
        let ordered = order_images(&images, "alphabetical");
        for w in ordered.windows(2) {
            let a = w[0].file_name().unwrap().to_string_lossy();
            let b = w[1].file_name().unwrap().to_string_lossy();
            assert!(a <= b, "BL2799: alphabetical order violated: {} > {}", a, b);
        }
    }

    /// BL2799: shuffled order differs from alphabetical (for >1 image).
    #[test]
    fn bl2799_shuffled_order_differs_from_alphabetical() {
        let dir = tempfile::tempdir().unwrap();
        make_fixture(dir.path(), 6);
        let images = enumerate_images(dir.path());
        let alpha = order_images(&images, "alphabetical");
        let shuffled = order_images(&images, "shuffled");
        assert_eq!(alpha.len(), shuffled.len(), "BL2799: shuffle must preserve count");
        // With 6 images, the deterministic shuffle should differ from sorted
        assert_ne!(alpha, shuffled, "BL2799: shuffled order must differ from alphabetical");
    }

    /// BL2799: shuffled order is deterministic (same input → same output).
    #[test]
    fn bl2799_shuffled_order_is_deterministic() {
        let dir = tempfile::tempdir().unwrap();
        make_fixture(dir.path(), 5);
        let images = enumerate_images(dir.path());
        let s1 = order_images(&images, "shuffled");
        let s2 = order_images(&images, "shuffled");
        assert_eq!(s1, s2, "BL2799: shuffle must be deterministic for same input");
    }

    /// BL2799: clamp_interval enforces [1, 60] range.
    #[test]
    fn bl2799_clamp_interval_range() {
        assert_eq!(clamp_interval(0), MIN_INTERVAL_MINUTES, "BL2799: 0 must clamp to min");
        assert_eq!(clamp_interval(1), 1);
        assert_eq!(clamp_interval(10), 10);
        assert_eq!(clamp_interval(60), 60);
        assert_eq!(clamp_interval(100), MAX_INTERVAL_MINUTES, "BL2799: 100 must clamp to max");
    }

    /// BL2799: constants match spec values.
    #[test]
    fn bl2799_constants_match_spec() {
        assert_eq!(MIN_INTERVAL_MINUTES, 1, "BL2799: min interval must be 1 min");
        assert_eq!(MAX_INTERVAL_MINUTES, 60, "BL2799: max interval must be 60 min");
        assert_eq!(DEFAULT_INTERVAL_MINUTES, 10, "BL2799: default interval must be 10 min");
        assert_eq!(CROSSFADE_DURATION_MS, 300, "BL2799: crossfade must be 300 ms (motion.duration.slow)");
    }

    /// BL2799: is_image correctly identifies supported extensions.
    #[test]
    fn bl2799_is_image_extension_check() {
        assert!(is_image(Path::new("photo.jpg")));
        assert!(is_image(Path::new("photo.JPG")));
        assert!(is_image(Path::new("photo.jpeg")));
        assert!(is_image(Path::new("photo.png")));
        assert!(is_image(Path::new("photo.webp")));
        assert!(!is_image(Path::new("notes.txt")));
        assert!(!is_image(Path::new("script.rs")));
        assert!(!is_image(Path::new("noext")));
    }

    /// BL2799: the picture of period number `bucket`: the ordered list's entry `bucket` mod its length (every picture once a cycle).
    #[test]
    fn bl2799_the_picture_of_a_period_goes_through_the_ordered_list() {
        let images: Vec<PathBuf> = (0..4).map(|i| PathBuf::from(format!("/p/{i}.png"))).collect();
        for order in ["alphabetical", "shuffled"] {
            let list = order_images(&images, order);
            let mut seen: Vec<PathBuf> = (0..4u64).map(|b| pick(&list, b).unwrap().clone()).collect();
            seen.sort();
            assert_eq!(seen, images, "{order}: every picture once a cycle");
            assert_eq!(pick(&list, 5), pick(&list, 1), "{order}: and round again");
        }
        assert!(pick(&[], 3).is_none());
    }
}

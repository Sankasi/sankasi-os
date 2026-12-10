//! BL456: Sidebar bookmarks stored in ~/.config/gtk-3.0/bookmarks.
//!
//! The GTK bookmarks file format is one entry per line:
//!   file:///path/to/folder Display Name
//! where the display name is optional (falls back to the folder basename).
//! This format is shared by Nautilus, Thunar, PCManFM and other GTK file
//! managers, so bookmarks added here appear in those apps and vice versa.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::{Path, PathBuf};

/// A single sidebar bookmark entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bookmark {
    /// Display label (from the file or derived from the path basename).
    pub label: String,
    /// Absolute filesystem path.
    pub path: PathBuf,
}

/// Return the path to the GTK bookmarks file.
fn bookmarks_path() -> PathBuf {
    if let Some(xdg) = crate::tenv::var("XDG_CONFIG_HOME").ok().filter(|value| Path::new(value).is_absolute()) {
        PathBuf::from(xdg).join("gtk-3.0").join("bookmarks")
    } else if let Ok(home) = crate::tenv::var("HOME") {
        PathBuf::from(home)
            .join(".config")
            .join("gtk-3.0")
            .join("bookmarks")
    } else {
        PathBuf::from("/tmp/.config/gtk-3.0/bookmarks")
    }
}

/// Load bookmarks from the GTK bookmarks file.
///
/// Returns an empty vec when the file does not exist or cannot be read —
/// never panics. Malformed lines are skipped.
pub fn load_bookmarks() -> Vec<Bookmark> {
    let path = bookmarks_path();
    load_bookmarks_from(&path)
}

/// Load bookmarks from a specific file path (for testing).
pub fn load_bookmarks_from(path: &Path) -> Vec<Bookmark> {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    parse_bookmarks(&content)
}

/// Parse GTK bookmarks text into entries.
fn parse_bookmarks(text: &str) -> Vec<Bookmark> {
    let mut entries = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Format: "file:///path Display Name" or just "file:///path"
        let (uri_part, label_part) = if let Some(space_idx) = line.find(' ') {
            (&line[..space_idx], Some(line[space_idx + 1..].trim()))
        } else {
            (line, None)
        };

        // Decode file:// URI to path.
        let path = if uri_part.starts_with("file://") {
            match url::Url::parse(uri_part).ok().and_then(|uri| uri.to_file_path().ok()) {
                Some(path) => path,
                None => continue,
            }
        } else {
            let path = PathBuf::from(url_decode(uri_part));
            if !path.is_absolute() { continue; }
            path
        };
        let path_str = path.to_string_lossy();
        let label = if let Some(lbl) = label_part {
            if lbl.is_empty() {
                path.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path_str.to_string())
            } else {
                url_decode(lbl)
            }
        } else {
            path.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path_str.to_string())
        };

        entries.push(Bookmark { label, path });
    }
    entries
}

/// Simple percent-decoding for file URIs (%20 → space, etc.).
fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(value) = u8::from_str_radix(hex, 16) {
                    decoded.push(value);
                    i += 3;
                    continue;
                }
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// Percent-encode a path for use in a file:// URI.
fn url_encode_path(path: &Path) -> String {
    // Filesystem names on Unix are bytes, not necessarily UTF-8. Encode before
    // making display strings so the URI still addresses the original folder.
    let bytes = path.as_os_str().as_encoded_bytes();
    let mut result = String::with_capacity(bytes.len() + 16);
    for &b in bytes {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'.' | b'-' | b'_' | b'~' => {
                result.push(b as char);
            }
            _ => {
                result.push_str(&format!("%{:02X}", b));
            }
        }
    }
    result
}

/// Save bookmarks to the GTK bookmarks file, creating parent dirs as needed.
pub fn save_bookmarks(bookmarks: &[Bookmark]) -> Result<(), std::io::Error> {
    let path = bookmarks_path();
    save_bookmarks_to(&path, bookmarks)
}

/// Save bookmarks to a specific file path (for testing).
pub fn save_bookmarks_to(path: &Path, bookmarks: &[Bookmark]) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut content = String::new();
    for bm in bookmarks {
        let encoded = url_encode_path(&bm.path);
        content.push_str(&format!("file://{} {}\n", encoded, bm.label));
    }
    write_document(path, &content)
}

fn read_document(path: &Path) -> std::io::Result<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error),
    }
}

fn write_document(path: &Path, content: &str) -> std::io::Result<()> {
    use std::io::Write;
    let parent = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(content.as_bytes())?;
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn valid_label(label: &str) -> std::io::Result<()> {
    if label.trim().is_empty() || label.chars().any(char::is_control) {
        Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "Bookmark names must contain text on one line"))
    } else { Ok(()) }
}

/// Add a folder without rewriting remote URIs, comments or other GTK entries.
/// Duplicate paths (including symlink aliases) are silently ignored.
pub fn add_bookmark(path: &Path, label: &str) -> std::io::Result<()> {
    if !path.is_dir() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "Only folders can be bookmarked"));
    }
    let file = bookmarks_path();
    let mut document = read_document(&file)?;
    let canon = canonical(path);
    if parse_bookmarks(&document).iter().any(|bookmark| canonical(&bookmark.path) == canon) { return Ok(()); }
    let label = if label.is_empty() { path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned() } else { label.to_string() };
    valid_label(&label)?;
    if !document.is_empty() && !document.ends_with('\n') { document.push('\n'); }
    document.push_str(&format!("file://{} {}\n", url_encode_path(&canon), label));
    write_document(&file, &document)
}

/// Change only matching local entries, preserving every unrelated GTK line.
fn edit_bookmark(path: &Path, label: Option<&str>) -> std::io::Result<bool> {
    if let Some(label) = label { valid_label(label)?; }
    let file = bookmarks_path();
    let document = read_document(&file)?;
    let canon = canonical(path);
    let mut found = false;
    let mut updated = String::new();
    for line in document.lines() {
        let matches = parse_bookmarks(line).first().is_some_and(|bookmark| canonical(&bookmark.path) == canon);
        if matches {
            found = true;
            if let Some(label) = label {
                let uri = line.trim().split_once(' ').map(|(uri, _)| uri).unwrap_or(line.trim());
                updated.push_str(&format!("{uri} {label}\n"));
            }
        } else { updated.push_str(line); updated.push('\n'); }
    }
    if found { write_document(&file, &updated)?; }
    Ok(found)
}

pub fn remove_bookmark(path: &Path) -> std::io::Result<bool> { edit_bookmark(path, None) }
pub fn rename_bookmark(path: &Path, new_label: &str) -> std::io::Result<bool> { edit_bookmark(path, Some(new_label)) }

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[allow(dead_code)]
    fn write_test_bookmarks(dir: &Path, content: &str) -> PathBuf {
        let path = dir.join("bookmarks");
        std::fs::create_dir_all(dir).unwrap();
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(content.as_bytes()).unwrap();
        path
    }

    #[test]
    fn bl456_parse_standard_format() {
        let text = "file:///home/user/Documents Documents\nfile:///home/user/Projects My%20Projects\n";
        let entries = parse_bookmarks(text);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].label, "Documents");
        assert_eq!(entries[0].path, PathBuf::from("/home/user/Documents"));
        assert_eq!(entries[1].label, "My Projects");
        assert_eq!(entries[1].path, PathBuf::from("/home/user/Projects"));
    }

    #[test]
    fn bl456_parse_no_label_uses_basename() {
        let text = "file:///home/user/Music\n";
        let entries = parse_bookmarks(text);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].label, "Music");
        assert_eq!(entries[0].path, PathBuf::from("/home/user/Music"));
    }

    #[test]
    fn bl456_parse_skips_blank_and_comment_lines() {
        let text = "# comment\n\nfile:///tmp/foo Foo\n  \n";
        let entries = parse_bookmarks(text);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].label, "Foo");
    }

    #[test]
    fn bl456_load_missing_file_returns_empty() {
        let entries = load_bookmarks_from(Path::new("/nonexistent/path/bookmarks"));
        assert!(entries.is_empty());
    }

    #[test]
    fn bl456_save_creates_parent_dirs_and_writes() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("deep/nested/bookmarks");
        let bookmarks = vec![
            Bookmark {
                label: "Docs".into(),
                path: PathBuf::from("/home/user/Documents"),
            },
            Bookmark {
                label: "Pics".into(),
                path: PathBuf::from("/home/user/Pictures"),
            },
        ];
        save_bookmarks_to(&path, &bookmarks).unwrap();
        assert!(path.exists());
        let reloaded = load_bookmarks_from(&path);
        assert_eq!(reloaded.len(), 2);
        assert_eq!(reloaded[0].label, "Docs");
        assert_eq!(reloaded[1].label, "Pics");
    }

    #[test]
    fn bl456_round_trip_preserves_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("bookmarks");
        let original = vec![
            Bookmark {
                label: "Work Stuff".into(),
                path: PathBuf::from("/mnt/work/projects"),
            },
            Bookmark {
                label: "Backups".into(),
                path: PathBuf::from("/media/backup"),
            },
        ];
        save_bookmarks_to(&path, &original).unwrap();
        let reloaded = load_bookmarks_from(&path);
        assert_eq!(reloaded, original);
    }

    #[test]
    fn bl456_url_decode_handles_spaces_and_special_chars() {
        assert_eq!(url_decode("/home/user/My%20Documents"), "/home/user/My Documents");
        assert_eq!(url_decode("/path/with%23hash"), "/path/with#hash");
        assert_eq!(url_decode("/normal/path"), "/normal/path");
    }

    #[test]
    fn bl456_url_encode_path_encodes_special_chars() {
        let encoded = url_encode_path(Path::new("/home/user/My Documents"));
        assert!(encoded.contains("%20"));
        assert!(encoded.contains("/home/user/My"));
    }

    #[test]
    fn bl456_add_remove_rename_via_temp_file() {
        let tmp = tempfile::tempdir().unwrap();
        let bm_path = tmp.path().join("gtk-3.0").join("bookmarks");

        // Override bookmarks_path by using save/load_from directly.
        let test_dir = tmp.path().join("test_folder");
        std::fs::create_dir_all(&test_dir).unwrap();

        // Start empty.
        let entries = load_bookmarks_from(&bm_path);
        assert!(entries.is_empty());

        // Add a bookmark.
        let mut bookmarks = vec![Bookmark {
            label: "TestFolder".into(),
            path: test_dir.clone(),
        }];
        save_bookmarks_to(&bm_path, &bookmarks).unwrap();
        let entries = load_bookmarks_from(&bm_path);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].label, "TestFolder");

        // Rename it.
        bookmarks[0].label = "Renamed Folder".into();
        save_bookmarks_to(&bm_path, &bookmarks).unwrap();
        let entries = load_bookmarks_from(&bm_path);
        assert_eq!(entries[0].label, "Renamed Folder");

        // Remove it.
        save_bookmarks_to(&bm_path, &[]).unwrap();
        let entries = load_bookmarks_from(&bm_path);
        assert!(entries.is_empty());
    }

    #[test]
    fn bl456_shared_with_gtk_apps_format_compatibility() {
        // Verify we can parse a real-world GTK bookmarks file written by Nautilus.
        let text = concat!(
            "file:///home/user/Desktop Desktop\n",
            "file:///home/user/Documents Documents\n",
            "file:///home/user/Downloads Downloads\n",
            "file:///home/user/Music Music\n",
            "file:///home/user/Pictures Pictures\n",
            "file:///home/user/Videos Videos\n",
        );
        let entries = parse_bookmarks(text);
        assert_eq!(entries.len(), 6);
        assert_eq!(entries[0].label, "Desktop");
        assert_eq!(entries[5].label, "Videos");
        assert_eq!(entries[2].path, PathBuf::from("/home/user/Downloads"));
    }

    #[test]
    fn bl456_raw_filename_bytes_survive_shared_file_add_rename_save_and_remove() {
        use std::os::unix::ffi::OsStringExt;
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        crate::tenv::set_var("XDG_CONFIG_HOME", &config);
        let folder = tmp.path().join(std::ffi::OsString::from_vec(b"project-\xff%20".to_vec()));
        std::fs::create_dir(&folder).unwrap();
        add_bookmark(&folder, "Project").unwrap();
        let stored = std::fs::read_to_string(config.join("gtk-3.0/bookmarks")).unwrap();
        assert!(stored.contains("project-%FF%2520"), "GTK URI must encode the original filename bytes: {stored}");
        assert_eq!(load_bookmarks(), vec![Bookmark { label: "Project".into(), path: folder.clone() }]);
        assert!(rename_bookmark(&folder, "Renamed project").unwrap());
        let entries = load_bookmarks();
        assert_eq!(entries[0].path, folder);
        assert_eq!(entries[0].label, "Renamed project");
        let snapshot = tmp.path().join("saved-bookmarks");
        save_bookmarks_to(&snapshot, &entries).unwrap();
        assert_eq!(load_bookmarks_from(&snapshot), entries);
        assert!(remove_bookmark(&folder).unwrap());
        assert!(load_bookmarks().is_empty());
        assert!(folder.is_dir(), "removing a bookmark must preserve its actual folder");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
    }

    #[test]
    fn bl456_empty_or_relative_config_home_uses_shared_home_file() {
        let tmp = tempfile::tempdir().unwrap();
        crate::tenv::set_var("HOME", tmp.path());
        let folder = tmp.path().join("folder");
        std::fs::create_dir(&folder).unwrap();
        let expected = tmp.path().join(".config/gtk-3.0/bookmarks");
        for value in ["", "relative-config"] {
            crate::tenv::set_var("XDG_CONFIG_HOME", value);
            assert_eq!(bookmarks_path(), expected);
            add_bookmark(&folder, "Shared folder").unwrap();
            assert_eq!(load_bookmarks_from(&expected)[0].path, folder);
            assert!(remove_bookmark(&folder).unwrap());
        }
        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
    }

}
/// BL1185: Reorder bookmarks by moving the entry at `from_index` to `to_index`.
/// Returns the new ordering, or None if either index is out of bounds.
/// The returned vec can be passed to `save_bookmarks_to` to persist the reorder.
pub fn reorder_bookmarks(bookmarks: &[Bookmark], from_index: usize, to_index: usize) -> Option<Vec<Bookmark>> {
    if from_index >= bookmarks.len() || to_index >= bookmarks.len() || from_index == to_index {
        return None;
    }
    let mut result = bookmarks.to_vec();
    let entry = result.remove(from_index);
    result.insert(to_index, entry);
    Some(result)
}

/// BL1185: Sidebar bookmarks headless tests — user bookmarks render in sidebar
/// with correct order; drag reorder persists the new ordering.
#[cfg(test)]
mod bl1185_sidebar_bookmark_tests {
    use super::*;

    fn bm(label: &str, path: &str) -> Bookmark {
        Bookmark { label: label.into(), path: PathBuf::from(path) }
    }

    /// BL1185: load_bookmarks_from returns entries in file order, verifying
    /// the sidebar renders bookmarks in the order they were saved.
    #[test]
    fn bl1185_bookmarks_render_in_saved_order() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("bookmarks");
        std::fs::write(&path, "file:///home/user/Alpha Alpha\nfile:///home/user/Beta Beta\nfile:///home/user/Gamma Gamma\n").unwrap();
        let entries = load_bookmarks_from(&path);
        assert_eq!(entries.len(), 3, "BL1185: must load all three bookmarks");
        assert_eq!(entries[0].label, "Alpha", "BL1185: first bookmark must be Alpha");
        assert_eq!(entries[1].label, "Beta", "BL1185: second bookmark must be Beta");
        assert_eq!(entries[2].label, "Gamma", "BL1185: third bookmark must be Gamma");
    }

    /// BL1185: reorder_bookmarks moves an entry from one position to another,
    /// simulating a drag-reorder operation in the sidebar.
    #[test]
    fn bl1185_reorder_moves_entry_to_new_position() {
        let bookmarks = vec![bm("Alpha", "/a"), bm("Beta", "/b"), bm("Gamma", "/g")];
        // Drag Gamma (index 2) to position 0.
        let reordered = reorder_bookmarks(&bookmarks, 2, 0).expect("BL1185: valid reorder must succeed");
        assert_eq!(reordered[0].label, "Gamma", "BL1185: Gamma must move to front");
        assert_eq!(reordered[1].label, "Alpha", "BL1185: Alpha shifts right");
        assert_eq!(reordered[2].label, "Beta", "BL1185: Beta shifts right");
    }

    /// BL1185: reorder_bookmarks preserves all entries — no duplicates or losses.
    #[test]
    fn bl1185_reorder_preserves_all_entries() {
        let bookmarks = vec![bm("A", "/a"), bm("B", "/b"), bm("C", "/c"), bm("D", "/d")];
        let reordered = reorder_bookmarks(&bookmarks, 0, 3).expect("BL1185: valid reorder");
        assert_eq!(reordered.len(), bookmarks.len(), "BL1185: count must be preserved");
        let labels: Vec<&str> = reordered.iter().map(|b| b.label.as_str()).collect();
        assert!(labels.contains(&"A") && labels.contains(&"B") && labels.contains(&"C") && labels.contains(&"D"),
            "BL1185: all labels must survive reorder");
    }

    /// BL1185: reorder_bookmarks returns None for out-of-bounds indices,
    /// preventing invalid drag targets from corrupting the list.
    #[test]
    fn bl1185_reorder_rejects_out_of_bounds() {
        let bookmarks = vec![bm("A", "/a"), bm("B", "/b")];
        assert!(reorder_bookmarks(&bookmarks, 5, 0).is_none(), "BL1185: from_index OOB must fail");
        assert!(reorder_bookmarks(&bookmarks, 0, 5).is_none(), "BL1185: to_index OOB must fail");
        assert!(reorder_bookmarks(&[], 0, 0).is_none(), "BL1185: empty list must fail");
    }

    /// BL1185: reorder_bookmarks returns None when from == to (no-op),
    /// avoiding unnecessary file writes for identity drags.
    #[test]
    fn bl1185_reorder_same_index_is_noop() {
        let bookmarks = vec![bm("A", "/a"), bm("B", "/b")];
        assert!(reorder_bookmarks(&bookmarks, 1, 1).is_none(), "BL1185: same index must be no-op");
    }

    /// BL1185: reordered bookmarks persist correctly through save/load round-trip,
    /// verifying the sidebar will display the new order after a drag-reorder.
    #[test]
    fn bl1185_reordered_bookmarks_persist_through_save_load() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("bookmarks");
        let original = vec![bm("First", "/first"), bm("Second", "/second"), bm("Third", "/third")];
        save_bookmarks_to(&path, &original).unwrap();
        // Simulate drag: move Third (index 2) to position 0.
        let reordered = reorder_bookmarks(&original, 2, 0).expect("BL1185: valid reorder");
        save_bookmarks_to(&path, &reordered).unwrap();
        // Reload and verify order persisted.
        let reloaded = load_bookmarks_from(&path);
        assert_eq!(reloaded.len(), 3, "BL1185: all entries must survive round-trip");
        assert_eq!(reloaded[0].label, "Third", "BL1185: Third must be first after reorder");
        assert_eq!(reloaded[1].label, "First", "BL1185: First must be second after reorder");
        assert_eq!(reloaded[2].label, "Second", "BL1185: Second must be third after reorder");
    }

    /// BL1185: multiple sequential reorders compose correctly, simulating
    /// a user performing several drag-reorder operations in the sidebar.
    #[test]
    fn bl1185_sequential_reorders_compose_correctly() {
        let bookmarks = vec![bm("A", "/a"), bm("B", "/b"), bm("C", "/c"), bm("D", "/d")];
        // Move D to front: [D, A, B, C]
        let r1 = reorder_bookmarks(&bookmarks, 3, 0).unwrap();
        assert_eq!(r1[0].label, "D");
        // Move B (now index 2) to position 1: [D, B, A, C]
        let r2 = reorder_bookmarks(&r1, 2, 1).unwrap();
        assert_eq!(r2[0].label, "D", "BL1185: D stays at front");
        assert_eq!(r2[1].label, "B", "BL1185: B moves to second");
        assert_eq!(r2[2].label, "A", "BL1185: A shifts right");
        assert_eq!(r2[3].label, "C", "BL1185: C stays at end");
    }

    }

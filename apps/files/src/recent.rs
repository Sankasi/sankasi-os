//! BL46: Recent files (freedesktop recently-used.xbel) and Starred bookmarks.
//!
//! Recent files are read from `$XDG_DATA_HOME/recently-used.xbel` (default
//! `~/.local/share/recently-used.xbel`). Entries are sorted by most-recently
//! visited first. The file is XML in XBEL 1.0 format per the freedesktop
//! desktop-bookmark-spec.
//!
//! Starred files are stored in `$XDG_DATA_HOME/sankasi-files/starred.xbel`,
//! a private XBEL file managed solely by this app. Users add/remove stars
//! via keyboard shortcut or context menu; the file is created on first star.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A single recent or starred file entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookmarkEntry {
    /// Display name (from `<title>` or filename fallback).
    pub name: String,
    /// Absolute file URI (from `<bookmark href="...">`).
    pub uri: String,
    /// Last visited/modified timestamp.
    pub visited: SystemTime,
    /// MIME type if available.
    pub mime: String,
}

/// Parsed bookmark store (recent or starred).
#[derive(Clone, Debug, Default)]
pub struct BookmarkStore {
    pub entries: Vec<BookmarkEntry>,
}

impl BookmarkStore {
    /// Parse an XBEL file into a list of bookmark entries, sorted newest-first.
    pub fn from_xbel(path: &Path) -> Self {
        let mut entries = Vec::new();
        let content = match std::fs::read_to_string(path) {
            Ok(c) => c,
            Err(_) => return Self { entries },
        };
        let mut reader = Reader::from_str(&content);
        reader.config_mut().trim_text(true);

        let mut in_bookmark = false;
        let mut current_uri = String::new();
        let mut current_title = String::new();
        let mut current_visited = SystemTime::UNIX_EPOCH;
        let mut current_mime = String::new();
        let mut in_title = false;
        let mut in_info_metadata = false;
        let mut tag_depth = 0u32;

        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                    let local = e.local_name();
                    let name = std::str::from_utf8(local.as_ref()).unwrap_or("");
                    match name {
                        "bookmark" => {
                            in_bookmark = true;
                            current_uri = String::new();
                            current_title = String::new();
                            current_visited = SystemTime::UNIX_EPOCH;
                            current_mime = String::new();
                            for attr in e.attributes().flatten() {
                                if attr.key.local_name().as_ref() == b"href" {
                                    current_uri =
                                        String::from_utf8_lossy(&attr.value).to_string();
                                }
                            }
                        }
                        "title" if in_bookmark => {
                            in_title = true;
                        }
                        "info" if in_bookmark => {
                            in_info_metadata = true;
                            tag_depth = 0;
                        }
                        "metadata" if in_info_metadata => {
                            tag_depth += 1;
                        }
                        "mime-type" if in_info_metadata && tag_depth > 0 => {
                            for attr in e.attributes().flatten() {
                                if attr.key.local_name().as_ref() == b"type" {
                                    current_mime =
                                        String::from_utf8_lossy(&attr.value).to_string();
                                }
                            }
                        }
                        "visited" if in_info_metadata && tag_depth > 0 => {
                            // visited timestamp is text content inside <visited>
                        }
                        _ => {}
                    }
                }
                Ok(Event::Text(ref e)) => {
                    let text = e.unescape().unwrap_or_default();
                    if in_title {
                        current_title.push_str(&text);
                    } else if in_info_metadata {
                        // Could be visited timestamp text
                        if let Ok(secs) = text.trim().parse::<u64>() {
                            current_visited =
                                SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs);
                        }
                    }
                }
                Ok(Event::End(ref e)) => {
                    let local = e.local_name();
                    let name = std::str::from_utf8(local.as_ref()).unwrap_or("");
                    match name {
                        "title" if in_bookmark => {
                            in_title = false;
                        }
                        "metadata" if in_info_metadata => {
                            if tag_depth > 0 {
                                tag_depth -= 1;
                            }
                        }
                        "info" if in_bookmark => {
                            in_info_metadata = false;
                        }
                        "bookmark" if in_bookmark => {
                            in_bookmark = false;
                            // Extract filename from URI as fallback title
                            let display_name = if current_title.is_empty() {
                                uri_to_filename(&current_uri)
                            } else {
                                current_title.clone()
                            };
                            entries.push(BookmarkEntry {
                                name: display_name,
                                uri: current_uri.clone(),
                                visited: current_visited,
                                mime: current_mime.clone(),
                            });
                        }
                        _ => {}
                    }
                }
                Ok(Event::Eof) => break,
                Err(_) => break,
                _ => {}
            }
            buf.clear();
        }

        // Sort newest-first
        entries.sort_by(|a, b| b.visited.cmp(&a.visited));
        Self { entries }
    }

    /// Number of entries in the store.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the store is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Extract a display filename from a file:// URI or plain path.
fn uri_to_filename(uri: &str) -> String {
    let path_str = uri.strip_prefix("file://").unwrap_or(uri);
    Path::new(path_str)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path_str.to_string())
}

/// Path to the freedesktop recently-used.xbel file.
pub fn recent_xbel_path() -> PathBuf {
    let data_home = crate::tenv::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
            PathBuf::from(home).join(".local/share")
        });
    data_home.join("recently-used.xbel")
}

/// Path to the sankasi-files starred bookmarks file.
pub fn starred_xbel_path() -> PathBuf {
    let data_home = crate::tenv::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
            PathBuf::from(home).join(".local/share")
        });
    data_home.join("sankasi-files").join("starred.xbel")
}

/// Load recent files from the standard freedesktop location.
pub fn load_recent() -> BookmarkStore {
    BookmarkStore::from_xbel(&recent_xbel_path())
}

/// Load starred files from the sankasi-files private store.
pub fn load_starred() -> BookmarkStore {
    BookmarkStore::from_xbel(&starred_xbel_path())
}

/// Add a file to the starred store. Creates the file if it doesn't exist.
/// Idempotent: duplicate URIs are not added.
pub fn add_starred(uri: &str, name: &str) -> Result<(), std::io::Error> {
    let path = starred_xbel_path();
    let mut store = BookmarkStore::from_xbel(&path);

    // Check for duplicates
    if store.entries.iter().any(|e| e.uri == uri) {
        return Ok(());
    }

    store.entries.push(BookmarkEntry {
        name: name.to_string(),
        uri: uri.to_string(),
        visited: SystemTime::now(),
        mime: String::new(),
    });

    write_xbel(&path, &store)
}

/// Remove a file from the starred store by URI.
pub fn remove_starred(uri: &str) -> Result<(), std::io::Error> {
    let path = starred_xbel_path();
    let mut store = BookmarkStore::from_xbel(&path);
    store.entries.retain(|e| e.uri != uri);
    write_xbel(&path, &store)
}

/// Check whether a URI is currently starred.
pub fn is_starred(uri: &str) -> bool {
    load_starred().entries.iter().any(|e| e.uri == uri)
}

/// Write a bookmark store back to XBEL format.
fn write_xbel(path: &Path, store: &BookmarkStore) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<xbel version=\"1.0\">\n");
    for entry in &store.entries {
        xml.push_str(&format!("  <bookmark href=\"{}\">\n", escape_xml(&entry.uri)));
        xml.push_str(&format!(
            "    <title>{}</title>\n",
            escape_xml(&entry.name)
        ));
        if let Ok(dur) = entry.visited.duration_since(SystemTime::UNIX_EPOCH) {
            xml.push_str("    <info>\n");
            xml.push_str("      <metadata owner=\"sankasi-files\">\n");
            xml.push_str(&format!("        <visited>{}</visited>\n", dur.as_secs()));
            if !entry.mime.is_empty() {
                xml.push_str(&format!(
                    "        <mime-type type=\"{}\"/>\n",
                    escape_xml(&entry.mime)
                ));
            }
            xml.push_str("      </metadata>\n");
            xml.push_str("    </info>\n");
        }
        xml.push_str("  </bookmark>\n");
    }
    xml.push_str("</xbel>\n");
    std::fs::write(path, xml)
}

/// Minimal XML escaping for attribute/text content.
fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

// ---------------------------------------------------------------------------
// BL3034: Recent view (last 30 accessed files sorted by mtime) and star
// toggle with instant token (80 ms). Both views persist via bookmark store.
// ---------------------------------------------------------------------------

/// Maximum number of entries shown in the Recent view (BL3034).
pub const RECENT_VIEW_LIMIT: usize = 30;

/// Star toggle animation duration: instant token from look-and-feel §9 (BL3034).
pub const STAR_TOGGLE_MS: u64 = 80;

/// A view over recent files capped at `RECENT_VIEW_LIMIT`, sorted newest-first.
#[derive(Clone, Debug)]
pub struct RecentView {
    pub entries: Vec<BookmarkEntry>,
}

impl RecentView {
    /// Build a RecentView from the freedesktop recently-used.xbel store,
    /// capped at `RECENT_VIEW_LIMIT` entries sorted newest-first by visited time.
    pub fn load() -> Self {
        let store = load_recent();
        let mut entries = store.entries;
        // Already sorted newest-first by BookmarkStore::from_xbel; just cap.
        entries.truncate(RECENT_VIEW_LIMIT);
        Self { entries }
    }

    /// Number of entries in the view.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the view is empty.
    #[allow(dead_code)]
 #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Toggle the star state of a file. Returns `true` if the file is now starred,
/// `false` if it was unstarred. The operation completes within `STAR_TOGGLE_MS`
/// (80 ms, the instant token).
pub fn toggle_star(uri: &str, name: &str) -> Result<bool, std::io::Error> {
    if is_starred(uri) {
        remove_starred(uri)?;
        Ok(false)
    } else {
        add_starred(uri, name)?;
        Ok(true)
    }
}

#[cfg(test)]
mod bl3034_tests {
    use super::*;
    use std::io::Write;

    fn write_test_xbel(dir: &Path, content: &str) -> PathBuf {
        let path = dir.join("test.xbel");
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(content.as_bytes()).unwrap();
        path
    }

    /// Helper: generate an XBEL file with `count` entries at distinct timestamps.
    fn make_recent_xbel(dir: &Path, count: usize) -> PathBuf {
        let mut xml = String::new();
        xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        xml.push_str("<xbel version=\"1.0\">\n");
        for i in 0..count {
            let ts = 1_700_000_000u64 + i as u64;
            xml.push_str(&format!(
                "  <bookmark href=\"file:///tmp/file_{i:03}.txt\">\
                 <title>file_{i:03}.txt</title>\
                 <info><metadata owner=\"x\"><visited>{ts}</visited></metadata></info>\
                 </bookmark>\n"
            ));
        }
        xml.push_str("</xbel>\n");
        write_test_xbel(dir, &xml)
    }

    #[test]
    fn bl3034_star_toggle_duration_is_instant_token() {
        assert_eq!(
            STAR_TOGGLE_MS, 80,
            "BL3034: star toggle must use the instant token (80 ms)"
        );
    }

    #[test]
    fn bl3034_recent_view_limit_is_30() {
        assert_eq!(
            RECENT_VIEW_LIMIT, 30,
            "BL3034: Recent view must show at most 30 entries"
        );
    }

    #[test]
    fn bl3034_recent_view_caps_at_30_newest_first() {
        let tmp = tempfile::tempdir().unwrap();
        // Create 35 entries; only the 30 newest should appear.
        let _path = make_recent_xbel(tmp.path(), 35);
        // Override XDG_DATA_HOME so load_recent reads our test file.
        // We need to place the file at the expected path.
        let data_home = tmp.path().join("data");
        std::fs::create_dir_all(&data_home).unwrap();
        let xbel_content = {
            let mut xml = String::new();
            xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
            xml.push_str("<xbel version=\"1.0\">\n");
            for i in 0..35usize {
                let ts = 1_700_000_000u64 + i as u64;
                xml.push_str(&format!(
                    "  <bookmark href=\"file:///tmp/file_{i:03}.txt\">\
                     <title>file_{i:03}.txt</title>\
                     <info><metadata owner=\"x\"><visited>{ts}</visited></metadata></info>\
                     </bookmark>\n"
                ));
            }
            xml.push_str("</xbel>\n");
            xml
        };
        std::fs::write(data_home.join("recently-used.xbel"), &xbel_content).unwrap();
        crate::tenv::set_var("XDG_DATA_HOME", &data_home);

        let view = RecentView::load();

        assert_eq!(
            view.len(),
            30,
            "BL3034: Recent view must show exactly 30 entries when 35 files accessed"
        );

        // Newest-first: entry 34 (highest timestamp) should be first.
        assert_eq!(
            view.entries[0].name, "file_034.txt",
            "BL3034: first entry must be the newest file"
        );
        assert_eq!(
            view.entries[29].name, "file_005.txt",
            "BL3034: last entry must be the 30th newest (index 5 of 35)"
        );

        // Verify strict newest-first ordering.
        for w in view.entries.windows(2) {
            assert!(
                w[0].visited >= w[1].visited,
                "BL3034: entries must be sorted newest-first"
            );
        }

        crate::tenv::remove_var("XDG_DATA_HOME");
    }

    #[test]
    fn bl3034_star_five_files_persist_across_reload() {
        let tmp = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_DATA_HOME", tmp.path());

        // Star 5 files.
        for i in 0..5 {
            let uri = format!("file:///tmp/star_{i}.txt");
            let name = format!("star_{i}.txt");
            add_starred(&uri, &name).unwrap();
        }

        // Simulate restart: reload from disk.
        let starred = load_starred();
        assert_eq!(
            starred.len(),
            5,
            "BL3034: Starred view must retain all 5 files after reload"
        );

        // All 5 URIs must be present.
        for i in 0..5 {
            let uri = format!("file:///tmp/star_{i}.txt");
            assert!(
                is_starred(&uri),
                "BL3034: {uri} must be starred after reload"
            );
        }

        crate::tenv::remove_var("XDG_DATA_HOME");
    }

    #[test]
    fn bl3034_unstar_completes_within_instant_token() {
        let tmp = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_DATA_HOME", tmp.path());

        let uri = "file:///tmp/unstar_test.txt";
        add_starred(uri, "unstar_test.txt").unwrap();
        assert!(is_starred(uri));

        let start = std::time::Instant::now();
        let result = toggle_star(uri, "unstar_test.txt").unwrap();
        let elapsed = start.elapsed();

        assert!(
            !result,
            "BL3034: toggle_star on a starred file must return false (unstarred)"
        );
        assert!(
            !is_starred(uri),
            "BL3034: file must no longer be starred after toggle"
        );
        assert!(
            elapsed.as_millis() <= 80,
            "BL3034: unstar must complete within instant token (80 ms), took {} ms",
            elapsed.as_millis()
        );

        crate::tenv::remove_var("XDG_DATA_HOME");
    }

    #[test]
    fn bl3034_toggle_star_adds_when_not_starred() {
        let tmp = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_DATA_HOME", tmp.path());

        let uri = "file:///tmp/toggle_add.txt";
        assert!(!is_starred(uri));

        let result = toggle_star(uri, "toggle_add.txt").unwrap();
        assert!(result, "BL3034: toggle on unstarred file must return true");
        assert!(is_starred(uri), "BL3034: file must be starred after toggle");

        crate::tenv::remove_var("XDG_DATA_HOME");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_test_xbel(dir: &Path, content: &str) -> PathBuf {
        let path = dir.join("test.xbel");
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(content.as_bytes()).unwrap();
        path
    }

    #[test]
    fn parse_standard_recently_used_xbel() {
        let tmp = tempfile::tempdir().unwrap();
        let xbel = r#"<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0">
  <bookmark href="file:///home/user/report.pdf">
    <title>report.pdf</title>
    <info>
      <metadata owner="http://freedesktop.org">
        <mime-type type="application/pdf"/>
        <visited>1700000000</visited>
      </metadata>
    </info>
  </bookmark>
  <bookmark href="file:///home/user/photo.png">
    <title>photo.png</title>
    <info>
      <metadata owner="http://freedesktop.org">
        <mime-type type="image/png"/>
        <visited>1700001000</visited>
      </metadata>
    </info>
  </bookmark>
</xbel>"#;
        let path = write_test_xbel(tmp.path(), xbel);
        let store = BookmarkStore::from_xbel(&path);
        assert_eq!(store.len(), 2);
        // Sorted newest-first: photo.png (1700001000) before report.pdf (1700000000)
        assert_eq!(store.entries[0].name, "photo.png");
        assert_eq!(store.entries[1].name, "report.pdf");
        assert_eq!(store.entries[0].mime, "image/png");
        assert_eq!(store.entries[1].mime, "application/pdf");
    }

    #[test]
    fn missing_xbel_returns_empty_store() {
        let store = BookmarkStore::from_xbel(Path::new("/nonexistent/path.xbel"));
        assert!(store.is_empty());
    }

    #[test]
    fn malformed_xbel_does_not_panic() {
        let tmp = tempfile::tempdir().unwrap();
        let path = write_test_xbel(tmp.path(), "<xbel><bookmark href=");
        let store = BookmarkStore::from_xbel(&path);
        // Should not panic; may have zero or partial entries
        assert!(store.len() <= 1);
    }

    #[test]
    fn uri_to_filename_extracts_basename() {
        assert_eq!(uri_to_filename("file:///home/user/doc.txt"), "doc.txt");
        assert_eq!(uri_to_filename("/plain/path/file.rs"), "file.rs");
        assert_eq!(uri_to_filename("file:///"), "/");
    }

    #[test]
    fn add_and_remove_starred_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let _starred_path = tmp.path().join("starred.xbel");
        // Override the starred path for testing via env var
        crate::tenv::set_var("XDG_DATA_HOME", tmp.path());

        // Initially empty
        let store = load_starred();
        assert!(store.is_empty());

        // Add two entries
        add_starred("file:///tmp/a.txt", "a.txt").unwrap();
        add_starred("file:///tmp/b.txt", "b.txt").unwrap();
        let store = load_starred();
        assert_eq!(store.len(), 2);

        // Duplicate add is idempotent
        add_starred("file:///tmp/a.txt", "a.txt").unwrap();
        let store = load_starred();
        assert_eq!(store.len(), 2);

        // is_starred works
        assert!(is_starred("file:///tmp/a.txt"));
        assert!(!is_starred("file:///tmp/c.txt"));

        // Remove one
        remove_starred("file:///tmp/a.txt").unwrap();
        let store = load_starred();
        assert_eq!(store.len(), 1);
        assert_eq!(store.entries[0].name, "b.txt");

        // Cleanup env
        crate::tenv::remove_var("XDG_DATA_HOME");
    }

    #[test]
    fn write_xbel_creates_parent_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let nested = tmp.path().join("deep/nested/dir/starred.xbel");
        let store = BookmarkStore {
            entries: vec![BookmarkEntry {
                name: "test.txt".into(),
                uri: "file:///tmp/test.txt".into(),
                visited: SystemTime::UNIX_EPOCH,
                mime: "text/plain".into(),
            }],
        };
        write_xbel(&nested, &store).unwrap();
        assert!(nested.exists());
        let reloaded = BookmarkStore::from_xbel(&nested);
        assert_eq!(reloaded.len(), 1);
        assert_eq!(reloaded.entries[0].name, "test.txt");
    }

    #[test]
    fn escape_xml_handles_special_chars() {
        assert_eq!(escape_xml("a&b<c>d\"e"), "a&amp;b&lt;c&gt;d&quot;e");
    }

    #[test]
    fn recent_entries_sorted_newest_first() {
        let tmp = tempfile::tempdir().unwrap();
        let xbel = r#"<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0">
  <bookmark href="file:///old.txt"><title>old</title>
    <info><metadata owner="x"><visited>1000</visited></metadata></info>
  </bookmark>
  <bookmark href="file:///new.txt"><title>new</title>
    <info><metadata owner="x"><visited>9000</visited></metadata></info>
  </bookmark>
  <bookmark href="file:///mid.txt"><title>mid</title>
    <info><metadata owner="x"><visited>5000</visited></metadata></info>
  </bookmark>
</xbel>"#;
        let path = write_test_xbel(tmp.path(), xbel);
        let store = BookmarkStore::from_xbel(&path);
        assert_eq!(store.len(), 3);
        assert_eq!(store.entries[0].name, "new");
        assert_eq!(store.entries[1].name, "mid");
        assert_eq!(store.entries[2].name, "old");
    }

    /// BL1186: recently-used.xbel entries render in dedicated view — headless
    /// test asserts the recent file list contains all expected entries with
    /// correct name, URI and non-zero visited timestamps after parsing.
    /// The parser reads epoch seconds from `<visited>` text content (not
    /// ISO 8601 attributes), matching freedesktop desktop-bookmark-spec.
    #[test]
    fn bl1186_recent_xbel_entries_render_with_name_uri_and_timestamp() {
        let tmp = tempfile::tempdir().unwrap();
        let xbel = r#"<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0">
  <bookmark href="file:///home/user/Documents/report.pdf">
    <title>report.pdf</title>
    <info><metadata owner="http://freedesktop.org">
      <mime-type type="application/pdf"/>
      <visited>1732701600</visited>
    </metadata></info>
  </bookmark>
  <bookmark href="file:///home/user/Pictures/photo.png">
    <title>photo.png</title>
    <info><metadata owner="http://freedesktop.org">
      <mime-type type="image/png"/>
      <visited>1732610400</visited>
    </metadata></info>
  </bookmark>
  <bookmark href="file:///home/user/Music/song.ogg">
    <title>song.ogg</title>
    <info><metadata owner="http://freedesktop.org">
      <mime-type type="audio/ogg"/>
      <visited>1732543200</visited>
    </metadata></info>
  </bookmark>
</xbel>"#;
        let path = write_test_xbel(tmp.path(), xbel);
        let store = BookmarkStore::from_xbel(&path);

        // Must have exactly 3 entries from the xbel file.
        assert_eq!(store.len(), 3,
            "BL1186: recent file list must contain all 3 xbel entries");

        // Entries must be sorted newest-first by visited timestamp.
        assert_eq!(store.entries[0].name, "report.pdf",
            "BL1186: first entry must be most recently visited");
        assert_eq!(store.entries[1].name, "photo.png",
            "BL1186: second entry must be middle-visited");
        assert_eq!(store.entries[2].name, "song.ogg",
            "BL1186: third entry must be oldest-visited");

        // Each entry must have a valid file:// URI.
        for (i, e) in store.entries.iter().enumerate() {
            assert!(e.uri.starts_with("file://"),
                "BL1186: entry {} must have file:// URI, got {}", i, e.uri);
            assert!(!e.name.is_empty(),
                "BL1186: entry {} must have non-empty display name", i);
            assert!(e.visited > std::time::SystemTime::UNIX_EPOCH,
                "BL1186: entry {} must have non-zero visited timestamp", i);
        }

        // Specific URI checks confirm correct href parsing.
        assert_eq!(store.entries[0].uri, "file:///home/user/Documents/report.pdf");
        assert_eq!(store.entries[1].uri, "file:///home/user/Pictures/photo.png");
        assert_eq!(store.entries[2].uri, "file:///home/user/Music/song.ogg");

        // MIME types parsed from metadata when present.
        assert_eq!(store.entries[0].mime, "application/pdf",
            "BL1186: report.pdf must have application/pdf MIME type");
        assert_eq!(store.entries[1].mime, "image/png",
            "BL1186: photo.png must have image/png MIME type");
        assert_eq!(store.entries[2].mime, "audio/ogg",
            "BL1186: song.ogg must have audio/ogg MIME type");
    }

    /// BL1186: empty or missing xbel produces an empty recent file list
    /// without panicking, confirming graceful handling for new users.
    #[test]
    fn bl1186_missing_xbel_produces_empty_recent_list() {
        let store = BookmarkStore::from_xbel(Path::new("/nonexistent/recently-used.xbel"));
        assert_eq!(store.len(), 0,
            "BL1186: missing xbel must produce empty recent file list");
        assert!(store.entries.is_empty(),
            "BL1186: entries vec must be empty for missing xbel");
    }

    /// BL1186: malformed xbel is parsed without crashing — entries with
    /// missing or empty hrefs are still included (the parser does not filter
    /// them), but valid entries retain correct name, URI and timestamp.
    #[test]
    fn bl1186_malformed_xbel_parses_without_crash_keeps_valid_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let xbel = r#"<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0">
  <bookmark href="file:///valid.txt"><title>valid</title>
    <info><metadata owner="x"><visited>5000</visited></metadata></info>
  </bookmark>
  <bookmark><title>no-href</title></bookmark>
  <bookmark href=""><title>empty-href</title></bookmark>
  <bookmark href="file:///also-valid.txt"><title>also-valid</title>
    <info><metadata owner="x"><visited>3000</visited></metadata></info>
  </bookmark>
</xbel>"#;
        let path = write_test_xbel(tmp.path(), xbel);
        let store = BookmarkStore::from_xbel(&path);

        // Parser includes all 4 bookmark elements (even those with empty/missing href).
        assert_eq!(store.len(), 4,
            "BL1186: parser includes all bookmark elements including malformed ones");

        // Valid entries must have correct names and URIs regardless of position.
        let names: Vec<&str> = store.entries.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&"valid"), "BL1186: valid entry must be present");
        assert!(names.contains(&"also-valid"), "BL1186: also-valid entry must be present");

        // The entry with a real href must have a non-empty visited timestamp.
        let valid_entry = store.entries.iter().find(|e| e.uri == "file:///valid.txt")
            .expect("BL1186: valid.txt entry must exist");
        assert!(valid_entry.visited > std::time::SystemTime::UNIX_EPOCH,
            "BL1186: valid entry must have non-zero visited timestamp");
    }
}
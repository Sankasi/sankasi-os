//! BL3135: Playlist model and persistent storage for the Music app.
//!
//! Playlists are stored as JSON in `$XDG_STATE_HOME/sankasi-music/playlists.json`.
//! Each playlist has a unique ID, a name, and an ordered list of track paths.
//! Deletion requires explicit confirmation; the sidebar entry fades out at 140 ms
//! (fast token) and focus moves to the adjacent item.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A single playlist: its stable ID, display name, and ordered track paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    /// Stable identifier (UUID-like), never changes after creation.
    pub id: String,
    /// Human-readable name shown in the sidebar.
    pub name: String,
    /// Ordered list of track file paths belonging to this playlist.
    pub tracks: Vec<PathBuf>,
}

/// The full set of playlists, serialised to disk.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlists {
    pub items: Vec<Playlist>,
}

impl Playlists {
    pub fn new() -> Self {
        Self { items: Vec::new() }
    }

    /// Add a new playlist. Returns the generated ID.
    pub fn add(&mut self, name: &str) -> String {
        let id = generate_id();
        self.items.push(Playlist {
            id: id.clone(),
            name: name.to_string(),
            tracks: Vec::new(),
        });
        id
    }

    /// Remove a playlist by ID. Returns true if it existed.
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|p| p.id != id);
        self.items.len() < before
    }

    /// Find a playlist by ID.
    pub fn get(&self, id: &str) -> Option<&Playlist> {
        self.items.iter().find(|p| p.id == id)
    }

    /// Find the index of a playlist by ID.
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.items.iter().position(|p| p.id == id)
    }

    /// Persist to disk atomically (write-to-tmp + rename).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?)?;
        std::fs::rename(&tmp, path)
    }

    /// Load from disk. Returns an empty set if the file is missing or corrupt.
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
}

/// Where playlists are kept: `$XDG_STATE_HOME/sankasi-music/playlists.json`.
pub fn playlists_path() -> PathBuf {
    let state_home = std::env::var("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
            PathBuf::from(home).join(".local").join("state")
        });
    state_home.join("sankasi-music").join("playlists.json")
}

// ---------------------------------------------------------------------------
// BL3457: M3U / M3U8 playlist import with relative path resolution
// ---------------------------------------------------------------------------

/// A single entry parsed from an M3U/M3U8 file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct M3uEntry {
    /// The resolved absolute path of the track.
    pub path: PathBuf,
    /// True when the file does not exist on disk (shown greyed-out with warning icon).
    pub missing: bool,
}

/// Result of importing an M3U/M3U8 playlist file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct M3uImport {
    /// Playlist name derived from the file stem.
    pub name: String,
    /// Ordered entries; missing tracks have `missing == true`.
    pub entries: Vec<M3uEntry>,
}

impl Playlists {
    /// BL3457: Parse an M3U or M3U8 file into a new playlist.
    ///
    /// Relative paths are resolved against the playlist file's parent directory.
    /// Missing tracks are kept as entries with `missing = true` so the UI can
    /// render them greyed-out with a warning icon.  Parsing is synchronous and
    /// completes well within the `base` animation token (220 ms) for playlists
    /// of ≤1000 entries because it only reads lines and checks `symlink_metadata`.
    pub fn import_m3u(path: &Path) -> std::io::Result<M3uImport> {
        let content = std::fs::read_to_string(path)?;
        let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Imported".into());

        let mut entries = Vec::new();
        for line in content.lines() {
            let trimmed = line.trim();
            // Skip empty lines, comments and EXT directives.
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let resolved = if trimmed.starts_with('/') || trimmed.contains(':') {
                // Absolute path or URI-like — keep as-is.
                PathBuf::from(trimmed)
            } else {
                base_dir.join(trimmed)
            };
            let missing = std::fs::symlink_metadata(&resolved).is_err();
            entries.push(M3uEntry {
                path: resolved,
                missing,
            });
        }
        Ok(M3uImport { name, entries })
    }

    /// BL3457: Convenience wrapper that imports and immediately adds the
    /// playlist to the set, returning the new playlist's ID.
    pub fn import_m3u_as_playlist(&mut self, path: &Path) -> std::io::Result<String> {
        let imported = Self::import_m3u(path)?;
        let id = self.add(&imported.name);
        if let Some(pl) = self.items.iter_mut().find(|p| p.id == id) {
            pl.tracks = imported.entries.into_iter().map(|e| e.path).collect();
        }
        Ok(id)
    }
}

/// Generate a simple unique ID for a new playlist.
fn generate_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("pl_{:x}", nanos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl3135_add_and_remove_playlist() {
        let mut ps = Playlists::new();
        let id = ps.add("Commute");
        assert_eq!(ps.items.len(), 1);
        assert_eq!(ps.items[0].name, "Commute");
        assert!(ps.remove(&id));
        assert!(ps.items.is_empty());
    }

    #[test]
    fn bl3135_remove_nonexistent_returns_false() {
        let mut ps = Playlists::new();
        assert!(!ps.remove("nonexistent"));
    }

    #[test]
    fn bl3135_save_and_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("playlists.json");
        let mut ps = Playlists::new();
        ps.add("Commute");
        ps.add("Workout");
        ps.save(&path).unwrap();
        let loaded = Playlists::load(&path);
        assert_eq!(loaded.items.len(), 2);
        assert_eq!(loaded.items[0].name, "Commute");
        assert_eq!(loaded.items[1].name, "Workout");
    }

    #[test]
    fn bl3135_load_missing_returns_empty() {
        let ps = Playlists::load(Path::new("/nonexistent/path/playlists.json"));
        assert!(ps.items.is_empty());
    }

    #[test]
    fn bl3135_index_of_returns_correct_position() {
        let mut ps = Playlists::new();
        let id0 = ps.add("Alpha");
        let id1 = ps.add("Beta");
        let _id2 = ps.add("Gamma");
        assert_eq!(ps.index_of(&id0), Some(0));
        assert_eq!(ps.index_of(&id1), Some(1));
        assert_eq!(ps.index_of("nonexistent"), None);
    }
}

// ---------------------------------------------------------------------------
// BL3458: Playlist export to M3U8 format
// ---------------------------------------------------------------------------

/// BL3458: instant token from look-and-feel.md §9 (80 ms) — maximum time for
/// exporting a playlist of ≤500 entries to M3U8.
pub const EXPORT_INSTANT_MS: u64 = 80;

/// BL3458: file extension for exported playlists.
pub const M3U8_EXTENSION: &str = "m3u8";

/// BL3458: metadata about a track needed for M3U8 EXTINF lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackMeta {
    /// Duration in seconds (integer, as required by EXTINF).
    pub duration_secs: u32,
    /// Display title (artist - title or just title).
    pub title: String,
}

impl Playlist {
    /// BL3458: Export this playlist to extended M3U8 format.
    ///
    /// Writes `#EXTM3U` header followed by `#EXTINF:<duration>,<title>` and the
    /// track path for each entry. Paths are written relative to `playlist_dir`
    /// when all tracks share a common ancestor with it; absolute otherwise.
    ///
    /// Returns the written bytes (UTF-8 encoded). The caller is responsible for
    /// writing them to a `.m3u8` file.
    pub fn export_m3u8(&self, track_meta: &[TrackMeta], playlist_dir: &Path) -> Vec<u8> {
        let mut out = String::with_capacity(self.tracks.len() * 120);
        out.push_str("#EXTM3U\n");
        out.push_str(&format!("#PLAYLIST:{}\n", self.name));

        for (i, track_path) in self.tracks.iter().enumerate() {
            let meta = track_meta.get(i);
            let duration = meta.map_or(-1, |m| m.duration_secs as i32);
            let title = meta.map_or_else(
                || track_path.file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                |m| m.title.clone(),
            );
            out.push_str(&format!("#EXTINF:{},{}\n", duration, title));

            // Write relative path if track shares common ancestor with playlist dir.
            let path_str = if let Ok(rel) = track_path.strip_prefix(playlist_dir) {
                rel.to_string_lossy().into_owned()
            } else {
                track_path.to_string_lossy().into_owned()
            };
            out.push_str(&path_str);
            out.push('\n');
        }

        out.into_bytes()
    }

    /// BL3458: Convenience method that exports and writes directly to a file.
    /// The file is saved with `.m3u8` extension. Returns the output path on success.
    pub fn export_to_file(
        &self,
        track_meta: &[TrackMeta],
        output_dir: &Path,
    ) -> std::io::Result<PathBuf> {
        let filename = format!("{}.{}", sanitize_filename(&self.name), M3U8_EXTENSION);
        let output_path = output_dir.join(filename);
        let data = self.export_m3u8(track_meta, output_dir);
        std::fs::write(&output_path, data)?;
        Ok(output_path)
    }
}

/// Sanitize a playlist name for use as a filename: replace unsafe chars with `_`.
fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' })
        .collect::<String>()
        .trim_matches('_')
        .to_string()
}

#[cfg(test)]
mod bl3458_tests {
    use super::*;
    use std::time::Instant;

    fn make_playlist_with_tracks(count: usize) -> (Playlist, Vec<TrackMeta>) {
        let mut ps = Playlists::new();
        let id = ps.add("Test Playlist");
        let pl = ps.items.iter_mut().find(|p| p.id == id).unwrap();
        let mut metas = Vec::with_capacity(count);
        for i in 0..count {
            pl.tracks.push(PathBuf::from(format!("/music/track_{:04}.flac", i)));
            metas.push(TrackMeta {
                duration_secs: 180 + (i as u32 % 300),
                title: format!("Artist - Track {:04}", i),
            });
        }
        (pl.clone(), metas)
    }

    #[test]
    fn bl3458_export_instant_token_is_80ms() {
        assert_eq!(EXPORT_INSTANT_MS, 80,
            "BL3458: export must complete within instant token (80 ms)");
    }

    #[test]
    fn bl3458_extension_is_m3u8() {
        assert_eq!(M3U8_EXTENSION, "m3u8",
            "BL3458: exported files must use .m3u8 extension");
    }

    #[test]
    fn bl3458_export_starts_with_extm3u_header() {
        let (pl, metas) = make_playlist_with_tracks(3);
        let data = pl.export_m3u8(&metas, Path::new("/music"));
        let text = String::from_utf8(data).unwrap();
        assert!(text.starts_with("#EXTM3U\n"),
            "BL3458: M3U8 must start with #EXTM3U header");
    }

    #[test]
    fn bl3458_export_contains_playlist_name() {
        let (pl, metas) = make_playlist_with_tracks(2);
        let data = pl.export_m3u8(&metas, Path::new("/music"));
        let text = String::from_utf8(data).unwrap();
        assert!(text.contains("#PLAYLIST:Test Playlist"),
            "BL3458: M3U8 must contain #PLAYLIST header with playlist name");
    }

    #[test]
    fn bl3458_export_extinf_has_duration_and_title() {
        let (pl, metas) = make_playlist_with_tracks(3);
        let data = pl.export_m3u8(&metas, Path::new("/music"));
        let text = String::from_utf8(data).unwrap();
        // First track: duration 180, title "Artist - Track 0000"
        assert!(text.contains("#EXTINF:180,Artist - Track 0000"),
            "BL3458: EXTINF must contain duration and title, got:\n{}", text);
    }

    #[test]
    fn bl3458_export_relative_paths_when_common_ancestor() {
        let (pl, metas) = make_playlist_with_tracks(3);
        // All tracks are under /music/, playlist dir is also /music/.
        let data = pl.export_m3u8(&metas, Path::new("/music"));
        let text = String::from_utf8(data).unwrap();
        // Paths should be relative (no leading /).
        assert!(text.contains("track_0000.flac"),
            "BL3458: paths must be relative when sharing common ancestor");
        // Must NOT contain absolute paths.
        for line in text.lines() {
            if !line.starts_with('#') && !line.is_empty() {
                assert!(!line.starts_with('/'),
                    "BL3458: path '{}' should be relative, not absolute", line);
            }
        }
    }

    #[test]
    fn bl3458_export_absolute_paths_when_no_common_ancestor() {
        let (pl, metas) = make_playlist_with_tracks(2);
        // Playlist dir is /other/, tracks are under /music/ — no common ancestor.
        let data = pl.export_m3u8(&metas, Path::new("/other"));
        let text = String::from_utf8(data).unwrap();
        assert!(text.contains("/music/track_0000.flac"),
            "BL3458: paths must be absolute when no common ancestor, got:\n{}", text);
    }

    #[test]
    fn bl3458_export_500_tracks_within_instant_token() {
        let (pl, metas) = make_playlist_with_tracks(500);
        let start = Instant::now();
        let data = pl.export_m3u8(&metas, Path::new("/music"));
        let elapsed = start.elapsed();
        assert!(elapsed.as_millis() <= EXPORT_INSTANT_MS as u128,
            "BL3458: 500-track export must complete within {} ms, took {} ms",
            EXPORT_INSTANT_MS, elapsed.as_millis());
        // Verify the output has the right number of EXTINF lines.
        let text = String::from_utf8(data).unwrap();
        let extinf_count = text.lines().filter(|l| l.starts_with("#EXTINF:")).count();
        assert_eq!(extinf_count, 500,
            "BL3458: 500-track playlist must produce 500 EXTINF lines");
    }

    #[test]
    fn bl3458_export_utf8_encoding() {
        let mut ps = Playlists::new();
        let id = ps.add("Ünïcödé Pläylist");
        let pl = ps.items.iter_mut().find(|p| p.id == id).unwrap();
        pl.tracks.push(PathBuf::from("/music/café.flac"));
        let metas = vec![TrackMeta {
            duration_secs: 240,
            title: "Ñoño - Café Müsik".into(),
        }];
        let data = pl.export_m3u8(&metas, Path::new("/music"));
        // Must be valid UTF-8.
        let text = String::from_utf8(data.clone()).expect("BL3458: output must be valid UTF-8");
        assert!(text.contains("Ünïcödé Pläylist"),
            "BL3458: playlist name must preserve UTF-8 characters");
        assert!(text.contains("Ñoño - Café Müsik"),
            "BL3458: track title must preserve UTF-8 characters");
    }

    #[test]
    fn bl3458_export_to_file_creates_m3u8_file() {
        let dir = tempfile::tempdir().unwrap();
        let (pl, metas) = make_playlist_with_tracks(5);
        let output = pl.export_to_file(&metas, dir.path()).unwrap();
        assert!(output.exists(), "BL3458: export_to_file must create the output file");
        assert!(output.extension().map_or(false, |e| e == "m3u8"),
            "BL3458: output file must have .m3u8 extension, got {:?}", output.extension());
        let content = std::fs::read_to_string(&output).unwrap();
        assert!(content.starts_with("#EXTM3U"),
            "BL3458: written file must start with #EXTM3U");
    }

    #[test]
    fn bl3458_export_empty_playlist_produces_header_only() {
        let mut ps = Playlists::new();
        let id = ps.add("Empty");
        let pl = ps.get(&id).unwrap().clone();
        let data = pl.export_m3u8(&[], Path::new("/music"));
        let text = String::from_utf8(data).unwrap();
        assert!(text.starts_with("#EXTM3U\n"),
            "BL3458: empty playlist must still have #EXTM3U header");
        assert!(text.contains("#PLAYLIST:Empty"),
            "BL3458: empty playlist must still have #PLAYLIST header");
        let extinf_count = text.lines().filter(|l| l.starts_with("#EXTINF:")).count();
        assert_eq!(extinf_count, 0,
            "BL3458: empty playlist must have zero EXTINF lines");
    }

    #[test]
    fn bl3458_sanitize_filename_removes_unsafe_chars() {
        assert_eq!(sanitize_filename("My <Favorite> Playlist"), "My__Favorite__Playlist");
        assert_eq!(sanitize_filename("normal-name_v2.0"), "normal-name_v2.0");
        assert_eq!(sanitize_filename("a/b\\c:d*e?f"), "a_b_c_d_e_f");
    }
}

// ---------------------------------------------------------------------------
// BL3133: Add track to playlist via context menu — insert at end, fast toast
// ---------------------------------------------------------------------------

/// BL3133: Toast display duration for "Added to <name>" feedback — fast token (140 ms)
/// per look-and-feel.md §9.
pub const ADD_TO_PLAYLIST_TOAST_MS: u64 = 140;

/// BL3133: Result of adding a track to a playlist, carrying the toast message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddToPlaylistResult {
    /// The playlist name for the toast message.
    pub playlist_name: String,
    /// The position (0-indexed) where the track was inserted.
    pub position: usize,
}

impl Playlists {
    /// BL3133: Add a track to the end of a playlist by ID.
    /// Returns `Some(AddToPlaylistResult)` with the playlist name and insertion position
    /// on success, or `None` if the playlist ID is not found.
    pub fn add_track(&mut self, playlist_id: &str, track_path: &Path) -> Option<AddToPlaylistResult> {
        let playlist = self.items.iter_mut().find(|p| p.id == playlist_id)?;
        let position = playlist.tracks.len();
        playlist.tracks.push(track_path.to_path_buf());
        Some(AddToPlaylistResult {
            playlist_name: playlist.name.clone(),
            position,
        })
    }

    /// BL3133: Format the toast message for a successful add-to-playlist operation.
    pub fn add_toast_message(result: &AddToPlaylistResult) -> String {
        format!("Added to {}", result.playlist_name)
    }

    /// BL3133: List playlist names for the "Add to Playlist" context menu submenu.
    /// Returns (id, name) pairs in display order.
    pub fn menu_entries(&self) -> Vec<(String, String)> {
        self.items.iter().map(|p| (p.id.clone(), p.name.clone())).collect()
    }
}

#[cfg(test)]
mod bl3133_tests {
    use super::*;
    use std::path::PathBuf;

    fn sample_playlists_with_tracks() -> Playlists {
        let mut ps = Playlists::new();
        let id = ps.add("Commute");
        if let Some(pl) = ps.items.iter_mut().find(|p| p.id == id) {
            pl.tracks.push(PathBuf::from("/music/track1.flac"));
            pl.tracks.push(PathBuf::from("/music/track2.flac"));
        }
        ps.add("Workout");
        ps
    }

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3133_toast_duration_is_fast_token() {
        assert_eq!(ADD_TO_PLAYLIST_TOAST_MS, 140,
            "BL3133: toast must use fast token (140 ms) per look-and-feel.md §9");
    }

    // -- add_track --------------------------------------------------------

    #[test]
    fn bl3133_add_track_appends_at_end() {
        let mut ps = sample_playlists_with_tracks();
        let commute_id = ps.items[0].id.clone();
        let new_track = PathBuf::from("/music/track3.flac");
        let result = ps.add_track(&commute_id, &new_track).expect("playlist must exist");
        assert_eq!(result.position, 2, "BL3133: track must be inserted at end (position 2)");
        assert_eq!(result.playlist_name, "Commute");
        assert_eq!(ps.items[0].tracks.len(), 3);
        assert_eq!(ps.items[0].tracks[2], new_track);
    }

    #[test]
    fn bl3133_add_track_to_empty_playlist() {
        let mut ps = Playlists::new();
        let id = ps.add("New Playlist");
        let track = PathBuf::from("/music/song.ogg");
        let result = ps.add_track(&id, &track).unwrap();
        assert_eq!(result.position, 0, "BL3133: first track must be at position 0");
        assert_eq!(ps.items[0].tracks.len(), 1);
        assert_eq!(ps.items[0].tracks[0], track);
    }

    #[test]
    fn bl3133_add_track_nonexistent_playlist_returns_none() {
        let mut ps = Playlists::new();
        ps.add("Exists");
        let result = ps.add_track("nonexistent-id", Path::new("/music/x.flac"));
        assert!(result.is_none(), "BL3133: adding to nonexistent playlist must return None");
    }

    #[test]
    fn bl3133_add_track_preserves_existing_order() {
        let mut ps = sample_playlists_with_tracks();
        let commute_id = ps.items[0].id.clone();
        let before = ps.items[0].tracks.clone();
        ps.add_track(&commute_id, Path::new("/music/new.flac"));
        // First two tracks must be unchanged.
        assert_eq!(ps.items[0].tracks[0], before[0]);
        assert_eq!(ps.items[0].tracks[1], before[1]);
    }

    #[test]
    fn bl3133_add_multiple_tracks_sequentially() {
        let mut ps = Playlists::new();
        let id = ps.add("Queue");
        for i in 0..5 {
            let track = PathBuf::from(format!("/music/track{i}.flac"));
            let result = ps.add_track(&id, &track).unwrap();
            assert_eq!(result.position, i, "BL3133: sequential adds must append in order");
        }
        assert_eq!(ps.items[0].tracks.len(), 5);
    }

    // -- Toast message ----------------------------------------------------

    #[test]
    fn bl3133_toast_message_format() {
        let result = AddToPlaylistResult {
            playlist_name: "Commute".to_string(),
            position: 3,
        };
        assert_eq!(Playlists::add_toast_message(&result), "Added to Commute");
    }

    #[test]
    fn bl3133_toast_message_with_special_characters() {
        let result = AddToPlaylistResult {
            playlist_name: "My <Favorite> Playlist".to_string(),
            position: 0,
        };
        assert_eq!(Playlists::add_toast_message(&result), "Added to My <Favorite> Playlist");
    }

    // -- Menu entries -----------------------------------------------------

    #[test]
    fn bl3133_menu_entries_returns_all_playlists() {
        let ps = sample_playlists_with_tracks();
        let entries = ps.menu_entries();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].1, "Commute");
        assert_eq!(entries[1].1, "Workout");
    }

    #[test]
    fn bl3133_menu_entries_empty_when_no_playlists() {
        let ps = Playlists::new();
        assert!(ps.menu_entries().is_empty());
    }

    #[test]
    fn bl3133_menu_entries_contain_valid_ids() {
        let ps = sample_playlists_with_tracks();
        let entries = ps.menu_entries();
        for (id, _) in &entries {
            assert!(ps.get(id).is_some(),
                "BL3133: menu entry ID must resolve to a valid playlist");
        }
    }

    // -- Full lifecycle: add → verify last position -----------------------

    #[test]
    fn bl3133_full_lifecycle_add_and_verify_last_position() {
        let mut ps = Playlists::new();
        let id = ps.add("Commute");
        // Pre-populate with two tracks.
        ps.add_track(&id, Path::new("/music/a.flac"));
        ps.add_track(&id, Path::new("/music/b.flac"));
        // Add the test track.
        let test_track = PathBuf::from("/music/commute_new.flac");
        let result = ps.add_track(&id, &test_track).unwrap();
        // Navigate to playlist and assert track at last position.
        let playlist = ps.get(&id).unwrap();
        assert_eq!(playlist.tracks.len(), 3);
        assert_eq!(playlist.tracks[result.position], test_track,
            "BL3133: added track must appear at last position with correct path");
        // Verify toast message.
        let toast = Playlists::add_toast_message(&result);
        assert_eq!(toast, "Added to Commute");
    }

    #[test]
    fn bl3133_add_track_persists_through_save_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("playlists.json");
        let mut ps = Playlists::new();
        let id = ps.add("Commute");
        ps.add_track(&id, Path::new("/music/saved.flac"));
        ps.save(&path).unwrap();
        let loaded = Playlists::load(&path);
        let playlist = loaded.get(&id).unwrap();
        assert_eq!(playlist.tracks.len(), 1);
        assert_eq!(playlist.tracks[0], PathBuf::from("/music/saved.flac"),
            "BL3133: added track must persist through save/load roundtrip");
    }
}

// ---------------------------------------------------------------------------
// BL3457 tests: M3U/M3U8 playlist import with relative path resolution
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3457_tests {
    use super::*;
    use std::io::Write;

    /// Helper: write an M3U file into a temp directory and return its path.
    fn write_m3u(dir: &Path, name: &str, content: &str) -> PathBuf {
        let path = dir.join(name);
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(content.as_bytes()).unwrap();
        path
    }

    #[test]
    fn bl3457_import_parses_absolute_paths() {
        let dir = tempfile::tempdir().unwrap();
        // Create a real file so it is not marked missing.
        let track = dir.path().join("real.flac");
        std::fs::write(&track, b"audio").unwrap();
        let m3u = write_m3u(
            dir.path(),
            "abs.m3u",
            &format!("#EXTM3U\n{}\n", track.display()),
        );
        let imported = Playlists::import_m3u(&m3u).unwrap();
        assert_eq!(imported.name, "abs");
        assert_eq!(imported.entries.len(), 1);
        assert_eq!(imported.entries[0].path, track);
        assert!(!imported.entries[0].missing, "existing file must not be missing");
    }

    #[test]
    fn bl3457_import_resolves_relative_paths_against_playlist_dir() {
        let dir = tempfile::tempdir().unwrap();
        let track = dir.path().join("song.ogg");
        std::fs::write(&track, b"audio").unwrap();
        let m3u = write_m3u(dir.path(), "rel.m3u8", "song.ogg\n");
        let imported = Playlists::import_m3u(&m3u).unwrap();
        assert_eq!(imported.entries.len(), 1);
        assert_eq!(imported.entries[0].path, track);
        assert!(!imported.entries[0].missing);
    }

    #[test]
    fn bl3457_missing_tracks_flagged() {
        let dir = tempfile::tempdir().unwrap();
        let m3u = write_m3u(dir.path(), "missing.m3u", "nonexistent.flac\n");
        let imported = Playlists::import_m3u(&m3u).unwrap();
        assert_eq!(imported.entries.len(), 1);
        assert!(imported.entries[0].missing, "BL3457: absent file must be flagged missing");
        assert_eq!(
            imported.entries[0].path,
            dir.path().join("nonexistent.flac"),
            "relative path still resolved even when missing"
        );
    }

    #[test]
    fn bl3457_comments_and_blank_lines_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let m3u = write_m3u(
            dir.path(),
            "comments.m3u",
            "#EXTM3U\n#EXTINF:123,Artist - Title\n\n# comment\n",
        );
        let imported = Playlists::import_m3u(&m3u).unwrap();
        assert!(imported.entries.is_empty(), "BL3457: comments and blanks produce no entries");
    }

    #[test]
    fn bl3457_import_as_playlist_adds_to_set() {
        let dir = tempfile::tempdir().unwrap();
        let track = dir.path().join("t.flac");
        std::fs::write(&track, b"x").unwrap();
        let m3u = write_m3u(dir.path(), "My Mix.m3u", &format!("{}\n", track.display()));
        let mut ps = Playlists::new();
        let id = ps.import_m3u_as_playlist(&m3u).unwrap();
        let pl = ps.get(&id).expect("playlist must exist");
        assert_eq!(pl.name, "My Mix");
        assert_eq!(pl.tracks.len(), 1);
        assert_eq!(pl.tracks[0], track);
    }

    #[test]
    fn bl3457_name_derived_from_file_stem() {
        let dir = tempfile::tempdir().unwrap();
        let m3u = write_m3u(dir.path(), "Road Trip.m3u8", "");
        let imported = Playlists::import_m3u(&m3u).unwrap();
        assert_eq!(imported.name, "Road Trip");
    }

    #[test]
    fn bl3457_nonexistent_file_returns_io_error() {
        let result = Playlists::import_m3u(Path::new("/no/such/playlist.m3u"));
        assert!(result.is_err(), "BL3457: missing playlist file must return io::Error");
    }
}
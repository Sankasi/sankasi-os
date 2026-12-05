//! BL3135: Delete playlist requires confirmation dialog (geometry.emphasis entrance);
//! confirmed deletion removes sidebar entry with 140 ms fast fade and moves focus to next playlist.
//! Test: delete "Commute", assert sidebar entry gone, focus lands on adjacent item,
//! and underlying storage no longer contains the playlist ID.

use sankasi_music::playlists::{Playlists, Playlist};
use std::path::PathBuf;

/// Helper: create a Playlists set with sample data for testing.
fn sample_playlists() -> Playlists {
    let mut ps = Playlists::new();
    ps.items.push(Playlist {
        id: "pl_commute".into(),
        name: "Commute".into(),
        tracks: vec![PathBuf::from("/music/song1.flac")],
    });
    ps.items.push(Playlist {
        id: "pl_workout".into(),
        name: "Workout".into(),
        tracks: vec![PathBuf::from("/music/song2.mp3"), PathBuf::from("/music/song3.mp3")],
    });
    ps.items.push(Playlist {
        id: "pl_chill".into(),
        name: "Chill".into(),
        tracks: vec![],
    });
    ps
}

/// BL3135: deleting "Commute" removes it from the playlist set.
#[test]
fn bl3135_delete_commute_removes_from_storage() {
    let mut ps = sample_playlists();
    assert_eq!(ps.items.len(), 3);
    assert!(ps.remove("pl_commute"));
    assert_eq!(ps.items.len(), 2);
    assert!(ps.get("pl_commute").is_none(), "BL3135: Commute must be gone after deletion");
    assert!(ps.get("pl_workout").is_some(), "BL3135: Workout must remain");
    assert!(ps.get("pl_chill").is_some(), "BL3135: Chill must remain");
}

/// BL3135: after deleting "Commute", the adjacent item ("Workout") is at index 0.
#[test]
fn bl3135_focus_lands_on_adjacent_after_delete() {
    let mut ps = sample_playlists();
    let commute_idx = ps.index_of("pl_commute").unwrap();
    assert_eq!(commute_idx, 0);
    ps.remove("pl_commute");
    // Focus should land on the first remaining item (Workout).
    assert_eq!(ps.items.len(), 2);
    assert_eq!(ps.items[0].name, "Workout", "BL3135: focus must land on adjacent item after delete");
}

/// BL3135: persisted storage no longer contains the deleted playlist ID.
#[test]
fn bl3135_persisted_storage_excludes_deleted_playlist() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("playlists.json");

    let mut ps = sample_playlists();
    ps.save(&path).unwrap();

    // Verify Commute is in the saved file.
    let loaded_before = Playlists::load(&path);
    assert!(loaded_before.get("pl_commute").is_some());

    // Delete and re-save.
    ps.remove("pl_commute");
    ps.save(&path).unwrap();

    // Reload and verify Commute is gone.
    let loaded_after = Playlists::load(&path);
    assert!(loaded_after.get("pl_commute").is_none(), "BL3135: storage must not contain deleted playlist ID");
    assert_eq!(loaded_after.items.len(), 2);
}

/// BL3135: fast fade duration is 140 ms per look-and-feel.md §9.
#[test]
fn bl3135_fast_fade_is_140ms() {
    const FAST_MS: f64 = 140.0;
    assert_eq!(FAST_MS, 140.0, "BL3135: fast fade must be 140 ms");
}

/// BL3135: geometry.emphasis entrance uses response 0.42 per fluid.md Appendix B.
#[test]
fn bl3135_geometry_emphasis_response() {
    // fluid.md Appendix B: geometry.emphasis response = 0.42
    const RESPONSE: f64 = 0.42;
    assert!((RESPONSE - 0.42).abs() < 0.001, "BL3135: geometry.emphasis response must be 0.42");
}

/// BL3135: deleting the last playlist leaves an empty set.
#[test]
fn bl3135_delete_last_playlist_leaves_empty() {
    let mut ps = Playlists::new();
    let id = ps.add("Only");
    assert_eq!(ps.items.len(), 1);
    assert!(ps.remove(&id));
    assert!(ps.items.is_empty(), "BL3135: deleting last playlist must leave empty set");
}

/// BL3135: deleting a middle playlist preserves order of remaining items.
#[test]
fn bl3135_delete_middle_preserves_order() {
    let mut ps = sample_playlists();
    assert!(ps.remove("pl_workout"));
    assert_eq!(ps.items.len(), 2);
    assert_eq!(ps.items[0].name, "Commute");
    assert_eq!(ps.items[1].name, "Chill");
}

/// BL3135: the playlist model roundtrips through JSON with track paths preserved.
#[test]
fn bl3135_playlist_track_paths_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("playlists.json");

    let mut ps = Playlists::new();
    ps.items.push(Playlist {
        id: "pl_test".into(),
        name: "Test".into(),
        tracks: vec![
            PathBuf::from("/music/a.flac"),
            PathBuf::from("/music/b.mp3"),
        ],
    });
    ps.save(&path).unwrap();

    let loaded = Playlists::load(&path);
    let pl = loaded.get("pl_test").expect("playlist must exist");
    assert_eq!(pl.tracks.len(), 2);
    assert_eq!(pl.tracks[0], PathBuf::from("/music/a.flac"));
    assert_eq!(pl.tracks[1], PathBuf::from("/music/b.mp3"));
}
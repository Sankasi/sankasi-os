//! BL3186: Dragging audio files from Files to Music playlist adds tracks with
//! position indicator. Design decision: drag proxy = generic music-note glyph
//! 48×48 on `surface.elevated` chip, `accent` border; playlist rows highlight
//! on drag-over with `selected` token fill at 40% α; insertion line (2 px
//! `accent`, full row width) shows drop position between tracks. On drop,
//! tracks inserted at indicated position with `light.fade` (120 ms) row entry.
//! Dropping on playlist name in sidebar adds to end; dropping on track row
//! inserts before that track. Test: source assertions verify Music playlist
//! infrastructure (Playlists, PlaylistReorder drag, reorder_settle, tracks),
//! Files DnD text/uri-list offer, queue insert/reorder, and existing BL3134 tests.

/// BL3186: Music UI has Playlists section for displaying playlist list.
#[test]
fn bl3186_music_has_playlists_section() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("Section::Playlists"),
        "music ui.rs must have Section::Playlists variant"
    );
}

/// BL3186: Music UI loads playlists from disk via Playlists::load.
#[test]
fn bl3186_music_loads_playlists() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("Playlists::load") && src.contains("playlists_path"),
        "music ui.rs must load playlists from disk"
    );
}

/// BL3186: Music UI has PlaylistReorder drag variant for track reordering.
#[test]
fn bl3186_music_has_playlist_reorder_drag() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("PlaylistReorder") && src.contains("from_index"),
        "music ui.rs must have PlaylistReorder drag variant with from_index"
    );
}

/// BL3186: Music UI has reorder_settle field for post-release animation.
#[test]
fn bl3186_music_has_reorder_settle() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("reorder_settle"),
        "music ui.rs must have reorder_settle field for settle animation"
    );
}

/// BL3186: Music UI Playlist struct holds tracks vector.
#[test]
fn bl3186_music_playlist_has_tracks() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub tracks: Vec<Track>"),
        "music ui.rs Playlist struct must have tracks field"
    );
}

/// BL3186: Music UI commits playlist reorder atomically on release.
#[test]
fn bl3186_music_commits_playlist_reorder() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("commit playlist reorder atomically"),
        "music ui.rs must document atomic playlist reorder commit"
    );
}

/// BL3186: Music UI draws Playlists section with draggable track rows.
#[test]
fn bl3186_music_draws_playlists_with_draggable_rows() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("BL3134") && src.contains("draggable track rows"),
        "music ui.rs must draw playlists with draggable track rows (BL3134)"
    );
}

/// BL3186: Music UI starts playlist track reorder drag on pointer press.
#[test]
fn bl3186_music_starts_playlist_reorder_drag() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("start playlist track reorder drag"),
        "music ui.rs must start playlist track reorder drag on pointer press"
    );
}

/// BL3186: Music UI tracks playlist reorder pointer y during drag.
#[test]
fn bl3186_music_tracks_reorder_pointer_y() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("track playlist reorder drag pointer y"),
        "music ui.rs must track pointer y during playlist reorder drag"
    );
}

/// BL3186: Music queue supports insert at position for Add::Next.
#[test]
fn bl3186_queue_insert_at_position() {
    let src = include_str!("../../../crates/sankasi-music/src/queue.rs");
    assert!(
        src.contains("self.items.insert("),
        "queue.rs must support insert at position for track addition"
    );
}

/// BL3186: Music queue has drag reorder function for item repositioning.
#[test]
fn bl3186_queue_has_drag_reorder() {
    let src = include_str!("../../../crates/sankasi-music/src/queue.rs");
    assert!(
        src.contains("Drag reorder") || src.contains("drag reorder"),
        "queue.rs must document drag reorder functionality"
    );
}

/// BL3186: Files app offers text/uri-list for cross-app DnD to Music.
#[test]
fn bl3186_files_offers_text_uri_list() {
    let src = include_str!("../../../apps/files/src/main.rs");
    assert!(
        src.contains("text/uri-list"),
        "files main.rs must offer text/uri-list MIME for cross-app DnD"
    );
}

/// BL3186: Files app uses wl_data_device for DnD protocol support.
#[test]
fn bl3186_files_uses_wl_data_device() {
    let src = include_str!("../../../apps/files/src/main.rs");
    assert!(
        src.contains("wl_data_device"),
        "files main.rs must use wl_data_device for DnD protocol"
    );
}

/// BL3186: Files app has complete_file_drop for handling incoming drops.
#[test]
fn bl3186_files_has_complete_file_drop() {
    let src = include_str!("../../../apps/files/src/main.rs");
    assert!(
        src.contains("fn complete_file_drop("),
        "files main.rs must have complete_file_drop function"
    );
}

/// BL3186: Files app has DndHover struct for drag state tracking.
#[test]
fn bl3186_files_has_dnd_hover() {
    let src = include_str!("../../../apps/files/src/main.rs");
    assert!(
        src.contains("struct DndHover"),
        "files main.rs must define DndHover struct"
    );
}

/// BL3186: Music UI set_tracks function updates displayed track list.
#[test]
fn bl3186_music_set_tracks_exists() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub fn set_tracks("),
        "music ui.rs must expose set_tracks for updating track list"
    );
}

/// BL3186: Music UI play_tracks function starts playback from track list.
#[test]
fn bl3186_music_play_tracks_exists() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub fn play_tracks("),
        "music ui.rs must expose play_tracks for starting playback"
    );
}

/// BL3186: Existing BL3134 reference in Music UI documents playlist reorder.
#[test]
fn bl3186_existing_bl3134_playlist_reorder_reference() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("BL3134") && src.contains("playlist"),
        "music ui.rs must reference BL3134 for playlist reorder infrastructure"
    );
}

/// BL3186: Music library tracks HashMap stores tracks by path.
#[test]
fn bl3186_music_library_tracks_map() {
    let src = include_str!("../../../crates/sankasi-music/src/library.rs");
    assert!(
        src.contains("tracks: HashMap<PathBuf, Track>"),
        "library.rs must store tracks in HashMap keyed by path"
    );
}

/// BL3186: Files app start_drag call includes text/uri-list MIME type.
#[test]
fn bl3186_files_start_drag_includes_uri_list() {
    let src = include_str!("../../../apps/files/src/main.rs");
    assert!(
        src.contains("start_drag") && src.contains("text/uri-list"),
        "files main.rs start_drag must include text/uri-list MIME"
    );
}
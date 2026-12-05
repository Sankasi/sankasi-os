//! Sankasi OS Music: the logic of the app, headless (BL2873 to BL2877).
//!
//! * [`library`]: the ~/Music scan (BL2873): formats, tags, duplicates, progress, the incremental watcher
//! * [`albums`]: the albums grid and detail view (BL2874)
//! * [`queue`]: the playback queue (BL2875)
//! * [`keys`]: media keys, the OSD toast and the lock screen controls (BL2876)
//! * [`mpris`]: the MPRIS2 object (BL2877); [`dbus`]: its binding on the session bus (BL2959)
//!
//! There is no design Music spec yet: sizes and timings are the numbers of the backlog rows, colours and curves are the design tokens'
//! (the standard curve), nothing else is invented.
pub mod albums;
/// BL3136: Artists view — groups albums by album-artist, bio snippet, filter transition.
pub mod bl3136_artists_view;
pub mod bridge;
pub mod dbus;
pub mod engine;
pub mod keys;
pub mod library;
pub mod mpris;
pub mod playlists;
pub mod queue;
pub mod tags;

/// One track of the library.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Track {
    pub path: std::path::PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub year: u32,
    pub track_no: u32,
    pub disc_no: u32,
    pub duration_ms: u64,
    pub disc_id: Option<String>,
    /// seconds since the epoch of the file's modification
    pub modified: u64,
    pub size: u64,
    /// seconds since the epoch the library first saw the file (the "date added" sort)
    pub added: u64,
    pub cover: Option<std::path::PathBuf>,
}

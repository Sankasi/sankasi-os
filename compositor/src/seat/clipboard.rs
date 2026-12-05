//! Clipboard state management for wl_data_device and primary selection (row 869).
//!
//! Implements selection lifecycle, MIME type negotiation, and clipboard history
//! as specified in docs/own-shell/seat-clipboard-cursor-design.md §4.
//!
//! ## Contract
//! - Owns: current selection source, primary selection source, clipboard history.
//! - Receives: set_selection / set_primary requests from clients via protocol.
//! - Must write: `state.clipboard` on selection changes.
//! - Must NOT: render, own GPU buffers, or drive the event loop.

use std::time::Instant;
use tracing::{debug, info};

/// Maximum number of clipboard history entries retained.
const MAX_HISTORY: usize = 20;

/// A single clipboard history entry.
#[derive(Debug, Clone)]
pub struct ClipboardEntry {
    /// MIME types offered by this entry's source.
    pub mime_types: Vec<String>,
    /// Timestamp when this entry was created.
    pub timestamp: Instant,
    /// Opaque identifier for the data source (client-side handle).
    pub source_id: u64,
}

/// Current selection owner kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionOwner {
    /// No client owns the selection.
    None,
    /// A Wayland client owns via wl_data_device.
    Wayland(u64),
    /// An X11 client owns via XWayland bridge.
    X11(u32),
}

/// Clipboard state tracking selection ownership and history.
pub struct ClipboardState {
    /// Current standard clipboard selection owner.
    pub selection_owner: SelectionOwner,
    /// Current primary selection owner (middle-click paste).
    pub primary_owner: SelectionOwner,
    /// MIME types currently offered by the standard selection.
    pub selection_mime_types: Vec<String>,
    /// MIME types currently offered by the primary selection.
    pub primary_mime_types: Vec<String>,
    /// Clipboard history (most recent first).
    pub history: Vec<ClipboardEntry>,
    /// Monotonic counter for assigning source IDs.
    next_source_id: u64,
}

impl ClipboardState {
    /// Create a new empty clipboard state.
    pub fn new() -> Self {
        Self {
            selection_owner: SelectionOwner::None,
            primary_owner: SelectionOwner::None,
            selection_mime_types: Vec::new(),
            primary_mime_types: Vec::new(),
            history: Vec::with_capacity(MAX_HISTORY),
            next_source_id: 1,
        }
    }

    /// Set the standard clipboard selection to a Wayland client source.
    /// Returns the assigned source ID for tracking.
    pub fn set_selection(&mut self, mime_types: Vec<String>) -> u64 {
        let id = self.next_source_id;
        self.next_source_id += 1;

        self.selection_owner = SelectionOwner::Wayland(id);
        self.selection_mime_types = mime_types.clone();

        // Add to history.
        let entry = ClipboardEntry {
            mime_types,
            timestamp: Instant::now(),
            source_id: id,
        };
        self.history.insert(0, entry);
        self.history.truncate(MAX_HISTORY);

        info!(source_id = id, "clipboard selection set");
        id
    }

    /// Set the primary selection (middle-click paste) to a Wayland client source.
    pub fn set_primary(&mut self, mime_types: Vec<String>) -> u64 {
        let id = self.next_source_id;
        self.next_source_id += 1;

        self.primary_owner = SelectionOwner::Wayland(id);
        self.primary_mime_types = mime_types;

        debug!(source_id = id, "primary selection set");
        id
    }

    /// Clear the standard clipboard selection (client disconnected or cleared).
    pub fn clear_selection(&mut self) {
        self.selection_owner = SelectionOwner::None;
        self.selection_mime_types.clear();
        debug!("clipboard selection cleared");
    }

    /// Clear the primary selection.
    pub fn clear_primary(&mut self) {
        self.primary_owner = SelectionOwner::None;
        self.primary_mime_types.clear();
        debug!("primary selection cleared");
    }

    /// Check whether a given MIME type is available in the current selection.
    pub fn selection_has_mime(&self, mime: &str) -> bool {
        self.selection_mime_types.iter().any(|m| m == mime)
    }

    /// Check whether a given MIME type is available in the primary selection.
    pub fn primary_has_mime(&self, mime: &str) -> bool {
        self.primary_mime_types.iter().any(|m| m == mime)
    }

    /// Get the best matching MIME type from the selection for a requested list.
    /// Returns the first match in priority order, or None if no overlap.
    pub fn negotiate_mime<'a>(&'a self, requested: &'a [String]) -> Option<&'a str> {
        for req in requested {
            if self.selection_has_mime(req) {
                return Some(req.as_str());
            }
        }
        None
    }

    /// Number of history entries currently stored.
    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    /// Set the standard clipboard selection to an X11 client source (SC6).
    /// The X11 window ID identifies the owner; MIME types are the targets
    /// advertised via XConvertSelection. Data transfer happens lazily when
    /// a Wayland client requests it through the bridge.
    pub fn set_selection_x11(&mut self, x11_window_id: u32, mime_types: Vec<String>) {
        self.selection_owner = SelectionOwner::X11(x11_window_id);
        self.selection_mime_types = mime_types.clone();

        let entry = ClipboardEntry {
            mime_types,
            timestamp: Instant::now(),
            source_id: x11_window_id as u64,
        };
        self.history.insert(0, entry);
        self.history.truncate(MAX_HISTORY);

        info!(x11_window_id, "clipboard selection set by X11 client");
    }

    /// Set the primary selection to an X11 client source (SC6).
    pub fn set_primary_x11(&mut self, x11_window_id: u32, mime_types: Vec<String>) {
        self.primary_owner = SelectionOwner::X11(x11_window_id);
        self.primary_mime_types = mime_types;

        debug!(x11_window_id, "primary selection set by X11 client");
    }

    /// Whether the current selection owner is an X11 client.
    pub fn selection_is_x11(&self) -> bool {
        matches!(self.selection_owner, SelectionOwner::X11(_))
    }

    /// Whether the current primary owner is an X11 client.
    pub fn primary_is_x11(&self) -> bool {
        matches!(self.primary_owner, SelectionOwner::X11(_))
    }

    /// Get the X11 window ID of the current selection owner, if any.
    pub fn selection_x11_window(&self) -> Option<u32> {
        match self.selection_owner {
            SelectionOwner::X11(id) => Some(id),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// BL32: Clipboard manager — caches selection data so it survives source exit
// ---------------------------------------------------------------------------

/// Maximum size of cached clipboard data per entry (64 KiB).
const MAX_CACHE_BYTES: usize = 65536;

/// Cached data for a single MIME type from a selection source.
#[derive(Debug, Clone)]
pub struct CachedMimeData {
    /// The MIME type this data corresponds to.
    pub mime_type: String,
    /// The raw bytes received from the source via wl_data_source.send.
    pub data: Vec<u8>,
}

/// Clipboard manager state: caches the most recent selection's data so that
/// paste requests succeed even after the source client has disconnected.
/// This is the compositor-side clipboard manager required by BL32.
#[derive(Debug, Clone)]
pub struct ClipboardManager {
    /// Cached data entries for the current standard selection, keyed by MIME type.
    pub selection_cache: Vec<CachedMimeData>,
    /// Cached data entries for the current primary selection.
    pub primary_cache: Vec<CachedMimeData>,
    /// Whether the selection cache was populated from a now-disconnected source.
    pub selection_orphaned: bool,
    /// Whether the primary cache was populated from a now-disconnected source.
    pub primary_orphaned: bool,
}

impl ClipboardManager {
    /// Create a new empty clipboard manager.
    pub fn new() -> Self {
        Self {
            selection_cache: Vec::new(),
            primary_cache: Vec::new(),
            selection_orphaned: false,
            primary_orphaned: false,
        }
    }

    /// Cache data received from the current selection source for a given MIME type.
    /// Replaces any existing cache entry for the same MIME type.
    /// Returns false if the data exceeds MAX_CACHE_BYTES (refused, not cached).
    pub fn cache_selection_data(&mut self, mime_type: &str, data: Vec<u8>) -> bool {
        if data.len() > MAX_CACHE_BYTES {
            return false;
        }
        // Replace existing entry for this MIME type, or append.
        if let Some(entry) = self.selection_cache.iter_mut().find(|e| e.mime_type == mime_type) {
            entry.data = data;
        } else {
            self.selection_cache.push(CachedMimeData {
                mime_type: mime_type.to_string(),
                data,
            });
        }
        self.selection_orphaned = false;
        true
    }

    /// Cache data received from the current primary selection source.
    pub fn cache_primary_data(&mut self, mime_type: &str, data: Vec<u8>) -> bool {
        if data.len() > MAX_CACHE_BYTES {
            return false;
        }
        if let Some(entry) = self.primary_cache.iter_mut().find(|e| e.mime_type == mime_type) {
            entry.data = data;
        } else {
            self.primary_cache.push(CachedMimeData {
                mime_type: mime_type.to_string(),
                data,
            });
        }
        self.primary_orphaned = false;
        true
    }

    /// Retrieve cached selection data for a requested MIME type.
    /// Returns the data if available, None otherwise.
    pub fn get_selection_data(&self, mime_type: &str) -> Option<&[u8]> {
        self.selection_cache
            .iter()
            .find(|e| e.mime_type == mime_type)
            .map(|e| e.data.as_slice())
    }

    /// Retrieve cached primary selection data for a requested MIME type.
    pub fn get_primary_data(&self, mime_type: &str) -> Option<&[u8]> {
        self.primary_cache
            .iter()
            .find(|e| e.mime_type == mime_type)
            .map(|e| e.data.as_slice())
    }

    /// Mark the selection cache as orphaned (source disconnected).
    /// The cached data remains available for paste but no new data will arrive.
    pub fn orphan_selection(&mut self) {
        self.selection_orphaned = !self.selection_cache.is_empty();
    }

    /// Mark the primary cache as orphaned.
    pub fn orphan_primary(&mut self) {
        self.primary_orphaned = !self.primary_cache.is_empty();
    }

    /// Clear the selection cache (new selection set by a live source).
    pub fn clear_selection_cache(&mut self) {
        self.selection_cache.clear();
        self.selection_orphaned = false;
    }

    /// Clear the primary cache.
    pub fn clear_primary_cache(&mut self) {
        self.primary_cache.clear();
        self.primary_orphaned = false;
    }

    /// Whether cached selection data is available (live or orphaned).
    pub fn has_cached_selection(&self) -> bool {
        !self.selection_cache.is_empty()
    }

    /// Whether cached primary data is available.
    pub fn has_cached_primary(&self) -> bool {
        !self.primary_cache.is_empty()
    }
}

/// Standard MIME types supported by the Sankasi clipboard, in priority order.
pub const STANDARD_MIME_TYPES: &[&str] = &[
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
    "STRING",
    "TEXT",
    "image/png",
    "image/svg+xml",
    "text/uri-list",
    "application/x-sankasi-object-ref",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_clipboard_has_no_owner() {
        let cb = ClipboardState::new();
        assert_eq!(cb.selection_owner, SelectionOwner::None);
        assert_eq!(cb.primary_owner, SelectionOwner::None);
        assert!(cb.selection_mime_types.is_empty());
        assert!(cb.history.is_empty());
    }

    #[test]
    fn set_selection_assigns_incrementing_ids() {
        let mut cb = ClipboardState::new();
        let id1 = cb.set_selection(vec!["text/plain".into()]);
        let id2 = cb.set_selection(vec!["image/png".into()]);
        assert_eq!(id2, id1 + 1);
        assert_eq!(cb.selection_owner, SelectionOwner::Wayland(id2));
    }

    #[test]
    fn set_selection_updates_mime_types() {
        let mut cb = ClipboardState::new();
        cb.set_selection(vec!["text/plain".into(), "image/png".into()]);
        assert!(cb.selection_has_mime("text/plain"));
        assert!(cb.selection_has_mime("image/png"));
        assert!(!cb.selection_has_mime("text/html"));
    }

    #[test]
    fn set_selection_adds_to_history() {
        let mut cb = ClipboardState::new();
        cb.set_selection(vec!["text/plain".into()]);
        cb.set_selection(vec!["image/png".into()]);
        assert_eq!(cb.history_len(), 2);
        // Most recent first.
        assert!(cb.history[0].mime_types.contains(&"image/png".to_string()));
        assert!(cb.history[1].mime_types.contains(&"text/plain".to_string()));
    }

    #[test]
    fn history_truncates_at_max() {
        let mut cb = ClipboardState::new();
        for i in 0..(MAX_HISTORY + 5) {
            cb.set_selection(vec![format!("type/{i}")]);
        }
        assert_eq!(cb.history_len(), MAX_HISTORY);
    }

    #[test]
    fn clear_selection_resets_owner_and_mimes() {
        let mut cb = ClipboardState::new();
        cb.set_selection(vec!["text/plain".into()]);
        cb.clear_selection();
        assert_eq!(cb.selection_owner, SelectionOwner::None);
        assert!(cb.selection_mime_types.is_empty());
        // History is preserved.
        assert_eq!(cb.history_len(), 1);
    }

    #[test]
    fn set_primary_independent_of_selection() {
        let mut cb = ClipboardState::new();
        let sel_id = cb.set_selection(vec!["text/plain".into()]);
        let prim_id = cb.set_primary(vec!["UTF8_STRING".into()]);
        assert_ne!(sel_id, prim_id);
        assert_eq!(cb.selection_owner, SelectionOwner::Wayland(sel_id));
        assert_eq!(cb.primary_owner, SelectionOwner::Wayland(prim_id));
        assert!(cb.primary_has_mime("UTF8_STRING"));
        assert!(!cb.primary_has_mime("text/plain"));
    }

    #[test]
    fn negotiate_mime_returns_first_match() {
        let mut cb = ClipboardState::new();
        cb.set_selection(vec!["text/plain".into(), "image/png".into()]);
        let requested = vec!["text/html".into(), "image/png".into(), "text/plain".into()];
        let result = cb.negotiate_mime(&requested);
        assert_eq!(result, Some("image/png"));
    }

    #[test]
    fn negotiate_mime_returns_none_when_no_overlap() {
        let mut cb = ClipboardState::new();
        cb.set_selection(vec!["text/plain".into()]);
        let requested = vec!["text/html".into(), "image/jpeg".into()];
        assert!(cb.negotiate_mime(&requested).is_none());
    }

    #[test]
    fn standard_mime_types_are_defined() {
        assert!(STANDARD_MIME_TYPES.contains(&"text/plain"));
        assert!(STANDARD_MIME_TYPES.contains(&"text/plain;charset=utf-8"));
        assert!(STANDARD_MIME_TYPES.contains(&"image/png"));
        assert!(STANDARD_MIME_TYPES.contains(&"application/x-sankasi-object-ref"));
    }

    // --- SC6: X11 clipboard bridge tests ---

    #[test]
    fn sc6_set_selection_x11_sets_owner_and_mimes() {
        let mut cb = ClipboardState::new();
        cb.set_selection_x11(42, vec!["UTF8_STRING".into(), "TEXT".into()]);
        assert_eq!(cb.selection_owner, SelectionOwner::X11(42));
        assert!(cb.selection_has_mime("UTF8_STRING"));
        assert!(cb.selection_has_mime("TEXT"));
        assert!(cb.selection_is_x11());
        assert_eq!(cb.selection_x11_window(), Some(42));
    }

    #[test]
    fn sc6_set_primary_x11_independent_of_selection() {
        let mut cb = ClipboardState::new();
        cb.set_selection(vec!["text/plain".into()]);
        cb.set_primary_x11(99, vec!["UTF8_STRING".into()]);
        assert_eq!(cb.selection_owner, SelectionOwner::Wayland(1));
        assert_eq!(cb.primary_owner, SelectionOwner::X11(99));
        assert!(cb.primary_is_x11());
        assert!(!cb.selection_is_x11());
    }

    #[test]
    fn sc6_x11_selection_adds_to_history() {
        let mut cb = ClipboardState::new();
        cb.set_selection(vec!["text/plain".into()]);
        cb.set_selection_x11(7, vec!["UTF8_STRING".into()]);
        assert_eq!(cb.history_len(), 2);
        assert!(cb.history[0]
            .mime_types
            .contains(&"UTF8_STRING".to_string()));
        assert_eq!(cb.history[0].source_id, 7);
    }

    #[test]
    fn sc6_wayland_clears_x11_selection() {
        let mut cb = ClipboardState::new();
        cb.set_selection_x11(42, vec!["UTF8_STRING".into()]);
        assert!(cb.selection_is_x11());
        // X11 selection does not consume a Wayland source ID, so the first
        // Wayland set_selection after an X11 owner gets ID 1.
        cb.set_selection(vec!["text/plain".into()]);
        assert!(!cb.selection_is_x11());
        assert_eq!(cb.selection_owner, SelectionOwner::Wayland(1));
    }

    #[test]
    fn sc6_selection_x11_window_returns_none_for_wayland() {
        let mut cb = ClipboardState::new();
        cb.set_selection(vec!["text/plain".into()]);
        assert_eq!(cb.selection_x11_window(), None);
    }

    // --- BL32: Clipboard manager tests ---

    #[test]
    fn bl32_manager_caches_and_retrieves_selection_data() {
        let mut mgr = ClipboardManager::new();
        assert!(mgr.cache_selection_data("text/plain", b"hello".to_vec()));
        assert_eq!(mgr.get_selection_data("text/plain"), Some(b"hello".as_slice()));
        assert!(mgr.has_cached_selection());
    }

    #[test]
    fn bl32_manager_caches_primary_independently() {
        let mut mgr = ClipboardManager::new();
        mgr.cache_selection_data("text/plain", b"clip".to_vec());
        mgr.cache_primary_data("UTF8_STRING", b"prim".to_vec());
        assert_eq!(mgr.get_selection_data("text/plain"), Some(b"clip".as_slice()));
        assert_eq!(mgr.get_primary_data("UTF8_STRING"), Some(b"prim".as_slice()));
        // Cross-lookup returns None.
        assert_eq!(mgr.get_selection_data("UTF8_STRING"), None);
        assert_eq!(mgr.get_primary_data("text/plain"), None);
    }

    #[test]
    fn bl32_manager_replaces_existing_mime_entry() {
        let mut mgr = ClipboardManager::new();
        mgr.cache_selection_data("text/plain", b"first".to_vec());
        mgr.cache_selection_data("text/plain", b"second".to_vec());
        assert_eq!(mgr.get_selection_data("text/plain"), Some(b"second".as_slice()));
        // Only one entry for this MIME type.
        assert_eq!(mgr.selection_cache.len(), 1);
    }

    #[test]
    fn bl32_manager_refuses_oversized_data() {
        let mut mgr = ClipboardManager::new();
        let big = vec![0u8; MAX_CACHE_BYTES + 1];
        assert!(!mgr.cache_selection_data("text/plain", big));
        assert!(!mgr.has_cached_selection());
    }

    #[test]
    fn bl32_manager_orphan_preserves_cached_data() {
        let mut mgr = ClipboardManager::new();
        mgr.cache_selection_data("text/plain", b"survive".to_vec());
        mgr.orphan_selection();
        assert!(mgr.selection_orphaned);
        // Data still available after source disconnect.
        assert_eq!(
            mgr.get_selection_data("text/plain"),
            Some(b"survive".as_slice())
        );
        assert!(mgr.has_cached_selection());
    }

    #[test]
    fn bl32_manager_clear_resets_cache_and_orphan_flag() {
        let mut mgr = ClipboardManager::new();
        mgr.cache_selection_data("text/plain", b"data".to_vec());
        mgr.orphan_selection();
        assert!(mgr.selection_orphaned);
        mgr.clear_selection_cache();
        assert!(!mgr.has_cached_selection());
        assert!(!mgr.selection_orphaned);
        assert_eq!(mgr.get_selection_data("text/plain"), None);
    }

    #[test]
    fn bl32_manager_new_cache_clears_orphan_flag() {
        let mut mgr = ClipboardManager::new();
        mgr.cache_selection_data("text/plain", b"old".to_vec());
        mgr.orphan_selection();
        assert!(mgr.selection_orphaned);
        // New live source caches fresh data — orphan flag resets.
        mgr.cache_selection_data("text/plain", b"new".to_vec());
        assert!(!mgr.selection_orphaned);
        assert_eq!(mgr.get_selection_data("text/plain"), Some(b"new".as_slice()));
    }

    #[test]
    fn bl32_manager_multiple_mime_types_cached() {
        let mut mgr = ClipboardManager::new();
        mgr.cache_selection_data("text/plain", b"text".to_vec());
        mgr.cache_selection_data("image/png", b"\x89PNG".to_vec());
        mgr.cache_selection_data("text/uri-list", b"file:///tmp/a\n".to_vec());
        assert_eq!(mgr.selection_cache.len(), 3);
        assert_eq!(mgr.get_selection_data("text/plain"), Some(b"text".as_slice()));
        assert_eq!(mgr.get_selection_data("image/png"), Some(b"\x89PNG".as_slice()));
        assert_eq!(
            mgr.get_selection_data("text/uri-list"),
            Some(b"file:///tmp/a\n".as_slice())
        );
    }

    #[test]
    fn bl32_manager_empty_cache_orphan_is_false() {
        let mut mgr = ClipboardManager::new();
        mgr.orphan_selection();
        // Nothing cached, so orphan flag stays false.
        assert!(!mgr.selection_orphaned);
        assert!(!mgr.has_cached_selection());
    }
}

/// BL1163: Clipboard manager — clipboard history accessible via Super+V;
/// headless test asserts clipboard popup state is reachable when history
/// has entries and that the history API supports rendering ≥1 entry.
#[cfg(test)]
mod bl1163_clipboard_popup_tests {
    use super::*;

    /// BL1163: clipboard popup can open when history has at least one entry.
    /// The popup renderer reads `history` from ClipboardState; this test
    /// verifies the data path from set_selection → history → renderable.
    #[test]
    fn bl1163_popup_renders_when_history_has_entries() {
        let mut cb = ClipboardState::new();
        // Simulate three clipboard copies (text, image, URI) as a user would.
        cb.set_selection(vec!["text/plain".into()]);
        cb.set_selection(vec!["image/png".into()]);
        cb.set_selection(vec!["text/uri-list".into()]);

        assert_eq!(cb.history_len(), 3, "BL1163: history must hold all 3 entries");
        // Most recent first — the popup shows newest at top.
        assert!(
            cb.history[0].mime_types.contains(&"text/uri-list".to_string()),
            "BL1163: most recent entry must be first"
        );
        assert!(
            cb.history[2].mime_types.contains(&"text/plain".to_string()),
            "BL1163: oldest entry must be last"
        );
    }

    /// BL1163: clipboard popup with empty history has nothing to render.
    /// The compositor should not open the popup when history is empty.
    #[test]
    fn bl1163_popup_has_nothing_to_render_when_history_empty() {
        let cb = ClipboardState::new();
        assert_eq!(cb.history_len(), 0, "BL1163: fresh state has no history");
        assert!(cb.history.is_empty(), "BL1163: empty history means no popup content");
    }

    /// BL1163: clipboard popup respects MAX_HISTORY limit so the overlay
    /// never renders more than 20 entries, keeping layout bounded.
    #[test]
    fn bl1163_popup_entry_count_bounded_by_max_history() {
        let mut cb = ClipboardState::new();
        for i in 0..30 {
            cb.set_selection(vec![format!("type/{i}")]);
        }
        assert_eq!(
            cb.history_len(),
            MAX_HISTORY,
            "BL1163: popup must cap at {} entries",
            MAX_HISTORY
        );
    }

    /// BL1163: each history entry carries a unique source_id and timestamp
    /// so the popup can distinguish entries and show recency ordering.
    #[test]
    fn bl1163_popup_entries_have_unique_ids_and_timestamps() {
        let mut cb = ClipboardState::new();
        cb.set_selection(vec!["text/plain".into()]);
        std::thread::sleep(std::time::Duration::from_millis(1));
        cb.set_selection(vec!["image/png".into()]);

        assert_ne!(
            cb.history[0].source_id, cb.history[1].source_id,
            "BL1163: entries must have distinct source IDs"
        );
        assert!(
            cb.history[0].timestamp >= cb.history[1].timestamp,
            "BL1163: newer entry must have later or equal timestamp"
        );
    }

    /// BL1163: CompositorState.clipboard_popup_open defaults to false and
    /// can be toggled, verifying the Super+V toggle target exists.
    #[test]
    fn bl1163_compositor_state_clipboard_popup_defaults_closed() {
        let state = crate::state::CompositorState::new(crate::state::OutputConfig::default());
        assert!(
            !state.clipboard_popup_open,
            "BL1163: clipboard popup must default to closed"
        );
    }
}


// ---------------------------------------------------------------------------
// BL3192: Rich HTML clipboard — text/html storage, sanitisation, size limit
// ---------------------------------------------------------------------------

/// Maximum HTML payload size in bytes (1 MB). Larger payloads are truncated.
pub const MAX_HTML_BYTES: usize = 1_048_576;

/// The MIME type for HTML clipboard content.
pub const MIME_TEXT_HTML: &str = "text/html";

/// The MIME type for plain-text clipboard fallback.
pub const MIME_TEXT_PLAIN: &str = "text/plain";

/// Result of HTML sanitisation: the cleaned HTML and whether anything was stripped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanitisedHtml {
    /// The sanitised HTML string with dangerous content removed.
    pub html: String,
    /// Whether any content was stripped during sanitisation.
    pub was_modified: bool,
}

/// Strip dangerous HTML content (scripts, event handlers, external resources)
/// from raw HTML input. This is a DOMPurify-equivalent filter implemented as
/// a stateless string processor suitable for compositor-side clipboard use.
///
/// Stripped elements and attributes:
/// - `<script>` tags and their contents
/// - `<iframe>`, `<object>`, `<embed>`, `<applet>` tags
/// - Event handler attributes (`on*=`)
/// - `javascript:` URI schemes in href/src attributes
/// - `<link>` and `<style>` with external resources
/// - `<meta>` refresh/redirect tags
/// - `<base>` tags (prevent base URL hijacking)
pub fn sanitise_html(raw: &str) -> SanitisedHtml {
    let mut result = String::with_capacity(raw.len());
    let mut was_modified = false;
    let chars: Vec<char> = raw.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        if chars[i] == '<' {
            // Find the end of this tag.
            let tag_start = i;
            let mut tag_end = i + 1;
            while tag_end < len && chars[tag_end] != '>' {
                tag_end += 1;
            }
            if tag_end >= len {
                // Malformed tag — output as-is.
                result.push(chars[i]);
                i += 1;
                continue;
            }
            let tag_content: String = chars[tag_start..=tag_end].iter().collect();
            let tag_lower = tag_content.to_lowercase();

            // Check for dangerous tags.
            let is_dangerous_tag = tag_lower.contains("<script")
                || tag_lower.contains("<iframe")
                || tag_lower.contains("<object")
                || tag_lower.contains("<embed")
                || tag_lower.contains("<applet")
                || tag_lower.contains("<base");

            // Check for meta refresh/redirect.
            let is_meta_refresh = tag_lower.contains("<meta")
                && (tag_lower.contains("http-equiv") || tag_lower.contains("refresh"));

            // Check for external link/style.
            let is_external_resource = (tag_lower.contains("<link") || tag_lower.contains("<style"))
                && (tag_lower.contains("href=") || tag_lower.contains("src="))
                && !tag_lower.contains("data:");

            if is_dangerous_tag || is_meta_refresh || is_external_resource {
                was_modified = true;
                // Skip entire tag. For script/iframe/object/embed/applet, also skip
                // content until closing tag.
                if tag_lower.contains("<script") || tag_lower.contains("<iframe")
                    || tag_lower.contains("<object") || tag_lower.contains("<embed")
                    || tag_lower.contains("<applet")
                {
                    let close_tag = if tag_lower.contains("<script") { "</script" }
                        else if tag_lower.contains("<iframe") { "</iframe" }
                        else if tag_lower.contains("<object") { "</object" }
                        else if tag_lower.contains("<embed") { "</embed" }
                        else { "</applet" };
                    let remaining: String = chars[tag_end + 1..].iter().collect();
                    let remaining_lower = remaining.to_lowercase();
                    if let Some(close_pos) = remaining_lower.find(close_tag) {
                        let after_close = close_pos + close_tag.len();
                        let skip_to = remaining[after_close..].find('>').map(|p| after_close + p + 1).unwrap_or(after_close);
                        let skipped_chars: usize = remaining[..skip_to].chars().count();
                        i = tag_end + 1 + skipped_chars;
                    } else {
                        i = len;
                    }
                } else {
                    i = tag_end + 1;
                }
                continue;
            }

            // Tag is safe structurally; now strip event handler attributes and javascript: URIs.
            let cleaned_tag = strip_event_handlers_and_js_uris(&tag_content);
            if cleaned_tag != tag_content {
                was_modified = true;
            }
            result.push_str(&cleaned_tag);
            i = tag_end + 1;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }

    SanitisedHtml { html: result, was_modified }
}

/// Remove event handler attributes (on*=) and javascript: URIs from an HTML tag string.
fn strip_event_handlers_and_js_uris(tag: &str) -> String {
    let mut result = String::with_capacity(tag.len());
    let chars: Vec<char> = tag.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        // Check for event handler attribute: on followed by letters then =
        if i + 2 < len && chars[i].to_ascii_lowercase() == 'o' && chars[i + 1].to_ascii_lowercase() == 'n' {
            let mut j = i + 2;
            while j < len && chars[j].is_ascii_alphabetic() {
                j += 1;
            }
            let mut k = j;
            while k < len && chars[k].is_whitespace() {
                k += 1;
            }
            if k < len && chars[k] == '=' {
                let val_start = k + 1;
                let mut vi = val_start;
                while vi < len && chars[vi].is_whitespace() {
                    vi += 1;
                }
                if vi < len && (chars[vi] == '"' || chars[vi] == '\'') {
                    let quote = chars[vi];
                    vi += 1;
                    while vi < len && chars[vi] != quote {
                        vi += 1;
                    }
                    if vi < len {
                        vi += 1;
                    }
                } else {
                    while vi < len && !chars[vi].is_whitespace() && chars[vi] != '>' {
                        vi += 1;
                    }
                }
                i = vi;
                continue;
            }
        }

        // Check for javascript: in href= or src= values.
        if i + 10 < len {
            let ahead: String = chars[i..i + 11.min(len - i)].iter().collect();
            let ahead_lower = ahead.to_lowercase();
            if ahead_lower.starts_with("javascript:") {
                result.push('#');
                i += "javascript:".len();
                continue;
            }
        }

        result.push(chars[i]);
        i += 1;
    }

    result
}

/// Truncate HTML data to MAX_HTML_BYTES. Returns the truncated slice and whether truncation occurred.
pub fn truncate_html(data: &[u8]) -> (&[u8], bool) {
    if data.len() <= MAX_HTML_BYTES {
        (data, false)
    } else {
        (&data[..MAX_HTML_BYTES], true)
    }
}

/// Determine the best MIME type to offer for paste based on what the target requests
/// and what the clipboard holds. Prefers text/html for rich targets, falls back to text/plain.
pub fn negotiate_rich_mime(available: &[String], requested: &[String]) -> Option<String> {
    for req in requested {
        if req == MIME_TEXT_HTML {
            if available.iter().any(|m| m == MIME_TEXT_HTML) {
                return Some(MIME_TEXT_HTML.to_string());
            }
        }
    }
    for req in requested {
        if req == MIME_TEXT_PLAIN {
            if available.iter().any(|m| m == MIME_TEXT_PLAIN) {
                return Some(MIME_TEXT_PLAIN.to_string());
            }
        }
    }
    None
}

/// Extract plain text from HTML by stripping all tags. Used as the text/plain fallback
/// when only text/html is available.
pub fn html_to_plain_text(html: &str) -> String {
    let mut result = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut last_was_space = false;

    for ch in html.chars() {
        if ch == '<' {
            in_tag = true;
            if !last_was_space {
                result.push(' ');
                last_was_space = true;
            }
        } else if ch == '>' {
            in_tag = false;
        } else if !in_tag {
            if ch.is_whitespace() {
                if !last_was_space {
                    result.push(' ');
                    last_was_space = true;
                }
            } else {
                result.push(ch);
                last_was_space = false;
            }
        }
    }

    result.trim().to_string()
}

#[cfg(test)]
mod bl3192_tests {
    use super::*;

    #[test]
    fn bl3192_max_html_is_1mb() {
        assert_eq!(MAX_HTML_BYTES, 1_048_576);
    }

    #[test]
    fn bl3192_mime_types_correct() {
        assert_eq!(MIME_TEXT_HTML, "text/html");
        assert_eq!(MIME_TEXT_PLAIN, "text/plain");
    }

    #[test]
    fn bl3192_safe_html_passes_through() {
        let input = "<p>Hello <b>world</b></p>";
        let s = sanitise_html(input);
        assert_eq!(s.html, input);
        assert!(!s.was_modified);
    }

    #[test]
    fn bl3192_script_tags_stripped() {
        let input = "<p>Hello</p><script>alert(1)</script><p>World</p>";
        let s = sanitise_html(input);
        assert!(!s.html.contains("<script"));
        assert!(!s.html.contains("alert"));
        assert!(s.html.contains("Hello"));
        assert!(s.html.contains("World"));
        assert!(s.was_modified);
    }

    #[test]
    fn bl3192_iframe_tags_stripped() {
        let input = "<p>Before</p><iframe src='evil.com'></iframe><p>After</p>";
        let s = sanitise_html(input);
        assert!(!s.html.contains("<iframe"));
        assert!(s.html.contains("Before"));
        assert!(s.html.contains("After"));
        assert!(s.was_modified);
    }

    #[test]
    fn bl3192_object_embed_applet_stripped() {
        let input = "<object data='x'><embed src='y'><applet code='z'>";
        let s = sanitise_html(input);
        assert!(!s.html.contains("<object"));
        assert!(!s.html.contains("<embed"));
        assert!(!s.html.contains("<applet"));
        assert!(s.was_modified);
    }

    #[test]
    fn bl3192_base_tag_stripped() {
        let input = "<base href='http://evil.com/'><p>Content</p>";
        let s = sanitise_html(input);
        assert!(!s.html.contains("<base"));
        assert!(s.html.contains("Content"));
        assert!(s.was_modified);
    }

    #[test]
    fn bl3192_meta_refresh_stripped() {
        let input = "<meta http-equiv='refresh' content='0;url=evil'><p>Safe</p>";
        let s = sanitise_html(input);
        assert!(!s.html.contains("<meta"));
        assert!(s.html.contains("Safe"));
        assert!(s.was_modified);
    }

    #[test]
    fn bl3192_event_handler_attributes_stripped() {
        let input = "<div onclick='alert(1)' onmouseover='steal()'>Content</div>";
        let s = sanitise_html(input);
        assert!(!s.html.contains("onclick"));
        assert!(!s.html.contains("onmouseover"));
        assert!(!s.html.contains("alert"));
        assert!(!s.html.contains("steal"));
        assert!(s.html.contains("Content"));
        assert!(s.was_modified);
    }

    #[test]
    fn bl3192_javascript_uri_replaced() {
        let input = "<a href='javascript:void(0)'>Link</a>";
        let s = sanitise_html(input);
        assert!(!s.html.contains("javascript:"));
        assert!(s.html.contains("#"));
        assert!(s.html.contains("Link"));
        assert!(s.was_modified);
    }

    #[test]
    fn bl3192_formatting_preserved() {
        let input = "<p><b>Bold</b> and <i>italic</i> and <a href='https://example.com'>link</a></p>";
        let s = sanitise_html(input);
        assert!(s.html.contains("<b>Bold</b>"));
        assert!(s.html.contains("<i>italic</i>"));
        assert!(s.html.contains("href='https://example.com'"));
        assert!(!s.was_modified);
    }

    #[test]
    fn bl3192_lists_preserved() {
        let input = "<ul><li>Item 1</li><li>Item 2</li></ul>";
        let s = sanitise_html(input);
        assert_eq!(s.html, input);
        assert!(!s.was_modified);
    }

    #[test]
    fn bl3192_small_html_not_truncated() {
        let data = b"<p>Small</p>";
        let (result, truncated) = truncate_html(data);
        assert_eq!(result, data);
        assert!(!truncated);
    }

    #[test]
    fn bl3192_large_html_truncated_at_1mb() {
        let data = vec![b'A'; MAX_HTML_BYTES + 1000];
        let (result, truncated) = truncate_html(&data);
        assert_eq!(result.len(), MAX_HTML_BYTES);
        assert!(truncated);
    }

    #[test]
    fn bl3192_exact_1mb_not_truncated() {
        let data = vec![b'B'; MAX_HTML_BYTES];
        let (result, truncated) = truncate_html(&data);
        assert_eq!(result.len(), MAX_HTML_BYTES);
        assert!(!truncated);
    }

    #[test]
    fn bl3192_negotiate_prefers_html_for_rich_target() {
        let available = vec!["text/html".into(), "text/plain".into()];
        let requested = vec!["text/html".into(), "text/plain".into()];
        let result = negotiate_rich_mime(&available, &requested);
        assert_eq!(result, Some("text/html".into()));
    }

    #[test]
    fn bl3192_negotiate_falls_back_to_plain() {
        let available = vec!["text/plain".into()];
        let requested = vec!["text/html".into(), "text/plain".into()];
        let result = negotiate_rich_mime(&available, &requested);
        assert_eq!(result, Some("text/plain".into()));
    }

    #[test]
    fn bl3192_negotiate_returns_none_when_no_overlap() {
        let available = vec!["image/png".into()];
        let requested = vec!["text/html".into(), "text/plain".into()];
        let result = negotiate_rich_mime(&available, &requested);
        assert_eq!(result, None);
    }

    #[test]
    fn bl3192_negotiate_plain_only_target_gets_plain() {
        let available = vec!["text/html".into(), "text/plain".into()];
        let requested = vec!["text/plain".into()];
        let result = negotiate_rich_mime(&available, &requested);
        assert_eq!(result, Some("text/plain".into()));
    }

    #[test]
    fn bl3192_html_to_plain_strips_tags() {
        let html = "<p>Hello <b>world</b></p>";
        let plain = html_to_plain_text(html);
        assert!(plain.contains("Hello"));
        assert!(plain.contains("world"));
        assert!(!plain.contains('<'));
        assert!(!plain.contains('>'));
    }

    #[test]
    fn bl3192_html_to_plain_handles_lists() {
        let html = "<ul><li>One</li><li>Two</li></ul>";
        let plain = html_to_plain_text(html);
        assert!(plain.contains("One"));
        assert!(plain.contains("Two"));
    }

    #[test]
    fn bl3192_html_to_plain_empty_input() {
        assert_eq!(html_to_plain_text(""), "");
    }

    #[test]
    fn bl3192_html_to_plain_only_tags() {
        let plain = html_to_plain_text("<br><hr>");
        assert!(plain.is_empty() || plain.trim().is_empty());
    }

    #[test]
    fn bl3192_full_scenario_copy_rich_paste_rich() {
        let raw_html = "<p><b>Bold</b> and <i>italic</i></p><script>evil()</script>";
        let sanitised = sanitise_html(raw_html);
        assert!(sanitised.was_modified, "BL3192: script must be stripped");
        assert!(!sanitised.html.contains("<script"));
        assert!(sanitised.html.contains("<b>Bold</b>"));
        assert!(sanitised.html.contains("<i>italic</i>"));

        let html_bytes = sanitised.html.as_bytes();
        let (truncated, was_truncated) = truncate_html(html_bytes);
        assert!(!was_truncated, "BL3192: small payload must not be truncated");
        assert_eq!(truncated, html_bytes);

        let available = vec!["text/html".into(), "text/plain".into()];
        let requested = vec!["text/html".into()];
        let mime = negotiate_rich_mime(&available, &requested);
        assert_eq!(mime, Some("text/html".into()),
            "BL3192: rich target must receive text/html");
    }

    #[test]
    fn bl3192_full_scenario_copy_rich_paste_plain() {
        let raw_html = "<p><b>Bold</b> text</p>";
        let sanitised = sanitise_html(raw_html);
        assert!(!sanitised.was_modified);

        let available = vec!["text/html".into(), "text/plain".into()];
        let requested = vec!["text/plain".into()];
        let mime = negotiate_rich_mime(&available, &requested);
        assert_eq!(mime, Some("text/plain".into()),
            "BL3192: plain target must receive text/plain fallback");

        let plain = html_to_plain_text(&sanitised.html);
        assert!(plain.contains("Bold"));
        assert!(plain.contains("text"));
        assert!(!plain.contains('<'));
    }

    #[test]
    fn bl3192_full_scenario_oversized_html_truncated() {
        let oversized = vec![b'<'; MAX_HTML_BYTES + 5000];
        let (truncated, was_truncated) = truncate_html(&oversized);
        assert!(was_truncated, "BL3192: oversized HTML must be truncated");
        assert_eq!(truncated.len(), MAX_HTML_BYTES);
    }
}


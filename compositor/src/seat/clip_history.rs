//! BL1825 / BL1826: the clipboard history of the compositor seat (docs/design/fluid.md has no part in it; the behaviour is the row's).
//!
//! The seat keeps the last [`MAX_ENTRIES`] text and image selections, never a selection whose source flags it with a
//! password-manager MIME type, in memory only: nothing here touches a disk, and [`ClipHistory::clear_for_logout`] drops
//! everything but pinned entries that are not sensitive. Super+V opens a popup list with search ([`ClipPopup`]); Enter
//! picks an entry and the compositor sets the selection to it, so the next paste anywhere returns it.

use std::collections::VecDeque;
use std::sync::Arc;

/// How many selections the history keeps.
pub const MAX_ENTRIES: usize = 50;
/// BL2785: maximum number of pinned items in clipboard history.
pub const MAX_PINNED: usize = 10;
/// BL2785: toast message shown when attempting to pin beyond the limit.
pub const MAX_PINNED_TOAST: &str = "Maximum 10 pinned items";
/// A selection larger than this is not recorded.
pub const MAX_ENTRY_BYTES: usize = 4 * 1024 * 1024;
/// MIME types a password manager marks its copies with: never recorded.
pub const SECRET_MIMES: &[&str] = &["x-kde-passwordManagerHint", "application/x-sankasi-secret"];

/// BL2787: content-type hints that indicate a password field copy.
/// Detected via `input-purpose=password` Wayland hint or GTK/Qt password widget class.
/// Copies from these sources are never stored in clipboard history.
pub const PASSWORD_CONTENT_TYPES: &[&str] = &[
    "x-sankasi/input-purpose=password",
    "x-gtk/password",
    "x-qt/password",
    "application/x-password-field",
];

/// BL2787: whether any of `mimes` indicates the selection came from a password field.
pub fn is_password_field(mimes: &[String]) -> bool {
    mimes.iter().any(|m| PASSWORD_CONTENT_TYPES.iter().any(|p| m.eq_ignore_ascii_case(p)))
}
/// The text types read, in priority order, and the types a text entry is offered in.
pub const TEXT_MIMES: &[&str] = &["text/plain;charset=utf-8", "text/plain", "UTF8_STRING", "STRING"];
pub const IMAGE_MIME: &str = "image/png";

/// Whether any of `mimes` marks the selection as a secret.
pub fn is_secret(mimes: &[String]) -> bool {
    mimes.iter().any(|m| SECRET_MIMES.iter().any(|s| m.eq_ignore_ascii_case(s)))
}

/// The MIME type to read a selection in for the history: the best text type offered, else a PNG image; None for anything else.
pub fn capture_mime(mimes: &[String]) -> Option<&'static str> {
    TEXT_MIMES
        .iter()
        .chain(std::iter::once(&IMAGE_MIME))
        .find(|want| mimes.iter().any(|m| m.eq_ignore_ascii_case(want)))
        .copied()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    Text(String),
    Image(Arc<Vec<u8>>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub payload: Payload,
    pub pinned: bool,
    /// A sensitive entry never survives a clear, pinned or not.
    pub sensitive: bool,
}

impl Entry {
    /// The MIME types the entry is offered in when it is picked.
    pub fn mimes(&self) -> Vec<String> {
        match &self.payload {
            Payload::Text(_) => TEXT_MIMES.iter().map(|m| m.to_string()).collect(),
            Payload::Image(_) => vec![IMAGE_MIME.to_string()],
        }
    }

    /// The bytes served for a paste.
    pub fn bytes(&self) -> Arc<Vec<u8>> {
        match &self.payload {
            Payload::Text(t) => Arc::new(t.clone().into_bytes()),
            Payload::Image(b) => b.clone(),
        }
    }

    /// One line for the popup list.
    pub fn label(&self) -> String {
        match &self.payload {
            Payload::Text(t) => t.lines().next().unwrap_or("").chars().take(80).collect(),
            Payload::Image(b) => format!("Image ({} bytes)", b.len()),
        }
    }

    fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        match &self.payload {
            Payload::Text(t) => t.to_lowercase().contains(&q),
            Payload::Image(_) => "image".contains(&q) || "picture".contains(&q),
        }
    }
}

/// The history, newest first.
#[derive(Debug, Clone)]
pub struct ClipHistory {
    enabled: bool,
    entries: VecDeque<Entry>,
    next_id: u64,
    /// BL2786: entries removed by the last clear, available for undo within 5 s.
    undo_entries: VecDeque<Entry>,
}

impl Default for ClipHistory {
    fn default() -> Self {
        ClipHistory { enabled: true, entries: VecDeque::new(), next_id: 1, undo_entries: VecDeque::new() }
    }
}

/// BL2785: result of a pin/unpin operation, including toast message when applicable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinResult {
    /// Pin or unpin succeeded.
    Ok,
    /// Pin refused: already at MAX_PINNED. Contains the toast message.
    LimitReached(&'static str),
    /// Entry not found.
    NotFound,
}

impl ClipHistory {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The Settings switch: while off, nothing is recorded (entries already held stay until cleared).
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, id: u64) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// BL3194: as [`record`], but also rejects entries tagged with secret provenance — selections
    /// originating from a surface with a focused password/secret field. This prevents leakage
    /// through intermediate non-secret widgets that received the content via paste: even when
    /// MIME types look normal, the provenance traces back to a secure context and the entry is
    /// silently refused.
    pub fn record_with_provenance(&mut self, mimes: &[String], payload: Payload, secret_provenance: bool) -> Option<u64> {
        if secret_provenance {
            return None;
        }
        self.record(mimes, payload)
    }

    /// Record a selection offered as `mimes` with its `payload`. None when it is not recorded: recording is off, the source
    /// flagged it a secret or a password field (BL2787), it is too large, or the history is full of pinned entries. A copy
    /// equal to an entry already held moves that entry to the front (keeping its pin) instead of adding a second one.
    pub fn record(&mut self, mimes: &[String], payload: Payload) -> Option<u64> {
        if !self.enabled || is_secret(mimes) || is_password_field(mimes) {
            return None;
        }
        let size = match &payload {
            Payload::Text(t) => t.len(),
            Payload::Image(b) => b.len(),
        };
        if size == 0 || size > MAX_ENTRY_BYTES {
            return None;
        }
        if let Some(i) = self.entries.iter().position(|e| e.payload == payload) {
            let e = self.entries.remove(i).unwrap();
            let id = e.id;
            self.entries.push_front(e);
            return Some(id);
        }
        if self.entries.len() >= MAX_ENTRIES {
            // the oldest entry that is not pinned goes; with only pinned entries held there is no room
            let victim = self.entries.iter().rposition(|e| !e.pinned)?;
            self.entries.remove(victim);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.entries.push_front(Entry { id, payload, pinned: false, sensitive: false });
        Some(id)
    }

    /// Entries whose text contains `query` (case-insensitive), newest first; all of them for an empty query.
    pub fn search(&self, query: &str) -> Vec<&Entry> {
        self.entries.iter().filter(|e| e.matches(query)).collect()
    }

    /// BL2785: pin or unpin an entry with max-10 enforcement.
    /// Pinning beyond MAX_PINNED returns `PinResult::LimitReached` with the toast message.
    /// Unpinning always succeeds (returns item to chronological position via sorted_entries).
    pub fn set_pinned(&mut self, id: u64, pinned: bool) -> PinResult {
        let Some(entry) = self.entries.iter().find(|e| e.id == id) else {
            return PinResult::NotFound;
        };
        if pinned && !entry.pinned {
            let current_pinned = self.entries.iter().filter(|e| e.pinned).count();
            if current_pinned >= MAX_PINNED {
                return PinResult::LimitReached(MAX_PINNED_TOAST);
            }
        }
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.pinned = pinned;
            PinResult::Ok
        } else {
            PinResult::NotFound
        }
    }

    /// BL2785: entries sorted with pinned items first (in pin order), then unpinned
    /// items in chronological order (newest first). Used for display in the popup.
    pub fn sorted_entries(&self) -> Vec<&Entry> {
        let mut pinned: Vec<&Entry> = self.entries.iter().filter(|e| e.pinned).collect();
        // Pinned items keep their relative order (most recently pinned at front since
        // record() moves duplicates to front and pin preserves position).
        let mut unpinned: Vec<&Entry> = self.entries.iter().filter(|e| !e.pinned).collect();
        // Unpinned are already newest-first from VecDeque ordering.
        pinned.append(&mut unpinned);
        pinned
    }

    /// BL2785: count of currently pinned entries.
    pub fn pinned_count(&self) -> usize {
        self.entries.iter().filter(|e| e.pinned).count()
    }

    pub fn set_sensitive(&mut self, id: u64, sensitive: bool) -> bool {
        match self.entries.iter_mut().find(|e| e.id == id) {
            Some(e) => {
                e.sensitive = sensitive;
                true
            }
            None => false,
        }
    }

    /// Clear history: everything goes except pinned entries that are not sensitive.
    pub fn clear(&mut self) {
        self.entries.retain(|e| e.pinned && !e.sensitive);
    }

    /// Logout: the history is memory only, so the same rule applies as to Clear.
    pub fn clear_for_logout(&mut self) {
        self.clear();
    }

    /// BL2786: clear non-pinned items, saving them for undo within 5 s.
    /// Sensitive entries are never saved for undo (they cannot be restored).
    pub fn clear_with_undo(&mut self) {
        self.undo_entries.clear();
        for e in self.entries.iter().filter(|e| !e.sensitive && !e.pinned) {
            self.undo_entries.push_back(e.clone());
        }
        self.entries.retain(|e| e.pinned && !e.sensitive);
    }

    /// BL2786: restore entries removed by the last clear_with_undo.
    pub fn undo_clear(&mut self) -> usize {
        let n = self.undo_entries.len();
        while let Some(e) = self.undo_entries.pop_front() {
            self.entries.push_back(e);
        }
        n
    }
}

/// The Super+V popup: a query and the highlighted row of the filtered list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClipPopup {
    pub query: String,
    pub selected: usize,
}

impl ClipPopup {
    /// The ids the popup lists now.
    pub fn visible(&self, history: &ClipHistory) -> Vec<u64> {
        history.search(&self.query).iter().map(|e| e.id).collect()
    }

    pub fn type_text(&mut self, text: &str) {
        self.query.push_str(text);
        self.selected = 0;
    }

    pub fn backspace(&mut self) {
        self.query.pop();
        self.selected = 0;
    }

    pub fn step(&mut self, delta: i32, history: &ClipHistory) {
        let n = self.visible(history).len();
        if n == 0 {
            self.selected = 0;
            return;
        }
        self.selected = (self.selected as i32 + delta).clamp(0, n as i32 - 1) as usize;
    }

    /// Enter: the id of the highlighted row.
    pub fn pick(&self, history: &ClipHistory) -> Option<u64> {
        self.visible(history).get(self.selected).copied()
    }
}

/// A selection read from its source for the history.
#[derive(Debug, Clone)]
pub struct Captured {
    /// every type the source offered (for the secret check)
    pub mimes: Vec<String>,
    /// the type that was read
    pub mime: &'static str,
    pub bytes: Vec<u8>,
    /// BL3194: true when the selection originated from a surface with a focused password/secret
    /// field (provenance tracked via surface metadata). Entries with secret provenance are never
    /// recorded, even if their MIME types look normal — this prevents leakage through intermediate
    /// non-secret widgets that received the secret via paste.
    pub secret_provenance: bool,
}

impl Default for Captured {
    fn default() -> Self {
        Captured { mimes: Vec::new(), mime: "text/plain", bytes: Vec::new(), secret_provenance: false }
    }
}

/// A key while the popup is open: Escape closes it, Up/Down move, Backspace edits the query, Enter picks (the id is left in
/// `clipboard_pick` for the seat, which sets the selection), any text types into the search. Evdev keycodes.
pub fn popup_key(state: &mut crate::state::CompositorState, keycode: u32, text: &str) {
    match keycode {
        1 => state.clipboard_popup_open = false,
        28 | 96 => {
            state.clipboard_pick = state.clip_popup.pick(&state.clip_history);
            state.clipboard_popup_open = false;
        }
        103 => state.clip_popup.step(-1, &state.clip_history),
        108 => state.clip_popup.step(1, &state.clip_history),
        14 => state.clip_popup.backspace(),
        _ if !text.is_empty() && !text.chars().any(|c| c.is_control()) => state.clip_popup.type_text(text),
        _ => {}
    }
}

/// The rows Settings lists, newest first.
pub fn snapshot(h: &ClipHistory) -> Vec<crate::seat::clip_ctl::SnapshotEntry> {
    h.entries()
        .map(|e| crate::seat::clip_ctl::SnapshotEntry { id: e.id, label: e.label(), pinned: e.pinned, image: matches!(e.payload, Payload::Image(_)) })
        .collect()
}

/// BL1826: take Settings' Clear and Pin commands and publish the list it shows (only when it changed; nothing is left published
/// while recording is off and the history is empty).
pub fn poll_control(state: &mut crate::state::CompositorState) {
    for cmd in crate::seat::clip_ctl::take_commands() {
        match cmd {
            crate::seat::clip_ctl::Command::Clear => state.clip_history.clear(),
            crate::seat::clip_ctl::Command::Pin { id, pinned } => {
                state.clip_history.set_pinned(id, pinned);
            }
        }
    }
    let now = snapshot(&state.clip_history);
    if now == state.clip_published {
        return;
    }
    if now.is_empty() && !state.clip_history.enabled() {
        crate::seat::clip_ctl::unpublish();
    } else {
        let _ = crate::seat::clip_ctl::publish(&now);
    }
    state.clip_published = now;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(types: &[&str]) -> Vec<String> {
        types.iter().map(|s| s.to_string()).collect()
    }
    fn text(s: &str) -> Payload {
        Payload::Text(s.to_string())
    }

    #[test]
    fn keeps_the_last_max_entries_newest_first() {
        // BL1825 said 25; BL2784 (the Super+V panel) raised it to 50, which MAX_ENTRIES is: the test follows the constant
        let mut h = ClipHistory::default();
        for i in 0..MAX_ENTRIES + 5 {
            h.record(&m(&["text/plain"]), text(&format!("copy {i}"))).unwrap();
        }
        assert_eq!(h.len(), MAX_ENTRIES);
        let first = h.entries().next().unwrap();
        assert_eq!(first.payload, text(&format!("copy {}", MAX_ENTRIES + 4)));
        assert_eq!(h.entries().last().unwrap().payload, text("copy 5"), "the five oldest fell off");
    }

    #[test]
    fn a_password_manager_copy_never_appears() {
        let mut h = ClipHistory::default();
        assert!(h.record(&m(&["text/plain", "x-kde-passwordManagerHint"]), text("hunter2")).is_none());
        assert!(h.record(&m(&["text/plain", "X-KDE-PasswordManagerHint"]), text("hunter3")).is_none(), "case does not matter");
        assert!(h.is_empty());
        assert!(h.search("hunter").is_empty());
    }

    // ---- BL2787: password field clipboard exclusion ------------------------------------

    #[test]
    fn bl2787_password_content_types_has_four_entries() {
        assert_eq!(PASSWORD_CONTENT_TYPES.len(), 4, "BL2787: must define 4 password content types");
    }

    #[test]
    fn bl2787_is_password_field_detects_wayland_hint() {
        assert!(
            is_password_field(&m(&["text/plain", "x-sankasi/input-purpose=password"])),
            "BL2787: must detect Wayland input-purpose=password hint"
        );
    }

    #[test]
    fn bl2787_is_password_field_detects_gtk_class() {
        assert!(
            is_password_field(&m(&["text/plain", "x-gtk/password"])),
            "BL2787: must detect GTK password widget class"
        );
    }

    #[test]
    fn bl2787_is_password_field_detects_qt_class() {
        assert!(
            is_password_field(&m(&["text/plain", "x-qt/password"])),
            "BL2787: must detect Qt password widget class"
        );
    }

    #[test]
    fn bl2787_is_password_field_detects_generic_type() {
        assert!(
            is_password_field(&m(&["application/x-password-field"])),
            "BL2787: must detect generic password field MIME type"
        );
    }

    #[test]
    fn bl2787_is_password_field_case_insensitive() {
        assert!(
            is_password_field(&m(&["X-SANKASI/INPUT-PURPOSE=PASSWORD"])),
            "BL2787: detection must be case-insensitive"
        );
        assert!(
            is_password_field(&m(&["X-GTK/PASSWORD"])),
            "BL2787: GTK detection must be case-insensitive"
        );
    }

    #[test]
    fn bl2787_is_password_field_returns_false_for_normal_text() {
        assert!(
            !is_password_field(&m(&["text/plain"])),
            "BL2787: normal text must not be flagged as password"
        );
        assert!(
            !is_password_field(&m(&["text/plain;charset=utf-8"])),
            "BL2787: UTF-8 text must not be flagged as password"
        );
    }

    #[test]
    fn bl2787_is_password_field_returns_false_for_empty() {
        assert!(
            !is_password_field(&[]),
            "BL2787: empty MIME list must not be flagged"
        );
    }

    #[test]
    fn bl2787_password_field_copy_never_appears_in_history() {
        let mut h = ClipHistory::default();
        assert!(
            h.record(&m(&["text/plain", "x-sankasi/input-purpose=password"]), text("my-secret-pw")).is_none(),
            "BL2787: password field copy must not be recorded"
        );
        assert!(h.is_empty(), "BL2787: history must remain empty after password field copy");
    }

    #[test]
    fn bl2787_gtk_password_copy_never_appears_in_history() {
        let mut h = ClipHistory::default();
        assert!(
            h.record(&m(&["text/plain", "x-gtk/password"]), text("gtk-secret")).is_none(),
            "BL2787: GTK password copy must not be recorded"
        );
        assert!(h.is_empty());
    }

    #[test]
    fn bl2787_qt_password_copy_never_appears_in_history() {
        let mut h = ClipHistory::default();
        assert!(
            h.record(&m(&["text/plain", "x-qt/password"]), text("qt-secret")).is_none(),
            "BL2787: Qt password copy must not be recorded"
        );
        assert!(h.is_empty());
    }

    #[test]
    fn bl2787_normal_copy_still_works_alongside_password_exclusion() {
        let mut h = ClipHistory::default();
        // Normal copy should succeed.
        let id = h.record(&m(&["text/plain"]), text("normal-text"));
        assert!(id.is_some(), "BL2787: normal copy must still work");
        assert_eq!(h.len(), 1);
        // Password copy should fail without affecting existing entries.
        assert!(h.record(&m(&["text/plain", "x-sankasi/input-purpose=password"]), text("pw")).is_none());
        assert_eq!(h.len(), 1, "BL2787: password copy must not add entry");
        assert_eq!(h.entries().next().unwrap().payload, text("normal-text"));
    }

    #[test]
    fn repeated_copies_move_to_the_front_and_keep_their_pin() {
        let mut h = ClipHistory::default();
        let a = h.record(&m(&["text/plain"]), text("a")).unwrap();
        h.record(&m(&["text/plain"]), text("b")).unwrap();
        h.set_pinned(a, true);
        assert_eq!(h.record(&m(&["text/plain"]), text("a")), Some(a));
        assert_eq!(h.len(), 2);
        assert_eq!(h.entries().next().unwrap().id, a);
        assert!(h.get(a).unwrap().pinned);
    }

    #[test]
    fn search_filters_text_and_names_images() {
        let mut h = ClipHistory::default();
        h.record(&m(&["text/plain"]), text("Hello World")).unwrap();
        h.record(&m(&["text/plain"]), text("other")).unwrap();
        h.record(&m(&["image/png"]), Payload::Image(Arc::new(vec![1, 2, 3]))).unwrap();
        assert_eq!(h.search("").len(), 3);
        assert_eq!(h.search("world").len(), 1);
        assert_eq!(h.search("image").len(), 1);
        assert!(h.search("nothing").is_empty());
    }

    #[test]
    fn off_records_nothing_and_clear_keeps_only_pinned_non_sensitive() {
        let mut h = ClipHistory::default();
        let keep = h.record(&m(&["text/plain"]), text("keep")).unwrap();
        let sens = h.record(&m(&["text/plain"]), text("sensitive pin")).unwrap();
        h.record(&m(&["text/plain"]), text("drop")).unwrap();
        h.set_pinned(keep, true);
        h.set_pinned(sens, true);
        h.set_sensitive(sens, true);
        h.clear();
        assert_eq!(h.entries().map(|e| e.id).collect::<Vec<_>>(), vec![keep]);
        h.set_enabled(false);
        assert!(h.record(&m(&["text/plain"]), text("while off")).is_none());
        h.set_enabled(true);
        assert!(h.record(&m(&["text/plain"]), text("back on")).is_some());
        h.clear_for_logout();
        assert_eq!(h.len(), 1, "logout leaves only the pinned, non-sensitive entry");
    }

    #[test]
    fn pins_are_capped_so_a_full_history_still_has_room_and_oversize_is_refused() {
        // BL2785 caps the pins at MAX_PINNED (10), so a history can no longer be full of them: it was this test's premise (50 pins)
        let mut h = ClipHistory::default();
        let mut pinned = vec![];
        for i in 0..MAX_ENTRIES {
            let id = h.record(&m(&["text/plain"]), text(&format!("p{i}"))).unwrap();
            if h.set_pinned(id, true) == PinResult::Ok {
                pinned.push(id);
            }
        }
        assert_eq!(pinned.len(), MAX_PINNED, "only ten pins were taken");
        assert_eq!(h.pinned_count(), MAX_PINNED);
        // a copy into the full history evicts the oldest unpinned entry, never a pin
        assert!(h.record(&m(&["text/plain"]), text("new")).is_some());
        assert_eq!(h.len(), MAX_ENTRIES);
        assert!(pinned.iter().all(|id| h.get(*id).is_some_and(|e| e.pinned)), "every pin survived");
        let mut g = ClipHistory::default();
        assert!(g.record(&m(&["text/plain"]), Payload::Text("x".repeat(MAX_ENTRY_BYTES + 1))).is_none());
    }

    #[test]
    fn capture_prefers_text_then_png() {
        assert_eq!(capture_mime(&m(&["image/png", "text/plain"])), Some("text/plain"));
        assert_eq!(capture_mime(&m(&["image/png"])), Some("image/png"));
        assert_eq!(capture_mime(&m(&["application/octet-stream"])), None);
        assert_eq!(capture_mime(&m(&["UTF8_STRING", "text/plain;charset=utf-8"])), Some("text/plain;charset=utf-8"));
    }

    // ---- BL2785: pin items in clipboard history ------------------------------------

    #[test]
    fn bl2785_max_pinned_constant_is_10() {
        assert_eq!(MAX_PINNED, 10, "BL2785: max pinned must be 10");
    }

    #[test]
    fn bl2785_toast_message_matches_spec() {
        assert_eq!(
            MAX_PINNED_TOAST, "Maximum 10 pinned items",
            "BL2785: toast must match spec exactly"
        );
    }

    #[test]
    fn bl2785_pin_succeeds_under_limit() {
        let mut h = ClipHistory::default();
        let id = h.record(&m(&["text/plain"]), text("a")).unwrap();
        let result = h.set_pinned(id, true);
        assert_eq!(result, PinResult::Ok, "BL2785: pin under limit must succeed");
        assert!(h.get(id).unwrap().pinned);
    }

    #[test]
    fn bl2785_unpin_always_succeeds() {
        let mut h = ClipHistory::default();
        let id = h.record(&m(&["text/plain"]), text("a")).unwrap();
        h.set_pinned(id, true);
        let result = h.set_pinned(id, false);
        assert_eq!(result, PinResult::Ok, "BL2785: unpin must always succeed");
        assert!(!h.get(id).unwrap().pinned);
    }

    #[test]
    fn bl2785_pin_nonexistent_returns_not_found() {
        let mut h = ClipHistory::default();
        let result = h.set_pinned(9999, true);
        assert_eq!(result, PinResult::NotFound, "BL2785: nonexistent entry must return NotFound");
    }

    #[test]
    fn bl2785_eleventh_pin_returns_limit_reached_with_toast() {
        let mut h = ClipHistory::default();
        // Pin 10 items.
        for i in 0..MAX_PINNED {
            let id = h.record(&m(&["text/plain"]), text(&format!("item{i}"))).unwrap();
            assert_eq!(h.set_pinned(id, true), PinResult::Ok);
        }
        assert_eq!(h.pinned_count(), MAX_PINNED);
        // Attempt an 11th pin.
        let extra = h.record(&m(&["text/plain"]), text("extra")).unwrap();
        let result = h.set_pinned(extra, true);
        assert_eq!(
            result,
            PinResult::LimitReached(MAX_PINNED_TOAST),
            "BL2785: 11th pin must return LimitReached with toast"
        );
        assert!(!h.get(extra).unwrap().pinned, "BL2785: refused pin must not change state");
        assert_eq!(h.pinned_count(), MAX_PINNED, "BL2785: pinned count unchanged after refusal");
    }

    #[test]
    fn bl2785_unpin_frees_slot_for_new_pin() {
        let mut h = ClipHistory::default();
        let mut ids = Vec::new();
        for i in 0..MAX_PINNED {
            let id = h.record(&m(&["text/plain"]), text(&format!("item{i}"))).unwrap();
            h.set_pinned(id, true);
            ids.push(id);
        }
        // Unpin one.
        h.set_pinned(ids[0], false);
        assert_eq!(h.pinned_count(), MAX_PINNED - 1);
        // Now an 11th pin should succeed.
        let new_id = h.record(&m(&["text/plain"]), text("new")).unwrap();
        assert_eq!(h.set_pinned(new_id, true), PinResult::Ok, "BL2785: unpin must free slot");
        assert_eq!(h.pinned_count(), MAX_PINNED);
    }

    #[test]
    fn bl2785_sorted_entries_shows_pinned_first() {
        let mut h = ClipHistory::default();
        let a = h.record(&m(&["text/plain"]), text("first")).unwrap();
        let b = h.record(&m(&["text/plain"]), text("second")).unwrap();
        let c = h.record(&m(&["text/plain"]), text("third")).unwrap();
        // Pin first and third; leave second unpinned.
        h.set_pinned(a, true);
        h.set_pinned(c, true);
        let sorted = h.sorted_entries();
        assert_eq!(sorted.len(), 3);
        // Pinned entries come first.
        assert!(sorted[0].pinned, "BL2785: first sorted entry must be pinned");
        assert!(sorted[1].pinned, "BL2785: second sorted entry must be pinned");
        assert!(!sorted[2].pinned, "BL2785: last sorted entry must be unpinned");
        assert_eq!(sorted[2].id, b, "BL2785: unpinned entry is second (b)");
    }

    #[test]
    fn bl2785_clear_all_preserves_pinned_items() {
        let mut h = ClipHistory::default();
        let pinned = h.record(&m(&["text/plain"]), text("keep")).unwrap();
        h.set_pinned(pinned, true);
        h.record(&m(&["text/plain"]), text("drop1")).unwrap();
        h.record(&m(&["text/plain"]), text("drop2")).unwrap();
        assert_eq!(h.len(), 3);
        h.clear();
        assert_eq!(h.len(), 1, "BL2785: clear must keep only pinned non-sensitive");
        assert_eq!(h.entries().next().unwrap().id, pinned);
    }

    #[test]
    fn bl2785_pinned_count_tracks_correctly() {
        let mut h = ClipHistory::default();
        assert_eq!(h.pinned_count(), 0);
        let a = h.record(&m(&["text/plain"]), text("a")).unwrap();
        let b = h.record(&m(&["text/plain"]), text("b")).unwrap();
        h.set_pinned(a, true);
        assert_eq!(h.pinned_count(), 1);
        h.set_pinned(b, true);
        assert_eq!(h.pinned_count(), 2);
        h.set_pinned(a, false);
        assert_eq!(h.pinned_count(), 1);
    }

    #[test]
    fn the_popup_searches_steps_and_picks() {
        let mut h = ClipHistory::default();
        for t in ["apple", "banana", "apricot"] {
            h.record(&m(&["text/plain"]), text(t)).unwrap();
        }
        let mut p = ClipPopup::default();
        assert_eq!(p.visible(&h).len(), 3);
        p.step(1, &h);
        let second = p.pick(&h).unwrap();
        assert_eq!(h.get(second).unwrap().payload, text("banana"));
        p.type_text("ap");
        assert_eq!(p.visible(&h).len(), 2);
        assert_eq!(h.get(p.pick(&h).unwrap()).unwrap().payload, text("apricot"));
        p.backspace();
        p.step(10, &h);
        assert_eq!(p.selected, 2usize.min(p.visible(&h).len() - 1));
    }

    // ── BL2786: clear with undo ──────────────────────────────────────────────

    #[test]
    fn bl2786_clear_with_undo_removes_unpinned_and_preserves_pinned() {
        let mut h = ClipHistory::default();
        // 10 items total: IDs 1-10, pin items 3 and 7
        for i in 1..=10u64 {
            h.record(&["text/plain".into()], text(&format!("item-{i}")));
        }
        h.set_pinned(3, true);
        h.set_pinned(7, true);
        assert_eq!(h.entries.len(), 10);
        assert_eq!(h.pinned_count(), 2);

        h.clear_with_undo();

        // Only pinned items remain
        assert_eq!(h.entries.len(), 2, "BL2786: only pinned items must remain after clear_with_undo");
        assert_eq!(h.pinned_count(), 2);
        // Undo buffer has the 8 removed entries
        assert_eq!(h.undo_entries.len(), 8, "BL2786: 8 unpinned items must be saved for undo");
    }

    #[test]
    fn bl2786_undo_clear_restores_removed_items() {
        let mut h = ClipHistory::default();
        for i in 1..=10u64 {
            h.record(&["text/plain".into()], text(&format!("item-{i}")));
        }
        h.set_pinned(3, true);
        h.set_pinned(7, true);

        h.clear_with_undo();
        let restored = h.undo_clear();

        assert_eq!(restored, 8, "BL2786: undo_clear must report 8 restored items");
        assert_eq!(h.entries.len(), 10, "BL2786: all 10 items must be present after undo");
        assert_eq!(h.undo_entries.len(), 0, "BL2786: undo buffer must be empty after undo");
        // Pinned items still pinned
        assert_eq!(h.pinned_count(), 2);
    }

    #[test]
    fn bl2786_undo_clear_without_prior_clear_returns_zero() {
        let mut h = ClipHistory::default();
        h.record(&["text/plain".into()], text("hello"));
        let restored = h.undo_clear();
        assert_eq!(restored, 0, "BL2786: undo_clear with no prior clear must return 0");
        assert_eq!(h.entries.len(), 1, "BL2786: existing entries must be untouched");
    }

    #[test]
    fn bl2786_second_clear_overwrites_previous_undo_buffer() {
        let mut h = ClipHistory::default();
        for i in 1..=5u64 {
            h.record(&["text/plain".into()], text(&format!("first-{i}")));
        }
        h.clear_with_undo();
        assert_eq!(h.undo_entries.len(), 5);

        // Add new items and clear again
        for i in 1..=3u64 {
            h.record(&["text/plain".into()], text(&format!("second-{i}")));
        }
        h.clear_with_undo();
        assert_eq!(h.undo_entries.len(), 3, "BL2786: second clear must overwrite undo buffer with only new items");

        let restored = h.undo_clear();
        assert_eq!(restored, 3, "BL2786: undo after second clear restores only the 3 new items");
    }

    #[test]
    fn bl2786_clear_with_undo_excludes_sensitive_pinned_from_undo() {
        let mut h = ClipHistory::default();
        h.record(&["text/plain".into()], text("secret"));
        let id = h.entries.front().unwrap().id;
        h.set_pinned(id, true);
        h.set_sensitive(id, true);
        h.record(&["text/plain".into()], text("normal"));

        h.clear_with_undo();

        // Sensitive pinned item is removed (not retained) and NOT in undo buffer
        assert_eq!(h.entries.len(), 0, "BL2786: sensitive pinned items are not retained by clear");
        assert_eq!(h.undo_entries.len(), 1, "BL2786: only the normal item is in the undo buffer");
        assert_eq!(h.undo_entries.front().unwrap().payload, text("normal"));
    }

    // ---- BL3194: secret provenance tracking ------------------------------------

    /// BL3194: record_with_provenance rejects entries with secret_provenance even when MIME types look normal.
    #[test]
    fn bl3194_record_with_provenance_rejects_secret_provenance_with_normal_mimes() {
        let mut h = ClipHistory::default();
        assert!(
            h.record_with_provenance(&m(&["text/plain"]), text("leaked-password"), true).is_none(),
            "BL3194: record_with_provenance must silently refuse entries tagged with secret provenance"
        );
        assert!(h.is_empty(), "BL3194: no entry should exist after secret-provenance refusal");
    }

    /// BL3194: normal copies (secret_provenance=false) still work via record_with_provenance.
    #[test]
    fn bl3194_normal_copy_still_records_with_false_provenance() {
        let mut h = ClipHistory::default();
        let id = h.record_with_provenance(&m(&["text/plain"]), text("safe-text"), false);
        assert!(id.is_some(), "BL3194: normal copy with false provenance must be recorded");
        assert_eq!(h.len(), 1);
        assert_eq!(h.entries().next().unwrap().payload, text("safe-text"));
    }

    /// BL3194: secret provenance blocks recording even when is_secret and is_password_field both return false.
    /// This is the intermediate-widget scenario: content pasted from a password field into a normal text field,
    /// then copied again — the MIME types are clean but the provenance traces back to a secure context.
    #[test]
    fn bl3194_provenance_blocks_intermediate_widget_leak() {
        let mut h = ClipHistory::default();
        let clean_mimes = m(&["text/plain", "text/plain;charset=utf-8"]);
        assert!(!is_secret(&clean_mimes), "MIMEs must not trigger is_secret");
        assert!(!is_password_field(&clean_mimes), "MIMEs must not trigger is_password_field");
        assert!(
            h.record_with_provenance(&clean_mimes, text("intermediate-leak"), true).is_none(),
            "BL3194: provenance must block recording even when MIME checks pass"
        );
        assert!(h.is_empty());
    }

    /// BL3194: Captured struct carries secret_provenance field for wayland_socket to set.
    #[test]
    fn bl3194_captured_struct_has_secret_provenance_field() {
        let c = Captured {
            mimes: vec!["text/plain".into()],
            mime: "text/plain",
            bytes: b"test".to_vec(),
            secret_provenance: true,
        };
        assert!(c.secret_provenance, "BL3194: Captured must carry secret_provenance for provenance tracking");
    }
}
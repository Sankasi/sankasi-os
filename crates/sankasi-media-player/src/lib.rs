//! BL2861: Media player playlist sidebar model.
//!
//! The playlist sidebar is 280 px wide and shows queued items with:
//! - Thumbnail 64×36 px
//! - Title (body, single-line ellipsis)
//! - Duration (caption_mono)
//! - Active item: accent left border 3 px + surface_glass_hover background
//! - Drag reorder with 4 px drop indicator
//! - Double-click jumps to item
//! - Right-click context menu: Remove / Move to Top / Show in Files
//!
//! Responsive: sidebar collapses to 48 px icon rail when window width < 720 px.

use serde::{Deserialize, Serialize};

/// Full sidebar width in logical pixels.
pub const SIDEBAR_WIDTH_PX: u32 = 280;

/// Collapsed icon rail width when window is narrow.
pub const ICON_RAIL_WIDTH_PX: u32 = 48;

/// Window width threshold below which the sidebar collapses to icon rail.
pub const COLLAPSE_THRESHOLD_PX: u32 = 720;

/// Thumbnail dimensions for each playlist item.
pub const THUMBNAIL_W_PX: u32 = 64;
pub const THUMBNAIL_H_PX: u32 = 36;

/// Height of each playlist row in logical pixels.
pub const ROW_HEIGHT_PX: u32 = 52;

/// Width of the accent left border on the active item.
pub const ACTIVE_BORDER_PX: u32 = 3;

/// Height of the drag-and-drop indicator line.
pub const DROP_INDICATOR_PX: u32 = 4;

/// A single item in the playlist queue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistItem {
    /// Unique identifier for this item (e.g. file path or track ID).
    pub id: String,
    /// Display title (single-line, truncated with ellipsis by the renderer).
    pub title: String,
    /// Duration in seconds.
    pub duration_secs: u32,
    /// Optional thumbnail path or URI.
    pub thumbnail: Option<String>,
}

/// Context menu actions available on right-click of a playlist item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContextAction {
    /// Remove this item from the playlist.
    Remove,
    /// Move this item to the top of the queue.
    MoveToTop,
    /// Open the containing folder in Files.
    ShowInFiles,
}

impl ContextAction {
    /// All context menu actions in display order.
    pub const ALL: [ContextAction; 3] = [
        ContextAction::Remove,
        ContextAction::MoveToTop,
        ContextAction::ShowInFiles,
    ];

    /// Human-readable label for the context menu.
    pub fn label(&self) -> &'static str {
        match self {
            ContextAction::Remove => "Remove",
            ContextAction::MoveToTop => "Move to Top",
            ContextAction::ShowInFiles => "Show in Files",
        }
    }
}

/// The playlist queue state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    /// Ordered list of queued items.
    pub items: Vec<PlaylistItem>,
    /// Index of the currently playing/active item (None if nothing is playing).
    pub active_index: Option<usize>,
}

impl Playlist {
    /// Create an empty playlist.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of items in the queue.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the queue is empty.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Add an item to the end of the queue.
    pub fn push(&mut self, item: PlaylistItem) {
        self.items.push(item);
    }

    /// Remove the item at `index`. Returns the removed item, or None if out of bounds.
    /// Adjusts `active_index` if needed.
    pub fn remove(&mut self, index: usize) -> Option<PlaylistItem> {
        if index >= self.items.len() {
            return None;
        }
        let removed = self.items.remove(index);
        // Adjust active_index
        if let Some(ai) = self.active_index {
            if ai == index {
                self.active_index = None;
            } else if ai > index {
                self.active_index = Some(ai - 1);
            }
        }
        Some(removed)
    }

    /// Move the item at `from` to position `to` (drag reorder).
    /// `to` is the desired final index of the moved item.
    /// Returns true if the move was performed.
    pub fn reorder(&mut self, from: usize, to: usize) -> bool {
        if from >= self.items.len() || to >= self.items.len() || from == to {
            return false;
        }
        let item = self.items.remove(from);
        // After removal, indices above `from` shift down by one.
        // Insert at `to` if moving up (to < from), or `to - 1` if moving down
        // (because the removed slot already shifted everything above it).
        let target = if to > from { to - 1 } else { to };
        self.items.insert(target, item);
        // Adjust active_index to follow the active item
        if let Some(ai) = self.active_index {
            self.active_index = Some(if ai == from {
                target
            } else if from < ai && target >= ai {
                ai - 1
            } else if from > ai && target <= ai {
                ai + 1
            } else {
                ai
            });
        }
        true
    }

    /// Move the item at `index` to the top of the queue.
    pub fn move_to_top(&mut self, index: usize) -> bool {
        self.reorder(index, 0)
    }

    /// Set the active (playing) item by index.
    pub fn set_active(&mut self, index: usize) -> bool {
        if index < self.items.len() {
            self.active_index = Some(index);
            true
        } else {
            false
        }
    }

    /// Get the effective sidebar width based on window width.
    /// Returns ICON_RAIL_WIDTH_PX when window_width < COLLAPSE_THRESHOLD_PX,
    /// otherwise SIDEBAR_WIDTH_PX.
    pub fn sidebar_width(window_width: u32) -> u32 {
        if window_width < COLLAPSE_THRESHOLD_PX {
            ICON_RAIL_WIDTH_PX
        } else {
            SIDEBAR_WIDTH_PX
        }
    }

    /// Whether the sidebar is collapsed to icon rail for the given window width.
    pub fn is_collapsed(window_width: u32) -> bool {
        window_width < COLLAPSE_THRESHOLD_PX
    }

    /// Format a duration in seconds as "M:SS" or "H:MM:SS".
    pub fn format_duration(secs: u32) -> String {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        if h > 0 {
            format!("{}:{:02}:{:02}", h, m, s)
        } else {
            format!("{}:{:02}", m, s)
        }
    }
}

#[cfg(test)]
mod bl2861_tests {
    use super::*;

    fn make_items(n: usize) -> Vec<PlaylistItem> {
        (0..n)
            .map(|i| PlaylistItem {
                id: format!("track-{:03}", i),
                title: format!("Track {}", i + 1),
                duration_secs: 180 + i as u32 * 30,
                thumbnail: None,
            })
            .collect()
    }

    #[test]
    fn bl2861_reorder_moves_item_15_to_position_3() {
        let mut pl = Playlist {
            items: make_items(20),
            active_index: None,
        };
        assert_eq!(pl.items[15].id, "track-015");
        assert_eq!(pl.items[3].id, "track-003");

        let ok = pl.reorder(15, 3);
        assert!(ok, "reorder must succeed");
        // Item that was at index 15 is now at index 3
        assert_eq!(pl.items[3].id, "track-015", "item #15 must move to position #3");
        // Items originally at indices 3..15 shifted down by one to indices 4..16
        assert_eq!(pl.items[4].id, "track-003", "former item #3 shifts to #4");
        assert_eq!(pl.items[15].id, "track-014", "former item #14 shifts to #15");
        // Items after the original position are unaffected
        assert_eq!(pl.items[16].id, "track-016", "item #16 stays at #16");
        assert_eq!(pl.len(), 20, "count unchanged after reorder");
    }

    #[test]
    fn bl2861_reorder_preserves_active_index() {
        let mut pl = Playlist {
            items: make_items(20),
            active_index: Some(10),
        };
        // Move item 15 to position 3; items 3..14 shift up by one, so active at 10 → 11
        pl.reorder(15, 3);
        assert_eq!(pl.active_index, Some(11), "active index must adjust when items shift");
    }

    #[test]
    fn bl2861_reorder_active_item_follows_itself() {
        let mut pl = Playlist {
            items: make_items(20),
            active_index: Some(15),
        };
        // Move the active item itself from 15 to 3
        pl.reorder(15, 3);
        assert_eq!(pl.active_index, Some(3), "active index must follow the moved item");
    }

    #[test]
    fn bl2861_remove_adjusts_active_index() {
        let mut pl = Playlist {
            items: make_items(10),
            active_index: Some(5),
        };
        pl.remove(3);
        assert_eq!(pl.active_index, Some(4), "active index decrements when item before it is removed");
        assert_eq!(pl.len(), 9);
    }

    #[test]
    fn bl2861_remove_active_item_clears_active() {
        let mut pl = Playlist {
            items: make_items(10),
            active_index: Some(5),
        };
        pl.remove(5);
        assert_eq!(pl.active_index, None, "removing the active item clears active_index");
    }

    #[test]
    fn bl2861_move_to_top() {
        let mut pl = Playlist {
            items: make_items(10),
            active_index: None,
        };
        assert!(pl.move_to_top(7));
        assert_eq!(pl.items[0].id, "track-007", "item #7 must be at top");
        assert_eq!(pl.len(), 10);
    }

    #[test]
    fn bl2861_sidebar_collapses_below_720() {
        assert_eq!(Playlist::sidebar_width(700), ICON_RAIL_WIDTH_PX);
        assert_eq!(Playlist::sidebar_width(719), ICON_RAIL_WIDTH_PX);
        assert!(Playlist::is_collapsed(700));
        assert!(Playlist::is_collapsed(719));
    }

    #[test]
    fn bl2861_sidebar_full_width_at_720_and_above() {
        assert_eq!(Playlist::sidebar_width(720), SIDEBAR_WIDTH_PX);
        assert_eq!(Playlist::sidebar_width(1200), SIDEBAR_WIDTH_PX);
        assert!(!Playlist::is_collapsed(720));
        assert!(!Playlist::is_collapsed(1200));
    }

    #[test]
    fn bl2861_format_duration_minutes_seconds() {
        assert_eq!(Playlist::format_duration(0), "0:00");
        assert_eq!(Playlist::format_duration(65), "1:05");
        assert_eq!(Playlist::format_duration(3599), "59:59");
    }

    #[test]
    fn bl2861_format_duration_hours() {
        assert_eq!(Playlist::format_duration(3600), "1:00:00");
        assert_eq!(Playlist::format_duration(3661), "1:01:01");
        assert_eq!(Playlist::format_duration(7200), "2:00:00");
    }

    #[test]
    fn bl2861_context_action_labels() {
        assert_eq!(ContextAction::Remove.label(), "Remove");
        assert_eq!(ContextAction::MoveToTop.label(), "Move to Top");
        assert_eq!(ContextAction::ShowInFiles.label(), "Show in Files");
    }

    #[test]
    fn bl2861_constants_match_spec() {
        assert_eq!(SIDEBAR_WIDTH_PX, 280);
        assert_eq!(ICON_RAIL_WIDTH_PX, 48);
        assert_eq!(COLLAPSE_THRESHOLD_PX, 720);
        assert_eq!(THUMBNAIL_W_PX, 64);
        assert_eq!(THUMBNAIL_H_PX, 36);
        assert_eq!(ACTIVE_BORDER_PX, 3);
        assert_eq!(DROP_INDICATOR_PX, 4);
    }

    #[test]
    fn bl2861_reorder_invalid_indices_returns_false() {
        let mut pl = Playlist {
            items: make_items(5),
            active_index: None,
        };
        assert!(!pl.reorder(5, 0), "out-of-bounds from must fail");
        assert!(!pl.reorder(0, 6), "out-of-bounds to must fail");
        assert!(!pl.reorder(2, 2), "same index must fail");
        assert_eq!(pl.len(), 5, "no items changed on failed reorder");
    }

    #[test]
    fn bl2861_push_and_len() {
        let mut pl = Playlist::new();
        assert!(pl.is_empty());
        for item in make_items(20) {
            pl.push(item);
        }
        assert_eq!(pl.len(), 20);
        assert!(!pl.is_empty());
    }
}
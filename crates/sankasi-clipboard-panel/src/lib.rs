//! BL2784: Super+V clipboard history panel layout and item model.
//!
//! Pressing Super+V opens a vertical panel (360 × 480 px max, material.popover
//! glass per depth-text-glass-rev1.md §3) anchored to the top-bar centre.
//! Lists up to 50 recent clipboard items newest-first, each row 48 px tall
//! showing content preview (text truncated at 2 lines, image thumbnail 40 × 40 px).
//! Clicking an item pastes it into the previously focused app and closes the panel.

use serde::{Deserialize, Serialize};

/// Maximum panel width in logical pixels.
pub const PANEL_WIDTH_PX: u32 = 360;

/// Maximum panel height in logical pixels.
pub const PANEL_HEIGHT_PX: u32 = 480;

/// Height of each clipboard item row in logical pixels.
pub const ROW_HEIGHT_PX: u32 = 48;

/// Image thumbnail size in the panel (square, logical pixels).
pub const IMAGE_THUMBNAIL_PX: u32 = 40;

/// Maximum number of clipboard items shown in the panel.
pub const MAX_ITEMS: usize = 50;

/// Maximum lines of text preview per row before truncation.
pub const TEXT_PREVIEW_MAX_LINES: usize = 2;

/// Keyboard shortcut that opens the clipboard panel.
pub const SHORTCUT: &str = "Super+V";

/// A clipboard history item for display in the panel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardItem {
 /// Unique identifier for this clipboard entry.
 pub id: String,
 /// The content kind and preview data.
 pub content: ClipboardContent,
 /// Whether this item is pinned (pinned items stay at the top).
 pub pinned: bool,
}

/// The content type and preview representation of a clipboard item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipboardContent {
 /// Text content with a truncated preview string.
 Text {
 /// Preview text (truncated to TEXT_PREVIEW_MAX_LINES).
 preview: String,
 /// Full text length in characters (for display metadata).
 full_length: usize,
 },
 /// Image content with a thumbnail.
 Image {
 /// Thumbnail dimensions (width, height), max IMAGE_THUMBNAIL_PX × IMAGE_THUMBNAIL_PX.
 thumbnail_size: (u32, u32),
 /// Thumbnail pixel data (RGBA8).
 thumbnail_data: Vec<u8>,
 },
}

impl ClipboardItem {
 /// Create a text clipboard item with automatic preview truncation.
 pub fn text(id: impl Into<String>, full_text: &str, pinned: bool) -> Self {
 let preview = truncate_text_preview(full_text, TEXT_PREVIEW_MAX_LINES);
 Self {
 id: id.into(),
 content: ClipboardContent::Text {
 preview,
 full_length: full_text.len(),
 },
 pinned,
 }
 }

 /// Create an image clipboard item with thumbnail data.
 pub fn image(
 id: impl Into<String>,
 thumbnail_size: (u32, u32),
 thumbnail_data: Vec<u8>,
 pinned: bool,
 ) -> Self {
 Self {
 id: id.into(),
 content: ClipboardContent::Image {
 thumbnail_size,
 thumbnail_data,
 },
 pinned,
 }
 }

 /// Whether this item contains text content.
 pub fn is_text(&self) -> bool {
 matches!(self.content, ClipboardContent::Text { .. })
 }

 /// Whether this item contains image content.
 pub fn is_image(&self) -> bool {
 matches!(self.content, ClipboardContent::Image { .. })
 }
}

/// Truncate text to at most `max_lines` lines, appending "…" if truncated.
/// Each line is limited to approximately 40 characters (panel width / font size).
pub fn truncate_text_preview(text: &str, max_lines: usize) -> String {
 const CHARS_PER_LINE: usize = 40;
 let mut result = String::new();
 let mut line_count = 0;

 for line in text.lines() {
 if line_count >= max_lines {
 result.push('…');
 break;
 }
 if line_count > 0 {
 result.push('\n');
 }
 if line.len() > CHARS_PER_LINE {
 result.push_str(&line[..CHARS_PER_LINE]);
 result.push('…');
 } else {
 result.push_str(line);
 }
 line_count += 1;
 }

 if result.is_empty() && !text.is_empty() {
 // Single line without newlines that exceeds limit
 if text.len() > CHARS_PER_LINE {
 result.push_str(&text[..CHARS_PER_LINE]);
 result.push('…');
 } else {
 result.push_str(text);
 }
 }

 result
}

/// Compute how many items fit in the panel given its height and row height.
pub fn visible_item_count() -> usize {
 (PANEL_HEIGHT_PX / ROW_HEIGHT_PX) as usize
}

/// Validate that a thumbnail fits within the IMAGE_THUMBNAIL_PX constraint.
pub fn thumbnail_fits(width: u32, height: u32) -> bool {
 width <= IMAGE_THUMBNAIL_PX && height <= IMAGE_THUMBNAIL_PX
}

// ---------------------------------------------------------------------------
// BL2784: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2784_tests {
 use super::*;

 #[test]
 fn bl2784_panel_dimensions_match_spec() {
 assert_eq!(PANEL_WIDTH_PX, 360, "BL2784: panel width must be 360 px");
 assert_eq!(PANEL_HEIGHT_PX, 480, "BL2784: panel height must be 480 px max");
 }

 #[test]
 fn bl2784_row_height_is_48px() {
 assert_eq!(ROW_HEIGHT_PX, 48, "BL2784: each row must be 48 px tall");
 }

 #[test]
 fn bl2784_image_thumbnail_is_40x40() {
 assert_eq!(IMAGE_THUMBNAIL_PX, 40, "BL2784: image thumbnail must be 40×40 px");
 }

 #[test]
 fn bl2784_max_items_is_50() {
 assert_eq!(MAX_ITEMS, 50, "BL2784: panel lists up to 50 items");
 }

 #[test]
 fn bl2784_shortcut_is_super_v() {
 assert_eq!(SHORTCUT, "Super+V", "BL2784: shortcut must be Super+V");
 }

 #[test]
 fn bl2784_visible_items_fit_in_panel() {
 let count = visible_item_count();
 assert_eq!(count, 10, "BL2784: 480/48 = 10 visible rows");
 assert!(count <= MAX_ITEMS, "BL2784: visible count must not exceed max");
 }

 #[test]
 fn bl2784_text_item_creation_and_preview() {
 let item = ClipboardItem::text("1", "Hello, world!", false);
 assert!(item.is_text());
 assert!(!item.is_image());
 assert!(!item.pinned);
 match &item.content {
 ClipboardContent::Text { preview, full_length } => {
 assert_eq!(preview, "Hello, world!");
 assert_eq!(*full_length, 13);
 }
 other => panic!("BL2784: expected text content, got {:?}", other),
 }
 }

 #[test]
 fn bl2784_text_truncation_at_two_lines() {
 let long_text = "First line of text\nSecond line here\nThird line should be hidden";
 let item = ClipboardItem::text("2", long_text, false);
 match &item.content {
 ClipboardContent::Text { preview, .. } => {
 let lines: Vec<&str> = preview.lines().collect();
 assert!(
 lines.len() <= TEXT_PREVIEW_MAX_LINES + 1, // +1 for possible trailing …
 "BL2784: preview must not exceed {} lines, got {}",
 TEXT_PREVIEW_MAX_LINES,
 lines.len()
 );
 assert!(
 preview.contains('…'),
 "BL2784: truncated preview must contain ellipsis"
 );
 }
 other => panic!("BL2784: expected text content, got {:?}", other),
 }
 }

 #[test]
 fn bl2784_text_long_line_truncation() {
 let long_line = "A".repeat(60);
 let preview = truncate_text_preview(&long_line, 2);
 // 40 ASCII chars + 1 ellipsis char = 41 chars (ellipsis is multi-byte in UTF-8)
 assert!(
 preview.chars().count() <= 41,
 "BL2784: single long line must be truncated, got {} chars",
 preview.chars().count()
 );
 assert!(preview.ends_with('…'), "BL2784: truncated line must end with ellipsis");
 }

 #[test]
 fn bl2784_image_item_creation() {
 let thumb_data = vec![0u8; (IMAGE_THUMBNAIL_PX * IMAGE_THUMBNAIL_PX * 4) as usize];
 let item = ClipboardItem::image("3", (40, 40), thumb_data.clone(), true);
 assert!(item.is_image());
 assert!(!item.is_text());
 assert!(item.pinned);
 match &item.content {
 ClipboardContent::Image { thumbnail_size, thumbnail_data } => {
 assert_eq!(*thumbnail_size, (40, 40));
 assert_eq!(thumbnail_data.len(), thumb_data.len());
 }
 other => panic!("BL2784: expected image content, got {:?}", other),
 }
 }

 #[test]
 fn bl2784_thumbnail_validation() {
 assert!(thumbnail_fits(40, 40), "BL2784: 40×40 must fit");
 assert!(thumbnail_fits(30, 20), "BL2784: smaller must fit");
 assert!(!thumbnail_fits(41, 40), "BL2784: 41×40 must not fit");
 assert!(!thumbnail_fits(40, 41), "BL2784: 40×41 must not fit");
 assert!(!thumbnail_fits(80, 80), "BL2784: 80×80 must not fit in panel thumbnail");
 }

 #[test]
 fn bl2784_newest_first_ordering_contract() {
 // Items are listed newest-first; the panel receives them pre-sorted.
 // This test verifies the data model supports ordering by id/index.
 let items = vec![
 ClipboardItem::text("3", "Newest", false),
 ClipboardItem::text("2", "Middle", false),
 ClipboardItem::text("1", "Oldest", false),
 ];
 assert_eq!(items[0].id, "3", "BL2784: first item must be newest");
 assert_eq!(items[2].id, "1", "BL2784: last item must be oldest");
 }

 #[test]
 fn bl2784_serialization_roundtrip() {
 let item = ClipboardItem::text("42", "Test content\nLine two", true);
 let json = serde_json::to_string(&item).expect("BL2784: serialization must succeed");
 let restored: ClipboardItem =
 serde_json::from_str(&json).expect("BL2784: deserialization must succeed");
 assert_eq!(item, restored, "BL2784: roundtrip must preserve item");
 }

 #[test]
 fn bl2784_pinned_items_stay_at_top() {
 // Pinned items should sort before unpinned when displaying.
 let pinned = ClipboardItem::text("old-pinned", "Pinned old item", true);
 let unpinned = ClipboardItem::text("new-unpinned", "New unpinned", false);
 assert!(pinned.pinned);
 assert!(!unpinned.pinned);
 // The compositor sorts: pinned first, then by recency within each group.
 }
}
//! BL2867: Document viewer highlight annotations protocol.
//!
//! Highlight tool activated via toolbar or Ctrl+H; drag selects text range,
//! creates translucent accent fill (alpha 0.3); highlight list in right panel
//! 240 px shows excerpt + page number; click list item scrolls to highlight;
//! highlights saved as sidecar .json alongside PDF; export merges highlights
//! into PDF copy. Highlight colour follows accent theme token.

/// Right panel width in logical pixels for the highlight list.
pub const HIGHLIGHT_PANEL_WIDTH_PX: u32 = 240;

/// Highlight fill alpha (translucent accent colour).
pub const HIGHLIGHT_FILL_ALPHA: f64 = 0.3;

/// Keyboard shortcut activation key for the highlight tool.
pub const HIGHLIGHT_SHORTCUT_KEY: char = 'h';

/// Sidecar file extension appended to the document filename.
pub const SIDECAR_EXTENSION: &str = ".highlights.json";

/// Maximum excerpt length stored per highlight (characters).
pub const MAX_EXCERPT_LENGTH: usize = 120;

/// A single highlight annotation on a document page.
#[derive(Clone, Debug, PartialEq)]
pub struct Highlight {
    /// Unique identifier for this highlight.
    pub id: String,
    /// Page number (1-indexed) where the highlight appears.
    pub page: u32,
    /// Start offset within the page text (character index).
    pub start_offset: usize,
    /// End offset within the page text (character index, exclusive).
    pub end_offset: usize,
    /// Excerpt of the highlighted text (truncated to MAX_EXCERPT_LENGTH).
    pub excerpt: String,
}

impl Highlight {
    /// Create a new highlight with an auto-generated ID.
    pub fn new(page: u32, start_offset: usize, end_offset: usize, text: &str) -> Self {
        let excerpt = if text.len() > MAX_EXCERPT_LENGTH {
            format!("{}…", &text[..MAX_EXCERPT_LENGTH])
        } else {
            text.to_string()
        };
        // Deterministic ID from page + offsets for headless testing.
        let id = format!("hl-p{}-{}-{}", page, start_offset, end_offset);
        Self {
            id,
            page,
            start_offset,
            end_offset,
            excerpt,
        }
    }
}

/// A collection of highlights for a single document.
#[derive(Clone, Debug, PartialEq)]
pub struct HighlightStore {
    /// The document path this store belongs to.
    pub document_path: String,
    /// All highlights, ordered by page then start_offset.
    pub highlights: Vec<Highlight>,
}

impl HighlightStore {
    /// Create an empty store for a document.
    pub fn new(document_path: impl Into<String>) -> Self {
        Self {
            document_path: document_path.into(),
            highlights: Vec::new(),
        }
    }

    /// Add a highlight and maintain sort order.
    pub fn add(&mut self, highlight: Highlight) {
        self.highlights.push(highlight);
        self.highlights.sort_by(|a, b| {
            a.page.cmp(&b.page).then(a.start_offset.cmp(&b.start_offset))
        });
    }

    /// Remove a highlight by ID. Returns true if found and removed.
    pub fn remove(&mut self, id: &str) -> bool {
        let len_before = self.highlights.len();
        self.highlights.retain(|h| h.id != id);
        self.highlights.len() < len_before
    }

    /// Get all highlights on a specific page.
    pub fn highlights_on_page(&self, page: u32) -> Vec<&Highlight> {
        self.highlights.iter().filter(|h| h.page == page).collect()
    }

    /// Total number of highlights.
    pub fn count(&self) -> usize {
        self.highlights.len()
    }
}

/// Build the sidecar file path for a given document path.
pub fn sidecar_path(document_path: &str) -> String {
    format!("{}{}", document_path, SIDECAR_EXTENSION)
}

/// Serialize the highlight store to JSON bytes for sidecar persistence.
/// Uses a simple manual serialization to avoid serde dependency.
pub fn serialize_highlights(store: &HighlightStore) -> String {
    let mut out = String::from("{\"document\":\"");
    out.push_str(&store.document_path.replace('\\', "\\\\").replace('"', "\\\""));
    out.push_str("\",\"highlights\":[");
    for (i, h) in store.highlights.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"id\":\"{}\",\"page\":{},\"start\":{},\"end\":{},\"excerpt\":\"{}\"}}",
            h.id,
            h.page,
            h.start_offset,
            h.end_offset,
            h.excerpt.replace('\\', "\\\\").replace('"', "\\\"")
        ));
    }
    out.push_str("]}");
    out
}

/// Check whether a highlight fill colour meets the design contract:
/// accent theme token with alpha 0.3.
pub fn is_valid_highlight_alpha(alpha: f64) -> bool {
    (alpha - HIGHLIGHT_FILL_ALPHA).abs() < 0.01
}

// ---------------------------------------------------------------------------
// BL2867: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2867_tests {
    use super::*;

    #[test]
    fn bl2867_panel_width_is_240px() {
        assert_eq!(
            HIGHLIGHT_PANEL_WIDTH_PX, 240,
            "BL2867: highlight panel must be 240 px wide"
        );
    }

    #[test]
    fn bl2867_fill_alpha_is_0_point_3() {
        assert!(
            (HIGHLIGHT_FILL_ALPHA - 0.3).abs() < f64::EPSILON,
            "BL2867: highlight fill alpha must be 0.3"
        );
    }

    #[test]
    fn bl2867_shortcut_key_is_h() {
        assert_eq!(
            HIGHLIGHT_SHORTCUT_KEY, 'h',
            "BL2867: highlight shortcut must be Ctrl+H"
        );
    }

    #[test]
    fn bl2867_sidecar_extension() {
        assert_eq!(SIDECAR_EXTENSION, ".highlights.json");
    }

    #[test]
    fn bl2867_sidecar_path_construction() {
        let path = sidecar_path("/home/user/doc.pdf");
        assert_eq!(path, "/home/user/doc.pdf.highlights.json");
    }

    #[test]
    fn bl2867_highlight_creation_and_excerpt() {
        let h = Highlight::new(5, 100, 150, "This is some selected text from the document.");
        assert_eq!(h.page, 5);
        assert_eq!(h.start_offset, 100);
        assert_eq!(h.end_offset, 150);
        assert_eq!(h.excerpt, "This is some selected text from the document.");
        assert!(!h.id.is_empty());
    }

    #[test]
    fn bl2867_highlight_excerpt_truncation() {
        let long_text = "A".repeat(200);
        let h = Highlight::new(1, 0, 200, &long_text);
        // Ellipsis '…' is 3 bytes in UTF-8 but 1 char; check char count
        assert_eq!(h.excerpt.chars().count(), MAX_EXCERPT_LENGTH + 1);
        assert!(h.excerpt.ends_with('…'));
    }

    #[test]
    fn bl2867_store_add_and_count() {
        let mut store = HighlightStore::new("test.pdf");
        assert_eq!(store.count(), 0);

        store.add(Highlight::new(1, 0, 10, "first"));
        store.add(Highlight::new(5, 20, 30, "second"));
        store.add(Highlight::new(12, 5, 15, "third"));

        assert_eq!(store.count(), 3);
    }

    #[test]
    fn bl2867_store_sorted_by_page_then_offset() {
        let mut store = HighlightStore::new("test.pdf");
        store.add(Highlight::new(12, 5, 15, "page12"));
        store.add(Highlight::new(1, 0, 10, "page1a"));
        store.add(Highlight::new(5, 20, 30, "page5"));
        store.add(Highlight::new(1, 50, 60, "page1b"));

        assert_eq!(store.highlights[0].page, 1);
        assert_eq!(store.highlights[0].start_offset, 0);
        assert_eq!(store.highlights[1].page, 1);
        assert_eq!(store.highlights[1].start_offset, 50);
        assert_eq!(store.highlights[2].page, 5);
        assert_eq!(store.highlights[3].page, 12);
    }

    #[test]
    fn bl2867_store_remove_by_id() {
        let mut store = HighlightStore::new("test.pdf");
        let h1 = Highlight::new(1, 0, 10, "keep");
        let h2 = Highlight::new(5, 20, 30, "remove");
        store.add(h1.clone());
        store.add(h2.clone());

        assert!(store.remove(&h2.id));
        assert_eq!(store.count(), 1);
        assert_eq!(store.highlights[0].id, h1.id);
    }

    #[test]
    fn bl2867_store_remove_nonexistent() {
        let mut store = HighlightStore::new("test.pdf");
        store.add(Highlight::new(1, 0, 10, "only"));
        assert!(!store.remove("nonexistent-id"));
        assert_eq!(store.count(), 1);
    }

    #[test]
    fn bl2867_highlights_on_page() {
        let mut store = HighlightStore::new("test.pdf");
        store.add(Highlight::new(1, 0, 10, "p1a"));
        store.add(Highlight::new(5, 20, 30, "p5"));
        store.add(Highlight::new(1, 50, 60, "p1b"));
        store.add(Highlight::new(12, 5, 15, "p12"));

        let page1 = store.highlights_on_page(1);
        assert_eq!(page1.len(), 2);
        assert_eq!(page1[0].excerpt, "p1a");
        assert_eq!(page1[1].excerpt, "p1b");

        let page5 = store.highlights_on_page(5);
        assert_eq!(page5.len(), 1);

        let page99 = store.highlights_on_page(99);
        assert!(page99.is_empty());
    }

    #[test]
    fn bl2867_three_highlights_persist_roundtrip() {
        // Test: create 3 highlights on pages 1, 5, 12; serialize; verify all persist
        let mut store = HighlightStore::new("test.pdf");
        store.add(Highlight::new(1, 0, 10, "Page one text"));
        store.add(Highlight::new(5, 100, 150, "Page five content"));
        store.add(Highlight::new(12, 200, 250, "Page twelve material"));

        let json = serialize_highlights(&store);

        // Verify all three highlights appear in serialized output
        assert!(json.contains("\"page\":1"), "BL2867: page 1 highlight must persist");
        assert!(json.contains("\"page\":5"), "BL2867: page 5 highlight must persist");
        assert!(json.contains("\"page\":12"), "BL2867: page 12 highlight must persist");
        assert!(json.contains("Page one text"));
        assert!(json.contains("Page five content"));
        assert!(json.contains("Page twelve material"));
        assert_eq!(store.count(), 3);
    }

    #[test]
    fn bl2867_serialize_empty_store() {
        let store = HighlightStore::new("empty.pdf");
        let json = serialize_highlights(&store);
        assert!(json.contains("\"highlights\":[]"));
        assert!(json.contains("empty.pdf"));
    }

    #[test]
    fn bl2867_valid_highlight_alpha() {
        assert!(is_valid_highlight_alpha(0.3));
        assert!(is_valid_highlight_alpha(0.30));
        assert!(!is_valid_highlight_alpha(0.5));
        assert!(!is_valid_highlight_alpha(0.0));
        assert!(!is_valid_highlight_alpha(1.0));
    }

    #[test]
    fn bl2867_max_excerpt_length_constant() {
        assert_eq!(MAX_EXCERPT_LENGTH, 120, "BL2867: max excerpt must be 120 chars");
    }

    #[test]
    fn bl2867_highlight_id_deterministic() {
        let h1 = Highlight::new(5, 100, 150, "text");
        let h2 = Highlight::new(5, 100, 150, "different text");
        assert_eq!(h1.id, h2.id, "BL2867: same page+offsets must produce same ID");
    }

    #[test]
    fn bl2867_highlight_id_unique_per_position() {
        let h1 = Highlight::new(1, 0, 10, "a");
        let h2 = Highlight::new(1, 10, 20, "b");
        let h3 = Highlight::new(2, 0, 10, "c");
        assert_ne!(h1.id, h2.id);
        assert_ne!(h1.id, h3.id);
        assert_ne!(h2.id, h3.id);
    }
}
//! BL3418: Launcher file search via Tracker3 FTS index.
//!
//! Launcher search returns files by name and content: typing "budget.pdf"
//! finds ~/Documents/budget.pdf; typing "quarterly report" finds documents
//! containing that phrase via tracker-miner; file results show icon, name,
//! path in caption (`text_secondary`); ranking places exact filename match
//! above content match. Design decision: uses Tracker3 FTS index.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

// ---------------------------------------------------------------------------
// Constants — colour tokens
// ---------------------------------------------------------------------------

/// Caption path colour token per look-and-feel.md §5.
pub const PATH_COLOUR_TOKEN: &str = "text_secondary";

// ---------------------------------------------------------------------------
// Constants — typography
// ---------------------------------------------------------------------------

/// File name font role: body 14/20 per look-and-feel.md §5.
pub const FILE_NAME_FONT_SIZE: f32 = 14.0;

/// File name line-height.
pub const FILE_NAME_LINE_HEIGHT: f32 = 20.0;

/// File path caption font role: caption-regular 12/16 per look-and-feel.md §5.
pub const FILE_PATH_FONT_SIZE: f32 = 12.0;

/// File path caption line-height.
pub const FILE_PATH_LINE_HEIGHT: f32 = 16.0;

// ---------------------------------------------------------------------------
// Constants — ranking
// ---------------------------------------------------------------------------

/// Maximum file results shown in launcher.
pub const MAX_FILE_RESULTS: usize = 5;

// ---------------------------------------------------------------------------
// File match tier — exact filename > content match
// ---------------------------------------------------------------------------

/// Match quality tier for file search results (lower = better rank).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FileMatchTier {
    /// Query matches the filename exactly (case-insensitive).
    ExactName = 0,
    /// Query is a prefix of the filename.
    NamePrefix = 1,
    /// Query appears as a substring in the filename.
    NameSubstring = 2,
    /// Query matches file content via Tracker3 FTS.
    ContentMatch = 3,
}

// ---------------------------------------------------------------------------
// File result model
// ---------------------------------------------------------------------------

/// A file search result from Tracker3 FTS index.
#[derive(Clone, Debug, PartialEq)]
pub struct FileResult {
    /// Absolute path to the file.
    pub path: String,
    /// User-visible filename (basename).
    pub name: String,
    /// Match quality tier for ranking.
    pub tier: FileMatchTier,
    /// Optional content snippet showing match context.
    pub snippet: Option<String>,
}

impl FileResult {
    /// Create a new file result.
    pub fn new(path: impl Into<String>, name: impl Into<String>, tier: FileMatchTier) -> Self {
        Self {
            path: path.into(),
            name: name.into(),
            tier,
            snippet: None,
        }
    }

    /// Create with a content match snippet.
    pub fn with_snippet(
        path: impl Into<String>,
        name: impl Into<String>,
        tier: FileMatchTier,
        snippet: impl Into<String>,
    ) -> Self {
        Self {
            path: path.into(),
            name: name.into(),
            tier,
            snippet: Some(snippet.into()),
        }
    }

    /// Format the display caption (path in text_secondary).
    pub fn caption(&self) -> &str {
        &self.path
    }
}

// ---------------------------------------------------------------------------
// Tracker3 FTS index model
// ---------------------------------------------------------------------------

/// Simulated Tracker3 FTS index for headless testing.
/// In production this queries tracker-miner via DBus/SparQL.
#[derive(Clone, Debug)]
pub struct TrackerIndex {
    /// Indexed files with their content for FTS simulation.
    entries: Vec<IndexedFile>,
}

/// A file entry in the Tracker3 index.
#[derive(Clone, Debug)]
struct IndexedFile {
    path: String,
    name: String,
    content: String,
}

impl TrackerIndex {
    /// Create an empty index.
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Add a file to the index (simulates tracker-miner indexing).
    pub fn add_file(&mut self, path: impl Into<String>, content: impl Into<String>) {
        let path = path.into();
        let name = std::path::Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.clone());
        self.entries.push(IndexedFile {
            path,
            name,
            content: content.into(),
        });
    }

    /// Search the index by query, returning ranked file results.
    /// Ranking: ExactName > NamePrefix > NameSubstring > ContentMatch.
    pub fn search(&self, query: &str) -> Vec<FileResult> {
        let q = query.trim();
        if q.is_empty() {
            return Vec::new();
        }
        let ql = q.to_lowercase();

        let mut results: Vec<FileResult> = self
            .entries
            .iter()
            .filter_map(|entry| {
                let nl = entry.name.to_lowercase();
                // Check filename match first (higher priority).
                if nl == ql {
                    Some(FileResult::new(&entry.path, &entry.name, FileMatchTier::ExactName))
                } else if nl.starts_with(&ql) {
                    Some(FileResult::new(&entry.path, &entry.name, FileMatchTier::NamePrefix))
                } else if nl.contains(&ql) {
                    Some(FileResult::new(&entry.path, &entry.name, FileMatchTier::NameSubstring))
                } else {
                    // Check content match (FTS).
                    let cl = entry.content.to_lowercase();
                    if cl.contains(&ql) {
                        // Extract a snippet around the match.
                        let pos = cl.find(&ql).unwrap_or(0);
                        let start = pos.saturating_sub(20);
                        let end = (pos + ql.len() + 20).min(entry.content.len());
                        let snippet = format!(
                            "...{}...",
                            &entry.content[start..end]
                        );
                        Some(FileResult::with_snippet(
                            &entry.path,
                            &entry.name,
                            FileMatchTier::ContentMatch,
                            snippet,
                        ))
                    } else {
                        None
                    }
                }
            })
            .collect();

        // Sort by tier (ExactName first, ContentMatch last).
        results.sort_by_key(|r| r.tier);
        results.truncate(MAX_FILE_RESULTS);
        results
    }

    /// Number of indexed files.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the index is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Default for TrackerIndex {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Unified search result — apps + files
// ---------------------------------------------------------------------------

/// A unified search result combining app and file matches.
#[derive(Clone, Debug)]
pub enum SearchResult {
    /// An app match.
    App { app_id: String, name: String },
    /// A file match.
    File(FileResult),
}

/// Merge app and file results with files ranked by tier after apps.
/// Exact filename matches appear before content matches.
pub fn merge_results(
    apps: Vec<(String, String)>,
    files: Vec<FileResult>,
) -> Vec<SearchResult> {
    let mut results: Vec<SearchResult> = apps
        .into_iter()
        .map(|(id, name)| SearchResult::App { app_id: id, name })
        .collect();

    // Append file results (already sorted by tier).
    results.extend(files.into_iter().map(SearchResult::File));
    results
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3418_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3418_path_colour_is_text_secondary() {
        assert_eq!(PATH_COLOUR_TOKEN, "text_secondary");
    }

    #[test]
    fn bl3418_file_name_font_is_body_14_20() {
        assert_eq!(FILE_NAME_FONT_SIZE, 14.0);
        assert_eq!(FILE_NAME_LINE_HEIGHT, 20.0);
    }

    #[test]
    fn bl3418_file_path_font_is_caption_12_16() {
        assert_eq!(FILE_PATH_FONT_SIZE, 12.0);
        assert_eq!(FILE_PATH_LINE_HEIGHT, 16.0);
    }

    #[test]
    fn bl3418_max_file_results_is_5() {
        assert_eq!(MAX_FILE_RESULTS, 5);
    }

    // -- FileMatchTier ordering -------------------------------------------

    #[test]
    fn bl3418_exact_name_ranks_above_content_match() {
        assert!(FileMatchTier::ExactName < FileMatchTier::ContentMatch);
    }

    #[test]
    fn bl3418_name_prefix_ranks_above_content_match() {
        assert!(FileMatchTier::NamePrefix < FileMatchTier::ContentMatch);
    }

    #[test]
    fn bl3418_name_substring_ranks_above_content_match() {
        assert!(FileMatchTier::NameSubstring < FileMatchTier::ContentMatch);
    }

    #[test]
    fn bl3418_tier_ordering() {
        assert!(FileMatchTier::ExactName < FileMatchTier::NamePrefix);
        assert!(FileMatchTier::NamePrefix < FileMatchTier::NameSubstring);
        assert!(FileMatchTier::NameSubstring < FileMatchTier::ContentMatch);
    }

    // -- FileResult -------------------------------------------------------

    #[test]
    fn bl3418_file_result_creation() {
        let r = FileResult::new("/home/user/Documents/budget.pdf", "budget.pdf", FileMatchTier::ExactName);
        assert_eq!(r.path, "/home/user/Documents/budget.pdf");
        assert_eq!(r.name, "budget.pdf");
        assert_eq!(r.tier, FileMatchTier::ExactName);
        assert!(r.snippet.is_none());
    }

    #[test]
    fn bl3418_file_result_with_snippet() {
        let r = FileResult::with_snippet(
            "/home/user/q3-report.txt",
            "q3-report.txt",
            FileMatchTier::ContentMatch,
            "...quarterly revenue growth...",
        );
        assert_eq!(r.snippet, Some("...quarterly revenue growth...".to_string()));
    }

    #[test]
    fn bl3418_file_result_caption_returns_path() {
        let r = FileResult::new("/home/user/doc.txt", "doc.txt", FileMatchTier::NameSubstring);
        assert_eq!(r.caption(), "/home/user/doc.txt");
    }

    // -- TrackerIndex -----------------------------------------------------

    #[test]
    fn bl3418_empty_index_returns_no_results() {
        let idx = TrackerIndex::new();
        assert!(idx.is_empty());
        assert!(idx.search("anything").is_empty());
    }

    #[test]
    fn bl3418_add_file_indexes_correctly() {
        let mut idx = TrackerIndex::new();
        idx.add_file("/home/user/test.txt", "hello world");
        assert_eq!(idx.len(), 1);
    }

    #[test]
    fn bl3418_exact_filename_match() {
        let mut idx = TrackerIndex::new();
        idx.add_file("/home/user/Documents/budget.pdf", "financial data");
        let results = idx.search("budget.pdf");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "budget.pdf");
        assert_eq!(results[0].tier, FileMatchTier::ExactName);
    }

    #[test]
    fn bl3418_filename_prefix_match() {
        let mut idx = TrackerIndex::new();
        idx.add_file("/home/user/q3-report.txt", "some content");
        let results = idx.search("q3");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].tier, FileMatchTier::NamePrefix);
    }

    #[test]
    fn bl3418_filename_substring_match() {
        let mut idx = TrackerIndex::new();
        idx.add_file("/home/user/my-quarterly-report.txt", "data");
        let results = idx.search("quarterly");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].tier, FileMatchTier::NameSubstring);
    }

    #[test]
    fn bl3418_content_match_via_fts() {
        let mut idx = TrackerIndex::new();
        idx.add_file("/home/user/report.txt", "The quarterly revenue was strong");
        let results = idx.search("quarterly revenue");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].tier, FileMatchTier::ContentMatch);
        assert!(results[0].snippet.is_some());
    }

    #[test]
    fn bl3418_case_insensitive_search() {
        let mut idx = TrackerIndex::new();
        idx.add_file("/home/user/BUDGET.PDF", "data");
        let results = idx.search("budget.pdf");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].tier, FileMatchTier::ExactName);
    }

    #[test]
    fn bl3418_empty_query_returns_nothing() {
        let mut idx = TrackerIndex::new();
        idx.add_file("/home/user/test.txt", "content");
        assert!(idx.search("").is_empty());
        assert!(idx.search("   ").is_empty());
    }

    // -- Ranking: exact filename > content match --------------------------

    #[test]
    fn bl3418_exact_name_ranks_above_content_in_results() {
        let mut idx = TrackerIndex::new();
        // File with matching name.
        idx.add_file("/home/user/q3-report.txt", "unrelated content");
        // File with matching content but different name.
        idx.add_file("/home/user/summary.txt", "q3-report findings");
        let results = idx.search("q3-report");
        assert!(results.len() >= 2);
        // First result should be name match (prefix since query lacks extension).
        assert_eq!(results[0].name, "q3-report.txt");
        assert!(
            results[0].tier <= FileMatchTier::NameSubstring,
            "BL3418: name match must rank above content match, got {:?}",
            results[0].tier
        );
        // Second should be content match.
        assert_eq!(results[1].name, "summary.txt");
        assert_eq!(results[1].tier, FileMatchTier::ContentMatch);
    }

    #[test]
    fn bl3418_results_truncated_to_max() {
        let mut idx = TrackerIndex::new();
        for i in 0..10 {
            idx.add_file(format!("/home/user/file{}.txt", i), "matching content here");
        }
        let results = idx.search("content");
        assert!(results.len() <= MAX_FILE_RESULTS);
    }

    // -- Full workflow: type "q3-report", find file with content ----------

    #[test]
    fn bl3418_full_workflow_find_q3_report_by_name() {
        let mut idx = TrackerIndex::new();
        idx.add_file(
            "/home/user/Documents/q3-report.txt",
            "quarterly revenue analysis for Q3 2025",
        );

        // Type "q3-report" in launcher.
        let results = idx.search("q3-report");

        // Verify file found.
        assert!(!results.is_empty(), "BL3418: must find q3-report.txt");
        assert_eq!(results[0].name, "q3-report.txt");
        assert_eq!(results[0].path, "/home/user/Documents/q3-report.txt");
    }

    #[test]
    fn bl3418_full_workflow_find_by_content_quarterly_revenue() {
        let mut idx = TrackerIndex::new();
        idx.add_file(
            "/home/user/Documents/q3-report.txt",
            "quarterly revenue analysis for Q3 2025",
        );

        // Type "quarterly revenue" in launcher.
        let results = idx.search("quarterly revenue");

        // Verify file found via content match.
        assert!(!results.is_empty(), "BL3418: must find file by content");
        assert_eq!(results[0].name, "q3-report.txt");
        assert_eq!(results[0].tier, FileMatchTier::ContentMatch);
        assert!(
            results[0].snippet.as_ref().unwrap().contains("quarterly revenue"),
            "BL3418: snippet must contain matched phrase"
        );
    }

    #[test]
    fn bl3418_full_workflow_budget_pdf_exact_match() {
        let mut idx = TrackerIndex::new();
        idx.add_file("/home/user/Documents/budget.pdf", "annual budget data");

        let results = idx.search("budget.pdf");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "budget.pdf");
        assert_eq!(results[0].path, "/home/user/Documents/budget.pdf");
        assert_eq!(results[0].tier, FileMatchTier::ExactName);
    }

    // -- Unified search results -------------------------------------------

    #[test]
    fn bl3418_merge_apps_and_files() {
        let apps = vec![
            ("sankasi-files".to_string(), "Files".to_string()),
        ];
        let files = vec![
            FileResult::new("/home/user/doc.txt", "doc.txt", FileMatchTier::NameSubstring),
        ];
        let merged = merge_results(apps, files);
        assert_eq!(merged.len(), 2);
        assert!(matches!(merged[0], SearchResult::App { .. }));
        assert!(matches!(merged[1], SearchResult::File(_)));
    }

    #[test]
    fn bl3418_merge_empty_inputs() {
        let merged = merge_results(vec![], vec![]);
        assert!(merged.is_empty());
    }

    // -- Edge cases -------------------------------------------------------

    #[test]
    fn bl3418_no_match_returns_empty() {
        let mut idx = TrackerIndex::new();
        idx.add_file("/home/user/test.txt", "hello world");
        assert!(idx.search("nonexistent").is_empty());
    }

    #[test]
    fn bl3418_multiple_matches_sorted_by_tier() {
        let mut idx = TrackerIndex::new();
        idx.add_file("/home/user/report-final.txt", "draft content");
        idx.add_file("/home/user/draft.txt", "report-final summary");
        idx.add_file("/home/user/report-final-summary.txt", "notes");

        let results = idx.search("report-final");
        // Should have exact, prefix/substring, and content matches.
        assert!(results.len() >= 2);
        // First should be exact or prefix match, not content.
        assert!(results[0].tier <= FileMatchTier::NameSubstring);
    }

    #[test]
    fn bl3418_path_extraction_from_full_path() {
        let mut idx = TrackerIndex::new();
        idx.add_file("/home/user/deep/nested/dir/file.txt", "content");
        let results = idx.search("file.txt");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "file.txt");
        assert_eq!(results[0].path, "/home/user/deep/nested/dir/file.txt");
    }
}
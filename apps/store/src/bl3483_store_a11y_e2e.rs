//! BL3483: Store AT-SPI end-to-end accessibility tree for scripted harness.
//!
//! Store AT-SPI end-to-end: scripted python Atspi flow opens Store, searches
//! for "clock" via search entry role="search_box", navigates first result card
//! role="article", activates Install button role="push_button", and verifies
//! progress indicator appears with role="progress_bar"; search results list
//! uses role="listbox". Motion: search results update at instant (80 ms) per
//! look-and-feel.md §9.

use sankasi_toolkit::focus::Role;
use sankasi_toolkit::Rect;

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Search results update animation: instant token 80 ms per look-and-feel.md §9.
pub const SEARCH_RESULTS_UPDATE_MS: u64 = 80;

// ---------------------------------------------------------------------------
// Constants — geometry
// ---------------------------------------------------------------------------

/// Search box width in logical pixels.
pub const SEARCH_BOX_WIDTH: f32 = 280.0;

/// Search box height in logical pixels.
pub const SEARCH_BOX_HEIGHT: f32 = 36.0;

/// Result card height in logical pixels.
pub const RESULT_CARD_HEIGHT: f32 = 72.0;

/// Progress bar height in logical pixels.
pub const PROGRESS_BAR_HEIGHT: f32 = 8.0;

// ---------------------------------------------------------------------------
// AT-SPI node model for Store e2e
// ---------------------------------------------------------------------------

/// An AT-SPI accessible node in the Store tree.
#[derive(Clone, Debug, PartialEq)]
pub struct StoreA11yNode {
    /// Unique key identifying this node.
    pub key: String,
    /// Accessible name (aria-label / AT-SPI name).
    pub name: String,
    /// WAI-ARIA / AT-SPI role.
    pub role: Role,
    /// Bounding rectangle for hit-testing.
    pub rect: Rect,
    /// Whether this node is enabled / actionable.
    pub enabled: bool,
    /// Current value for sliders / progress bars (0.0–100.0).
    pub value: Option<f32>,
    /// Minimum value for ranged controls.
    pub value_min: Option<f32>,
    /// Maximum value for ranged controls.
    pub value_max: Option<f32>,
    /// Child nodes (for container roles like listbox, article).
    pub children: Vec<StoreA11yNode>,
}

impl StoreA11yNode {
    /// Create a leaf node with no children or value.
    pub fn leaf(key: impl Into<String>, name: impl Into<String>, role: Role, rect: Rect) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            role,
            rect,
            enabled: true,
            value: None,
            value_min: None,
            value_max: None,
            children: Vec::new(),
        }
    }

    /// Create a container node with children.
    pub fn container(
        key: impl Into<String>,
        name: impl Into<String>,
        role: Role,
        rect: Rect,
        children: Vec<StoreA11yNode>,
    ) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            role,
            rect,
            enabled: true,
            value: None,
            value_min: None,
            value_max: None,
            children,
        }
    }

    /// Create a progress bar node with current value.
    pub fn progress_bar(
        key: impl Into<String>,
        name: impl Into<String>,
        percent: f32,
        rect: Rect,
    ) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            role: Role::ProgressBar,
            rect,
            enabled: true,
            value: Some(percent),
            value_min: Some(0.0),
            value_max: Some(100.0),
            children: Vec::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Store search tree builder
// ---------------------------------------------------------------------------

/// Build the search box node for the Store header.
pub fn build_search_box(query: &str) -> StoreA11yNode {
    let name = if query.is_empty() {
        "Search apps".to_string()
    } else {
        format!("Search apps, {}", query)
    };
    StoreA11yNode::leaf(
        "store:search_box",
        name,
        Role::SearchBox,
        Rect {
            x: 16.0,
            y: 12.0,
            w: SEARCH_BOX_WIDTH,
            h: SEARCH_BOX_HEIGHT,
        },
    )
}

/// Build a single search result card as role="article" with an Install push_button child.
pub fn build_result_card(
    app_name: &str,
    summary: &str,
    index: usize,
    installing_percent: Option<f32>,
) -> StoreA11yNode {
    let y = 60.0 + (index as f32 * RESULT_CARD_HEIGHT);
    let card_key = format!("store:result:{}", index);
    let card_name = format!("{}, {}", app_name, summary);

    let mut children = Vec::new();

    // Install / Update button.
    let btn_label = if installing_percent.is_some() {
        "Installing"
    } else {
        "Install"
    };
    children.push(StoreA11yNode::leaf(
        format!("{}:install_btn", card_key),
        btn_label,
        Role::PushButton,
        Rect {
            x: 240.0,
            y: y + 20.0,
            w: 80.0,
            h: 32.0,
        },
    ));

    // Progress bar when installing.
    if let Some(pct) = installing_percent {
        children.push(StoreA11yNode::progress_bar(
            format!("{}:progress", card_key),
            format!("{} install progress", app_name),
            pct,
            Rect {
                x: 16.0,
                y: y + RESULT_CARD_HEIGHT - PROGRESS_BAR_HEIGHT - 4.0,
                w: 300.0,
                h: PROGRESS_BAR_HEIGHT,
            },
        ));
    }

    StoreA11yNode::container(
        card_key,
        card_name,
        Role::Article,
        Rect {
            x: 16.0,
            y,
            w: 340.0,
            h: RESULT_CARD_HEIGHT,
        },
        children,
    )
}

/// Build the search results listbox containing result cards.
pub fn build_results_listbox(results: Vec<StoreA11yNode>) -> StoreA11yNode {
    let count = results.len();
    let name = if count == 0 {
        "No results".to_string()
    } else if count == 1 {
        "1 result".to_string()
    } else {
        format!("{} results", count)
    };
    let total_height = count as f32 * RESULT_CARD_HEIGHT;
    StoreA11yNode::container(
        "store:results_listbox",
        name,
        Role::ListBox,
        Rect {
            x: 16.0,
            y: 60.0,
            w: 340.0,
            h: total_height,
        },
        results,
    )
}

/// Build the full Store search tree: search box + results listbox.
pub fn build_store_search_tree(
    query: &str,
    results: Vec<(&str, &str, Option<f32>)>,
) -> Vec<StoreA11yNode> {
    let search_box = build_search_box(query);
    let cards: Vec<StoreA11yNode> = results
        .iter()
        .enumerate()
        .map(|(i, (name, summary, pct))| build_result_card(name, summary, i, *pct))
        .collect();
    let listbox = build_results_listbox(cards);
    vec![search_box, listbox]
}

// ---------------------------------------------------------------------------
// Tree traversal helpers for test verification
// ---------------------------------------------------------------------------

/// Find all nodes with the given role in the tree (depth-first).
pub fn find_by_role<'a>(nodes: &'a [StoreA11yNode], role: Role) -> Vec<&'a StoreA11yNode> {
    let mut found = Vec::new();
    for node in nodes {
        if node.role == role {
            found.push(node);
        }
        found.extend(find_by_role(&node.children, role));
    }
    found
}

/// Find a node by its key (depth-first).
pub fn find_by_key<'a>(nodes: &'a [StoreA11yNode], key: &str) -> Option<&'a StoreA11yNode> {
    for node in nodes {
        if node.key == key {
            return Some(node);
        }
        if let Some(found) = find_by_key(&node.children, key) {
            return Some(found);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3483_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3483_search_results_update_is_instant_80ms() {
        assert_eq!(
            SEARCH_RESULTS_UPDATE_MS, 80,
            "BL3483: search results must update at instant (80 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3483_search_box_dimensions() {
        assert!((SEARCH_BOX_WIDTH - 280.0).abs() < f32::EPSILON);
        assert!((SEARCH_BOX_HEIGHT - 36.0).abs() < f32::EPSILON);
    }

    #[test]
    fn bl3483_result_card_height() {
        assert!((RESULT_CARD_HEIGHT - 72.0).abs() < f32::EPSILON);
    }

    #[test]
    fn bl3483_progress_bar_height() {
        assert!((PROGRESS_BAR_HEIGHT - 8.0).abs() < f32::EPSILON);
    }

    // -- Role constants ---------------------------------------------------

    #[test]
    fn bl3483_search_box_role_exists() {
        let node = build_search_box("");
        assert_eq!(node.role, Role::SearchBox);
    }

    #[test]
    fn bl3483_listbox_role_exists() {
        let lb = build_results_listbox(vec![]);
        assert_eq!(lb.role, Role::ListBox);
    }

    #[test]
    fn bl3483_article_role_on_result_card() {
        let card = build_result_card("Clock", "Time app", 0, None);
        assert_eq!(card.role, Role::Article);
    }

    #[test]
    fn bl3483_push_button_role_on_install() {
        let card = build_result_card("Clock", "Time app", 0, None);
        let nodes = [card];
        let btns = find_by_role(&nodes, Role::PushButton);
        assert_eq!(btns.len(), 1);
        assert_eq!(btns[0].name, "Install");
    }

    #[test]
    fn bl3483_progress_bar_role_when_installing() {
        let card = build_result_card("Clock", "Time app", 0, Some(45.0));
        let nodes = [card];
        let bars = find_by_role(&nodes, Role::ProgressBar);
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].value, Some(45.0));
        assert_eq!(bars[0].value_min, Some(0.0));
        assert_eq!(bars[0].value_max, Some(100.0));
    }

    // -- Search box -------------------------------------------------------

    #[test]
    fn bl3483_search_box_empty_query_name() {
        let sb = build_search_box("");
        assert_eq!(sb.name, "Search apps");
        assert_eq!(sb.role, Role::SearchBox);
    }

    #[test]
    fn bl3483_search_box_with_query_name() {
        let sb = build_search_box("clock");
        assert_eq!(sb.name, "Search apps, clock");
    }

    // -- Results listbox --------------------------------------------------

    #[test]
    fn bl3483_empty_results_listbox_name() {
        let lb = build_results_listbox(vec![]);
        assert_eq!(lb.name, "No results");
        assert_eq!(lb.role, Role::ListBox);
    }

    #[test]
    fn bl3483_single_result_listbox_name() {
        let card = build_result_card("Clock", "Time", 0, None);
        let lb = build_results_listbox(vec![card]);
        assert_eq!(lb.name, "1 result");
    }

    #[test]
    fn bl3483_multiple_results_listbox_name() {
        let c1 = build_result_card("Clock", "Time", 0, None);
        let c2 = build_result_card("Calendar", "Dates", 1, None);
        let lb = build_results_listbox(vec![c1, c2]);
        assert_eq!(lb.name, "2 results");
    }

    // -- Result card structure --------------------------------------------

    #[test]
    fn bl3483_result_card_has_install_button_child() {
        let card = build_result_card("Clock", "Time app", 0, None);
        assert_eq!(card.children.len(), 1);
        assert_eq!(card.children[0].role, Role::PushButton);
        assert_eq!(card.children[0].name, "Install");
    }

    #[test]
    fn bl3483_result_card_installing_has_progress_child() {
        let card = build_result_card("Clock", "Time app", 0, Some(75.0));
        assert_eq!(card.children.len(), 2);
        assert_eq!(card.children[0].role, Role::PushButton);
        assert_eq!(card.children[0].name, "Installing");
        assert_eq!(card.children[1].role, Role::ProgressBar);
        assert_eq!(card.children[1].value, Some(75.0));
    }

    #[test]
    fn bl3483_result_card_name_format() {
        let card = build_result_card("GNOME Clocks", "Simple clock app", 0, None);
        assert_eq!(card.name, "GNOME Clocks, Simple clock app");
    }

    // -- Tree traversal ---------------------------------------------------

    #[test]
    fn bl3483_find_by_role_finds_nested() {
        let tree = build_store_search_tree(
            "clock",
            vec![("Clock", "Time", None), ("Stopwatch", "Timer", None)],
        );
        let articles = find_by_role(&tree, Role::Article);
        assert_eq!(articles.len(), 2);
    }

    #[test]
    fn bl3483_find_by_key_finds_deep_node() {
        let tree = build_store_search_tree("clock", vec![("Clock", "Time", Some(50.0))]);
        let progress = find_by_key(&tree, "store:result:0:progress");
        assert!(progress.is_some());
        assert_eq!(progress.unwrap().role, Role::ProgressBar);
    }

    // -- Full workflow: search "clock", navigate, install, verify progress

    #[test]
    fn bl3483_full_workflow_search_clock_and_install() {
        // Step 1: Build initial tree with search results for "clock".
        let tree = build_store_search_tree(
            "clock",
            vec![
                ("GNOME Clocks", "Simple clock application", None),
                ("KClock", "KDE clock and timer", None),
            ],
        );

        // Verify search box exists with correct role.
        let search_boxes = find_by_role(&tree, Role::SearchBox);
        assert_eq!(search_boxes.len(), 1, "BL3483: must have exactly one search_box");
        assert!(
            search_boxes[0].name.contains("clock"),
            "BL3483: search_box name must reflect query"
        );

        // Verify results listbox exists.
        let listboxes = find_by_role(&tree, Role::ListBox);
        assert_eq!(listboxes.len(), 1, "BL3483: must have exactly one listbox");
        assert_eq!(listboxes[0].name, "2 results");

        // Step 2: Navigate to first result card (role="article").
        let articles = find_by_role(&tree, Role::Article);
        assert!(!articles.is_empty(), "BL3483: must have at least one article");
        let first_card = articles[0];
        assert!(
            first_card.name.contains("GNOME Clocks"),
            "BL3483: first result must be GNOME Clocks"
        );

        // Step 3: Activate Install button (role="push_button").
        let card_nodes = [first_card.clone()];
        let buttons = find_by_role(&card_nodes, Role::PushButton);
        assert_eq!(buttons.len(), 1, "BL3483: card must have one push_button");
        assert_eq!(buttons[0].name, "Install");
        assert!(buttons[0].enabled, "BL3483: Install button must be enabled");

        // Step 4: After activation, rebuild tree with install in progress.
        let tree_after = build_store_search_tree(
            "clock",
            vec![
                ("GNOME Clocks", "Simple clock application", Some(30.0)),
                ("KClock", "KDE clock and timer", None),
            ],
        );

        // Verify progress indicator appears with role="progress_bar".
        let progress_bars = find_by_role(&tree_after, Role::ProgressBar);
        assert_eq!(
            progress_bars.len(),
            1,
            "BL3483: must have exactly one progress_bar after install starts"
        );
        assert_eq!(progress_bars[0].value, Some(30.0));
        assert_eq!(progress_bars[0].value_min, Some(0.0));
        assert_eq!(progress_bars[0].value_max, Some(100.0));
    }

    #[test]
    fn bl3483_full_workflow_search_no_results() {
        let tree = build_store_search_tree("nonexistent_app_xyz", vec![]);

        let listboxes = find_by_role(&tree, Role::ListBox);
        assert_eq!(listboxes.len(), 1);
        assert_eq!(listboxes[0].name, "No results");

        let articles = find_by_role(&tree, Role::Article);
        assert!(articles.is_empty(), "BL3483: no articles when no results");
    }

    #[test]
    fn bl3483_full_workflow_install_completes() {
        // During install.
        let tree_installing = build_store_search_tree(
            "clock",
            vec![("GNOME Clocks", "Clock app", Some(99.0))],
        );
        let bars = find_by_role(&tree_installing, Role::ProgressBar);
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].value, Some(99.0));

        // After install completes — no progress bar, button says "Installed" or is removed.
        let tree_done = build_store_search_tree("clock", vec![("GNOME Clocks", "Clock app", None)]);
        let bars_done = find_by_role(&tree_done, Role::ProgressBar);
        assert!(
            bars_done.is_empty(),
            "BL3483: progress_bar must disappear after install completes"
        );
    }

    // -- Edge cases -------------------------------------------------------

    #[test]
    fn bl3483_many_results_all_have_article_role() {
        let results: Vec<(&str, &str, Option<f32>)> = (0..10)
            .map(|i| {
                let name = Box::leak(format!("App{}", i).into_boxed_str()) as &str;
                let summary = Box::leak(format!("Summary{}", i).into_boxed_str()) as &str;
                (name, summary, None)
            })
            .collect();
        let tree = build_store_search_tree("app", results);
        let articles = find_by_role(&tree, Role::Article);
        assert_eq!(articles.len(), 10, "BL3483: all 10 results must have article role");
    }

    #[test]
    fn bl3483_progress_bar_zero_percent() {
        let card = build_result_card("App", "Desc", 0, Some(0.0));
        let nodes = [card];
        let bars = find_by_role(&nodes, Role::ProgressBar);
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].value, Some(0.0));
    }

    #[test]
    fn bl3483_progress_bar_hundred_percent() {
        let card = build_result_card("App", "Desc", 0, Some(100.0));
        let nodes = [card];
        let bars = find_by_role(&nodes, Role::ProgressBar);
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].value, Some(100.0));
    }
}
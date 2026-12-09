// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! BL2195: Store accessibility tree — cards named for assistive technology.
//!
//! Each store card is exposed as a `ListItem` node whose name carries the app's
//! name, summary, source and state (Install / Installed / Update). When an
//! install is in progress the card also contains a `Slider` child representing
//! the progress bar, with a `ValueRange` of 0–100 and the current percentage.
//! Screenshots are exposed as `Label` children whose text is the screenshot's
//! caption (alternative text). Completion and error states are announced via
//! the card's name suffix.

use crate::state::{InstallState, StoreState};
use crate::store_core::appstream::AppInfo;
use sankasi_a11y::{Node, Tree, ValueRange};
use sankasi_toolkit::focus::Role;
use sankasi_toolkit::Rect;

/// The install/action state label shown on a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardState {
    /// Not yet installed — the Install button is available.
    Install,
    /// Already installed and up to date.
    Installed,
    /// An update is available.
    Update,
}

impl CardState {
    /// Human-readable label for screen readers.
    pub fn label(self) -> &'static str {
        match self {
            CardState::Install => "Install",
            CardState::Installed => "Installed",
            CardState::Update => "Update",
        }
    }
}

/// Determine the card state for an app given the store's installed sets.
pub fn card_state(app: &AppInfo, state: &StoreState) -> CardState {
    let installed = match app.source {
        crate::store_core::AppSource::Deb => state.installed_packages.contains(&app.package_name),
        crate::store_core::AppSource::Flatpak => state.installed_flatpaks.contains(&app.id),
    };
    if installed {
        let has_update = state.updates.iter().any(|u| u.package_name == app.package_name);
        if has_update {
            CardState::Update
        } else {
            CardState::Installed
        }
    } else {
        CardState::Install
    }
}

/// Build the accessible name for a store card.
///
/// Format: `"<name>, <summary>, <source>, <state>"`.
/// When an install is active for this app, the state portion includes the
/// progress percentage or error message instead of the static label.
pub fn card_name(app: &AppInfo, cs: CardState, install: Option<&InstallState>) -> String {
    let source_label = match app.source {
        crate::store_core::AppSource::Deb => "Debian",
        crate::store_core::AppSource::Flatpak => "Flathub",
    };
    let state_label = match install {
        Some(InstallState::InProgress { percent, .. }) => format!("Installing {percent}%"),
        Some(InstallState::Error { message }) => format!("Error: {message}"),
        _ => cs.label().to_string(),
    };
    format!(
        "{}, {}, {}, {}",
        app.name,
        if app.summary.is_empty() { "no summary" } else { &app.summary },
        source_label,
        state_label
    )
}

/// Build the accessibility tree nodes for a single store card.
///
/// Returns a `ListItem` node for the card itself, plus optional children:
/// - A `Slider` node when an install is in progress (with `ValueRange`).
/// - `Label` nodes for each screenshot's caption (alternative text).
///
/// All nodes use `card_key` as their parent key prefix for stable identity.
pub fn card_nodes(
    app: &AppInfo,
    cs: CardState,
    install: Option<&InstallState>,
    index: usize,
    y_offset: f32,
) -> Vec<Node> {
    let key = format!("card:{index}:{}", app.package_name);
    let name = card_name(app, cs, install);
    let mut nodes = vec![Node {
        key: key.clone(),
        role: Role::ListItem,
        name,
        bounds: Rect { x: 8.0, y: y_offset, w: 400.0, h: 120.0 },
        enabled: true,
        focused: false,
        parent: None,
        selected: false,
        text: None,
        value: None,
    }];

    // Progress bar child when installing.
    if let Some(InstallState::InProgress { percent, .. }) = install {
        nodes.push(Node {
            key: format!("{key}:progress"),
            role: Role::Slider,
            name: format!("Installation progress {}%", percent),
            bounds: Rect { x: 16.0, y: y_offset + 90.0, w: 384.0, h: 16.0 },
            enabled: true,
            focused: false,
            parent: Some(key.clone()),
            selected: false,
            text: None,
            value: Some(ValueRange {
                current: *percent as f64,
                min: 0.0,
                max: 100.0,
                step: 1.0,
            }),
        });
    }

    // Screenshot alt-text children.
    for (si, screenshot) in app.screenshots.items.iter().enumerate() {
        if !screenshot.caption.is_empty() {
            nodes.push(Node {
                key: format!("{key}:screenshot:{si}"),
                role: Role::Label,
                name: screenshot.caption.clone(),
                bounds: Rect { x: 16.0, y: y_offset + 40.0 + si as f32 * 20.0, w: 384.0, h: 18.0 },
                enabled: true,
                focused: false,
                parent: Some(key.clone()),
                selected: false,
                text: None,
                value: None,
            });
        }
    }

    nodes
}

/// Build the full accessibility tree for the store's visible cards.
///
/// Wraps all card nodes in a `List` node keyed `"store:cards"` and returns
/// a `Tree` suitable for publishing via `sankasi_a11y::Publisher`.
pub fn store_tree(state: &StoreState, apps: &[&AppInfo]) -> Tree {
    let mut nodes = vec![Node {
        key: "store:cards".into(),
        role: Role::List,
        name: "Store applications".into(),
        bounds: Rect { x: 0.0, y: 0.0, w: 416.0, h: apps.len() as f32 * 128.0 },
        enabled: true,
        focused: false,
        parent: None,
        selected: false,
        text: None,
        value: None,
    }];

    for (i, app) in apps.iter().enumerate() {
        let cs = card_state(app, state);
        let install = if matches!(&state.install_state, InstallState::InProgress { .. } | InstallState::Error { .. })
            && state.installing.as_ref().map(|(pkg, _, _)| pkg.as_str()) == Some(app.package_name.as_str())
        {
            Some(&state.install_state)
        } else {
            None
        };
        let y = 8.0 + i as f32 * 128.0;
        let mut cn = card_nodes(app, cs, install, i, y);
        // Set parent to the list node.
        for n in &mut cn {
            if n.parent.is_none() {
                n.parent = Some("store:cards".into());
            }
        }
        nodes.extend(cn);
    }

    Tree::new("sankasi-store", "Store", nodes)
}


// ---------------------------------------------------------------------------
// BL2817: Store accessibility tree — category tabs, article cards, busy
// buttons, live regions, and star rating labels.
// ---------------------------------------------------------------------------

/// Format a star rating as an accessible label: "4.5 out of 5 stars".
/// Returns None when the rating is zero or missing.
pub fn rating_label(rating: f32) -> Option<String> {
    if rating <= 0.0 {
        return None;
    }
    // Round to one decimal place.
    let rounded = (rating * 10.0).round() / 10.0;
    Some(format!("{rounded} out of 5 stars"))
}

/// Build a category pill node as role="tab" with aria-selected semantics.
pub fn category_tab_node(
    category: &str,
    index: usize,
    selected: bool,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> Node {
    Node {
        key: format!("category:{index}:{category}"),
        role: Role::Tab,
        name: category.to_string(),
        bounds: Rect { x, y, w, h },
        enabled: true,
        focused: false,
        parent: Some("store:categories".into()),
        selected,
        text: None,
        value: None,
    }
}

/// Build an app card node as role="group" (article semantic) with aria-label
/// combining name and rating. The install button child carries aria-busy when
/// a download is in progress.
pub fn app_card_article_node(
    app: &AppInfo,
    cs: CardState,
    install: Option<&InstallState>,
    index: usize,
    y_offset: f32,
) -> Vec<Node> {
    let key = format!("article:{index}:{}", app.package_name);
    let rating_text = rating_label(app.rating).unwrap_or_default();
    let name = if rating_text.is_empty() {
        app.name.clone()
    } else {
        format!("{}, {}", app.name, rating_text)
    };

    let mut nodes = vec![Node {
        key: key.clone(),
        role: Role::Group,
        name,
        bounds: Rect { x: 8.0, y: y_offset, w: 400.0, h: 120.0 },
        enabled: true,
        focused: false,
        parent: Some("store:cards".into()),
        selected: false,
        text: None,
        value: None,
    }];

    // Install button child with aria-busy during download.
    let busy = matches!(install, Some(InstallState::InProgress { .. }));
    let btn_state = match install {
        Some(InstallState::InProgress { percent, .. }) => format!("Installing {percent}%"),
        Some(InstallState::Error { message }) => format!("Error: {message}"),
        _ => cs.label().to_string(),
    };
    nodes.push(Node {
        key: format!("{key}:install-btn"),
        role: Role::Button,
        name: btn_state,
        bounds: Rect { x: 300.0, y: y_offset + 90.0, w: 96.0, h: 28.0 },
        enabled: !busy,
        focused: false,
        parent: Some(key.clone()),
        selected: busy, // reuse selected field as aria-busy proxy
        text: None,
        value: None,
    });

    // Star rating label child when rating > 0.
    if let Some(rl) = rating_label(app.rating) {
        nodes.push(Node {
            key: format!("{key}:rating"),
            role: Role::Label,
            name: rl,
            bounds: Rect { x: 16.0, y: y_offset + 70.0, w: 200.0, h: 18.0 },
            enabled: true,
            focused: false,
            parent: Some(key),
            selected: false,
            text: None,
            value: None,
        });
    }

    nodes
}

/// Build a live region announcement node (role="alert") for screen readers.
/// Used for "Download complete" and "Update available for N apps" messages.
pub fn live_region_node(message: &str, index: usize) -> Node {
    Node {
        key: format!("live-region:{index}"),
        role: Role::Alert,
        name: message.to_string(),
        bounds: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
        enabled: true,
        focused: false,
        parent: None,
        selected: false,
        text: Some(sankasi_a11y::TextContent { text: message.to_string(), caret: 0, selection: None }),
        value: None,
    }
}

/// Build the full BL2817-enhanced accessibility tree including category tabs,
/// article cards with ratings and busy buttons, and optional live region
/// announcements.
pub fn store_tree_bl2817(
    state: &StoreState,
    apps: &[&AppInfo],
    categories: &[(&str, bool)],
    live_messages: &[&str],
) -> Tree {
    let mut nodes = Vec::new();

    // Category tabs container.
    nodes.push(Node {
        key: "store:categories".into(),
        role: Role::Navigation,
        name: "Categories".into(),
        bounds: Rect { x: 0.0, y: 0.0, w: 416.0, h: 40.0 },
        enabled: true,
        focused: false,
        parent: None,
        selected: false,
        text: None,
        value: None,
    });
    for (i, (cat, sel)) in categories.iter().enumerate() {
        nodes.push(category_tab_node(cat, i, *sel, 8.0 + i as f32 * 80.0, 4.0, 72.0, 32.0));
    }

    // App cards list.
    let cards_y = 48.0;
    nodes.push(Node {
        key: "store:cards".into(),
        role: Role::List,
        name: "Store applications".into(),
        bounds: Rect { x: 0.0, y: cards_y, w: 416.0, h: apps.len() as f32 * 128.0 },
        enabled: true,
        focused: false,
        parent: None,
        selected: false,
        text: None,
        value: None,
    });
    for (i, app) in apps.iter().enumerate() {
        let cs = card_state(app, state);
        let install = if matches!(&state.install_state, InstallState::InProgress { .. } | InstallState::Error { .. })
            && state.installing.as_ref().map(|(pkg, _, _)| pkg.as_str()) == Some(app.package_name.as_str())
        {
            Some(&state.install_state)
        } else {
            None
        };
        let y = cards_y + 8.0 + i as f32 * 128.0;
        nodes.extend(app_card_article_node(app, cs, install, i, y));
    }

    // Live region announcements.
    for (i, msg) in live_messages.iter().enumerate() {
        nodes.push(live_region_node(msg, i));
    }

    Tree::new("sankasi-store", "Store", nodes)
}

#[cfg(test)]
mod bl2817_tests {
    use super::*;
    use crate::state::{InstallState, StoreState};
    use crate::store_core::appstream::AppInfo;
    use crate::store_core::AppSource;
    use sankasi_toolkit::focus::Role;

    fn app(name: &str, pkg: &str, rating: f32) -> AppInfo {
        AppInfo {
            id: format!("{pkg}.desktop"),
            name: name.into(),
            package_name: pkg.into(),
            summary: format!("{name} summary"),
            source: AppSource::Deb,
            rating,
            ..Default::default()
        }
    }

    #[test]
    fn bl2817_rating_label_formats_correctly() {
        assert_eq!(rating_label(4.5), Some("4.5 out of 5 stars".into()));
        assert_eq!(rating_label(3.0), Some("3 out of 5 stars".into()));
        assert_eq!(rating_label(0.0), None);
        assert_eq!(rating_label(-1.0), None);
    }

    #[test]
    fn bl2817_category_tab_has_tab_role_and_selected_state() {
        let node = category_tab_node("Games", 0, true, 8.0, 4.0, 72.0, 32.0);
        assert_eq!(node.role, Role::Tab);
        assert_eq!(node.name, "Games");
        assert!(node.selected, "selected tab must have selected=true");
        assert_eq!(node.parent, Some("store:categories".into()));
    }

    #[test]
    fn bl2817_category_tab_unselected() {
        let node = category_tab_node("Utilities", 1, false, 88.0, 4.0, 72.0, 32.0);
        assert!(!node.selected, "unselected tab must have selected=false");
    }

    #[test]
    fn bl2817_app_card_article_includes_rating_in_name() {
        let a = app("Gedit", "gedit", 4.5);
        let s = StoreState::new_for_test();
        let cs = card_state(&a, &s);
        let nodes = app_card_article_node(&a, cs, None, 0, 48.0);
        let card = &nodes[0];
        assert_eq!(card.role, Role::Group);
        assert!(card.name.contains("Gedit"), "must contain app name: {}", card.name);
        assert!(card.name.contains("4.5 out of 5 stars"), "must contain rating: {}", card.name);
    }

    #[test]
    fn bl2817_app_card_article_without_rating() {
        let a = app("Gedit", "gedit", 0.0);
        let s = StoreState::new_for_test();
        let cs = card_state(&a, &s);
        let nodes = app_card_article_node(&a, cs, None, 0, 48.0);
        let card = &nodes[0];
        assert_eq!(card.name, "Gedit", "no rating suffix when rating is 0");
        // No rating label child.
        assert!(nodes.iter().all(|n| n.key != "article:0:gedit:rating"));
    }

    #[test]
    fn bl2817_install_button_busy_during_download() {
        let a = app("Gedit", "gedit", 4.0);
        let install = InstallState::InProgress {
            percent: 55,
            status: "Downloading".into(),
        };
        let s = StoreState::new_for_test();
        let cs = card_state(&a, &s);
        let nodes = app_card_article_node(&a, cs, Some(&install), 0, 48.0);
        let btn = nodes.iter().find(|n| n.role == Role::Button).expect("must have install button");
        assert!(!btn.enabled, "button must be disabled (aria-busy) during download");
        assert!(btn.selected, "selected field used as aria-busy proxy must be true");
        assert!(btn.name.contains("Installing 55%"), "must show progress: {}", btn.name);
    }

    #[test]
    fn bl2817_install_button_not_busy_when_idle() {
        let a = app("Gedit", "gedit", 4.0);
        let s = StoreState::new_for_test();
        let cs = card_state(&a, &s);
        let nodes = app_card_article_node(&a, cs, None, 0, 48.0);
        let btn = nodes.iter().find(|n| n.role == Role::Button).expect("must have install button");
        assert!(btn.enabled, "button must be enabled when idle");
        assert!(!btn.selected, "aria-busy must be false when idle");
        assert_eq!(btn.name, "Install");
    }

    #[test]
    fn bl2817_live_region_download_complete() {
        let node = live_region_node("Download complete", 0);
        assert_eq!(node.role, Role::Alert);
        assert_eq!(node.name, "Download complete");
        assert_eq!(node.text, Some(sankasi_a11y::TextContent { text: "Download complete".into(), caret: 0, selection: None }));
    }

    #[test]
    fn bl2817_live_region_update_available() {
        let node = live_region_node("Update available for 2 apps", 1);
        assert_eq!(node.role, Role::Alert);
        assert_eq!(node.name, "Update available for 2 apps");
    }

    #[test]
    fn bl2817_store_tree_bl2817_includes_categories_and_live_regions() {
        let s = StoreState::new_for_test();
        let a1 = app("Gedit", "gedit", 4.5);
        let a2 = app("Firefox", "firefox", 3.0);
        let apps: Vec<&AppInfo> = vec![&a1, &a2];
        let cats = [("All", true), ("Games", false)];
        let msgs = ["Download complete"];
        let tree = store_tree_bl2817(&s, &apps, &cats, &msgs);

        // Category tabs.
        let tabs: Vec<_> = tree.nodes.iter().filter(|n| n.role == Role::Tab).collect();
        assert_eq!(tabs.len(), 2, "must have 2 category tabs");
        assert!(tabs[0].selected, "first tab must be selected");
        assert!(!tabs[1].selected);

        // Article cards.
        let articles: Vec<_> = tree.nodes.iter().filter(|n| n.role == Role::Group && n.key.starts_with("article:")).collect();
        assert_eq!(articles.len(), 2, "must have 2 article cards");

        // Live region.
        let alerts: Vec<_> = tree.nodes.iter().filter(|n| n.role == Role::Alert).collect();
        assert_eq!(alerts.len(), 1, "must have 1 live region");
        assert_eq!(alerts[0].name, "Download complete");
    }

    #[test]
    fn bl2817_star_rating_label_child_present() {
        let a = app("Gedit", "gedit", 4.5);
        let s = StoreState::new_for_test();
        let cs = card_state(&a, &s);
        let nodes = app_card_article_node(&a, cs, None, 0, 48.0);
        let rating = nodes.iter().find(|n| n.key.ends_with(":rating"));
        assert!(rating.is_some(), "must have rating label child");
        assert_eq!(rating.unwrap().name, "4.5 out of 5 stars");
    }

    #[test]
    fn bl2817_aria_busy_transitions_on_install_completion() {
        let a = app("Gedit", "gedit", 4.0);
        let s = StoreState::new_for_test();
        let cs = card_state(&a, &s);

        // During install: busy.
        let install = InstallState::InProgress { percent: 100, status: "Finalizing".into() };
        let nodes = app_card_article_node(&a, cs, Some(&install), 0, 48.0);
        let btn = nodes.iter().find(|n| n.role == Role::Button).unwrap();
        assert!(!btn.enabled, "must be busy at 100%");

        // After install: not busy.
        let nodes_after = app_card_article_node(&a, cs, None, 0, 48.0);
        let btn_after = nodes_after.iter().find(|n| n.role == Role::Button).unwrap();
        assert!(btn_after.enabled, "must not be busy after completion");
        assert!(!btn_after.selected, "aria-busy must be false after completion");
    }
}

//! The accessibility tree of a Sankasi OS app (BL860).
//!
//! Every toolkit app already knows its controls: the focus manager holds each one with a role, an accessible name, its
//! bounds and whether it is enabled and focused. This crate turns that into an application tree
//! (`Application -> Window -> controls`), maps the roles and states to the AT-SPI numbers, and publishes the tree as a small JSON
//! file under `$XDG_RUNTIME_DIR/sankasi/a11y/<app>.json` whenever it changes. Two things read it:
//!  - the AT-SPI provider (`provider.rs`): registers `org.a11y.atspi.Accessible` / `Component` /
//!    `Action` objects on the accessibility bus from the same tree, so Orca and other assistive technology see Sankasi apps;
//!  - the AI driver and the the test machine checks, which find a control by role and name instead of by pixel.
//!
//! The AT-SPI numbers (roles, states) are those of `atspi-constants.h`; a test checks every one against the header when
//! libatspi2.0-dev is installed (`/usr/include/at-spi-2.0/atspi/atspi-constants.h`, or `$ATSPI_CONSTANTS_H`).

use sankasi_toolkit::focus::{FocusManager, Role};
use sankasi_toolkit::Rect;
use std::path::{Path, PathBuf};

/// AT-SPI role numbers used by Sankasi controls (`AtspiRole`).
pub mod keyboard_audit;
pub mod origins;
pub mod provider;
pub mod testing;
pub mod text;

pub mod atspi_role {
    pub const CHECK_BOX: u32 = 7;
    pub const COMBO_BOX: u32 = 11;
    pub const LABEL: u32 = 29;
    pub const DIALOG: u32 = 18;
    pub const ALERT: u32 = 2;
    pub const STATUS_BAR: u32 = 54;
    pub const RADIO_BUTTON: u32 = 44;
    pub const GROUPING: u32 = 99;
    pub const PANEL: u32 = 39;
    pub const WINDOW: u32 = 69;
    pub const FRAME: u32 = 23;
    pub const LIST: u32 = 31;
    pub const LIST_ITEM: u32 = 32;
    pub const MENU_ITEM: u32 = 35;
    pub const PAGE_TAB: u32 = 37;
    pub const PUSH_BUTTON: u32 = 43;
    pub const SLIDER: u32 = 51;
    pub const TERMINAL: u32 = 60;
    pub const TOGGLE_BUTTON: u32 = 62;
    pub const UNKNOWN: u32 = 67;
    pub const APPLICATION: u32 = 75;
    pub const ENTRY: u32 = 79;
    pub const LINK: u32 = 88;
    pub const TABLE: u32 = 55;
    pub const TABLE_COLUMN_HEADER: u32 = 57;
    pub const TABLE_ROW: u32 = 90;
    // BL3485: one cell in a grid (Photos library thumbnails).
    pub const TABLE_CELL: u32 = 56;
    // BL2815: sidebar tree items and breadcrumb navigation landmarks.
    pub const TREE_ITEM: u32 = 63;
    pub const LANDMARK: u32 = 98;
    pub const IMAGE: u32 = 27;
    /// BL2988: a numeric spinner (copies field in print dialog).
    pub const SPIN_BUTTON: u32 = 53;
// BL3483: Store AT-SPI e2e roles.
    pub const LIST_BOX: u32 = 33;
    pub const ARTICLE: u32 = 100;
    pub const PROGRESS_BAR: u32 = 42;
    /// BL3303: one cell in a grid (Calendar month view day cells).
    pub const GRID_CELL: u32 = 101;
}

/// AT-SPI state bit numbers (`AtspiStateType`).
pub mod atspi_state {
    pub const ACTIVE: u32 = 1;
    pub const CHECKED: u32 = 4;
    pub const EDITABLE: u32 = 7;
    pub const ENABLED: u32 = 8;
    pub const FOCUSABLE: u32 = 11;
    pub const FOCUSED: u32 = 12;
    pub const SELECTABLE: u32 = 22;
    pub const SELECTED: u32 = 23;
    pub const SENSITIVE: u32 = 24;
    pub const SHOWING: u32 = 25;
    pub const VISIBLE: u32 = 30;
}

/// The AT-SPI role of a toolkit role.
pub fn atspi_role_of(r: Role) -> u32 {
    match r {
        Role::Button => atspi_role::PUSH_BUTTON,
        Role::Tab => atspi_role::PAGE_TAB,
        Role::Link => atspi_role::LINK,
        Role::TextField => atspi_role::ENTRY,
        Role::ComboBox => atspi_role::COMBO_BOX,
        Role::CheckBox => atspi_role::CHECK_BOX,
        Role::Switch => atspi_role::TOGGLE_BUTTON,
        Role::Slider => atspi_role::SLIDER,
        Role::List => atspi_role::LIST,
        Role::ListItem => atspi_role::LIST_ITEM,
        Role::MenuItem => atspi_role::MENU_ITEM,
        Role::Terminal => atspi_role::TERMINAL,
        Role::Label => atspi_role::LABEL,
        Role::Dialog => atspi_role::DIALOG,
        Role::Alert => atspi_role::ALERT,
        Role::Status => atspi_role::STATUS_BAR,
        Role::RadioButton => atspi_role::RADIO_BUTTON,
        Role::Group => atspi_role::GROUPING,
        Role::Table => atspi_role::TABLE,
        Role::ColumnHeader => atspi_role::TABLE_COLUMN_HEADER,
        Role::Row => atspi_role::TABLE_ROW,
        // BL2815: sidebar tree items, grid views and breadcrumb navigation landmarks.
        Role::TreeItem => atspi_role::TREE_ITEM,
        Role::Grid => atspi_role::TABLE,
        // BL3485: one cell in a grid (Photos library thumbnails); BL3303: GridCell maps to AT-SPI GRID_CELL.
        Role::GridCell => atspi_role::GRID_CELL,
        Role::Navigation => atspi_role::LANDMARK,
        Role::Image => atspi_role::IMAGE,
        // BL2988: numeric spinner (copies field in print dialog).
        Role::SpinButton => atspi_role::SPIN_BUTTON,
// BL3483: Store AT-SPI e2e roles.
        Role::SearchBox => atspi_role::ENTRY,
        Role::ListBox => atspi_role::LIST_BOX,
        Role::Article => atspi_role::ARTICLE,
        Role::PushButton => atspi_role::PUSH_BUTTON,
        Role::ProgressBar => atspi_role::PROGRESS_BAR,
        Role::Other => atspi_role::UNKNOWN,
    }
}

/// The role's name, as an assistive technology or a test refers to it.
pub fn role_name(r: Role) -> &'static str {
    match r {
        Role::Button => "push button",
        Role::Tab => "page tab",
        Role::Link => "link",
        Role::TextField => "entry",
        Role::ComboBox => "combo box",
        Role::CheckBox => "check box",
        Role::Switch => "toggle button",
        Role::Slider => "slider",
        Role::List => "list",
        Role::ListItem => "list item",
        Role::MenuItem => "menu item",
        Role::Terminal => "terminal",
        Role::Label => "label",
        Role::Dialog => "dialog",
        Role::Alert => "alert",
        Role::Status => "status bar",
        Role::RadioButton => "radio button",
        Role::Group => "grouping",
        Role::Table => "table",
        Role::ColumnHeader => "column header",
        Role::Row => "row",
        // BL2815: sidebar tree items, grid views and breadcrumb navigation landmarks.
        Role::TreeItem => "tree item",
        Role::Grid => "grid",
        // BL3485: one cell in a grid (Photos library thumbnails).
        Role::GridCell => "gridcell",
        Role::Navigation => "landmark",
        Role::Image => "image",
        // BL2988: numeric spinner (copies field in print dialog).
        Role::SpinButton => "spin button",
// BL3483: Store AT-SPI e2e roles.
        Role::SearchBox => "search box",
        Role::ListBox => "list box",
        Role::Article => "article",
        Role::PushButton => "push button",
        Role::ProgressBar => "progress bar",
        Role::Other => "unknown",
    }
}

/// One control.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// stable identity of the control across redraws (the focus manager's key)
    pub key: String,
    pub role: Role,
    pub name: String,
    /// in the window's logical pixels
    pub bounds: Rect,
    pub enabled: bool,
    pub focused: bool,
    /// Parent control key; None means the app window. Parents precede children.
    pub parent: Option<String>,
    /// Selection is independent of keyboard focus (e.g. a file row).
    pub selected: bool,
    /// the readable text of the control (a terminal's visible screen, a label) and the caret in characters
    pub text: Option<TextContent>,
    /// a slider or spin box: current, minimum, maximum, step
    pub value: Option<ValueRange>,
}

/// Text a control shows, for the `Text` interface.
#[derive(Clone, Debug, PartialEq)]
pub struct TextContent {
    pub text: String,
    pub caret: usize,
    /// the selected range in characters, if any
    pub selection: Option<(usize, usize)>,
}

/// The `Value` interface's numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValueRange {
    pub current: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

impl Node {
    pub fn focusable(&self) -> bool {
        self.enabled && !matches!(self.role, Role::Label | Role::List | Role::Table | Role::Group)
    }

    /// The AT-SPI state set as a bit mask (bit n = state number n).
    pub fn state_mask(&self) -> u64 {
        use atspi_state::*;
        let mut m = (1u64 << VISIBLE) | (1 << SHOWING);
        if self.enabled {
            m |= (1 << ENABLED) | (1 << SENSITIVE);
            if self.focusable() { m |= 1 << FOCUSABLE; }
        }
        if self.focused {
            m |= 1 << FOCUSED;
        }
        if self.role == Role::ListItem { m |= 1 << SELECTABLE; }
        if self.selected { m |= 1 << SELECTED; }
        // BL2448: a radio button that is the chosen one is checked (AT-SPI reads CHECKED, not SELECTED, for it)
        if self.role == Role::RadioButton && self.selected { m |= 1 << CHECKED; }
        if self.role == Role::TextField {
            m |= 1 << EDITABLE;
        }
        m
    }
}

/// An application window and its controls.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree {
    pub app_id: String,
    pub window_title: String,
    pub nodes: Vec<Node>,
    /// BL2224: structure a node carries beyond its role and name (position in its set, column count, level, sort), by node key.
    pub meta: std::collections::BTreeMap<String, NodeMeta>,
}

/// The direction a column heading's sort runs in (AT-SPI `sort` attribute: ascending / descending).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDirection {
    Ascending,
    Descending,
}

/// BL2224: what a screen reader says about where a node is, beside its role and name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeMeta {
    /// (position, set size), both 1-based: "3 of 6"
    pub position: Option<(usize, usize)>,
    /// the number of columns of a table or of a grid of items
    pub columns: Option<usize>,
    /// the depth of a column in a column browser (1 = the first column)
    pub level: Option<usize>,
    /// a sortable heading: Some(direction) when the table is sorted by it, None when it is sortable but not the sort
    pub sort: Option<SortDirection>,
    /// the heading can be sorted by
    pub sortable: bool,
    /// BL2815: whether a tree item is expanded (folders in sidebar)
    pub expanded: Option<bool>,
    /// BL2815: total row count of a grid or table (aria-rowcount)
    pub row_count: Option<usize>,
}

impl Tree {
    /// A missing, forward, or self parent falls back to the window: no cycles.
    pub fn parent_index(&self, index: usize) -> Option<usize> {
        let key = self.nodes.get(index)?.parent.as_ref()?;
        self.nodes[..index].iter().position(|n| &n.key == key)
    }

    pub fn children_of(&self, parent: Option<usize>) -> Vec<usize> {
        (0..self.nodes.len()).filter(|&i| self.parent_index(i) == parent).collect()
    }

    /// The tree of an app window from its focus manager (call after the frame's `sync`).
    pub fn from_focus_manager(app_id: &str, window_title: &str, fm: &FocusManager) -> Tree {
        Tree {
            app_id: app_id.to_string(),
            window_title: window_title.to_string(),
            nodes: fm
                .accessible_nodes()
                .into_iter()
                .map(|(id, role, name, bounds, enabled, focused)| Node { key: fm.target_key(id).to_string(), role, name: name.to_string(), bounds, enabled, focused, text: None, parent: None, selected: false, value: None })
                .collect(),
            meta: Default::default(),
        }
    }

    /// BL2224: give the control with `key` its position, columns, level or sort.
    pub fn with_meta(mut self, key: &str, meta: NodeMeta) -> Tree {
        self.meta.insert(key.to_string(), meta);
        self
    }

    /// Give the control with `key` readable text (a terminal's visible screen) and a caret.
    pub fn with_text(mut self, key: &str, text: &str, caret: usize) -> Tree {
        if let Some(n) = self.nodes.iter_mut().find(|n| n.key == key) {
            n.text = Some(TextContent { text: text.to_string(), caret, selection: None });
        }
        self
    }

    /// Mark characters `start..end` of the control's text as selected.
    pub fn with_selection(mut self, key: &str, start: usize, end: usize) -> Tree {
        if let Some(t) = self.nodes.iter_mut().find(|n| n.key == key).and_then(|n| n.text.as_mut()) {
            t.selection = Some((start, end));
        }
        self
    }

    /// Give the control with `key` a value range (a slider).
    pub fn with_value(mut self, key: &str, current: f64, min: f64, max: f64, step: f64) -> Tree {
        if let Some(n) = self.nodes.iter_mut().find(|n| n.key == key) {
            n.value = Some(ValueRange { current, min, max, step });
        }
        self
    }

    /// A tree from nodes an app builds itself (Settings: sidebar rows plus the pane's controls).
    pub fn new(app_id: &str, window_title: &str, nodes: Vec<Node>) -> Tree {
        Tree { app_id: app_id.to_string(), window_title: window_title.to_string(), nodes, meta: Default::default() }
    }

    /// The first control with this role and name.
    pub fn find(&self, role: Role, name: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.role == role && n.name == name)
    }

    /// The control that has the keyboard focus.
    pub fn focused(&self) -> Option<&Node> {
        self.nodes.iter().find(|n| n.focused)
    }

    /// Controls that would be announced as nothing (a lint for the apps' tests).
    pub fn unnamed(&self) -> Vec<usize> {
        self.nodes.iter().enumerate().filter(|(_, n)| n.enabled && n.name.trim().is_empty()).map(|(i, _)| i).collect()
    }

    /// The tree as JSON: `{"app", "title", "role": 75, "children": [{"role", "role_name", "name", "x","y","w","h", "states", "focused"}]}`.
    pub fn to_json(&self) -> String {
        // BL2166: a combo box's active descendant is the selected item of the list it owns (the list names the combo box as its parent)
        let active_descendant = |n: &Node| -> Option<String> {
            if n.role != Role::ComboBox {
                return None;
            }
            let list = self.nodes.iter().find(|l| l.role == Role::List && l.parent.as_deref() == Some(n.key.as_str()))?;
            self.nodes.iter().find(|i| i.selected && i.parent.as_deref() == Some(list.key.as_str())).map(|i| i.key.clone())
        };
        let children: Vec<serde_json::Value> = self
            .nodes
            .iter()
            .map(|n| {
                serde_json::json!({
                    "active_descendant": active_descendant(n),
                    "key": n.key,
                    "role": atspi_role_of(n.role),
                    "role_name": role_name(n.role),
                    "name": n.name,
                    "x": n.bounds.x, "y": n.bounds.y, "w": n.bounds.w, "h": n.bounds.h,
                    "states": n.state_mask(),
                    "enabled": n.enabled,
                    "focused": n.focused,
                    "parent": n.parent,
                    "selected": n.selected,
                    "text": n.text.as_ref().map(|t| t.text.clone()),
                    "caret": n.text.as_ref().map(|t| t.caret),
                    "selection": n.text.as_ref().and_then(|t| t.selection).map(|(a, b)| [a, b]),
                    "value": n.value.map(|v| serde_json::json!([v.current, v.min, v.max, v.step])),
                    "position": self.meta.get(&n.key).and_then(|m| m.position).map(|(i, n)| [i, n]),
                    "columns": self.meta.get(&n.key).and_then(|m| m.columns),
                    "level": self.meta.get(&n.key).and_then(|m| m.level),
                    "sortable": self.meta.get(&n.key).is_some_and(|m| m.sortable),
                    "sort": self.meta.get(&n.key).and_then(|m| m.sort).map(|d| if d == SortDirection::Ascending { "ascending" } else { "descending" }),
                })
            })
            .collect();
        serde_json::json!({
            "app": self.app_id,
            "title": self.window_title,
            "role": atspi_role::APPLICATION,
            "window_role": atspi_role::FRAME,
            "children": children,
        })
        .to_string()
    }

    /// Read a tree back from `to_json` text (an AI driver or a check reading another process's tree).
    pub fn from_json(text: &str) -> Option<Tree> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        let role_of = |name: &str| {
            [Role::Button, Role::Tab, Role::Link, Role::TextField, Role::ComboBox, Role::CheckBox, Role::Switch, Role::Slider, Role::List, Role::ListItem, Role::MenuItem, Role::Terminal, Role::Label, Role::Dialog, Role::Alert, Role::Status, Role::Table, Role::ColumnHeader, Role::Row, Role::RadioButton, Role::Group]
                .into_iter()
                .find(|r| role_name(*r) == name)
                .unwrap_or(Role::Other)
        };
        let nodes = v["children"]
            .as_array()?
            .iter()
            .map(|c| Node {
                key: c["key"].as_str().unwrap_or("").to_string(),
                role: role_of(c["role_name"].as_str().unwrap_or("")),
                name: c["name"].as_str().unwrap_or("").to_string(),
                bounds: Rect {
                    x: c["x"].as_f64().unwrap_or(0.0) as f32,
                    y: c["y"].as_f64().unwrap_or(0.0) as f32,
                    w: c["w"].as_f64().unwrap_or(0.0) as f32,
                    h: c["h"].as_f64().unwrap_or(0.0) as f32,
                },
                enabled: c["enabled"].as_bool().unwrap_or(true),
                focused: c["focused"].as_bool().unwrap_or(false),
                parent: c["parent"].as_str().map(str::to_string),
                selected: c["selected"].as_bool().unwrap_or(false),
                text: c["text"].as_str().map(|t| TextContent {
                    text: t.to_string(),
                    caret: c["caret"].as_u64().unwrap_or(0) as usize,
                    selection: c["selection"].as_array().filter(|a| a.len() == 2).map(|a| (a[0].as_u64().unwrap_or(0) as usize, a[1].as_u64().unwrap_or(0) as usize)),
                }),
                value: c["value"].as_array().filter(|a| a.len() == 4).map(|a| ValueRange {
                    current: a[0].as_f64().unwrap_or(0.0),
                    min: a[1].as_f64().unwrap_or(0.0),
                    max: a[2].as_f64().unwrap_or(0.0),
                    step: a[3].as_f64().unwrap_or(1.0),
                }),
            })
            .collect();
        let mut meta = std::collections::BTreeMap::new();
        for c in v["children"].as_array()? {
            let m = NodeMeta {
                position: c["position"].as_array().filter(|a| a.len() == 2).map(|a| (a[0].as_u64().unwrap_or(0) as usize, a[1].as_u64().unwrap_or(0) as usize)),
                columns: c["columns"].as_u64().map(|n| n as usize),
                level: c["level"].as_u64().map(|n| n as usize),
                sort: match c["sort"].as_str() { Some("ascending") => Some(SortDirection::Ascending), Some("descending") => Some(SortDirection::Descending), _ => None },
                sortable: c["sortable"].as_bool().unwrap_or(false),
                expanded: c["expanded"].as_bool(),
                row_count: c["row_count"].as_u64().map(|n| n as usize),
            };
            if m != NodeMeta::default() {
                meta.insert(c["key"].as_str().unwrap_or("").to_string(), m);
            }
        }
        Some(Tree { app_id: v["app"].as_str()?.to_string(), window_title: v["title"].as_str().unwrap_or("").to_string(), nodes, meta })
    }
}

/// Where trees are published: `$XDG_RUNTIME_DIR/sankasi/a11y` (or `$SANKASI_A11Y_DIR`).
pub fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("SANKASI_A11Y_DIR") {
        return PathBuf::from(d);
    }
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("sankasi").join("a11y")
}

/// Publishes one app's tree, writing the file only when the tree changed since the last call.
pub struct Publisher {
    dir: PathBuf,
    last: Option<String>,
}

impl Publisher {
    pub fn new() -> Publisher {
        Publisher { dir: dir(), last: None }
    }

    pub fn in_dir(dir: &Path) -> Publisher {
        Publisher { dir: dir.to_path_buf(), last: None }
    }

    /// Write `tree` (atomically: a temp file renamed over `<app_id>.json`). Returns true when a file was written.
    pub fn publish(&mut self, tree: &Tree) -> bool {
        let json = tree.to_json();
        if self.last.as_deref() == Some(json.as_str()) {
            return false;
        }
        let safe: String = tree.app_id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' }).collect();
        if std::fs::create_dir_all(&self.dir).is_err() {
            return false;
        }
        let tmp = self.dir.join(format!(".{safe}.json.tmp"));
        let dst = self.dir.join(format!("{safe}.json"));
        if std::fs::write(&tmp, &json).is_err() || std::fs::rename(&tmp, &dst).is_err() {
            return false;
        }
        self.last = Some(json);
        true
    }
}

impl Default for Publisher {
    fn default() -> Self {
        Self::new()
    }
}

/// Every published tree (the AT-SPI provider, the AI driver, checks).
pub fn read_all(dir: &Path) -> Vec<Tree> {
    let mut v: Vec<Tree> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().map(|x| x == "json").unwrap_or(false))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|t| Tree::from_json(&t))
        .collect();
    v.sort_by(|a, b| a.app_id.cmp(&b.app_id));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_toolkit::focus::{FocusItem, KEY_TAB};
    use sankasi_toolkit::window::Modifiers;

    fn fm() -> FocusManager {
        let mut fm = FocusManager::new();
        let it = |key: &str, name: &str, role: Role, y: f32, enabled: bool| FocusItem {
            key: key.into(),
            name: name.into(),
            role,
            rect: Rect { x: 8.0, y, w: 100.0, h: 28.0 },
            enabled,
        };
        fm.sync(&[
            it("back", "Back", Role::Button, 0.0, true),
            it("search", "Search", Role::TextField, 40.0, true),
            it("tab1", "Documents", Role::Tab, 80.0, true),
            it("del", "Delete", Role::Button, 120.0, false),
        ]);
        fm.handle_key(KEY_TAB, &Modifiers { ctrl: false, shift: false, alt: false, logo: false });
        fm
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("a19-a11y-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn the_tree_has_every_control_with_role_name_bounds_and_the_focus() {
        let t = Tree::from_focus_manager("sankasi-files", "Files", &fm());
        assert_eq!(t.nodes.len(), 4);
        assert_eq!(t.focused().unwrap().name, "Back");
        let s = t.find(Role::TextField, "Search").unwrap();
        assert_eq!((s.bounds.y, s.bounds.w), (40.0, 100.0));
        assert!(t.find(Role::Button, "Documents").is_none(), "role and name both match");
        assert!(t.unnamed().is_empty());
    }

    #[test]
    fn bl448_list_hierarchy_selection_and_text_survive_json_roundtrip() {
        let mut tree = Tree::from_focus_manager("files", "Files", &fm());
        tree.nodes[0].role = Role::List;
        tree.nodes[0].focused = false;
        tree.nodes[1].role = Role::ListItem;
        tree.nodes[1].parent = Some(tree.nodes[0].key.clone());
        tree.nodes[1].selected = true;
        let tree = tree.with_text("search", "Notes café.txt", 0);
        let restored = Tree::from_json(&tree.to_json()).unwrap();
        assert_eq!(restored, tree);
        assert_eq!(restored.children_of(None), vec![0, 2, 3]);
        assert_eq!(restored.children_of(Some(0)), vec![1]);
        assert_eq!(restored.parent_index(1), Some(0));
        assert_eq!(restored.nodes[0].state_mask() & (1 << atspi_state::FOCUSABLE), 0);
        let row = &restored.nodes[1];
        assert_ne!(row.state_mask() & (1 << atspi_state::SELECTABLE), 0);
        assert_ne!(row.state_mask() & (1 << atspi_state::SELECTED), 0);
        assert_eq!(row.text.as_ref().unwrap().text, "Notes café.txt");
        // Invalid ancestry cannot form a self/forward cycle in the provider.
        let mut invalid = restored;
        invalid.nodes[0].parent = Some(invalid.nodes[1].key.clone());
        invalid.nodes[1].parent = Some(invalid.nodes[1].key.clone());
        assert_eq!(invalid.parent_index(0), None);
        assert_eq!(invalid.parent_index(1), None);
    }

    #[test]
    fn roles_and_states_use_the_atspi_numbers() {
        assert_eq!(atspi_role_of(Role::Button), 43);
        assert_eq!(atspi_role_of(Role::Tab), 37);
        assert_eq!(atspi_role_of(Role::TextField), 79);
        assert_eq!(atspi_role_of(Role::CheckBox), 7);
        let t = Tree::from_focus_manager("a", "A", &fm());
        let back = t.nodes[0].state_mask();
        for bit in [atspi_state::ENABLED, atspi_state::FOCUSABLE, atspi_state::FOCUSED, atspi_state::SHOWING, atspi_state::VISIBLE] {
            assert!(back & (1 << bit) != 0, "back button: state {bit}");
        }
        let search = t.nodes[1].state_mask();
        assert!(search & (1 << atspi_state::EDITABLE) != 0 && search & (1 << atspi_state::FOCUSED) == 0);
        let del = t.nodes[3].state_mask();
        assert!(del & (1 << atspi_state::ENABLED) == 0 && del & (1 << atspi_state::FOCUSABLE) == 0, "a disabled control is neither enabled nor focusable");
    }

    #[test]
    fn json_round_trips() {
        let t = Tree::from_focus_manager("sankasi-files", "Files", &fm());
        let back = Tree::from_json(&t.to_json()).unwrap();
        assert_eq!(back, t);
        let v: serde_json::Value = serde_json::from_str(&t.to_json()).unwrap();
        assert_eq!(v["role"], 75);
        assert_eq!(v["children"][0]["role"], 43);
        assert_eq!(v["children"][0]["name"], "Back");
        assert!(Tree::from_json("nope").is_none());
    }

    #[test]
    fn publish_writes_only_when_the_tree_changes_and_readers_find_it() {
        let d = tmp("pub");
        let mut p = Publisher::in_dir(&d);
        let mut f = fm();
        let t = Tree::from_focus_manager("sankasi-files", "Files", &f);
        assert!(p.publish(&t));
        assert!(!p.publish(&t), "unchanged: no write");
        f.handle_key(KEY_TAB, &Modifiers { ctrl: false, shift: false, alt: false, logo: false });
        let t2 = Tree::from_focus_manager("sankasi-files", "Files", &f);
        assert!(p.publish(&t2), "focus moved: written");
        let mut q = Publisher::in_dir(&d);
        q.publish(&Tree::from_focus_manager("sankasi-store", "Store", &fm()));
        let all = read_all(&d);
        assert_eq!(all.iter().map(|t| t.app_id.as_str()).collect::<Vec<_>>(), ["sankasi-files", "sankasi-store"]);
        assert_eq!(all[0].focused().unwrap().name, "Search");
        assert!(!d.join(".sankasi-files.json.tmp").exists(), "no temp file left");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_app_id_cannot_escape_the_directory() {
        let d = tmp("esc");
        let mut p = Publisher::in_dir(&d);
        assert!(p.publish(&Tree { app_id: "../../etc/evil".into(), window_title: String::new(), nodes: vec![], meta: Default::default() }));
        assert!(d.join(".._.._etc_evil.json").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The header `atspi-constants.h` of libatspi2.0-dev, when it is installed.
    fn header() -> Option<String> {
        let p = std::env::var_os("ATSPI_CONSTANTS_H")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/usr/include/at-spi-2.0/atspi/atspi-constants.h"));
        std::fs::read_to_string(p).ok()
    }

    /// The value of every `ATSPI_<prefix>_*` enumerator of the header (implicit values count up from the last explicit one,
    /// an alias like `ATSPI_ROLE_PUSH_BUTTON = ATSPI_ROLE_BUTTON` takes its target's value).
    fn enum_values(h: &str, prefix: &str) -> std::collections::HashMap<String, u32> {
        let mut vals = std::collections::HashMap::new();
        let mut next = 0u32;
        let marker = format!("ATSPI_{prefix}_");
        for line in h.lines() {
            let l = line.trim();
            // enumerator lines are `ATSPI_X_NAME,` or `ATSPI_X_NAME = value,`; comment lines start with `*`
            if !l.starts_with(&marker) || !l.ends_with(',') {
                continue;
            }
            let body = l.trim_end_matches(',');
            let (name, val) = match body.split_once('=') {
                Some((n, v)) => (n.trim(), Some(v.trim())),
                None => (body.trim(), None),
            };
            if let Some(v) = val {
                next = v.parse().ok().or_else(|| vals.get(v).copied()).unwrap_or(next);
            }
            vals.insert(name.to_string(), next);
            next += 1;
        }
        vals
    }

    #[test]
    fn every_role_and_state_constant_matches_the_atspi_header() {
        let Some(h) = header() else {
            eprintln!("SKIP: atspi-constants.h not installed (apt install libatspi2.0-dev)");
            return;
        };
        let roles = enum_values(&h, "ROLE");
        let states = enum_values(&h, "STATE");
        assert!(roles.len() > 60 && states.len() > 30, "parsed {} roles, {} states", roles.len(), states.len());
        use atspi_role as r;
        for (name, v) in [
            ("CHECK_BOX", r::CHECK_BOX), ("FRAME", r::FRAME), ("LABEL", r::LABEL), ("LIST", r::LIST), ("LIST_ITEM", r::LIST_ITEM),
            ("MENU_ITEM", r::MENU_ITEM), ("PAGE_TAB", r::PAGE_TAB), ("PANEL", r::PANEL), ("PUSH_BUTTON", r::PUSH_BUTTON),
            ("SLIDER", r::SLIDER), ("TERMINAL", r::TERMINAL), ("TOGGLE_BUTTON", r::TOGGLE_BUTTON), ("UNKNOWN", r::UNKNOWN), ("WINDOW", r::WINDOW),
            ("APPLICATION", r::APPLICATION), ("ENTRY", r::ENTRY), ("LINK", r::LINK), ("ALERT", r::ALERT), ("STATUS_BAR", r::STATUS_BAR), ("RADIO_BUTTON", r::RADIO_BUTTON), ("GROUPING", r::GROUPING),
            ("TABLE", r::TABLE), ("TABLE_COLUMN_HEADER", r::TABLE_COLUMN_HEADER), ("TABLE_ROW", r::TABLE_ROW),
        ] {
            assert_eq!(roles.get(&format!("ATSPI_ROLE_{name}")).copied(), Some(v), "role {name}");
        }
        use atspi_state as s;
        for (name, v) in [
            ("ACTIVE", s::ACTIVE), ("CHECKED", s::CHECKED), ("EDITABLE", s::EDITABLE), ("ENABLED", s::ENABLED),
            ("FOCUSABLE", s::FOCUSABLE), ("FOCUSED", s::FOCUSED), ("SELECTABLE", s::SELECTABLE), ("SELECTED", s::SELECTED), ("SENSITIVE", s::SENSITIVE), ("SHOWING", s::SHOWING),
            ("VISIBLE", s::VISIBLE),
        ] {
            assert_eq!(states.get(&format!("ATSPI_STATE_{name}")).copied(), Some(v), "state {name}");
        }
    }

    #[test]
    fn the_header_parser_handles_aliases_and_implicit_values() {
        let h = "typedef enum {\n    ATSPI_ROLE_INVALID,\n    ATSPI_ROLE_A,\n    ATSPI_ROLE_B,\n    ATSPI_ROLE_C = 10,\n    ATSPI_ROLE_D,\n    ATSPI_ROLE_ALIAS = ATSPI_ROLE_B,\n    ATSPI_ROLE_E,\n} X;\n   * @ATSPI_ROLE_FAKE: comment,\n";
        let v = enum_values(h, "ROLE");
        assert_eq!((v["ATSPI_ROLE_INVALID"], v["ATSPI_ROLE_A"], v["ATSPI_ROLE_B"], v["ATSPI_ROLE_C"], v["ATSPI_ROLE_D"]), (0, 1, 2, 10, 11));
        assert_eq!(v["ATSPI_ROLE_ALIAS"], 2);
        assert_eq!(v["ATSPI_ROLE_E"], 3, "after an alias the count continues from the alias");
        assert!(!v.contains_key("@ATSPI_ROLE_FAKE") && !v.contains_key("ATSPI_ROLE_FAKE"));
    }
}

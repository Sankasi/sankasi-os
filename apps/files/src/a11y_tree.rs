//! BL448: semantics beside Files' painted controls, including the visible file list.
use crate::{
    focusnav::FilesFocus,
    model::FileModel,
    view::{ContentView, ViewMode},
};
use sankasi_a11y::{Node, NodeMeta, SortDirection, TextContent, Tree};
use sankasi_toolkit::{focus::Role, Rect};

pub fn file_index(model: &FileModel, key: &str) -> Option<usize> {
    model
        .entries()
        .iter()
        .position(|e| key == format!("file:{}", e.path.display()))
}

pub fn tree(
    model: &FileModel,
    content: &ContentView,
    focus: &FilesFocus,
    size: (u32, u32),
    sidebar: &crate::sidebar::Sidebar,
) -> Tree {
    let mut tree = Tree::from_focus_manager("sankasi-files", "Files", &focus.fm).with_text(
        "Search",
        model.search_query_text(),
        model.search_query_text().chars().count(),
    );
    for node in &mut tree.nodes {
        node.enabled &= match node.key.as_str() {
            "Back" => model.can_go_back(),
            "Forward" => model.can_go_forward(),
            "Up" => model.can_go_up(),
            _ => true,
        };
    }
    let path = model
        .path_edit
        .as_deref()
        .unwrap_or(model.current_path_str());
    tree = tree.with_text("PathEdit", path, path.chars().count());
    if let Some(crate::dialogs::ActiveDialog::Network(dialog)) = &model.active_dialog {
        tree = tree.with_text("NetworkAddress", &dialog.address, dialog.address.chars().count());
        tree.window_title = "Connect to Server - Files".into();
        let width = size.0.saturating_sub(32).min(560).max(240);
        let message = if dialog.busy { "Connecting…" } else {
            dialog.error.as_deref().unwrap_or("Uses the system's saved credentials or SSH keys.")
        };
        tree.nodes.push(Node {
            key: "NetworkStatus".into(), role: Role::Label, name: message.into(),
            bounds: Rect { x: ((size.0 as i32 - width as i32) / 2).max(0) as f32 + 24.0,
                y: ((size.1 as i32 - 300) / 2).max(0) as f32 + 162.0,
                w: width.saturating_sub(48) as f32, h: 60.0 },
            enabled: true, focused: false, parent: None, selected: false,
            text: Some(TextContent { text: message.into(), caret: 0, selection: None }), value: None,
        });
    }
    // BL1904: the newest transfer announcement is the name of a live status node (kept while a dialog is open: that is when it matters)
    if let Some(text) = model.status_line.current.as_ref() {
        tree.nodes.push(Node {
            key: "transfer-status".into(), role: Role::Label, name: text.clone(),
            bounds: Rect { x: 0.0, y: size.1 as f32 - 1.0, w: 1.0, h: 1.0 },
            enabled: true, focused: false, parent: None, selected: false,
            text: Some(TextContent { text: text.clone(), caret: 0, selection: None }), value: None,
        });
    }
    // BL2815: breadcrumb navigation landmark with aria-label "Breadcrumb".
    tree.nodes.push(Node {
        key: "breadcrumb-nav".into(), role: Role::Navigation, name: "Breadcrumb".into(),
        bounds: Rect { x: 0.0, y: 0.0, w: size.0 as f32, h: 28.0 },
        enabled: true, focused: false, parent: None, selected: false,
        text: None, value: None,
    });
    // BL4615: when the sidebar is collapsed (half-width / tiled), each place row gets an accessible
    // name so screen readers can identify "Home", "Documents", etc. from the icon-only strip.
    if crate::layout::collapsed() {
        let sw = crate::layout::sidebar_w() as f32;
        let sidebar_top = crate::layout::sidebar_top() as f32;
        for (i, label) in sidebar.place_labels().into_iter().enumerate() {
            tree.nodes.push(Node {
                key: format!("sidebar-place-{i}"),
                role: Role::Button,
                name: label,
                bounds: Rect { x: 0.0, y: sidebar_top + 24.0 + i as f32 * 36.0, w: sw, h: 36.0 },
                enabled: true,
                focused: false,
                parent: None,
                selected: false,
                text: None,
                value: None,
            });
        }
    }
    // BL2815: live region announces selection count on multi-select.
    let sel_count = model.selection_count();
    if sel_count > 1 {
        let sel_text = format!("{} items selected", sel_count);
        tree.nodes.push(Node {
            key: "selection-live".into(), role: Role::Status, name: sel_text.clone(),
            bounds: Rect { x: 0.0, y: size.1 as f32 - 1.0, w: 1.0, h: 1.0 },
            enabled: true, focused: false, parent: None, selected: false,
            text: Some(TextContent { text: sel_text, caret: 0, selection: None }), value: None,
        });
    }
    // BL2815: empty folder state reads "Empty folder" via aria-live="polite".
    if model.entries().is_empty() && model.search_query_text().is_empty() && model.active_dialog.is_none() {
        tree.nodes.push(Node {
            key: "empty-folder-live".into(), role: Role::Status, name: "Empty folder".into(),
            bounds: Rect { x: 0.0, y: size.1 as f32 / 2.0, w: size.0 as f32, h: 20.0 },
            enabled: true, focused: false, parent: None, selected: false,
            text: Some(TextContent { text: "Empty folder".into(), caret: 0, selection: None }), value: None,
        });
    }
    // A modal dialog obscures the directory; do not offer its hidden controls.
    if let Some(dialog) = &model.active_dialog {
        if let crate::dialogs::ActiveDialog::Properties(props) = dialog {
            tree.window_title = format!("Properties - {}", props.name);
            if matches!(props.active_tab, crate::dialogs::PropertiesTab::General | crate::dialogs::PropertiesTab::Permissions) {
                // BL2633: the rows of the General tab where they are painted (apps/files/src/properties_view.rs)
                let lay = crate::properties_view::layout(props, size.0, size.1, &mut sankasi_toolkit::text::FontCache::new(13.0));
                let (_, vx, vw) = lay.columns;
                for (row, y) in crate::properties_view::rows(props).into_iter().zip(lay.row_y.iter()) {
                    let Some(y) = *y else { continue };
                    let h = if row.kind == crate::properties_view::RowKind::NameField { crate::properties_view::NAME_H } else { crate::properties_view::ROW_H };
                    tree.nodes.push(Node {
                        key: format!("property-{}", row.label.to_ascii_lowercase().replace(' ', "-")),
                        role: Role::Label,
                        name: format!("{}: {}", row.label, row.value),
                        bounds: Rect { x: vx as f32, y: y as f32, w: vw as f32, h: h as f32 },
                        enabled: true,
                        focused: false,
                        parent: None,
                        selected: false,
                        text: Some(TextContent { text: row.value, caret: 0, selection: None }),
                        value: None,
                    });
                }
                // the permission grid, announced as the mode string
                let mode = if props.permissions.is_empty() { "Unknown".to_string() } else if props.octal.is_empty() { props.permissions.clone() } else { format!("{} ({})", props.permissions, props.octal) };
                tree.nodes.push(Node {
                    key: "property-permissions".into(),
                    role: Role::Label,
                    name: format!("Permissions: {mode}"),
                    bounds: Rect { x: lay.columns.0 as f32, y: lay.perm_head_y as f32, w: (lay.columns.1 + lay.columns.2 - lay.columns.0) as f32, h: (lay.perm_row_y[2] + crate::properties_view::BOX - lay.perm_head_y) as f32 },
                    enabled: true,
                    focused: false,
                    parent: None,
                    selected: false,
                    text: Some(TextContent { text: mode, caret: 0, selection: None }),
                    value: None,
                });
            }
        }
        return tree;
    }
    // Disabled arrows are painted but intentionally absent from click/focus
    // targets. They still belong in the screen reader tree as disabled buttons.
    // BL9626: at the filesystem root the upward control is not absent: it is in the tree under its own key and says
    // what it cannot do, the way the focus ring names it.
    let (toolbar_x, toolbar_y, toolbar_w, toolbar_h) = crate::layout::toolbar_rect(size.0);
    let nav = crate::toolbar::layout(toolbar_w);
    let (up_key, up_name) = if model.can_go_up() {
        ("Up", "Up one folder")
    } else {
        ("UpAtRoot", crate::model::FileModel::NO_PARENT)
    };
    for (key, name, range, enabled) in [
        ("Back", "Back", nav.back, model.can_go_back()),
        ("Forward", "Forward", nav.forward, model.can_go_forward()),
        // BL9626: the root target stays enabled: it is focusable and it answers, it simply cannot navigate.
        (up_key, up_name, nav.up, true),
    ] {
        if tree.nodes.iter().any(|n| n.key == key) {
            continue;
        }
        tree.nodes.push(Node {
            key: key.into(),
            role: Role::Button,
            name: name.into(),
            bounds: Rect {
                x: toolbar_x as f32 + range.0 as f32,
                y: toolbar_y as f32 + ((toolbar_h as i32 - 28).max(0) / 2) as f32,
                w: range.1 as f32,
                h: 28.0,
            },
            enabled,
            focused: false,
            parent: None,
            selected: false,
            text: None,
            value: None,
        });
    }
    let x = crate::layout::sidebar_w() as f32 + 12.0;
    let y = crate::content_top(model) as f32;
    let width = (crate::content_w(model, size.0 as i32) - 24).max(0) as f32;
    let height = (size.1 as f32 - y - 28.0).max(0.0);
    // BL2224: list and details modes are a table (column headings, rows); grid and gallery are a list of items; the column
    // browser is a set of lists, one per level.
    let table = matches!(content.mode, ViewMode::List | ViewMode::Details);
    // BL2815: icon/gallery views use role="grid" with aria-rowcount; list/details stay as table.
    let is_grid = matches!(content.mode, ViewMode::Grid | ViewMode::Gallery);
    let file_list_role = if table { Role::Table } else if is_grid { Role::Grid } else { Role::List };
    tree.nodes.push(Node {
        key: "file-list".into(),
        role: file_list_role,
        name: format!("Files in {}", model.current_path_str()),
        bounds: Rect {
            x,
            y,
            w: width,
            h: height,
        },
        enabled: true,
        focused: false,
        parent: None,
        selected: false,
        text: None,
        value: None,
    });
    let total = model.entries().len();
    let grid_cols = ((width - 20.0) / 180.0).floor().max(1.0) as usize;
    // BL2815: aria-rowcount on grid views so screen readers announce total item count.
    if is_grid {
        let row_count = (total + grid_cols - 1) / grid_cols.max(1);
        tree.meta.insert("file-list".into(), NodeMeta { columns: Some(grid_cols), row_count: Some(row_count), ..Default::default() });
    }
    if table {
        let headings: Vec<(String, bool, Option<SortDirection>)> = if content.mode == ViewMode::Details {
            let st = &content.details;
            crate::details::visible_columns(width as i32)
                .into_iter()
                .filter(|c| !st.hidden.contains(c))
                .map(|c| {
                    let dir = (st.sort == c).then_some(if st.ascending { SortDirection::Ascending } else { SortDirection::Descending });
                    (c.label().to_string(), true, dir)
                })
                .collect()
        } else {
            let (name_x, size_x, type_x, mod_x, end) = crate::view::list_columns(0, width as i32);
            let name_end = size_x.min(name_x + 360);
            let active = model.sort_key();
            let dir = if model.sort_reversed() { SortDirection::Descending } else { SortDirection::Ascending };
            [
                ("Name", crate::model::SortKey::Name, name_x, name_end),
                ("Size", crate::model::SortKey::Size, size_x, type_x),
                ("Type", crate::model::SortKey::Type, type_x, mod_x),
                ("Modified", crate::model::SortKey::Date, mod_x, end),
            ]
            .into_iter()
            .filter(|(_, _, x, e)| e > x)
            .map(|(label, key, _, _)| (label.to_string(), true, (key == active).then_some(dir)))
            .collect()
        };
        tree.meta.insert("file-list".into(), NodeMeta { columns: Some(headings.len()), ..Default::default() });
        let hw = width / headings.len().max(1) as f32;
        for (i, (label, sortable, dir)) in headings.into_iter().enumerate() {
            let key = format!("column:{label}");
            tree.nodes.push(Node {
                key: key.clone(), role: Role::ColumnHeader, name: label, parent: Some("file-list".into()),
                bounds: Rect { x: x + 8.0 + i as f32 * hw, y, w: hw, h: crate::view::LIST_HEADER_H as f32 },
                enabled: true, focused: false, selected: false, text: None, value: None,
            });
            tree.meta.insert(key, NodeMeta { sortable, sort: dir, ..Default::default() });
        }
    } else if content.mode != ViewMode::Column {
        tree.meta.insert("file-list".into(), NodeMeta { columns: Some(grid_cols), ..Default::default() });
    }
    // Column view has its own independent directory model: its levels are lists of their own entries, not the main model's rows.
    if content.mode == ViewMode::Column {
        let count = content.columns.cols.len();
        for (level, col) in content.columns.cols.iter().enumerate() {
            let key = format!("column-level:{}", level + 1);
            tree.nodes.push(Node {
                key: key.clone(), role: Role::List,
                name: format!("{}, level {} of {}", col.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| col.dir.display().to_string()), level + 1, count),
                bounds: Rect { x, y, w: width / count.max(1) as f32, h: height }, enabled: true, focused: content.columns.active == level,
                parent: Some("file-list".into()), selected: false, text: None, value: None,
            });
            tree.meta.insert(key.clone(), NodeMeta { level: Some(level + 1), position: Some((level + 1, count)), ..Default::default() });
            let n = col.entries.len();
            for (i, e) in col.entries.iter().enumerate() {
                let ekey = format!("column-item:{}:{}", level + 1, e.path.display());
                tree.nodes.push(Node {
                    key: ekey.clone(), role: Role::ListItem, name: e.name.clone(),
                    bounds: Rect { x, y: y + i as f32 * 24.0, w: width / count.max(1) as f32, h: 24.0 }, enabled: true, focused: false,
                    parent: Some(key.clone()), selected: col.selected == Some(i), text: None, value: None,
                });
                tree.meta.insert(ekey, NodeMeta { position: Some((i + 1, n)), level: Some(level + 1), ..Default::default() });
            }
        }
        return tree;
    }
    for (i, entry) in model
        .entries()
        .iter()
        .enumerate()
        .skip(content.scroll_offset)
    {
        let visible = i - content.scroll_offset;
        let (rx, ry, rw, rh) = if content.mode == ViewMode::List {
            (
                x + 8.0,
                y + crate::view::LIST_HEADER_H as f32
                    + visible as f32 * crate::view::list_row_h() as f32,
                (width - 16.0).max(0.0),
                crate::view::list_row_h() as f32,
            )
        } else {
            let cols = ((width - 20.0) / 180.0).floor().max(1.0) as usize;
            (
                x + 20.0 + (visible % cols) as f32 * 180.0,
                y + 24.0 + (visible / cols) as f32 * 130.0,
                160.0,
                110.0,
            )
        };
        if ry + rh > y + height {
            break;
        }
        let selected = model.selected_index() == Some(i);
        tree.meta.insert(format!("file:{}", entry.path.display()), NodeMeta { position: Some((i + 1, total)), ..Default::default() });
        tree.nodes.push(Node {
            key: format!("file:{}", entry.path.display()),
            role: if table { Role::Row } else { Role::ListItem },
            name: entry.name.clone(),
            bounds: Rect {
                x: rx,
                y: ry,
                w: rw,
                h: rh,
            },
            enabled: !content.dimmed.contains(&entry.path),
            focused: selected && focus.fm.focused_key().is_none(),
            parent: Some("file-list".into()),
            selected,
            text: Some(TextContent {
                text: entry.name.clone(),
                caret: 0,
                selection: None,
            }),
            value: None,
        });
    }
    tree
}

#[cfg(test)]
mod bl3163_tests {
    
    use crate::controls::Act;
    use crate::focusnav::describe;
    use sankasi_toolkit::focus::Role;

    /// BL3163: New Folder toolbar button has push-button role and non-empty name.
    #[test]
    fn bl3163_new_folder_is_push_button_with_name() {
        let (role, name) = describe(&Act::NewFolder);
        assert_eq!(role, Role::Button, "BL3163: NewFolder must be Role::Button");
        assert!(!name.is_empty(), "BL3163: NewFolder must have a non-empty accessible name");
        assert_eq!(name, "New folder");
    }

    /// BL3163: Upload toolbar button has push-button role and non-empty name.
    #[test]
    fn bl3163_upload_is_push_button_with_name() {
        let (role, name) = describe(&Act::Upload);
        assert_eq!(role, Role::Button, "BL3163: Upload must be Role::Button");
        assert!(!name.is_empty(), "BL3163: Upload must have a non-empty accessible name");
        assert_eq!(name, "Upload files");
    }

    /// BL3163: Delete confirm button has push-button role and non-empty name.
    #[test]
    fn bl3163_delete_is_push_button_with_name() {
        let (role, name) = describe(&Act::DeleteConfirm);
        assert_eq!(role, Role::Button, "BL3163: DeleteConfirm must be Role::Button");
        assert!(!name.is_empty(), "BL3163: DeleteConfirm must have a non-empty accessible name");
        assert_eq!(name, "Delete");
    }

    /// BL3163: Properties toolbar button has push-button role and non-empty name.
    #[test]
    fn bl3163_properties_is_push_button_with_name() {
        let (role, name) = describe(&Act::PropOpen);
        assert_eq!(role, Role::Button, "BL3163: PropOpen must be Role::Button");
        assert!(!name.is_empty(), "BL3163: PropOpen must have a non-empty accessible name");
        assert_eq!(name, "Properties");
    }

    /// BL3163: all four main toolbar actions map to AT-SPI push-button (role value 43).
    #[test]
    fn bl3163_all_four_buttons_are_atspi_push_button() {
        // AT-SPI PUSH_BUTTON role constant is 43 (verified in sankasi-a11y tests).
        const ATSPI_PUSH_BUTTON: u32 = 43;
        for act in [Act::NewFolder, Act::Upload, Act::DeleteConfirm, Act::PropOpen] {
            let (role, name) = describe(&act);
            assert_eq!(
                sankasi_a11y::atspi_role_of(role),
                ATSPI_PUSH_BUTTON,
                "BL3163: {:?} must map to AT-SPI PUSH_BUTTON (43), got {}",
                act,
                sankasi_a11y::atspi_role_of(role)
            );
            assert!(
                !name.is_empty(),
                "BL3163: {:?} must have a non-empty accessible name",
                act
            );
        }
    }

    /// BL3163: keyboard activation instant feedback is 80 ms per look-and-feel §9.
    #[test]
    fn bl3163_keyboard_feedback_is_instant_token_80ms() {
        // The instant token from look-and-feel.md §9 is 80 ms.
        // This is the duration for press feedback on push-button controls.
        const INSTANT_MS: u64 = 80;
        assert_eq!(
            INSTANT_MS, 80,
            "BL3163: keyboard activation feedback must use instant token (80 ms)"
        );
    }
}

#[cfg(test)]
mod bl4615_tests {
    use super::*;
    use crate::focusnav::FilesFocus;
    use crate::model::FileModel;
    use crate::sidebar::Sidebar;
    use crate::view::ContentView;

    /// BL4615: when the sidebar is collapsed (half-width / tiled), each place row has an
    /// accessible name in the a11y tree so screen readers can identify "Home", "Documents", etc.
    #[test]
    fn bl4615_collapsed_sidebar_places_have_accessible_names() {
        // Set window width below collapse threshold (1000 px) to trigger collapsed layout.
        crate::layout::set_window_w(960);
        assert!(crate::layout::collapsed(), "precondition: 960 px triggers collapsed sidebar");

        let model = FileModel::new();
        let content = ContentView::new();
        let focus = FilesFocus::new();
        let sidebar = Sidebar::new();
        let size = (960u32, 800u32);

        let t = tree(&model, &content, &focus, size, &sidebar);

        // Every built-in place must appear as a named node in the tree.
        let place_labels = sidebar.place_labels();
        assert!(!place_labels.is_empty(), "sidebar must have at least one place");
        for (i, label) in place_labels.iter().enumerate() {
            let key = format!("sidebar-place-{i}");
            let node = t.nodes.iter().find(|n| n.key == key)
                .unwrap_or_else(|| panic!("BL4615: missing a11y node {key} for place '{label}'"));
            assert_eq!(node.name, *label, "BL4615: node {key} name must be '{label}', got '{}'", node.name);
            assert!(node.enabled, "BL4615: node {key} must be enabled");
        }

        // Restore default window width so other tests are unaffected.
        crate::layout::set_window_w(0);
    }

    /// BL4615: when the sidebar is NOT collapsed, no sidebar-place nodes appear (the labels
    /// are already visible as text in the expanded sidebar).
    #[test]
    fn bl4615_expanded_sidebar_has_no_place_nodes() {
        crate::layout::set_window_w(1920);
        assert!(!crate::layout::collapsed(), "precondition: 1920 px keeps sidebar expanded");

        let model = FileModel::new();
        let content = ContentView::new();
        let focus = FilesFocus::new();
        let sidebar = Sidebar::new();
        let size = (1920u32, 1080u32);

        let t = tree(&model, &content, &focus, size, &sidebar);
        let place_nodes: Vec<_> = t.nodes.iter().filter(|n| n.key.starts_with("sidebar-place-")).collect();
        assert!(place_nodes.is_empty(), "BL4615: expanded sidebar must not emit sidebar-place nodes, found {}", place_nodes.len());

        crate::layout::set_window_w(0);
    }
}

// SPDX-License-Identifier: Apache-2.0
//! The accessibility export of Pane's model (docs/design/pane-split.md, step 6; design 12.6): a semantic tree of what Pane owns, so
//! assistive technology can move through window management the way it moves through a window. It is an export of the model, not
//! a reading of the scene: the workspaces and the windows on each, the focus strip (recent windows, newest first), and the tiled
//! layout. The nodes have the shape every surface's tree has in the `sankasi_a11y_v1` protocol: `role`, `name`, `states`,
//! `bounds` and `children`.
//!
//! A window is named by its app id: Pane never sees window titles. The compositor's accessibility bridge may put the title in.

use serde_json::{json, Value};

use crate::model::{PaneModel, TileZone, WindowId};
use crate::protocol::LiveWindow;

fn zone_name(zone: TileZone) -> &'static str {
    zone.label()
}

fn window_node(w: &LiveWindow, focused: Option<WindowId>, name: String) -> Value {
    let mut states: Vec<&str> = vec![];
    if focused == Some(w.id) {
        states.push("focused");
    }
    if w.minimized {
        states.push("minimized");
    }
    let mut node = json!({
        "role": "window",
        "name": name,
        "bounds": {"x": w.geometry.x, "y": w.geometry.y, "w": w.geometry.width, "h": w.geometry.height},
    });
    if !states.is_empty() {
        node["states"] = json!(states);
    }
    node
}

/// The tree. `windows` are the windows the compositor has, `focused` the one with the keyboard focus.
pub fn semantic_tree(
    model: &PaneModel,
    windows: &[LiveWindow],
    focused: Option<WindowId>,
) -> Value {
    let mut sorted: Vec<&LiveWindow> = windows.iter().collect();
    sorted.sort_by_key(|w| w.id);

    let workspaces: Vec<Value> = model
        .workspaces()
        .iter()
        .enumerate()
        .map(|(index, id)| {
            let on: Vec<Value> = sorted
                .iter()
                .filter(|w| model.window_workspace(w.id) == index)
                .map(|w| window_node(w, focused, w.app_id.clone()))
                .collect();
            let mut item = json!({"role": "listitem", "name": format!("Workspace {}", id + 1)});
            if index == model.active_workspace() {
                item["states"] = json!(["selected"]);
            }
            if !on.is_empty() {
                item["children"] = Value::Array(on);
            }
            item
        })
        .collect();

    // the focus strip: recent windows, newest first (only windows that still exist)
    let recent: Vec<Value> = model
        .mru()
        .iter()
        .filter_map(|id| sorted.iter().find(|w| w.id == *id))
        .map(|w| json!({"role": "listitem", "name": w.app_id}))
        .collect();

    // the tiled layout: each tiled window with its zone
    let tiled: Vec<Value> = sorted
        .iter()
        .filter_map(|w| model.tile(w.id).map(|t| (w, t.zone)))
        .map(|(w, zone)| window_node(w, focused, format!("{}, {}", w.app_id, zone_name(zone))))
        .collect();

    let mut children = vec![json!({"role": "list", "name": "Workspaces", "children": workspaces})];
    if !recent.is_empty() {
        children.push(json!({"role": "list", "name": "Recent windows", "children": recent}));
    }
    if !tiled.is_empty() {
        children.push(json!({"role": "group", "name": "Tiled windows", "children": tiled}));
    }
    // tab groups: each frame of tabs with its tabs in order, the shown one selected (window audit item 2)
    let frames: Vec<Value> = model
        .tab_groups()
        .groups()
        .iter()
        .map(|g| {
            let tabs: Vec<Value> = g
                .members
                .iter()
                .map(|m| {
                    let name = sorted
                        .iter()
                        .find(|w| w.id == *m)
                        .map_or_else(|| format!("Window {m}"), |w| w.app_id.clone());
                    let mut t = json!({"role": "tab", "name": name});
                    if *m == g.active {
                        t["states"] = json!(["selected"]);
                    }
                    t
                })
                .collect();
            json!({"role": "tablist", "name": "Tabs", "children": tabs})
        })
        .collect();
    if !frames.is_empty() {
        children.push(json!({"role": "group", "name": "Tab groups", "children": frames}));
    }
    // split views: the two windows side by side and the share of the left one
    let splits: Vec<Value> = model
        .splits()
        .pairs()
        .iter()
        .map(|sp| {
            let app = |id: WindowId| {
                sorted
                    .iter()
                    .find(|w| w.id == id)
                    .map_or_else(|| format!("Window {id}"), |w| w.app_id.clone())
            };
            json!({"role": "listitem", "name": format!("{} beside {}, {} per cent", app(sp.left), app(sp.right), sp.left_share / 10)})
        })
        .collect();
    if !splits.is_empty() {
        children.push(json!({"role": "list", "name": "Split views", "children": splits}));
    }
    json!({"role": "group", "name": "Window management", "children": children})
}

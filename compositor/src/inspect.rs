//! DG15 and DG16: what an inspection of the screen reports (sankasi_inspector_v1, protocols/sankasi-a11y-v1.xml).
//!
//! - **Every window is reachable** from each of the three ways in: the window list holds every window (an app's
//!   main windows and their dialogs alike, each with `parent`, `children` and `main`), `focused_window` is the one
//!   with the keyboard, and `main_window` is that window's top-level ancestor, from which its dialogs are reached
//!   through `children`. A window is never left out for being a dialog, minimised or on another workspace.
//! - **Bands that do not composite alone are marked:** a shell band (top bar, dock, a widget layer ...) whose
//!   pixels are not all opaque shows what is under it, so its own frame is not what is on the screen;
//!   `composites_alone` is false and `why` says so. A band whose pixels the compositor does not hold (a dmabuf) is
//!   marked too, as unknown.
//! - **Every surface's tree, or its word that it has none:** `a11y` is `{"tree": ...}`, `{"none": reason}` or
//!   `{"undeclared": true}` (a gap: the surface said neither).
//! - **Depth and breadth are bounded separately:** a tree keeps `max_depth` levels under its root and `max_breadth`
//!   children per node; a cut node says how many levels (`more_depth`) or children (`more_children`) were left out,
//!   and the report says which bound cut (`cut_depth`, `cut_breadth`).
//! - **Two identical frames are ambiguous:** each report carries a key of everything on the screen (each window's
//!   and band's place, last buffer commit and tree, the focus); the same key as the inspector's last report gives
//!   `change: "ambiguous"`, because an action that has not taken effect yet and one with no visible effect look the
//!   same from here.
//! - **Two windows with one frame are ambiguous too:** each visible window lists `same_frame_as` (the others with
//!   exactly its frame) and the report lists the groups in `ambiguous_windows`; none is picked for the caller.
//!
//! The model only: wayland_socket gathers the parents, trees and inspectors and calls `report`.
use crate::state::{ClientBufferPixels, CompositorState, ShellSurfaceId, WindowId};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};

/// The largest tree a surface may give (protocol: at most 4 MiB).
pub const MAX_TREE_BYTES: usize = 4 << 20;

/// What a surface said about its accessibility tree.
#[derive(Debug, Clone, PartialEq)]
pub enum A11y {
    Tree(Value),
    /// a tree as the client sent it, parsed (by the decode helper, CG6) only when someone inspects
    Given(Vec<u8>),
    None(String),
    Undeclared,
}

impl A11y {
    /// A tree from the bytes a client sent: a JSON object within the size limit, parsed out of process by the
    /// decode helper (CG6: the compositor parses no JSON text itself), else undeclared.
    pub fn from_bytes(b: &[u8]) -> A11y {
        if b.len() > MAX_TREE_BYTES {
            return A11y::Undeclared;
        }
        match crate::decode::json_value("accessibility tree", b) {
            Ok(v) if v.is_object() => A11y::Tree(v),
            _ => A11y::Undeclared,
        }
    }

    /// A given tree parsed; anything else as it is.
    pub fn parsed(&self) -> A11y {
        match self {
            A11y::Given(b) => A11y::from_bytes(b),
            a => a.clone(),
        }
    }
}

/// How deep and how wide each tree is kept, separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    /// levels kept below the root (0: the root only)
    pub max_depth: u32,
    /// children kept per node (at least 1)
    pub max_breadth: u32,
}

/// What the compositor's Wayland side knows about the surfaces: each window's parent (xdg_toplevel.set_parent)
/// and each surface's tree. A popup's geometry is relative to its immediate parent; it is not a WindowState.
#[derive(Debug, Default, Clone)]
pub struct Surfaces {
    pub parents: HashMap<WindowId, WindowId>,
    pub windows: HashMap<WindowId, A11y>,
    pub bands: HashMap<ShellSurfaceId, A11y>,
    pub popups: HashMap<WindowId, Popup>,
}

/// An xdg_popup in the window list: its parent and its position relative to that parent's window geometry.
#[derive(Debug, Clone, PartialEq)]
pub struct Popup {
    pub parent: WindowId,
    pub geometry: crate::state::Rect,
}

/// `tree` cut to `b`: (the kept tree, whether depth cut anything, whether breadth did).
pub fn bound_tree(tree: &Value, b: Bounds) -> (Value, bool, bool) {
    let mut cut = (false, false);
    let v = cut_node(tree, 0, b, &mut cut);
    (v, cut.0, cut.1)
}

fn cut_node(n: &Value, depth: u32, b: Bounds, cut: &mut (bool, bool)) -> Value {
    let Some(obj) = n.as_object() else {
        return n.clone();
    };
    let mut out: Map<String, Value> = obj
        .iter()
        .filter(|(k, _)| k.as_str() != "children")
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let kids = obj
        .get("children")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if kids.is_empty() {
        return Value::Object(out);
    }
    if depth >= b.max_depth {
        cut.0 = true;
        out.insert("more_depth".into(), json!(levels(n)));
        out.insert("children_left".into(), json!(kids.len()));
        return Value::Object(out);
    }
    let keep = (b.max_breadth.max(1) as usize).min(kids.len());
    if keep < kids.len() {
        cut.1 = true;
        out.insert("more_children".into(), json!(kids.len() - keep));
    }
    out.insert(
        "children".into(),
        Value::Array(
            kids[..keep]
                .iter()
                .map(|k| cut_node(k, depth + 1, b, cut))
                .collect(),
        ),
    );
    Value::Object(out)
}

/// Levels under a node (0 for a leaf).
fn levels(n: &Value) -> u32 {
    n.get("children")
        .and_then(Value::as_array)
        .map(|k| 1 + k.iter().map(levels).max().unwrap_or(0))
        .unwrap_or(0)
}

/// Whether a band's own frame is what the screen shows there: all its pixels opaque. None: no pixels held.
pub fn opaque(px: Option<&ClientBufferPixels>) -> Option<bool> {
    let p = px?;
    if p.pixels.len() < 4 {
        return None;
    }
    Some(p.pixels.as_chunks::<4>().0.iter().all(|c| c[3] == 255))
}

fn a11y_json(a: Option<&A11y>, b: Bounds, cuts: &mut (bool, bool)) -> Value {
    match a.unwrap_or(&A11y::Undeclared) {
        A11y::Tree(t) => {
            let (v, d, w) = bound_tree(t, b);
            cuts.0 |= d;
            cuts.1 |= w;
            json!({"tree": v, "cut_depth": d, "cut_breadth": w})
        }
        A11y::None(r) => json!({ "none": r }),
        A11y::Undeclared | A11y::Given(_) => json!({"undeclared": true}),
    }
}

/// The top-level ancestor of `w` (itself when it has no parent); a parent chain that loops stops where it would.
pub fn main_of(parents: &HashMap<WindowId, WindowId>, w: WindowId) -> WindowId {
    let mut cur = w;
    let mut seen = vec![w];
    while let Some(p) = parents.get(&cur).copied() {
        if seen.contains(&p) {
            break;
        }
        seen.push(p);
        cur = p;
    }
    cur
}

/// For each visible (not minimised) window whose frame is exactly another's: the ids of the others. A tool that
/// finds a window by where it is cannot tell these apart, so the report names them instead of picking one.
fn same_frame(state: &CompositorState, ids: &[WindowId]) -> HashMap<u64, Vec<u64>> {
    let mut by: BTreeMap<(i32, i32, i32, i32), Vec<u64>> = BTreeMap::new();
    for id in ids {
        let Some(w) = state.windows.get(id) else {
            continue; // popups are listed, but never enter top-level ambiguity groups
        };
        if !w.minimized {
            let g = &w.geometry;
            by.entry((g.x, g.y, g.width as i32, g.height as i32))
                .or_default()
                .push(id.0);
        }
    }
    let mut out = HashMap::new();
    for grp in by.values().filter(|g| g.len() > 1) {
        for id in grp {
            out.insert(*id, grp.iter().copied().filter(|o| o != id).collect());
        }
    }
    out
}

/// The groups of windows with one frame, each sorted, the groups by first id.
fn ambiguous_groups(twins: &HashMap<u64, Vec<u64>>) -> Vec<Vec<u64>> {
    let mut g: Vec<Vec<u64>> = twins
        .iter()
        .map(|(id, o)| {
            let mut v = o.clone();
            v.push(*id);
            v.sort_unstable();
            v
        })
        .collect();
    g.sort();
    g.dedup();
    g
}

fn rect(r: &crate::state::Rect) -> Value {
    json!({"x": r.x, "y": r.y, "w": r.width, "h": r.height})
}

/// BL5321: a window's title bar as the inspect report gives it: the rect a press must land in for the
/// compositor (or the client) to begin a drag, and `unified` — whether the client draws that row inside its
/// own geometry. `above` is the height of the strip the compositor draws over the window: 0 for a unified row
/// (the row is inside `bounds`, and a point above `bounds` is not the title bar) and for a chromeless window.
pub fn titlebar_json(ws: &crate::state::WindowState) -> Value {
    let tb = crate::ssd::titlebar_rect(ws);
    let unified = crate::ssd::unified(ws);
    json!({
        "rect": rect(&tb),
        "unified": unified,
        "above": if unified || !ws.chrome || ws.fullscreen { 0 } else { tb.height },
        "centre": [tb.x + (tb.width as i32 / 2), tb.y + (tb.height as i32 / 2)],
    })
}

/// A popup's output bounds: each popup's position is relative to its immediate parent's window geometry. A parent
/// loop stops where it would, like main_of; a missing ancestor leaves the accumulated popup-relative bounds.
fn popup_bounds(state: &CompositorState, s: &Surfaces, id: WindowId) -> crate::state::Rect {
    let mut out = s.popups[&id].geometry;
    let mut cur = id;
    let mut seen = vec![id];
    while let Some(p) = s.popups.get(&cur).map(|p| p.parent) {
        if seen.contains(&p) {
            break;
        }
        seen.push(p);
        if let Some(parent) = s.popups.get(&p) {
            out.x += parent.geometry.x;
            out.y += parent.geometry.y;
        } else if let Some(parent) = state.windows.get(&p) {
            out.x += parent.geometry.x;
            out.y += parent.geometry.y;
        }
        cur = p;
    }
    out
}

/// The top-level window a popup belongs to, for its app id and title context.
fn popup_main(state: &CompositorState, s: &Surfaces, id: WindowId) -> Option<WindowId> {
    let mut parents = s.parents.clone();
    parents.extend(s.popups.iter().map(|(id, p)| (*id, p.parent)));
    let main = main_of(&parents, id);
    state.windows.contains_key(&main).then_some(main)
}

/// BL1745: the five "Looks like" modes of a panel as published to Settings: the logical size, the scale it implies, whether it
/// is the default (the third, from the panel's PPI) and whether it is the one in use.
pub fn looks_like_json(native: (u32, u32), mm: Option<(u32, u32)>, scale: f64) -> Vec<serde_json::Value> {
    crate::output::looks_like::modes(native, mm)
        .iter()
        .map(|m| json!({"width": m.width, "height": m.height, "scale": m.scale, "default": m.default, "selected": (m.scale - scale).abs() < 0.01}))
        .collect()
}

/// SC5: every output with its real connector name, mode, scale, logical size and position.
pub fn outputs_json(state: &CompositorState, ow: u32, oh: u32) -> Vec<serde_json::Value> {
    outputs_json_with(state, ow, oh, &|i| if i == state.desktop_primary_index() { crate::output::looks_like::primary_physical_mm() } else { None })
}

/// [`outputs_json`] with the physical size (mm) of output `i` given by `mm_of` (the primary's is the connector's EDID size).
pub fn outputs_json_with(state: &CompositorState, ow: u32, oh: u32, mm_of: &dyn Fn(usize) -> Option<(u32, u32)>) -> Vec<serde_json::Value> {
    if !state.outputs.is_empty() {
        state.outputs.iter().enumerate().map(|(index, o)| {
            let (pw, ph) = o.config.physical_size;
            let (lw, lh) = (
                (pw as f64 / o.config.scale) as u32,
                (ph as f64 / o.config.scale) as u32,
            );
            // BL1523: the panel's own size in mm (EDID), for the "Looks like" defaults of Settings > Display; known for the
            // primary connector only
            let known_mm = mm_of(index);
            let mm = known_mm.unwrap_or((0, 0));
            json!({
                "looks_like": looks_like_json((pw, ph), known_mm, o.config.scale),
                "name": o.config.name,
                "connector": o.config.name,
                "physical_mm_w": mm.0,
                "physical_mm_h": mm.1,
                "physical_w": pw,
                "physical_h": ph,
                "logical_w": lw,
                "logical_h": lh,
                "refresh_hz": o.config.refresh_hz,
                "scale": o.config.scale,
                "primary": index == state.desktop_primary_index(),
                "active": o.active,
                "position_x": o.position.0,
                "position_y": o.position.1,
                "mirrored": state.output_is_mirrored(index),
                "modes": state.output_modes.get(&o.config.name).map(|m| m.modes.iter().map(|(w, h, mhz)| json!({"w": w, "h": h, "hz": *mhz as f64 / 1000.0})).collect::<Vec<_>>()).unwrap_or_default(),
                "vrr_capable": state.output_modes.get(&o.config.name).is_some_and(|m| m.vrr_capable),
                "vrr_enabled": state.output_modes.get(&o.config.name).is_some_and(|m| m.vrr_enabled),
            })
        }).collect()
    } else {
        let known_mm = mm_of(0);
        vec![json!({
            "looks_like": looks_like_json(state.output.physical_size, known_mm, state.output.scale),
            "name": state.output.name,
            "connector": state.output.name,
            "physical_mm_w": known_mm.unwrap_or((0, 0)).0,
            "physical_mm_h": known_mm.unwrap_or((0, 0)).1,
            "physical_w": state.output.physical_size.0,
            "physical_h": state.output.physical_size.1,
            "logical_w": ow,
            "logical_h": oh,
            "refresh_hz": state.output.refresh_hz,
            "scale": state.output.scale,
            "primary": true,
            "active": true,
            "position_x": 0,
            "position_y": 0,
        })]
    }
}

/// The report of one inspection. `last` is the inspector's previous frame key, replaced by this one's.
pub fn report(state: &CompositorState, s: &Surfaces, b: Bounds, last: &mut Option<u64>) -> Value {
    let b = Bounds {
        max_depth: b.max_depth,
        max_breadth: b.max_breadth.max(1),
    };
    // A parent the compositor no longer has (closed first) does not count. Popups are children too, but are not
    // WindowState entries: their bounds and app identity come from Surfaces and their top-level ancestor.
    let known = |id: &WindowId| state.windows.contains_key(id) || s.popups.contains_key(id);
    let mut parents: HashMap<WindowId, WindowId> = s
        .parents
        .iter()
        .filter(|(c, p)| known(c) && known(p) && c != p)
        .map(|(c, p)| (*c, *p))
        .collect();
    parents.extend(
        s.popups
            .iter()
            .filter(|(c, p)| known(c) && known(&p.parent) && **c != p.parent)
            .map(|(c, p)| (*c, p.parent)),
    );
    let mut children: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for (c, p) in &parents {
        children.entry(p.0).or_default().push(c.0);
    }
    let mut cuts = (false, false);
    let mut ids: Vec<WindowId> = state.windows.keys().copied().collect();
    ids.extend(s.popups.keys().copied());
    ids.sort_by_key(|w| w.0);
    let mut key = std::collections::hash_map::DefaultHasher::new();
    let mut windows = Vec::new();
    let twins = same_frame(state, &ids);
    // OR3: the windows the compositor does not draw or throttle because opaque windows above them cover them whole
    let occluded = crate::occlusion::compute_occluded(state);
    for id in &ids {
        let mut kids = children.get(&id.0).cloned().unwrap_or_default();
        kids.sort_unstable();
        let a = s.windows.get(id);
        let main = main_of(&parents, *id);
        if let Some(ws) = state.windows.get(id) {
            (state.portal_sheets.get(id).map(|sheet|(sheet.parent.0,sheet.modal)),
                crate::portal_sheets::blocked(state,*id)).hash(&mut key);
            (
                id.0,
                ws.geometry.x,
                ws.geometry.y,
                ws.geometry.width,
                ws.geometry.height,
                ws.client_seq,
                ws.minimized,
                crate::windows::window_workspace(state, *id),
                &ws.title,
                occluded.contains(id),
            )
                .hash(&mut key);
            // X11 has no sankasi_surface_a11y_v1 channel. Report what the compositor actually knows, rather than
            // mislabelling the window as undeclared or inventing its controls. The title and bounds are already in
            // the frame key above, so this generated metadata-only tree needs no separate hash.
            let a11y = if a.is_none() && crate::xwayland::is_x11_window(*id) {
                let tree = A11y::Tree(json!({
                    "role": "window",
                    "name": ws.title,
                    "states": [],
                    "bounds": {"x": 0, "y": 0, "w": ws.geometry.width, "h": ws.geometry.height},
                    "children": [],
                }));
                a11y_json(Some(&tree), b, &mut cuts)
            } else {
                a11y_json(a, b, &mut cuts)
            };
            // HD6: for hosted windows, report bounds at the host's client_rect origin
            // so ai-control gets correct screen coordinates for the AI pointer overlay.
            let reported_bounds = if let Some(host_id) = ws.host_id {
                if let Some(host) = state.windows.get(&host_id) {
                    let cr = crate::ssd::client_rect(host);
                    let mut g = ws.geometry;
                    g.x += cr.x;
                    g.y += cr.y;
                    rect(&g)
                } else {
                    rect(&ws.geometry)
                }
            } else {
                rect(&ws.geometry)
            };
            windows.push(json!({
                "id": id.0,
                "app_id": ws.app_id,
                "title": ws.title,
                "bounds": reported_bounds,
                "parent": parents.get(id).map(|p| p.0),
                "children": kids,
                "main": main.0,
                "focused": state.focused_window == Some(*id),
                "chrome": ws.chrome,
                // BL5321: the title bar a press must land in to drag the window, and the snap preview the
                // drag has lit so far. A capture script that guesses "28 px above the window" presses the
                // wallpaper for a window that draws its own row inside its geometry (Files, Terminal, Settings,
                // Store): no drag, no preview, and the capture scores the row as a missing feature.
                "titlebar": titlebar_json(ws),
                "snap_preview": ws.snap_preview.map(|p| format!("{:?}", p)),
                "portal_sheet": state.portal_sheets.get(id).map(|sheet| json!({"parent":sheet.parent.0,"modal":sheet.modal})),
                "input_blocked": crate::portal_sheets::blocked(state,*id),
                "minimized": ws.minimized,
                "workspace": crate::windows::window_workspace(state, *id),
                // the notification daemon's Focus mode turns on while the focused window is full-screen
                "fullscreen": ws.fullscreen,
                "demands_attention": ws.demands_attention,
                "occluded": occluded.contains(id),
                // BL1637: the window's material is a token, visible here with its cost class and degraded state
                "material": crate::inspect_fluid::material_json(state, crate::inspect_fluid::WINDOW_MATERIAL),
                "same_frame_as": twins.get(&id.0).cloned().unwrap_or_default(),
                // BL5317: the window's own motion record (what it is playing and what the open/close would play,
                // 0 ms under Reduce Motion), so a capture can be checked against it
                "motion": crate::windows::motion::motion_json_for(state, *id),
                "a11y": a11y,
            }));
        } else {
            let bounds = popup_bounds(state, s, *id);
            let top = popup_main(state, s, *id).and_then(|w| state.windows.get(&w));
            (id.0, bounds.x, bounds.y, bounds.width, bounds.height).hash(&mut key);
            windows.push(json!({
                "id": id.0,
                "kind": "popup",
                "app_id": top.map(|w| w.app_id.as_str()).unwrap_or(""),
                "title": "",
                "bounds": rect(&bounds),
                "parent": parents.get(id).map(|p| p.0),
                "children": kids,
                "main": main.0,
                "focused": false,
                "minimized": false,
                "same_frame_as": [],
                "a11y": a11y_json(a, b, &mut cuts),
            }));
        }
        if let Some(A11y::Tree(t)) = a {
            t.to_string().hash(&mut key);
        }
    }
    let focused = state
        .focused_window
        .filter(|w| state.windows.contains_key(w));
    focused.map(|w| w.0).hash(&mut key);
    let mut band_ids: Vec<ShellSurfaceId> = state
        .shell_surfaces
        .iter()
        .filter(|(_, sh)| sh.visible)
        .map(|(id, _)| *id)
        .collect();
    band_ids.sort_by_key(|i| i.0);
    let mut bands = Vec::new();
    for id in band_ids {
        let sh = &state.shell_surfaces[&id];
        (
            id.0,
            sh.geometry.x,
            sh.geometry.y,
            sh.geometry.width,
            sh.geometry.height,
            sh.buffer_seq,
            sh.texture.as_ref().map(|t| t.frame_seq),
        )
            .hash(&mut key);
        let (alone, why) = if sh.client_drawn {
            match opaque(sh.client_pixels.as_ref()) {
                Some(true) => (true, "every pixel is opaque: its frame is what the screen shows"),
                Some(false) => (
                    false,
                    "translucent: what is under it shows through, so its frame alone is not what the screen shows",
                ),
                None => (false, "unknown: the compositor holds no pixels of it to tell"),
            }
        } else {
            match sh.texture.as_ref() {
                Some(t) if t.pixels.as_chunks::<4>().0.iter().all(|c| c[3] == 255) => {
                    (true, "every pixel is opaque: its frame is what the screen shows")
                }
                Some(_) => (
                    false,
                    "translucent: what is under it shows through, so its frame alone is not what the screen shows",
                ),
                None => (false, "unknown: drawn by the compositor straight into the frame"),
            }
        };
        // the compositor's own drawing has no tree of its own: it says so
        let own = A11y::None("drawn by the compositor".into());
        let a = if sh.client_drawn {
            s.bands.get(&id)
        } else {
            Some(&own)
        };
        if let Some(A11y::Tree(t)) = a {
            t.to_string().hash(&mut key);
        }
        // DG1: each band is a separate group in the a11y tree so screen readers
        // can navigate between the top bar, dock and launcher as distinct regions.
        let kind_label = format!("{:?}", sh.kind);
        let band_a11y = a11y_json(a, b, &mut cuts);
        bands.push(json!({
            "role": "group",
            "name": kind_label,
            "id": id.0,
            "kind": kind_label,
            "namespace": sh.namespace,
            "bounds": rect(&sh.geometry),
            "client_drawn": sh.client_drawn,
            "composites_alone": alone,
            "why": why,
            "material": crate::inspect_fluid::material_json(state, crate::inspect_fluid::band_material(sh.kind, &sh.namespace)),
            "a11y": band_a11y,
        }));
    }
    // BL404: expose the same Pane workspaces used by shortcuts and the bar chooser.
    // Selection and membership must remain observable even for visually identical desktops.
    let workspace_names = state.pane.workspace_names();
    let active_workspace = state.pane.active_workspace();
    let workspace_counts = crate::workspace_mgmt::counts(state);
    workspace_names.hash(&mut key);
    active_workspace.hash(&mut key);
    workspace_counts.hash(&mut key);
    let workspaces: Vec<Value> = workspace_names.iter().enumerate().map(|(index, name)| {
        json!({"index": index, "name": name, "active": index == active_workspace,
            "windows": workspace_counts.get(index).copied().unwrap_or(0),
            "output_id": state.pane.workspace_output(index)})
    }).collect();
    let k = key.finish();
    let change = match *last {
        None => "first",
        Some(prev) if prev == k => "ambiguous",
        Some(_) => "changed",
    };
    *last = Some(k);
    let (ow, oh) = state.output.logical_size();
    // OR8 step 6: what Pane owns (workspaces and their windows, the focus strip, the tiled layout) as a tree, the way assistive
    // technology moves through window management; the export of Pane's model, not a reading of the scene
    let window_management = {
        let live: Vec<sankasi_pane::protocol::LiveWindow> = state
            .windows
            .values()
            .map(|w| sankasi_pane::protocol::LiveWindow {
                id: w.id.0,
                app_id: w.app_id.clone(),
                geometry: sankasi_pane::Rect {
                    x: w.geometry.x,
                    y: w.geometry.y,
                    width: w.geometry.width,
                    height: w.geometry.height,
                },
                minimized: w.minimized,
            })
            .collect();
        let mut tree =
            sankasi_pane::semantic_tree(&state.pane, &live, state.focused_window.map(|w| w.0));
        // the title bars' toolbars (DG-TB): each window's actions as buttons, the disabled ones marked, so a screen reader reaches what the
        // title bar draws; the keys are Super+Alt+1 to 9 and Super+Alt+0 for the "..." menu
        {
            let bars: Vec<serde_json::Value> = state
                .windows
                .values()
                .filter(|w| !w.toolbar.is_empty())
                .map(|w| {
                    let buttons: Vec<serde_json::Value> = w
                        .toolbar
                        .iter()
                        .map(|a| {
                            let name = if a.label.is_empty() { a.icon.clone() } else { a.label.clone() };
                            let mut b = json!({"role": "button", "name": name});
                            if !a.enabled {
                                b["states"] = json!(["disabled"]);
                            }
                            b
                        })
                        .collect();
                    json!({"role": "toolbar", "name": format!("{} actions", w.app_id), "children": buttons})
                })
                .collect();
            if !bars.is_empty() {
                if let Some(children) = tree["children"].as_array_mut() {
                    children.push(
                        json!({"role": "group", "name": "Title bar toolbars", "children": bars}),
                    );
                }
            }
        }
        // BL2222: the title bars' controls as named buttons, and the keyboard window menu while it is open
        if let Some(children) = tree["children"].as_array_mut() {
            let controls = crate::window_menu::titlebar_controls(state);
            if !controls.is_empty() {
                children.push(json!({"role": "group", "name": "Title bar controls", "children": controls}));
            }
            if let Some(ov) = crate::shell::overview::a11y(state) {
                children.push(ov);
            }
            if let Some(menu) = crate::window_menu::a11y(state) {
                children.push(menu);
            }
        }
        // the tile picker while it is open: one button per zone, named as the picker says it (window audit item 2)
        if state.tile_picker.is_some() {
            if let Some(children) = tree["children"].as_array_mut() {
                let zones: Vec<serde_json::Value> = sankasi_pane::TileZone::ALL
                    .iter()
                    .map(|z| json!({"role": "button", "name": format!("Tile {}", z.label())}))
                    .collect();
                children.push(json!({"role": "group", "name": "Tile zones", "children": zones}));
            }
        }
        // TS15: Focus Space affordances — entry (when a non-fullscreen window is focused) and exit
        // (when any window is in Focus Space). Stable testids so Ask Sankasi can drive them across layouts.
        {
            let in_focus_space = !state.focus_space.fullscreen_windows.is_empty();
            let has_focusable_window = state.focused_window.is_some_and(|w| {
                state
                    .windows
                    .get(&w)
                    .is_some_and(|ws| !ws.fullscreen && !ws.minimized)
            });
            if let Some(children) = tree["children"].as_array_mut() {
                let mut affordances: Vec<serde_json::Value> = Vec::new();
                if has_focusable_window {
                    affordances.push(json!({
                        "role": "button",
                        "name": "Enter Focus Space",
                        "ref_id": "ts15-focus-space-enter"
                    }));
                }
                if in_focus_space {
                    affordances.push(json!({
                        "role": "button",
                        "name": "Exit Focus Space",
                        "ref_id": "ts15-focus-space-exit"
                    }));
                }
                if !affordances.is_empty() {
                    children.push(json!({
                        "role": "group",
                        "name": "Focus Space",
                        "children": affordances
                    }));
                }
            }
        }
        let (tree, cut_depth, cut_breadth) = bound_tree(&tree, b);
        cuts.0 |= cut_depth;
        cuts.1 |= cut_breadth;
        tree
    };
    // DG12: desktop plane state for PC checks (matches desk_state.rs snapshot format)
    let desktop_plane = json!({
        "held": crate::shell_clients::DESKTOP_HELD.load(std::sync::atomic::Ordering::SeqCst),
        "desktop_surfaces": state.shell_surfaces.values().filter(|s| s.kind == crate::state::ShellKind::DesktopSurface).count(),
        "background_surfaces": state.shell_surfaces.values().filter(|s| s.kind == crate::state::ShellKind::Wallpaper).count(),
    });
    // Home's work area, when Home runs: the widget agent grids the desktop widgets inside it
    // BL378: report every output with its real connector name, physical mode,
    // refresh rate and scale so the inspect report agrees with Settings and
    // the test machine check scripts. Falls back to the legacy single-output fields when
    // the multi-output list is empty (headless tests without OutputInfo).
    let outputs_json = outputs_json(state, ow, oh);
    // WP2: the wallpaper file in use (what Settings > Wallpaper chose, as the compositor resolved it)
    let wallpaper_json = {
        let path = crate::shell::resolve_wallpaper_path();
        let resolved = std::path::Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        // `id` is what was chosen (desktop.json: `dynamic-dusk`, a slideshow pick), `resolved` the picture it came to
        // (`sk-dusk-light`); they are the same for an ordinary wallpaper
        let id = crate::shell::chosen_wallpaper_id();
        json!({"path": path, "id": id, "resolved": resolved})
    };
    // SC7: the input settings last applied live (pointer speed, tap, natural scroll, keyboard layout)
    let input_json = match &state.input_prefs {
        Some((speed, tap, natural, layout)) => json!({
            "pointer_speed": speed,
            "tap_to_click": tap,
            "natural_scroll": natural,
            "keyboard_layout": layout,
        }),
        None => serde_json::Value::Null,
    };
    // SC7: the volume OSD while it is on screen (a volume or mute key was just handled): volume percent and mute flag
    let volume_osd = match &state.volume_osd {
        Some(o) if o.at.elapsed().as_millis() < crate::state::VolumeOsd::SHOWN_MS => {
            json!({"volume": o.volume, "muted": o.muted})
        }
        _ => serde_json::Value::Null,
    };
    // The last volume / brightness OSD for 15 s after it was shown (it is only *visible* for its 2 s): a check whose key tool
    // returns late can still read what the key did. `visible` is the 2 s window.
    let last_volume_osd = match &state.volume_osd {
        Some(o) if o.at.elapsed().as_secs() < 15 => json!({
            "volume": o.volume, "muted": o.muted, "age_ms": o.at.elapsed().as_millis() as u64,
            "visible": o.at.elapsed().as_millis() < crate::state::VolumeOsd::SHOWN_MS,
        }),
        _ => serde_json::Value::Null,
    };
    let last_brightness_osd = match &state.brightness_osd {
        Some(o) if o.at.elapsed().as_secs() < 15 => json!({
            "brightness": o.brightness, "age_ms": o.at.elapsed().as_millis() as u64,
            "visible": o.at.elapsed().as_millis() < crate::state::BrightnessOsd::SHOWN_MS,
        }),
        _ => serde_json::Value::Null,
    };
    let mut primary_output = outputs_json.first().cloned().unwrap_or_else(|| {
        json!({"name": state.output.name, "w": ow, "h": oh})
    });
    if let Some(wa) = crate::windows::home_content_rect(state) {
        primary_output["work_area"] = json!({"x": wa.x, "y": wa.y, "w": wa.width, "h": wa.height});
    }
    // BL2695: load accessibility prefs once for the OSK style in the inspect data below.
    let osk_a11y = crate::accessibility::AccessibilityPrefs::load();
    let osk_style = json!({
        "animate": !osk_a11y.reduce_motion,
        "glass": !osk_a11y.high_contrast,
        "border_px": if osk_a11y.high_contrast { 2.0_f64 } else { 1.0_f64 },
        "border_token": if osk_a11y.high_contrast { "text_primary" } else { "border" },
        "speak_keys": osk_a11y.screen_reader_enabled
    });
    json!({
        "output": primary_output,
        // the frosted regions each window declared (sankasi_vibrancy_v1): who has a sidebar the compositor must draw material under
        "vibrancy": state.vibrancy.iter().map(|(id, r)| json!({"window": id.0, "regions": r.len()})).collect::<Vec<_>>(),
        "power": {"stage": state.power_stage, "dim_level": state.power_dim, "outputs_off": state.power_outputs_off},
        "outputs": outputs_json,
        // CA1: the session lock as the compositor holds it (the lock screen is drawn by the compositor itself, not a
        // client surface, so it has no band): whether it is up, for whom, how many characters are typed (never which),
        // and the line under the password field ("Wrong password...", "Please wait 4s")
        "session_lock": {
            "locked": crate::session::idle_lock::is_locked(state),
            "state": format!("{:?}", state.session_lock_state),
            "user": state.active_user,
            "typed": state.lock_prompt.dots(),
            "message": state.lock_prompt.message,
            "failed_attempts": state.failed_auth_attempts,
            // BL2221: the lock screen as a screen reader reads it (names, roles, announcements; never a password character)
            "a11y": crate::session::lock_a11y::tree(state),
            // BL5430 fix: expose whether the user picker is open so the screen-tour
            // can poll for picker=1 before capturing, instead of relying on timing.
            "picker_open": state.lock_prompt.picker.is_open(),
        },
        // BL2641: the shortcut overlay as a screen reader reads it (a dialog, a list per group, the cards as list items, the Customise link); null when it is not up
        "shortcut_overlay": crate::shortcut_overlay::a11y_tree(state),
        // BL860: the screenshot toolbar and picker, which the compositor draws itself (no band): which stage it is at, what is
        // chosen, and where the toolbar's buttons are (output pixels) so a check can click them
        "capture": crate::capture::inspect_json(state),
        // BL2693/BL2695: the on-screen keyboard's controller and its accessibility-adapted style
        "osk": json!({
            "visible": state.osk.visible(),
            "show_delay_ms": state.osk.prefs.show_delay.as_millis() as u64,
            "hide_delay_ms": state.osk.prefs.hide_delay.as_millis() as u64,
            "announcement": state.osk.announcement,
            "style": osk_style
        }),
        // BL883: a screen share in progress (the Stop button's centre) and the portal's question while one is up
        "portal_cast": crate::portal_capture_door::inspect_json(state),
        // Bounded presentation samples, so coordinator checks can measure the
        // actual animation rather than infer it from log activity.
        "motion": {
            "reduced": state.display_modes.reduced_motion || state.active_theme.motion.reduce_motion,
            // BL5317: the setting the compositor actually resolved with (CompositorState::motion_reduced, the same call the window
            // plans and the fluid tokens read), and every source of it. Reading the sources by hand once left the report claiming
            // "reduced": false while battery saver alone was on, the one reduced state the plans did honour.
            "reduced": state.motion_reduced(),
            "reduced_sources": {
                "desktop_json": state.display_modes.reduced_motion,
                "theme": state.active_theme.motion.reduce_motion,
                "battery_saver": state.battery_saver,
            },
            // BL5317 (review 2026-12-17-1401/-1453, screen 42: "Reduced-motion behaviour is unverified"): the duration the
            // window open and close resolve to under that setting, as the plans' own duration (the registry's 0 ms under
            // Reduce Motion), and what a window's open and close played for every motion token the setting substitutes.
            "window_transition_ms": crate::windows::motion::plan_for(crate::windows::motion::Kind::Open, state.motion_reduced()).duration_ms,
            "substituted_tokens": crate::inspect_fluid::motion_tokens_json(state).iter().filter(|t| t.get("substituted").and_then(|v| v.as_bool()) == Some(true)).count(),
            "reduced_duration_ms": crate::windows::motion::reduce_ms() as f64,
            "trace": state.animation_trace,
        },
        // BL1637: every motion token and, under Reduce motion, its AccessibilitySubstituted label; the surfaces' materials
        "fluid": crate::inspect_fluid::fluid_json(state),
        "windows": windows,
        "workspaces": workspaces,
        "active_workspace": active_workspace,
        "window_management": window_management,
        "ambiguous_windows": ambiguous_groups(&twins),
        "focused_window": focused.map(|w| w.0),
        "main_window": focused.map(|w| main_of(&parents, w).0),
        "bands": bands,
        "surfaces": {
            "desktop_plane": desktop_plane,
        },
        // BL5149: switcher state in the inspect socket report so tour-state.py's
        // switcher_open() can read it directly from the fast socket path instead of
        // falling back to the desk-state.json request/response protocol (which adds
        // latency and caused Alt+Tab step 45 to never detect switcher=1).
        "switcher": state.switcher.as_ref().map(|s| {
            let app = |id: &crate::state::WindowId| {
                state.windows.get(id).map(|w| w.app_id.clone()).unwrap_or_default()
            };
            json!({"order": s.order.iter().map(app).collect::<Vec<_>>(), "index": s.index})
        }),
        "input": input_json,
        "volume_osd": volume_osd,
        "last_volume_osd": last_volume_osd,
        "last_brightness_osd": last_brightness_osd,
        "wallpaper": wallpaper_json,
        // Night Light: what the display stage applies now (the eased amount: a the test machine check watches the blue gain drop)
        "night_light": {
            "temperature_k": state.display_adjust.temperature_k,
            "brightness": state.display_adjust.brightness,
            "gain": state.display_adjust.gain(),
            "identity": state.display_adjust.is_identity(),
        },
        "bounds": {"max_depth": b.max_depth, "max_breadth": b.max_breadth, "cut_depth": cuts.0, "cut_breadth": cuts.1},
        "telemetry": state.telemetry.to_json(),
        "frame": {
            "key": format!("{k:016x}"),
            "change": change,
            "note": if change == "ambiguous" {
                "nothing on the screen differs from the last report: an action in between had no visible effect, or has not had it yet"
            } else { "" },
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Value {
        // root > [a > [a1 > [a11]], b, c]
        json!({"role": "window", "children": [
            {"role": "group", "name": "a", "children": [{"role": "group", "name": "a1", "children": [{"role": "button", "name": "a11"}]}]},
            {"role": "button", "name": "b"},
            {"role": "button", "name": "c"}
        ]})
    }

    #[test]
    fn depth_and_breadth_cut_separately() {
        let (v, d, w) = bound_tree(
            &tree(),
            Bounds {
                max_depth: 1,
                max_breadth: 10,
            },
        );
        assert!(d && !w, "depth cut only");
        assert_eq!(v["children"].as_array().unwrap().len(), 3);
        assert_eq!(v["children"][0]["more_depth"], 2);
        assert!(v["children"][0].get("children").is_none());
        let (v, d, w) = bound_tree(
            &tree(),
            Bounds {
                max_depth: 10,
                max_breadth: 2,
            },
        );
        assert!(!d && w, "breadth cut only");
        assert_eq!(v["children"].as_array().unwrap().len(), 2);
        assert_eq!(v["more_children"], 1);
        assert_eq!(
            v["children"][0]["children"][0]["children"][0]["name"],
            "a11"
        );
        let (v, d, w) = bound_tree(
            &tree(),
            Bounds {
                max_depth: 0,
                max_breadth: 1,
            },
        );
        assert!(
            d && !w,
            "the root alone: its children are cut by depth, not breadth"
        );
        assert_eq!(v["children_left"], 3);
        let (_, d, w) = bound_tree(
            &tree(),
            Bounds {
                max_depth: 3,
                max_breadth: 3,
            },
        );
        assert!(!d && !w);
    }

    #[test]
    fn main_window_is_the_top_ancestor_even_in_a_loop() {
        let mut p = HashMap::new();
        p.insert(WindowId(3), WindowId(2));
        p.insert(WindowId(2), WindowId(1));
        assert_eq!(main_of(&p, WindowId(3)), WindowId(1));
        assert_eq!(main_of(&p, WindowId(1)), WindowId(1));
        p.insert(WindowId(1), WindowId(3));
        let m = main_of(&p, WindowId(3));
        assert!([1, 2, 3].contains(&m.0));
    }

    #[test]
    fn nested_popup_bounds_and_main_follow_the_parent_chain() {
        use crate::state::{OutputConfig, Rect};
        let out = OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1280, 800),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(out);
        let (top, menu, submenu) = (WindowId(1), WindowId(2), WindowId(3));
        crate::windows::add_window(
            &mut state,
            top,
            "Notes".into(),
            Rect {
                x: 100,
                y: 200,
                width: 600,
                height: 400,
            },
            "org.sankasi.notes".into(),
        );
        // add_window now centers windows; override to test popup anchoring at explicit coords.
        state.windows.get_mut(&top).unwrap().geometry = Rect {
            x: 100,
            y: 200,
            width: 600,
            height: 400,
        };
        let mut surfaces = Surfaces::default();
        surfaces.popups.insert(
            menu,
            Popup {
                parent: top,
                geometry: Rect {
                    x: 10,
                    y: 20,
                    width: 120,
                    height: 40,
                },
            },
        );
        surfaces.popups.insert(
            submenu,
            Popup {
                parent: menu,
                geometry: Rect {
                    x: 3,
                    y: 4,
                    width: 80,
                    height: 30,
                },
            },
        );
        assert_eq!(
            popup_bounds(&state, &surfaces, submenu),
            Rect {
                x: 113,
                y: 224,
                width: 80,
                height: 30,
            }
        );
        assert_eq!(popup_main(&state, &surfaces, submenu), Some(top));
    }

    #[test]
    fn a_tree_that_is_not_json_or_too_big_is_undeclared() {
        assert_eq!(A11y::from_bytes(b"{nope"), A11y::Undeclared);
        assert_eq!(A11y::from_bytes(b"[1]"), A11y::Undeclared);
        assert!(matches!(
            A11y::from_bytes(br#"{"role":"window"}"#),
            A11y::Tree(_)
        ));
        assert_eq!(
            A11y::from_bytes(&vec![b' '; MAX_TREE_BYTES + 1]),
            A11y::Undeclared
        );
    }

    #[test]
    fn the_protocol_is_the_same_file_in_the_compositor_and_the_engine() {
        assert_eq!(
            include_str!("../protocols/sankasi-a11y-v1.xml"),
            include_str!("../../crates/sankasi-ui/protocols/sankasi-a11y-v1.xml")
        );
    }

    #[test]
    fn opaque_needs_every_pixel() {
        let px = |a: u8| ClientBufferPixels {
            width: 2,
            height: 1,
            scale: 1,
            pixels: vec![0, 0, 0, 255, 0, 0, 0, a],
        };
        assert_eq!(opaque(Some(&px(255))), Some(true));
        assert_eq!(opaque(Some(&px(200))), Some(false));
        assert_eq!(opaque(None), None);
    }

    /// The report says whether each window is full-screen (the notification daemon's Focus turns on for the focused one).
    #[test]
    fn the_report_says_which_window_is_fullscreen() {
        use crate::state::{OutputConfig, Rect};
        let mut state = CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1280, 800),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        let id = WindowId(1);
        crate::windows::add_window(&mut state, id, "Player".into(), Rect { x: 0, y: 0, width: 400, height: 300 }, "org.sankasi.p".into());
        let flag = |state: &CompositorState| {
            let r = report(state, &Surfaces::default(), Bounds { max_depth: 4, max_breadth: 16 }, &mut None);
            r["windows"][0]["fullscreen"].as_bool()
        };
        assert_eq!(flag(&state), Some(false));
        state.windows.get_mut(&id).unwrap().fullscreen = true;
        assert_eq!(flag(&state), Some(true));
    }

    /// OR3: the report says which windows are covered whole by opaque windows above them (the compositor draws and
    /// throttles those no more), so a script on the desktop can see occlusion work.
    #[test]
    fn a_window_covered_whole_by_an_opaque_one_is_reported_occluded() {
        use crate::state::{OutputConfig, Rect};
        let out = OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1280, 800),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(out);
        let (below, above, beside) = (WindowId(1), WindowId(2), WindowId(3));
        let rect = |x, y, w, h| Rect {
            x,
            y,
            width: w,
            height: h,
        };
        crate::windows::add_window(
            &mut state,
            below,
            "Below".into(),
            rect(100, 100, 300, 200),
            "org.sankasi.a".into(),
        );
        crate::windows::add_window(
            &mut state,
            above,
            "Above".into(),
            rect(80, 80, 400, 300),
            "org.sankasi.b".into(),
        );
        crate::windows::add_window(
            &mut state,
            beside,
            "Beside".into(),
            rect(700, 100, 200, 200),
            "org.sankasi.c".into(),
        );
        for id in [below, above, beside] {
            state.windows.get_mut(&id).unwrap().chrome = true; // the compositor's own frame: opaque to the corners
        }
        let surfaces = Surfaces::default();
        let occ = |state: &CompositorState| -> Vec<(u64, bool)> {
            let r = report(
                state,
                &surfaces,
                Bounds {
                    max_depth: 4,
                    max_breadth: 16,
                },
                &mut None,
            );
            let mut v: Vec<(u64, bool)> = r["windows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|w| (w["id"].as_u64().unwrap(), w["occluded"].as_bool().unwrap()))
                .collect();
            v.sort();
            v
        };
        assert_eq!(
            occ(&state),
            vec![(1, true), (2, false), (3, false)],
            "only the one covered whole"
        );
        // the covering window minimised: nothing covers the one below any more
        crate::windows::minimize(&mut state, above);
        assert_eq!(occ(&state), vec![(1, false), (2, false), (3, false)]);
    }
}

// ── BL378: Inspect report real output fields tests ──────────────────────────

#[cfg(test)]
mod bl378_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, OutputId, OutputInfo};

    fn state_with_outputs(outputs: Vec<OutputInfo>) -> CompositorState {
        let primary = outputs.first().map(|o| o.config.clone()).unwrap_or(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        let mut state = CompositorState::new(primary);
        state.outputs = outputs;
        state.sync_legacy_output();
        state
    }

    #[test]
    fn bl378_report_includes_outputs_array_with_real_connector_name() {
        let outputs = vec![
            OutputInfo {
                id: OutputId(1),
                config: OutputConfig {
                    name: "card0-HDMI-A-1".into(),
                    physical_size: (3840, 2160),
                    scale: 2.0,
                    refresh_hz: 60,
                    transform: crate::output::Transform::Normal,
            ..Default::default()
        },
                position: (0, 0),
                active: true,
                primary: true,
            },
        ];
        let state = state_with_outputs(outputs);
        let surfaces = Surfaces::default();
        let bounds = Bounds { max_depth: 10, max_breadth: 50 };
        let mut last = None;
        let report = report(&state, &surfaces, bounds, &mut last);

        let outputs_arr = report["outputs"].as_array().expect("report must have outputs array");
        assert_eq!(outputs_arr.len(), 1);

        let o = &outputs_arr[0];
        assert_eq!(o["name"], "card0-HDMI-A-1", "must report real connector name, not HEADLESS-1");
        assert_eq!(o["connector"], "card0-HDMI-A-1");
    }

    #[test]
    fn bl378_report_includes_physical_mode_and_refresh() {
        let outputs = vec![
            OutputInfo {
                id: OutputId(1),
                config: OutputConfig {
                    name: "card0-DP-1".into(),
                    physical_size: (2560, 1440),
                    scale: 1.0,
                    refresh_hz: 144,
                    transform: crate::output::Transform::Normal,
            ..Default::default()
        },
                position: (0, 0),
                active: true,
                primary: true,
            },
        ];
        let state = state_with_outputs(outputs);
        let surfaces = Surfaces::default();
        let bounds = Bounds { max_depth: 10, max_breadth: 50 };
        let mut last = None;
        let report = report(&state, &surfaces, bounds, &mut last);

        let o = &report["outputs"][0];
        assert_eq!(o["physical_w"], 2560);
        assert_eq!(o["physical_h"], 1440);
        assert_eq!(o["refresh_hz"], 144, "must report real refresh rate");
        assert!((o["scale"].as_f64().unwrap() - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bl843_report_has_the_capture_state_and_the_toolbar_buttons() {
        let mut st = state_with_outputs(vec![]);
        let surfaces = Surfaces::default();
        let bounds = Bounds { max_depth: 10, max_breadth: 50 };
        let report_json = |st: &CompositorState| report(st, &surfaces, bounds, &mut None);
        assert_eq!(report_json(&st)["capture"]["stage"], "idle");
        st.capture.toolbar = true;
        st.capture.bar = Some(crate::capture::Bar::Ask { delay: 0, at: std::time::Instant::now(), record: None });
        st.capture.timer = 1;
        let r = report_json(&st);
        assert_eq!(r["capture"]["stage"], "toolbar");
        assert_eq!(r["capture"]["timer_secs"], 3);
        let b = &r["capture"]["buttons"];
        assert!(b["capture"]["w"].as_u64().unwrap() > 0 && b["region"]["h"].as_u64().unwrap() > 0, "{b}");
    }

    #[test]
    fn ca1_report_has_the_session_lock() {
        let mut state = state_with_outputs(vec![]);
        let surfaces = Surfaces::default();
        let bounds = Bounds { max_depth: 10, max_breadth: 50 };
        let mut last = None;
        let r = report(&state, &surfaces, bounds, &mut last);
        assert_eq!(r["session_lock"]["locked"], false);
        crate::session::idle_lock::lock_now(&mut state);
        state.lock_prompt.type_char('x');
        state.lock_prompt.set_message("Wrong password");
        let r = report(&state, &surfaces, bounds, &mut last);
        assert_eq!(r["session_lock"]["locked"], true);
        assert_eq!(r["session_lock"]["typed"], 1, "only the number of characters, never which");
        assert_eq!(r["session_lock"]["message"], "Wrong password");
        assert!(!r["session_lock"]["user"].as_str().unwrap().is_empty());
        assert!(!r.to_string().contains("\"x\""), "the typed character itself is not reported");
        // BL2221: and its accessibility tree is in the same report
        let tree = &r["session_lock"]["a11y"];
        assert_eq!(tree["role"], "window");
        assert!(tree.to_string().contains("Wrong password") && tree.to_string().contains("Unlock"));
    }

    #[test]
    fn bl378_report_multiple_outputs_all_have_real_fields() {
        let outputs = vec![
            OutputInfo {
                id: OutputId(1),
                config: OutputConfig {
                    name: "card0-HDMI-A-1".into(),
                    physical_size: (3840, 2160),
                    scale: 2.0,
                    refresh_hz: 60,
                    transform: crate::output::Transform::Normal,
            ..Default::default()
        },
                position: (0, 0),
                active: true,
                primary: true,
            },
            OutputInfo {
                id: OutputId(2),
                config: OutputConfig {
                    name: "card0-DP-1".into(),
                    physical_size: (1920, 1080),
                    scale: 1.0,
                    refresh_hz: 144,
                    transform: crate::output::Transform::Normal,
            ..Default::default()
        },
                position: (1920, 0),
                active: true,
                primary: false,
            },
        ];
        let state = state_with_outputs(outputs);
        let surfaces = Surfaces::default();
        let bounds = Bounds { max_depth: 10, max_breadth: 50 };
        let mut last = None;
        let report = report(&state, &surfaces, bounds, &mut last);

        let arr = report["outputs"].as_array().expect("must have outputs array");
        assert_eq!(arr.len(), 2, "must report both outputs");

        // Primary output
        assert_eq!(arr[0]["name"], "card0-HDMI-A-1");
        assert_eq!(arr[0]["physical_w"], 3840);
        assert_eq!(arr[0]["physical_h"], 2160);
        assert_eq!(arr[0]["refresh_hz"], 60);
        assert!((arr[0]["scale"].as_f64().unwrap() - 2.0).abs() < f64::EPSILON);
        assert_eq!(arr[0]["primary"], true);
        assert_eq!(arr[0]["position_x"], 0);

        // Secondary output
        assert_eq!(arr[1]["name"], "card0-DP-1");
        assert_eq!(arr[1]["physical_w"], 1920);
        assert_eq!(arr[1]["physical_h"], 1080);
        assert_eq!(arr[1]["refresh_hz"], 144);
        assert!((arr[1]["scale"].as_f64().unwrap() - 1.0).abs() < f64::EPSILON);
        assert_eq!(arr[1]["primary"], false);
        assert_eq!(arr[1]["position_x"], 1920);
    }

    #[test]
    fn bl378_report_logical_size_matches_physical_div_scale() {
        let outputs = vec![
            OutputInfo {
                id: OutputId(1),
                config: OutputConfig {
                    name: "card0-HDMI-A-1".into(),
                    physical_size: (3840, 2160),
                    scale: 2.0,
                    refresh_hz: 60,
                    transform: crate::output::Transform::Normal,
            ..Default::default()
        },
                position: (0, 0),
                active: true,
                primary: true,
            },
        ];
        let state = state_with_outputs(outputs);
        let surfaces = Surfaces::default();
        let bounds = Bounds { max_depth: 10, max_breadth: 50 };
        let mut last = None;
        let report = report(&state, &surfaces, bounds, &mut last);

        let o = &report["outputs"][0];
        assert_eq!(o["logical_w"], 1920, "3840/2 = 1920 logical");
        assert_eq!(o["logical_h"], 1080, "2160/2 = 1080 logical");
    }

    /// WP2 / SC7: the report carries the wallpaper in use and the live input settings, so a the test machine check can read them back.
    #[test]
    fn report_carries_the_night_light_state() {
        let mut state = CompositorState::new(OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        let surfaces = Surfaces::default();
        let bounds = Bounds { max_depth: 10, max_breadth: 50 };
        let mut last = None;
        let r = report(&state, &surfaces, bounds, &mut last);
        assert_eq!(r["night_light"]["identity"], true);
        assert_eq!(r["night_light"]["gain"][2], 1.0);
        state.display_adjust = crate::colour::DisplayAdjust::night_light(true);
        let r = report(&state, &surfaces, bounds, &mut last);
        assert_eq!(r["night_light"]["identity"], false);
        assert!(r["night_light"]["gain"][2].as_f64().unwrap() < 0.9, "blue gain drops when warm");
    }

    #[test]
    fn wp2_sc7_report_has_wallpaper_and_input_sections() {
        let mut state = CompositorState::new(OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        state.input_prefs = Some((0.7, true, false, "de".into()));
        let surfaces = Surfaces::default();
        let bounds = Bounds { max_depth: 10, max_breadth: 50 };
        let mut last = None;
        let r = report(&state, &surfaces, bounds, &mut last);
        assert!(r["wallpaper"].is_object() && r["wallpaper"]["path"].is_string() && r["wallpaper"]["id"].is_string() && r["wallpaper"]["resolved"].is_string());
        assert_eq!(r["input"]["pointer_speed"], 0.7);
        assert_eq!(r["input"]["tap_to_click"], true);
        assert_eq!(r["input"]["keyboard_layout"], "de");
        assert!(r["volume_osd"].is_null(), "no volume key handled yet");
        state.volume_osd = Some(crate::state::VolumeOsd { at: std::time::Instant::now(), volume: 55, muted: false, drawn: false });
        let r = report(&state, &surfaces, bounds, &mut last);
        assert_eq!(r["volume_osd"]["volume"], 55);
        assert_eq!(r["volume_osd"]["muted"], false);
        assert_eq!(r["last_volume_osd"]["volume"], 55);
        assert_eq!(r["last_volume_osd"]["visible"], true);
    }

    #[test]
    fn bl378_legacy_fallback_when_no_multi_output() {
        // When state.outputs is empty, fall back to legacy single-output fields.
        let mut state = CompositorState::new(OutputConfig {
            name: "LEGACY-OUT".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        state.outputs.clear();

        let surfaces = Surfaces::default();
        let bounds = Bounds { max_depth: 10, max_breadth: 50 };
        let mut last = None;
        let report = report(&state, &surfaces, bounds, &mut last);

        let arr = report["outputs"].as_array().expect("must have outputs array even in fallback");
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["name"], "LEGACY-OUT");
        assert_eq!(arr[0]["connector"], "LEGACY-OUT");
        assert_eq!(arr[0]["refresh_hz"], 60);
        assert_eq!(arr[0]["primary"], true);
    }

    #[test]
    fn bl378_primary_output_field_matches_first_in_array() {
        let outputs = vec![
            OutputInfo {
                id: OutputId(1),
                config: OutputConfig {
                    name: "card0-HDMI-A-1".into(),
                    physical_size: (3840, 2160),
                    scale: 2.0,
                    refresh_hz: 60,
                    transform: crate::output::Transform::Normal,
            ..Default::default()
        },
                position: (0, 0),
                active: true,
                primary: true,
            },
        ];
        let state = state_with_outputs(outputs);
        let surfaces = Surfaces::default();
        let bounds = Bounds { max_depth: 10, max_breadth: 50 };
        let mut last = None;
        let report = report(&state, &surfaces, bounds, &mut last);

        // The "output" field (legacy compat) must match the first entry in "outputs".
        assert_eq!(report["output"]["name"], report["outputs"][0]["name"]);
    }

    #[test]
    fn bl378_no_headless_name_when_real_outputs_present() {
        let outputs = vec![
            OutputInfo {
                id: OutputId(1),
                config: OutputConfig {
                    name: "card0-HDMI-A-1".into(),
                    physical_size: (3840, 2160),
                    scale: 2.0,
                    refresh_hz: 60,
                    transform: crate::output::Transform::Normal,
            ..Default::default()
        },
                position: (0, 0),
                active: true,
                primary: true,
            },
        ];
        let state = state_with_outputs(outputs);
        let surfaces = Surfaces::default();
        let bounds = Bounds { max_depth: 10, max_breadth: 50 };
        let mut last = None;
        let report = report(&state, &surfaces, bounds, &mut last);

        let report_str = serde_json::to_string(&report).unwrap();
        assert!(
            !report_str.contains("HEADLESS"),
            "report must not contain HEADLESS when real outputs are present: {}",
            report_str
        );
    }

    /// BL1745: the five Looks like modes of the spec tables, published per output through the live outputs path with the middle
    /// one marked Default (EDID fixtures: 27 inch 1080p and 4K).
    #[test]
    fn bl1745_outputs_publish_the_five_looks_like_modes_with_the_default_marked() {
        let mm27 = Some((598, 336));
        let fixtures: [((u32, u32), f64, [(u64, u64); 5], f64); 2] = [
            ((1920, 1080), 1.0, [(1600, 900), (1792, 1008), (1920, 1080), (2048, 1152), (2240, 1260)], 1.0),
            ((3840, 2160), 2.0, [(1536, 864), (1680, 945), (1920, 1080), (2560, 1440), (3008, 1692)], 2.0),
        ];
        for (native, scale, sizes, default_scale) in fixtures {
            let state = CompositorState::new(crate::state::OutputConfig { name: "DP-1".into(), physical_size: native, scale, ..Default::default() });
            let out = outputs_json_with(&state, 0, 0, &|_| mm27);
            let modes = out[0]["looks_like"].as_array().expect("looks_like is published");
            assert_eq!(modes.len(), 5);
            for (m, (w, h)) in modes.iter().zip(sizes) {
                assert_eq!((m["width"].as_u64().unwrap(), m["height"].as_u64().unwrap()), (w, h), "{native:?}");
                assert!((m["scale"].as_f64().unwrap() - native.0 as f64 / w as f64).abs() < 1e-9);
            }
            let defaults: Vec<_> = modes.iter().map(|m| m["default"].as_bool().unwrap()).collect();
            assert_eq!(defaults, vec![false, false, true, false, false], "the middle one is the Default");
            assert_eq!(modes[2]["scale"].as_f64().unwrap(), default_scale);
            // the one in use is the selected one: the default here
            let selected: Vec<_> = modes.iter().map(|m| m["selected"].as_bool().unwrap()).collect();
            assert_eq!(selected, vec![false, false, true, false, false]);
            assert_eq!(out[0]["physical_mm_w"], 598);
        }
        // a fractional mode in use selects its own card
        let state = CompositorState::new(crate::state::OutputConfig { name: "DP-1".into(), physical_size: (3840, 2160), scale: 1.5, ..Default::default() });
        let out = outputs_json_with(&state, 0, 0, &|_| mm27);
        let modes = out[0]["looks_like"].as_array().unwrap();
        assert_eq!(modes.iter().position(|m| m["selected"].as_bool().unwrap()), Some(3), "2560 x 1440 is 1.5x on 4K");
    }
}

/// BL5149: structural proof that the inspect socket report includes switcher state
/// so tour-state.py's switcher_open() can read it from the fast socket path instead
/// of falling back to the desk-state.json request/response protocol (which added
/// latency and caused Alt+Tab step 45 to never detect switcher=1).
#[cfg(test)]
mod bl5149_tests {
    #[test]
    fn bl5149_inspect_report_includes_switcher_field() {
        let src = include_str!("inspect.rs");
        // The report function must serialize state.switcher into the JSON output
        assert!(
            src.contains("\"switcher\":") && src.contains("state.switcher"),
            "BL5149: inspect report must include switcher field from state.switcher"
        );
        // The switcher field must be in the report() function, not just in comments or tests
        let report_fn = src.find("pub fn report(").expect("report function must exist");
        let after_report = &src[report_fn..];
        assert!(
            after_report.contains("\"switcher\""),
            "BL5149: switcher field must appear in the report() function body"
        );
    }
}

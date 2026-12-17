//! BL3437: the compositor's own surfaces on the accessibility bus (`sankasi-a11y`): the title-bar controls of every window (Minimise, Maximise,
//! Close and the Always on top pin), the window menu while it is open, Snap Assist's cards, the on-screen displays (volume, brightness,
//! workspace) and the session lock (the lock card and its password field). Until now these were in the inspect tree only, which Orca
//! cannot read. Everything is in screen coordinates, since the compositor is the desktop. A press from assistive technology is the click the
//! pointer would make (`apply`). Also the window registry (`registry`): where each window is on the screen, for the apps' own providers.

use crate::state::{CompositorState, WindowId};
use sankasi_a11y::origins::WindowOrigin;
use sankasi_a11y::provider::Request;
use sankasi_a11y::{Node, Tree};
use sankasi_toolkit::focus::Role;
use sankasi_toolkit::Rect as FRect;

fn frect(r: crate::state::Rect) -> FRect {
    FRect { x: r.x as f32, y: r.y as f32, w: r.width as f32, h: r.height as f32 }
}

fn node(key: String, role: Role, name: String, r: crate::state::Rect, parent: Option<&str>) -> Node {
    Node { key, role, name, bounds: frect(r), enabled: true, focused: false, text: None, parent: parent.map(str::to_string), selected: false, value: None }
}

fn title_of(ws: &crate::state::WindowState) -> String {
    if ws.title.is_empty() { ws.app_id.clone() } else { ws.title.clone() }
}

pub fn win_key(id: WindowId, what: &str) -> String {
    format!("win:{}:{what}", id.0)
}

/// The compositor's surfaces as a tree.
pub fn tree(state: &CompositorState) -> Tree {
    let mut t = Tree { app_id: "sankasi-compositor".into(), window_title: "Desktop".into(), nodes: Vec::new(), meta: Default::default() };
    let mut ids: Vec<WindowId> = state.windows.values().filter(|w| !w.minimized && !w.fullscreen && (w.chrome || crate::ssd::unified(w))).map(|w| w.id).collect();
    ids.sort_by_key(|i| i.0);
    for id in ids {
        let ws = &state.windows[&id];
        let group = format!("win:{}", id.0);
        let mut g = node(group.clone(), Role::Group, format!("{} window controls", title_of(ws)), crate::ssd::titlebar_rect(ws), None);
        g.focused = false;
        t.nodes.push(g);
        let b = crate::ssd::button_rects(ws);
        let mut min = node(win_key(id, "min"), Role::Button, "Minimise".into(), b[0], Some(&group));
        min.focused = false;
        let mut max = node(win_key(id, "max"), Role::Button, if ws.maximized { "Restore".into() } else { "Maximise".into() }, b[1], Some(&group));
        max.enabled = crate::windows::can_maximize(ws);
        max.selected = ws.maximized;
        let close = node(win_key(id, "close"), Role::Button, "Close".into(), b[2], Some(&group));
        t.nodes.extend([min, max, close]);
        let pin = crate::ssd::pin_button_rect(ws);
        if pin.width > 0 {
            let mut p = node(win_key(id, "pin"), Role::Button, "Always on top".into(), pin, Some(&group));
            p.selected = crate::windows::is_always_on_top(state, id);
            p.focused = ws.pin_focused && ws.focused;
            t.nodes.push(p);
        }
    }
    // the window menu, while it is up
    if let (Some(menu), Some(lay)) = (state.window_menu.as_ref(), crate::shell::winmenu::layout(state)) {
        if let Some(ws) = state.windows.get(&menu.window) {
            t.nodes.push(node("menu".into(), Role::List, "Window actions".into(), lay.menu, None));
            for (i, (item, rect)) in lay.rows.iter().enumerate() {
                let mut n = node(format!("menu:{i}"), Role::MenuItem, item.label(ws.maximized).to_string(), *rect, Some("menu"));
                n.enabled = crate::window_menu::enabled(state, menu.window, *item);
                n.focused = i == menu.index;
                t.nodes.push(n);
            }
        }
    }
    // Snap Assist: one button per window it offers
    if state.snap_assist.is_some() {
        for (id, r) in crate::shell::snap_assist::cards(state) {
            if let Some(ws) = state.windows.get(&id) {
                t.nodes.push(node(format!("snap:{}", id.0), Role::Button, format!("Tile {}", title_of(ws)), r, None));
            }
        }
    }
    // the on-screen displays: polite status lines
    let (ow, oh) = state.output.logical_size();
    let osd_rect = crate::state::Rect { x: (ow as i32 - crate::shell::osd::PILL_W as i32) / 2, y: oh as i32 - (crate::shell::osd::HUD_BOTTOM + crate::shell::osd::HUD_H) as i32, width: crate::shell::osd::PILL_W, height: crate::shell::osd::PILL_H };
    if let Some(v) = state.volume_osd.as_ref() {
        t.nodes.push(node("osd".into(), Role::Status, if v.muted { "Volume muted".into() } else { format!("Volume {} percent", v.volume) }, osd_rect, None));
    } else if let Some(b) = state.brightness_osd.as_ref() {
        t.nodes.push(node("osd".into(), Role::Status, format!("{} {} percent", if b.keyboard { "Keyboard backlight" } else { "Brightness" }, b.brightness), osd_rect, None));
    } else if let Some(w) = state.workspace_osd.as_ref() {
        t.nodes.push(node("osd".into(), Role::Status, format!("Workspace {} of {}", w.index + 1, w.count), osd_rect, None));
    }
    // the session lock: the card, the password field (never its text) and the line under it
    if crate::session::idle_lock::is_locked(state) {
        let screen = crate::state::Rect { x: 0, y: 0, width: ow, height: oh };
        let c = crate::shell::lock_extras_paint::card_rect(state, ow, oh, 1.0);
        let card = crate::state::Rect { x: c.0 as i32, y: c.1 as i32, width: c.2 as u32, height: c.3 as u32 };
        t.nodes.push(node("lock".into(), Role::Dialog, "Screen locked".into(), screen, None));
        let mut pw = node("lock-password".into(), Role::TextField, "Password".into(), card, Some("lock"));
        pw.focused = true;
        pw.text = Some(sankasi_a11y::TextContent { text: String::new(), caret: 0, selection: None });
        t.nodes.push(pw);
        if !state.lock_prompt.message.is_empty() {
            t.nodes.push(node("lock-message".into(), Role::Alert, state.lock_prompt.message.clone(), card, Some("lock")));
        }
    }
    t
}

/// What a request from assistive technology does: the press a pointer would make on that control.
pub fn apply(state: &mut CompositorState, req: &Request) -> bool {
    let (key, press) = match req {
        Request::Activate(k) => (k.as_str(), true),
        Request::Focus(k) => (k.as_str(), false),
        _ => return false,
    };
    if let Some(rest) = key.strip_prefix("win:") {
        let mut it = rest.split(':');
        let (Some(id), Some(what)) = (it.next().and_then(|s| s.parse::<u64>().ok()), it.next()) else { return false };
        let id = WindowId(id);
        if !state.windows.contains_key(&id) {
            return false;
        }
        if !press {
            crate::windows::set_focus(state, Some(id));
            return true;
        }
        match what {
            "min" => crate::windows::minimize(state, id),
            "max" => {
                if crate::windows::can_maximize(&state.windows[&id]) {
                    state.pending_maximize_toggle.push(id)
                }
            }
            "close" => state.pending_close_windows.push(id),
            "pin" => {
                crate::windows::toggle_always_on_top(state, id);
            }
            _ => return false,
        }
        state.wayland_dirty = true;
        return true;
    }
    if let Some(i) = key.strip_prefix("menu:").and_then(|s| s.parse::<usize>().ok()) {
        let Some(menu) = state.window_menu.as_ref() else { return false };
        let id = menu.window;
        let Some(item) = crate::window_menu::Item::ALL.get(i).copied() else { return false };
        if !press {
            if let Some(m) = state.window_menu.as_mut() {
                m.index = i;
            }
        } else {
            crate::window_menu::run(state, id, item);
        }
        state.wayland_dirty = true;
        return true;
    }
    if let Some(id) = key.strip_prefix("snap:").and_then(|s| s.parse::<u64>().ok()) {
        let id = WindowId(id);
        if let Some((_, r)) = crate::shell::snap_assist::cards(state).into_iter().find(|(w, _)| *w == id) {
            if press {
                let (x, y) = ((r.x + r.width as i32 / 2) as f64, (r.y + r.height as i32 / 2) as f64);
                crate::shell::snap_assist::pointer_button(state, true, x, y);
            }
            return true;
        }
    }
    false
}

/// Where each window is on the screen (its client area), for the registry the apps' providers read. BL5321:
/// and the rect of its title bar, so a reader (a capture script, a helper) presses the bar instead of guessing
/// a strip above the window that is the wallpaper for a window drawing its own row inside it.
pub fn registry(state: &CompositorState) -> Vec<WindowOrigin> {
    let mut v: Vec<WindowOrigin> = state
        .windows
        .values()
        .filter(|w| !w.minimized)
        .map(|w| {
            let tb = crate::ssd::titlebar_rect(w);
            let titlebar = if tb.height > 0 {
                Some(sankasi_a11y::origins::TitleBar {
                    x: tb.x,
                    y: tb.y,
                    w: tb.width,
                    h: tb.height,
                    unified: crate::ssd::unified(w),
                })
            } else {
                None
            };
            WindowOrigin {
                app_id: w.app_id.clone(),
                title: w.title.clone(),
                x: w.geometry.x,
                y: w.geometry.y,
                w: w.geometry.width,
                h: w.geometry.height,
                focused: state.focused_window == Some(w.id),
                titlebar,
                snap_preview: w.snap_preview.map(|p| format!("{:?}", p)),
            }
        })
        .collect();
    v.sort_by(|a, b| (a.app_id.as_str(), a.title.as_str(), a.x, a.y).cmp(&(b.app_id.as_str(), b.title.as_str(), b.x, b.y)));
    v
}

/// The state the main loop keeps for the bridge: the provider, when the tree was last handed over and the registry last written.
pub struct Bridge {
    lazy: sankasi_a11y::provider::Lazy,
    last_tick: std::time::Instant,
    last_registry: String,
}

impl Bridge {
    pub fn new() -> Bridge {
        Bridge { lazy: sankasi_a11y::provider::Lazy::new("sankasi-compositor"), last_tick: std::time::Instant::now() - std::time::Duration::from_secs(1), last_registry: String::new() }
    }

    /// Once a frame: the requests that came in, and (at most ten times a second) the tree and the window registry.
    pub fn tick(&mut self, state: &mut CompositorState) {
        for r in self.lazy.take_requests() {
            apply(state, &r);
        }
        if self.last_tick.elapsed() < std::time::Duration::from_millis(100) {
            return;
        }
        self.last_tick = std::time::Instant::now();
        self.lazy.publish(&tree(state));
        let reg = registry(state);
        let json = sankasi_a11y::origins::to_json(&reg);
        if json != self.last_registry {
            if let Some(p) = sankasi_a11y::origins::registry_path() {
                sankasi_a11y::origins::write(&p, &reg);
            }
            self.last_registry = json;
        }
    }
}

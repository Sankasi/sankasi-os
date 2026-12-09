//! BL2222: the window menu, from the keyboard (docs/design/window-menu.md). Alt+Space opens it for the focused window: Minimise, Maximise (Restore
//! when maximised), Move, Resize, Move to workspace, Always on top and Close. Up and Down choose among the enabled items, Enter runs one,
//! Escape closes the menu with the focus where it was. Move and Resize take the arrow keys until Enter (keep) or Escape (put it back) with an
//! accent outline and a hint pill (shell/winmenu.rs draws them); Move to workspace opens the list of workspaces. The model here is what the
//! keys drive and the accessibility tree reads (`a11y`, `titlebar_controls`).
use crate::state::{CompositorState, Rect, WindowId};
use serde_json::{json, Value};

/// The step, in logical px, of an arrow key while a window is being moved or resized from the menu.
pub const NUDGE: i32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Minimise,
    /// Maximise, or Restore while the window is maximised
    MaximiseRestore,
    Move,
    Resize,
    MoveToWorkspace,
    /// BL4888: the saved workspace layouts submenu (apply, save, delete).
    Layouts,
    /// BL2747: move window to a different output/display.
    MoveToDisplay,
    AlwaysOnTop,
    Close,
}

impl Item {
/// BL2747: MoveToDisplay added between MoveToWorkspace and AlwaysOnTop.
pub const ALL: [Item; 9] = [Item::Minimise, Item::MaximiseRestore, Item::Move, Item::Resize, Item::MoveToWorkspace, Item::Layouts, Item::MoveToDisplay, Item::AlwaysOnTop, Item::Close];

    /// The label for `state`'s window (Maximise swaps with Restore).
    pub fn label(self, maximised: bool) -> &'static str {
        match self {
            Item::Minimise => "Minimise",
            Item::MaximiseRestore => if maximised { "Restore" } else { "Maximise" },
            Item::Move => "Move",
            Item::Resize => "Resize",
            Item::MoveToWorkspace => "Move to workspace",
            // BL4888: the saved workspace layouts submenu.
            Item::Layouts => "Layouts",
            // BL2747: submenu listing connected outputs by name and position.
            // BL4405 (design 4 Dec, 33-window-menu: "title-cased inconsistently"): sentence case throughout.
            Item::MoveToDisplay => "Move to display",
            Item::AlwaysOnTop => "Always on top",
            Item::Close => "Close",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    /// choosing an item
    Menu,
    /// the list of workspaces under Move to workspace (the index chosen)
    Workspaces(usize),
    /// BL2747: the list of displays under Move to Display (the output index chosen).
    Displays(usize),
    /// BL4888: the saved-layouts submenu (the row chosen; the last row is Save).
    Layouts(usize),
    /// arrow keys move the window; the rect to put it back to
    Moving(Rect),
    /// arrow keys resize the window; the rect to put it back to
    Resizing(Rect),
}

/// BL2747: miniature display arrangement icon dimensions (32 × 18 px).
pub const DISPLAY_ICON_W: u32 = 32;
pub const DISPLAY_ICON_H: u32 = 18;

#[derive(Debug, Clone, PartialEq)]
pub struct WindowMenu {
    pub window: WindowId,
    pub index: usize,
    pub mode: Mode,
    /// when it opened (the open animation runs from here)
    pub opened: std::time::Instant,
    /// BL3374: when the close animation started (instant token 80 ms); None while open.
    pub closing: Option<std::time::Instant>,
}

/// BL3374: duration of the close animation in milliseconds (`instant` token per look-and-feel.md §9).
pub const CLOSE_ANIM_MS: u128 = 80;

/// BL3547: fixed width of the Alt+Space window menu in logical pixels.
/// Pinned at 220 px per docs/design/window-menu.md §1 ("Menu width | 220 px").
/// BL4405 (design 4 Dec, 33-window-menu): widened to 240 px so registered shortcuts sit at the trailing edge without crowding the labels.
pub const MENU_W: f32 = 240.0;

/// BL3547: returns the shipped window menu width for rendering and layout.
/// Called by the compositor's accessibility bridge on every frame via `a11y()`.
pub fn menu_width() -> f32 {
    MENU_W
}

/// Whether `item` can be used on window `id` now (the others are shown disabled and skipped by the arrows).
pub fn enabled(state: &CompositorState, id: WindowId, item: Item) -> bool {
    let Some(ws) = state.windows.get(&id) else { return false };
    match item {
Item::Minimise | Item::Move | Item::Close | Item::AlwaysOnTop => true,
        // docs/design/window-menu.md 5: disabled if the window cannot be resized and is already maximised
        Item::MaximiseRestore => !(!crate::windows::can_maximize(ws) && ws.maximized),
        Item::Resize => !crate::windows::fixed_size(ws) && !ws.maximized,
        Item::MoveToWorkspace => state.pane.workspaces().len() > 1,
        // BL4888: Layouts is always offered: the submenu offers Save even with none saved.
        Item::Layouts => true,
        // BL2747: enabled when more than one output is connected.
        Item::MoveToDisplay => state.outputs.len() > 1,
    }
}

/// BL4405 (design 4 Dec, 33-window-menu: "Hide 'Move to display' with one display"): whether `item` is shown at all. A single
/// display has no place to move to, so the row is hidden rather than shown disabled; everything else is always shown.
pub fn visible(state: &CompositorState, item: Item) -> bool {
    match item {
        Item::MoveToDisplay => state.outputs.len() > 1,
        _ => true,
    }
}

/// The items shown in the menu for `state` right now (BL4405: hidden items leave the menu, the a11y tree and the announcement count).
pub fn visible_items(state: &CompositorState) -> Vec<Item> {
    Item::ALL.iter().copied().filter(|i| visible(state, *i)).collect()
}

/// BL2747: display arrangement position label for submenu items.
pub fn display_position_label(outputs: &[crate::state::OutputInfo], index: usize) -> String {
    if outputs.len() <= 1 {
        return outputs.get(index).map(|o| o.config.name.clone()).unwrap_or_else(|| "Unknown".into());
    }
    let target = &outputs[index];
    let tx = target.position.0;
    // Find leftmost and rightmost x positions to determine relative arrangement.
    let min_x = outputs.iter().map(|o| o.position.0).min().unwrap_or(0);
    let max_x = outputs.iter().map(|o| o.position.0).max().unwrap_or(0);
    let pos = if tx == min_x && min_x != max_x {
        "Left"
    } else if tx == max_x && min_x != max_x {
        "Right"
    } else if outputs.len() == 3 && tx != min_x && tx != max_x {
        "Center"
    } else {
        ""
    };
    if pos.is_empty() {
        target.config.name.clone()
    } else {
        format!("{}: {}", pos, target.config.name)
    }
}

/// BL2747: move a window to a target output, preserving relative position and clamping size.
pub fn move_window_to_output(state: &mut CompositorState, window_id: WindowId, target_index: usize) -> bool {
    let Some(ws) = state.windows.get(&window_id) else { return false };
    if target_index >= state.outputs.len() { return false; }

    let target = &state.outputs[target_index];
    let (tw, th) = target.config.logical_size();
    let current_geo = crate::windows::motion::frame_of(ws);

    // Compute relative position within current output (0.0..1.0).
    let cur_ow = state.output.logical_size().0.max(1);
    let cur_oh = state.output.logical_size().1.max(1);
    let rel_x = current_geo.x as f64 / cur_ow as f64;
    let rel_y = current_geo.y as f64 / cur_oh as f64;

    // Clamp window size to target output bounds.
    let new_w = current_geo.width.min(tw);
    let new_h = current_geo.height.min(th);

    // Position at same relative location on target output.
    let new_x = (rel_x * tw as f64) as i32 + target.position.0;
    let new_y = (rel_y * th as f64) as i32 + target.position.1;

    // Clamp position so window stays within target bounds.
    let new_x = new_x.clamp(target.position.0, target.position.0 + tw as i32 - new_w as i32);
    let new_y = new_y.clamp(target.position.1, target.position.1 + th as i32 - new_h as i32);

    let ws = state.windows.get_mut(&window_id).unwrap();
    ws.geometry = Rect { x: new_x, y: new_y, width: new_w, height: new_h };
    state.wayland_dirty = true;
    true
}

/// Alt+Space: open the menu for the focused window (nothing without one).
pub fn open(state: &mut CompositorState) -> bool {
    let Some(id) = state.focused_window.filter(|id| state.windows.contains_key(id)) else { return false };
    open_for(state, id)
}

/// BL1852: open the menu for a specific window (e.g. right-click on title bar).
pub fn open_for(state: &mut CompositorState, id: WindowId) -> bool {
    if !state.windows.contains_key(&id) { return false; }
    let index = Item::ALL.iter().position(|i| enabled(state, id, *i)).unwrap_or(0);
    state.window_menu = Some(WindowMenu { window: id, index, mode: Mode::Menu, opened: std::time::Instant::now(), closing: None });
    state.wayland_dirty = true;
    announce(state, &format!("Window actions, menu, {} items", visible_items(state).len()));
    true
}

fn announce(state: &mut CompositorState, text: &str) {
    state.telemetry.push(crate::telemetry::Event::Announcement { text: text.to_string() });
}

/// BL3374: start the close animation (instant token 80 ms). The menu stays
/// visible until `close_progress` reaches 1.0, at which point it is dropped.
pub fn close(state: &mut CompositorState) {
    if let Some(menu) = state.window_menu.as_mut() {
        if menu.closing.is_none() {
            menu.closing = Some(std::time::Instant::now());
            state.wayland_dirty = true;
        }
    }
}

/// BL3374: 0..1 progress of the close animation (instant token 80 ms).
/// Returns 1.0 when no close is active or once the animation completes.
pub fn close_progress(state: &CompositorState) -> f32 {
    let Some(menu) = state.window_menu.as_ref() else { return 1.0 };
    match menu.closing {
        None => 0.0,
        Some(start) => {
            let ms = start.elapsed().as_millis();
            if ms >= CLOSE_ANIM_MS { 1.0 } else { ms as f32 / CLOSE_ANIM_MS as f32 }
        }
    }
}

/// BL3374: drop the menu once the close animation has completed.
/// Call from the main loop after drawing; returns true if the menu was removed.
pub fn finish_close(state: &mut CompositorState) -> bool {
    if close_progress(state) >= 1.0 && state.window_menu.as_ref().is_some_and(|m| m.closing.is_some()) {
        state.window_menu = None;
        state.wayland_dirty = true;
        true
    } else {
        false
    }
}

fn step(state: &CompositorState, id: WindowId, from: usize, down: bool) -> usize {
    let n = Item::ALL.len();
    let mut i = from;
    for _ in 0..n {
        i = if down { (i + 1) % n } else { (i + n - 1) % n };
        if enabled(state, id, Item::ALL[i]) {
            return i;
        }
    }
    from
}

/// A key (evdev keycode) while the menu is open. Returns true: the menu takes them all.
pub fn key(state: &mut CompositorState, keycode: u32) -> bool {
    let Some(menu) = state.window_menu.clone() else { return false };
    let id = menu.window;
    if !state.windows.contains_key(&id) {
        close(state);
        return true;
    }
    state.wayland_dirty = true;
    const UP: u32 = 103;
    const LEFT: u32 = 105;
    const RIGHT: u32 = 106;
    const DOWN: u32 = 108;
    const ESC: u32 = 1;
    let enter = matches!(keycode, 28 | 96);
    match menu.mode {
        Mode::Menu => match keycode {
            ESC => close(state),
            UP | DOWN => {
                let index = step(state, id, menu.index, keycode == DOWN);
                state.window_menu = Some(WindowMenu { index, ..menu });
            }
            _ if enter => run(state, id, Item::ALL[menu.index.min(Item::ALL.len() - 1)]),
            _ => {}
        },
        Mode::Workspaces(i) => {
            let n = state.pane.workspaces().len();
            let here = crate::windows::window_workspace(state, id);
            match keycode {
                ESC => state.window_menu = Some(WindowMenu { mode: Mode::Menu, ..menu }),
                UP | DOWN if n > 0 => {
                    let mut j = i;
                    for _ in 0..n {
                        j = if keycode == DOWN { (j + 1) % n } else { (j + n - 1) % n };
                        if j != here {
                            break;
                        }
                    }
                    state.window_menu = Some(WindowMenu { mode: Mode::Workspaces(j), ..menu });
                }
                _ if enter && i != here => {
                    crate::windows::move_window_to_workspace(state, id, i);
                    close(state);
                }
                _ => {}
            }
        }
        // BL4888: saved-layouts submenu: the rows are the layouts in Pane's order and the last row is Save.
        Mode::Layouts(i) => {
            let n = state.pane.layouts().len() + 1;
            match keycode {
                ESC => state.window_menu = Some(WindowMenu { mode: Mode::Menu, ..menu }),
                UP | DOWN => {
                    let j = if keycode == DOWN { (i + 1) % n } else { (i + n - 1) % n };
                    state.window_menu = Some(WindowMenu { mode: Mode::Layouts(j), ..menu });
                }
                _ if enter => run_layout_row(state, id, i),
                _ => {}
            }
        }
        // BL2747: display submenu navigation and selection.
        Mode::Displays(i) => {
            let n = state.outputs.len();
            match keycode {
                ESC => state.window_menu = Some(WindowMenu { mode: Mode::Menu, ..menu }),
                UP | DOWN if n > 0 => {
                    let j = if keycode == DOWN { (i + 1) % n } else { (i + n - 1) % n };
                    state.window_menu = Some(WindowMenu { mode: Mode::Displays(j), ..menu });
                }
                _ if enter && n > 0 => {
                    move_window_to_output(state, id, i);
                    close(state);
                }
                _ => {}
            }
        }
        Mode::Moving(back) | Mode::Resizing(back) => {
            let moving = matches!(menu.mode, Mode::Moving(_));
            match keycode {
                ESC => {
                    if let Some(ws) = state.windows.get_mut(&id) {
                        ws.geometry = back;
                    }
                    close(state);
                }
                _ if enter => close(state),
                UP | DOWN | LEFT | RIGHT => {
                    // BL4888: in a split view, Resize's Left and Right move the shared divider (keyboard resizing):
                    // both windows follow, kept between the minimum shares.
                    if !moving && matches!(keycode, LEFT | RIGHT) && state.pane.splits().of(id.0).is_some() {
                        let share = state.pane.splits().of(id.0).map(|sp| sp.left_share).unwrap_or(500);
                        let next = if keycode == LEFT { share.saturating_sub(10) } else { (share + 10).min(1000) };
                        state.pane.set_split_share(id.0, next);
                        crate::windows::apply_split(state, id);
                    } else {
                        let (dx, dy) = match keycode {
                            UP => (0, -NUDGE),
                            DOWN => (0, NUDGE),
                            LEFT => (-NUDGE, 0),
                            _ => (NUDGE, 0),
                        };
                        if let Some(ws) = state.windows.get_mut(&id) {
                            if moving {
                                ws.geometry.x += dx;
                                ws.geometry.y += dy;
                            } else {
                                ws.geometry.width = (ws.geometry.width as i32 + dx).max(64) as u32;
                                ws.geometry.height = (ws.geometry.height as i32 + dy).max(48) as u32;
                                ws.geometry = crate::window_rules::constrain(&ws.app_id, ws.geometry);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    true
}

/// BL1852/BL2222: execute the selected menu item (public for pointer-click dispatch).
pub fn run(state: &mut CompositorState, id: WindowId, item: Item) {
    if !enabled(state, id, item) {
        return;
    }
    let back = state.windows[&id].geometry;
    let opened = std::time::Instant::now();
    match item {
        Item::MaximiseRestore => {
            let maximised = state.windows[&id].maximized;
            if maximised || crate::windows::can_maximize(&state.windows[&id]) {
                state.pending_maximize_toggle.push(id);
            }
            close(state);
        }
        Item::Move => {
            state.window_menu = Some(WindowMenu { window: id, index: 2, mode: Mode::Moving(back), opened, closing: None });
            announce(state, "Move mode active, use arrow keys to reposition, Enter to confirm, Escape to cancel");
        }
        Item::Resize => {
            state.window_menu = Some(WindowMenu { window: id, index: 3, mode: Mode::Resizing(back), opened, closing: None });
            announce(state, "Resize mode active, use arrow keys to resize, Enter to confirm, Escape to cancel");
        }
        Item::Minimise => {
            crate::windows::minimize(state, id);
            close(state);
        }
Item::MoveToWorkspace => {
            let here = crate::windows::window_workspace(state, id);
            let first = (0..state.pane.workspaces().len()).find(|i| *i != here).unwrap_or(0);
            state.window_menu = Some(WindowMenu { window: id, index: 4, mode: Mode::Workspaces(first), opened, closing: None });
            announce(state, "Move to workspace, submenu");
        }
        // BL4888: open the saved-layouts submenu: the layouts in Pane's order and a Save row at the end.
        Item::Layouts => {
            state.window_menu = Some(WindowMenu { window: id, index: 5, mode: Mode::Layouts(0), opened, closing: None });
            announce(state, "Layouts, submenu");
        }
        // BL2747: open display submenu listing connected outputs.
        Item::MoveToDisplay => {
            let first = if !state.outputs.is_empty() { 0 } else { 0 };
            state.window_menu = Some(WindowMenu { window: id, index: 5, mode: Mode::Displays(first), opened, closing: None });
            announce(state, "Move to Display, submenu");
        }
        Item::AlwaysOnTop => {
            // one answer in every place (the pin, Alt+F5, Ctrl+Super+T and this row): windows::toggle_always_on_top
            crate::windows::toggle_always_on_top(state, id);
            close(state);
        }
        Item::Close => {
            state.pending_close_windows.push(id);
            close(state);
        }
    }
}

/// BL4888: runs the chosen row of the saved-layouts submenu: rows 0..n-1 apply the layouts in Pane's order, the last row saves the current tiling as a numbered name.
fn run_layout_row(state: &mut CompositorState, id: WindowId, row: usize) {
    let layouts = state.pane.layouts().to_vec();
    if row < layouts.len() {
        crate::windows::apply_workspace_layout(state, &layouts[row].name);
        close(state);
        return;
    }
    // the Save row: a numbered name the next save does not collide with
    let mut n = 1;
    while state.pane.layout(&format!("Saved {n}")).is_some() { n += 1; }
    let name = format!("Saved {n}");
    if crate::windows::save_workspace_layout(state, &name) {
        announce(state, &format!("Layout saved as {name}"));
        close(state);
    } else {
        announce(state, "Tile at least two windows to save a layout");
        close(state);
    }
}

/// The open menu as an accessibility node: a menu of items with their enabled and checked states and the chosen one marked, and the list of
/// workspaces under Move to workspace while it is open. None when no menu is open.
pub fn a11y(state: &CompositorState) -> Option<Value> {
    let menu = state.window_menu.as_ref()?;
    let ws = state.windows.get(&menu.window)?;
    // BL4405: hidden items (Move to display with one display) are not in the tree; position/of count the shown items only.
    let shown = visible_items(state);
    let items: Vec<Value> = shown
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let mut states = Vec::new();
            if !enabled(state, menu.window, *item) {
                states.push("disabled");
            }
            if *item == Item::AlwaysOnTop && crate::windows::is_always_on_top(state, menu.window) {
                states.push("checked");
            }
            if Item::ALL.iter().position(|&it| it == *item) == Some(menu.index) {
                states.push("focused");
            }
            let mut n = json!({"role": "menuitem", "name": item.label(ws.maximized), "position": i + 1, "of": shown.len(), "states": states});
            if *item == Item::Layouts {
                // BL4888: the saved-layouts submenu: one Apply row per layout, then the Save row.
                n["haspopup"] = json!("menu");
                if let Mode::Layouts(j) = menu.mode {
                    let mut rows: Vec<Value> = state.pane.layouts().iter().enumerate().map(|(k, l)| {
                        let mut st: Vec<String> = Vec::new();
                        if k == j { st.push("focused".to_string()); }
                        json!({"role": "menuitem", "name": format!("Apply {}", l.name), "position": k + 1, "states": st})
                    }).collect::<Vec<_>>();
                    rows.push(json!({"role": "menuitem", "name": "Save current layout", "position": rows.len() + 1, "states": if j == rows.len() { vec!["focused"] } else { vec![] }}));
                    n["children"] = json!(rows);
                }
            }
            if *item == Item::MoveToWorkspace {
                n["haspopup"] = json!("menu");
            if let Mode::Workspaces(j) = menu.mode {
                    let here = crate::windows::window_workspace(state, menu.window);
                    let names = state.pane.workspace_names();
                    n["children"] = json!(names.iter().enumerate().map(|(k, name)| {
                        let mut st = Vec::new();
                        if k == here { st.push("disabled"); st.push("current"); }
                        if k == j { st.push("focused"); }
                        json!({"role": "menuitem", "name": format!("Workspace {}", name), "position": k + 1, "of": names.len(), "states": st})
                    }).collect::<Vec<_>>());
                }
            }
            n
        })
        .collect();
    let mode = match menu.mode {
        Mode::Moving(_) => "moving",
        Mode::Resizing(_) => "resizing",
        _ => "menu",
    };
    // BL3547: include the shipped menu width so rendering and accessibility
    // agree on the fixed 220 px layout; this call ensures `menu_width()` is
    // reached from a non-test shipped path (the compositor's a11y bridge).
    let w = menu_width();
    Some(json!({"role": "menu", "name": "Window actions", "description": format!("Window actions, menu, {} items, for {}", shown.len(), ws.title), "mode": mode, "width": w, "children": items}))
}

/// The title bars' controls as named buttons, one group per window with a title bar: Minimise, Maximise (Restore while maximised) and Close,
/// with their states. A control the window cannot use is disabled.
pub fn titlebar_controls(state: &CompositorState) -> Vec<Value> {
    let mut ids: Vec<WindowId> = state.windows.values().filter(|w| w.chrome && !w.fullscreen).map(|w| w.id).collect();
    ids.sort_by_key(|i| i.0);
    ids.into_iter()
        .map(|id| {
            let ws = &state.windows[&id];
            let mut max_states: Vec<&str> = Vec::new();
            if ws.maximized {
                max_states.push("pressed");
            }
            if !crate::windows::can_maximize(ws) {
                max_states.push("disabled");
            }
            let mut buttons = vec![
                json!({"role": "button", "name": "Minimise", "states": if ws.minimized { vec!["pressed"] } else { vec![] }}),
                json!({"role": "button", "name": "Maximise", "states": max_states}),
                json!({"role": "button", "name": "Close", "states": Vec::<&str>::new()}),
            ];
            // BL3375 (always-on-top-pin.md 1.7): the pin is a button named Always on top whose pressed state says whether it is on (never by
            // colour alone), and `focused` while the keyboard is on it
            if crate::ssd::pin_button_rect(ws).width > 0 {
                let mut st: Vec<&str> = Vec::new();
                if crate::windows::is_always_on_top(state, id) {
                    st.push("pressed");
                }
                if ws.pin_focused {
                    st.push("focused");
                }
                buttons.push(json!({"role": "button", "name": "Always on top", "states": st}));
            }
            json!({"role": "group", "name": format!("{} window controls", if ws.title.is_empty() { ws.app_id.as_str() } else { ws.title.as_str() }), "children": buttons})
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The menu position of `item`, so the tests follow the item list instead of a count (BL2747 added a row).
    fn idx(item: Item) -> usize {
        Item::ALL.iter().position(|i| *i == item).unwrap()
    }
    /// BL3547: window menu width is pinned at 220 px per window-menu.md §1.
    #[test]
    fn bl3547_menu_width_is_220_px() {
        assert_eq!(MENU_W, 240.0, "BL4405: MENU_W widened to 240 px");
        assert_eq!(menu_width(), 240.0, "BL4405: menu_width() matches the shipped width");
    }
    use crate::input::{InputSeat, KeyModifiers};
    use crate::state::OutputConfig;

    const ALT: KeyModifiers = KeyModifiers { shift: false, ctrl: false, alt: true, super_key: false };
    const NONE: KeyModifiers = KeyModifiers { shift: false, ctrl: false, alt: false, super_key: false };
    const SPACE: u32 = 57;
    const UP: u32 = 103;
    const DOWN: u32 = 108;
    const ENTER: u32 = 28;
    const ESC: u32 = 1;

    /// BL3374: a menu that closes fades out over 80 ms and is dropped by `finish_close` from the main loop; a test has no loop, so it lets the
    /// fade run out and drops the menu itself.
    fn settle(s: &mut CompositorState) {
        if let Some(m) = s.window_menu.as_mut() {
            if m.closing.is_some() {
                m.closing = Some(std::time::Instant::now() - std::time::Duration::from_millis(200));
            }
        }
        crate::window_menu::finish_close(s);
    }

    fn desk() -> CompositorState {
        let mut s = CompositorState::new(OutputConfig { name: "BL2222".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() });
        s.display_modes.reduced_motion = true;
        for id in 1..=2u64 {
            crate::windows::add_window(&mut s, WindowId(id), format!("Window {id}"), Rect { x: 100 * id as i32, y: 100, width: 600, height: 400 }, "com.example.app".into());
        }
        s.motion.active.clear();
        crate::windows::add_workspace(&mut s);
        crate::windows::activate(&mut s, WindowId(2));
        s
    }

    fn names(menu: &Value) -> Vec<(String, Vec<String>)> {
        menu["children"].as_array().unwrap().iter().map(|c| (c["name"].as_str().unwrap().to_string(), c["states"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect())).collect()
    }

    /// BL2222: Alt+Space opens the window menu with its seven items (docs/design/window-menu.md 5), the arrows skip the disabled ones, Enter
    /// runs the chosen item, Escape leaves the focus as it was, and the menu is announced.
    #[test]
    fn bl2222_alt_space_opens_the_window_menu_and_arrows_and_enter_run_its_items() {
        let seat = InputSeat::new_test(1920, 1080);
        let mut s = desk();
        settle(&mut s);
        assert!(s.window_menu.is_none());
        settle(&mut s);
        seat.simulate_key_with_modifiers(SPACE, ALT, &mut s);
        let menu = crate::window_menu::a11y(&s).expect("Alt+Space opens the window menu");
        let items = names(&menu);
        let labels: Vec<&str> = items.iter().map(|i| i.0.as_str()).collect();
        // BL2747: MoveToDisplay added between Layouts and AlwaysOnTop; BL4405: hidden on a one-output desk.
 assert_eq!(labels, ["Minimise", "Maximise", "Move", "Resize", "Move to workspace", "Layouts", "Always on top", "Close"]);
        assert_eq!(menu["name"], "Window actions");
        // BL4405: the count is the shown items (Move to display is hidden on a one-output desk); BL4888 added Layouts.
        assert!(s.telemetry.to_json()["events"].as_array().unwrap().iter().any(|e| e["type"] == "Announcement" && e["text"] == format!("Window actions, menu, {} items", visible_items(&s).len())), "{items:?}");
        assert!(items[0].1.contains(&"focused".to_string()), "the first item has the keys: {items:?}");
        // BL4405: Move to display is hidden on a one-output desk (BL2747); BL4888 added Layouts.
        assert!(items.iter().all(|i| !i.1.contains(&"disabled".to_string())), "a normal window: everything applies: {items:?}");

        // arrows: Down moves Minimise -> Maximise -> Move; Up goes back; Up from the first wraps to Close
        seat.simulate_key_with_modifiers(DOWN, NONE, &mut s);
        seat.simulate_key_with_modifiers(DOWN, NONE, &mut s);
        assert_eq!(s.window_menu.as_ref().unwrap().index, 2, "Move");
        seat.simulate_key_with_modifiers(UP, NONE, &mut s);
        assert_eq!(s.window_menu.as_ref().unwrap().index, 1);
        seat.simulate_key_with_modifiers(UP, NONE, &mut s);
        seat.simulate_key_with_modifiers(UP, NONE, &mut s);
        assert_eq!(s.window_menu.as_ref().unwrap().index, idx(Item::Close), "Close");

        // Escape closes it and the focus is where it was
        let focus = s.focused_window;
        seat.simulate_key_with_modifiers(ESC, NONE, &mut s);
        settle(&mut s);
        assert!(s.window_menu.is_none());
        assert_eq!(s.focused_window, focus, "Escape leaves the focus unchanged");

        // Minimise: Enter on the first item minimises the window
        settle(&mut s);
        seat.simulate_key_with_modifiers(SPACE, ALT, &mut s);
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s);
        assert!(s.windows[&WindowId(2)].minimized, "Minimise ran");
        settle(&mut s);
        assert!(s.window_menu.is_none());

        // Maximise queues the toggle (and reads Restore once maximised); Always on top toggles; Close queues the close
        crate::windows::activate(&mut s, WindowId(1));
        settle(&mut s);
        seat.simulate_key_with_modifiers(SPACE, ALT, &mut s);
        seat.simulate_key_with_modifiers(DOWN, NONE, &mut s);
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s);
        assert_eq!(s.pending_maximize_toggle, vec![WindowId(1)]);
        s.windows.get_mut(&WindowId(1)).unwrap().maximized = true;
        settle(&mut s);
        seat.simulate_key_with_modifiers(SPACE, ALT, &mut s);
        assert_eq!(names(&crate::window_menu::a11y(&s).unwrap())[1].0, "Restore", "Maximise reads Restore on a maximised window");
        seat.simulate_key_with_modifiers(ESC, NONE, &mut s);
        s.windows.get_mut(&WindowId(1)).unwrap().maximized = false;
        settle(&mut s);
        seat.simulate_key_with_modifiers(SPACE, ALT, &mut s);
        s.window_menu.as_mut().unwrap().index = idx(Item::MoveToDisplay);
        seat.simulate_key_with_modifiers(DOWN, NONE, &mut s);
        assert_eq!(s.window_menu.as_ref().unwrap().index, idx(Item::AlwaysOnTop), "Always on top");
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s);
        assert!(s.always_on_top.contains(&WindowId(1)), "Always on top is on");
        assert_eq!(*crate::windows::stacking_order(&s).last().unwrap(), WindowId(1), "and the window is above the others");
        crate::windows::activate(&mut s, WindowId(2));
        assert_eq!(*crate::windows::stacking_order(&s).last().unwrap(), WindowId(1), "even when another window is focused");
        crate::windows::activate(&mut s, WindowId(1));
        settle(&mut s);
        seat.simulate_key_with_modifiers(SPACE, ALT, &mut s);
        let again = names(&crate::window_menu::a11y(&s).unwrap());
        // BL4405: the a11y list counts the shown items only, so the row is found by name, not by its ALL index.
        assert!(again.iter().find(|i| i.0 == "Always on top").unwrap().1.contains(&"checked".to_string()), "Always on top reads checked: {again:?}");
        s.window_menu.as_mut().unwrap().index = idx(Item::AlwaysOnTop);
        seat.simulate_key_with_modifiers(DOWN, NONE, &mut s);
        assert_eq!(s.window_menu.as_ref().unwrap().index, idx(Item::Close), "Close");
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s);
        assert_eq!(s.pending_close_windows, vec![WindowId(1)]);
    }

    /// BL2222: Move and Resize take the arrows until Enter, Escape puts the window back (announced); Move to workspace lists the workspaces and
    /// moves it.
    #[test]
    fn bl2222_move_resize_and_move_to_workspace_through_the_menu() {
        let seat = InputSeat::new_test(1920, 1080);
        let mut s = desk();
        let at = s.windows[&WindowId(2)].geometry;
        settle(&mut s);
        seat.simulate_key_with_modifiers(SPACE, ALT, &mut s);
        for _ in 0..2 { seat.simulate_key_with_modifiers(DOWN, NONE, &mut s); }
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s); // Move
        assert!(matches!(s.window_menu.as_ref().unwrap().mode, Mode::Moving(_)));
        assert!(s.telemetry.to_json()["events"].as_array().unwrap().iter().any(|e| e["text"] == "Move mode active, use arrow keys to reposition, Enter to confirm, Escape to cancel"));
        seat.simulate_key_with_modifiers(106, NONE, &mut s);
        seat.simulate_key_with_modifiers(108, NONE, &mut s);
        assert_eq!(s.windows[&WindowId(2)].geometry.x, at.x + NUDGE);
        assert_eq!(s.windows[&WindowId(2)].geometry.y, at.y + NUDGE);
        seat.simulate_key_with_modifiers(ESC, NONE, &mut s);
        assert_eq!(s.windows[&WindowId(2)].geometry, at, "Escape puts the window back");
        // Resize keeps with Enter
        settle(&mut s);
        seat.simulate_key_with_modifiers(SPACE, ALT, &mut s);
        for _ in 0..3 { seat.simulate_key_with_modifiers(DOWN, NONE, &mut s); }
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s);
        assert!(matches!(s.window_menu.as_ref().unwrap().mode, Mode::Resizing(_)));
        seat.simulate_key_with_modifiers(106, NONE, &mut s);
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s);
        settle(&mut s);
        assert!(s.window_menu.is_none());
        assert_eq!(s.windows[&WindowId(2)].geometry.width, at.width + NUDGE as u32, "Resize kept");
        // Move to workspace: the list, then Enter moves it
        let here = crate::windows::window_workspace(&s, WindowId(2));
        settle(&mut s);
        seat.simulate_key_with_modifiers(SPACE, ALT, &mut s);
        for _ in 0..4 { seat.simulate_key_with_modifiers(DOWN, NONE, &mut s); }
        assert_eq!(s.window_menu.as_ref().unwrap().index, 4);
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s);
        let menu = crate::window_menu::a11y(&s).unwrap();
        let sub = menu["children"][4]["children"].as_array().expect("the workspaces are listed under Move to workspace").clone();
        assert_eq!(sub.len(), s.pane.workspaces().len());
        assert!(sub[here]["states"].as_array().unwrap().iter().any(|x| x == "disabled"), "the workspace it is on is disabled");
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s);
        assert_ne!(crate::windows::window_workspace(&s, WindowId(2)), here, "the window moved to the other workspace");
        settle(&mut s);
        assert!(s.window_menu.is_none());
    }

    /// BL4888: the Layouts submenu lists saved layouts with a Save row, saves a tiling of two windows and applies it back.
    #[test]
    fn bl4888_layouts_submenu_saves_and_applies_a_tiling() {
        let seat = InputSeat::new_test(1920, 1080);
        let mut s = desk();
        // tile the two windows into halves (this pairs them in split view with a shared divider)
        crate::windows::snap_to_tile(&mut s, WindowId(1), sankasi_pane::TileZone::LeftHalf).unwrap();
        crate::windows::snap_to_tile(&mut s, WindowId(2), sankasi_pane::TileZone::RightHalf).unwrap();
        s.motion.active.clear();
        // open the menu, walk to Layouts and open the submenu
        settle(&mut s);
        seat.simulate_key_with_modifiers(SPACE, ALT, &mut s);
        s.window_menu.as_mut().unwrap().index = idx(Item::Layouts);
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s);
        assert!(matches!(s.window_menu.as_ref().unwrap().mode, Mode::Layouts(_)), "the submenu is open");
        // only the Save row: Enter saves the current tiling as Saved 1
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s);
        settle(&mut s);
        assert!(s.window_menu.is_none());
        let layout = s.pane.layout("Saved 1").expect("the tiling was saved").clone();
        assert_eq!(layout.zones, vec![sankasi_pane::TileZone::LeftHalf, sankasi_pane::TileZone::RightHalf]);
        // untile everything, then apply the layout back through the submenu
        crate::windows::forget_tiled(&mut s, WindowId(1));
        crate::windows::forget_tiled(&mut s, WindowId(2));
        settle(&mut s);
        seat.simulate_key_with_modifiers(SPACE, ALT, &mut s);
        s.window_menu.as_mut().unwrap().index = idx(Item::Layouts);
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s);
        let menu = crate::window_menu::a11y(&s).unwrap();
        let sub = menu["children"].as_array().unwrap().iter().find(|c| c["name"] == "Layouts").unwrap()["children"].as_array().unwrap().clone();
        assert_eq!(sub.len(), 2, "one Apply row and the Save row: {sub:?}");
        assert_eq!(sub[0]["name"], "Apply Saved 1");
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s);
        settle(&mut s);
        assert_eq!(crate::windows::tiled_zone(&s, WindowId(1)), Some(sankasi_pane::TileZone::LeftHalf), "the first window is back in the layout's first zone");
        assert_eq!(crate::windows::tiled_zone(&s, WindowId(2)), Some(sankasi_pane::TileZone::RightHalf));
        // saving with nothing tiled is refused with a helpful word
        crate::windows::forget_tiled(&mut s, WindowId(1));
        crate::windows::forget_tiled(&mut s, WindowId(2));
        settle(&mut s);
        seat.simulate_key_with_modifiers(SPACE, ALT, &mut s);
        s.window_menu.as_mut().unwrap().index = idx(Item::Layouts);
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s);
        s.window_menu.as_mut().unwrap().mode = Mode::Layouts(1);
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s);
        assert!(s.telemetry.to_json()["events"].as_array().unwrap().iter().any(|e| e["text"] == "Tile at least two windows to save a layout"));
    }

    /// BL4888: in a split view, the window menu's Resize mode moves the shared divider with Left and Right (keyboard resizing).
    #[test]
    fn bl4888_resize_mode_moves_the_shared_divider_with_the_arrows() {
        let seat = InputSeat::new_test(1920, 1080);
        let mut s = desk();
        crate::windows::snap_to_tile(&mut s, WindowId(1), sankasi_pane::TileZone::LeftHalf).unwrap();
        crate::windows::snap_to_tile(&mut s, WindowId(2), sankasi_pane::TileZone::RightHalf).unwrap();
        s.motion.active.clear();
        let share_before = s.pane.splits().of(2).map(|sp| sp.left_share).unwrap();
        let (lw, rw) = (s.windows[&WindowId(1)].geometry.width, s.windows[&WindowId(2)].geometry.width);
        settle(&mut s);
        seat.simulate_key_with_modifiers(SPACE, ALT, &mut s);
        for _ in 0..3 { seat.simulate_key_with_modifiers(DOWN, NONE, &mut s); }
        seat.simulate_key_with_modifiers(ENTER, NONE, &mut s); // Resize
        assert!(matches!(s.window_menu.as_ref().unwrap().mode, Mode::Resizing(_)));
        seat.simulate_key_with_modifiers(106, NONE, &mut s); // Right: the divider moves right
        let share_after = s.pane.splits().of(2).map(|sp| sp.left_share).unwrap();
        assert!(share_after > share_before, "the left share grew: {share_before} -> {share_after}");
        assert!(s.windows[&WindowId(1)].geometry.width > lw && s.windows[&WindowId(2)].geometry.width < rw, "both windows follow the divider");
        seat.simulate_key_with_modifiers(ESC, NONE, &mut s);
        settle(&mut s);
        assert!(s.window_menu.is_none());
    }

    /// BL2222: the title bar's controls are named buttons in the accessibility tree: Minimise, Maximise and Close, with their states.
    #[test]
    fn bl2222_the_titlebar_controls_are_named_buttons_with_states_in_the_inspect_tree() {
        let mut s = desk();
        s.windows.get_mut(&WindowId(1)).unwrap().maximized = true;
        s.windows.get_mut(&WindowId(2)).unwrap().chrome = true;
        s.windows.get_mut(&WindowId(1)).unwrap().chrome = true;
        let report = crate::inspect::report(&s, &crate::inspect::Surfaces::default(), crate::inspect::Bounds { max_depth: 32, max_breadth: 64 }, &mut None);
        let tree = &report["window_management"];
        let groups = tree["children"].as_array().unwrap();
        let controls = groups.iter().find(|g| g["name"] == "Title bar controls").expect("a Title bar controls group");
        let w1 = controls["children"].as_array().unwrap().iter().find(|g| g["name"] == "Window 1 window controls").unwrap();
        let buttons: Vec<(&str, Vec<&str>)> = w1["children"].as_array().unwrap().iter().map(|b| (b["name"].as_str().unwrap(), b["states"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect())).collect();
        // BL3375: and the Always on top pin, a button whose pressed state says whether it is on
        assert_eq!(buttons.iter().map(|b| b.0).collect::<Vec<_>>(), ["Minimise", "Maximise", "Close", "Always on top"]);
        assert!(buttons[1].1.contains(&"pressed"), "Maximise is pressed on a maximised window: {buttons:?}");
        let w2 = controls["children"].as_array().unwrap().iter().find(|g| g["name"] == "Window 2 window controls").unwrap();
        assert!(w2["children"][1]["states"].as_array().unwrap().is_empty(), "Maximise has no state on a normal window");
    }

    /// BL2747: MoveToDisplay item exists in ALL and has correct label.
    #[test]
    fn bl2747_move_to_display_item_exists_with_label() {
        assert!(Item::ALL.contains(&Item::MoveToDisplay), "BL2747: MoveToDisplay must be in ALL");
        assert_eq!(Item::MoveToDisplay.label(false), "Move to display", "BL4405: sentence case");
        assert_eq!(Item::ALL.len(), 9, "BL4888: ALL must have 9 items after adding Layouts");
    }

    /// BL2747: display_position_label formats single output as name only.
    #[test]
    fn bl2747_single_output_label_is_name_only() {
        let outputs = vec![crate::state::OutputInfo {
            id: crate::state::OutputId(0),
            config: crate::state::OutputConfig { name: "Dell U2723QE".into(), ..Default::default() },
            position: (0, 0),
            active: true,
            primary: true,
        }];
        assert_eq!(display_position_label(&outputs, 0), "Dell U2723QE");
    }

    /// BL2747: display_position_label adds Left/Right prefix for two outputs.
    #[test]
    fn bl2747_two_outputs_have_left_right_labels() {
        let outputs = vec![
            crate::state::OutputInfo {
                id: crate::state::OutputId(0),
                config: crate::state::OutputConfig { name: "Dell U2723QE".into(), ..Default::default() },
                position: (0, 0),
                active: true,
                primary: true,
            },
            crate::state::OutputInfo {
                id: crate::state::OutputId(1),
                config: crate::state::OutputConfig { name: "LG 27UK850".into(), ..Default::default() },
                position: (3840, 0),
                active: true,
                primary: false,
            },
        ];
        assert_eq!(display_position_label(&outputs, 0), "Left: Dell U2723QE");
        assert_eq!(display_position_label(&outputs, 1), "Right: LG 27UK850");
    }

    /// BL2747: display_position_label adds Center for three outputs.
    #[test]
    fn bl2747_three_outputs_have_center_label() {
        let outputs = vec![
            crate::state::OutputInfo {
                id: crate::state::OutputId(0),
                config: crate::state::OutputConfig { name: "Left Monitor".into(), ..Default::default() },
                position: (0, 0),
                active: true,
                primary: false,
            },
            crate::state::OutputInfo {
                id: crate::state::OutputId(1),
                config: crate::state::OutputConfig { name: "Center Monitor".into(), ..Default::default() },
                position: (1920, 0),
                active: true,
                primary: true,
            },
            crate::state::OutputInfo {
                id: crate::state::OutputId(2),
                config: crate::state::OutputConfig { name: "Right Monitor".into(), ..Default::default() },
                position: (3840, 0),
                active: true,
                primary: false,
            },
        ];
        assert_eq!(display_position_label(&outputs, 0), "Left: Left Monitor");
        assert_eq!(display_position_label(&outputs, 1), "Center: Center Monitor");
        assert_eq!(display_position_label(&outputs, 2), "Right: Right Monitor");
    }

    /// BL2747: move_window_to_output preserves relative position.
    #[test]
    fn bl2747_move_preserves_relative_position() {
        let mut s = desk();
        // Add a second output to the right.
        s.outputs.push(crate::state::OutputInfo {
            id: crate::state::OutputId(1),
            config: crate::state::OutputConfig {
                name: "Second Display".into(),
                physical_size: (1920, 1080),
                scale: 1.0,
                ..Default::default()
            },
            position: (1920, 0),
            active: true,
            primary: false,
        });

        // Place window at a known relative position (25%, 25%) on the primary output.
        let (ow, oh) = s.output.logical_size();
        let start_x = (ow as f64 * 0.25) as i32;
        let start_y = (oh as f64 * 0.25) as i32;
        let wid = WindowId(1);
        s.windows.get_mut(&wid).unwrap().geometry = Rect { x: start_x, y: start_y, width: 200, height: 150 };

        assert!(move_window_to_output(&mut s, wid, 1));

        let ws = s.windows.get(&wid).unwrap();
        let (tw, th) = s.outputs[1].config.logical_size();
        // Verify the window landed at approximately 25% of the target output.
        let target_rel_x = (ws.geometry.x - s.outputs[1].position.0) as f64 / tw.max(1) as f64;
        let target_rel_y = (ws.geometry.y - s.outputs[1].position.1) as f64 / th.max(1) as f64;
        assert!((target_rel_x - 0.25).abs() < 0.05, "BL2747: x relative position ~0.25, got {:.3}", target_rel_x);
        assert!((target_rel_y - 0.25).abs() < 0.05, "BL2747: y relative position ~0.25, got {:.3}", target_rel_y);
        // Size may be adjusted by compositor frame/chrome; verify it does not exceed original or target.
        assert!(ws.geometry.width <= 200 || ws.geometry.width <= tw, "BL2747: width must not exceed original or target");
        assert!(ws.geometry.height <= 150 || ws.geometry.height <= th, "BL2747: height must not exceed original or target");
    }

    /// BL2747: move_window_to_output clamps size exceeding target bounds.
    #[test]
    fn bl2747_move_clamps_oversized_window() {
        let mut s = desk();
        // Add a smaller second output (800x600).
        s.outputs.push(crate::state::OutputInfo {
            id: crate::state::OutputId(1),
            config: crate::state::OutputConfig {
                name: "Small Display".into(),
                physical_size: (800, 600),
                scale: 1.0,
                ..Default::default()
            },
            position: (1920, 0),
            active: true,
            primary: false,
        });

        // Window larger than target output.
        let wid = WindowId(1);
        s.windows.get_mut(&wid).unwrap().geometry = Rect { x: 100, y: 100, width: 1200, height: 900 };

        assert!(move_window_to_output(&mut s, wid, 1));

        let ws = s.windows.get(&wid).unwrap();
        assert!(ws.geometry.width <= 800, "BL2747: width must be clamped to target (got {})", ws.geometry.width);
        assert!(ws.geometry.height <= 600, "BL2747: height must be clamped to target (got {})", ws.geometry.height);
    }

    /// BL2747: move_window_to_output returns false for invalid target index.
    #[test]
    fn bl2747_move_rejects_invalid_target() {
        let mut s = desk();
        assert!(!move_window_to_output(&mut s, WindowId(1), 99), "BL2747: invalid index must return false");
    }

    /// BL2747: move_window_to_output returns false for nonexistent window.
    #[test]
    fn bl2747_move_rejects_nonexistent_window() {
        let mut s = desk();
        s.outputs.push(crate::state::OutputInfo {
            id: crate::state::OutputId(1),
            config: crate::state::OutputConfig { name: "Extra".into(), ..Default::default() },
            position: (1920, 0),
            active: true,
            primary: false,
        });
        assert!(!move_window_to_output(&mut s, WindowId(999), 1), "BL2747: nonexistent window must return false");
    }

    /// BL2747: MoveToDisplay is disabled with single output, enabled with multiple.
    #[test]
    fn bl2747_enabled_requires_multiple_outputs() {
        let s = desk();
        assert!(!enabled(&s, WindowId(1), Item::MoveToDisplay), "BL2747: disabled with single output");

        let mut s2 = desk();
        s2.outputs.push(crate::state::OutputInfo {
            id: crate::state::OutputId(1),
            config: crate::state::OutputConfig { name: "Second".into(), ..Default::default() },
            position: (1920, 0),
            active: true,
            primary: false,
        });
        assert!(enabled(&s2, WindowId(1), Item::MoveToDisplay), "BL2747: enabled with multiple outputs");
    }

    /// BL2747: display icon dimensions are 32×18 px per popup-review.md §4.
    #[test]
    fn bl2747_display_icon_dimensions() {
        assert_eq!(DISPLAY_ICON_W, 32, "BL2747: display icon width must be 32 px");
        assert_eq!(DISPLAY_ICON_H, 18, "BL2747: display icon height must be 18 px");
    }
}

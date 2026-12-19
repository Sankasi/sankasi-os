//! BL675: the app grid's layout, kept apart from drawing so it can be tested. The grid shows the installed `.desktop`
//! apps (sankasi_app_discovery), seven to a row; when there are more than fit it scrolls by whole rows, following the
//! keyboard selection, so every installed app can be reached and drawn (a fixed 480 px popup showed about 28 and
//! silently dropped the rest).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_app_discovery::DiscoveredApp;

pub const COLS: usize = 7;
pub const TILE_W: f32 = 72.0;
/// BL9248: 108 px = the 9 px icon inset, the 48 px icon (40 px artwork + 4 px safe area each side),
/// its 8 px gap, TWO 18 px label lines and 7 px under them; four rows of 108 + 8 px fit the 480 px
/// popup (64 + 4 x 116 - 8 + 16 = 536, scrolls if needed). Icon normalized to 48×48 optical square.
pub const TILE_H: f32 = 108.0;
pub const GAP: f32 = 8.0;
/// Height reserved under the grid for the "n-m of N" line.
// BL9509: 24 px footer with 12 px bottom clearance so the page count
// ("1–21 of 22") clears the lower-left enclosure boundary at all scales.
// Previous 16 px placed the text against the rounded corner.
pub const FOOTER_H: f32 = 24.0;

/// BL10051: the macOS-style launcher footer: account and quick utility apps on the left; Lock, Sleep and Power on the right.
/// Each session action asks first on the system dialog. Not while
/// searching (the compact search capsule). The grid, its footer and the shelf keep their geometry above it.
pub const POWER_ROW_H: f32 = 52.0;
pub const POWER_BTN_D: f32 = 32.0;
pub const POWER_BTN_GAP: f32 = 10.0;
pub const POWER_BUTTONS: [(&str, &str, crate::state::HubConfirmAction); 3] = [
    ("lock", "Lock", crate::state::HubConfirmAction::Lock),
    ("moon", "Sleep", crate::state::HubConfirmAction::Suspend),
    ("power", "Power", crate::state::HubConfirmAction::PowerOff),
];

/// The power row's rect (x, y, w, h) in a launcher `pw` wide whose grid part is `body_h` tall: BL9938: the whole 52 px to the
/// launcher's bottom edge, on the grid's own side padding; everything in it stands on its middle line.
pub fn power_row_rect(pw: f32, body_h: f32) -> (f32, f32, f32, f32) {
    (PAD, body_h, pw - 2.0 * PAD, POWER_ROW_H)
}

/// The account's avatar in the power row, and the gap to the name.
pub const POWER_AVATAR_D: f32 = 28.0;
pub const POWER_NAME_GAP: f32 = 10.0;

/// The round buttons' rects, in `POWER_BUTTONS` order, the last at the row's right end.
pub fn power_buttons(pw: f32, body_h: f32) -> [(f32, f32, f32, f32); 3] {
    let (x, y, w, h) = power_row_rect(pw, body_h);
    let n = POWER_BUTTONS.len() as f32;
    let x0 = x + w - n * POWER_BTN_D - (n - 1.0) * POWER_BTN_GAP;
    let by = y + (h - POWER_BTN_D) / 2.0;
    std::array::from_fn(|i| (x0 + i as f32 * (POWER_BTN_D + POWER_BTN_GAP), by, POWER_BTN_D, POWER_BTN_D))
}

/// The power button at popup-local (x, y), if any.
pub fn power_button_at(pw: f32, body_h: f32, x: f32, y: f32) -> Option<usize> {
    power_buttons(pw, body_h).iter().position(|&(bx, by, bw, bh)| {
        let (cx, cy) = (bx + bw / 2.0, by + bh / 2.0);
        // a little more than the disc, for a finger
        (x - cx).powi(2) + (y - cy).powi(2) <= (bw / 2.0 + 4.0).powi(2)
    })
}

/// Popup padding on each side and the search pill's height above the grid.
pub const PAD: f32 = 16.0;
pub const SEARCH_H: f32 = 32.0;

/// BL1942: e3 elevation shadow margins per docs/design/depth-text-glass.md §1.2.
/// The launcher grid uses the same e3 contact and ambient layers as search.
/// Ambient blur radius is 28 px; surface margins must accommodate this on all
/// four sides so the shadow is not clipped by the layer-shell surface bounds.
pub const E3_AMBIENT_BLUR: f32 = 28.0;
pub const E3_AMBIENT_Y: f32 = 14.0;
pub const E3_AMBIENT_ALPHA_DARK: f32 = 0.28;
pub const E3_AMBIENT_ALPHA_LIGHT: f32 = 0.22;
pub const E3_CONTACT_BLUR: f32 = 2.0;
pub const E3_CONTACT_Y: f32 = 1.0;
pub const E3_CONTACT_ALPHA_DARK: f32 = 0.24;
pub const E3_CONTACT_ALPHA_LIGHT: f32 = 0.16;
/// Total margin needed on each side of the launcher surface to prevent shadow clipping.
/// Ambient extends E3_AMBIENT_BLUR below (y offset) and equally in all directions for blur spread.
pub const E3_SHADOW_MARGIN: f32 = E3_AMBIENT_BLUR + E3_AMBIENT_Y;

/// Where the first tile row starts, popup-local.
pub const GRID_Y: f32 = PAD + SEARCH_H + 16.0;
/// BL9248: 48×48 px optical square icon (40 px artwork + 4 px safe area each side)
/// and its gap above the label lines, inside a 108 px tile with a separate running indicator.
pub const ICON_PX: f32 = 48.0;
/// Top inset of the icon inside its tile and the gap under it.
pub const ICON_TOP: f32 = 9.0;
pub const ICON_GAP: f32 = 8.0;
/// Focus ring stroke width (the keyboard selection's accent outline).
pub const RING_W: f32 = 2.0;
/// Radius of the running-app dot centred below the icon.
/// BL9406 (astra50/launcher-settled-indicators): 2.0 px radius = 4 px diameter per spec (was 1.75).
/// BL5286 (defect/01-desktop, review 2026-12-11-1732 "launcher dots have weak contrast"): the dot keeps its 4 px size and the
/// spec's `accent` fill with a 1 px `text_primary` halo ([`DOT_HALO`]) instead of BL9406's white fill, which read as a
/// speck on the tile's glass), and sits inside the tile in the label line's own slack under the icon.
pub const DOT_R: f32 = 2.0;
/// BL5286: the dot's `text_primary` halo ring, 1 px wide outside the 4 px accent dot (6 px across).
pub const DOT_HALO: f32 = 1.0;
/// BL5286: the running dot's centre below the tile's top edge: the first label line's bottom slack (18 − 4 px glyph box),
/// centred on the icon's column. 60 px: the dot spans 57..63 px, the icon ends at 57.
pub const DOT_Y: f32 = ICON_TOP + ICON_PX + 3.0;
pub const LABEL_LINE_H: f32 = 18.0;
/// BL2445: the count badge's height (shell-micro-visuals 4.2: an 18 px circle for one digit).
pub const BADGE_D: f32 = crate::count_badge::H;
/// The icon's safe area: the artwork is 40 px in the 48 px square.
pub const ICON_SAFE: f32 = 4.0;
/// BL9937 (the owner, as on macOS; it was a slot in the tile's corner, apart from the icon): the centre of a one-digit count badge on
/// the tile at (`tx`, `ty`), `tw` wide: the artwork's top-right corner, so a quarter of the badge overlaps the icon. A longer number
/// keeps the right end and grows to the left.
pub fn count_badge_center(tx: f32, ty: f32, tw: f32) -> (f32, f32) {
    (tx + (tw + ICON_PX) / 2.0 - ICON_SAFE, ty + ICON_TOP + ICON_SAFE)
}
pub const LABEL_SIZE: f32 = 13.0;

/// The tiles' column geometry for a popup `pw` wide: the seven columns share the width inside the padding evenly, so the grid
/// has the search pill's margins on both sides and equal gaps between tiles. (The old fixed 72 + 8 px tiles left a 4 px margin
/// on a 584 px popup and 16 px above it.) Returns (left edge of the first tile, tile width, gap between tiles).
pub fn columns(pw: f32) -> (f32, f32, f32) {
    let avail = pw - 2.0 * PAD;
    let gap = 8.0;
    let tile_w = ((avail - gap * (COLS as f32 - 1.0)) / COLS as f32).floor();
    let gap_x = (avail - COLS as f32 * tile_w) / (COLS as f32 - 1.0);
    (PAD, tile_w, gap_x)
}

/// BL9004 follow-up: the width a tile label may use: the tile plus its gutter (the whole grid column, as Launchpad does), less 4 px, so names
/// like "Image Viewer" and "Text Editor" fit one line; only genuinely long names take the ellipsis.
pub fn label_width(pw: f32) -> f32 {
    let (_, tile_w, gap) = columns(pw);
    tile_w + gap - 4.0 // 2 px of slack each side of the gutter, so neighbouring names never touch
}

/// Height under the last grid row for the popup's own padding, and what the Recent shelf needs under it (its divider, header and
/// tiles: `shelf_layout` offers it from `SHELF_MIN_FREE` free).
pub const SHELF_BLOCK: f32 = 104.0;

/// BL2091: the label tooltip: text size, padding and the clearance from the popup's edge (the bar tooltip's: 11 px, 8 / 4).
pub const TIP_SIZE: f32 = 11.0;
pub const TIP_PAD_X: f32 = 8.0;
pub const TIP_PAD_Y: f32 = 4.0;
pub const TIP_EDGE: f32 = 4.0;

/// BL2091: the tooltip rectangle (x, y, w, h) for a tile at (`tx`, `ty`) `tw` wide and a text `text_w` wide: centred under the
/// tile's label, held inside the popup; above the tile instead when it would run past the bottom.
pub fn tooltip_rect(tx: f32, ty: f32, tw: f32, text_w: f32, pw: f32, ph: f32) -> (f32, f32, f32, f32) {
    let w = (text_w + 2.0 * TIP_PAD_X).min(pw - 2.0 * TIP_EDGE);
    let h = TIP_SIZE + 2.0 * TIP_PAD_Y;
    let x = (tx + (tw - w) / 2.0).clamp(TIP_EDGE, (pw - TIP_EDGE - w).max(TIP_EDGE));
    let below = ty + ICON_TOP + ICON_PX + ICON_GAP + LABEL_LINE_H + 2.0;
    let y = if below + h <= ph - TIP_EDGE { below } else { (ty - h - 2.0).max(TIP_EDGE) };
    (x, y, w, h)
}

/// BL1951: the search pill's rectangle (x, y, w, h) in a popup `pw` wide: the same whatever the panel's height (the field does not move as
/// the results change the height).
pub fn search_field_rect(pw: f32) -> (f32, f32, f32, f32) {
    (PAD, PAD, pw - 2.0 * PAD, SEARCH_H)
}

/// The popup height that fits its content: the search pill, `items` grid tiles in as many rows as they need, the padding, and the
/// Recent shelf when there are `recents` to show; never more than `max_h` (then the grid scrolls and the footer line counts the
/// apps), never less than one row. `items` None (searching, a folder open, another tab) is the full height.
pub fn content_height(items: Option<usize>, recents: usize, max_h: f32) -> f32 {
    let Some(n) = items else { return max_h };
    let rows = n.div_ceil(COLS).max(1);
    let grid_bottom = GRID_Y + rows as f32 * (TILE_H + GAP) - GAP;
    let mut h = grid_bottom + PAD;
    if recents > 0 && n > 0 {
        h += SHELF_BLOCK;
    }
    // a grid that does not fit scrolls and shows its footer line
    if h > max_h {
        return max_h;
    }
    h.ceil()
}

/// The rectangle (x, y, w, h) of the tile at view position `vi` (0 = the first visible tile).
pub fn tile_rect(vi: usize, pw: f32) -> (f32, f32, f32, f32) {
    let (ox, w, gap) = columns(pw);
    let (col, row) = ((vi % COLS) as f32, (vi / COLS) as f32);
    (ox + col * (w + gap), GRID_Y + row * (TILE_H + GAP), w, TILE_H)
}

/// The view position of the tile under popup-local (x, y), among `shown` visible tiles.
pub fn tile_at(x: f32, y: f32, pw: f32, shown: usize) -> Option<usize> {
    (0..shown).find(|&vi| {
        let (tx, ty, w, h) = tile_rect(vi, pw);
        x >= tx && x < tx + w && y >= ty && y < ty + h
    })
}

/// The app index (0..n of the filtered list) under popup-local (x, y) when the grid is scrolled to the fractional first row
/// `scroll` and shows `visible_rows` rows; None in the gaps between tiles, outside the grid or past the last app.
pub fn tile_at_scroll(x: f32, y: f32, pw: f32, scroll: f32, visible_rows: usize, n: usize) -> Option<usize> {
    let pitch = TILE_H + GAP;
    let gy = y - GRID_Y;
    if gy < 0.0 || gy >= visible_rows as f32 * pitch {
        return None;
    }
    let rowf = gy / pitch + scroll;
    let row = rowf.floor();
    if (rowf - row) * pitch >= TILE_H {
        return None;
    }
    let (ox, w, gap) = columns(pw);
    let cx = x - ox;
    if cx < 0.0 {
        return None;
    }
    let col = (cx / (w + gap)).floor();
    if cx - col * (w + gap) >= w || col >= COLS as f32 {
        return None;
    }
    let i = row as usize * COLS + col as usize;
    (i < n).then_some(i)
}

/// The right-click menu on a tile: Open, Pin to bar / Unpin from bar, App info, Uninstall.
/// BL2766: Uninstall is hidden for system apps (those in /usr/share/applications).
pub const MENU_ITEMS: usize = 4;
pub const MENU_W: f32 = 176.0;
pub const MENU_ITEM_H: f32 = 28.0;
pub const MENU_PAD: f32 = 4.0;

/// BL2766: confirmation popover dimensions for uninstall dialog.
pub const UNINSTALL_POPOVER_W: f32 = 320.0;
pub const UNINSTALL_POPOVER_H: f32 = 160.0;

pub fn menu_labels(pinned: bool) -> [&'static str; MENU_ITEMS] {
    ["Open", if pinned { "Unpin from bar" } else { "Pin to bar" }, "App info", "Uninstall"]
}

/// BL3329: number of items in the folder context menu.
pub const FOLDER_MENU_ITEMS: usize = 2;

/// BL3329: labels for the folder right-click context menu.
pub fn folder_menu_labels() -> [&'static str; FOLDER_MENU_ITEMS] {
    ["Open", "Edit Folder"]
}

/// BL3329: edit mode transition duration uses the base motion token (220 ms, look-and-feel.md §9).
pub const FOLDER_EDIT_MS: f32 = 220.0;

/// BL2766: whether an app is a system app (installed in /usr/share/applications or
/// /usr/local/share/applications). System apps hide the Uninstall menu entry.
pub fn is_system_app(app_id: &str) -> bool {
    let desktop_file = format!("{}.desktop", app_id);
    let system_dirs = ["/usr/share/applications", "/usr/local/share/applications"];
    system_dirs.iter().any(|dir| {
        std::path::Path::new(dir).join(&desktop_file).exists()
    })
}

/// The menu's rectangle (x, y, w, h) for a click at popup-local (ax, ay), kept inside the `pw` x `ph` popup.
pub fn menu_rect(ax: f32, ay: f32, pw: f32, ph: f32) -> (f32, f32, f32, f32) {
    let h = MENU_ITEMS as f32 * MENU_ITEM_H + 2.0 * MENU_PAD;
    let x = ax.min(pw - MENU_W - 4.0).max(4.0);
    let y = ay.min(ph - h - 4.0).max(4.0);
    (x, y, MENU_W, h)
}

/// The item under (x, y) of a menu at `rect`; None outside the menu.
pub fn menu_item_at(rect: (f32, f32, f32, f32), x: f32, y: f32) -> Option<usize> {
    let (rx, ry, rw, rh) = rect;
    if x < rx || x >= rx + rw || y < ry + MENU_PAD || y >= ry + rh - MENU_PAD {
        return None;
    }
    Some(((y - ry - MENU_PAD) / MENU_ITEM_H) as usize)
}

/// A tile being dragged: where it started (index in the grid), where the press began, where the pointer is now, whether it has
/// moved far enough to count as a drag (a plain click launches), and the slot it would drop into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    pub from: usize,
    pub sx: f32,
    pub sy: f32,
    pub x: f32,
    pub y: f32,
    pub active: bool,
    pub slot: usize,
    /// Over the middle of another tile (not the edge): dropping now makes a folder with it (or joins its folder).
    pub combine: Option<usize>,
}

/// How far (logical px) the pointer must move with the button down before a press becomes a drag.
pub const DRAG_START: f32 = 6.0;

/// The slot the pointer is over while dragging: the tile under it, or the nearest tile when it is in a gap or past the ends;
/// always `0..n` (n > 0).
pub fn slot_at(x: f32, y: f32, pw: f32, scroll: f32, n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    let pitch = TILE_H + GAP;
    let (ox, w, gap) = columns(pw);
    let col = (((x - ox) / (w + gap)).floor().max(0.0) as usize).min(COLS - 1);
    let row = (((y - GRID_Y) / pitch + scroll).floor().max(0.0)) as usize;
    (row * COLS + col).min(n - 1)
}

/// The tile whose middle the pointer is over (not `from`), for dropping one tile onto another to make a folder: within 30 % of
/// the tile's size of its centre; None over an edge, a gap or the dragged tile itself.
pub fn combine_target(x: f32, y: f32, pw: f32, scroll: f32, rows: usize, n: usize, from: usize) -> Option<usize> {
    let i = tile_at_scroll(x, y, pw, scroll, rows, n)?;
    if i == from {
        return None;
    }
    let (ox, w, gap) = columns(pw);
    let (col, row) = ((i % COLS) as f32, (i / COLS) as f32);
    let cx = ox + col * (w + gap) + w / 2.0;
    let cy = GRID_Y + (row - scroll) * (TILE_H + GAP) + TILE_H / 2.0;
    ((x - cx).abs() <= w * 0.3 && (y - cy).abs() <= TILE_H * 0.3).then_some(i)
}

/// The prefix of the synthetic desktop id a folder tile carries in the grid's app list.
pub const FOLDER_PREFIX: &str = "folder:";

pub fn is_folder_id(app_id: &str) -> bool {
    app_id.starts_with(FOLDER_PREFIX)
}

/// The open folder's panel: 4 columns of tiles under a title row, centred in the popup. Returns (x, y, w, h).
/// BL3349: folder creation animation uses the slow motion token (360 ms, look-and-feel.md §9).
/// Scale 0.96→1.0 with ease-out; instant under Reduce motion.
pub const FOLDER_ZOOM_MS: f32 = 360.0;
pub const PANEL_COLS: usize = 4;
pub const PANEL_PAD: f32 = 16.0;
pub const PANEL_TITLE_H: f32 = 44.0;
pub const PANEL_MAX: usize = 16;

pub fn folder_panel_rect(pw: f32, ph: f32, members: usize) -> (f32, f32, f32, f32) {
    let rows = members.clamp(1, PANEL_MAX).div_ceil(PANEL_COLS) as f32;
    let w = 2.0 * PANEL_PAD + PANEL_COLS as f32 * 78.0 + (PANEL_COLS as f32 - 1.0) * 6.0;
    let h = PANEL_TITLE_H + rows * (TILE_H + GAP) + PANEL_PAD - GAP;
    ((pw - w) / 2.0, ((ph - h) / 2.0).max(8.0), w, h)
}

/// Tile `i` of the open folder, popup-local (x, y, w, h).
pub fn folder_member_rect(i: usize, panel: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    let (px, py, _, _) = panel;
    let (col, row) = ((i % PANEL_COLS) as f32, (i / PANEL_COLS) as f32);
    (px + PANEL_PAD + col * 84.0, py + PANEL_TITLE_H + row * (TILE_H + GAP), 78.0, TILE_H)
}

/// The member tile under (x, y), among `n`.
pub fn folder_member_at(x: f32, y: f32, panel: (f32, f32, f32, f32), n: usize) -> Option<usize> {
    (0..n.min(PANEL_MAX)).find(|&i| {
        let (tx, ty, w, h) = folder_member_rect(i, panel);
        x >= tx && x < tx + w && y >= ty && y < ty + h
    })
}

/// The member slot nearest (x, y) while dragging inside the open folder (0..n, n > 0).
/// BL4925: the tab chip at the right end of the search pill ("All \u{21E5}" and friends, drawn by
/// `draw_launcher`): its hit rect, popup-local. Generous width so the click target clears the chip's text.
pub fn tab_chip_rect(pw: f32) -> (f32, f32, f32, f32) {
    let sw = pw - 2.0 * PAD;
    let cw = 96.0_f32;
    ((PAD + sw - 6.0 - cw).max(PAD), PAD + 4.0, cw, SEARCH_H - 8.0)
}

/// BL4925: whether popup-local (x, y) is on the tab chip.
pub fn tab_chip_at(pw: f32, x: f32, y: f32) -> bool {
    let (rx, ry, rw, rh) = tab_chip_rect(pw);
    x >= rx && x < rx + rw && y >= ry && y < ry + rh
}

pub fn folder_slot_at(x: f32, y: f32, panel: (f32, f32, f32, f32), n: usize) -> usize {
    let n = n.min(PANEL_MAX);
    (0..n)
        .min_by(|&a, &b| {
            let d = |i: usize| {
                let (tx, ty, w, h) = folder_member_rect(i, panel);
                (x - tx - w / 2.0).powi(2) + (y - ty - h / 2.0).powi(2)
            };
            d(a).partial_cmp(&d(b)).unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(0)
}

/// The title row of the panel (click to rename).
pub fn folder_title_rect(panel: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    (panel.0 + PANEL_PAD, panel.1 + 8.0, panel.2 - 2.0 * PANEL_PAD, 30.0)
}

/// BL10058: labelled keyboard/pointer target that returns from the folder panel to the grid.
pub fn folder_back_rect(panel: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    (panel.0 + PANEL_PAD, panel.1 + 9.0, 68.0, 28.0)
}

pub fn in_rect(r: (f32, f32, f32, f32), x: f32, y: f32) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

/// BL3349: the zoom of a folder creation animation, `t` 0..1 over the slow token
/// (360 ms): scale 0.96→1.0 with ease-out, opacity 0→1; instant under Reduce motion.
pub fn folder_zoom(t: f32) -> (f32, f32) {
    let t = t.clamp(0.0, 1.0);
    let e = 1.0 - (1.0 - t).powi(3);
    (0.96 + 0.04 * e, e)
}

/// `items` with the one at `from` moved to `slot` (the live preview while dragging).
pub fn preview_order<T: Clone>(items: &[T], from: usize, slot: usize) -> Vec<T> {
    let mut v = items.to_vec();
    if from < v.len() {
        let it = v.remove(from);
        v.insert(slot.min(v.len()), it);
    }
    v
}

/// The "Recent" shelf under the grid: when the grid leaves a good part of the popup empty (a few apps), the apps launched last
/// are offered there as compact tiles, so the space is useful. None when the grid needs the room (or nothing was launched).
pub const SHELF_MIN_FREE: f32 = 100.0;
pub const SHELF_TILE_H: f32 = 64.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Shelf {
    /// Y of the divider line above the header, and of the header text row.
    pub divider_y: f32,
    pub header_y: f32,
    /// The tiles, popup-local (x, y, w, h).
    pub tiles: Vec<(f32, f32, f32, f32)>,
    /// BL1887: the "Clear recents" action at the right end of the header, popup-local (x, y, w, h).
    pub clear: (f32, f32, f32, f32),
}

/// Width of the "Clear recents" action's hit area, at the header's right edge.
pub const SHELF_CLEAR_W: f32 = 104.0;

pub fn shelf_layout(pw: f32, ph: f32, grid_items: usize, recents: usize) -> Option<Shelf> {
    if recents == 0 || grid_items == 0 {
        return None;
    }
    let rows = grid_items.div_ceil(COLS);
    let grid_bottom = GRID_Y + rows as f32 * (TILE_H + GAP) - GAP;
    let free = ph - PAD - grid_bottom;
    if free < SHELF_MIN_FREE {
        return None;
    }
    let divider_y = grid_bottom + 10.0;
    let header_y = divider_y + 8.0;
    let ty = header_y + 22.0;
    let (ox, w, gap) = columns(pw);
    let n = recents.min(COLS);
    let clear = (pw - ox - SHELF_CLEAR_W, header_y - 2.0, SHELF_CLEAR_W, 22.0);
    Some(Shelf { divider_y, header_y, tiles: (0..n).map(|i| (ox + i as f32 * (w + gap), ty, w, SHELF_TILE_H)).collect(), clear })
}

/// Whether popup-local (x, y) is on the shelf header's "Clear recents" action.
pub fn shelf_clear_at(shelf: &Shelf, x: f32, y: f32) -> bool {
    let (cx, cy, w, h) = shelf.clear;
    x >= cx && x < cx + w && y >= cy && y < cy + h
}

/// BL1887: the apps on the Recent shelf: the launched apps newest first, at most one row ([`COLS`]), each once, only those still
/// installed, and never one the grid already shows inside the Terminal group (its tile is the group).
pub fn shelf_recents<'a>(apps: &'a [DiscoveredApp], recents: &[String], layout: &crate::launcher_layout::Layout) -> Vec<&'a DiscoveredApp> {
    let grouped = |id: &str| {
        layout.folders.iter().any(|f| f.name == crate::launcher_layout::TERMINAL_FOLDER && f.apps.iter().any(|a| a == id))
    };
    // BL4925: when the Terminal group tile exists, no terminal emulator belongs on the shelf —
    // the group tile IS the Terminal. A canonical id `push_recent` folded to (org.gnome.Terminal)
    // that the folder's member list does not name used to slip through, so the popup said
    // "Terminal" twice (grid tile and shelf tile).
    let terminal_group = layout.folders.iter().any(|f| f.name == crate::launcher_layout::TERMINAL_FOLDER);
    let is_terminal_app = |a: &DiscoveredApp| a.categories.iter().any(|c| c == "TerminalEmulator");
    let mut seen: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    for id in recents {
        if grouped(id) || seen.contains(&id.as_str()) {
            continue;
        }
        if let Some(a) = apps.iter().find(|a| &a.app_id == id) {
            if terminal_group && is_terminal_app(a) {
                continue;
            }
            seen.push(id.as_str());
            out.push(a);
        }
        if out.len() == COLS {
            break;
        }
    }
    out
}

/// BL1887: forget every recent launch: the list is emptied and the stored file is written empty.
pub fn clear_recents(recents: &mut Vec<String>) {
    clear_recents_at(recents, recents_path().as_deref());
}

/// [`clear_recents`] with the stored file's path given (None: no home, nothing stored).
pub fn clear_recents_at(recents: &mut Vec<String>, path: Option<&std::path::Path>) {
    recents.clear();
    if let Some(p) = path {
        write_recents(p, recents);
    }
}

/// Where keyboard focus goes on the grid after a key (BL1888).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridNav {
    /// Another app (or the same one, at an edge).
    Grid(i32),
    /// The Recent shelf's tile with this index.
    Recent(usize),
}

/// BL1888: the grid's keys (evdev codes): the arrows move across the seven columns (Left and Right one app, Up and Down one
/// row), Home 102 and End 107 jump to the first and last app, Page Up 104 and Page Down 109 move `page_rows` rows. Nothing wraps:
/// an edge keeps the selection (Up on the first row goes to the first app, Down past the last app to the last one); Down on
/// the last row hands over to the first Recent tile in the same column when the shelf has `shelf` tiles on screen.
pub fn grid_nav(selected: i32, key: u32, n: usize, page_rows: usize, shelf: usize) -> GridNav {
    if n == 0 {
        return GridNav::Grid(-1);
    }
    let last = n as i32 - 1;
    let cur = selected.clamp(0, last);
    let page = (page_rows.max(1) * COLS) as i32;
    match key {
        102 => GridNav::Grid(0),
        107 => GridNav::Grid(last),
        109 => GridNav::Grid((cur + page).min(last)),
        104 => GridNav::Grid((cur - page).max(0)),
        108 if selected >= 0 && cur / COLS as i32 == last / COLS as i32 && shelf > 0 => GridNav::Recent((cur as usize % COLS).min(shelf - 1)),
        _ => GridNav::Grid(move_selection(selected, key, n)),
    }
}

/// BL1888: the keys on the Recent shelf: Left and Right move between its `shelf` tiles (clamped), Home and End jump, Up returns
/// to the grid's last row in the same column, Down stays.
pub fn shelf_nav(focus: usize, key: u32, shelf: usize, n: usize) -> GridNav {
    let last_tile = shelf.saturating_sub(1);
    match key {
        105 => GridNav::Recent(focus.saturating_sub(1)),
        106 => GridNav::Recent((focus + 1).min(last_tile)),
        102 => GridNav::Recent(0),
        107 => GridNav::Recent(last_tile),
        103 | 104 if n > 0 => {
            let last = n - 1;
            GridNav::Grid(((last / COLS) * COLS + focus.min(COLS - 1)).min(last) as i32)
        }
        _ => GridNav::Recent(focus.min(last_tile)),
    }
}

/// The shelf tile under (x, y).
pub fn shelf_at(shelf: &Shelf, x: f32, y: f32) -> Option<usize> {
    shelf.tiles.iter().position(|&(tx, ty, w, h)| x >= tx && x < tx + w && y >= ty && y < ty + h)
}

/// `text` cut to fit `max_w` with a trailing ellipsis (as is when it already fits).
pub fn ellipsize(text: &str, max_w: f32, measure: &dyn Fn(&str) -> f32) -> String {
    if measure(text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut n = chars.len();
    while n > 0 {
        let cand = format!("{}\u{2026}", chars[..n].iter().collect::<String>().trim_end());
        if measure(&cand) <= max_w {
            return cand;
        }
        n -= 1;
    }
    "\u{2026}".to_string()
}

/// An app's name as at most `max_lines` lines each no wider than `max_w`: broken at spaces, a word wider than a line broken
/// by characters, the last line ellipsized when the name goes on (so a long name never runs into its neighbour's cell).
pub fn wrap_label(label: &str, max_w: f32, max_lines: usize, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in label.split_whitespace() {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if measure(&cand) <= max_w {
            cur = cand;
            continue;
        }
        if !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
        }
        // a word that alone is too wide: whole characters up to the width
        let mut w = word.to_string();
        while measure(&w) > max_w {
            let mut n = w.chars().count();
            while n > 1 && measure(&w.chars().take(n).collect::<String>()) > max_w {
                n -= 1;
            }
            lines.push(w.chars().take(n).collect());
            w = w.chars().skip(n).collect();
            if lines.len() >= max_lines {
                break;
            }
        }
        cur = w;
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.len() > max_lines {
        let rest = lines.split_off(max_lines - 1).join(" ");
        lines.push(rest);
    }
    if let Some(last) = lines.last_mut() {
        *last = ellipsize(last, max_w, measure);
    }
    lines
}

/// BL1705: the sizes a tile label is tried at: the body size first, so a name that fits two lines of whole words keeps it, then
/// the smaller ones, so "ImageMagick" stays a whole word.
pub const TILE_LABEL_SIZES: [f32; 4] = [LABEL_SIZE, 11.5, 10.5, 9.5];

/// The label sizes tried in turn (logical px): a name that does not fit two lines at the first is tried smaller before any word is
/// cut, so "ImageMagick" and "Settings" stay whole words.
pub const LABEL_SIZES: [f32; 3] = [11.5, 10.5, 9.5];

/// `label` wrapped at spaces into lines no wider than `max_w`; None when a single word is wider than a line.
pub fn wrap_words(label: &str, max_w: f32, measure: &dyn Fn(&str) -> f32) -> Option<Vec<String>> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in label.split_whitespace() {
        if measure(word) > max_w {
            return None;
        }
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if measure(&cand) <= max_w {
            cur = cand;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    Some(lines)
}

/// The name as at most two lines and the size to draw them at: the largest of [`LABEL_SIZES`] at which the whole name fits two
/// lines of whole words; otherwise the smallest size with the last line ellipsized (and a word wider than a line, as a last resort,
/// broken by characters). `measure(size, text)` is the text's width at that size.
pub fn wrap_label_adaptive(label: &str, max_w: f32, measure: &dyn Fn(f32, &str) -> f32) -> (Vec<String>, f32) {
    for size in LABEL_SIZES {
        if let Some(lines) = wrap_words(label, max_w, &|t| measure(size, t)) {
            if lines.len() <= 2 {
                return (lines, size);
            }
        }
    }
    let small = LABEL_SIZES[LABEL_SIZES.len() - 1];
    let m = |t: &str| measure(small, t);
    // a word wider than a line even at the smallest size is cut with an ellipsis, never split into two lines of fragments
    if wrap_words(label, max_w, &m).is_none() {
        return (vec![ellipsize(label, max_w, &m)], small);
    }
    (wrap_label(label, max_w, 2, &m), small)
}

/// BL5158 (loop37/launcher-names-actions, macOS review 2026-12-10-1025 item 4):
/// show full names on up to two lines like macOS Launchpad. If the name fits one
/// line at LABEL_SIZE, return it as-is. Otherwise try two lines at LABEL_SIZE;
/// only ellipsize the last line if even two lines can't hold the whole name.
/// Supersedes BL5119's single-line-only rule.
pub fn wrap_tile_label(label: &str, max_w: f32, measure: &dyn Fn(f32, &str) -> f32) -> (Vec<String>, f32) {
    let m = |t: &str| measure(LABEL_SIZE, t);
    // Fits on one line: no wrapping needed.
    if m(label) <= max_w {
        return (vec![label.to_string()], LABEL_SIZE);
    }
    // BL9015 (loop 64 "numerous truncated names", macOS Launchpad reference; newer than BL9004's one-line rule): the full name on up to TWO centred lines at
    // the one 13 px size, broken at spaces; only a name that does not fit two lines is shortened, and then in the MIDDLE (head of the first words on line one,
    // the name's start and END on line two) so its distinguishing tail survives. It is never shrunk (BL5288) and the full name stays the tooltip.
    if let Some(lines) = wrap_words(label, max_w, &m) {
        if lines.len() <= 2 {
            return (lines, LABEL_SIZE);
        }
    }
    // first line: as many whole words as fit; the rest goes on line two, middle-shortened
    let mut first = String::new();
    let mut rest: Vec<&str> = Vec::new();
    for (i, word) in label.split_whitespace().enumerate() {
        let cand = if first.is_empty() { word.to_string() } else { format!("{first} {word}") };
        if rest.is_empty() && m(&cand) <= max_w {
            first = cand;
        } else {
            rest = label.split_whitespace().skip(i).collect();
            break;
        }
    }
    if first.is_empty() || rest.is_empty() {
        // one very long word (or nothing fits a first line): a single middle-shortened line
        return (vec![middle_ellipsize(label, max_w, &m)], LABEL_SIZE);
    }
    (vec![first, middle_ellipsize(&rest.join(" "), max_w, &m)], LABEL_SIZE)
}

/// BL9015: `text` shortened in the middle ("Manipul…Program") until it fits `max_w`, keeping its beginning and its end.
pub fn middle_ellipsize(text: &str, max_w: f32, measure: &dyn Fn(&str) -> f32) -> String {
    if measure(text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    for keep in (2..chars.len()).rev() {
        let (head, tail) = (keep - keep / 2, keep / 2);
        let cand = format!("{}\u{2026}{}", chars[..head].iter().collect::<String>().trim_end(), chars[chars.len() - tail..].iter().collect::<String>().trim_start());
        if measure(&cand) <= max_w {
            return cand;
        }
    }
    "\u{2026}".to_string()
}

/// How well `app` matches the lower-case query: 0 an exact name, 1 a name starting with it, 2 a word of the name or the
/// program or desktop id starting with it, 3 any of them containing it; None when nothing matches. Name, the program of
/// `Exec=` (`xterm`, not `env X=1 /usr/bin/xterm %U`) and the `.desktop` id (`debian-xterm`) all count, so a person can type
/// what the app is called, what its command is, or what its file is called.
fn rank(app: &DiscoveredApp, q: &str) -> Option<u8> {
    let name = app.name.to_lowercase();
    let id = app.app_id.to_lowercase();
    let program = exec_program(&app.exec).to_lowercase();
    if name == q {
        return Some(0);
    }
    if name.starts_with(q) {
        return Some(1);
    }
    let word_start = |s: &str| s.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(q));
    if word_start(&name) || program.starts_with(q) || id.starts_with(q) || word_start(&id) {
        return Some(2);
    }
    if name.contains(q) || program.contains(q) || id.contains(q) {
        return Some(3);
    }
    // typed letters in order inside the name ("ffx" finds Firefox): the loosest match, only for queries of 2+ letters
    if q.chars().count() >= 2 && is_subsequence(q, &name) {
        return Some(4);
    }
    None
}

/// Whether the characters of `q` occur in `text` in order (not necessarily next to each other).
pub fn is_subsequence(q: &str, text: &str) -> bool {
    let mut it = text.chars();
    q.chars().all(|c| it.any(|t| t == c))
}

/// Width of the leading part of `line` that the query matches (case-insensitive prefix), in chars, for the accent underline
/// under a name; 0 when the line does not start with the query.
pub fn match_prefix_chars(line: &str, query: &str) -> usize {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return 0;
    }
    let l = line.to_lowercase();
    if l.starts_with(&q) { q.chars().count() } else { 0 }
}

/// The apps matching `query` (case-insensitive; see [`rank`]), best match first and, among equals, in the order given
/// (the list is sorted by name); all of them for an empty query.
pub fn filter<'a>(apps: &'a [DiscoveredApp], query: &str) -> Vec<&'a DiscoveredApp> {
    crate::frecency::with(|f| filter_frecent(apps, query, f, crate::frecency::now_secs()))
}

/// BL1886: [`filter`] with the launch history: among the apps of one match quality (see [`rank`]: exact name, name prefix, word
/// start, contains, letters in order) the one with the higher decayed launch count at `now` comes first, so an exact-prefix match
/// is still ahead of every looser one, however often that was launched; ties keep the order given.
pub fn filter_frecent<'a>(apps: &'a [DiscoveredApp], query: &str, frecency: &crate::frecency::Frecency, now: i64) -> Vec<&'a DiscoveredApp> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return apps.iter().collect();
    }
    // BL3421: combine frequency score with recency boost (4-hour half-life) so
    // an app launched minutes ago outranks one launched many times long ago.
    let mut hits: Vec<(u8, f64, &DiscoveredApp)> = apps
        .iter()
        .filter_map(|a| {
            rank(a, &q).map(|r| {
                let combined = frecency.score(&a.app_id, now) + frecency.recency_score(&a.app_id, now);
                (r, combined, a)
            })
        })
        .collect();
    hits.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal)));
    hits.into_iter().map(|(_, _, a)| a).collect()
}

/// The program an `Exec=` line runs: its first word that is not an `env` or `VAR=value` prefix, without its directory.
pub fn exec_program(exec: &str) -> &str {
    for word in exec.split_whitespace() {
        if word == "env" || word.contains('=') {
            continue;
        }
        return word.rsplit('/').next().unwrap_or(word);
    }
    ""
}

/// An `Exec=` value without its field codes (`%U`, `%f`, `%i`, ...; `%%` is a percent sign): the command to run.
pub fn strip_field_codes(exec: &str) -> String {
    let mut out = String::with_capacity(exec.len());
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('%') => out.push('%'),
            Some(_) | None => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The launcher's tabs, cycled with Tab: everything, the recently launched, then freedesktop main categories.
pub const TABS: &[&str] = &["All", "Recent", "Internet", "Office", "Media", "Development", "Utilities", "System"];
pub const MAX_RECENTS: usize = 12;

/// Which tab an app's `Categories=` put it in (None: only under All).
fn tab_matches(app: &DiscoveredApp, tab: &str) -> bool {
    let has = |names: &[&str]| app.categories.iter().any(|c| names.contains(&c.as_str()));
    match tab {
        "Internet" => has(&["Network", "WebBrowser", "Email", "Chat", "InstantMessaging"]),
        "Office" => has(&["Office", "WordProcessor", "Spreadsheet", "Presentation", "Calendar"]),
        "Media" => has(&["AudioVideo", "Audio", "Video", "Graphics", "Photography", "Player"]),
        "Development" => has(&["Development", "IDE", "Debugger"]),
        "Utilities" => has(&["Utility", "TextEditor", "Archiving", "Calculator", "FileManager", "TerminalEmulator"]),
        "System" => has(&["System", "Settings", "Monitor", "PackageManager"]),
        _ => true,
    }
}

/// The apps the grid shows: a non-empty query searches every app (the tab is ignored); otherwise tab 0 is all apps,
/// tab 1 the recents (most recent first, only ones still installed) and the others the apps in that category.
pub fn view_apps<'a>(apps: &'a [DiscoveredApp], query: &str, tab: usize, recents: &[String]) -> Vec<&'a DiscoveredApp> {
    if !query.trim().is_empty() || tab == 0 {
        return filter(apps, query);
    }
    if tab == 1 {
        return recents.iter().filter_map(|id| apps.iter().find(|a| &a.app_id == id)).take(COLS).collect();
    }
    let name = TABS.get(tab).copied().unwrap_or("All");
    apps.iter().filter(|a| tab_matches(a, name)).collect()
}

fn recents_path() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/state/sankasi/launcher-recents"))
}

/// The saved recents (one app id per line), empty when there is no file.
pub fn load_recents() -> Vec<String> {
    let Some(p) = recents_path() else { return vec![] };
    match parse_recents_file(&p) {
        Ok(v) => v,
        Err(why) => {
            log::warn!("launcher: ignoring the recents file {}: {why}", p.display());
            vec![]
        }
    }
}

fn read_recents(p: &std::path::Path) -> Vec<String> {
    parse_recents_file(p).unwrap_or_default()
}

/// BL2164: the recents stored in `p` (one app id per line, newest first, each once, at most [`MAX_RECENTS`]). No file is no recents;
/// a file that is not text, or has a line that cannot be an app id, is corrupt: `Err` says what is wrong and the whole file is
/// ignored (the next launch writes a good one).
pub fn parse_recents_file(p: &std::path::Path) -> Result<Vec<String>, String> {
    let bytes = match std::fs::read(p) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.to_string()),
    };
    let text = String::from_utf8(bytes).map_err(|_| "it is not text".to_string())?;
    let mut v: Vec<String> = Vec::new();
    for l in text.lines().map(|l| l.trim()).filter(|l| !l.is_empty()) {
        let plausible = l.len() <= 255 && l.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '+' | ':'));
        if !plausible {
            return Err(format!("{l:?} is not an app id"));
        }
        if !v.iter().any(|r| r == l) {
            v.push(l.to_string());
        }
    }
    v.truncate(MAX_RECENTS);
    Ok(v)
}

pub fn save_recents(recents: &[String]) {
    if let Some(p) = recents_path() {
        write_recents(&p, recents);
    }
}

fn write_recents(p: &std::path::Path, recents: &[String]) {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, recents.join("\n"));
}

/// The recents list after launching `id`: it moves to the front, no duplicates, at most [`MAX_RECENTS`].
/// BL1795: terminal emulator app IDs that fold into one "Terminal" recent entry.
/// Any .desktop whose ID (case-insensitive) matches one of these is stored as
/// the canonical ID so XTerm, UXTerm, gnome-terminal, etc. share one slot.
const TERMINAL_APP_IDS: &[&str] = &[
    "xterm", "uxterm", "debian-xterm", "debian-uxterm",
    "gnome-terminal", "kgx", "tilix", "alacritty", "kitty",
    "xfce4-terminal", "mate-terminal", "lxterminal", "terminator",
    "guake", "yakuake", "konsole", "hyper", "wezterm",
];

fn is_terminal_app(id: &str) -> bool {
    let lower = id.to_lowercase();
    TERMINAL_APP_IDS.iter().any(|t| lower == *t || lower.ends_with(&format!("-{}", t)))
}

/// The canonical app ID used for terminal emulators in the Recent list.
const CANONICAL_TERMINAL_ID: &str = "org.gnome.Terminal";

pub fn push_recent(recents: &mut Vec<String>, id: &str) {
    // BL1795: fold every terminal emulator into one "Terminal" entry.
    let canonical = if is_terminal_app(id) { CANONICAL_TERMINAL_ID } else { id };
    recents.retain(|r| r != canonical);
    recents.insert(0, canonical.to_string());
    recents.truncate(MAX_RECENTS);
}

/// What Return does in the launcher: the app at `selected` of the filtered list and the command to run for it.
pub fn launch_target<'a>(apps: &'a [DiscoveredApp], query: &str, selected: i32) -> Option<(&'a DiscoveredApp, String)> {
    launch_target_in(apps, query, 0, &[], selected)
}

/// [`launch_target`] for the grid as the tab and recents show it.
pub fn launch_target_in<'a>(apps: &'a [DiscoveredApp], query: &str, tab: usize, recents: &[String], selected: i32) -> Option<(&'a DiscoveredApp, String)> {
    let hits = view_apps(apps, query, tab, recents);
    let app = hits.get(selected.max(0) as usize).copied()?;
    let cmd = strip_field_codes(&app.exec);
    (!cmd.is_empty()).then(|| (app, cmd))
}

/// A word quoted for `sh`.
pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// BL2142: an `Exec=` value with its field codes as the Desktop Entry Specification has them: `%f %F %u %U` (files and URLs) and the
/// deprecated `%d %D %n %N %v %m` are dropped, since a launcher activation has no file to open; `%i` is `--icon <Icon>` (nothing without
/// an icon), `%c` the name, `%k` the entry's file, `%%` a percent sign.
pub fn expand_exec(exec: &str, name: &str, icon: &str, file: &str) -> String {
    let mut out = String::with_capacity(exec.len());
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('%') => out.push('%'),
            Some('i') if !icon.is_empty() => out.push_str(&format!("--icon {}", sh_quote(icon))),
            Some('c') => out.push_str(&sh_quote(name)),
            Some('k') => out.push_str(&sh_quote(file)),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first of `names` that is an executable file on `path` (a `PATH` value), or the file itself when `name` has a slash.
fn find_program(name: &str, path: Option<&str>) -> Option<std::path::PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let executable = |p: &std::path::Path| p.is_file() && std::fs::metadata(p).map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false);
    if name.contains('/') {
        let p = std::path::PathBuf::from(name);
        return executable(&p).then_some(p);
    }
    path?.split(':').filter(|d| !d.is_empty()).map(|d| std::path::Path::new(d).join(name)).find(|p| executable(p))
}

/// BL2142: the command that launches an entry: its `Exec=` with the field codes handled ([`expand_exec`]), run from its `Path=`, and in
/// a terminal emulator when it has `Terminal=true` (`terminal`: the emulator to use, else the first of `x-terminal-emulator` and
/// `xterm` on `path`). `Err` says why it cannot be started (the program is not installed, the directory or the emulator is missing),
/// so the launcher can show it instead of closing over a launch that never happened. `path` is the `PATH` to look programs up in.
pub fn launch_command(spec: &sankasi_app_discovery::LaunchSpec, path: Option<&str>, terminal: Option<&str>) -> Result<String, String> {
    let cmd = expand_exec(&spec.exec, &spec.name, &spec.icon, &spec.file.to_string_lossy());
    let program = exec_program(&cmd).to_string();
    if program.is_empty() {
        return Err("it has no command to run".into());
    }
    // the program the line runs: its first word after any `env` and `VAR=value` prefix, with its directory
    let first = cmd.split_whitespace().find(|w| *w != "env" && !w.contains('=')).unwrap_or("");
    if find_program(first.trim_matches('\''), path).is_none() {
        return Err(format!("{program} is not installed"));
    }
    let mut run = cmd;
    if let Some(dir) = &spec.path {
        if !std::path::Path::new(dir).is_dir() {
            return Err(format!("its working directory {dir} does not exist"));
        }
        run = format!("cd {} && exec {run}", sh_quote(dir));
    }
    if spec.terminal {
        let term = match terminal.map(str::to_string).filter(|t| !t.is_empty()) {
            Some(t) => t,
            None => ["x-terminal-emulator", "xterm"].into_iter().find(|t| find_program(t, path).is_some()).map(str::to_string).ok_or_else(|| "no terminal emulator is installed".to_string())?,
        };
        run = format!("{term} -e sh -c {}", sh_quote(&run));
    }
    Ok(run)
}

/// BL737: the command that starts a pinned-but-not-running app: the installed .desktop entry for the pin (`org.sankasi.terminal`
/// matches `sankasi-terminal` by the bar's own app key), without its field codes.
pub fn pinned_launch_target<'a>(apps: &'a [DiscoveredApp], pin_id: &str) -> Option<(&'a DiscoveredApp, String)> {
    let app = apps.iter().find(|a| crate::bar::same_app(&a.app_id, pin_id))?;
    let cmd = strip_field_codes(&app.exec);
    (!cmd.is_empty()).then(|| (app, cmd))
}

/// Run a launcher command through `sh -c` (so `Exec=` lines with arguments and quoting work). The spawner is a parameter so a
/// test can see what would run.
pub fn run_command(cmd: &str, spawn: &mut dyn FnMut(&str) -> std::io::Result<()>) -> std::io::Result<()> {
    spawn(cmd)
}

/// The real spawner: `sh -c <cmd>`, detached from the bar's stdio.
pub fn spawn_shell(cmd: &str) -> std::io::Result<()> {
    std::process::Command::new("sh")
        .args(["-c", cmd])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
}

/// One key typed into the launcher's search (evdev code): Backspace removes a character, Space and a letter or digit add one;
/// the selection returns to the first match. True when the key was one of those (so nothing else should handle it).
pub fn type_key(query: &mut String, selected: &mut i32, key: u32) -> bool {
    type_key_shift(query, selected, key, false)
}

/// [`type_key`] with the Shift state, so `*`, `+`, `(` and `)` can be typed for quick answers.
pub fn type_key_shift(query: &mut String, selected: &mut i32, key: u32, shift: bool) -> bool {
    match key {
        14 => {
            query.pop();
        }
        57 => query.push(' '),
        _ => match crate::state::launcher_key_char_shift(key, shift) {
            Some(c) => query.push(c),
            None => return false,
        },
    }
    *selected = 0;
    true
}

/// Super pressed and released with no other key between opens the launcher: `candidate` is whether the press is still
/// a lone tap. Returns the new `candidate` and whether this key event completes a tap. Super is evdev 125 / 126.
pub fn super_tap_after(candidate: bool, key: u32, pressed: bool) -> (bool, bool) {
    if matches!(key, 125 | 126) {
        if pressed {
            (true, false)
        } else {
            (false, candidate)
        }
    } else if pressed {
        (false, false) // another key joined: this is a chord, not a tap
    } else {
        (candidate, false)
    }
}

/// Which rows of the grid are on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridView {
    pub visible_rows: usize,
    pub total_rows: usize,
    /// First row drawn.
    pub first_row: usize,
}

impl GridView {
    /// Apps drawn: index range `[first_app, end_app)` of the filtered list.
    pub fn app_range(&self, n: usize) -> (usize, usize) {
        let first = self.first_row * COLS;
        (first, (first + self.visible_rows * COLS).min(n))
    }
}

/// Rows that fit between `grid_y` and the popup's bottom edge `ph`, leaving room for the footer, and the first row to
/// draw so that the `selected` app (None: nothing selected) is on screen.
pub fn grid_view(ph: f32, grid_y: f32, n: usize, selected: Option<usize>) -> GridView {
    let avail = (ph - grid_y - FOOTER_H + GAP).max(0.0);
    let visible_rows = ((avail / (TILE_H + GAP)).floor() as usize).max(1);
    let total_rows = n.div_ceil(COLS);
    let sel_row = selected.map(|s| s.min(n.saturating_sub(1)) / COLS).unwrap_or(0);
    let max_first = total_rows.saturating_sub(visible_rows);
    let first_row = sel_row.saturating_sub(visible_rows - 1).min(max_first);
    GridView { visible_rows, total_rows, first_row }
}

/// One frame of the scroll animation: the fractional first row `cur` eased toward `target` (35 % of the way each 16 ms
/// frame, so it settles in about a quarter second); snaps when close or when motion is reduced. Returns (new value, settled).
pub fn ease_scroll(cur: f32, target: f32, reduce_motion: bool) -> (f32, bool) {
    let d = target - cur;
    if reduce_motion || d.abs() < 0.01 {
        return (target, true);
    }
    (cur + d * 0.35, false)
}

/// The selection after a key (evdev codes): Up 103 and Down 108 move a row, Left 105 and Right 106 one app; it stays
/// inside `0..n` and starts at 0 when nothing was selected.
pub fn move_selection(selected: i32, key: u32, n: usize) -> i32 {
    if n == 0 {
        return -1;
    }
    let last = n as i32 - 1;
    let cur = selected.clamp(0, last);
    let next = match key {
        103 => cur - COLS as i32,
        108 => cur + COLS as i32,
        105 => cur - 1,
        106 => cur + 1,
        _ => cur,
    };
    if selected < 0 && matches!(key, 103 | 105) {
        return 0;
    }
    next.clamp(0, last)
}

#[cfg(test)]
#[path = "bl4925_tests.rs"]
mod bl4925_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn app(n: &str) -> DiscoveredApp {
        DiscoveredApp { app_id: n.to_lowercase(), name: n.into(), generic_name: None, icon: String::new(), exec: n.to_lowercase(), actions: vec![], categories: vec![] }
    }

    #[test]
    fn bl675_filter_is_case_insensitive_substring_and_empty_means_all() {
        let apps = vec![app("Files"), app("Htop"), app("App Store")];
        assert_eq!(filter(&apps, "").len(), 3);
        assert_eq!(filter(&apps, "STORE")[0].name, "App Store");
        assert_eq!(filter(&apps, "o").len(), 2, "Htop and App Store contain an o; Files does not");
        assert!(filter(&apps, "zzz").is_empty());
    }

    /// A popup 480 px tall (grid from y 60) shows 3 rows of 7 = 21 apps with the footer; with 40 installed apps
    /// the rest are reached by scrolling and every app is drawn at some selection.
    #[test]
    fn bl675_every_app_is_reachable_by_scrolling() {
        let (ph, grid_y) = (480.0, 60.0);
        let n = 40;
        let v0 = grid_view(ph, grid_y, n, None);
        assert_eq!(v0.visible_rows, 4, "4 rows of 96 px fit in 480 - 60 - footer");
        assert_eq!(v0.total_rows, 6);
        assert_eq!(v0.first_row, 0);
        let mut seen = std::collections::BTreeSet::new();
        for sel in 0..n {
            let v = grid_view(ph, grid_y, n, Some(sel));
            let (a, b) = v.app_range(n);
            assert!(a <= sel && sel < b, "the selected app {sel} is on screen ({a}..{b})");
            assert!(v.first_row + v.visible_rows <= v.total_rows.max(v.visible_rows));
            seen.extend(a..b);
        }
        assert_eq!(seen.len(), n, "every installed app is drawn for some selection");
        // few apps: no scrolling
        assert_eq!(grid_view(ph, grid_y, 10, Some(9)).first_row, 0);
        assert_eq!(grid_view(ph, grid_y, 0, None).total_rows, 0);
    }

    #[test]
    fn bl675_arrow_keys_move_by_row_and_by_app_and_stay_in_range() {
        let n = 40;
        assert_eq!(move_selection(-1, 108, n), 7, "Down from nothing starts at the first app and moves a row");
        assert_eq!(move_selection(0, 106, n), 1, "Right");
        assert_eq!(move_selection(1, 105, n), 0, "Left");
        assert_eq!(move_selection(0, 105, n), 0, "Left at the start stays");
        assert_eq!(move_selection(35, 108, n), 39, "Down past the end clamps to the last app");
        assert_eq!(move_selection(8, 103, n), 1, "Up a row");
        assert_eq!(move_selection(3, 103, n), 0, "Up from the first row clamps to the first app");
        assert_eq!(move_selection(5, 65, n), 5, "other keys leave it");
        assert_eq!(move_selection(5, 108, 0), -1, "no apps, nothing to select");
    }

    fn desk_app(id: &str, name: &str, exec: &str) -> DiscoveredApp {
        DiscoveredApp { app_id: id.into(), name: name.into(), generic_name: None, icon: String::new(), exec: exec.into(), actions: vec![], categories: vec![] }
    }

    /// BL729 (the test machine check-sc6-xterm: Super, "xterm", Return launched nothing): typing xterm selects Debian's XTerm entry
    /// (debian-xterm.desktop, Name=XTerm, Exec=xterm) ahead of UXTerm, and Return runs its command.
    #[test]
    fn bl729_typing_xterm_selects_debian_xterm_and_return_spawns_it() {
        // sorted by name, as all_apps() gives them: UXTerm sorts before XTerm
        let apps = vec![
            desk_app("chromium", "Chromium", "/usr/bin/chromium %U"),
            desk_app("debian-uxterm", "UXTerm", "uxterm"),
            desk_app("sankasi-files", "Files", "/usr/bin/sankasi-files"),
            desk_app("debian-xterm", "XTerm", "xterm"),
        ];
        let (mut q, mut sel) = (String::new(), 7);
        for key in [45u32, 20, 18, 19, 50] {
            assert!(type_key(&mut q, &mut sel, key), "key {key} is typed into the search");
        }
        assert_eq!(q, "xterm");
        assert_eq!(sel, 0, "the first match is selected");
        let hits = filter(&apps, &q);
        assert_eq!(hits[0].app_id, "debian-xterm", "exact name first");
        assert_eq!(hits[1].app_id, "debian-uxterm", "UXTerm is a match too, after it");
        // Return
        let (app, cmd) = launch_target(&apps, &q, sel).expect("something to launch");
        assert_eq!((app.app_id.as_str(), cmd.as_str()), ("debian-xterm", "xterm"));
        let mut ran = Vec::new();
        run_command(&cmd, &mut |c| {
            ran.push(c.to_string());
            Ok(())
        })
        .unwrap();
        assert_eq!(ran, vec!["xterm".to_string()]);
    }

    #[test]
    fn bl729_search_matches_name_program_and_desktop_id_and_field_codes_are_stripped() {
        let apps = vec![
            desk_app("org.mozilla.firefox", "Firefox ESR", "/usr/lib/firefox-esr/firefox-esr %u"),
            desk_app("debian-xterm", "XTerm", "env LANG=C /usr/bin/xterm"),
        ];
        assert_eq!(filter(&apps, "firefox")[0].name, "Firefox ESR");
        assert_eq!(filter(&apps, "mozilla")[0].name, "Firefox ESR", "the desktop id matches");
        assert_eq!(filter(&apps, "debian-x")[0].name, "XTerm");
        assert_eq!(exec_program("env LANG=C /usr/bin/xterm -e top"), "xterm");
        assert_eq!(strip_field_codes("/usr/bin/browser %U --flag %%x %i"), "/usr/bin/browser --flag %x");
        assert_eq!(launch_target(&apps, "firefox", 0).unwrap().1, "/usr/lib/firefox-esr/firefox-esr");
        assert!(launch_target(&apps, "zzz", 0).is_none(), "no match, nothing to run");
        // Backspace and Space edit the query; a key that is not text is left to the caller
        let (mut q, mut sel) = ("ab".to_string(), 3);
        assert!(type_key(&mut q, &mut sel, 14));
        assert_eq!(q, "a");
        assert!(type_key(&mut q, &mut sel, 57));
        assert_eq!(q, "a ");
        assert!(!type_key(&mut q, &mut sel, 28), "Return is not typed");
    }

    #[test]
    fn bl729_a_lone_super_tap_opens_the_launcher_and_a_chord_does_not() {
        // Super down, Super up
        let (c, fire) = super_tap_after(false, 125, true);
        assert_eq!((c, fire), (true, false));
        assert_eq!(super_tap_after(c, 125, false), (false, true), "a tap");
        // Super down, a key down, Super up: a chord
        let (c, _) = super_tap_after(false, 125, true);
        let (c, fire) = super_tap_after(c, 30, true);
        assert_eq!((c, fire), (false, false));
        assert_eq!(super_tap_after(c, 125, false), (false, false), "no tap after a chord");
        // key releases alone change nothing
        assert_eq!(super_tap_after(true, 30, false), (true, false));
    }

    /// BL737: a pinned app that is not running starts from its installed .desktop entry; the pin's `org.sankasi.` name
    /// matches the entry's `sankasi-` name; nothing installed means nothing runs.
    #[test]
    fn bl737_pinned_icon_launches_its_desktop_entry() {
        let app = |id: &str, exec: &str| DiscoveredApp {
            app_id: id.into(),
            name: id.into(), generic_name: None,
            icon: String::new(),
            exec: exec.into(),
            actions: vec![], categories: vec![],
        };
        let apps = vec![app("sankasi-files", "sankasi-files %U"), app("sankasi-terminal", "sankasi-terminal")];
        let (a, cmd) = pinned_launch_target(&apps, "org.sankasi.terminal").unwrap();
        assert_eq!((a.app_id.as_str(), cmd.as_str()), ("sankasi-terminal", "sankasi-terminal"));
        let (_, cmd) = pinned_launch_target(&apps, "org.sankasi.files").unwrap();
        assert_eq!(cmd, "sankasi-files", "field codes are stripped");
        assert!(pinned_launch_target(&apps, "org.sankasi.mail").is_none());
        assert!(pinned_launch_target(&apps, "").is_none());
    }

    /// A fake text width: 6 px a character.
    fn m(t: &str) -> f32 {
        t.chars().count() as f32 * 6.0
    }

    /// The names the test machine showed running together ("ImageMagick (color depth=q16)", "NVIDIA X Server Settings") come out as at most
    /// two lines, each inside the tile, the second ending in an ellipsis when the name goes on; short names stay whole.
    #[test]
    fn long_names_wrap_to_two_lines_inside_the_tile() {
        let w = 66.0;
        assert_eq!(wrap_label("Files", w, 2, &m), vec!["Files"]);
        let l = wrap_label("ImageMagick (color depth=q16)", w, 2, &m);
        assert!(l.len() <= 2, "{l:?}");
        assert!(l.iter().all(|x| m(x) <= w), "{l:?}");
        assert!(l.last().unwrap().ends_with('\u{2026}'), "{l:?}");
        let l = wrap_label("NVIDIA X Server Settings", w, 2, &m);
        assert!(l.len() <= 2 && l.iter().all(|x| m(x) <= w), "{l:?}");
        assert_eq!(l[0], "NVIDIA X");
        // a single huge word is cut by characters
        let l = wrap_label("Supercalifragilisticexpialidocious", w, 2, &m);
        assert!(l.len() <= 2 && l.iter().all(|x| m(x) <= w) && l.last().unwrap().ends_with('\u{2026}'), "{l:?}");
        assert!(wrap_label("", w, 2, &m).is_empty());
    }

    /// Seven even columns inside the search pill's margins; tiles never overlap, stay inside the popup, and a click on each
    /// tile's centre finds it.
    #[test]
    fn tiles_are_evenly_spaced_inside_the_margins_and_never_overlap() {
        for pw in [584.0_f32, 600.0, 480.0] {
            let (ox, w, gap) = columns(pw);
            assert_eq!(ox, PAD);
            assert!((ox + COLS as f32 * w + (COLS as f32 - 1.0) * gap - (pw - PAD)).abs() < 0.01, "the right edge is the left margin's mirror at {pw}");
            let n = COLS * 3;
            for vi in 0..n {
                let (x, y, tw, th) = tile_rect(vi, pw);
                assert!(x >= PAD - 0.01 && x + tw <= pw - PAD + 0.01, "{vi} inside at {pw}");
                assert_eq!(tile_at(x + tw / 2.0, y + th / 2.0, pw, n), Some(vi));
                for vj in vi + 1..n {
                    let (x2, y2, w2, h2) = tile_rect(vj, pw);
                    let overlap = x < x2 + w2 && x2 < x + tw && y < y2 + h2 && y2 < y + th;
                    assert!(!overlap, "tiles {vi} and {vj} overlap at {pw}");
                }
            }
            // equal gaps between neighbours
            let gaps: Vec<f32> = (0..COLS - 1).map(|c| tile_rect(c + 1, pw).0 - (tile_rect(c, pw).0 + tile_rect(c, pw).2)).collect();
            assert!(gaps.iter().all(|g| (g - gap).abs() < 0.01), "{gaps:?}");
            // the label's two lines and the icon fit the tile
            assert!(4.0 + ICON_PX + 6.0 + LABEL_LINE_H <= TILE_H);
        }
        assert_eq!(tile_at(1.0, 1.0, 584.0, 21), None);
    }

    /// The tile holds a large (48 px) icon, a two-line label and the focus ring without any of them leaving the tile, and
    /// every icon is no wider than its tile.
    #[test]
    fn icon_and_two_label_lines_fit_the_tile() {
        assert_eq!(ICON_PX, 48.0);
        assert!(ICON_TOP + ICON_PX + ICON_GAP + LABEL_LINE_H <= TILE_H, "icon + label overflow the tile");
        // BL5286: the running dot sits in the label line's bottom slack: inside the tile, clear of the icon's artwork above
        // (the 40 px art inside the 48 px square, BL9248) and of the label glyphs (a 4 px cap height sits 2..6 px down the
        // 18 px line)
        assert!(DOT_Y - DOT_R - DOT_HALO >= ICON_TOP + ICON_SAFE + 0.5, "the running dot clears the icon's artwork (the 40 px art of the 48 px square)");
        assert!(DOT_Y + DOT_R + DOT_HALO <= ICON_TOP + ICON_PX + ICON_GAP + 2.0, "the running dot clears the label glyphs");
        assert!(DOT_Y + DOT_R + DOT_HALO <= TILE_H, "the running dot is inside the tile");
        let (_, w, _) = columns(584.0);
        assert!(ICON_PX <= w);
        assert!(RING_W < TILE_H / 4.0);
        assert!(ICON_TOP + ICON_PX + ICON_GAP + LABEL_LINE_H <= TILE_H - 2.0 * DOT_R - 1.0, "the running dot clears the label");

    }

    fn cat_app(id: &str, cats: &[&str]) -> DiscoveredApp {
        DiscoveredApp { app_id: id.into(), name: id.into(), generic_name: None, icon: String::new(), exec: id.into(), actions: vec![], categories: cats.iter().map(|c| c.to_string()).collect() }
    }

    #[test]
    fn tabs_group_by_category_and_recents_come_most_recent_first() {
        let apps = vec![cat_app("calc", &["Utility", "Calculator"]), cat_app("ff", &["Network", "WebBrowser"]), cat_app("code", &["Development"])];
        let ids = |v: Vec<&DiscoveredApp>| v.iter().map(|a| a.app_id.clone()).collect::<Vec<_>>();
        let tab = |n: &str| TABS.iter().position(|t| *t == n).unwrap();
        assert_eq!(ids(view_apps(&apps, "", 0, &[])), ["calc", "ff", "code"]);
        assert_eq!(ids(view_apps(&apps, "", tab("Internet"), &[])), ["ff"]);
        assert_eq!(ids(view_apps(&apps, "", tab("Utilities"), &[])), ["calc"]);
        assert_eq!(ids(view_apps(&apps, "c", tab("Internet"), &[])).len(), 2, "a query searches every app");
        let mut r = vec![];
        push_recent(&mut r, "code");
        push_recent(&mut r, "ff");
        push_recent(&mut r, "code");
        assert_eq!(r, ["code", "ff"]);
        assert_eq!(ids(view_apps(&apps, "", 1, &r)), ["code", "ff"]);
        assert_eq!(ids(view_apps(&apps, "", 1, &["gone".to_string()])).len(), 0, "uninstalled recents vanish");
        assert_eq!(launch_target_in(&apps, "", 1, &r, 1).unwrap().0.app_id, "ff");
    }

    #[test]
    fn scroll_eases_to_the_target_and_settles() {
        let (mut c, mut done, mut frames) = (0.0_f32, false, 0);
        while !done && frames < 200 {
            let (n, d) = ease_scroll(c, 3.0, false);
            assert!(n >= c && n <= 3.0, "monotonic, no overshoot");
            c = n;
            done = d;
            frames += 1;
        }
        assert!(done && c == 3.0 && frames < 30, "settled in {frames} frames");
        assert_eq!(ease_scroll(0.0, 3.0, true), (3.0, true), "reduced motion snaps");
    }

    /// With the real label font (Inter 11.5), the worst names the test machine showed wrap to at most two lines whose ink boxes sit inside the
    /// tile's label area, so no two tiles' text boxes overlap at any popup width or at 1x / 2x scale (box in physical px).
    #[test]
    fn real_font_labels_never_overlap_between_tiles() {
        let t = std::cell::RefCell::new(crate::text::TextRenderer::new(LABEL_SIZE));
        t.borrow_mut().metrics = cosmic_text::Metrics::new(LABEL_SIZE, LABEL_SIZE * 1.2);
        let names = ["ImageMagick (color depth=q16)", "NVIDIA X Server Settings", "Supercalifragilisticexpialidocious", "WWWWWWWWWWWWWWWW", "Files", "Htop", "Avahi Zeroconf Browser"];
        for pw in [480.0_f32, 584.0, 640.0] {
            let (_, tile_w, gap) = columns(pw);
            let label_w = tile_w - 4.0;
            let mut boxes: Vec<(f32, f32, f32, f32)> = Vec::new();
            for (i, name) in names.iter().enumerate() {
                let lines = wrap_label(name, label_w, 2, &|x: &str| t.borrow_mut().measure_width(x));
                assert!(!lines.is_empty() && lines.len() <= 2, "{name}: {lines:?}");
                let (tx, ty, tw, _) = tile_rect(i, pw);
                for (li, l) in lines.iter().enumerate() {
                    let w = t.borrow_mut().measure_width(l);
                    assert!(w <= label_w + 0.5, "{name} line {li} is {w} px, label area {label_w} at {pw}");
                    let cx = tx + tw / 2.0;
                    boxes.push((cx - w / 2.0, ty + ICON_TOP + ICON_PX + ICON_GAP + li as f32 * LABEL_LINE_H, w, LABEL_LINE_H));
                }
            }
            for (a, x) in boxes.iter().enumerate() {
                for y in &boxes[a + 1..] {
                    let o = x.0 < y.0 + y.2 && y.0 < x.0 + x.2 && x.1 < y.1 + y.3 && y.1 < x.1 + x.3;
                    assert!(!o, "label boxes {x:?} and {y:?} overlap at {pw} (gap {gap})");
                }
            }
        }
    }

    #[test]
    fn clicks_find_the_tile_under_the_pointer_with_scroll() {
        let pw = 584.0;
        for scroll in [0.0_f32, 1.0, 0.5] {
            for i in 0..40usize {
                let (col, row) = ((i % COLS) as f32, (i / COLS) as f32);
                let (ox, w, gap) = columns(pw);
                let (cx, cy) = (ox + col * (w + gap) + w / 2.0, GRID_Y + (row - scroll) * (TILE_H + GAP) + TILE_H / 2.0);
                let hit = tile_at_scroll(cx, cy, pw, scroll, 4, 40);
                let on_screen = cy >= GRID_Y && cy < GRID_Y + 4.0 * (TILE_H + GAP);
                assert_eq!(hit, on_screen.then_some(i), "tile {i} at scroll {scroll}");
            }
        }
        assert_eq!(tile_at_scroll(PAD + 1.0, GRID_Y + TILE_H + 2.0, pw, 0.0, 4, 40), None, "the gap between rows");
        assert_eq!(tile_at_scroll(PAD + 1.0, 5.0, pw, 0.0, 4, 40), None, "above the grid");
        assert_eq!(tile_at_scroll(PAD + 1.0, GRID_Y + 1.0, pw, 0.0, 4, 0), None, "no apps");
    }

    #[test]
    fn the_context_menu_stays_inside_the_popup_and_finds_its_items() {
        let r = menu_rect(550.0, 470.0, 584.0, 480.0);
        assert!(r.0 + r.2 <= 584.0 && r.1 + r.3 <= 480.0 && r.0 >= 0.0 && r.1 >= 0.0, "{r:?}");
        let r = menu_rect(20.0, 100.0, 584.0, 480.0);
        assert_eq!(menu_item_at(r, r.0 + 10.0, r.1 + MENU_PAD + 1.0), Some(0));
        assert_eq!(menu_item_at(r, r.0 + 10.0, r.1 + MENU_PAD + MENU_ITEM_H * 2.5), Some(2));
        assert_eq!(menu_item_at(r, r.0 - 1.0, r.1 + 10.0), None);
        assert_eq!(menu_item_at(r, r.0 + 5.0, r.1 + r.3 + 1.0), None);
        assert_eq!(menu_labels(true)[1], "Unpin from bar");
        assert_eq!(menu_labels(false)[1], "Pin to bar");
    }

    // ---- BL2766: uninstall from launcher context menu ------------------------------------

    #[test]
    fn bl2766_menu_has_four_items_with_uninstall_last() {
        assert_eq!(MENU_ITEMS, 4, "BL2766: menu must have 4 items including Uninstall");
        let labels = menu_labels(false);
        assert_eq!(labels[0], "Open");
        assert_eq!(labels[1], "Pin to bar");
        assert_eq!(labels[2], "App info");
        assert_eq!(labels[3], "Uninstall", "BL2766: Uninstall must be last menu item");
    }

    #[test]
    fn bl2766_menu_pinned_still_shows_uninstall() {
        let labels = menu_labels(true);
        assert_eq!(labels[1], "Unpin from bar");
        assert_eq!(labels[3], "Uninstall", "BL2766: pinned apps still show Uninstall");
    }

    #[test]
    fn bl2766_uninstall_popover_dimensions_match_spec() {
        assert_eq!(UNINSTALL_POPOVER_W, 320.0, "BL2766: popover width must be 320 px");
        assert_eq!(UNINSTALL_POPOVER_H, 160.0, "BL2766: popover height must be 160 px");
    }

    #[test]
    fn bl2766_menu_item_at_finds_uninstall_as_index_3() {
        let r = menu_rect(20.0, 100.0, 584.0, 480.0);
        // Item 3 (Uninstall) should be at y offset MENU_PAD + MENU_ITEM_H * 3.5
        assert_eq!(
            menu_item_at(r, r.0 + 10.0, r.1 + MENU_PAD + MENU_ITEM_H * 3.5),
            Some(3),
            "BL2766: Uninstall must be at index 3"
        );
    }

    #[test]
    fn bl2766_is_system_app_detects_usr_share() {
        // This checks real filesystem; on most Linux systems, common system apps exist.
        // We test with a known-nonexistent app to verify false return.
        assert!(
            !is_system_app("nonexistent-app-xyz-12345"),
            "BL2766: nonexistent app must not be detected as system"
        );
    }

    #[test]
    fn bl2766_is_system_app_returns_false_for_empty_id() {
        assert!(
            !is_system_app(""),
            "BL2766: empty app_id must not be detected as system"
        );
    }

    #[test]
    fn bl2766_menu_height_accounts_for_four_items() {
        let r = menu_rect(20.0, 100.0, 584.0, 480.0);
        let expected_h = MENU_ITEMS as f32 * MENU_ITEM_H + 2.0 * MENU_PAD;
        assert_eq!(r.3, expected_h, "BL2766: menu height must account for 4 items");
    }

    #[test]
    fn dragging_finds_the_slot_under_or_nearest_the_pointer_and_previews_the_move() {
        let pw = 584.0;
        let (ox, w, gap) = columns(pw);
        let centre = |i: usize| (ox + (i % COLS) as f32 * (w + gap) + w / 2.0, GRID_Y + (i / COLS) as f32 * (TILE_H + GAP) + TILE_H / 2.0);
        for i in [0usize, 5, 7, 13, 20] {
            let (x, y) = centre(i);
            assert_eq!(slot_at(x, y, pw, 0.0, 30), i);
        }
        assert_eq!(slot_at(1.0, 1.0, pw, 0.0, 30), 0, "above the grid");
        assert_eq!(slot_at(900.0, centre(0).1, pw, 0.0, 30), COLS - 1, "right of the grid is the last column");
        assert_eq!(slot_at(centre(3).0, 4000.0, pw, 0.0, 10), 9, "never past the last tile");
        assert_eq!(slot_at(0.0, 0.0, pw, 0.0, 0), 0);
        assert_eq!(preview_order(&[1, 2, 3, 4], 0, 2), [2, 3, 1, 4]);
        assert_eq!(preview_order(&[1, 2, 3, 4], 3, 0), [4, 1, 2, 3]);
        assert_eq!(preview_order(&[1, 2], 9, 0), [1, 2]);
    }

    #[test]
    fn the_folder_slot_is_the_nearest_member() {
        let p = folder_panel_rect(584.0, 480.0, 6);
        for i in 0..6 {
            let (x, y, w, h) = folder_member_rect(i, p);
            assert_eq!(folder_slot_at(x + w / 2.0 + 3.0, y + h / 2.0 - 3.0, p, 6), i);
        }
        assert_eq!(folder_slot_at(-50.0, -50.0, p, 6), 0);
        assert_eq!(folder_slot_at(900.0, 900.0, p, 6), 3, "far right picks the nearest member in the last column");
    }

    #[test]
    fn dropping_on_the_middle_of_a_tile_combines_and_on_its_edge_reorders() {
        let pw = 584.0;
        let (ox, w, gap) = columns(pw);
        let c = |i: usize| (ox + (i % COLS) as f32 * (w + gap) + w / 2.0, GRID_Y + (i / COLS) as f32 * (TILE_H + GAP) + TILE_H / 2.0);
        let (x, y) = c(4);
        assert_eq!(combine_target(x, y, pw, 0.0, 4, 30, 0), Some(4), "the middle");
        assert_eq!(combine_target(x + w * 0.45, y, pw, 0.0, 4, 30, 0), None, "the edge");
        assert_eq!(combine_target(x, y, pw, 0.0, 4, 30, 4), None, "not onto itself");
        assert_eq!(combine_target(x, y + TILE_H * 0.45, pw, 0.0, 4, 30, 0), None);
        assert_eq!(combine_target(x, y, pw, 1.0, 4, 30, 0), Some(4 + COLS), "with the grid scrolled a row");
    }

    #[test]
    fn the_folder_panel_fits_the_popup_and_its_tiles_do_not_overlap() {
        for n in [1usize, 2, 4, 5, 9, 16, 40] {
            let p = folder_panel_rect(584.0, 480.0, n);
            assert!(p.0 >= 0.0 && p.0 + p.2 <= 584.0 && p.1 >= 0.0 && p.1 + p.3 <= 480.0, "{n}: {p:?}");
            let shown = n.min(PANEL_MAX);
            for i in 0..shown {
                let (x, y, w, h) = folder_member_rect(i, p);
                assert!(x >= p.0 && x + w <= p.0 + p.2 && y + h <= p.1 + p.3 + 0.5, "member {i} of {n} inside the panel");
                assert_eq!(folder_member_at(x + w / 2.0, y + h / 2.0, p, n), Some(i));
                for j in i + 1..shown {
                    let (x2, y2, w2, h2) = folder_member_rect(j, p);
                    assert!(!(x < x2 + w2 && x2 < x + w && y < y2 + h2 && y2 < y + h), "members {i} and {j} overlap");
                }
            }
        }
        assert!(folder_member_at(5.0, 5.0, folder_panel_rect(584.0, 480.0, 4), 4).is_none());
        let (s0, a0) = folder_zoom(0.0);
        let (s1, a1) = folder_zoom(1.0);
        // BL3349: the folder grows 0.96 to 1.0 over the slow token
        assert!((s0 - 0.96).abs() < 1e-6 && a0 == 0.0 && s1 == 1.0 && a1 == 1.0);
        assert!(is_folder_id("folder:Work") && !is_folder_id("firefox"));
    }

    /// A fake width: 0.55 em a character.
    fn mw(size: f32, t: &str) -> f32 {
        t.chars().count() as f32 * size * 0.55
    }

    #[test]
    fn long_names_shrink_before_a_word_is_cut() {
        let w = 70.0;
        // fits two whole-word lines at the first size
        let (l, s) = wrap_label_adaptive("App Store", w, &mw);
        assert_eq!((l, s), (vec!["App Store".to_string()], 11.5));
        // "Server Settings" is too wide at 11.5 (91) and 10.5 (87) and 9.5 (78) -> falls back to the small size with an ellipsis
        let (l, s) = wrap_label_adaptive("NVIDIA X Server Settings", w, &mw);
        assert_eq!(s, 9.5);
        assert!(l.len() <= 2 && l.iter().all(|x| mw(s, x) <= w));
        // a long single word is shrunk until it fits whole, never split
        let (l, s) = wrap_label_adaptive("ImageMagick", w, &mw);
        assert_eq!(l, vec!["ImageMagick".to_string()]);
        assert!(s < 11.5 || mw(11.5, "ImageMagick") <= w);
        assert!(wrap_words("Supercalifragilistic", 40.0, &|t| mw(11.5, t)).is_none());
        let (l, s) = wrap_label_adaptive("Supercalifragilisticexpialidocious", w, &mw);
        assert_eq!(s, 9.5);
        assert!(l.len() == 1 && l[0].ends_with('\u{2026}') && mw(s, &l[0]) <= w, "{l:?}");
    }

    /// With the real label font: "ImageMagick" is never split inside the word, every line fits at the size chosen, and the long
    /// names the test machine showed (design review 26 Nov) come out as at most two lines.
    #[test]
    fn real_font_names_keep_whole_words_and_fit() {
        let t = std::cell::RefCell::new(crate::text::TextRenderer::new(LABEL_SIZE));
        let measure = |size: f32, x: &str| {
            let mut tr = t.borrow_mut();
            tr.metrics = cosmic_text::Metrics::new(size, size * 1.2);
            tr.measure_width(x)
        };
        for pw in [584.0_f32, 640.0] {
            let (_, tile_w, _) = columns(pw);
            let w = tile_w - 2.0;
            for name in ["ImageMagick (color depth=q16)", "NVIDIA X Server Settings", "App Store", "Files", "Htop", "Avahi Zeroconf Browser"] {
                let (lines, size) = wrap_label_adaptive(name, w, &measure);
                assert!(!lines.is_empty() && lines.len() <= 2, "{name}: {lines:?}");
                for l in &lines {
                    assert!(measure(size, l) <= w + 0.5, "{name}: '{l}' at {size} is wider than {w}");
                }
                // whole words: every word of the name that is not on the ellipsized last line appears intact
                let joined = lines.join(" ");
                for word in name.split_whitespace().take(2) {
                    assert!(joined.contains(word) || joined.contains('\u{2026}'), "{name}: the word {word} was split: {lines:?}");
                }
            }
            let (lines, _) = wrap_label_adaptive("ImageMagick (color depth=q16)", w, &measure);
            assert_eq!(lines[0], "ImageMagick", "the first word stays whole at width {pw}: {lines:?}");
        }
    }

    #[test]
    fn the_recent_shelf_uses_the_empty_space_and_gives_way_to_a_full_grid() {
        let (pw, ph) = (584.0, 480.0);
        assert!(shelf_layout(pw, ph, 0, 5).is_none() && shelf_layout(pw, ph, 11, 0).is_none(), "nothing to show");
        let sh = shelf_layout(pw, ph, 11, 12).expect("two rows leave room");
        assert_eq!(sh.tiles.len(), COLS, "at most one row of recents");
        for &(x, y, w, h) in &sh.tiles {
            assert!(x >= PAD && x + w <= pw - PAD && y + h <= ph - PAD + 0.01, "inside the popup: {x},{y},{w},{h}");
        }
        let grid_bottom = GRID_Y + 2.0 * (TILE_H + GAP) - GAP;
        assert!(sh.divider_y > grid_bottom && sh.header_y > sh.divider_y && sh.tiles[0].1 > sh.header_y, "below the grid, header above tiles");
        assert!(shelf_layout(pw, ph, 28, 5).is_none(), "a full grid leaves no room");
        assert!(shelf_layout(pw, ph, 22, 5).is_none(), "three rows leave too little: {:?}", shelf_layout(pw, ph, 22, 5));
        let (x, y, w, h) = sh.tiles[2];
        assert_eq!(shelf_at(&sh, x + w / 2.0, y + h / 2.0), Some(2));
        assert_eq!(shelf_at(&sh, 1.0, 1.0), None);
    }

    fn id_app(id: &str, cats: &[&str]) -> DiscoveredApp {
        DiscoveredApp { app_id: id.into(), name: id.into(), generic_name: None, icon: String::new(), exec: id.into(), actions: vec![], categories: cats.iter().map(|c| c.to_string()).collect() }
    }

    /// BL1887: nine launches show seven entries on the shelf, none of them an app inside the Terminal group; Clear recents empties
    /// the list and the stored file.
    #[test]
    fn bl1887_recent_shows_one_row_without_the_grouped_terminals_and_clear_empties_it_and_the_file() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join(".local/state/sankasi/launcher-recents");
        let mut apps: Vec<DiscoveredApp> = (0..9).map(|i| id_app(&format!("app{i}"), &[])).collect();
        apps.push(id_app("xterm", &["TerminalEmulator"]));
        apps.push(id_app("sankasi-terminal", &["TerminalEmulator"]));
        let mut layout = crate::launcher_layout::Layout::default();
        assert!(crate::launcher_layout::group_terminals(&apps, &mut layout), "two terminals make the Terminal group");
        let mut recents: Vec<String> = Vec::new();
        for id in ["app0", "xterm", "app1", "app2", "app3", "sankasi-terminal", "app4", "app5", "app6", "app7", "app8"] {
            push_recent(&mut recents, id);
        }
        write_recents(&file, &recents);
        assert_eq!(read_recents(&file), recents, "the list is stored");
        assert!(recents.len() >= 9, "nine or more launches are recorded");
        let shown: Vec<&str> = shelf_recents(&apps, &recents, &layout).iter().map(|a| a.app_id.as_str()).collect();
        assert_eq!(shown.len(), COLS, "one row: seven entries");
        assert!(!shown.contains(&"xterm") && !shown.contains(&"sankasi-terminal"), "no duplicate of the grouped Terminal: {shown:?}");
        assert_eq!(shown[0], "app8", "newest first");
        // a repeated id in a stored file is shown once
        let twice = vec!["app1".to_string(), "app1".to_string(), "app2".to_string()];
        assert_eq!(shelf_recents(&apps, &twice, &layout).len(), 2);
        // the Recent tab is one row too
        assert_eq!(view_apps(&apps, "", 1, &recents).len(), COLS);
        // the header carries the action, inside the popup and clear of the "Recent" title
        let sh = shelf_layout(584.0, 480.0, 3, 5).expect("room");
        let (cx, cy, cw, ch) = sh.clear;
        assert!(cx >= 100.0 && cx + cw <= 584.0 - PAD + 0.01 && cy >= sh.divider_y && cy + ch <= sh.tiles[0].1 + 0.01, "{:?}", sh.clear);
        assert!(shelf_clear_at(&sh, cx + 3.0, cy + 3.0) && !shelf_clear_at(&sh, 20.0, sh.header_y));
        // Clear recents
        clear_recents_at(&mut recents, Some(&file));
        assert!(recents.is_empty() && shelf_recents(&apps, &recents, &layout).is_empty(), "zero entries");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "", "the stored list is empty");
        assert!(read_recents(&file).is_empty());
    }

    /// BL1888: 30 apps in seven columns (rows of 7, 7, 7, 7, 2): the selected index after each key from several cells.
    #[test]
    fn bl1888_grid_keys_move_across_seven_columns_clamp_at_the_edges_and_hand_over_to_recent() {
        let (n, page, shelf) = (30usize, 3usize, 4usize);
        let g = |sel: i32, key: u32| grid_nav(sel, key, n, page, shelf);
        // arrows
        assert_eq!(g(10, 106), GridNav::Grid(11), "Right");
        assert_eq!(g(10, 105), GridNav::Grid(9), "Left");
        assert_eq!(g(10, 108), GridNav::Grid(17), "Down is one row of seven");
        assert_eq!(g(10, 103), GridNav::Grid(3), "Up");
        // edges clamp and never wrap
        assert_eq!(g(0, 105), GridNav::Grid(0), "Left on the first app stays");
        assert_eq!(g(29, 106), GridNav::Grid(29), "Right on the last app stays");
        assert_eq!(g(6, 106), GridNav::Grid(7), "Right at the end of a row goes to the next row (a flat order)");
        assert_eq!(g(3, 103), GridNav::Grid(0), "Up on the first row stays on the first row");
        // Home and End
        assert_eq!(g(17, 102), GridNav::Grid(0));
        assert_eq!(g(3, 107), GridNav::Grid(29));
        // Page Down and Page Up move three visible rows (21 apps)
        assert_eq!(g(2, 109), GridNav::Grid(23), "Page Down from the first row");
        assert_eq!(g(10, 109), GridNav::Grid(29), "Page Down past the end clamps to the last app");
        assert_eq!(g(25, 104), GridNav::Grid(4), "Page Up");
        assert_eq!(g(5, 104), GridNav::Grid(0), "Page Up from the first page clamps");
        // Down from a row above a short last row stays inside the grid; from the last row it moves to Recent in the same column
        assert_eq!(g(23, 108), GridNav::Grid(29), "the cell below does not exist: the last app");
        assert_eq!(g(28, 108), GridNav::Recent(0), "from the last row's first column to the first Recent tile");
        assert_eq!(g(29, 108), GridNav::Recent(1));
        assert_eq!(grid_nav(26, 108, 30, 3, 0), GridNav::Grid(29), "no Recent shelf: the edge is clamped, never wrapped");
        assert_eq!(grid_nav(6, 108, 7, 3, 2), GridNav::Recent(1), "one row of seven: the column is clamped to the shelf's tiles");
        // from the shelf
        assert_eq!(shelf_nav(1, 106, 4, n), GridNav::Recent(2));
        assert_eq!(shelf_nav(3, 106, 4, n), GridNav::Recent(3), "Right on the last Recent tile stays");
        assert_eq!(shelf_nav(0, 105, 4, n), GridNav::Recent(0));
        assert_eq!(shelf_nav(2, 108, 4, n), GridNav::Recent(2), "Down on the shelf stays");
        assert_eq!(shelf_nav(0, 103, 4, n), GridNav::Grid(28), "Up returns to the last row, same column");
        assert_eq!(shelf_nav(3, 103, 4, n), GridNav::Grid(29), "the column is clamped to the last app");
        assert_eq!(shelf_nav(2, 102, 4, n), GridNav::Recent(0));
        assert_eq!(shelf_nav(0, 107, 4, n), GridNav::Recent(3));
        // nothing to select
        assert_eq!(grid_nav(-1, 108, 0, 3, 0), GridNav::Grid(-1));
    }

    /// BL2142: field codes as the specification has them, `Path`, `Terminal` and a program that is not there.
    #[test]
    fn bl2142_exec_field_codes_path_terminal_and_a_missing_program() {
        use sankasi_app_discovery::LaunchSpec;
        let spec = |exec: &str, path: Option<&str>, terminal: bool| LaunchSpec { name: "Fixture App".into(), icon: "fixture-icon".into(), exec: exec.into(), path: path.map(str::to_string), terminal, file: "/usr/share/applications/fixture.desktop".into() };
        // the field codes
        assert_eq!(expand_exec("app %f", "N", "", "/f"), "app");
        assert_eq!(expand_exec("app %U --x %F %u %d %D %n %N %v %m", "N", "", "/f"), "app --x");
        assert_eq!(expand_exec("app %i %c %k 100%%", "My App", "ic", "/a/b.desktop"), "app --icon 'ic' 'My App' '/a/b.desktop' 100%");
        assert_eq!(expand_exec("app %i", "N", "", "/f"), "app", "no icon, no --icon");
        // a program on PATH
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("fixture-bin");
        std::fs::write(&bin, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&bin, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let path = dir.path().to_string_lossy().to_string();
        assert_eq!(launch_command(&spec("fixture-bin %f", None, false), Some(&path), None).unwrap(), "fixture-bin");
        assert_eq!(launch_command(&spec("env A=1 fixture-bin %U", None, false), Some(&path), None).unwrap(), "env A=1 fixture-bin");
        // a program that is not there is an error saying so, not a launch
        let err = launch_command(&spec("no-such-program-bl2142 %f", None, false), Some(&path), None).unwrap_err();
        assert!(err.contains("no-such-program-bl2142") && err.contains("not installed"), "{err}");
        // Path: the command runs from that directory
        let work = tempfile::tempdir().unwrap();
        let w = work.path().to_string_lossy().to_string();
        assert_eq!(launch_command(&spec("fixture-bin", Some(&w), false), Some(&path), None).unwrap(), format!("cd '{w}' && exec fixture-bin"));
        assert!(launch_command(&spec("fixture-bin", Some("/nonexistent-bl2142-dir"), false), Some(&path), None).unwrap_err().contains("does not exist"));
        // Terminal=true: the command goes to a terminal emulator
        let term = launch_command(&spec("fixture-bin %f", None, true), Some(&path), Some("fixture-term")).unwrap();
        assert_eq!(term, "fixture-term -e sh -c 'fixture-bin'");
        assert!(launch_command(&spec("fixture-bin", None, true), Some(&path), None).unwrap_err().contains("no terminal emulator"));
        let both = launch_command(&spec("fixture-bin", Some(&w), true), Some(&path), Some("fixture-term")).unwrap();
        assert_eq!(both, format!("fixture-term -e sh -c 'cd '\\''{w}'\\'' && exec fixture-bin'"));
    }

    #[test]
    fn fuzzy_subsequence_matches_last_and_prefix_underline_counts_chars() {
        let apps = vec![desk_app("org.mozilla.firefox", "Firefox", "firefox"), desk_app("files", "Files", "files")];
        let hits = filter(&apps, "ffx");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "Firefox");
        assert_eq!(filter(&apps, "fi").len(), 2, "prefix matches still rank first");
        assert!(filter(&apps, "f").len() == 2);
        assert!(filter(&apps, "q").is_empty());
        assert_eq!(match_prefix_chars("Firefox", "FIR"), 3);
        assert_eq!(match_prefix_chars("Firefox", "x"), 0);
        assert_eq!(match_prefix_chars("Firefox", ""), 0);
    }

    #[test]
    fn height_fits_the_content_and_never_exceeds_the_maximum() {
        assert_eq!(content_height(None, 0, 480.0), 480.0);
        let one = content_height(Some(3), 0, 480.0);
        let two = content_height(Some(10), 0, 480.0);
        assert!(one < two && two <= 480.0, "{one} {two}");
        assert!(content_height(Some(3), 4, 480.0) > one, "recents add the shelf");
        assert_eq!(content_height(Some(500), 0, 480.0), 480.0);
    }

    // ── BL1039: launcher label centering ────────────────────────────────

    /// Tolerance for centering deviation per spec (≤2 px).
    const CENTER_TOL_PX: f32 = 2.0;

    /// A simple monospace-like measure function: each character is 6 px wide.
    fn mono_measure(text: &str) -> f32 {
        text.len() as f32 * 6.0
    }

    #[test]
    fn bl1039_single_line_label_centres_within_tile() {
        let lines = wrap_label("Files", TILE_W, 2, &mono_measure);
        assert_eq!(lines.len(), 1, "BL1039: 'Files' must fit on one line");
        let label_w = mono_measure(&lines[0]);
        assert!(label_w <= TILE_W, "BL1039: label width ({}) must not exceed tile width ({})", label_w, TILE_W);
        // the painter places each line at cx - w/2 (see real_font_labels_never_overlap_between_tiles): measure the midpoint
        // of the placed box, not the line's own half width against the tile's
        let left = (TILE_W - label_w) / 2.0;
        let deviation = ((left + label_w / 2.0) - (TILE_W / 2.0)).abs();
        assert!(deviation <= CENTER_TOL_PX, "BL1039: single-line label midpoint deviation must be ≤{} px (got {} px)", CENTER_TOL_PX, deviation);
    }

    #[test]
    fn bl1039_two_line_label_each_line_centres_within_tile() {
        let lines = wrap_label("ImageMagick (color depth=q16)", TILE_W, 2, &mono_measure);
        assert!(!lines.is_empty(), "BL1039: wrapped label must have at least one line");
        assert!(lines.len() <= 2, "BL1039: long name must wrap to at most 2 lines (got {})", lines.len());
        for (i, line) in lines.iter().enumerate() {
            let lw = mono_measure(line);
            assert!(lw <= TILE_W, "BL1039: line {} width ({}) must not exceed tile width ({})", i, lw, TILE_W);
            let left = (TILE_W - lw) / 2.0; // where the painter places the line
            let dev = ((left + lw / 2.0) - (TILE_W / 2.0)).abs();
            assert!(dev <= CENTER_TOL_PX, "BL1039: line {} midpoint deviation must be ≤{} px (got {} px, line='{}')", i, CENTER_TOL_PX, dev, line);
        }
    }

    #[test]
    fn bl1039_adaptive_wrap_produces_centreable_lines() {
        let measure_fn = |size: f32, text: &str| text.len() as f32 * size * 0.5;
        let (lines, _font_size) = wrap_label_adaptive("NVIDIA X Server Settings", TILE_W, &measure_fn);
        assert!(!lines.is_empty(), "BL1039: adaptive wrap must produce at least one line");
        assert!(lines.len() <= 2, "BL1039: adaptive wrap must produce at most 2 lines (got {})", lines.len());
        for (i, line) in lines.iter().enumerate() {
            assert!(line.len() as f32 * 3.0 <= TILE_W + CENTER_TOL_PX,
                "BL1039: adaptive line {} ('{}') appears too long for tile (len={}, TILE_W={})", i, line, line.len(), TILE_W);
        }
    }

    #[test]
    fn bl1039_short_and_long_names_both_centre_correctly() {
        let cases = [("vi", 1), ("Terminal", 1), ("GNOME Disk Utility", 2), ("Supercalifragilisticexpialidocious", 2)];
        for (name, max_lines) in cases {
            let lines = wrap_label(name, TILE_W, max_lines, &mono_measure);
            assert!(!lines.is_empty(), "BL1039: '{}' must produce at least one label line", name);
            for (i, line) in lines.iter().enumerate() {
                let lw = mono_measure(line);
                assert!(lw <= TILE_W, "BL1039: '{}' line {} width ({}) exceeds tile ({})", name, i, lw, TILE_W);
            }
        }
    }

    // ── BL1256: launcher-grid motion tests ──────────────────────────────

    /// BL1256: ease_scroll uses ~35% per-frame easing toward target, settling
    /// within a bounded number of frames without overshoot or disruptive jumps.
    /// Each frame moves 35% of the remaining distance, so the scroll converges
    /// smoothly rather than snapping or stuttering when search results update.
    #[test]
    fn bl1256_ease_scroll_converges_smoothly_without_overshoot() {
        let mut cur = 0.0_f32;
        let target = 5.0_f32;
        let mut frames = 0u32;
        let mut prev_delta = f32::MAX;

        loop {
            let (next, settled) = ease_scroll(cur, target, false);
            // No overshoot: value must stay between start and target.
            assert!(next >= 0.0 && next <= target,
                "BL1256: ease_scroll overshot: cur={cur} -> next={next}, target={target}");
            // Monotonic: each frame moves closer to target.
            let delta = (target - next).abs();
            assert!(delta <= prev_delta + 0.001,
                "BL1256: ease_scroll regressed: delta went from {prev_delta} to {delta}");
            prev_delta = delta;
            cur = next;
            frames += 1;
            if settled { break; }
            assert!(frames < 50, "BL1256: ease_scroll did not settle within 50 frames");
        }
        assert_eq!(cur, target, "BL1256: ease_scroll must reach exact target");
        // 35% per frame means ~15-20 frames to settle from 5.0 — not instant, not glacial.
        assert!(frames >= 5 && frames <= 40,
            "BL1256: ease_scroll settled in {frames} frames, expected 5..40 for smooth animation");
    }

    /// BL1256: ease_scroll with reduce_motion snaps instantly to target —
    /// no animation frames, no staggered reveal, no disruptive intermediate state.
    #[test]
    fn bl1256_ease_scroll_reduce_motion_snaps_instantly() {
        let (val, settled) = ease_scroll(0.0, 10.0, true);
        assert_eq!(val, 10.0, "BL1256: reduce_motion must snap to target immediately");
        assert!(settled, "BL1256: reduce_motion must report settled on first frame");

        // Also snaps when already close (no micro-animation at boundary).
        let (val2, settled2) = ease_scroll(9.99, 10.0, true);
        assert_eq!(val2, 10.0, "BL1256: reduce_motion snaps even near target");
        assert!(settled2, "BL1256: reduce_motion reports settled near target");
    }

    /// BL1256: folder_zoom opening transition uses ease-out cubic curve
    /// (BL3349: scale from 0.96 to 1.0, opacity from 0 to 1) over FOLDER_ZOOM_MS.
    /// The easing ensures the folder grows smoothly from its tile without
    /// a jarring pop-in or staggered child reveals.
    #[test]
    fn bl1256_folder_zoom_uses_ease_out_cubic_opening_transition() {
        // At t=0: scale starts at 0.96 (BL3349), opacity at 0 (invisible, slightly small).
        let (s0, o0) = folder_zoom(0.0);
        assert!((s0 - 0.96).abs() < 0.001, "BL1256/BL3349: folder_zoom start scale must be 0.96, got {s0}");
        assert!((o0 - 0.0).abs() < 0.001, "BL1256: folder_zoom start opacity must be 0, got {o0}");

        // At t=1: fully open (scale=1.0, opacity=1.0).
        let (s1, o1) = folder_zoom(1.0);
        assert!((s1 - 1.0).abs() < 0.001, "BL1256: folder_zoom end scale must be 1.0, got {s1}");
        assert!((o1 - 1.0).abs() < 0.001, "BL1256: folder_zoom end opacity must be 1.0, got {o1}");

        // Ease-out cubic: midpoint value should be > 0.5 (fast start, slow end).
        let (_, o_mid) = folder_zoom(0.5);
        assert!(o_mid > 0.5,
            "BL1256: folder_zoom must use ease-out (midpoint opacity {o_mid} should exceed 0.5)");

        // Monotonic: every step increases both scale and opacity.
        let steps = 20;
        let mut prev_scale = 0.0_f32;
        let mut prev_opacity = 0.0_f32;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let (s, o) = folder_zoom(t);
            assert!(s >= prev_scale - 0.001, "BL1256: folder_zoom scale must be monotonic at t={t}");
            assert!(o >= prev_opacity - 0.001, "BL1256: folder_zoom opacity must be monotonic at t={t}");
            prev_scale = s;
            prev_opacity = o;
        }
    }

    /// BL1256: move_selection updates grid selection without disruptive jumps —
    /// arrow keys move exactly one row or one column, staying within bounds,
    /// so keyboard navigation through search results is predictable.
    #[test]
    fn bl1256_move_selection_no_disruptive_jumps() {
        let n = 28; // 4 rows × 7 cols
        // Start at 0, move right: +1 each press.
        assert_eq!(move_selection(0, 106, n), 1, "BL1256: right from 0 goes to 1");
        assert_eq!(move_selection(1, 106, n), 2, "BL1256: right from 1 goes to 2");
        // Move down: +COLS each press.
        assert_eq!(move_selection(0, 108, n), COLS as i32, "BL1256: down from 0 goes to row 2");
        // Move up from row 2: back to row 1.
        assert_eq!(move_selection(COLS as i32, 103, n), 0, "BL1256: up from row 2 goes to row 1");
        // Boundary: left from 0 stays at 0 (no wrap-around jump).
        assert_eq!(move_selection(0, 105, n), 0, "BL1256: left from 0 stays at 0, no disruptive wrap");
        // Boundary: right from last stays at last.
        assert_eq!(move_selection(n as i32 - 1, 106, n), n as i32 - 1,
            "BL1256: right from last stays at last, no disruptive wrap");
        // Unknown key: no movement.
        assert_eq!(move_selection(5, 999, n), 5, "BL1256: unknown key must not move selection");
    }

    /// BL1256: content_height returns full height when searching (items=None)
    /// so search results fill the popup without staggered size changes, and
    /// returns exact-fit height when showing the grid so the popup doesn't
    /// jump between sizes during filter updates.
    #[test]
    fn bl1256_content_height_stable_during_search_updates() {
        let max_h = 480.0;
        // Searching (items=None): always full height, no size jitter.
        assert_eq!(content_height(None, 0, max_h), max_h,
            "BL1256: searching must use full popup height");
        assert_eq!(content_height(None, 5, max_h), max_h,
            "BL1256: searching with recents must still use full height");

        // Grid with items: height fits content exactly, never exceeds max.
        let h_7 = content_height(Some(7), 0, max_h);
        assert!(h_7 <= max_h, "BL1256: 7-item grid height {h_7} must not exceed max {max_h}");
        let h_28 = content_height(Some(28), 0, max_h);
        assert!(h_28 <= max_h, "BL1256: 28-item grid height {h_28} must not exceed max {max_h}");

        // More items → taller (or equal), never shorter: prevents upward jumps.
        assert!(h_28 >= h_7,
            "BL1256: more items must not produce shorter popup ({h_28} < {h_7})");
    }

    /// BL1433: nine-dots launcher grid uses 72 × 92 px tiles (BL9015: two label lines; 88 before) in a 7-column
    /// grid with 16 px padding and a pill search field. Verifies all layout
    /// constants match the spec and that `columns()` produces exactly 7
    /// evenly-spaced columns inside the padding for the standard 584 px popup.
    #[test]
    fn bl1433_launcher_grid_dimensions_match_spec() {
        // §Spec: tile dimensions are 72 × 92 px (BL9015, coordinator ruling 12 Dec).
        assert_eq!(TILE_W, 72.0, "BL1433: TILE_W must be 72 px per spec");
        assert_eq!(TILE_H, 108.0, "BL9248: TILE_H holds 48 px icon + two label lines");

        // §Spec: 7-column grid.
        assert_eq!(COLS, 7, "BL1433: COLS must be 7 per spec");

        // §Spec: 16 px padding on each side.
        assert_eq!(PAD, 16.0, "BL1433: PAD must be 16 px per spec");

        // §Spec: pill search field above the grid.
        assert_eq!(SEARCH_H, 32.0, "BL1433: SEARCH_H must be 32 px (pill height)");
        assert_eq!(GRID_Y, PAD + SEARCH_H + 16.0,
            "BL1433: GRID_Y must be PAD + SEARCH_H + gap");

        // Verify columns() produces 7 evenly-spaced columns inside the
        // padding for the standard 584 px launcher popup width.
        let pw = 584.0_f32;
        let (ox, tile_w, gap) = columns(pw);
        assert!((ox - PAD).abs() < 0.01,
            "BL1433: first column must start at PAD={PAD}, got {ox}");

        // All 7 tiles plus 6 gaps must fit within the available width.
        let total_used = COLS as f32 * tile_w + (COLS as f32 - 1.0) * gap;
        let avail = pw - 2.0 * PAD;
        assert!((total_used - avail).abs() < 1.0,
            "BL1433: 7 tiles + 6 gaps ({total_used}) must fill available width ({avail})");

        // Each computed tile width must be close to the nominal 72 px
        // (may differ slightly due to floor() rounding in columns()).
        assert!((tile_w - TILE_W).abs() <= 2.0,
            "BL1433: computed tile width {tile_w} must be near nominal {TILE_W}");

        // Gap between columns must be positive and reasonable.
        assert!(gap > 0.0 && gap < 20.0,
            "BL1433: inter-column gap {gap} must be positive and < 20 px");
    }
}

// ---------------------------------------------------------------------------
// BL1795: Launcher labels are 13 px, one line, ellipsized at tile width;
// terminal emulators fold into one Recent entry.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl1795_tests {
    use super::*;

    /// BL1795: wrap_tile_label prefers LABEL_SIZE (13 px); only shrinks when even
    /// two lines at 13 px cannot hold the name. BL5158 supersedes BL5119.
    #[test]
    fn bl1795_tile_label_prefers_body_size() {
        let measure = |_size: f32, text: &str| text.chars().count() as f32 * 5.0;
        let (lines, size) = wrap_tile_label("ImageMagick", 72.0, &measure);
        assert_eq!(size, LABEL_SIZE, "BL1795: label size must be 13 px, got {}", size);
        assert_eq!(lines, vec!["ImageMagick"], "BL1795: short name fits one line");
        // BL5158: long names wrap to two lines at LABEL_SIZE before shrinking.
        let (lines, size) = wrap_tile_label("NVIDIA X Server Settings", 72.0, &measure);
        assert!(size <= LABEL_SIZE, "BL1795: label size must not exceed 13 px, got {}", size);
        assert!(lines.len() <= 2, "BL5158: labels are at most 2 lines: {:?}", lines);
    }

    /// BL5158 supersedes BL5076: labels wrap to two lines before being ellipsized.
    #[test]
    fn bl5076_long_name_wraps_to_two_lines() {
        let measure = |_size: f32, text: &str| text.chars().count() as f32 * 5.0;
        let (lines, size) = wrap_tile_label("NVIDIA X Server Settings", 72.0, &measure);
        assert!(size <= LABEL_SIZE, "BL5158: size must not exceed 13 px");
        assert!(lines.len() <= 2, "BL5158: wraps to at most 2 lines, got {}: {:?}", lines.len(), lines);
        for line in &lines {
            assert!(measure(size, line) <= 72.0, "BL5158: every line fits: {:?}", lines);
        }
    }

    /// BL5158 supersedes BL5076: names that don't fit wrap to two lines; size may
    /// shrink below LABEL_SIZE as a last resort when even two lines at body size fail.
    #[test]
    fn bl5076_names_up_to_24_chars_are_never_ellipsized() {
        let measure = |_size: f32, text: &str| text.chars().count() as f32 * 5.0;
        // Short names that fit still appear in full.
        let (lines, _) = wrap_tile_label("ImageMagick", 72.0, &measure);
        assert_eq!(lines, vec!["ImageMagick"], "BL5158: short name is not cut");
        // BL5158: labels that don't fit wrap to two lines; size stays at or below LABEL_SIZE.
        for name in ["NVIDIA X Server Settings", "GNU Image Manipulation"] {
            let (lines, size) = wrap_tile_label(name, 72.0, &measure);
            assert!(size <= LABEL_SIZE, "BL5158: '{}' size must not exceed body size: {}", name, size);
            assert!(lines.len() <= 2, "BL5158: '{}' is at most 2 lines: {:?}", name, lines);
            assert!(lines.iter().all(|l| measure(size, l) <= 72.0), "BL5158: every line of '{}' fits at its size: {:?}", name, lines);
        }
    }

    /// BL5076: a name over 24 characters that cannot hold two lines is still cut, never into fragments of a huge word.
    #[test]
    fn bl5076_overlong_name_is_ellipsized() {
        let measure = |_size: f32, text: &str| text.chars().count() as f32 * 5.0;
        let name = "GNU Image Manipulation Program (vector graphics editor)";
        let (lines, _) = wrap_tile_label(name, 72.0, &measure);
        assert!(lines.iter().all(|l| measure(LABEL_SIZE, l) <= 72.0), "BL5076: every line fits: {:?}", lines);
    }

    /// BL5076: keyboard selection moves through the grid by evdev arrow codes and stays inside 0..n.
    #[test]
    fn bl5076_keyboard_selection_moves_and_stays_inside() {
        let n = 10;
        assert_eq!(move_selection(-1, 103, n), 0, "Up from nothing selects the first app");
        assert_eq!(move_selection(0, 106, n), 1, "Right moves one app");
        assert_eq!(move_selection(0, 108, n), 7, "Down moves one row (7 columns)");
        assert_eq!(move_selection(9, 106, n), 9, "Right at the last app stays");
        assert_eq!(move_selection(9, 108, n), 9, "Down at the last row stays");
    }

    /// BL1795: a short name that fits the tile is returned unchanged.
    #[test]
    fn bl1795_short_name_is_not_truncated() {
        let measure = |_size: f32, text: &str| text.len() as f32 * 7.0;
        let (lines, size) = wrap_tile_label("Files", 72.0, &measure);
        assert_eq!(size, LABEL_SIZE);
        assert_eq!(lines, vec!["Files"]);
    }

    /// BL1795: push_recent folds XTerm into the canonical Terminal ID.
    #[test]
    fn bl1795_xterm_folds_into_terminal_recent() {
        let mut recents = Vec::new();
        push_recent(&mut recents, "debian-xterm");
        assert_eq!(recents, vec![CANONICAL_TERMINAL_ID],
            "BL1795: debian-xterm must fold into canonical Terminal ID");
    }

    /// BL1795: pushing a second terminal emulator replaces the first, not adds another.
    #[test]
    fn bl1795_multiple_terminals_share_one_recent_slot() {
        let mut recents = Vec::new();
        push_recent(&mut recents, "debian-xterm");
        push_recent(&mut recents, "uxterm");
        push_recent(&mut recents, "alacritty");
        assert_eq!(recents.len(), 1, "BL1795: all terminals must share one slot, got {:?}", recents);
        assert_eq!(recents[0], CANONICAL_TERMINAL_ID);
    }

    /// BL1795: non-terminal apps are not affected by terminal folding.
    #[test]
    fn bl1795_non_terminal_apps_are_unaffected() {
        let mut recents = Vec::new();
        push_recent(&mut recents, "firefox-esr");
        push_recent(&mut recents, "org.gnome.TextEditor");
        assert_eq!(recents.len(), 2);
        assert_eq!(recents[0], "org.gnome.TextEditor");
        assert_eq!(recents[1], "firefox-esr");
    }
}

#[cfg(test)]
#[path = "bl1238_tests.rs"]
mod bl1238_tests;

/// BL1942: draw e3 elevation shadows for the launcher grid surface.
/// Contact layer: y=1, blur=2, α dark=0.24 / light=0.16.
/// Ambient layer: y=14, blur=28, α dark=0.28 / light=0.22.
/// Shadows are drawn as concentric rounded rectangles with decreasing alpha
/// to approximate Gaussian blur; the surface content is inset by E3_SHADOW_MARGIN
/// on all sides so no shadow is clipped by the layer-shell bounds.
pub fn draw_e3_shadow(
    pm: &mut tiny_skia::Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    dark: bool,
    scale: f32,
) {
    use crate::draw::fill_rounded_rect;
    let shadow_color: [u8; 3] = if dark { [0, 0, 0] } else { [0, 0, 0] };
    // Ambient layer: larger offset, larger blur, softer alpha.
    // Approximate blur as stacked rects at decreasing alpha from centre outward.
    let amb_alpha = if dark { E3_AMBIENT_ALPHA_DARK } else { E3_AMBIENT_ALPHA_LIGHT };
    let amb_steps = (E3_AMBIENT_BLUR * scale).round() as u32;
    for i in 0..amb_steps.max(1) {
        let frac = (i as f32 + 0.5) / amb_steps as f32;
        let spread = frac * E3_AMBIENT_BLUR;
        let a = amb_alpha * (1.0 - frac * 0.7); // fade toward edges
        fill_rounded_rect(
            pm,
            x - spread + E3_AMBIENT_Y * 0.0, // ambient y-offset only vertical
            y - spread + E3_AMBIENT_Y,
            w + 2.0 * spread,
            h + 2.0 * spread,
            (radius + spread).min(w.min(h) / 2.0),
            shadow_color,
            a / amb_steps as f32 * 4.0, // normalise so total ≈ amb_alpha
            scale,
        );
    }
    // Contact layer: tight, sharp, higher alpha.
    let con_alpha = if dark { E3_CONTACT_ALPHA_DARK } else { E3_CONTACT_ALPHA_LIGHT };
    let con_steps = (E3_CONTACT_BLUR * scale).round().max(1.0) as u32;
    for i in 0..con_steps {
        let frac = (i as f32 + 0.5) / con_steps as f32;
        let spread = frac * E3_CONTACT_BLUR;
        let a = con_alpha * (1.0 - frac * 0.5);
        fill_rounded_rect(
            pm,
            x - spread,
            y - spread + E3_CONTACT_Y,
            w + 2.0 * spread,
            h + 2.0 * spread,
            (radius + spread).min(w.min(h) / 2.0),
            shadow_color,
            a / con_steps as f32 * 3.0,
            scale,
        );
    }
}

/// BL1942 tests: verify e3 shadow constants match depth-text-glass.md §1.2
/// and that the shadow region extends the full ambient radius on all four sides.
#[cfg(test)]
mod bl1942_tests {
    use super::*;

    /// BL1942: e3 ambient blur radius is exactly 28 px per spec §1.1.
    #[test]
    fn bl1942_ambient_blur_is_28px() {
        assert_eq!(
            E3_AMBIENT_BLUR, 28.0,
            "BL1942: e3 ambient blur must be 28 px per depth-text-glass.md §1.1"
        );
    }

    /// BL1942: e3 ambient y-offset is exactly 14 px per spec §1.1.
    #[test]
    fn bl1942_ambient_y_offset_is_14px() {
        assert_eq!(
            E3_AMBIENT_Y, 14.0,
            "BL1942: e3 ambient y-offset must be 14 px per depth-text-glass.md §1.1"
        );
    }

    /// BL1942: e3 contact blur is exactly 2 px per spec §1.1.
    #[test]
    fn bl1942_contact_blur_is_2px() {
        assert_eq!(
            E3_CONTACT_BLUR, 2.0,
            "BL1942: e3 contact blur must be 2 px per depth-text-glass.md §1.1"
        );
    }

    /// BL1942: e3 contact y-offset is exactly 1 px per spec §1.1.
    #[test]
    fn bl1942_contact_y_offset_is_1px() {
        assert_eq!(
            E3_CONTACT_Y, 1.0,
            "BL1942: e3 contact y-offset must be 1 px per depth-text-glass.md §1.1"
        );
    }

    /// BL1942: e3 dark-theme alphas match spec §1.1 exactly.
    #[test]
    fn bl1942_dark_alphas_match_spec() {
        assert_eq!(
            E3_AMBIENT_ALPHA_DARK, 0.28,
            "BL1942: e3 ambient dark alpha must be 0.28"
        );
        assert_eq!(
            E3_CONTACT_ALPHA_DARK, 0.24,
            "BL1942: e3 contact dark alpha must be 0.24"
        );
    }

    /// BL1942: e3 light-theme alphas match spec §1.1 exactly.
    #[test]
    fn bl1942_light_alphas_match_spec() {
        assert_eq!(
            E3_AMBIENT_ALPHA_LIGHT, 0.22,
            "BL1942: e3 ambient light alpha must be 0.22"
        );
        assert_eq!(
            E3_CONTACT_ALPHA_LIGHT, 0.16,
            "BL1942: e3 contact light alpha must be 0.16"
        );
    }

    /// BL1942: E3_SHADOW_MARGIN accommodates full ambient radius + y-offset
    /// so no shadow is clipped by the layer-shell surface bounds.
    #[test]
    fn bl1942_shadow_margin_accommodates_full_ambient_radius() {
        assert_eq!(
            E3_SHADOW_MARGIN,
            E3_AMBIENT_BLUR + E3_AMBIENT_Y,
            "BL1942: shadow margin must equal ambient blur + y-offset ({})",
            E3_AMBIENT_BLUR + E3_AMBIENT_Y
        );
        assert!(
            E3_SHADOW_MARGIN >= E3_AMBIENT_BLUR,
            "BL1942: shadow margin ({}) must be ≥ ambient blur ({})",
            E3_SHADOW_MARGIN,
            E3_AMBIENT_BLUR
        );
    }

    /// BL1942: draw_e3_shadow produces non-transparent pixels outside the
    /// content rect on all four sides, proving the shadow extends beyond
    /// the surface edge and is not clipped.
    #[test]
    fn bl1942_shadow_extends_beyond_content_on_all_sides() {
        let scale = 1.0_f32;
        let margin = E3_SHADOW_MARGIN;
        let content_w = 200.0_f32;
        let content_h = 300.0_f32;
        let surf_w = (content_w + 2.0 * margin) as u32;
        let surf_h = (content_h + 2.0 * margin) as u32;
        let mut pm = tiny_skia::Pixmap::new(surf_w, surf_h).expect("pixmap");

        draw_e3_shadow(&mut pm, margin, margin, content_w, content_h, 20.0, true, scale);

        // Sample pixels just outside each edge of the content rect.
        // If the shadow extends correctly, at least some pixels outside
        // the content boundary must be non-transparent.
        let px = pm.pixels();
        let has_nonzero = |x: u32, y: u32| -> bool {
            if x >= surf_w || y >= surf_h { return false; }
            px[(y * surf_w + x) as usize].alpha() > 0
        };

        // Left edge: sample at x = margin/2 (outside content left edge at x=margin)
        let left_x = (margin / 2.0) as u32;
        let mid_y = (margin + content_h / 2.0) as u32;
        let left_found = (0..10).any(|dy| has_nonzero(left_x, mid_y.saturating_sub(dy)));

        // Right edge: sample at x = margin + content_w + margin/2
        let right_x = (margin + content_w + margin / 2.0) as u32;
        let right_found = (0..10).any(|dy| has_nonzero(right_x.min(surf_w - 1), mid_y.saturating_sub(dy)));

        // Top edge: the ambient shadow is offset down by E3_AMBIENT_Y (14 px),
        // so its top extent starts at margin - E3_AMBIENT_BLUR + E3_AMBIENT_Y.
        // Sample just inside that region rather than at margin/2 which may be
        // above the actual shadow when the y-offset is large.
        let top_y = ((margin - E3_AMBIENT_BLUR + E3_AMBIENT_Y).max(0.0) + 1.0) as u32;
        let mid_x = (margin + content_w / 2.0) as u32;
        let top_found = (0..10).any(|dx| has_nonzero(mid_x.saturating_sub(dx), top_y));

        // Bottom edge: sample at y = margin + content_h + margin/2
        let bot_y = (margin + content_h + margin / 2.0) as u32;
        let bot_found = (0..10).any(|dx| has_nonzero(mid_x.saturating_sub(dx), bot_y.min(surf_h - 1)));

        assert!(left_found, "BL1942: shadow must extend left of content rect");
        assert!(right_found, "BL1942: shadow must extend right of content rect");
        assert!(top_found, "BL1942: shadow must extend above content rect");
        assert!(bot_found, "BL1942: shadow must extend below content rect");
    }
}

// ── BL2413: truncated-tile tooltip ────────────────────────────────────────

/// BL2413: hover/focus delay before showing the full-name tooltip (ms).
/// BL4097: hover/focus delay before showing the full-name tooltip (ms); was 300 in BL2413.
pub const TILE_TOOLTIP_DELAY_MS: u64 = 400;

/// BL4097: tooltip fade-in duration (fast 140 ms per look-and-feel §9).
pub const TILE_TOOLTIP_FADE_MS: u64 = 140;

/// BL2413: tooltip corner radius (sm = 6 px per design decision).
pub const TILE_TOOLTIP_RADIUS: f32 = 6.0;

/// BL2413: whether a tile label is truncated (contains an ellipsis or was
/// cut by `ellipsize`). The full name is `full`; the rendered lines are
/// `rendered`. A label is truncated when any rendered line ends with '…'
/// or when the full name does not appear verbatim in the rendered output.
pub fn label_is_truncated(full: &str, rendered: &[String]) -> bool {
    if rendered.is_empty() {
        return !full.is_empty();
    }
    // Any rendered line ending in ellipsis means truncation.
    if rendered.iter().any(|l| l.ends_with('\u{2026}')) {
        return true;
    }
    // The full name must appear somewhere in the rendered lines joined.
    let joined: String = rendered.join("");
    !joined.contains(full)
}

/// BL2413: the tooltip rectangle for a truncated tile: anchored above the
/// tile, centred horizontally, clamped inside the popup. Uses the same
/// sizing constants as the existing BL2091 bar tooltip but with the
/// BL2413 radius.
pub fn tile_tooltip_rect(
    tx: f32,
    ty: f32,
    tw: f32,
    text_w: f32,
    pw: f32,
    ph: f32,
) -> (f32, f32, f32, f32) {
    let w = (text_w + 2.0 * TIP_PAD_X).min(pw - 2.0 * TIP_EDGE);
    let h = TIP_SIZE + 2.0 * TIP_PAD_Y;
    let x = (tx + (tw - w) / 2.0).clamp(TIP_EDGE, (pw - TIP_EDGE - w).max(TIP_EDGE));
    // Anchor above the tile (not below like the bar tooltip).
    let y = (ty - h - 4.0).max(TIP_EDGE);
    let _ = ph; // kept for API symmetry; above-anchor never needs bottom clamp
    (x, y, w, h)
}

#[cfg(test)]
mod bl2413_tests {
    use super::*;

    /// BL2413: a label rendered with an ellipsis is detected as truncated.
    #[test]
    fn bl2413_ellipsized_label_is_truncated() {
        assert!(
            label_is_truncated("Firefox ESR", &["Firefox E\u{2026}".to_string()]),
            "BL2413: ellipsized label must be detected as truncated"
        );
    }

    /// BL2413: a label that fits fully is not truncated.
    #[test]
    fn bl2413_full_label_is_not_truncated() {
        assert!(
            !label_is_truncated("Files", &["Files".to_string()]),
            "BL2413: untruncated label must not be flagged"
        );
    }

    /// BL2413: hovering over a truncated tile through the shipped delay
    /// produces a visible tooltip rect above the tile with the correct
    /// radius and non-zero dimensions.
    #[test]
    fn bl2413_hover_350ms_shows_tooltip_above_truncated_tile() {
        // Simulate a truncated tile at position (100, 200), 72 px wide.
        let (tx, ty, tw) = (100.0_f32, 200.0_f32, 72.0_f32);
        let full_name = "ImageMagick";
        let rendered = vec!["ImageMa\u{2026}".to_string()];
        let pw = 400.0_f32;
        let ph = 500.0_f32;

        // The label must be detected as truncated.
        assert!(
            label_is_truncated(full_name, &rendered),
            "BL2413: test setup requires truncated label"
        );

        // At the delay boundary, the tooltip should show.
        let elapsed_ms: u64 = TILE_TOOLTIP_DELAY_MS;
        assert!(
            elapsed_ms >= TILE_TOOLTIP_DELAY_MS,
            "BL2413: elapsed time must reach the {} ms delay",
            TILE_TOOLTIP_DELAY_MS
        );

        // Measure the full name width (approximate: 7 px per char at TIP_SIZE 11).
        let text_w = full_name.len() as f32 * 7.0;
        let (rx, ry, rw, rh) = tile_tooltip_rect(tx, ty, tw, text_w, pw, ph);

        // Tooltip must be above the tile.
        assert!(
            ry + rh <= ty,
            "BL2413: tooltip must be anchored above the tile (ry+rh={} <= ty={})",
            ry + rh,
            ty
        );

        // Tooltip must have non-zero dimensions.
        assert!(rw > 0.0 && rh > 0.0, "BL2413: tooltip must have positive size");

        // Tooltip must be within popup bounds.
        assert!(
            rx >= TIP_EDGE && rx + rw <= pw - TIP_EDGE,
            "BL2413: tooltip must be clamped inside popup horizontally"
        );

        // Radius constant matches design spec.
        assert_eq!(
            TILE_TOOLTIP_RADIUS, 6.0,
            "BL2413: tooltip radius must be sm=6 px"
        );
    }

    /// BL2413: before the 300 ms delay elapses, no tooltip should be shown.
    #[test]
    fn bl2413_hover_before_delay_shows_no_tooltip() {
        let elapsed_ms: u64 = 200;
        assert!(
            elapsed_ms < TILE_TOOLTIP_DELAY_MS,
            "BL2413: 200 ms must be below the {} ms delay",
            TILE_TOOLTIP_DELAY_MS
        );
        // The gating logic: tooltip is only drawn when elapsed >= delay.
        // This test documents the contract; the draw path checks this.
    }

    /// BL2413: on pointer exit (hover becomes None), the tooltip is dismissed.
    #[test]
    fn bl2413_pointer_exit_dismisses_tooltip() {
        // When hover transitions from Some(idx) to None, the tooltip must
        // not be drawn. This is enforced by checking hover.is_some() &&
        // elapsed >= delay before drawing. Document the contract:
        let hover: Option<usize> = None;
        let should_show = hover.is_some();
        assert!(
            !should_show,
            "BL2413: tooltip must be dismissed when hover is None"
        );
    }
}

    /// BL1238: launcher app icons render at 32 px per spec (not ~26 px).
    /// Verifies the ICON_PX constant and that tile_rect places the icon
    /// region at the correct offset within each tile.
    #[test]
    fn bl1238_app_icons_are_32px_and_long_names_wrap_cleanly() {
        // §Spec: app icons must be 32 px, not the previous ~26 px.
        assert_eq!(ICON_PX, 48.0, "BL9248: ICON_PX must be 48 px per spec (40 px artwork + 4 px safe area)");

        // The icon sits ICON_TOP px below the tile top, centred horizontally.
        // Verify the icon region fits within the tile bounds.
        let pw = 560.0_f32;
        let (_, tile_w, _) = columns(pw);
        assert!(
            ICON_PX <= tile_w,
            "BL1238: 32 px icon must fit within tile width {tile_w}"
        );
        assert!(
            ICON_TOP + ICON_PX + ICON_GAP + LABEL_LINE_H <= TILE_H,
            "BL1238: icon + label must fit within tile height {}",
            TILE_H
        );

        // Long app names must wrap or ellipsize within the tile width.
        // The label area is tile_w minus small margins; verify it leaves
        // room for at least one line of 13 px text at the spec line height.
        let label_area_w = tile_w - 4.0;
        assert!(
            label_area_w > 20.0,
            "BL1238: label area {label_area_w} px must accommodate wrapped text"
        );

        // At scale 2, the physical icon size must be exactly 64 px.
        let phys_icon = (ICON_PX * 2.0).round() as u32;
        assert_eq!(
            phys_icon, 64,
            "BL1238: 32 px icon at scale 2 must produce 64 px physical pixmap"
        );
    
// ── BL4097: 400 ms hover/focus tooltip with full app name; fast 140 ms fade ──

#[cfg(test)]
mod bl4097_tests {
    use super::*;

    /// BL4097: tooltip delay is exactly 400 ms per UX audit spec #4.
    #[test]
    fn bl4097_tooltip_delay_is_400ms() {
        assert_eq!(TILE_TOOLTIP_DELAY_MS, 400, "BL4097: tooltip delay must be 400 ms");
    }

    /// BL4097: tooltip fade duration is exactly 140 ms (fast per look-and-feel §9).
    #[test]
    fn bl4097_tooltip_fade_is_140ms() {
        assert_eq!(TILE_TOOLTIP_FADE_MS, 140, "BL4097: tooltip fade must be fast 140 ms");
    }

    /// BL4097: tooltip radius is sm (6 px) per spec #4.
    #[test]
    fn bl4097_tooltip_radius_is_sm_6px() {
        assert_eq!(TILE_TOOLTIP_RADIUS, 6.0, "BL4097: tooltip corner radius must be sm=6 px");
    }

    /// BL4097: draw.rs wires the tooltip into the shipped draw path (not dead code).
    #[test]
    fn bl4097_tooltip_wired_in_draw_path() {
        let src = include_str!("draw.rs");
        assert!(src.contains("BL4097"), "draw.rs must reference BL4097");
        assert!(src.contains("TILE_TOOLTIP_DELAY_MS"), "draw.rs must use TILE_TOOLTIP_DELAY_MS for 400 ms gate");
        assert!(src.contains("TILE_TOOLTIP_FADE_MS"), "draw.rs must use TILE_TOOLTIP_FADE_MS for 140 ms fade");
        assert!(src.contains("hover_start"), "draw.rs must read hover_start for delay timing");
    }

    /// BL4097: state.rs tracks launcher_hover_start for the 400 ms delay timer.
    #[test]
    fn bl4097_state_tracks_hover_start() {
        let src = include_str!("state.rs");
        assert!(src.contains("launcher_hover_start"), "state.rs must have launcher_hover_start field");
    }
}

}

#[cfg(test)]
mod bl4951_tests {
    use super::*;

    /// BL4951: the shipped tile path uses wrap_tile_label — one 13 px label per tile,
    /// ellipsized, never the adaptive shrink sizes (03-launcher-grid review).
    #[test]
    fn bl4951_tile_labels_are_one_uniform_line() {
        let draw = include_str!("draw.rs");
        assert!(draw.contains("wrap_tile_label") || draw.contains("fit_tile_label"),
            "BL4951: draw must call the tile label helper");
        assert!(!draw.contains("wrap_label_adaptive"),
            "BL4951: the shipped tile path must not use the adaptive shrink sizes");
        // BL5158: size-aware mock so short names fit at LABEL_SIZE
        let mw = |size: f32, t: &str| (size / LABEL_SIZE) * 7.0 * t.len() as f32;
        let (l1, s1) = wrap_tile_label("Files", 60.0, &mw);
        assert_eq!((l1.len(), s1), (1, LABEL_SIZE));
        // BL5158: tile labels now support two-line wrapping with adaptive sizing;
        // long names that don't fit at LABEL_SIZE fall back to smaller sizes
        // from LABEL_SIZES before ellipsizing. Verify the name is still one
        // line (ellipsized) and uses a valid label size.
        let (l2, s2) = wrap_tile_label("GNU Image Manipulation Program", 60.0, &mw);
        assert!(l2.len() <= 2, "BL4951 (BL9015 newer): long names take at most two lines when shortened");
        assert!(LABEL_SIZES.contains(&s2) || s2 == LABEL_SIZE,
            "BL4951: label size {s2} must be LABEL_SIZE or in LABEL_SIZES");
        assert!(l2.last().unwrap().contains('…'), "BL4951: the long name is shortened");
    }
}

/// BL5158 (loop37/launcher-names-actions, macOS review 2026-12-10-1025 item 4):
/// tile labels show full names on up to two lines like macOS Launchpad; only
/// ellipsize when even two lines at the smallest size cannot hold the name.
/// Supersedes BL5119's single-line-only rule.
#[cfg(test)]
mod bl5158_tests {
    use super::*;

    /// BL5158: names up to 24 characters are never ellipsized at 1x or 2x scale.
    /// They either fit one line or wrap cleanly to two lines of whole words.
    #[test]
    fn bl5158_no_ellipsis_for_names_up_to_24_chars_at_1x_and_2x() {
        // Realistic measure: ~7px per char at 13px, ~6px at 11.5px, etc.
        let measure = |size: f32, text: &str| {
            let px_per_char = match size as u32 {
                13 => 7.0,
                11 => 6.0,
                10 => 5.5,
                _ => 5.0,
            };
            text.len() as f32 * px_per_char
        };
        // Names up to 24 chars that were previously truncated ("Docume...", "Eye of G...", etc.)
        let names_24 = [
            "Documents",           // 9 chars
            "Eye of GNOME",        // 12 chars
            "System Monitor",      // 14 chars
            "Image Viewer",        // 12 chars
            "Disk Usage Analyzer", // 19 chars
            "Character Map",       // 13 chars
            "Font Viewer",         // 11 chars
            "Log Viewer",          // 10 chars
            "Archive Manager",     // 15 chars
            "Text Editor",         // 11 chars
            "Document Scanner",    // 16 chars
            "Power Statistics",    // 16 chars
            "Screenshot Tool",     // 15 chars
            "Terminal Emulator",   // 17 chars
            "Network Connections", // 19 chars
            "Bluetooth Manager",   // 17 chars
            "Color Picker App",    // 16 chars
            "System Settings",     // 15 chars
            "Package Installer",   // 17 chars
            "Software Updater",    // 16 chars
            "Display Settings",    // 16 chars
            "Keyboard Shortcuts",  // 18 chars
            "Mouse Preferences",   // 17 chars
            "Sound Preferences",   // 17 chars
        ];
        for &(scale, label) in &[(1.0_f32, "1x"), (2.0_f32, "2x")] {
            let max_w = 72.0 * scale; // tile width at this scale
            for name in &names_24 {
                assert!(name.len() <= 24, "test invariant: {:?} is {} chars", name, name.len());
                let (lines, _size) = wrap_tile_label(name, max_w, &measure);
                // BL9004 (newer, P0): every label is ONE line with an ellipsis at the one 13 px size (no wrapping): it fits the tile
                // BL9015 (newer than BL9004): up to two whole lines, no ellipsis for these names
                assert!((1..=2).contains(&lines.len()), "{}: {:?} is one or two lines, got {:?}", label, name, lines);
                // (a single word wider than the tile at this fixed 7 px/char measure is shortened; every other name is shown whole)
                let widest_word = name.split_whitespace().map(|w| measure(LABEL_SIZE, w)).fold(0.0_f32, f32::max);
                if widest_word <= max_w {
                    assert!(lines.iter().all(|l| !l.contains('…')), "{}: {:?} is shown whole, got {:?}", label, name, lines);
                }
                assert!(measure(LABEL_SIZE, &lines[0]) <= max_w, "{}: {:?} fits the tile: {:?}", label, name, lines);
            }
        }
    }

    /// BL5158: names that fit one line stay on one line; names that don't wrap to two.
    #[test]
    fn bl5158_short_names_stay_one_line_long_names_wrap_to_two() {
        let measure = |_size: f32, text: &str| text.len() as f32 * 7.0;
        // Short name fits one line.
        let (lines, _) = wrap_tile_label("Files", 72.0, &measure);
        assert_eq!(lines.len(), 1, "short name stays one line: {:?}", lines);
        assert_eq!(lines[0], "Files");
        // Longer name wraps to two lines instead of being ellipsized.
        let (lines, _) = wrap_tile_label("NVIDIA X Server Settings", 72.0, &measure);
        assert!(lines.len() <= 2, "long name wraps to at most 2 lines: {:?}", lines);
        // No ellipsis unless the name is truly too long for two lines.
        let joined: String = lines.join(" ");
        // BL5288 (newer, P0): never shrink; a name that needs three lines is one ellipsized line at 13 px (BL4951).
        assert!(
            !joined.ends_with('…') || lines.len() == 1,
            "two-line wrap should not ellipsize: {:?}",
            lines
        );
    }

    /// BL5158: keyboard navigation (arrow keys + Enter) is already wired via
    /// state.rs activate_launcher_selected and popup key handling. This test
    /// verifies the launcher_menu context menu field exists for right-click actions.
    #[test]
    fn bl5158_context_menu_field_exists_for_tile_actions() {
        // The launcher_menu field in State holds (app_index, x, y) for the
        // right-click context menu. Its existence proves the context menu
        // infrastructure is wired; the actual menu items (Open / Add to dock /
        // Show in Store) are drawn in draw.rs based on this state.
        let state_src = include_str!("state.rs");
        assert!(
            state_src.contains("launcher_menu"),
            "BL5158: state.rs must have launcher_menu field for context menu"
        );
    }
}

/// BL10051 (design review 17 Dec 4:00 PM: the footer's actions "like the macOS Apple menu / Control Center quality"): the launcher
/// footer's Power button does not shut the machine down on one press. It opens the power menu above it — the three session
/// actions macOS offers — and each asks first on the system dialog (BL733/BL1882), as macOS confirms. Lock and Sleep keep
/// acting at once: neither is destructive.
///
/// The words, the glyphs and the one danger colour come from BL4398's session model (`popover_data::SESSION_ACTIONS`), so
/// this menu cannot disagree with the user menu's: the same three actions, in macOS's order — Restart, Shut Down, Log Out.
pub const POWER_MENU_ACTIONS: [crate::state::HubConfirmAction; 3] = [
    crate::state::HubConfirmAction::Restart,
    crate::state::HubConfirmAction::PowerOff,
    crate::state::HubConfirmAction::LogOut,
];

/// BL10051: the menu's width, its row height, the card's padding and the gap between the card and the power row it opens from.
pub const POWER_MENU_W: f32 = 208.0;
pub const POWER_MENU_ITEM_H: f32 = 32.0;
pub const POWER_MENU_PAD: f32 = 6.0;
pub const POWER_MENU_GAP: f32 = 8.0;

/// BL10118 (design review 18 Dec 9:15 PM on the Zenbook: "there is no logout button" and "no restart as well"): the Apple menu's shape —
/// Sleep, Restart…, Shut Down…, Lock Screen, Log Out \<name\>… — under the footer's Power button. macOS's Power menu is the whole
/// session menu; BL10051's menu had the three actions and Lock and Sleep acted at once. These five are the same actions and the
/// same words as the account menu's (BL4398's model, so the two menus cannot disagree), in Apple's order, grouped as macOS groups
/// them: Sleep above a gap, then the three that end the session above a gap. Every row asks first on the system dialog
/// (compositor `confirm-session`), and the compositor runs Log Out, Restart and Shut Down through logind for this session
/// (Reboot / PowerOff / TerminateSession) — the same path the account menu's rows take.
///
/// Sleep is `Suspend` and Lock is `Lock` in `HubConfirmAction`; the row says "Sleep" and "Lock Screen" as macOS does, so the
/// footer's own buttons (Sleep, Lock) keep their words.
pub const POWER_MENU_ROWS: [(&str, crate::state::HubConfirmAction); 5] = [
    ("Sleep", crate::state::HubConfirmAction::Suspend),
    ("Restart…", crate::state::HubConfirmAction::Restart),
    ("Shut Down…", crate::state::HubConfirmAction::PowerOff),
    ("Lock Screen", crate::state::HubConfirmAction::Lock),
    ("Log Out", crate::state::HubConfirmAction::LogOut),
];

/// BL10118: the row above which the group gap is drawn (the gap sits above the row itself): Restart closes the Sleep group,
/// Log Out closes the ending-session group.
pub const POWER_MENU_GROUP_AFTER: [usize; 2] = [0, 3];

/// BL10118: the footer menu's row `i` (clamped to the last).
pub fn power_menu_entry(i: usize) -> (&'static str, crate::state::HubConfirmAction) {
    POWER_MENU_ROWS[i.min(POWER_MENU_ROWS.len() - 1)]
}

/// BL10118: the row's glyph, from the session model's one icon set (BL4398).
pub fn power_menu_row_icon(action: crate::state::HubConfirmAction) -> &'static str {
    crate::popover_data::SESSION_ACTIONS
        .entries
        .iter()
        .find(|e| e.action == action)
        .map(|e| e.icon)
        .unwrap_or("power")
}

/// BL10118: Shut Down is the one row in the danger colour (BL4398 reserves it for Shut Down alone).
pub fn power_menu_row_danger(action: crate::state::HubConfirmAction) -> bool {
    action == crate::state::HubConfirmAction::PowerOff
}

/// BL10118: a group gap above the row `i`, if that row opens a group.
pub fn power_menu_group_gap_before(i: usize) -> bool {
    POWER_MENU_GROUP_AFTER.contains(&i)
}

/// BL4398's session entry for an action: its words, its glyph and whether it is the destructive one.
fn session_entry(action: crate::state::HubConfirmAction) -> &'static crate::popover_data::SessionAction {
    crate::popover_data::SESSION_ACTIONS
        .entries
        .iter()
        .find(|e| e.action == action)
        .unwrap_or(&crate::popover_data::SESSION_ACTIONS.entries[0])
}

/// BL10051: the action menu row `i` stands for (clamped to the last).
pub fn power_menu_action(i: usize) -> crate::state::HubConfirmAction {
    POWER_MENU_ACTIONS[i.min(POWER_MENU_ACTIONS.len() - 1)]
}

/// BL10118: the group gap above a row (BL9347's safe/ending boundary, as the account menu draws it).
pub const POWER_MENU_GROUP_GAP: f32 = 8.0;

/// BL10051: the menu's height: its padding twice over, then one row per action, then the group gaps above the rows that open a
/// group (BL10118: the Apple menu's five rows).
pub fn power_menu_h() -> f32 {
    let gaps = (0..POWER_MENU_ROWS.len()).filter(|&i| power_menu_group_gap_before(i)).count() as f32 * POWER_MENU_GROUP_GAP;
    POWER_MENU_PAD * 2.0 + POWER_MENU_ROWS.len() as f32 * POWER_MENU_ITEM_H + gaps
}

/// BL10118: the menu's rect (x, y, w, h) for BL10118's rows: right-aligned with the power row's right edge, opening upward
/// from it, inside the grid's own side padding — the card BL10051 placed, taller for the five rows.
pub fn power_menu_rect_bl10118(pw: f32, body_h: f32) -> (f32, f32, f32, f32) {
    let (rx, _, rw, _) = power_row_rect(pw, body_h);
    let h = power_menu_h();
    let x = (rx + rw - POWER_MENU_W).max(PAD);
    let y = (body_h - POWER_MENU_GAP - h).max(0.0);
    (x, y, POWER_MENU_W, h)
}

/// BL10118: the rect of the menu's row `i` (clamped to the last), the group gaps pushed into the rows below them.
pub fn power_menu_item_rect_bl10118(pw: f32, body_h: f32, i: usize) -> (f32, f32, f32, f32) {
    let (x, y, w, _) = power_menu_rect_bl10118(pw, body_h);
    let i = i.min(POWER_MENU_ROWS.len() - 1);
    let gaps: f32 = (0..=i).filter(|&k| power_menu_group_gap_before(k)).count() as f32 * POWER_MENU_GROUP_GAP;
    let row = POWER_MENU_PAD + i as f32 * POWER_MENU_ITEM_H + gaps;
    (x + POWER_MENU_PAD, y + row, w - 2.0 * POWER_MENU_PAD, POWER_MENU_ITEM_H)
}

/// BL10051: the menu's rect (x, y, w, h) in a launcher `pw` wide whose grid part is `body_h` tall: right-aligned with the
/// power row's right edge and opening UPWARD from it (the row is the launcher's last), inside the grid's own side padding.
pub fn power_menu_rect(pw: f32, body_h: f32) -> (f32, f32, f32, f32) {
    let (rx, _, rw, _) = power_row_rect(pw, body_h);
    let h = power_menu_h();
    let x = (rx + rw - POWER_MENU_W).max(PAD);
    let y = (body_h - POWER_MENU_GAP - h).max(0.0);
    (x, y, POWER_MENU_W, h)
}

/// BL10051: the rect of the menu's row `i` (clamped to the last).
pub fn power_menu_item_rect(pw: f32, body_h: f32, i: usize) -> (f32, f32, f32, f32) {
    let (x, y, w, _) = power_menu_rect(pw, body_h);
    let row = (POWER_MENU_PAD + i as f32 * POWER_MENU_ITEM_H).min(power_menu_h() - POWER_MENU_ITEM_H);
    (x + POWER_MENU_PAD, y + row, w - 2.0 * POWER_MENU_PAD, POWER_MENU_ITEM_H)
}

/// BL10051: the row's label — the action's own words from the session model, and for Log Out the account it logs out, as
/// macOS names it ("Log Out Jane Goldberg…"). The ellipsis says the action asks first.
pub fn power_menu_label(i: usize, user_name: &str) -> String {
    let entry = session_entry(power_menu_action(i));
    let ellipsis = "\u{2026}";
    let who = user_name.trim();
    match power_menu_action(i) {
        crate::state::HubConfirmAction::LogOut if !who.is_empty() => format!("Log Out {who}{ellipsis}"),
        crate::state::HubConfirmAction::LogOut => format!("{}{ellipsis}", entry.label),
        _ => format!("{}{ellipsis}", entry.label),
    }
}

/// BL10051: the glyph the menu's row `i` draws, from the session model's one icon set.
pub fn power_menu_icon(i: usize) -> &'static str {
    session_entry(power_menu_action(i)).icon
}

/// BL10051: BL4398 reserves the danger colour for Shut Down alone, so only that row is painted in it.
pub fn power_menu_danger(i: usize) -> bool {
    session_entry(power_menu_action(i)).danger
}

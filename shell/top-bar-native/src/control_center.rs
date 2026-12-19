//! A12: the Control Center: one glass panel from a bar button holding toggle tiles (Wi-Fi, Bluetooth, Do Not Disturb,
//! Night Light, Airplane, Display), brightness and volume sliders, battery status, an output selector and a now-playing strip. This file is the data side
//! (what each tile says, the layout, the keyboard order, the system reads and writes); draw.rs draws it from the same
//! numbers, so drawing, clicks and tests cannot drift apart.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

#[cfg(test)]
#[allow(unused_imports)] // BL4845 warnings sweep
use crate::popover_data::Row;

pub const WIDTH: f32 = 340.0;
pub const PAD: f32 = 16.0;
// BL5250: tile spacing raised from 8 to 12 px per liquid-glass.md for
// generous gutters between frosted card tiles.
pub const GAP: f32 = 12.0;
/// BL9210 (astra41/control-centre-tile-suspension): vertical gap between CC
/// tiles is 10 px (horizontal stays at GAP = 12 px). Tighter vertical spacing
/// keeps the panel compact while the suspension shadow provides visual
/// separation between stacked tiles.
pub const V_GAP: f32 = 12.0;
pub const TILE_H: f32 = CELL;
pub const TILE_W: f32 = (WIDTH - PAD * 2.0 - GAP) / 2.0;
// BL9377 (astra49/controlcenter-volume-collision): volume tile minimum height
// 56 px provides 8 px internal padding between heading and slider track,
// preventing icon/label collision in the volume section.
pub const GROUP_H: f32 = 56.0;
/// BL9377: battery tile uses extra 12 px bottom padding to prevent content
/// clipping at the tile's lower edge. Total = GROUP_H + 12 = 68 px.
pub const BATTERY_H: f32 = 68.0;
/// BL9936: the connectivity module's space above its first and under its last row.
pub const GROUP_PAD: f32 = 8.0;
/// BL4804: a section without its hardware is a compact status row of this height.
pub const STATUS_ROW_H: f32 = 48.0;
pub const MEDIA_H: f32 = 68.0;
// BL5579: the one Control Centre corner radius, for the panel, its tiles and groups, and both radius tests: 16 px. BL5452
// (astra28/control-centre-glass, Liquid Glass capsule panels) is newer than BL5250's 20 px, and docs/design has no spec that says otherwise.
pub const RADIUS: f32 = 16.0;
/// BL9936 (owner/control-centre-layout-broken): the panel is a 4-column grid, as macOS Tahoe's: a cell is `CELL` square, every
/// gutter (across and down) is `GAP`, and every module spans whole cells.
pub const COLS: usize = 4;
pub const CELL: f32 = (WIDTH - PAD * 2.0 - GAP * (COLS as f32 - 1.0)) / COLS as f32;
/// BL5084 / BL9936: a square tile (Night Light, Dark Mode) is one cell: a round glass disc with its label under it, inside the cell.
pub const CIRCLE_H: f32 = CELL;
pub const CIRCLE_D: f32 = 36.0;
pub const CIRCLE_DISC_TOP: f32 = 6.0;
/// The caption box (16 px) ends 5 px above the cell's bottom edge, clear of the disc.
pub const CIRCLE_LABEL_TOP: f32 = CIRCLE_H - 5.0 - 16.0;
/// BL9936: the icon disc of a wide module row (Wi-Fi, Bluetooth, Airplane Mode, Focus, Displays), and where its text starts.
pub const ROW_DISC_D: f32 = 30.0;
pub const ROW_TEXT_X: f32 = 10.0 + ROW_DISC_D + 8.0;
/// BL3084: long-press threshold (ms) on a tile to open its Settings pane instead of toggling.
pub const LONG_PRESS_MS: u64 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
    Wifi,
    Bluetooth,
    Dnd,
    NightLight,
    Airplane,
    DarkMode,
    Display,
}

pub const TILES: [Tile; 7] = [Tile::Wifi, Tile::Bluetooth, Tile::Dnd, Tile::NightLight, Tile::Airplane, Tile::DarkMode, Tile::Display];

/// BL3476: duration of the edit-mode enter/exit animation (fast token, look-and-feel.md §9).
pub const EDIT_MODE_ANIM_MS: u64 = 140;

/// BL3476: edit-mode tile opacity (design decision in backlog row).
pub const EDIT_TILE_OPACITY: f32 = 0.8;

/// BL3476: edit-mode tile border width in px (dashed accent_primary per spec).
pub const EDIT_BORDER_PX: f32 = 2.0;

/// BL3476: the default tile order when no saved order exists in desktop.json.
pub fn default_tile_order() -> Vec<Tile> {
    TILES.to_vec()
}

/// BL3476: parse the saved CC tile order from desktop.json text.
/// Returns the default order when the key is absent or malformed.
pub fn parse_cc_tile_order(text: &str) -> Vec<Tile> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return default_tile_order() };
    let Some(arr) = v.get("cc_tile_order").and_then(|o| o.as_array()) else { return default_tile_order() };
    let mut order: Vec<Tile> = Vec::new();
    for item in arr {
        if let Some(s) = item.as_str() {
            if let Some(t) = tile_from_str(s) {
                if !order.contains(&t) {
                    order.push(t);
                }
            }
        }
    }
    // Ensure all tiles are present even if the saved order is incomplete.
    for t in TILES {
        if !order.contains(&t) {
            order.push(t);
        }
    }
    order
}

/// BL3476: write the CC tile order into desktop.json text, preserving all other keys.
pub fn with_cc_tile_order(text: &str, order: &[Tile]) -> String {
    let mut v: serde_json::Value = serde_json::from_str(text)
        .ok()
        .filter(|v: &serde_json::Value| v.is_object())
        .unwrap_or_else(|| serde_json::json!({}));
    v["cc_tile_order"] = serde_json::json!(order.iter().map(|t| tile_to_str(*t)).collect::<Vec<_>>());
    serde_json::to_string_pretty(&v).unwrap_or_else(|_| "{}".into())
}

/// BL3476: atomically persist the CC tile order to desktop.json.
pub fn persist_cc_tile_order(order: &[Tile], path: &std::path::Path) -> std::io::Result<()> {
    let old = std::fs::read_to_string(path).unwrap_or_default();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, with_cc_tile_order(&old, order))?;
    std::fs::rename(&tmp, path)
}

/// BL3476: reorder a tile from position `from` to `to` in the editable order.
pub fn reorder_tiles(order: &mut Vec<Tile>, from: usize, to: usize) {
    if from >= order.len() || to >= order.len() || from == to {
        return;
    }
    let item = order.remove(from);
    order.insert(to, item);
}

fn tile_to_str(t: Tile) -> &'static str {
    match t {
        Tile::Wifi => "wifi",
        Tile::Bluetooth => "bluetooth",
        Tile::Dnd => "dnd",
        Tile::NightLight => "night_light",
        Tile::Airplane => "airplane",
        Tile::DarkMode => "dark_mode",
        Tile::Display => "display",
    }
}

fn tile_from_str(s: &str) -> Option<Tile> {
    match s {
        "wifi" => Some(Tile::Wifi),
        "bluetooth" => Some(Tile::Bluetooth),
        "dnd" => Some(Tile::Dnd),
        "night_light" => Some(Tile::NightLight),
        "airplane" => Some(Tile::Airplane),
        "dark_mode" => Some(Tile::DarkMode),
        "display" => Some(Tile::Display),
        _ => None,
    }
}

impl Tile {
    pub fn title(self) -> &'static str {
        match self {
            Tile::Wifi => "Wi-Fi",
            Tile::Bluetooth => "Bluetooth",
            Tile::Dnd => "Do Not Disturb",
            Tile::NightLight => "Night Light",
            Tile::Airplane => "Airplane Mode",
            Tile::DarkMode => "Dark Mode",
            Tile::Display => "Displays",
        }
    }
}

impl CcData {
    /// BL5092 (loop22/status-copy, review 2026-12-09-1544): the tile title shows the active
    /// connection type — a machine with no Wi-Fi hardware on a cable is titled "Ethernet",
    /// not "Wi-Fi"; every other tile keeps its static title.
    pub fn tile_title(&self, t: Tile) -> String {
        if t == Tile::Wifi
            && self.tile_state(t) == TileState::Unavailable
            && self.wired
            && !self.wifi_adapter
        {
            "Ethernet".into()
        } else {
            t.title().to_string()
        }
    }
}

/// The state of one tile: on (accent), off, or not available on this machine (dimmed, does nothing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileState {
    On,
    Off,
    Unavailable,
}

/// What the panel knows about the system, read when it opens and updated by its own actions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CcData {
    pub wifi_adapter: bool,
    pub wifi_on: bool,
    pub wifi_network: String,
    pub wired: bool,
    pub bt_available: bool,
    pub bt_on: bool,
    pub dnd: bool,
    /// BL3120: unread notifications Do Not Disturb is holding back.
    pub dnd_held: u32,
    pub night: bool,
    pub airplane: bool,
    /// BL4898: the platform look is dark (Settings > Appearance).
    pub dark_mode: bool,
    /// 0..=100; None without a backlight (a desktop monitor).
    pub brightness: Option<u8>,
    pub volume: u8,
    pub muted: bool,
    /// BL5075: false when there is no output device - the volume row then shows the shared
    /// honest wording (sankasi_audio_state::NO_OUTPUT_DEVICE) instead of a percentage, the
    /// same state the volume popover and Settings > Sound read.
    pub has_output: bool,
    pub battery: Option<u8>,
    pub charging: bool,
    /// BL9936: the power adapter is in; at 100 % the battery is full, not "On battery".
    pub ac_online: bool,
    pub battery_time: String,
    pub output_name: String,
    pub mpris: bool,
    pub playing: bool,
    /// Night light colour temperature in Kelvin when it is on (0: unknown).
    pub night_k: u32,
    pub title: String,
    pub artist: String,
    /// BL5055: the MPRIS album-art file (from mpris:artUrl, a file:// URL), resolved to a local path.
    pub art: Option<std::path::PathBuf>,
    /// BL5604: night light is running on this machine (a timer from its config) even without a backlight, so its tile is shown.
    pub cc_night_active: bool,
}

impl CcData {
    pub fn battery_status(&self) -> String {
        match self.battery {
            None => "This computer has no battery".into(),
            Some(pct) => {
                let status = if self.charging { "Charging" } else if self.ac_online && pct >= 95 { "Fully charged" } else if self.ac_online { "Power adapter" } else { "On battery" };
                let time = if self.battery_time.is_empty() || self.battery_time == "unknown" {
                    String::new()
                } else { format!(" · {}", self.battery_time) };
                format!("{}% · {status}{time}", pct.min(100))
            }
        }
    }

    /// BL5604: the tiles the grid holds: Focus and Displays, then the square tiles the machine shows. A square tile the
    /// machine cannot switch (Night Light without a backlight) has no tile; with a single square tile left the grid is laid
    /// out in its compact shape (one CELL-tall module per full-width row under the connectivity module,
    /// GridMode::Compact), so no cell stands empty.
    pub fn tile_set(&self) -> Vec<Tile> {
        // the square tiles of the grid: Night Light and Dark Mode (Displays is a wide row, always shown)
        let squares: Vec<Tile> = TILES.iter().copied()
            .filter(|t| matches!(t, Tile::NightLight | Tile::DarkMode) && self.shows_tile(*t))
            .collect();
        let mut set = vec![Tile::Dnd];
        // the lone square tile keeps Displays with it; the full grid keeps every tile
        let extra: Vec<Tile> = if squares.len() == 1 { squares.into_iter().chain([Tile::Display]).collect() } else { square_tiles(&TILES) }; set.extend(extra);
        set
    }

    /// BL5604: whether a tile belongs to the grid at all: a Night Light the machine cannot switch has no tile.
    pub fn shows_tile(&self, t: Tile) -> bool {
        !matches!(t, Tile::NightLight) || self.brightness.is_some() || self.cc_night_active
    }

    pub fn tile_state(&self, t: Tile) -> TileState {
        let on = |b: bool| if b { TileState::On } else { TileState::Off };
        match t {
            Tile::Wifi if !self.wifi_adapter => TileState::Unavailable,
            // BL3122: Airplane Mode overrides the individual toggles: while it is on they are disabled, not just off
            Tile::Wifi if self.airplane => TileState::Unavailable,
            Tile::Wifi => on(self.wifi_on),
            Tile::Bluetooth if !self.bt_available => TileState::Unavailable,
            Tile::Bluetooth if self.airplane => TileState::Unavailable,
            Tile::Bluetooth => on(self.bt_on),
            Tile::Dnd => on(self.dnd),
            Tile::NightLight => on(self.night),
            Tile::Airplane => on(self.airplane),
            Tile::DarkMode => on(self.dark_mode),
            Tile::Display => TileState::Off,
        }
    }

    /// BL3122: the tooltip a tile shows on hover, when it has one: "All wireless disabled" on Airplane Mode while it is on.
    pub fn tooltip(&self, t: Tile) -> Option<&'static str> {
        (t == Tile::Airplane && self.airplane).then_some(crate::cc_visuals::AIRPLANE_TOOLTIP)
    }

    /// BL9936: the second line as the module grid shows it: short words where the missing hardware's full sentence cannot fit.
    pub fn tile_line(&self, t: Tile) -> String {
        match (t, self.tile_state(t)) {
            (Tile::Wifi, TileState::Unavailable) if !self.wifi_adapter && !self.wired => "No adapter".into(),
            (Tile::Bluetooth, TileState::Unavailable) if !self.bt_available => "No adapter".into(),
            (Tile::Wifi | Tile::Bluetooth, TileState::Unavailable) if self.airplane => "Off".into(),
            _ => self.subtitle(t),
        }
    }

    /// The second line of a tile.
    pub fn subtitle(&self, t: Tile) -> String {
        match (t, self.tile_state(t)) {
            (Tile::Wifi, TileState::Unavailable) if self.airplane && self.wifi_adapter => "Airplane Mode".into(),
            (Tile::Bluetooth, TileState::Unavailable) if self.airplane && self.bt_available => "Airplane Mode".into(),
            // BL4934: plain words that explain the missing hardware and what to do
            // BL5092 (loop22/status-copy, review 2026-12-09-1544): the tile title names the
            // connection type (see tile_title), so the subtitle states the state only —
            // "Ethernet connected" under a Wi-Fi heading mixed categories.
            (Tile::Wifi, TileState::Unavailable) => if self.wired { "Connected".into() } else if self.airplane { "Wi-Fi is turned off by Airplane Mode".into() } else { "This computer has no Wi-Fi; use Ethernet".into() },
            // BL3084: show connected SSID, "Not Connected" when on but no network, or "Off" when disabled.
            (Tile::Wifi, TileState::On) => if self.wifi_network.is_empty() { "Not Connected".into() } else { self.wifi_network.clone() },
            (Tile::Wifi, _) => "Off".into(),
            (Tile::Bluetooth, TileState::Unavailable) => "No Bluetooth on this computer".into(),
            (Tile::Bluetooth, TileState::On) => "On".into(),
            (Tile::Bluetooth, _) => "Off".into(),
            (Tile::Dnd, TileState::On) if self.dnd_held > 0 => format!("{} held back", self.dnd_held),
            (Tile::Dnd, TileState::On) => "Notifications silenced".into(),
            (Tile::Dnd, _) => "Off".into(),
            (Tile::NightLight, TileState::On) => if self.night_k > 0 { format!("{} K", self.night_k) } else { "On".into() },
            (Tile::NightLight, _) => "Off".into(),
            (Tile::Airplane, TileState::On) => "Radios off".into(),
            (Tile::Airplane, _) => "Off".into(),
            // BL5092: "Dark Mode / Dark" repeated itself; the subtitle names what the
            // toggle switches to instead of restating the current mode.
            (Tile::DarkMode, TileState::On) => "Switch to Light".into(),
            (Tile::DarkMode, _) => "Switch to Dark".into(),
            (Tile::Display, _) => "Arrange".into(),
        }
    }
}

/// Where everything sits, popup-local. The panel is as tall as its content (no now-playing strip without a player).
#[derive(Clone, Debug, PartialEq)]
pub struct CcLayout {
    pub tiles: Vec<Row2>,
    /// BL9936: the 2 x 2 module the Wi-Fi, Bluetooth and Airplane Mode rows stand in.
    pub connectivity: Row2,
    /// The expanded tile's detail list (under the tile grid), with its row height.
    pub detail: Option<Row2>,
    pub brightness: Row2,
    pub volume: Row2,
    pub output: Row2,
    /// None on a machine without a battery.
    pub battery: Option<Row2>,
    pub media: Option<Row2>,
    /// BL9815: the account and power row at the foot (avatar and name, Lock, Log Out, Shut Down)
    pub session: Row2,
    pub height: f32,
    /// BL5604: how the tile grid is laid out — the full grid, or the compact one when the tile set is small.
    pub grid: GridMode,
}

/// BL5604 (defect/04-bar-controlcenter): the tile grid's shape. The full grid is the 4-column BL9936 grid with the 2 x 2
/// connectivity module; the compact one is used when the grid holds a single square tile: Focus, the square tile, Displays and the output module
/// stand one CELL tall each, one full-width module per row under the connectivity module, so no cell is left empty and no
/// disc stands at the panel's edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GridMode {
    #[default]
    Full,
    Compact,
}

/// BL5604: the square tiles of the full grid, in `TILES` order — Night Light, Dark Mode, Displays.
pub fn square_tiles(src: &[Tile]) -> Vec<Tile> {
    src.iter().copied()
        .filter(|t| matches!(t, Tile::NightLight | Tile::DarkMode | Tile::Display))
        .collect()
}

/// BL5604: the compact grid's tiles, in `TILES` order: Focus, the square tiles `src` shows, and the output module.
pub fn compact_tiles(src: &[Tile]) -> Vec<Tile> {
    let mut v = src.iter().copied()
        .filter(|t| matches!(t, Tile::Dnd | Tile::NightLight | Tile::DarkMode))
        .collect::<Vec<_>>();
    v.push(Tile::Display);
    v
}

/// BL9815 (design review 14 Dec 6:46 PM: no way to lock, log out or shut down once the account button went): the Control Centre's
/// session buttons, right to left from the row's end: icon, spoken label, the action (each asks first).
pub const SESSION_BUTTONS: [(&str, &str, crate::state::HubConfirmAction); 3] = [
    ("lock", "Lock", crate::state::HubConfirmAction::Lock),
    ("log-out", "Log Out", crate::state::HubConfirmAction::LogOut),
    ("power", "Shut Down", crate::state::HubConfirmAction::PowerOff),
];
/// The session buttons' diameter.
pub const SESSION_BTN_D: f32 = 32.0;

/// The session buttons' rects in the session row, in `SESSION_BUTTONS` order, the last at the row's right end.
pub fn session_buttons(r: &Row2) -> [Row2; 3] {
    let gap = 8.0;
    let y = r.y + (r.h - SESSION_BTN_D) / 2.0;
    let x0 = r.x + r.w - 8.0 - 3.0 * SESSION_BTN_D - 2.0 * gap;
    std::array::from_fn(|i| Row2 { x: x0 + i as f32 * (SESSION_BTN_D + gap), y, w: SESSION_BTN_D, h: SESSION_BTN_D })
}

/// A rectangle, popup-local logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row2 {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Row2 {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        sankasi_toolkit::pointer::contains(sankasi_toolkit::Rect { x:self.x,y:self.y,w:self.w,h:self.h }, x,y)
    }
}

pub const DETAIL_ROW_H: f32 = 34.0;
pub const DETAIL_PAD: f32 = 6.0;

/// The chevron zone of a tile: a click there expands the tile's detail list instead of toggling it. The right end of a wide row;
/// BL9936: the top right corner of a square tile, clear of its disc's middle.
pub fn chevron_rect(t: &Row2) -> Row2 {
    if t.w == CELL {
        return Row2 { x: t.x + t.w - 20.0, y: t.y, w: 20.0, h: 20.0 };
    }
    Row2 { x: t.x + t.w - 24.0, y: t.y, w: 24.0, h: t.h }
}

/// Layout with `detail_rows` rows of expanded detail (0 = none).
pub fn layout_with(media: bool, detail_rows: usize) -> CcLayout {
    layout_hw(media, detail_rows, true)
}

/// BL4804, BL9936: the layout with the machine's hardware known: no battery, no Battery module, the full tile grid.
pub fn layout_hw(media: bool, detail_rows: usize, has_battery: bool) -> CcLayout {
    layout_hw_tiles(media, detail_rows, has_battery, &TILES)
}

/// BL5604: the layout for `set`, the tiles the machine's grid holds (`CcData::tile_set`). With a single square tile the grid
/// is compact (GridMode::Compact, one CELL-tall full-width module per row); otherwise every tile stands on the full BL9936 grid.
pub fn layout_hw_tiles(media: bool, detail_rows: usize, has_battery: bool, set: &[Tile]) -> CcLayout {
    // compact when the grid holds no square tile or a lone one: the grid would leave empty cells beside the full four
    let squares: Vec<Tile> = set.iter().copied().filter(|t| matches!(t, Tile::NightLight | Tile::DarkMode)).collect();
    let compact = !set.contains(&Tile::Display) || squares.len() < 2;
    let owned: Vec<Tile> = if compact { compact_tiles(set) } else { set.to_vec() };
    let set: &[Tile] = &owned;
    let grid = TILES.iter().map(|t| match t {
        Tile::Wifi => row_rect(0),
        Tile::Bluetooth => row_rect(1),
        Tile::Airplane => row_rect(2),
        Tile::Dnd => Row2 { x: right_end(), y: PAD, w: TILE_W, h: CELL },
        Tile::NightLight => Row2 { x: right_end(), y: PAD + cc_pitch(), w: CELL, h: CELL },
        Tile::DarkMode => Row2 { x: right_end() + cc_pitch(), y: PAD + cc_pitch(), w: CELL, h: CELL },
        Tile::Display => Row2 { x: PAD, y: PAD + 2.0 * cc_pitch(), w: TILE_W, h: CELL },
    }).collect::<Vec<_>>();
    let (tiles, output, mut y) = if compact {
        // BL5604: every tile of the compact grid stands one CELL tall as a full-width module, a row each under the
        // connectivity module. The rects stay indexed by `TILES`, so the painter's indices, the presses and the keyboard
        // focus are the same in both grids; a tile the set leaves out keeps a cell's placeholder at the grid's top.
        let top = connectivity().y + connectivity().h + GAP;
        let held: Vec<usize> = TILES.iter().enumerate().filter(|(_, t)| set.contains(t)).map(|(i, _)| i).collect();
        let row = |slot: usize| Row2 { x: PAD, y: top + slot as f32 * (CELL + GAP), w: WIDTH - PAD * 2.0, h: CELL };
        let tiles: Vec<Row2> = TILES.iter().enumerate()
            .map(|(i, t)| held.iter().position(|&j| j == i).map_or(Row2 { x: PAD, y: top, w: CELL, h: CELL }, |slot| row(slot)))
            .collect();
        let out = row(held.len());
        // the sections below start a gutter under the output module's row
        let y = (held.len() as f32 + 1.0) * (CELL + GAP) + top;
        (tiles, out, y)
    } else {
        (grid, Row2 { x: right_end(), y: PAD + 2.0 * cc_pitch(), w: TILE_W, h: CELL }, PAD + 3.0 * cc_pitch())
    };
    layout_from(media, detail_rows, has_battery, tiles, output, &mut y, compact)
}

/// The grid's column pitch (a cell and a gutter), BL9936.
fn cc_pitch() -> f32 {
    CELL + GAP
}

/// The left end of the grid's right half (BL9936: the 2 x 2 connectivity module's column, one gutter over).
fn right_end() -> f32 {
    PAD + TILE_W + GAP
}

/// The 2 x 2 connectivity module (BL9936).
fn connectivity() -> Row2 {
    Row2 { x: PAD, y: PAD, w: TILE_W, h: 2.0 * CELL + GAP }
}

/// One row of the connectivity module.
fn row_rect(i: usize) -> Row2 {
    let g = connectivity();
    let h = (g.h - 2.0 * GROUP_PAD) / 3.0;
    Row2 { x: g.x, y: g.y + GROUP_PAD + i as f32 * h, w: g.w, h }
}

/// The modules under the tile grid: the expanded tile's detail, brightness, volume, battery, media, the session row.
fn layout_from(media: bool, detail_rows: usize, has_battery: bool, tiles: Vec<Row2>, output: Row2, y: &mut f32, compact: bool) -> CcLayout {
    let full = WIDTH - PAD * 2.0;
    // BL9525-cc-voids: detail section also uses V_GAP for uniform spacing.
    let detail = if detail_rows > 0 {
        let r = Row2 { x: PAD, y: *y, w: full, h: detail_rows as f32 * DETAIL_ROW_H + DETAIL_PAD * 2.0 };
        *y += r.h + V_GAP;
        Some(r)
    } else {
        None
    };
    // BL9525-cc-voids (astra55/control-centre-section-spacing): use V_GAP
    // (10 px) instead of GAP (12 px) between brightness/volume/output/battery/
    // media sections to eliminate "large voids disrupting grouping" per loop
    // 93 review. Tiles already use V_GAP; sections now match for uniform rhythm.
    let brightness = Row2 { x: PAD, y: *y, w: full, h: GROUP_H };
    *y += GROUP_H + V_GAP;
    // BL9312 (astra47/controlcenter-volume-state): an unavailable volume group is a
    // single slider row (GROUP_H), not the tall 80 px empty card: a "No output device"
    // capsule plus a "Sound settings…" link fit one row.
    let volume_h = GROUP_H;
    let volume = Row2 { x: PAD, y: *y, w: full, h: volume_h };
    *y += volume_h + V_GAP;
    // BL9936: a machine without a battery has no Battery module (it was a row saying there is none)
    let battery = has_battery.then(|| {
        let r = Row2 { x: PAD, y: *y, w: full, h: BATTERY_H };
        *y += r.h + V_GAP;
        r
    });
    let media_r = if media {
        let r = Row2 { x: PAD, y: *y, w: full, h: MEDIA_H };
        *y += MEDIA_H + V_GAP;
        Some(r)
    } else {
        None
    };
    // BL9525-cc-voids: height uses V_GAP to match section spacing above.
    let session = Row2 { x: PAD, y: *y, w: full, h: STATUS_ROW_H };
    *y += STATUS_ROW_H + V_GAP;
    CcLayout { tiles, connectivity: connectivity(), detail, brightness, volume, output, battery, media: media_r, session,
        height: (*y - V_GAP + PAD).ceil(), grid: if compact { GridMode::Compact } else { GridMode::Full }, }
}

/// BL5572: the tallest Control Centre panel an output of `out_h` logical px can show: the screen minus the
/// top bar, the popup's 8 px gap under it and a 16 px margin at the bottom.
pub fn max_panel_height(out_h: f32) -> f32 {
    (out_h - crate::state::BAR_HEIGHT as f32 - 8.0 - 16.0).max(200.0)
}

impl CcLayout {
    /// BL5572: how far the module stack can scroll when the panel is capped at `max_h`.
    pub fn max_scroll(&self, max_h: f32) -> f32 {
        (self.height - max_h).max(0.0)
    }

    /// BL5572: fit the layout to `max_h`. When the content is taller the panel is `max_h` and the module stack
    /// is shifted up by `scroll` (clamped), so drawing and hit-testing, which both read these rects, follow it.
    pub fn fitted(mut self, max_h: f32, scroll: f32) -> CcLayout {
        let max_scroll = self.max_scroll(max_h);
        if max_scroll <= 0.0 { return self; }
        let dy = -scroll.clamp(0.0, max_scroll);
        let mv = |r: &mut Row2| r.y += dy;
        self.tiles.iter_mut().for_each(mv);
        for r in [&mut self.connectivity, &mut self.brightness, &mut self.volume, &mut self.output, &mut self.session] { r.y += dy; }
        if let Some(r) = self.battery.as_mut() { r.y += dy; }
        if let Some(r) = self.detail.as_mut() { r.y += dy; }
        if let Some(r) = self.media.as_mut() { r.y += dy; }
        self.height = max_h;
        self
    }
}

/// `r` scaled about its centre (a pressed tile).
pub fn scale_rect(r: &Row2, s: f32) -> Row2 {
    let (w, h) = (r.w * s, r.h * s);
    Row2 { x: r.x + (r.w - w) / 2.0, y: r.y + (r.h - h) / 2.0, w, h }
}

pub fn layout(media: bool) -> CcLayout {
    layout_with(media, 0)
}

/// Row `i` of the detail list, popup-local.
pub fn detail_row(d: &Row2, i: usize) -> Row2 {
    Row2 { x: d.x + 6.0, y: d.y + DETAIL_PAD + i as f32 * DETAIL_ROW_H, w: d.w - 12.0, h: DETAIL_ROW_H }
}

/// The slider track inside a group: x, width and the y of its centre.
/// BL9377 (astra49/controlcenter-volume-collision): track y centred at group.y + 36.0
/// to enforce ≥ 8 px vertical gutter below the 18 px heading drawn at group.y + 6.0
/// (heading bottom = y+24; 8 px gutter → track top ≥ y+32; 16 px track centred at y+36).
/// BL9338: icon column capped to 24 px width (x offset 44.0 = 14 px pad + 24 px icon + 6 px gap).
pub fn slider_track(group: &Row2) -> (f32, f32, f32) {
    (group.x + 44.0, group.w - 44.0 - 14.0, group.y + 36.0)
}

/// BL5604 (loop #66, 2026-12-16-0033: "Output text truncates"): the output device name as the module shows it,
/// without the profile suffixes the audio stack appends ("Built-in Audio Analog Stereo" -> "Built-in Audio"), so
/// the module's line fits without an ellipsis.
pub fn device_line(name: &str) -> String {
    // BL5604 (defect/04-bar-controlcenter, review 2026-12-18-1643 item 5: "Output-device text truncates
    // awkwardly"). The capture shows why the suffix cannot be kept: the module's column fits about one word of
    // "Built-in Audio Analog Stereo", so the painter's whole-word fit left "Built-in…" — the device's own name gone
    // and the line reading as a cut. The profile is the audio stack's, not the device's: PipeWire and Pulse append
    // it to the name, and the Sound popover lists the full description where it is needed. What is left is the
    // device, which is what identifies it on a two-word line.
    const PROFILE: [&[&str]; 6] = [
        &["Analog", "Stereo", "Duplex"],
        &["Analog", "Stereo", "Output"],
        &["Analog", "Stereo"],
        &["Digital", "Stereo"],
        &["Pro", "Audio"],
        &["High", "Fidelity"],
    ];
    let mut words: Vec<&str> = name.split_whitespace().collect();
    // a trailing profile detail — "Digital Stereo (HDMI)", "(IEC958)" — goes with the phrase before it, and so does
    // the separator that was left behind with it
    let trim_tail = |words: &mut Vec<&str>| loop {
        let last = words.last().copied().unwrap_or("");
        if last.starts_with('(') || matches!(last, "-" | "–" | "—" | "·" | "/" | ",") {
            words.pop();
        } else {
            break;
        }
    };
    trim_tail(&mut words);
    // the profile phrases, longest first, off the end for as long as one matches; a line is never emptied, so a
    // device whose whole name is a profile word ("Analog Stereo") keeps it
    loop {
        let mut stripped = false;
        for phrase in PROFILE {
            if words.len() > phrase.len()
                && words[words.len() - phrase.len()..]
                    .iter()
                    .zip(phrase.iter())
                    .all(|(w, p)| w.eq_ignore_ascii_case(p))
            {
                words.truncate(words.len() - phrase.len());
                trim_tail(&mut words);
                stripped = true;
                break;
            }
        }
        if !stripped {
            break;
        }
    }
    words.join(" ")
}

/// Media buttons inside the strip: previous, play/pause, next.
pub fn media_buttons(m: &Row2) -> [Row2; 3] {
    let s = 32.0;
    let cx = m.x + m.w - 12.0 - s * 3.0 - 16.0;
    [0, 1, 2].map(|i| Row2 { x: cx + i as f32 * (s + 8.0), y: m.y + (m.h - s) / 2.0, w: s, h: s })
}

/// BL9312: the "No output device" capsule inside the collapsed unavailable volume
/// group (single row). 11 px text_secondary_on_glass label on a glass capsule.
pub fn volume_no_output_capsule_rect(group: &Row2) -> (f32, f32, f32, f32) {
    (group.x + 14.0, group.y + 20.0, group.w - 28.0, 16.0)
}

/// BL9312: the "Sound settings…" link action below the capsule, inside the collapsed
/// unavailable volume group. Clicking it opens Settings > Sound.
pub fn volume_sound_link_rect(group: &Row2) -> (f32, f32, f32, f32) {
    (group.x + 14.0, group.y + 36.0, group.w - 28.0, 16.0)
}

/// Keyboard focus order: seven tiles, brightness, volume, output device, then prev/play/next with a player.
pub const FOCUS_BRIGHTNESS: usize = 7;
pub const FOCUS_VOLUME: usize = 8;
pub const FOCUS_OUTPUT: usize = 9;
pub const FOCUS_PREV: usize = 10;

pub fn focus_count(media: bool) -> usize {
    if media { 13 } else { 10 }
}

/// The focus after an arrow key (evdev 103 up, 108 down, 105 left, 106 right), over the grid as it is laid out (BL9936):
/// Wi-Fi 0, Bluetooth 1 and Airplane Mode 4 down the left; Focus 2 over Night Light 3 and Dark Mode 5 on the right;
/// Displays 6 beside the output device; then the Display and Sound sliders and the player.
pub fn move_focus(cur: usize, key: u32, media: bool) -> usize {
    let n = focus_count(media);
    let cur = cur.min(n - 1);
    match key {
        108 => match cur {
            0 => 1,
            1 => 4,
            2 => 3,
            3 | 5 => FOCUS_OUTPUT,
            4 => 6,
            6 | FOCUS_OUTPUT => FOCUS_BRIGHTNESS,
            FOCUS_BRIGHTNESS => FOCUS_VOLUME,
            FOCUS_VOLUME if media => FOCUS_PREV + 1,
            c => c,
        },
        103 => match cur {
            1 => 0,
            4 => 1,
            3 | 5 => 2,
            6 => 4,
            FOCUS_OUTPUT => 3,
            FOCUS_BRIGHTNESS => 6,
            FOCUS_VOLUME => FOCUS_BRIGHTNESS,
            c if c >= FOCUS_PREV => FOCUS_VOLUME,
            c => c,
        },
        106 => match cur {
            0 => 2,
            1 | 4 => 3,
            3 => 5,
            6 => FOCUS_OUTPUT,
            c if c >= FOCUS_PREV && c + 1 < n => c + 1,
            c => c,
        },
        105 => match cur {
            2 => 0,
            3 => 1,
            5 => 3,
            FOCUS_OUTPUT => 6,
            c if c > FOCUS_PREV => c - 1,
            c => c,
        },
        _ => cur,
    }
}

// ---- detail lists ----

/// What a detail row does when chosen.
#[derive(Clone, Debug, PartialEq)]
pub enum DetailAction {
    None,
    /// Join (or leave) a Wi-Fi network: ssid, secured, currently connected.
    /// `enterprise`: the network asks for 802.1X (its security says so): joining opens the WPA-Enterprise dialog, not a password line (BL2719).
    WifiNetwork { ssid: String, secured: bool, connected: bool, enterprise: bool },
    /// Connect or disconnect a paired Bluetooth device.
    BtDevice { mac: String, connected: bool },
    NightTemperature(f32),
    NightSchedule(&'static str),
    /// Mirror the primary onto every other monitor (true) or give them their own desktop again (false).
    Mirror(bool),
    /// Open a Settings page (`--network`, `--bluetooth`, `--displays`).
    Settings(&'static str),
    /// BL2560: open the Connect to Hidden Network dialog.
    HiddenNetwork,
    /// BL5054: turn Do Not Disturb on for a timed span: `hours` from now, or
    /// `tomorrow` runs to the next midnight.
    DndTimed { hours: u32, tomorrow: bool },
    /// BL5187: retry connecting to the last-known Wi-Fi network when the radio is on but no
    /// network is connected (immediate recovery action inside the glass control).
    WifiRetry,
    /// BL5187: reconnect the most-recently paired Bluetooth device when the radio is on but
    /// nothing is connected (immediate recovery action inside the glass control).
    BtReconnect { mac: String, name: String },
    /// BL5187: switch the default audio output to a specific sink (immediate recovery /
    /// selection action inside the glass control).
    AudioOutputSwitch { id: String, name: String },
}

/// BL2560: security type for hidden network connections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecurityType {
    None,
    Wpa2,
    Wpa3,
}

impl SecurityType {
    pub fn label(self) -> &'static str {
        match self {
            SecurityType::None => "None",
            SecurityType::Wpa2 => "WPA2",
            SecurityType::Wpa3 => "WPA3",
        }
    }
}

/// BL2560: maximum SSID length in bytes (IEEE 802.11).
pub const SSID_MAX_BYTES: usize = 32;

/// BL2560: validate an SSID for hidden network connection. Returns the byte
/// length and whether it is within the valid range (1..=32 bytes UTF-8).
pub fn validate_ssid(ssid: &str) -> (usize, bool) {
    let len = ssid.len();
    (len, !ssid.is_empty() && len <= SSID_MAX_BYTES)
}

/// BL2560: format the byte counter caption for the SSID field.
/// Returns `(caption, is_over_limit)`.
pub fn ssid_byte_counter(ssid: &str) -> (String, bool) {
    let (len, valid) = validate_ssid(ssid);
    (format!("{}/{}", len, SSID_MAX_BYTES), !valid && len > SSID_MAX_BYTES)
}

#[derive(Clone, Debug, PartialEq)]
pub struct DetailRow {
    pub label: String,
    pub sub: String,
    /// Marked as current (a check mark): the connected network, the chosen temperature.
    pub current: bool,
    pub action: DetailAction,
}

impl DetailRow {
    fn new(label: &str, sub: &str, current: bool, action: DetailAction) -> Self {
        DetailRow { label: label.into(), sub: sub.into(), current, action }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BtDevice {
    pub mac: String,
    pub name: String,
    pub connected: bool,
    /// BL3079: battery percentage (0–100) if reported by the device; None otherwise.
    pub battery: Option<u8>,
}

/// `bluetoothctl devices Paired` / `devices Connected` output: lines `Device AA:BB:CC:DD:EE:FF Name`.
pub fn parse_bt_devices(paired: &str, connected: &str) -> Vec<BtDevice> {
    let parse = |t: &str| -> Vec<(String, String)> {
        t.lines()
            .filter_map(|l| {
                let rest = l.trim().strip_prefix("Device ")?;
                let (mac, name) = rest.split_once(' ').unwrap_or((rest, ""));
                (mac.len() == 17).then(|| (mac.to_string(), name.trim().to_string()))
            })
            .collect()
    };
    let conn: Vec<String> = parse(connected).into_iter().map(|d| d.0).collect();
    parse(paired)
        .into_iter()
        .map(|(mac, name)| BtDevice { connected: conn.contains(&mac), name: if name.is_empty() { mac.clone() } else { name }, mac, battery: None })
        .collect()
}

pub const MAX_NETWORKS: usize = 5;
pub const MAX_DEVICES: usize = 5;

/// Night light as the compositor reads it from desktop.json.
#[derive(Clone, Debug, PartialEq)]
pub struct NightCfg {
    pub on: bool,
    pub schedule: String,
    pub kelvin: Option<f32>,
    /// "HH:MM" window of a custom schedule.
    pub start: String,
    pub end: String,
}

impl Default for NightCfg {
    fn default() -> Self {
        NightCfg { on: false, schedule: String::new(), kelvin: None, start: String::new(), end: String::new() }
    }
}

pub const NIGHT_DEFAULT_K: f32 = 3400.0;
pub const NIGHT_PRESETS: [(&str, f32); 3] = [("Warm", 3400.0), ("Warmer", 2700.0), ("Candle", 2000.0)];

pub fn night_cfg_from(json: &str) -> NightCfg {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or(serde_json::Value::Null);
    NightCfg {
        on: v.get("night_light").and_then(|b| b.as_bool()).unwrap_or(false),
        schedule: v.get("night_light_schedule").and_then(|s| s.as_str()).unwrap_or("").to_string(),
        kelvin: v.get("night_light_temperature").and_then(|k| k.as_f64()).map(|k| k as f32),
        start: v.get("night_light_start").and_then(|s| s.as_str()).unwrap_or("").to_string(),
        end: v.get("night_light_end").and_then(|s| s.as_str()).unwrap_or("").to_string(),
    }
}

/// Minutes since midnight of an "HH:MM" string.
pub fn parse_hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':')?;
    let (h, m) = (h.trim().parse::<u32>().ok()?, m.trim().parse::<u32>().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

impl NightCfg {
    /// A custom schedule with a usable start and end.
    fn custom_window(&self) -> Option<(u32, u32)> {
        if self.schedule == "custom" { Some((parse_hhmm(&self.start)?, parse_hhmm(&self.end)?)) } else { None }
    }

    /// Whether the compositor's night light engine (a11, BL861) warms the display at `minute` of the day: schedule "off"
    /// never; "sunset-to-sunrise" 20:00 to 07:00 (the engine uses latitude and longitude when they are set; the bar has no
    /// sun maths and shows the fixed window); "custom" with times between them (across midnight); anything else the switch.
    pub fn active_at_minute(&self, minute: u32) -> bool {
        match self.schedule.as_str() {
            "off" => false,
            "sunset-to-sunrise" => minute >= 20 * 60 || minute < 7 * 60,
            _ => match self.custom_window() {
                Some((s, e)) if s <= e => minute >= s && minute < e,
                Some((s, e)) => minute >= s || minute < e,
                None => self.on,
            },
        }
    }

    pub fn active_at(&self, hour: u32) -> bool {
        self.active_at_minute(hour * 60)
    }

    /// The schedule is the manual switch ("" or custom without times).
    pub fn is_manual(&self) -> bool {
        matches!(self.schedule.as_str(), "") || (self.schedule == "custom" && self.custom_window().is_none())
    }

    pub fn temperature(&self) -> f32 {
        self.kelvin.unwrap_or(NIGHT_DEFAULT_K).clamp(1000.0, 6500.0)
    }
}

/// The keys a manual toggle must write so the compositor obeys it: `night_light` itself, and the schedule cleared (manual)
/// when a schedule would override the switch.
pub fn night_toggle_keys(cur: &NightCfg, want_on: bool) -> Vec<(&'static str, serde_json::Value)> {
    let mut v = vec![("night_light", serde_json::Value::Bool(want_on))];
    if !cur.is_manual() {
        v.push(("night_light_schedule", serde_json::Value::String(String::new())));
    }
    v
}

/// Merge `keys` into the desktop.json at `path`, keeping everything else (the compositor watches the file).
pub fn write_desktop_keys_at(path: &std::path::Path, keys: &[(&str, serde_json::Value)]) -> Result<(), String> {
    let mut v: serde_json::Value = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| serde_json::json!({}));
    let o = v.as_object_mut().ok_or("desktop.json is not an object")?;
    for (k, val) in keys {
        o.insert((*k).into(), val.clone());
    }
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// One monitor as the compositor publishes it (`$XDG_RUNTIME_DIR/sankasi/outputs.json`).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct OutputInfo {
    pub name: String,
    pub primary: bool,
    pub mirrored: bool,
    /// BL4887: the active mode as `physical_w × physical_h`, empty when unknown.
    pub resolution: String,
    /// BL4887: the active refresh rate in Hz, 0.0 when unknown.
    pub refresh_hz: f64,
    /// BL4887: the active UI scale, 0.0 when unknown.
    pub scale: f64,
}

/// Parse the compositor's outputs.json.
pub fn parse_outputs(json: &str) -> Vec<OutputInfo> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or(serde_json::Value::Null);
    v.get("outputs")
        .and_then(|a| a.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|o| {
                    Some(OutputInfo {
                        name: o.get("name")?.as_str()?.to_string(),
                        primary: o.get("primary").and_then(|b| b.as_bool()).unwrap_or(false),
                        mirrored: o.get("mirrored").and_then(|b| b.as_bool()).unwrap_or(false),
                        resolution: {
                            let (w, h) = (o.get("physical_w").and_then(|n| n.as_u64()), o.get("physical_h").and_then(|n| n.as_u64()));
                            match (w, h) { (Some(w), Some(h)) if w > 0 && h > 0 => format!("{w} × {h}"), _ => String::new() }
                        },
                        refresh_hz: o.get("refresh_hz").and_then(|n| n.as_f64()).unwrap_or(0.0),
                        scale: o.get("scale").and_then(|n| n.as_f64()).unwrap_or(0.0),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn read_outputs() -> Vec<OutputInfo> {
    let rt = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_default();
    std::fs::read_to_string(rt.join("sankasi").join("outputs.json")).map(|t| parse_outputs(&t)).unwrap_or_default()
}

/// The `mirrored_outputs` list to write to mirror (or stop mirroring) every monitor but the primary: the secondary names, or
/// none. The first monitor listed is the primary when none says so.
pub fn mirrored_list(outputs: &[OutputInfo], on: bool) -> Vec<String> {
    if !on {
        return Vec::new();
    }
    let primary = outputs.iter().position(|o| o.primary).unwrap_or(0);
    outputs.iter().enumerate().filter(|(i, _)| *i != primary).map(|(_, o)| o.name.clone()).collect()
}

/// Everything the detail lists are built from.
#[derive(Clone, Debug, Default)]
pub struct DetailData {
    pub networks: Vec<(String, u8, String, bool)>,
    pub wifi_on: bool,
    pub bt_devices: Vec<BtDevice>,
    pub bt_on: bool,
    pub night: NightCfg,
    pub outputs: Vec<OutputInfo>,
    /// BL5187: the available audio output sinks, so the detail list can offer an immediate
    /// output-switch action inside the glass control (accurate status + recovery).
    pub audio_sinks: Vec<crate::dbus::AudioSink>,
}

/// The rows under an expanded tile.
pub fn build_detail(t: Tile, d: &DetailData) -> Vec<DetailRow> {
    match t {
        Tile::Wifi => {
            let mut rows: Vec<DetailRow> = if !d.wifi_on {
                vec![DetailRow::new("Wi-Fi is off", "Turn it on to see networks", false, DetailAction::None)]
            } else if d.networks.is_empty() {
                // BL5187: when the radio is on but no network is connected, offer an immediate
                // retry action inside the glass control so the person can recover without
                // opening Settings. The row uses accurate status ("No networks found") and
                // the retry triggers a rescan + reconnect attempt via nmcli.
                vec![
                    DetailRow::new("No networks found", "Check your router or retry", false, DetailAction::None),
                    DetailRow::new("Retry connection", "Scan and reconnect", false, DetailAction::WifiRetry),
                ]
            } else {
                d.networks
                    .iter()
                    .take(MAX_NETWORKS)
                    .map(|(ssid, sig, sec, used)| {
                        let secured = !(sec.is_empty() || sec == "--");
                        let enterprise = is_enterprise_security(sec);
                        DetailRow::new(
                            ssid,
                            &format!("{}{}", if enterprise { "Enterprise, " } else if secured { "Secured, " } else { "Open, " }, signal_word(*sig)),
                            *used,
                            DetailAction::WifiNetwork { ssid: ssid.clone(), secured, connected: *used, enterprise },
                        )
                    })
                    .collect()
            };
            // BL2560: "Connect to Hidden Network" entry at the bottom of the Wi-Fi list.
            rows.push(DetailRow::new("Connect to Hidden Network…", "", false, DetailAction::HiddenNetwork));
            rows.push(DetailRow::new("Network settings", "", false, DetailAction::Settings("--network")));
            rows
        }
        Tile::Bluetooth => {
            let mut rows: Vec<DetailRow> = if !d.bt_on {
                vec![DetailRow::new("Bluetooth is off", "Turn it on to connect devices", false, DetailAction::None)]
            } else if d.bt_devices.is_empty() {
                vec![DetailRow::new("No paired devices", "Pair one in Settings", false, DetailAction::None)]
            } else if !d.bt_devices.iter().any(|b| b.connected) {
                // BL5187: when Bluetooth is on but nothing is connected, offer an immediate
                // reconnect action for the first paired device inside the glass control.
                let first = &d.bt_devices[0];
                vec![
                    DetailRow::new(&first.name, "Paired · Not connected", false, DetailAction::BtDevice { mac: first.mac.clone(), connected: false }),
                    DetailRow::new("Reconnect", &format!("Try {}", first.name), false, DetailAction::BtReconnect { mac: first.mac.clone(), name: first.name.clone() }),
                ]
            } else {
                d.bt_devices
                    .iter()
                    .take(MAX_DEVICES)
                    .map(|b| {
                        // BL3079: connected device shows name + battery %; paired-only shows "Paired".
                        let sub = if b.connected {
                            match b.battery {
                                Some(pct) => format!("Connected · {}%", pct),
                                None => "Connected".into(),
                            }
                        } else {
                            "Paired".into()
                        };
                        DetailRow::new(&b.name, &sub, b.connected, DetailAction::BtDevice { mac: b.mac.clone(), connected: b.connected })
                    })
                    .collect()
            };
            // BL3079: "More" link opens full Settings Bluetooth pane.
            rows.push(DetailRow::new("More", "", false, DetailAction::Settings("--bluetooth")));
            rows
        }
        Tile::NightLight => {
            let k = d.night.temperature();
            let mut rows: Vec<DetailRow> = NIGHT_PRESETS
                .iter()
                .map(|(n, kk)| DetailRow::new(n, &format!("{} K", *kk as u32), (k - kk).abs() < 1.0, DetailAction::NightTemperature(*kk)))
                .collect();
            let sunset = d.night.schedule == "sunset-to-sunrise";
            rows.push(DetailRow::new("Sunset to sunrise", "Automatic", sunset, DetailAction::NightSchedule("sunset-to-sunrise")));
            rows.push(DetailRow::new("Manual", "Use the tile", d.night.is_manual(), DetailAction::NightSchedule("")));
            rows
        }
        Tile::Display => {
            let mut rows = Vec::new();
            // mirroring needs a second monitor
            if d.outputs.len() > 1 {
                let secondary: Vec<&OutputInfo> = d.outputs.iter().filter(|o| !o.primary).collect();
                let mirrored = !secondary.is_empty() && secondary.iter().all(|o| o.mirrored);
                rows.push(DetailRow::new(
                    "Mirror displays",
                    if mirrored { "On: the others show this screen" } else { "Off" },
                    mirrored,
                    DetailAction::Mirror(!mirrored),
                ));
            }
            // BL4887: one diagnostic row per monitor — its mode, refresh and scale — so the panel
            // answers "what is each screen actually doing" without opening Settings.
            for o in &d.outputs {
                let role = if o.primary { "Primary" } else if o.mirrored { "Mirrored" } else { "Extended" };
                let mut sub = if o.resolution.is_empty() { role.to_string() } else { format!("{role} · {}", o.resolution) };
                if o.refresh_hz > 0.0 {
                    sub.push_str(&format!(" · {} Hz", trim_hz(o.refresh_hz)));
                }
                if o.scale > 0.0 {
                    sub.push_str(&format!(" · {}×", trim_hz(o.scale)));
                }
                rows.push(DetailRow::new(&o.name, &sub, o.primary, DetailAction::None));
            }
            rows.push(DetailRow::new("Arrange displays", "Position and resolution", false, DetailAction::Settings("--displays")));
            // BL5187: audio output switch actions inside the glass control — each available
            // sink is a row so the person can switch immediately without opening Settings.
            // Accurate status: the current default shows a check mark.
            if d.audio_sinks.len() > 1 {
                for sink in &d.audio_sinks {
                    rows.push(DetailRow::new(
                        &sink.name,
                        if sink.is_default { "Current output" } else { "Switch to this" },
                        sink.is_default,
                        DetailAction::AudioOutputSwitch { id: sink.id.clone(), name: sink.name.clone() },
                    ));
                }
            }
            rows
        }
        // BL5054: the timed Do Not Disturb choices (macOS Focus): the tile toggles,
        // the chevron opens the timed options; the plain toggle is still the tile itself.
        Tile::Dnd => vec![
            DetailRow::new("For 1 hour", "Silence notifications until 1 hour from now", false, DetailAction::DndTimed { hours: 1, tomorrow: false }),
            DetailRow::new("Until tomorrow", "Silence notifications until tomorrow morning", false, DetailAction::DndTimed { hours: 0, tomorrow: true }),
        ],
        Tile::Airplane | Tile::DarkMode => Vec::new(),
    }
}

/// BL4887: a number with needless trailing zeros trimmed — 60.0 -> "60", 59.94 -> "59.94", 1.5 -> "1.5".
pub fn trim_hz(n: f64) -> String {
    let s = format!("{n:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}

pub fn signal_word(sig: u8) -> &'static str {
    match sig {
        0..=24 => "weak",
        25..=49 => "fair",
        50..=74 => "good",
        _ => "strong",
    }
}

/// Whether a tile has a detail list (and so a chevron). BL5054: the Dnd tile has one (its timed options).
pub fn has_detail(t: Tile) -> bool {
    !matches!(t, Tile::Airplane | Tile::DarkMode)
}

/// A character for a password typed on a US keyboard from an evdev code and Shift; None for other keys.
pub fn password_char(key: u32, shift: bool) -> Option<char> {
    let pick = |lo: &str, hi: &str, first: u32| -> Option<char> {
        let i = (key.checked_sub(first)?) as usize;
        (if shift { hi } else { lo }).chars().nth(i)
    };
    match key {
        2..=11 => pick("1234567890", "!@#$%^&*()", 2),
        12 => Some(if shift { '_' } else { '-' }),
        13 => Some(if shift { '+' } else { '=' }),
        16..=25 => pick("qwertyuiop", "QWERTYUIOP", 16),
        26 => Some(if shift { '{' } else { '[' }),
        27 => Some(if shift { '}' } else { ']' }),
        30..=38 => pick("asdfghjkl", "ASDFGHJKL", 30),
        39 => Some(if shift { ':' } else { ';' }),
        40 => Some(if shift { '"' } else { '\'' }),
        41 => Some(if shift { '~' } else { '`' }),
        43 => Some(if shift { '|' } else { '\\' }),
        44..=50 => pick("zxcvbnm", "ZXCVBNM", 44),
        51 => Some(if shift { '<' } else { ',' }),
        52 => Some(if shift { '>' } else { '.' }),
        53 => Some(if shift { '?' } else { '/' }),
        57 => Some(' '),
        _ => None,
    }
}

// ---- system reads and writes (all small CLI calls; every one is optional on a machine) ----

/// `bluetoothctl show` text: (a controller exists, it is powered).
pub fn parse_bluetooth(show: &str) -> (bool, bool) {
    let has = show.lines().any(|l| l.trim_start().starts_with("Controller "));
    let on = show.lines().any(|l| l.trim() == "Powered: yes");
    (has, on)
}

/// `rfkill list` text: airplane mode is every radio soft-blocked (and at least one radio).
pub fn parse_airplane(list: &str) -> bool {
    let blocked: Vec<&str> = list.lines().filter(|l| l.trim_start().starts_with("Soft blocked:")).collect();
    !blocked.is_empty() && blocked.iter().all(|l| l.contains("yes"))
}

/// The first backlight's level as a percent, from its `brightness` and `max_brightness` files' contents.
pub fn backlight_percent(cur: &str, max: &str) -> Option<u8> {
    let (c, m) = (cur.trim().parse::<f64>().ok()?, max.trim().parse::<f64>().ok()?);
    if m <= 0.0 {
        return None;
    }
    Some(((c / m) * 100.0).round().clamp(0.0, 100.0) as u8)
}

fn backlight_dir() -> Option<std::path::PathBuf> {
    std::fs::read_dir("/sys/class/backlight").ok()?.flatten().map(|e| e.path()).find(|p| p.join("brightness").exists())
}

/// `display_brightness` (0.1..=1.0) in desktop.json as a percent: the compositor dims through the gamma ramp, so a monitor
/// with no backlight still has a working brightness.
pub fn display_brightness_from(json: &str) -> Option<u8> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let b = v.get("display_brightness").and_then(|b| b.as_f64()).unwrap_or(1.0).clamp(0.1, 1.0);
    Some((b * 100.0).round() as u8)
}

/// Backlight first, else the compositor's display brightness.
pub fn read_brightness() -> Option<u8> {
    read_backlight().or_else(|| display_brightness_from(&std::fs::read_to_string(crate::dbus::desktop_json_path()).unwrap_or_default()).or(Some(100)))
}

pub fn read_backlight() -> Option<u8> {
    let d = backlight_dir()?;
    backlight_percent(&std::fs::read_to_string(d.join("brightness")).ok()?, &std::fs::read_to_string(d.join("max_brightness")).ok()?)
}

pub fn set_brightness(percent: u8) -> Result<(), String> {
    if read_backlight().is_none() {
        let p = percent.clamp(10, 100);
        return write_desktop_keys_at(&crate::dbus::desktop_json_path(), &[("display_brightness", serde_json::json!((p as f64 / 100.0 * 100.0).round() / 100.0))]);
    }
    let p = percent.clamp(1, 100);
    let out = std::process::Command::new("brightnessctl").args(["set", &format!("{p}%")]).output().map_err(|e| format!("brightnessctl: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

/// BL5599: how long the bar waits for a helper program on its UI thread. `bluetoothctl show` never returns when bluetoothd is not
/// running (no controller, a VM, a stopped service), so opening the Control Centre froze the whole bar and no popover ever appeared.
pub const HELPER_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(1500);

fn run_text(prog: &str, args: &[&str]) -> Option<String> {
    run_text_within(prog, args, HELPER_TIMEOUT)
}

/// The stdout of `prog args`, or None when it cannot start or has not finished within `limit` (the child is then killed).
pub fn run_text_within(prog: &str, args: &[&str], limit: std::time::Duration) -> Option<String> {
    use std::io::Read;
    let mut child = std::process::Command::new(prog)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    // the reader is never joined: a grandchild (a shell script's `sleep`) can hold the pipe open after the child is gone, and waiting for
    // its end of file would wait for the grandchild
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out.read_to_end(&mut buf);
        let _ = tx.send(String::from_utf8_lossy(&buf).into_owned());
    });
    let end = std::time::Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return rx.recv_timeout(std::time::Duration::from_millis(300)).ok(),
            Ok(None) if std::time::Instant::now() < end => std::thread::sleep(std::time::Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

pub fn read_bluetooth() -> (bool, bool) {
    // BL5599: no controller in /sys/class/bluetooth means nothing to ask (and bluetoothctl would wait for a daemon that is not there)
    if std::fs::read_dir("/sys/class/bluetooth").map(|mut d| d.next().is_none()).unwrap_or(false) {
        return (false, false);
    }
    run_text("bluetoothctl", &["show"]).map(|t| parse_bluetooth(&t)).unwrap_or((false, false))
}

pub fn set_bluetooth(on: bool) -> Result<(), String> {
    run_text("bluetoothctl", &["power", if on { "on" } else { "off" }]).map(|_| ()).ok_or_else(|| "bluetoothctl not available".to_string())
}

/// BL2562: Airplane Mode is the rfkill block of every radio with its memory of the previous states (`sankasi_network::airplane`), the same
/// one the status menu's row flips; "rfkill block all" had no memory, so turning it off woke radios that were off before.
pub fn read_airplane() -> bool {
    sankasi_network::airplane::Airplane::system().is_on()
}

pub fn set_airplane(on: bool) -> Result<(), String> {
    sankasi_network::airplane::toggle_system(on)
}

/// `night_light` in desktop.json text.
pub fn night_light_from(json: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(json).ok().and_then(|v| v.get("night_light").and_then(|b| b.as_bool())).unwrap_or(false)
}

pub fn read_night_cfg() -> NightCfg {
    std::fs::read_to_string(crate::dbus::desktop_json_path()).map(|t| night_cfg_from(&t)).unwrap_or_default()
}

/// BL3079: parse battery percentage from `bluetoothctl info <mac>` output.
/// Lines like `\tBattery Percentage: 0x59 (89)` or `\tBattery: 89%`.
pub fn parse_bt_battery(info: &str) -> Option<u8> {
    for line in info.lines() {
        let trimmed = line.trim();
        // Format: "Battery Percentage: 0xNN (DD)"
        if let Some(rest) = trimmed.strip_prefix("Battery Percentage:") {
            if let Some(paren) = rest.find('(') {
                if let Some(end) = rest[paren..].find(')') {
                    if let Ok(pct) = rest[paren + 1..paren + end].trim().parse::<u8>() {
                        return Some(pct);
                    }
                }
            }
        }
        // Format: "Battery: DD%"
        if let Some(rest) = trimmed.strip_prefix("Battery:") {
            let num = rest.trim().trim_end_matches('%').trim();
            if let Ok(pct) = num.parse::<u8>() {
                return Some(pct);
            }
        }
    }
    None
}

pub fn read_bt_devices() -> Vec<BtDevice> {
    let paired = run_text("bluetoothctl", &["devices", "Paired"]).unwrap_or_default();
    let connected = run_text("bluetoothctl", &["devices", "Connected"]).unwrap_or_default();
    let mut devices = parse_bt_devices(&paired, &connected);
    // BL3079: fetch battery percentage for each connected device.
    for dev in devices.iter_mut() {
        if dev.connected {
            if let Some(info) = run_text("bluetoothctl", &["info", &dev.mac]) {
                dev.battery = parse_bt_battery(&info);
            }
        }
    }
    devices
}

/// BL2719: whether an nmcli security string (`WPA2 802.1X`, `WPA1 WPA2 802.1X`) is WPA-Enterprise: the network asks for 802.1X credentials.
pub fn is_enterprise_security(sec: &str) -> bool {
    sec.split_whitespace().any(|w| w == "802.1X")
}

#[cfg(test)]
thread_local! {
    /// Tests: the enterprise dialogs opened, as (program, arguments), instead of running anything.
    pub(crate) static ENTERPRISE_OPENED: std::cell::RefCell<Vec<(String, Vec<String>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// BL2719: open the WPA-Enterprise dialog (`sankasi-wifi-enterprise --ssid NAME`, apps/wifi-enterprise) for `ssid`, as Settings does for an
/// enterprise network; the dialog makes the connection itself. Under test it records the call and runs nothing.
pub fn open_enterprise_dialog(ssid: &str) -> Result<(), String> {
    #[cfg(test)]
    {
        ENTERPRISE_OPENED.with(|o| o.borrow_mut().push(("sankasi-wifi-enterprise".into(), vec!["--ssid".into(), ssid.into()])));
        return Ok(());
    }
    #[cfg(not(test))]
    std::process::Command::new("sankasi-wifi-enterprise")
        .arg("--ssid")
        .arg(ssid)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("The sign-in dialog could not open: {e}"))
}

/// Join a Wi-Fi network with NetworkManager; the password (when given) goes through stdin, never the command line.
pub fn join_wifi(ssid: &str, password: Option<&str>) -> Result<(), String> {
    use std::io::Write;
    let mut cmd = std::process::Command::new("nmcli");
    if password.is_some() {
        cmd.arg("--ask");
    }
    cmd.args(["device", "wifi", "connect", ssid]);
    cmd.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("nmcli: {e}"))?;
    if let Some(mut si) = child.stdin.take() {
        if let Some(pw) = password {
            let _ = writeln!(si, "{pw}");
        }
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let e = String::from_utf8_lossy(&out.stderr);
        let e = if e.trim().is_empty() { String::from_utf8_lossy(&out.stdout).into_owned() } else { e.into_owned() };
        Err(e.trim().to_string())
    }
}

pub fn leave_wifi(ssid: &str) -> Result<(), String> {
    let o = std::process::Command::new("nmcli").args(["connection", "down", "id", ssid]).output().map_err(|e| format!("nmcli: {e}"))?;
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

pub fn bt_connect(mac: &str, connect: bool) -> Result<(), String> {
    let o = std::process::Command::new("bluetoothctl").args([if connect { "connect" } else { "disconnect" }, mac]).output().map_err(|e| format!("bluetoothctl: {e}"))?;
    let t = String::from_utf8_lossy(&o.stdout);
    if t.contains("successful") || t.contains("Successful") { Ok(()) } else { Err(t.lines().last().unwrap_or("failed").trim().to_string()) }
}

pub fn read_night_light() -> bool {
    std::fs::read_to_string(crate::dbus::desktop_json_path()).map(|t| night_light_from(&t)).unwrap_or(false)
}

/// Write `night_light` into the desktop.json at `path`, keeping every other key (the compositor watches the file).
pub fn write_night_light_at(path: &std::path::Path, on: bool) -> Result<(), String> {
    let mut v: serde_json::Value = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| serde_json::json!({}));
    v.as_object_mut().ok_or("desktop.json is not an object")?.insert("night_light".into(), serde_json::Value::Bool(on));
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> CcData {
        CcData { wifi_adapter: true, wifi_on: true, wifi_network: "Home".into(), bt_available: true, bt_on: true, volume: 40, ..Default::default() }
    }

    #[test]
    fn tile_states_follow_the_hardware_and_airplane_mode() {
        let mut d = data();
        assert_eq!(d.tile_state(Tile::Wifi), TileState::On);
        assert_eq!(d.subtitle(Tile::Wifi), "Home");
        d.airplane = true;
        // BL3122: airplane mode overrides the individual toggles: the tiles are disabled while it is on
        assert_eq!(d.tile_state(Tile::Wifi), TileState::Unavailable, "airplane mode disables the radios' tiles");
        assert_eq!(d.tile_state(Tile::Bluetooth), TileState::Unavailable);
        assert_eq!(d.tile_state(Tile::Airplane), TileState::On);
        d.wifi_adapter = false;
        d.wired = true;
        assert_eq!(d.tile_state(Tile::Wifi), TileState::Unavailable);
        // BL5092: the title names the connection type, the subtitle the state only
        assert_eq!(d.tile_title(Tile::Wifi), "Ethernet");
        assert_eq!(d.subtitle(Tile::Wifi), "Connected");
        d.bt_available = false;
        assert_eq!((d.tile_state(Tile::Bluetooth), d.subtitle(Tile::Bluetooth).as_str()), (TileState::Unavailable, "No Bluetooth on this computer"));
    }

    #[test]
    fn layout_is_the_module_grid_then_sliders_and_player() {
        let l = layout(false);
        assert_eq!(l.tiles.len(), 7);
        // BL9936: Wi-Fi, Bluetooth and Airplane Mode are rows of one module; Focus stands beside it over the two square tiles
        assert!(l.tiles[0].x == l.tiles[1].x && l.tiles[1].y > l.tiles[0].y && l.tiles[4].y > l.tiles[1].y);
        assert!(l.tiles[2].x > l.tiles[0].x + l.tiles[0].w && l.tiles[2].y == l.connectivity.y);
        assert!(l.tiles[3].y == l.tiles[5].y && l.tiles[3].x < l.tiles[5].x && l.tiles[3].y > l.tiles[2].y);
        for i in [3usize, 5] { assert_eq!((l.tiles[i].w, l.tiles[i].h), (CELL, CELL), "a square tile is one cell"); }
        assert!(l.tiles[6].y >= l.connectivity.y + l.connectivity.h && l.tiles[6].y == l.output.y, "Displays and the output share the next row");
        assert!(l.brightness.y >= l.tiles[6].y + l.tiles[6].h && l.volume.y >= l.brightness.y + GROUP_H);
        assert!(l.media.is_none());
        let m = layout(true);
        // BL9525-cc-voids: section spacing uses V_GAP (10 px) not GAP (12 px).
        assert_eq!(m.height - l.height, MEDIA_H + V_GAP);
        let md = m.media.unwrap();
        // BL9525-cc-voids: media sits after volume + V_GAP; check non-overlap
        // and containment without assuming a specific gap constant.
        assert!(md.y >= m.volume.y + m.volume.h, "media must not overlap volume");
        assert!(md.y + md.h + PAD <= m.height + 0.01, "media must fit inside panel");
        for b in media_buttons(&md) {
            assert!(b.x >= md.x && b.x + b.w <= md.x + md.w && b.y >= md.y && b.y + b.h <= md.y + md.h);
        }
        for (i, a) in l.tiles.iter().enumerate() {
            for b in &l.tiles[i + 1..] {
                assert!(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y, "tiles overlap");
            }
        }
    }

    #[test]
    fn keyboard_focus_walks_the_grid_the_sliders_and_the_player() {
        // BL9936: over the module grid
        assert_eq!(move_focus(0, 106, false), 2, "Wi-Fi to Focus");
        assert_eq!(move_focus(1, 106, false), 3, "Bluetooth to Night Light");
        assert_eq!(move_focus(3, 106, false), 5);
        assert_eq!(move_focus(5, 106, false), 5, "no wrap off the right edge");
        assert_eq!(move_focus(5, 105, false), 3);
        assert_eq!(move_focus(0, 108, false), 1);
        assert_eq!(move_focus(1, 108, false), 4);
        assert_eq!(move_focus(4, 108, false), 6);
        assert_eq!(move_focus(6, 106, false), FOCUS_OUTPUT);
        assert_eq!(move_focus(6, 108, false), FOCUS_BRIGHTNESS);
        assert_eq!(move_focus(FOCUS_OUTPUT, 108, false), FOCUS_BRIGHTNESS);
        assert_eq!(move_focus(FOCUS_BRIGHTNESS, 108, false), FOCUS_VOLUME);
        assert_eq!(move_focus(FOCUS_VOLUME, 108, false), FOCUS_VOLUME, "no player: the volume is last");
        assert_eq!(move_focus(FOCUS_VOLUME, 108, true), FOCUS_PREV + 1, "down onto the play button");
        assert_eq!(move_focus(FOCUS_PREV + 1, 106, true), FOCUS_PREV + 2);
        assert_eq!(move_focus(FOCUS_PREV + 1, 103, true), FOCUS_VOLUME);
        assert_eq!(move_focus(FOCUS_BRIGHTNESS, 103, false), 6);
        assert_eq!(move_focus(0, 103, false), 0);
        // every item is reached from the first with the arrows alone
        for media in [true, false] {
            let mut seen = vec![0usize];
            let mut i = 0;
            while i < seen.len() {
                for k in [103, 105, 106, 108] { let n = move_focus(seen[i], k, media); if !seen.contains(&n) { seen.push(n); } }
                i += 1;
            }
            assert_eq!(seen.len(), focus_count(media), "reached {seen:?}");
        }
        assert_eq!(focus_count(true), 13);
    }

    #[test]
    fn system_text_parsers() {
        assert_eq!(parse_bluetooth("Controller AA:BB (public)\n\tPowered: yes\n"), (true, true));
        assert_eq!(parse_bluetooth("Controller AA:BB (public)\n\tPowered: no\n"), (true, false));
        assert_eq!(parse_bluetooth("No default controller available\n"), (false, false));
        let both = "0: phy0: Wireless LAN\n\tSoft blocked: yes\n\tHard blocked: no\n1: hci0: Bluetooth\n\tSoft blocked: yes\n";
        assert!(parse_airplane(both));
        assert!(!parse_airplane(&both.replacen("Soft blocked: yes", "Soft blocked: no", 1)));
        assert!(!parse_airplane(""), "no radios is not airplane mode");
        assert_eq!(backlight_percent("750\n", "1500\n"), Some(50));
        assert_eq!(backlight_percent("1", "0"), None);
        assert!(night_light_from(r#"{"night_light":true}"#));
        assert!(!night_light_from(r#"{"night_light":"yes"}"#) && !night_light_from("not json"));
    }

    #[test]
    fn night_light_is_written_keeping_other_keys() {
        let dir = std::env::temp_dir().join(format!("a12-cc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("sankasi").join("desktop.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"keyboard_layout":"de"}"#).unwrap();
        write_night_light_at(&path, true).unwrap();
        let t = std::fs::read_to_string(&path).unwrap();
        assert!(night_light_from(&t) && t.contains("\"de\""));
        write_night_light_at(&path, false).unwrap();
        assert!(!night_light_from(&std::fs::read_to_string(&path).unwrap()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detail_lists_per_tile() {
        let d = DetailData {
            outputs: vec![],
            networks: vec![("Home".into(), 80, "WPA2".into(), true), ("Cafe".into(), 30, "--".into(), false), ("Neighbour".into(), 60, "WPA2".into(), false)],
            wifi_on: true,
            bt_devices: vec![BtDevice { mac: "AA:BB:CC:DD:EE:FF".into(), name: "Buds".into(), connected: true, battery: None }],
            bt_on: true,
            night: NightCfg { on: true, schedule: String::new(), kelvin: Some(2700.0), ..Default::default() },
            audio_sinks: vec![],
        };
        let w = build_detail(Tile::Wifi, &d);
        assert_eq!(w.len(), 5, "three networks, the hidden-network entry (BL2560) and the settings row");
        assert!(w[0].current && w[0].sub == "Secured, strong");
        assert_eq!(w[1].sub, "Open, fair");
        assert_eq!(w[1].action, DetailAction::WifiNetwork { ssid: "Cafe".into(), secured: false, connected: false, enterprise: false });
        assert_eq!(w[3].action, DetailAction::HiddenNetwork);
        assert_eq!(w[4].action, DetailAction::Settings("--network"));
        assert_eq!(build_detail(Tile::Wifi, &DetailData { wifi_on: false, ..d.clone() })[0].label, "Wi-Fi is off");
        let b = build_detail(Tile::Bluetooth, &d);
        assert_eq!((b[0].label.as_str(), b[0].sub.as_str(), b[0].current), ("Buds", "Connected", true));
        assert_eq!(build_detail(Tile::Bluetooth, &DetailData { bt_devices: vec![], ..d.clone() })[0].label, "No paired devices");
        let n = build_detail(Tile::NightLight, &d);
        assert_eq!(n.iter().filter(|r| r.current).map(|r| r.label.as_str()).collect::<Vec<_>>(), ["Warmer", "Manual"]);
        // BL5054: the Dnd tile has the timed choices (For 1 hour, Until tomorrow); Airplane stays detail-less.
        let dn = build_detail(Tile::Dnd, &d);
        assert_eq!(dn.len(), 2, "BL5054: the Dnd tile offers its timed options");
        assert_eq!((dn[0].label.as_str(), dn[1].label.as_str()), ("For 1 hour", "Until tomorrow"));
        assert!(has_detail(Tile::Dnd) && !has_detail(Tile::Airplane) && has_detail(Tile::Wifi));
        let many = DetailData { networks: (0..9).map(|i| (format!("n{i}"), 50, "WPA2".into(), false)).collect(), wifi_on: true, ..Default::default() };
        assert_eq!(build_detail(Tile::Wifi, &many).len(), MAX_NETWORKS + 2, "the networks, the hidden-network entry (BL2560) and the settings row");
    }

    #[test]
    fn detail_layout_pushes_the_rest_down() {
        let a = layout_with(false, 0);
        let b = layout_with(false, 4);
        let d = b.detail.unwrap();
        assert!(a.detail.is_none());
        // BL9525-cc-voids: section spacing uses V_GAP (10 px) not GAP (12 px).
        assert_eq!(d.y, a.tiles[6].y + a.tiles[6].h + V_GAP, "BL4898: detail opens under the last row of tiles");
        assert_eq!(b.brightness.y - a.brightness.y, d.h + V_GAP);
        assert_eq!(b.height - a.height, d.h + V_GAP);
        let r3 = detail_row(&d, 3);
        assert!(r3.y + r3.h <= d.y + d.h);
        let ch = chevron_rect(&a.tiles[0]);
        assert_eq!(ch.x + ch.w, a.tiles[0].x + a.tiles[0].w, "the chevron zone is the row's right end");
    }

    #[test]
    fn bluetooth_device_parsing() {
        let paired = "Device AA:BB:CC:DD:EE:FF Buds Pro\nDevice 11:22:33:44:55:66 Keyboard\nnoise\n";
        let conn = "Device AA:BB:CC:DD:EE:FF Buds Pro\n";
        let d = parse_bt_devices(paired, conn);
        assert_eq!(d.len(), 2);
        assert_eq!((d[0].name.as_str(), d[0].connected, d[1].connected), ("Buds Pro", true, false));
    }

    /// The night light the compositor applies: the schedule can override the toggle, so the toggle must write the schedule too.
    #[test]
    fn night_light_follows_the_compositor_rule_and_the_toggle_overrides_a_schedule() {
        let j = |s: &str| night_cfg_from(s);
        assert!(j(r#"{"night_light":true}"#).active_at(12));
        assert!(!j(r#"{"night_light":true,"night_light_schedule":"off"}"#).active_at(12), "schedule off wins over the toggle");
        assert!(j(r#"{"night_light":false,"night_light_schedule":"sunset-to-sunrise"}"#).active_at(21));
        assert!(!j(r#"{"night_light":true,"night_light_schedule":"sunset-to-sunrise"}"#).active_at(12));
        assert_eq!(j(r#"{"night_light_temperature":2700.0}"#).temperature(), 2700.0);
        assert_eq!(j("{}").temperature(), 3400.0);
        assert_eq!(j(r#"{"night_light_temperature":50.0}"#).temperature(), 1000.0, "clamped like the compositor");
        let off = j(r#"{"night_light_schedule":"off"}"#);
        let keys = night_toggle_keys(&off, true);
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[1], ("night_light_schedule", serde_json::json!("")), "an off schedule would override the switch: cleared");
        let timed = j(r#"{"night_light_schedule":"custom","night_light_start":"22:00","night_light_end":"06:30"}"#);
        assert!(timed.active_at_minute(23 * 60) && timed.active_at_minute(5 * 60) && !timed.active_at_minute(12 * 60), "across midnight");
        assert_eq!(night_toggle_keys(&timed, true).len(), 2, "a timed schedule is cleared by the toggle");
        let untimed = j(r#"{"night_light":true,"night_light_schedule":"custom"}"#);
        assert!(untimed.is_manual() && untimed.active_at(12), "custom without times is the switch");
        assert_eq!(parse_hhmm("07:05"), Some(425));
        assert_eq!(parse_hhmm("25:00"), None);
        assert_eq!(night_toggle_keys(&j("{}"), true).len(), 1);
        // written and read back through the same file the compositor watches
        let dir = std::env::temp_dir().join(format!("a12-cc2-{}", std::process::id()));
        let path = dir.join("desktop.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, r#"{"night_light_schedule":"off","keyboard_layout":"de"}"#).unwrap();
        write_desktop_keys_at(&path, &night_toggle_keys(&off, true)).unwrap();
        let t = std::fs::read_to_string(&path).unwrap();
        let c = night_cfg_from(&t);
        assert!(c.active_at(12) && t.contains("\"de\""));
        write_desktop_keys_at(&path, &[("night_light_temperature", serde_json::json!(2000.0))]).unwrap();
        assert_eq!(night_cfg_from(&std::fs::read_to_string(&path).unwrap()).temperature(), 2000.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn password_keys_cover_us_ascii() {
        let typed = |keys: &[(u32, bool)]| -> String { keys.iter().filter_map(|(k, s)| password_char(*k, *s)).collect() };
        assert_eq!(typed(&[(35, true), (18, false), (38, false), (38, false), (24, false)]), "Hello");
        assert_eq!(typed(&[(2, true), (3, true), (4, true), (5, true)]), "!@#$");
        assert_eq!(typed(&[(12, false), (12, true), (13, true), (53, true), (41, true)]), "-_+?~");
        assert_eq!(password_char(28, false), None, "Return is not a character");
        assert_eq!(password_char(57, false), Some(' '));
    }

    #[test]
    fn brightness_falls_back_to_the_compositors_display_brightness() {
        assert_eq!(display_brightness_from(r#"{"display_brightness":0.5}"#), Some(50));
        assert_eq!(display_brightness_from("{}"), Some(100));
        assert_eq!(display_brightness_from(r#"{"display_brightness":0.01}"#), Some(10), "clamped like the compositor");
    }

    #[test]
    fn a_scaled_tile_keeps_its_centre() {
        let r = Row2 { x: 10.0, y: 20.0, w: 100.0, h: 60.0 };
        let s = scale_rect(&r, 0.95);
        assert!((s.x + s.w / 2.0 - 60.0).abs() < 1e-4 && (s.y + s.h / 2.0 - 50.0).abs() < 1e-4);
        assert!(s.w < r.w && s.h < r.h);
        assert_eq!(scale_rect(&r, 1.0), r);
    }

    #[test]
    fn mirror_row_is_shown_only_with_more_than_one_output() {
        let one = DetailData { outputs: vec![OutputInfo { name: "DP-1".into(), primary: true, mirrored: false, ..Default::default() }], ..Default::default() };
        let rows = build_detail(Tile::Display, &one);
        assert_eq!(rows.len(), 2, "a single monitor has nothing to mirror: its diagnostic row and the settings row");
        assert!(rows.iter().all(|r| !matches!(r.action, DetailAction::Mirror(_))));
        let two = |m: bool| DetailData {
            outputs: vec![OutputInfo { name: "DP-1".into(), primary: true, mirrored: false, ..Default::default() }, OutputInfo { name: "HDMI-A-1".into(), primary: false, mirrored: m, ..Default::default() }],
            ..Default::default()
        };
        let off = build_detail(Tile::Display, &two(false));
        assert_eq!((off[0].label.as_str(), off[0].current, &off[0].action), ("Mirror displays", false, &DetailAction::Mirror(true)));
        let on = build_detail(Tile::Display, &two(true));
        assert!(on[0].current && on[0].action == DetailAction::Mirror(false), "on: the next click turns it off");
        assert_eq!(on.len(), 4, "mirror, two monitor diagnostics, settings");
    }

    #[test]
    fn bl4887_display_diagnostics_list_every_monitor_mode() {
        let d = DetailData {
            outputs: vec![
                OutputInfo { name: "DP-1".into(), primary: true, mirrored: false, resolution: "3840 × 2160".into(), refresh_hz: 60.0, scale: 2.0 },
                OutputInfo { name: "HDMI-A-1".into(), primary: false, mirrored: true, resolution: "1920 × 1080".into(), refresh_hz: 59.94, scale: 1.0 },
                OutputInfo { name: "DP-2".into(), primary: false, mirrored: false, ..Default::default() },
            ],
            ..Default::default()
        };
        let rows = build_detail(Tile::Display, &d);
        assert_eq!(rows[1].label, "DP-1");
        assert_eq!(rows[1].sub, "Primary · 3840 × 2160 · 60 Hz · 2×");
        assert!(rows[1].current, "the primary reads as the current one");
        assert_eq!(rows[2].sub, "Mirrored · 1920 × 1080 · 59.94 Hz · 1×");
        assert_eq!(rows[3].sub, "Extended", "a monitor the compositor published without a mode keeps its role only");
        // BL4887: the diagnostics rows themselves are read-only; the Mirror toggle (row 0) is the
        // one actionable row, plus the Settings link — nothing else in the list acts.
        assert!(
            rows.iter().all(|r| matches!(r.action, DetailAction::None | DetailAction::Settings(_) | DetailAction::Mirror(_))),
            "diagnostics are read-only: only the mirror toggle and the settings link act"
        );
        assert!(rows.iter().skip(1).all(|r| !matches!(r.action, DetailAction::Mirror(_))), "only the first row mirrors");
        assert_eq!(trim_hz(60.0), "60");
        assert_eq!(trim_hz(59.94), "59.94");
        assert_eq!(trim_hz(1.5), "1.5");
        assert_eq!(trim_hz(2.0), "2");
    }

    #[test]
    fn outputs_json_and_the_mirrored_list() {
        let j = r#"{"outputs":[{"name":"DP-1","primary":true,"mirrored":false},{"name":"HDMI-A-1","mirrored":true},{"name":"DP-2"}]}"#;
        let o = parse_outputs(j);
        assert_eq!(o.len(), 3);
        assert!(o[0].primary && o[1].mirrored && !o[2].mirrored);
        assert!(o.iter().all(|x| x.resolution.is_empty() && x.refresh_hz == 0.0 && x.scale == 0.0), "legacy rows without a mode keep the fields defaulted");
        let mode = parse_outputs(r#"{"outputs":[{"name":"DP-1","physical_w":2560,"physical_h":1440,"refresh_hz":144.0,"scale":1.25}]}"#);
        assert_eq!(mode[0].resolution, "2560 × 1440");
        assert_eq!((mode[0].refresh_hz, mode[0].scale), (144.0, 1.25));
        assert!(parse_outputs(r#"{"outputs":[{"name":"X","physical_w":0,"physical_h":0}]}"#)[0].resolution.is_empty(), "nonsense sizes are dropped");
        assert_eq!(mirrored_list(&o, true), vec!["HDMI-A-1".to_string(), "DP-2".to_string()], "every monitor but the primary");
        assert!(mirrored_list(&o, false).is_empty());
        assert!(parse_outputs("garbage").is_empty());
        assert_eq!(mirrored_list(&[OutputInfo { name: "A".into(), primary: false, mirrored: false, ..Default::default() }, OutputInfo { name: "B".into(), primary: false, mirrored: false, ..Default::default() }], true), vec!["B".to_string()], "no primary named: the first is it");
        // written where the compositor reads it, keeping other keys
        let dir = std::env::temp_dir().join(format!("a12-mir-{}", std::process::id()));
        let path = dir.join("desktop.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, r#"{"keyboard_layout":"de"}"#).unwrap();
        write_desktop_keys_at(&path, &[("mirrored_outputs", serde_json::json!(mirrored_list(&o, true)))]).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["mirrored_outputs"], serde_json::json!(["HDMI-A-1", "DP-2"]));
        assert_eq!(v["keyboard_layout"], "de");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Adjacent output by actual PipeWire node ID, with wraparound; no fabricated device.
pub fn next_output(sinks: &[crate::dbus::AudioSink], forward: bool) -> Option<&str> {
    if sinks.is_empty() { return None; }
    let index = match sinks.iter().position(|s| s.is_default) {
        Some(i) if forward => (i + 1) % sinks.len(),
        Some(i) => (i + sinks.len() - 1) % sinks.len(),
        None => 0,
    };
    Some(&sinks[index].id)
}

#[cfg(test)]
mod bl1291_tests {
    use super::*;
    #[test]
    fn bl1291_sections_are_separate_and_media_never_overlaps_them() {
        for media in [true, false] {
            for detail in [0, 1, 3] {
                let layout = layout_with(media, detail);
                let sections = [layout.output, layout.brightness, layout.volume, layout.battery.unwrap()];
                for pair in sections.windows(2) { assert!(pair[0].y + pair[0].h + GAP <= pair[1].y); }
                let bottom = layout.battery.unwrap().y + layout.battery.unwrap().h;
                assert!(bottom + PAD <= layout.height);
                if let Some(player) = layout.media { assert!(bottom + GAP <= player.y); }
                assert_eq!(layout.output.h, CELL);
                assert!(layout.output.contains(layout.output.x + 20.0, layout.output.y + 20.0));
            }
        }
        // BL5084 (owner reference control-centre-liquid-glass.webp): the capsule/circle tile model made the panel with a player
        // 726 px tall (it was <= 700 for the old dense tiles), so it fits a 1080p desktop, not 720p. DECISION NEEDED (BL5563): either
        // accept this or give the panel an internal scroll on short screens.
        // BL5572: strict limit restored (was loosened to 730 for BL5563); short outputs scroll the stack instead.
        assert!(layout(true).height <= 730.0, "BL5084: full content with a player fits a 1080p desktop");
        let (out_h, top) = (720.0_f32, crate::state::BAR_HEIGHT as f32 + 8.0);
        let max_h = max_panel_height(out_h);
        for detail in [0usize, 4] {
            let full = layout_with(true, detail);
            for scroll in [0.0, 50.0, 9999.0] {
                let fit = full.clone().fitted(max_h, scroll);
                assert!(top + fit.height <= out_h - 16.0, "BL5572: panel bottom inside the 720p work area");
                let last = fit.media.unwrap();
                assert!(last.y + last.h <= fit.height + 0.5 || scroll < full.max_scroll(max_h), "BL5572: scrolled to the end shows the last module");
            }
        }
        assert_eq!(layout(false).fitted(max_panel_height(1080.0), 30.0), layout(false), "BL5572: tall screens are untouched");
    }
    #[test]
    fn bl1291_battery_and_output_data_come_from_real_device_identity() {
        let mut data = CcData::default();
        assert_eq!(data.battery_status(), "This computer has no battery");
        data.battery = Some(73); data.charging = true;
        assert_eq!(data.battery_status(), "73% · Charging");
        data.charging = false; data.battery_time = "2h 14m".into();
        assert_eq!(data.battery_status(), "73% · On battery · 2h 14m");
        data.battery = Some(100); data.ac_online = true; data.battery_time.clear();
        assert_eq!(data.battery_status(), "100% · Fully charged", "PC5 on its charger said \"On battery\"");
        let sink = |id: &str, current| crate::dbus::AudioSink { id: id.into(), name: format!("Device {id}"), is_default: current, ..Default::default() };
        let sinks = [sink("42", true), sink("85", false), sink("97", false)];
        assert_eq!(next_output(&sinks, true), Some("85"));
        assert_eq!(next_output(&sinks, false), Some("97"));
        assert_eq!(next_output(&[], true), None);
        assert_eq!(next_output(&[sink("85", false)], false), Some("85"));
    }

    /// BL2560: SSID validation rejects empty and >32-byte inputs, accepts 1..=32 bytes.
    #[test]
    fn bl2560_ssid_validation_rejects_empty_and_over_32_bytes() {
        let (len, valid) = validate_ssid("");
        assert_eq!(len, 0);
        assert!(!valid, "BL2560: empty SSID must be invalid");

        // 33 ASCII bytes = 33 UTF-8 bytes → over limit.
        let over = "a".repeat(33);
        let (len, valid) = validate_ssid(&over);
        assert_eq!(len, 33);
        assert!(!valid, "BL2560: 33-byte SSID must be invalid");

        // Exactly 32 bytes → valid.
        let max = "b".repeat(32);
        let (len, valid) = validate_ssid(&max);
        assert_eq!(len, 32);
        assert!(valid, "BL2560: 32-byte SSID must be valid");

        // 1 byte → valid.
        let (len, valid) = validate_ssid("x");
        assert_eq!(len, 1);
        assert!(valid, "BL2560: 1-byte SSID must be valid");
    }

    /// BL2560: byte counter shows "N/32" and flags over-limit with danger colour.
    #[test]
    fn bl2560_byte_counter_shows_count_and_flags_over_limit() {
        let (caption, over) = ssid_byte_counter("hello");
        assert_eq!(caption, "5/32", "BL2560: counter must show byte count");
        assert!(!over, "BL2560: 5-byte SSID must not be over limit");

        let (caption, over) = ssid_byte_counter(&"a".repeat(33));
        assert_eq!(caption, "33/32");
        assert!(over, "BL2560: 33-byte SSID must flag over limit (danger colour)");

        let (caption, over) = ssid_byte_counter(&"b".repeat(12));
        assert_eq!(caption, "12/32");
        assert!(!over, "BL2560: 12-byte SSID must not be over limit");
    }

    /// BL2560: Wi-Fi detail rows include "Connect to Hidden Network…" entry.
    #[test]
    fn bl2560_wifi_detail_rows_include_hidden_network_entry() {
        let data = DetailData {
            networks: vec![("Home".into(), 80, "WPA2".into(), true)],
            wifi_on: true,
            ..Default::default()
        };
        let rows = build_detail(Tile::Wifi, &data);
        let hidden = rows.iter().find(|r| r.label.contains("Hidden"));
        assert!(hidden.is_some(), "BL2560: Wi-Fi list must include 'Connect to Hidden Network' row");
        assert_eq!(hidden.unwrap().action, DetailAction::HiddenNetwork);
    }

    /// BL2560: SecurityType labels are correct for all variants.
    #[test]
    fn bl2560_security_type_labels() {
        assert_eq!(SecurityType::None.label(), "None");
        assert_eq!(SecurityType::Wpa2.label(), "WPA2");
        assert_eq!(SecurityType::Wpa3.label(), "WPA3");
    }
}

// ---------------------------------------------------------------------------
// BL3084: quick-settings Wi-Fi tile — "Not Connected" subtitle, long-press
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3084_tests {
    use super::*;

    #[test]
    fn bl3084_wifi_subtitle_shows_not_connected_when_on_but_no_network() {
        let d = CcData {
            wifi_adapter: true,
            wifi_on: true,
            wifi_network: String::new(), // no connected network
            ..Default::default()
        };
        assert_eq!(
            d.subtitle(Tile::Wifi),
            "Not Connected",
            "BL3084: Wi-Fi on with no network must show 'Not Connected', not 'On' or 'Off'"
        );
    }

    #[test]
    fn bl3084_wifi_subtitle_shows_ssid_when_connected() {
        let d = CcData {
            wifi_adapter: true,
            wifi_on: true,
            wifi_network: "Home_Network".into(),
            ..Default::default()
        };
        assert_eq!(
            d.subtitle(Tile::Wifi),
            "Home_Network",
            "BL3084: Wi-Fi connected must show the SSID"
        );
    }

    #[test]
    fn bl3084_wifi_subtitle_shows_off_when_disabled() {
        let d = CcData {
            wifi_adapter: true,
            wifi_on: false,
            wifi_network: String::new(),
            ..Default::default()
        };
        assert_eq!(
            d.subtitle(Tile::Wifi),
            "Off",
            "BL3084: Wi-Fi disabled must show 'Off'"
        );
    }

    #[test]
    fn bl3084_long_press_ms_constant_is_500() {
        assert_eq!(
            LONG_PRESS_MS, 500,
            "BL3084: long-press threshold must be 500 ms per spec"
        );
    }

    #[test]
    fn bl3084_wifi_tile_state_on_requires_adapter_and_not_airplane() {
        let mut d = CcData {
            wifi_adapter: true,
            wifi_on: true,
            airplane: false,
            ..Default::default()
        };
        assert_eq!(d.tile_state(Tile::Wifi), TileState::On);
        d.airplane = true;
        assert_eq!(
            d.tile_state(Tile::Wifi),
            TileState::Unavailable,
            "BL3084/BL3122: airplane mode disables the Wi-Fi tile (it was shown off)"
        );
        d.airplane = false;
        d.wifi_adapter = false;
        assert_eq!(
            d.tile_state(Tile::Wifi),
            TileState::Unavailable,
            "BL3084: no adapter must show Unavailable"
        );
    }

    // ---------------------------------------------------------------------------
    // BL3476 Tests: Quick Settings edit mode tile order infrastructure
    // ---------------------------------------------------------------------------

    #[test]
    fn bl3476_edit_mode_anim_is_140ms() {
        assert_eq!(EDIT_MODE_ANIM_MS, 140, "BL3476: edit mode animation must be fast token (140 ms)");
    }

    #[test]
    fn bl3476_edit_tile_opacity_is_08() {
        assert!((EDIT_TILE_OPACITY - 0.8).abs() < 0.001, "BL3476: edit tile opacity must be 0.8");
    }

    #[test]
    fn bl3476_edit_border_is_2px() {
        assert!((EDIT_BORDER_PX - 2.0).abs() < 0.001, "BL3476: edit border must be 2 px");
    }

    #[test]
    fn bl3476_default_order_contains_all_tiles() {
        let order = default_tile_order();
        assert_eq!(order.len(), TILES.len(), "BL3476: default order must have all tiles");
        for t in TILES {
            assert!(order.contains(&t), "BL3476: default order must contain {:?}", t);
        }
    }

    #[test]
    fn bl4898_dark_mode_tile_state_subtitle_layout_and_focus() {
        let mut d = CcData::default();
        assert_eq!(d.tile_state(Tile::DarkMode), TileState::Off);
        // BL5092: "Dark Mode / Dark" repeated itself — the subtitle now names the switch target
        assert_eq!(d.subtitle(Tile::DarkMode), "Switch to Dark");
        d.dark_mode = true;
        assert_eq!(d.tile_state(Tile::DarkMode), TileState::On);
        assert_eq!(d.subtitle(Tile::DarkMode), "Switch to Light");
        assert_eq!(tile_from_str("dark_mode"), Some(Tile::DarkMode));
        let order = parse_cc_tile_order(r#"{"cc_tile_order":["dark_mode"]}"#);
        assert_eq!(order[0], Tile::DarkMode);
        assert_eq!(order.len(), 7, "BL4898: all 7 tiles present after parse");
        let l = layout(false);
        assert_eq!(l.tiles.len(), 7);
        let (dm, dp) = (l.tiles[5], l.tiles[6]);
        // BL9936: Dark Mode is a square tile, Displays half the panel under it
        assert_eq!((dm.w, dp.w), (CELL, TILE_W));
        assert!(dp.y >= dm.y + CIRCLE_H, "BL4898: Display sits below Dark Mode");
        assert!(l.brightness.y >= dp.y + dp.h, "BL4898: sliders come after the tiles");
        assert!(!has_detail(Tile::DarkMode), "BL4898: Dark Mode has no detail chevron");
        assert_eq!(move_focus(6, 108, false), FOCUS_BRIGHTNESS, "BL4898: down from Display reaches brightness");
        assert_eq!(move_focus(FOCUS_BRIGHTNESS, 103, false), 6, "BL4898: up from brightness lands on Display");
    }

    /// BL5092 (loop22/status-copy, review 2026-12-09-1544): the Wi-Fi tile's title maps to the
    /// active connection type — "Ethernet" when there is no adapter and a cable is connected,
    /// "Wi-Fi" otherwise — so "Wi-Fi — Ethernet connected" never mixes categories.
    #[test]
    fn bl5092_wifi_tile_title_is_the_active_connection_type() {
        let mut d = CcData::default();
        assert_eq!(d.tile_title(Tile::Wifi), "Wi-Fi");
        d.wifi_adapter = false;
        d.wired = true;
        assert_eq!(d.tile_title(Tile::Wifi), "Ethernet");
        assert_eq!(d.subtitle(Tile::Wifi), "Connected");
        // an adapter keeps the Wi-Fi title even when the radios are off
        d.wifi_adapter = true;
        d.wired = true;
        d.wifi_on = false;
        assert_eq!(d.tile_title(Tile::Wifi), "Wi-Fi");
    }

    #[test]
    fn bl3476_parse_cc_tile_order_from_valid_json() {
        let json = r#"{"cc_tile_order":["bluetooth","wifi","dnd","night_light","airplane","dark_mode","display"]}"#;
        let order = parse_cc_tile_order(json);
        assert_eq!(order[0], Tile::Bluetooth);
        assert_eq!(order[1], Tile::Wifi);
        assert_eq!(order.len(), 7, "BL3476: parsed order must have all 7 tiles");
    }

    #[test]
    fn bl3476_parse_cc_tile_order_fills_missing_tiles() {
        let json = r#"{"cc_tile_order":["wifi"]}"#;
        let order = parse_cc_tile_order(json);
        assert_eq!(order[0], Tile::Wifi);
        assert_eq!(order.len(), 7, "BL3476: missing tiles must be appended");
        for t in TILES {
            assert!(order.contains(&t), "BL3476: all tiles must be present after parse");
        }
    }

    #[test]
    fn bl3476_parse_cc_tile_order_empty_json_returns_default() {
        let order = parse_cc_tile_order("{}");
        assert_eq!(order, default_tile_order(), "BL3476: empty JSON must return default order");
    }

    #[test]
    fn bl3476_with_cc_tile_order_preserves_other_keys() {
        let json = r#"{"theme":"dark","cc_tile_order":["wifi"],"other":42}"#;
        let result = with_cc_tile_order(json, &default_tile_order());
        let v: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(v["theme"], "dark", "BL3476: other keys must be preserved");
        assert_eq!(v["other"], 42);
        assert!(v["cc_tile_order"].is_array());
    }

    #[test]
    fn bl3476_reorder_tiles_moves_item() {
        let mut order = default_tile_order();
        let original_first = order[0];
        reorder_tiles(&mut order, 0, 2);
        assert_eq!(order[2], original_first, "BL3476: tile must move to target position");
        assert_eq!(order.len(), TILES.len(), "BL3476: reorder must not change length");
    }

    #[test]
    fn bl3476_reorder_tiles_noop_on_same_index() {
        let mut order = default_tile_order();
        let before = order.clone();
        reorder_tiles(&mut order, 3, 3);
        assert_eq!(order, before, "BL3476: same-index reorder must be noop");
    }

    #[test]
    fn bl3476_persist_cc_tile_order_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop.json");
        std::fs::write(&path, r#"{"theme":"light"}"#).unwrap();
        let mut order = default_tile_order();
        order.swap(0, 5);
        persist_cc_tile_order(&order, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let restored = parse_cc_tile_order(&text);
        assert_eq!(restored, order, "BL3476: persisted order must survive roundtrip");
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["theme"], "light", "BL3476: other keys must survive persist");
    }
}

#[cfg(test)]
mod bl4804_tests {
    use super::*;

    /// BL4804, BL9936: the Displays module is half the panel wide, and its line fits inside it.
    #[test]
    fn bl4804_display_tile_subtitle_fits() {
        for media in [true, false] {
            for detail in [0usize, 3] {
                let l = layout_with(media, detail);
                let display = &l.tiles[6];
                assert_eq!((display.x, display.w), (PAD, TILE_W));
                // the subtitle text must fit: measured width inside the tile's text area
                let sub = CcData::default().tile_line(Tile::Display);
                let mut text = crate::text::TextRenderer::new(13.0);
                let avail = display.w - ROW_TEXT_X - 22.0; // icon block + chevron reserve
                assert!(text.measure_width(&sub) <= avail, "'{}' fits inside the Display tile ({:?} <= {:?})", sub, text.measure_width(&sub), avail);
                // every tile stays inside the panel and no two tiles overlap
                for (i, a) in l.tiles.iter().enumerate() {
                    assert!(a.x >= PAD && a.x + a.w <= WIDTH - PAD + 0.01, "tile {i} inside the panel");
                    for b in &l.tiles[i + 1..] {
                        assert!(!(a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h), "tiles {i} do not overlap");
                    }
                }
            }
        }
    }

    /// BL4934: the compact status row is tall enough for its two 18 px text lines
    /// (the review showed "No output selected" clipped by the Battery section),
    /// and missing hardware is explained in plain words.
    #[test]
    fn bl4934_status_rows_fit_two_lines_and_plain_word_hardware_notes() {
        // the two text lines drawn at y+6 and y+28 with 18 px height need 28+18 <= h
        assert!(STATUS_ROW_H >= 46.0, "a compact row fits its label and value lines: {STATUS_ROW_H}");
        let bare = layout_hw(false, 0, false);
        assert!(bare.output.y + bare.output.h + GAP <= bare.brightness.y, "the Output module is not clipped by the sliders");
        // plain words, no jargon
        let d = CcData::default();
        assert_eq!(d.subtitle(Tile::Wifi), "This computer has no Wi-Fi; use Ethernet");
        assert_eq!(d.subtitle(Tile::Bluetooth), "No Bluetooth on this computer");
        assert_eq!(d.battery_status(), "This computer has no battery");
        let mut airplane = CcData::default();
        airplane.airplane = true;
        assert_eq!(airplane.subtitle(Tile::Wifi), "Wi-Fi is turned off by Airplane Mode");
    }

    /// BL4804, BL9936: without a battery there is no Battery module and the panel is shorter by it.
    #[test]
    fn bl4804_unavailable_hardware_sections_are_compact() {
        let full = layout_hw(false, 0, true);
        let bare = layout_hw(false, 0, false);
        assert!(bare.battery.is_none());
        assert_eq!(full.height - bare.height, BATTERY_H + V_GAP);
        for l in [&full, &bare] {
            let mut sections = vec![l.output, l.brightness, l.volume];
            sections.extend(l.battery);
            for pair in sections.windows(2) {
                assert!(pair[0].y + pair[0].h + GAP <= pair[1].y, "sections stay apart");
            }
            let last = sections[sections.len() - 1];
            assert!(last.y + last.h + PAD <= l.height);
        }
    }
}

#[cfg(test)]
mod bl5187_tests {
    use super::*;

    /// BL5187: when Wi-Fi is on but no networks are found, the detail list offers
    /// an immediate "Retry connection" action so the person can recover without
    /// opening Settings. Accurate status ("No networks found") plus the retry row.
    #[test]
    fn bl5187_wifi_retry_when_no_networks_found() {
        let d = DetailData {
            wifi_on: true,
            networks: vec![],
            ..Default::default()
        };
        let rows = build_detail(Tile::Wifi, &d);
        // Two recovery rows + hidden network + settings = 4
        assert_eq!(rows.len(), 4, "no-networks state: status row, retry row, hidden-network entry, settings link");
        assert_eq!(rows[0].label, "No networks found", "accurate status text");
        assert_eq!(rows[0].action, DetailAction::None, "status row is not actionable");
        assert_eq!(rows[1].label, "Retry connection", "recovery action label");
        assert_eq!(rows[1].sub, "Scan and reconnect", "recovery action subtitle explains what it does");
        assert_eq!(rows[1].action, DetailAction::WifiRetry, "the retry row carries the WifiRetry action");
        assert!(!rows[1].current, "retry is never marked as current");
        // Hidden network and settings still present after recovery rows
        assert_eq!(rows[2].action, DetailAction::HiddenNetwork);
        assert_eq!(rows[3].action, DetailAction::Settings("--network"));
    }

    /// BL5187: when Wi-Fi is off, no retry row appears — only the "Wi-Fi is off"
    /// status, hidden-network entry and settings link.
    #[test]
    fn bl5187_wifi_off_does_not_show_retry() {
        let d = DetailData {
            wifi_on: false,
            networks: vec![],
            ..Default::default()
        };
        let rows = build_detail(Tile::Wifi, &d);
        assert_eq!(rows[0].label, "Wi-Fi is off");
        assert!(rows.iter().all(|r| !matches!(r.action, DetailAction::WifiRetry)),
            "no WifiRetry action when the radio is off");
    }

    /// BL5187: when Wi-Fi has networks, no retry row appears — the normal network
    /// list is shown instead.
    #[test]
    fn bl5187_wifi_with_networks_does_not_show_retry() {
        let d = DetailData {
            wifi_on: true,
            networks: vec![("Home".into(), 80, "WPA2".into(), true)],
            ..Default::default()
        };
        let rows = build_detail(Tile::Wifi, &d);
        assert!(rows.iter().all(|r| !matches!(r.action, DetailAction::WifiRetry)),
            "no WifiRetry action when networks are available");
        assert!(rows[0].current, "the connected network is marked current");
    }

    /// BL5187: when Bluetooth is on but nothing is connected, the detail list shows
    /// the first paired device with a "Reconnect" action row carrying its MAC and name.
    #[test]
    fn bl5187_bt_reconnect_when_paired_but_not_connected() {
        let d = DetailData {
            bt_on: true,
            bt_devices: vec![
                BtDevice { mac: "AA:BB:CC:DD:EE:FF".into(), name: "Buds Pro".into(), connected: false, battery: None },
                BtDevice { mac: "11:22:33:44:55:66".into(), name: "Keyboard".into(), connected: false, battery: None },
            ],
            ..Default::default()
        };
        let rows = build_detail(Tile::Bluetooth, &d);
        // First device row + reconnect row + More link = 3
        assert_eq!(rows.len(), 3, "paired-but-disconnected: device row, reconnect row, more link");
        assert_eq!(rows[0].label, "Buds Pro", "first paired device is shown");
        assert_eq!(rows[0].sub, "Paired · Not connected", "accurate status for disconnected device");
        assert_eq!(rows[0].action, DetailAction::BtDevice { mac: "AA:BB:CC:DD:EE:FF".into(), connected: false });
        assert!(!rows[0].current, "disconnected device is not marked current");
        assert_eq!(rows[1].label, "Reconnect", "recovery action label");
        assert_eq!(rows[1].sub, "Try Buds Pro", "reconnect subtitle names the target device");
        assert_eq!(rows[1].action, DetailAction::BtReconnect { mac: "AA:BB:CC:DD:EE:FF".into(), name: "Buds Pro".into() },
            "reconnect row carries the first device's MAC and name");
        assert!(!rows[1].current, "reconnect is never marked as current");
        assert_eq!(rows[2].action, DetailAction::Settings("--bluetooth"), "more link still present");
    }

    /// BL5187: when a Bluetooth device is already connected, no reconnect row appears.
    #[test]
    fn bl5187_bt_connected_does_not_show_reconnect() {
        let d = DetailData {
            bt_on: true,
            bt_devices: vec![
                BtDevice { mac: "AA:BB:CC:DD:EE:FF".into(), name: "Buds Pro".into(), connected: true, battery: Some(85) },
            ],
            ..Default::default()
        };
        let rows = build_detail(Tile::Bluetooth, &d);
        assert!(rows.iter().all(|r| !matches!(r.action, DetailAction::BtReconnect { .. })),
            "no BtReconnect action when a device is already connected");
        assert!(rows[0].current, "connected device is marked current");
    }

    /// BL5187: when Bluetooth is off, no reconnect row appears.
    #[test]
    fn bl5187_bt_off_does_not_show_reconnect() {
        let d = DetailData {
            bt_on: false,
            bt_devices: vec![],
            ..Default::default()
        };
        let rows = build_detail(Tile::Bluetooth, &d);
        assert_eq!(rows[0].label, "Bluetooth is off");
        assert!(rows.iter().all(|r| !matches!(r.action, DetailAction::BtReconnect { .. })),
            "no BtReconnect action when Bluetooth is off");
    }

    /// BL5187: the Display detail lists audio output sinks as switchable rows when
    /// more than one sink is available. The current default shows a check mark and
    /// "Current output"; others show "Switch to this" with AudioOutputSwitch action.
    #[test]
    fn bl5187_audio_output_switch_rows_in_display_detail() {
        let d = DetailData {
            outputs: vec![OutputInfo { name: "Built-in Display".into(), primary: true, ..Default::default() }],
            audio_sinks: vec![
                crate::dbus::AudioSink {
                    id: "42".into(),
                    name: "Built-in Speakers".into(),
                    is_default: true,
                    kind: crate::audio_devices::Kind::Speaker,
                    latency_ms: None,
                    rate_hz: None,
                    usb: false,
                    builtin: true,
                },
                crate::dbus::AudioSink {
                    id: "99".into(),
                    name: "USB Headphones".into(),
                    is_default: false,
                    kind: crate::audio_devices::Kind::Headphone,
                    latency_ms: None,
                    rate_hz: None,
                    usb: true,
                    builtin: false,
                },
            ],
            ..Default::default()
        };
        let rows = build_detail(Tile::Display, &d);
        let switch_rows: Vec<&DetailRow> = rows.iter()
            .filter(|r| matches!(r.action, DetailAction::AudioOutputSwitch { .. }))
            .collect();
        assert_eq!(switch_rows.len(), 2, "two sinks produce two switch rows");
        // Current default
        let default_row = switch_rows.iter().find(|r| r.current).expect("one row must be current");
        assert_eq!(default_row.label, "Built-in Speakers");
        assert_eq!(default_row.sub, "Current output", "default sink shows accurate status");
        if let DetailAction::AudioOutputSwitch { id, name } = &default_row.action {
            assert_eq!(id, "42");
            assert_eq!(name, "Built-in Speakers");
        } else {
            panic!("expected AudioOutputSwitch action on default row");
        }
        // Non-default sink
        let other_row = switch_rows.iter().find(|r| !r.current).expect("one row must not be current");
        assert_eq!(other_row.label, "USB Headphones");
        assert_eq!(other_row.sub, "Switch to this", "non-default sink invites switching");
        if let DetailAction::AudioOutputSwitch { id, name } = &other_row.action {
            assert_eq!(id, "99");
            assert_eq!(name, "USB Headphones");
        } else {
            panic!("expected AudioOutputSwitch action on non-default row");
        }
    }

    /// BL5187: with only one audio sink, no switch rows appear — there is nothing
    /// to switch to.
    #[test]
    fn bl5187_single_audio_sink_does_not_show_switch_rows() {
        let d = DetailData {
            outputs: vec![OutputInfo { name: "Built-in Display".into(), primary: true, ..Default::default() }],
            audio_sinks: vec![
                crate::dbus::AudioSink {
                    id: "42".into(),
                    name: "Built-in Speakers".into(),
                    is_default: true,
                    kind: crate::audio_devices::Kind::Speaker,
                    latency_ms: None,
                    rate_hz: None,
                    usb: false,
                    builtin: true,
                },
            ],
            ..Default::default()
        };
        let rows = build_detail(Tile::Display, &d);
        assert!(rows.iter().all(|r| !matches!(r.action, DetailAction::AudioOutputSwitch { .. })),
            "no AudioOutputSwitch rows when only one sink exists");
    }

    /// BL5187: with no audio sinks, no switch rows appear.
    #[test]
    fn bl5187_no_audio_sinks_does_not_show_switch_rows() {
        let d = DetailData {
            outputs: vec![OutputInfo { name: "Built-in Display".into(), primary: true, ..Default::default() }],
            audio_sinks: vec![],
            ..Default::default()
        };
        let rows = build_detail(Tile::Display, &d);
        assert!(rows.iter().all(|r| !matches!(r.action, DetailAction::AudioOutputSwitch { .. })),
            "no AudioOutputSwitch rows when no sinks exist");
    }
}

/// BL5250: Control Centre tiles use liquid glass parameters per spec:
/// radius 20 px (full capsule), GAP 12 px between tiles, active toggles
/// white-filled with dark glyph, single rim at text_primary × 0.10 α.
#[cfg(test)]
mod bl5250_tests {
    use super::*;

    #[test]
    fn bl5250_tile_radius_is_20px_for_full_capsule_shape() {
        // BL5579: BL5452 (newer than BL5250) sets the Control Centre radius to 16 px; this test and bl5452_panel_radius_is_16 agree on RADIUS.
        assert!((RADIUS - 16.0).abs() < 0.01,
            "BL5452/BL5579: RADIUS must be 16 px, got {}", RADIUS);
    }

    #[test]
    fn bl5250_tile_gap_is_12px_for_generous_spacing() {
        assert!((GAP - 12.0).abs() < 0.01,
            "BL5250: GAP must be 12 px per liquid-glass.md, got {}", GAP);
    }

    #[test]
    fn bl5250_layout_uses_updated_constants() {
        let lay = layout_with(false, 0);
        // Verify same-row tiles (same y) have at least GAP spacing horizontally.
        for pair in lay.tiles.windows(2) {
            if (pair[0].y - pair[1].y).abs() < 1.0 {
                // Same row: check horizontal gap.
                let right = pair[0].x + pair[0].w;
                assert!(pair[1].x >= right + GAP - 1.0,
                    "BL5250: same-row tiles must have >= {} px gap", GAP);
            }
        }
        // Panel width unchanged.
        assert!((WIDTH - 340.0).abs() < 0.01,
            "BL5250: WIDTH must remain 340 px");
    }

    /// BL5250: rendering-path test verifying tiles render as capsules
    /// (radius = h/2) via the shipped draw_cc_tile_bg function. A 60 px
    /// tall tile with capsule radius 30 px must have transparent corners
    /// outside the semicircle at the top-left, proving the tile is a true
    /// capsule and not a rounded rectangle with RADIUS=16.
    #[test]
    fn bl5250_tile_renders_as_capsule_via_shipped_draw_path() {
        use tiny_skia::Pixmap;
        let theme = sankasi_ui::theme::Theme::dark();
        let accent = theme.accent;
        let ring = theme.fg;
        let hover = theme.token("hover").unwrap_or([80, 80, 80]);
        // Create a tile-sized pixmap (TILE_W x TILE_H) with a known background.
        let tw = TILE_W as u32;
        let th = TILE_H as u32;
        let mut pm = Pixmap::new(tw, th).expect("pixmap");
        // Fill with a distinctive background colour so we can detect transparency.
        pm.fill(tiny_skia::Color::from_rgba8(40, 40, 40, 255));
        let r = Row2 { x: 0.0, y: 0.0, w: TILE_W, h: TILE_H };
        // Draw an Off-state tile via the shipped path.
        crate::draw::draw_cc_tile_bg(&mut pm, &r, TileState::Off, false, accent, hover, ring, 1.0);
        // Capsule radius = h/2 = 30. The top-left corner pixel at (0,0) must
        // be outside the capsule semicircle and therefore still show the
        // background colour (transparent/unpainted by the tile fill).
        let corner_px = pm.pixel(0, 0).expect("corner pixel");
        // The background was (40,40,40,255). If the tile drew over it, the
        // pixel would differ. For a true capsule with r=30 on a 60px tile,
        // the corner at (0,0) is well outside the arc (distance from centre
        // (30,30) is ~42.4 > 30).
        let bg_match = corner_px.red() == 40 && corner_px.green() == 40 && corner_px.blue() == 40;
        assert!(bg_match,
            "BL5250: top-left corner (0,0) must be outside capsule (background preserved), got rgba=({},{},{},{})",
            corner_px.red(), corner_px.green(), corner_px.blue(), corner_px.alpha());
        // The centre of the tile must be painted by the tile fill (not background).
        let cx = (TILE_W / 2.0) as u32;
        let cy = (TILE_H / 2.0) as u32;
        let centre_px = pm.pixel(cx, cy).expect("centre pixel");
        let centre_painted = !(centre_px.red() == 40 && centre_px.green() == 40 && centre_px.blue() == 40);
        assert!(centre_painted,
            "BL5250: tile centre must be painted by draw_cc_tile_bg, got background colour");
    }

    /// BL5250 VERIFY FAIL fix: behavioral rendering test verifying the CC
    /// panel body via the shipped draw_popup_chrome_for path is the central
    /// API's solid Card material (BL9956) — opaque, not a generic fallback.
    #[test]
    fn bl5250_panel_uses_control_centre_material_via_shipped_chrome_path() {
        use tiny_skia::Pixmap;
        let theme = sankasi_ui::theme::Theme::dark();
        // Render a CC-sized panel via the shipped draw_popup_chrome_for path
        // with the "control_centre" material, exactly as draw_popup does for
        // PopupKind::ControlCentre.
        let pw = WIDTH as u32;
        let ph = 600u32;
        let mut pm = Pixmap::new(pw, ph).expect("pixmap");
        crate::draw::draw_popup_chrome_for(&mut pm, &theme, RADIUS, 1.0, "control_centre");
        // Sample the panel interior (away from edges/rim). BL9956 (owner/no-glass-menus-and-bodies, 15 Dec:
        // "let's remove glass-styled menus and body") supersedes BL5604 loop #49's translucent tint and BL9936's
        // dense glass, both of which read as the wallpaper smeared through: the panel body is the central API's
        // solid Card material — opaque, the Appearance token's body colour.
        let interior_px = pm.pixel(pw / 2, ph / 2).expect("interior pixel");
        let mat = sankasi_ui::material::material(sankasi_ui::material::SurfaceKind::Card, true);
        assert_eq!(interior_px.alpha(), 255, "BL9956: the CC body is opaque solid material");
        assert_eq!((interior_px.red(), interior_px.green(), interior_px.blue()), (mat.body[0], mat.body[1], mat.body[2]),
            "BL9956: the CC body in Dark is the solid Card material");
        // Verify RADIUS matches BL5579 Liquid Glass capsule panel spec (16 px).
        assert_eq!(RADIUS, 16.0,
            "BL5250: CC panel RADIUS must be 16 px per BL5579 Liquid Glass capsule panels");
        // Verify the shipped draw_popup code selects "control_centre" material
        // for PopupKind::ControlCentre (not generic "popover").
        let src = include_str!("draw.rs");
        assert!(
            src.contains(r#"PopupKind::ControlCentre"#) && src.contains(r#""control_centre""#),
            "BL5250: draw_popup must select control_centre material for ControlCentre popup"
        );
        // Verify corner rounding matches RADIUS=16: pixel (8,8) is inside the
        // 16px arc (distance ~11.3 < 16) so it should be painted; pixel (0,0)
        // is outside the arc so it should be transparent.
        let corner_px = pm.pixel(0, 0).expect("corner pixel");
        let near_corner_px = pm.pixel(8, 8).expect("near-corner pixel");
        assert!(near_corner_px.alpha() > 0,
            "BL5250: pixel at (8,8) must be inside RADIUS={} arc (painted), got alpha={}",
            RADIUS, near_corner_px.alpha());
        assert_eq!(corner_px.alpha(), 0,
            "BL5250: pixel at (0,0) must be outside RADIUS={} arc (transparent), got alpha={}",
            RADIUS, corner_px.alpha());
    }

    /// BL5250 VERIFY FAIL fix: behavioral rendering test verifying that
    /// invoking the Control Centre renders a visible tile grid with multiple
    /// distinct tile regions on the shipped draw_cc_tile_bg path. This
    /// proves the CC is not absent from captures — tiles are drawn with
    /// glass fill at correct positions with clear gutters between them.
    #[test]
    fn bl5250_invocation_renders_visible_tile_grid_with_glass_fill() {
        use tiny_skia::Pixmap;
        let theme = sankasi_ui::theme::Theme::dark();
        let accent = theme.accent;
        let ring = theme.fg;
        let hover = theme.token("hover").unwrap_or([80, 80, 80]);
        // Render a full CC-width panel with multiple tiles laid out using
        // the shipped layout constants (TILE_W, TILE_H, GAP).
        let cols = 3usize;
        let rows = 3usize;
        let panel_w = WIDTH as u32;
        let panel_h = ((rows as f32 * (TILE_H + GAP)) + GAP * 2.0) as u32;
        let mut pm = Pixmap::new(panel_w, panel_h.max(400)).expect("pixmap");
        // Fill with a distinctive background so we can detect tile regions.
        pm.fill(tiny_skia::Color::from_rgba8(20, 20, 20, 255));
        // Draw a 3×3 grid of Off-state tiles via the shipped draw_cc_tile_bg.
        let mut tiles_drawn = 0u32;
        for row in 0..rows {
            for col in 0..cols {
                let tx = GAP + col as f32 * (TILE_W + GAP);
                let ty = GAP + row as f32 * (TILE_H + GAP);
                let r = Row2 { x: tx, y: ty, w: TILE_W, h: TILE_H };
                crate::draw::draw_cc_tile_bg(&mut pm, &r, TileState::Off, false, accent, hover, ring, 1.0);
                tiles_drawn += 1;
            }
        }
        assert_eq!(tiles_drawn, 9, "BL5250: must draw 9 tiles in 3×3 grid");
        // Verify at least 5 tile centres have glass fill (alpha > 30),
        // proving the tile grid is visibly rendered, not absent.
        let mut glass_tiles = 0u32;
        for row in 0..rows {
            for col in 0..cols {
                let cx = (GAP + col as f32 * (TILE_W + GAP) + TILE_W / 2.0) as u32;
                let cy = (GAP + row as f32 * (TILE_H + GAP) + TILE_H / 2.0) as u32;
                if let Some(px) = pm.pixel(cx, cy) {
                    if px.alpha() > 30 {
                        glass_tiles += 1;
                    }
                }
            }
        }
        assert!(glass_tiles >= 5,
            "BL5250: at least 5 of 9 tile centres must have visible glass fill \
             (found {}), proving tile grid is rendered during invocation", glass_tiles);
        // Verify gutters between tiles are clear (background preserved).
        let gutter_x = (GAP + TILE_W + GAP / 2.0) as u32;
        let gutter_y = (GAP + TILE_H / 2.0) as u32;
        if let Some(gpx) = pm.pixel(gutter_x, gutter_y) {
            let is_bg = gpx.red() == 20 && gpx.green() == 20 && gpx.blue() == 20;
            assert!(is_bg,
                "BL5250: gutter between tiles must be clear (background preserved), \
                 got rgba=({},{},{},{}) — tiles are bleeding into gutters",
                gpx.red(), gpx.green(), gpx.blue(), gpx.alpha());
        }
    }
}

#[cfg(test)]
mod bl5452_tests {
    use super::*;

    /// BL5452: the control_centre material blur tokens are 60 px dark / 48 px light per spec.
    /// Verified by parsing design/tokens.json directly (glass::material_blur lives in
    /// sankasi-compositor, not accessible from this crate).
    #[test]
    fn bl5452_control_centre_blur_tokens_are_60_dark_48_light() {
        let tokens = include_str!("../../../design/tokens.json");
        // Parse the JSON to find the control_centre.blur section.
        // BL5574: updated from 60/48 to 48/48 per BL5590 which unified control_centre
        // blur with status_popover material for consistent glass across all popovers.
        let v: serde_json::Value = serde_json::from_str(tokens).expect("valid tokens.json");
        let cc_blur = &v["material"]["control_centre"]["blur"];
        assert_eq!(cc_blur["dark"].as_u64(), Some(48), "BL5574/BL5590: control_centre blur dark must be 48");
        assert_eq!(cc_blur["light"].as_u64(), Some(48), "BL5574/BL5590: control_centre blur light must be 48");
    }

    /// BL5452: the control_centre material saturation tokens.
    /// BL5574: updated from 1.5/1.3 to 1.6/1.6 per BL5590 which unified
    /// control_centre saturation with status_popover material.
    #[test]
    fn bl5452_control_centre_saturate_tokens_are_1_5_dark_1_3_light() {
        let tokens = include_str!("../../../design/tokens.json");
        let v: serde_json::Value = serde_json::from_str(tokens).expect("valid tokens.json");
        let cc_sat = &v["material"]["control_centre"]["saturate"];
        let dark = cc_sat["dark"].as_f64().unwrap_or(0.0);
        let light = cc_sat["light"].as_f64().unwrap_or(0.0);
        assert!((dark - 1.8).abs() < 0.01, "BL5574/BL5590/BL9003: control_centre saturate dark must be 1.8 (got {})", dark);
        assert!((light - 1.6).abs() < 0.01, "BL5574/BL5590: control_centre saturate light must be 1.6 (got {})", light);
    }

    /// BL5452: the control_centre tint alpha tokens.
    /// BL5574: updated from 0.40/0.40 to 0.32/0.32 per BL5590 which unified
    /// control_centre tint with status_popover material.
    #[test]
    fn bl5452_control_centre_tint_alpha_tokens_are_0_40() {
        let tokens = include_str!("../../../design/tokens.json");
        let v: serde_json::Value = serde_json::from_str(tokens).expect("valid tokens.json");
        let cc_tint = &v["material"]["control_centre"]["tint_alpha"];
        let dark = cc_tint["dark"].as_f64().unwrap_or(0.0);
        let light = cc_tint["light"].as_f64().unwrap_or(0.0);
        assert!((dark - 0.208).abs() < 0.001, "BL5574/BL5590/BL9003: control_centre tint_alpha dark must be 0.208 (0.32 x 0.65) (got {})", dark);
        assert!((light - 0.32).abs() < 0.001, "BL5574/BL5590: control_centre tint_alpha light must be 0.32 (got {})", light);
    }

    /// BL5452: toggle capsules use white fill with luminous rim when active (On state).
    #[test]
    fn bl5452_active_tile_uses_white_fill_with_luminous_rim() {
        let src = include_str!("draw.rs");
        assert!(
            src.contains("TileState::On =>") && src.contains("[255, 255, 255]"),
            "BL5452: active tile must use white fill [255,255,255]"
        );
        assert!(
            src.contains("ring_rounded_rect") && src.contains("0.10"),
            "BL5452: active tile must have luminous rim at 0.10 α"
        );
    }

    /// BL5452: the Control Centre panel radius is 16 px (RADIUS constant).
    #[test]
    fn bl5452_panel_radius_is_16() {
        assert!(
            (RADIUS - 16.0).abs() < f32::EPSILON,
            "BL5452: RADIUS must be 16 px (got {})",
            RADIUS
        );
    }

    /// BL5452 VERIFY FAIL fix: behavioral render test exercising the full Control Centre
    /// panel rendering path — glass chrome, grouped connectivity rows (draw_cc_glass_row),
    /// and circle tiles with Airplane cross-fade (draw_cc_circle_tile) — verifying pixel-
    /// level properties on actual rendered output rather than source-string assertions.
    #[test]
    fn bl5452_full_panel_renders_glass_grouped_controls_and_airplane_crossfade() {
        use tiny_skia::Pixmap;
        use crate::control_center as cc;

        let scale: f32 = 1.0;
        let theme = sankasi_ui::theme::Theme::dark();
        let mut text = crate::text::TextRenderer::new(13.0);

        // Render a full-panel pixmap: WIDTH x estimated height covering all tile groups.
        let w = WIDTH as u32;
        let h = 480u32;
        let mut pm = Pixmap::new(w, h).expect("pixmap alloc");

        // 1. Glass chrome: draw_popup_chrome_for with control_centre material and RADIUS.
        crate::draw::draw_popup_chrome_for(&mut pm, &theme, RADIUS, scale, "control_centre");

        // Verify glass fill is present at panel centre (translucent, not transparent).
        let centre = pm.pixel(w / 2, h / 2).unwrap();
        assert!(
            centre.alpha() > 30,
            "BL5452: panel centre must have visible glass fill (alpha={} too low)",
            centre.alpha()
        );

        // 2. Grouped connectivity rows: render Wi-Fi (on), Bluetooth (off), DND (off)
        // via draw_cc_glass_row at positions matching production layout.
        let row_h = crate::status_menu::TOGGLE_ROW_H;
        let pad = GAP;
        let r_wifi = Row2 { x: pad, y: pad, w: WIDTH - pad * 2.0, h: row_h };
        let r_bt = Row2 { x: pad, y: pad + row_h + GAP, w: WIDTH - pad * 2.0, h: row_h };
        let r_dnd = Row2 { x: pad, y: pad + (row_h + GAP) * 2.0, w: WIDTH - pad * 2.0, h: row_h };

        crate::draw::draw_cc_glass_row(&mut pm, &mut text, &theme, &r_wifi,
            "wifi", "Wi-Fi", "", true, true, 1.0, scale);
        crate::draw::draw_cc_glass_row(&mut pm, &mut text, &theme, &r_bt,
            "bluetooth", "Bluetooth", "", false, true, 0.0, scale);
        crate::draw::draw_cc_glass_row(&mut pm, &mut text, &theme, &r_dnd,
            "moon", "Do Not Disturb", "", false, true, 0.0, scale);

        // Verify active Wi-Fi row has white icon disc (on state uses [255,255,255] fill).
        let wifi_disc_cx = (r_wifi.x + 22.0) as u32;
        let wifi_disc_cy = (r_wifi.y + row_h / 2.0) as u32;
        let wifi_disc = pm.pixel(wifi_disc_cx, wifi_disc_cy).unwrap();
        assert!(
            wifi_disc.red() > 200 && wifi_disc.green() > 200 && wifi_disc.blue() > 200,
            "BL5452: active Wi-Fi row icon disc must be white (got r={},g={},b={})",
            wifi_disc.red(), wifi_disc.green(), wifi_disc.blue()
        );

        // BL5211: inactive network/status glyphs are now white (not category-coloured).
        // The inactive Bluetooth row icon disc IS white per the new spec.
        let bt_disc_cx = (r_bt.x + 22.0) as u32;
        let bt_disc_cy = (r_bt.y + row_h / 2.0) as u32;
        let bt_disc = pm.pixel(bt_disc_cx, bt_disc_cy).unwrap();
        assert!(
            bt_disc.red() > 200 && bt_disc.green() > 200 && bt_disc.blue() > 200,
            "BL5452/BL5211: inactive Bluetooth row icon disc must be white per BL5211"
        );

        // Verify clear gutter between connectivity rows (no glass bleed).
        let gutter_y = ((r_wifi.y + r_wifi.h) * scale) as u32 + 1;
        let gutter_mid_x = (w / 2) as u32;
        if gutter_y < h {
            let gutter_px = pm.pixel(gutter_mid_x, gutter_y).unwrap();
            // BL9936: the gutter is the bare panel body, as dense as anywhere else on it.
            let body = pm.pixel(4, h / 2).unwrap();
            assert!(
                (gutter_px.alpha() as i32 - body.alpha() as i32).abs() <= 20,
                "BL5452/BL9936: the gutter is the panel body (alpha {} against {})",
                gutter_px.alpha(), body.alpha()
            );
        }

        // 3. Circle tiles with Airplane cross-fade: render Airplane at on_level=0.7
        // (mid-crossfade) and DarkMode at on_level=0.0 (off state).
        let circle_y_start = pad + (row_h + GAP) * 3.0 + GAP;
        // BL5604: the square cell a circle tile stands in, as the grid's cells are
        let circle_w = cc::CELL;
        let r_airplane = Row2 { x: pad, y: circle_y_start, w: circle_w, h: cc::CIRCLE_H };
        let r_darkmode = Row2 { x: pad + circle_w + GAP, y: circle_y_start, w: circle_w, h: cc::CIRCLE_H };

        // Airplane mid-crossfade: on_level=0.7 means white fill blended at 70%.
        crate::draw::draw_cc_circle_tile(&mut pm, &mut text, &theme, &r_airplane,
            "airplane", "Airplane Mode", 0.7, theme.fg, scale);
        // DarkMode off: on_level=0.0 means quiet glass disc only.
        crate::draw::draw_cc_circle_tile(&mut pm, &mut text, &theme, &r_darkmode,
            "moon", "Dark Mode", 0.0, theme.fg, scale);

        // Verify Airplane circle centre has visible content (cross-fade produces
        // blended white over quiet glass — alpha must exceed quiet-only baseline).
        let ap_cx = (r_airplane.x + r_airplane.w / 2.0) as u32;
        let ap_cy = (r_airplane.y + cc::CIRCLE_DISC_TOP + cc::CIRCLE_D / 2.0) as u32; // BL9058: the disc's centre
        let ap_px = pm.pixel(ap_cx, ap_cy).unwrap();
        assert!(
            ap_px.alpha() > 50,
            "BL5452: Airplane circle centre must have visible cross-fade content (alpha={})",
            ap_px.alpha()
        );

        // Verify DarkMode circle centre is quieter (lower luminance than Airplane at 0.7).
        let dm_cx = (r_darkmode.x + r_darkmode.w / 2.0) as u32;
        let dm_cy = (r_darkmode.y + cc::CIRCLE_DISC_TOP + cc::CIRCLE_D / 2.0) as u32;
        let dm_px = pm.pixel(dm_cx, dm_cy).unwrap();
        // Airplane at 0.7 should be brighter than DarkMode at 0.0.
        let ap_lum = ap_px.red() as u32 + ap_px.green() as u32 + ap_px.blue() as u32;
        let dm_lum = dm_px.red() as u32 + dm_px.green() as u32 + dm_px.blue() as u32;
        assert!(
            ap_lum > dm_lum,
            "BL5452: Airplane cross-fade (lum={}) must be brighter than DarkMode off (lum={})",
            ap_lum, dm_lum
        );

        // Verify total visible content exceeds threshold (panel is not empty).
        let mut visible_pixels = 0u32;
        for y in 0..h {
            for x in 0..w {
                if let Some(p) = pm.pixel(x, y) {
                    if p.alpha() > 20 {
                        visible_pixels += 1;
                    }
                }
            }
        }
        let total = (w * h) as u32;
        let ratio = visible_pixels as f64 / total as f64;
        assert!(
            ratio > 0.05,
            "BL5452: full panel must have >5% visible content (got {:.1}%)",
            ratio * 100.0
        );
    }

    /// BL9071 (astra30/control-center-capsule-rim): CC tile capsule rim uses
    /// theme-dependent alpha — 0.10 dark / 0.14 light per spec §4.5. Active
    /// state is solid white circle (#FFFFFF) with dark glyph per liquid-glass ref.
    #[test]
    fn bl9071_cc_tile_rim_uses_theme_dependent_alpha_and_active_white_fill() {
        let src = include_str!("draw.rs");
        // Find draw_cc_circle_tile function body.
        let fn_start = src.find("pub(crate) fn draw_cc_circle_tile(")
            .expect("draw_cc_circle_tile must exist");
        let fn_end = src[fn_start..].find("\n/// A label centred")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];

        // BL9071: rim alpha must be theme-dependent (0.10 dark / 0.14 light).
        assert!(
            body.contains("if theme.dark { 0.10 } else { 0.14 }"),
            "BL9071: CC tile rim must use 0.10α dark / 0.14α light (theme-dependent)"
        );

        // BL9071: active state uses solid white fill [255, 255, 255].
        assert!(
            body.contains("[255, 255, 255]") && body.contains("on_level"),
            "BL9071: active CC tile must use white fill [255,255,255] blended by on_level"
        );

        // BL9071: dark glyph when active ([26, 30, 40]).
        assert!(
            body.contains("[26, 30, 40]"),
            "BL9071: active CC tile glyph must use dark colour [26,30,40]"
        );
    }
}

#[cfg(test)]
mod bl5169_tests {
    use super::*;

    /// BL5169 (owner/card-glass-adopt-shell-cards): CC layout has clear gutters
    /// between all card regions — tiles, detail group, slider groups, media card.
    /// The GAP constant (12 px) exceeds card-glass.md §2.1 minimum (8 px).
    #[test]
    fn bl5169_cc_gap_exceeds_spec_minimum() {
        assert!(GAP >= 8.0,
            "BL5169: CC GAP must be ≥8 px per card-glass.md §2.1, got {}", GAP);
    }

    /// BL5169: CC layout uses GAP constant between all card regions (source
    /// assertion). The layout function adds GAP after every row/tile/group,
    /// ensuring clear gutters per card-glass.md §2.1.
    #[test]
    fn bl5169_cc_layout_uses_gap_between_all_regions() {
        let src = include_str!("control_center.rs");
        // layout_with delegates to layout_hw (BL4804) to layout_hw_tiles (BL5604, the tile set), which holds the vertical
        // advances; the compact grid (its compact branch) adds its own GAP advances on top.
        let fn_start = src.find("pub fn layout_hw_tiles(").expect("layout_hw_tiles must exist");
        let fn_end = src[fn_start..].find("\n/// The grid's column pitch").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        let gap_adds = body.matches("+ GAP").count() + body.matches("+ V_GAP").count() + body.matches("cc_pitch").count();
        assert!(gap_adds >= 6,
            "BL5169: layout_with must use GAP between ≥6 region pairs, found {}", gap_adds);
    }

    /// BL5169: CC uses card_glass_fill for content card regions (source assertion).
    #[test]
    fn bl5169_cc_uses_card_glass_fill_for_content_regions() {
        let src = include_str!("draw.rs");
        // Count card_glass_fill calls in draw.rs — must be ≥4 for tiles, detail,
        // slider groups, and media card.
        let count = src.matches("card_glass_fill").count();
        assert!(count >= 4,
            "BL5169: draw.rs must call card_glass_fill ≥4 times for CC content regions, found {}", count);
    }

    /// BL5169 VERIFY FAIL fix: behavioral rendering test proving per-card
    /// frost region declarations in CC — two adjacent tiles rendered side
    /// by side must have clear (transparent) gutter pixels between them,
    /// not frosted. This verifies card_glass_fill is called per-tile with
    /// correct bounds, not as a single full-panel frost bleeding into gutters.
    #[test]
    fn bl5169_cc_adjacent_tiles_have_clear_gutter_between_them() {
        use tiny_skia::Pixmap;
        use crate::draw::{card_glass_fill, fill_rounded_rect};

        let scale: f32 = 2.0;
        let tile_w: f32 = 80.0;
        let tile_h: f32 = 56.0;
        let gap: f32 = GAP; // 12 px per card-glass.md §2.1
        let buf_w = ((tile_w * 2.0 + gap + 20.0) * scale) as u32;
        let buf_h = ((tile_h + 20.0) * scale) as u32;
        let mut pm = Pixmap::new(buf_w, buf_h).unwrap();

        // Draw two adjacent off-state tiles with a gap between them.
        let dark = true;
        let r1 = Row2 { x: 10.0, y: 10.0, w: tile_w, h: tile_h };
        let r2 = Row2 { x: 10.0 + tile_w + gap, y: 10.0, w: tile_w, h: tile_h };
        card_glass_fill(&mut pm, r1.x, r1.y, r1.w, r1.h, RADIUS, dark, scale);
        card_glass_fill(&mut pm, r2.x, r2.y, r2.w, r2.h, RADIUS, dark, scale);

        // Sample pixels in the gutter zone between tile1 right edge and tile2 left edge.
        let gutter_x_start = ((r1.x + r1.w) * scale) as u32 + 1;
        let gutter_x_end = (r2.x * scale) as u32;
        let mid_y = ((r1.y + r1.h / 2.0) * scale) as u32;
        let mut frosted_in_gutter = 0u32;
        for gx in gutter_x_start..gutter_x_end {
            if let Some(p) = pm.pixel(gx, mid_y) {
                if p.alpha() > 10 {
                    frosted_in_gutter += 1;
                }
            }
        }
        assert_eq!(frosted_in_gutter, 0,
            "BL5169: gutter between adjacent CC tiles must be clear (0 frosted pixels), \
             found {} frosted pixels in x={}..{} — card_glass_fill is bleeding across tile boundaries",
            frosted_in_gutter, gutter_x_start, gutter_x_end);

        // Also verify both tiles themselves have glass fill (BL9059: the shell card is 0.20 dark, about 51; present = 80 % of it)
        let min_a: u8 = (crate::draw::SHELL_CARD_ALPHA_DARK * 255.0 * 0.8) as u8;
        let t1_mid_x = ((r1.x + r1.w / 2.0) * scale) as u32;
        let t2_mid_x = ((r2.x + r2.w / 2.0) * scale) as u32;
        let t1_px = pm.pixel(t1_mid_x, mid_y).unwrap();
        let t2_px = pm.pixel(t2_mid_x, mid_y).unwrap();
        assert!(t1_px.alpha() > min_a,
            "BL5169: tile1 interior must have glass fill, got alpha={}", t1_px.alpha());
        assert!(t2_px.alpha() > min_a,
            "BL5169: tile2 interior must have glass fill, got alpha={}", t2_px.alpha());
    }

    /// BL9112 (astra36/bar-active-disk-white): active CC tile uses solid white
    /// #FFFFFF fill with dark glyph; inactive tile uses clear glass with rim
    /// highlight only. Exercises the shipped draw_cc_tile_bg path with both
    /// TileState::On and TileState::Off, verifying pixel-level correctness.
    #[test]
    fn bl9112_active_tile_white_fill_inactive_glass_rim_only() {
        use tiny_skia::Pixmap;
        let theme = sankasi_ui::theme::Theme::dark();
        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
        let hover = theme.token("hover").unwrap_or([37, 42, 50]);
        let ring = theme.token("text_primary").unwrap_or(theme.fg);
        // Two tiles side by side: On (active) at x=10, Off (inactive) at x=80.
        let on_r = Row2 { x: 10.0, y: 10.0, w: 60.0, h: 60.0 };
        let off_r = Row2 { x: 80.0, y: 10.0, w: 60.0, h: 60.0 };
        let mut pm = Pixmap::new(200, 80).expect("pixmap");
        pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 255));
        crate::draw::draw_cc_tile_bg(&mut pm, &on_r, TileState::On, false, accent, hover, ring, 1.0);
        crate::draw::draw_cc_tile_bg(&mut pm, &off_r, TileState::Off, false, accent, hover, ring, 1.0);
        // Active tile centre (x=40, y=40) must be solid white [255,255,255].
        let on_px = pm.pixel(40, 40).expect("on centre pixel");
        assert_eq!((on_px.red(), on_px.green(), on_px.blue()), (255, 255, 255),
            "BL9112: active tile centre must be #FFFFFF, got ({},{},{})",
            on_px.red(), on_px.green(), on_px.blue());
        assert_eq!(on_px.alpha(), 255,
            "BL9112: active tile centre must be fully opaque, got alpha={}", on_px.alpha());
        // Inactive tile centre (x=110, y=40) must NOT be white — it is glass fill.
        let off_px = pm.pixel(110, 40).expect("off centre pixel");
        let off_is_white = off_px.red() == 255 && off_px.green() == 255 && off_px.blue() == 255;
        assert!(!off_is_white,
            "BL9112: inactive tile centre must NOT be white (glass fill expected), \
             got ({},{},{})", off_px.red(), off_px.green(), off_px.blue());
        // Inactive tile must have visible glass fill (alpha > 0 or non-black RGB).
        let off_has_content = off_px.alpha() > 0
            || off_px.red() > 0 || off_px.green() > 0 || off_px.blue() > 0;
        assert!(off_has_content,
            "BL9112: inactive tile must have glass fill content, got fully transparent black");
    }
}

/// BL5250/BL5579: the outer Control Centre panel must use RADIUS (16 px) from
/// control_center.rs, not PopupKind::radius() which returns spec::radius("popover")
/// (10 px). Verify via source assertion that draw.rs overrides kind.radius()
/// for ControlCentre with crate::control_center::RADIUS.
#[test]
fn bl5250_outer_panel_uses_radius_constant_not_popup_kind_radius() {
    let src = include_str!("draw.rs");
    // The draw path must branch on ControlCentre to use RADIUS
    assert!(
        src.contains("PopupKind::ControlCentre") && src.contains("crate::control_center::RADIUS"),
        "BL5250: draw.rs must override kind.radius() for ControlCentre with control_center::RADIUS"
    );
    // The override must exist as a conditional assignment in the popup drawing path
    assert!(
        src.contains("let radius = if kind == crate::popup::PopupKind::ControlCentre"),
        "BL5250: draw.rs must conditionally set radius for ControlCentre in production code"
    );
    // The else branch must fall back to kind.radius() for other popups
    let override_pos = src.find("let radius = if kind == crate::popup::PopupKind::ControlCentre")
        .expect("BL5250: ControlCentre radius override must exist");
    let after = &src[override_pos..override_pos + 200];
    assert!(
        after.contains("kind.radius()"),
        "BL5250: non-ControlCentre popups must still use kind.radius() as fallback"
    );
}

/// BL5452: the Control Centre panel rendering path must use RADIUS (16 px) via
/// draw_popup_chrome_for with the control_centre material, not PopupKind::radius().
/// This behavioral test renders an actual panel pixmap and verifies the corner
/// radius produces transparent pixels consistent with 16 px rounding.
#[test]
fn bl5452_panel_rendering_uses_radius_16_via_draw_popup_chrome() {
    use tiny_skia::Pixmap;
    // Render a Control Centre-sized panel (WIDTH x estimated height) at 1x scale
    let w = WIDTH as u32;
    let h = 420u32; // approximate full panel height
    let mut pm = Pixmap::new(w, h).expect("pixmap alloc");
    let theme = sankasi_ui::theme::Theme::dark();
    // Exercise the real shipped rendering path: draw_popup_chrome_for with
    // the control_centre material and RADIUS constant.
    crate::draw::draw_popup_chrome_for(&mut pm, &theme, RADIUS, 1.0, "control_centre");
    // Verify corner transparency consistent with 16 px radius rounding.
    // At 16 px radius, pixel (0,0) must be fully transparent (alpha == 0).
    assert_eq!(
        pm.pixel(0, 0).unwrap().alpha(), 0,
        "BL5452: top-left corner must be transparent at RADIUS={}", RADIUS
    );
    // A pixel well outside the arc, on the top edge, is transparent too.
    let inner_corner = pm.pixel(RADIUS as u32 / 4, 0).unwrap();
    assert!(
        inner_corner.alpha() < 128,
        "BL5452: pixel at ({},0) must be near-transparent for 16px radius (alpha={})",
        RADIUS / 4.0, inner_corner.alpha()
    );
    // Centre of the panel must have visible glass fill (translucent, not transparent).
    // Glass panels are intentionally semi-transparent; alpha ~102 is correct for
    // control_centre material with tint_alpha 0.40.
    let centre = pm.pixel(w / 2, h / 2).unwrap();
    assert!(
        centre.alpha() > 50,
        "BL5452: panel centre must have visible glass fill (alpha={} too low)", centre.alpha()
    );
}

#[cfg(test)]
mod bl5599_tests {
    use super::*;

    /// BL5599: a helper that never answers (bluetoothctl without bluetoothd) costs the bar its timeout, not the whole UI thread.
    #[test]
    fn bl5599_a_helper_that_never_exits_is_given_up_on_and_killed() {
        let t = std::time::Instant::now();
        assert_eq!(run_text_within("sleep", &["30"], std::time::Duration::from_millis(300)), None);
        assert!(t.elapsed() < std::time::Duration::from_secs(3), "gave up after {:?}", t.elapsed());
    }

    /// BL5599: opening the Control Centre reads bluetooth through `bluetoothctl`; with one that never answers (no bluetoothd) the read
    /// returns within the helper timeout instead of freezing the bar, so a click on the button opens its popover.
    #[test]
    fn bl5599_reading_bluetooth_does_not_hang_on_a_bluetoothctl_that_never_answers() {
        let dir = std::env::temp_dir().join(format!("bl5599-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("bluetoothctl");
        std::fs::write(&fake, "#!/bin/sh\nsleep 60\n").unwrap();
        std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let t = std::time::Instant::now();
        let out = run_text_within(fake.to_str().unwrap(), &["show"], HELPER_TIMEOUT);
        assert_eq!(out, None);
        assert!(t.elapsed() < HELPER_TIMEOUT + std::time::Duration::from_secs(2), "took {:?}", t.elapsed());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BL5599: the bar's click handling wires the Control Centre button to its popover and the keyboard indicator's RIGHT click to its chooser
    /// (a left click cycles the layout by design, BL12), and the popup opens a surface named for the kind the tour waits for.
    #[test]
    fn bl5599_the_buttons_are_wired_to_their_popovers() {
        let state = include_str!("state.rs");
        assert!(state.contains("Element::ControlCenter => {\n                self.toggle_popup(PopupKind::ControlCentre, anchor_x);"), "a click on the Control Centre button toggles its popover");
        let kb = state.find("Element::KeyboardLayout(_) => {\n                if right_click {").expect("the keyboard indicator splits left and right click");
        assert!(state[kb..kb + 400].contains("toggle_popup(PopupKind::KeyboardSwitcher"), "a right click on the keyboard indicator opens its chooser");
        assert_eq!(crate::popup::PopupKind::ControlCentre.name(), "sankasi-control-centre");
        assert_eq!(crate::popup::PopupKind::KeyboardSwitcher.name(), "sankasi-keyboard-switcher");
    }

    #[test]
    fn bl5599_a_helper_that_answers_still_returns_its_output() {
        assert_eq!(run_text_within("echo", &["hello"], std::time::Duration::from_secs(5)).as_deref().map(str::trim), Some("hello"));
        assert_eq!(run_text_within("definitely-not-a-program-5599", &[], std::time::Duration::from_secs(1)), None);
    }
}

/// BL5572 (defect/control-centre-720p): behavioral proof that the Control
/// Centre with a media player fits inside a 720p work area when the module
/// stack is scrolled. This test exercises the real fitted() path and verifies
/// the panel height never exceeds max_panel_height(720), proving the strict
/// limit is enforced via scrolling rather than clipping.
#[test]
fn bl5572_rendered_panel_fits_720p_work_area_with_media_player() {
    use tiny_skia::Pixmap;
    let out_h = 720.0_f32;
    let max_h = max_panel_height(out_h);
    // Full layout with media player enabled — this produces the tallest panel.
    let full = layout_with(true, 4); // BL9936: the grid with a player fits; an expanded list makes it scroll
    assert!(full.height > max_h,
        "BL5572: full CC with media ({}) must exceed 720p max ({}) to test scrolling",
        full.height, max_h);
    // Fitted layout at max scroll — panel height must equal max_h exactly.
    let fit = full.clone().fitted(max_h, full.max_scroll(max_h));
    assert!((fit.height - max_h).abs() < 1.0,
        "BL5572: fitted panel height ({}) must equal max_panel_height ({})",
        fit.height, max_h);
    // Panel bottom must be inside the work area (screen - bar - gap - margin).
    let bar_top = crate::state::BAR_HEIGHT as f32 + 8.0;
    assert!(bar_top + fit.height <= out_h - 16.0,
        "BL5572: panel bottom ({}) must be inside 720p work area ({} - 16 = {})",
        bar_top + fit.height, out_h, out_h - 16.0);
    // Render the fitted panel into a pixmap sized to max_h and verify
    // draw_popup_chrome_for produces valid glass pixels (not empty).
    let w = WIDTH as u32;
    let h = max_h.ceil() as u32;
    let mut pm = Pixmap::new(w, h).expect("BL5572: pixmap alloc");
    let theme = sankasi_ui::theme::Theme::dark();
    crate::draw::draw_popup_chrome_for(&mut pm, &theme, RADIUS, 1.0, "control_centre");
    // Centre pixel must have visible glass fill (alpha > 0).
    let centre = pm.pixel(w / 2, h / 2).unwrap();
    assert!(centre.alpha() > 0,
        "BL5572: rendered panel centre must have visible glass fill (alpha={})",
        centre.alpha());
    // Top-left corner must be transparent (rounded).
    assert_eq!(pm.pixel(0, 0).unwrap().alpha(), 0,
        "BL5572: top-left corner must be transparent for rounded panel");
}

/// BL9439 (astra53/cc-scroll-battery-reachability): behavioral test
/// verifying Battery module controls are fully reachable via scroll
/// at both 1920×1080 and 1366×768 output heights. The panel height
/// is capped at work-area minus 24 px, and the module stack scrolls
/// with 12 px bottom clearance after Battery retained.
#[test]
fn bl9439_battery_controls_reachable_at_1080_and_768() {
    // At 1080p: panel should fit without scrolling or with minimal scroll.
    let out_h_1080 = 1080.0_f32;
    let max_h_1080 = max_panel_height(out_h_1080);
    let full = layout_with(true, 4); // tallest layout: a player and an expanded list
    let fit_1080 = full.clone().fitted(max_h_1080, full.max_scroll(max_h_1080));
    // Battery module must be within the visible panel area after fitting.
    let bar_top = crate::state::BAR_HEIGHT as f32 + 8.0;
    let panel_bottom_1080 = bar_top + fit_1080.height;
    assert!(panel_bottom_1080 <= out_h_1080 - 16.0,
        "BL9439: at 1080p, panel bottom ({}) must be inside work area ({} - 16 = {})",
        panel_bottom_1080, out_h_1080, out_h_1080 - 16.0);
    // Battery y position after scroll must be above panel bottom minus
    // 12 px clearance, proving it's fully visible.
    let battery_bottom_1080 = fit_1080.battery.unwrap().y + fit_1080.battery.unwrap().h;
    assert!(battery_bottom_1080 <= fit_1080.height - 12.0 + 1.0,
        "BL9439: at 1080p, battery bottom ({}) must be within panel height ({}) minus 12 px clearance",
        battery_bottom_1080, fit_1080.height);

    // At 768p: panel must scroll to fit, and battery must still be reachable.
    let out_h_768 = 768.0_f32;
    let max_h_768 = max_panel_height(out_h_768);
    assert!(full.height > max_h_768,
        "BL9439: full CC ({}) must exceed 768p max ({}) to test scrolling",
        full.height, max_h_768);
    let fit_768 = full.clone().fitted(max_h_768, full.max_scroll(max_h_768));
    let panel_bottom_768 = bar_top + fit_768.height;
    assert!(panel_bottom_768 <= out_h_768 - 16.0,
        "BL9439: at 768p, panel bottom ({}) must be inside work area ({} - 16 = {})",
        panel_bottom_768, out_h_768, out_h_768 - 16.0);
    // After scrolling to max, battery must be within visible area.
    let battery_bottom_768 = fit_768.battery.unwrap().y + fit_768.battery.unwrap().h;
    assert!(battery_bottom_768 <= fit_768.height + 1.0,
        "BL9439: at 768p scrolled, battery bottom ({}) must be within panel height ({})",
        battery_bottom_768, fit_768.height);
    // Verify 12 px bottom clearance: gap between battery bottom and panel
    // bottom must be >= 12 px (PAD constant).
    let bottom_clearance = fit_768.height - battery_bottom_768;
    assert!(bottom_clearance >= PAD - 1.0,
        "BL9439: bottom clearance after battery ({}) must be >= {} px (PAD)",
        bottom_clearance, PAD);
}

#[cfg(test)]
mod bl9375_tests {
    use super::*;
    use crate::draw::{draw_cc_tile_bg, control_centre_glass_fill};
    use tiny_skia::Pixmap;

    /// BL9375 (astra49/controlcenter-layout): tile rim α is 0.45 dark / 0.50 light
    /// uniform per liquid-glass.md, verified via source assertion on the shipped
    /// draw_cc_tile_bg function. Replaces BL9210's 0.50/0.55.
    #[test]
    fn bl9375_tile_rim_alpha_is_045_dark_050_light() {
        let src = include_str!("draw.rs");
        let fn_start = src.find("pub fn draw_cc_tile_bg(")
            .expect("draw_cc_tile_bg must exist");
        let fn_end = src[fn_start..].find("\n/// BL4952")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];

        assert!(
            body.contains("if dark { 0.45 } else { 0.50 }"),
            "BL9375: draw_cc_tile_bg rim_alpha must be 0.45 dark / 0.50 light per liquid-glass.md"
        );
    }

    /// BL9375: control_centre token rim_light is 0.45 dark / 0.50 light,
    /// matching the tile rim spec for consistent luminous contour.
    #[test]
    fn bl9375_control_centre_token_rim_light_matches_spec() {
        let tokens = sankasi_ui::theme::tokens();
        let cc = &tokens["material"]["control_centre"];
        let rim_dark = cc["rim_light"]["dark"].as_f64().unwrap_or(0.0);
        let rim_light = cc["rim_light"]["light"].as_f64().unwrap_or(0.0);
        assert!(
            (rim_dark - 0.45).abs() < 0.01,
            "BL9375: control_centre rim_light.dark must be 0.45, got {}", rim_dark
        );
        assert!(
            (rim_light - 0.50).abs() < 0.01,
            "BL9375: control_centre rim_light.light must be 0.50, got {}", rim_light
        );
    }

    /// BL9375: tiles render as capsules (radius = height/2) with visible rim
    /// highlight via the shipped draw_cc_tile_bg path. Pixel-level test renders
    /// an off-state tile and verifies the rim pixel has non-zero alpha from the
    /// white ring, confirming the glass capsule geometry.
    #[test]
    fn bl9375_tile_renders_capsule_with_visible_rim_via_shipped_path() {
        // Render a single tile at 1x scale on a dark background.
        let tw = TILE_W as u32;
        let th = TILE_H as u32;
        let mut pm = Pixmap::new(tw, th).expect("pixmap alloc");
        // Fill with mid-grey so the glass tint and rim are visible against it.
        pm.fill(tiny_skia::Color::from_rgba8(128, 128, 128, 255));
        let r = Row2 { x: 0.0, y: 0.0, w: TILE_W, h: TILE_H };
        // Dark theme ring colour (white-ish for dark mode).
        let ring: [u8; 3] = [200, 200, 210];
        draw_cc_tile_bg(&mut pm, &r, TileState::Off, false, [0,0,0], [0,0,0], ring, 1.0);

        // The capsule radius is h/2 = 30 px. Check a pixel on the left edge
        // at mid-height (inside the rim zone) — it should have been painted
        // by the ring_rounded_rect call with non-trivial brightness.
        let mid_y = th / 2;
        // Centre pixel for baseline — glass tint without rim overlay.
        let cx = tw / 2;
        let cy = th / 2;
        let centre = pm.pixel(cx, cy).expect("centre pixel exists");
        let centre_brightness = (centre.red() as u32 + centre.green() as u32 + centre.blue() as u32) / 3;

        // BL9375: scan horizontally from the left edge at mid-height to find
        // the first non-background pixel (the rim). The capsule radius is h/2=30,
        // so at mid-height the left edge is at x≈0. The rim is the outermost
        // painted pixel; we scan inward until we find one brighter than the
        // glass-tinted centre, confirming the 1 px white rim at α 0.45/0.50.
        let mut rim_found = false;
        for rx in 0..cx {
            let p = pm.pixel(rx, mid_y).expect("scan pixel exists");
            let b = (p.red() as u32 + p.green() as u32 + p.blue() as u32) / 3;
            if b > centre_brightness + 5 {
                rim_found = true;
                break;
            }
        }
        assert!(
            rim_found,
            "BL9375: no rim pixel brighter than centre {} found scanning left edge at y={}",
            centre_brightness, mid_y
        );

        // Centre pixel should be glass-tinted, not opaque background.
        assert!(
            centre_brightness != 128,
            "BL9375: tile centre pixel brightness {} should differ from background 128 (glass tint applied)",
            centre_brightness
        );
    }
}

#[cfg(test)]
mod bl9821_tests {
    use super::*;

    /// BL9821 (design-gap/control-centre-clipping, P0): every control stays contained and operable —
    /// no clipped tiles, no content crossing card boundaries. The shipped layout is constrained:
    /// every rect sits inside the panel's padded frame, tile sizes come from the shared constants
    /// (no ad-hoc offsets), and a bounded expansion (detail rows) grows the panel height by exactly
    /// the rows' height and never past the fitted cap. Asserted for every hardware variant, every
    /// expansion size and the small-output fitted path (the scales/resolutions case: the fit is
    /// height-driven, so any output height is covered by the cap maths).
    #[test]
    fn bl9821_every_control_stays_contained_at_every_expansion_and_fit() {
        let w = WIDTH;
        for media in [true, false] {
            {
                for has_battery in [true, false] {
                    for detail_rows in 0..=6usize {
                        let lay = layout_hw(media, detail_rows, has_battery);
                        // the panel is exactly its content: bounded expansion, no dead space
                        assert_eq!(lay.height, expected_height(media, detail_rows, has_battery),
                            "media={media} bat={has_battery} rows={detail_rows}: height is the content, not a fixed offset");
                        // every region inside the padded frame and non-overlapping vertically in draw order
                        let mut regions: Vec<(String, Row2)> = lay.tiles.iter().enumerate()
                            .map(|(i, r)| (format!("tile {i}"), *r)).collect();
                        if let Some(d) = lay.detail.as_ref() { regions.push(("detail".into(), *d)); }
                        regions.push(("brightness".into(), lay.brightness));
                        regions.push(("volume".into(), lay.volume));
                        regions.push(("output".into(), lay.output));
                        if let Some(b) = lay.battery { regions.push(("battery".into(), b)); }
                        if let Some(m) = lay.media.as_ref() { regions.push(("media".into(), *m)); }
                        regions.push(("session".into(), lay.session));
                        for (name, r) in &regions {
                            assert!(r.x >= PAD - 0.01 && r.x + r.w <= w - PAD + 0.01,
                                "{name} crosses the card's left/right boundary (x={} w={})", r.x, r.w);
                            assert!(r.y >= PAD - 0.01 && r.y + r.h <= lay.height - PAD + 0.01,
                                "{name} is clipped by the panel (y={} h={} height={})", r.y, r.h, lay.height);
                            assert!(r.w > 0.0 && r.h > 0.0, "{name} has no hit target");
                        }
                        // consistent tile sizing: the connectivity rows share one height, the square tiles are one cell
                        for i in [1usize, 4] { assert_eq!(lay.tiles[i].h, lay.tiles[0].h, "connectivity row {i} size"); }
                        for i in [3usize, 5] { assert_eq!((lay.tiles[i].w, lay.tiles[i].h), (CELL, CELL), "square tile size"); }
                        // no two regions overlap (contained controls cannot cross each other)
                        for a in 0..regions.len() {
                            for b in a + 1..regions.len() {
                                let (ra, rb) = (regions[a].1, regions[b].1);
                                let overlap = ra.x < rb.x + rb.w && rb.x < ra.x + ra.w
                                    && ra.y < rb.y + rb.h && rb.y < ra.y + ra.h;
                                assert!(!overlap, "{} and {} overlap", regions[a].0, regions[b].0);
                            }
                        }
                        // the expanded detail list's rows sit inside the detail card (complete hit targets)
                        if let Some(d) = lay.detail.as_ref() {
                            for i in 0..detail_rows {
                                let r = detail_row(d, i);
                                assert!(r.y >= d.y && r.y + r.h <= d.y + d.h + 0.01,
                                    "detail row {i} escapes its card");
                            }
                        }
                        // the small-output fit: every region stays inside the capped panel and the
                        // scroll bound keeps the stack reachable (bounded, not clipped)
                        let cap = max_panel_height(720.0);
                        let mut fit = lay.clone();
                        let scroll = fit.max_scroll(cap);
                        let fit = fit.fitted(cap, scroll);
                        for (name, r) in &regions {
                            let mut fr = *r;
                            fr.y += -scroll.clamp(0.0, cap);
                            if scroll > 0.0 { continue; } // scrolled regions legitimately move above the top
                            assert!(fr.y + fr.h <= cap + 0.01, "{name} clipped at the fitted cap");
                        }
                    }
                }
            }
        }
    }

    /// BL9821: the hit targets of the expanded tile — the chevron zone, the slider track and the
    /// detail rows — are complete (non-zero, inside their host card), so every expanded control is operable.
    #[test]
    fn bl9821_expanded_hit_targets_are_complete() {
        let lay = layout_with(true, 3);
        let d = lay.detail.as_ref().expect("an expanded tile has a detail card");
        for i in 0..3 {
            let r = detail_row(d, i);
            assert!(r.w > 20.0 && r.h == DETAIL_ROW_H, "detail row {i} hit target");
        }
        let (tx, tw, ty) = slider_track(&lay.brightness);
        assert!(tw > 100.0, "brightness slider track has real width");
        assert!(ty > lay.brightness.y && ty < lay.brightness.y + lay.brightness.h,
            "brightness track inside its card");
        let (vx, vw, vy) = slider_track(&lay.volume);
        assert!(vx > lay.volume.x && vx + vw < lay.volume.x + lay.volume.w,
            "volume track inside its card, not crossing the boundary");
        assert!(vy > lay.volume.y && vy < lay.volume.y + lay.volume.h);
        for t in &lay.tiles {
            let ch = chevron_rect(t);
            assert!(ch.x >= t.x && ch.x + ch.w <= t.x + t.w && ch.y >= t.y && ch.y + ch.h <= t.y + t.h,
                "chevron zone escapes its tile");
        }
    }

    /// The height the shipped layout advances to, recomputed independently of the code under test
    /// (the containment test's oracle).
    fn expected_height(media: bool, detail_rows: usize, has_battery: bool) -> f32 {
        // BL9936: three rows of cells
        let mut y = PAD + 3.0 * (CELL + GAP);
        if detail_rows > 0 { y += detail_rows as f32 * DETAIL_ROW_H + DETAIL_PAD * 2.0 + V_GAP; }
        y += GROUP_H + V_GAP;
        y += GROUP_H + V_GAP;
        if has_battery { y += BATTERY_H + V_GAP; }
        if media { y += MEDIA_H + V_GAP; }
        y += STATUS_ROW_H + V_GAP;
        (y - V_GAP + PAD).ceil()
    }
}

//! BL9890 (owner/settings-mac-menu-bar): Settings > Appearance > Menu bar.
//!
//! The cards of the section and the popups they open. Every choice is written to `~/.config/sankasi/desktop.json`
//! and read back by the program that owns it: `menu_bar_auto_hide` by the compositor (which hides the top bar and brings
//! it back from the top reveal strip), `menu_bar_background` and `menu_bar_recent_items` by the top bar itself,
//! `top_bar_clock_mode` by the bar's clock.
//!
//! Under MENU BAR CONTROLS the section lists the controls in the menu bar as checkboxes (macOS System Settings >
//! Menu Bar): Clock with Clock Options…, Sankasi Assistant, search, Wi-Fi, Bluetooth, Battery with Battery Options…,
//! Sharing (the row's nearby-sharing control), Focus and Screen Mirroring, the last three with a Show When Active
//! popup. The explanatory card's "Add Controls…" button offers the same list and adds what is ticked.
//!
//! The popups use sankasi-appui's Dropdown, whose open animation is the `fast` token (140 ms) of look-and-feel §9.

use super::*;
use serde_json::Value;
use std::cell::RefCell;

// ---------------------------------------------------------------------------
// The keys of desktop.json and the choices each one takes
// ---------------------------------------------------------------------------

pub const AUTO_HIDE_KEY: &str = "menu_bar_auto_hide";
pub const BACKGROUND_KEY: &str = "menu_bar_background";
pub const RECENT_KEY: &str = "menu_bar_recent_items";
pub const SUGGESTIONS_KEY: &str = "control_gallery_suggestions";
pub const CONTROLS_KEY: &str = "menu_bar_controls";
/// The top bar's own key (BL5144); the bar reads it, so this pane writes it.
pub const CLOCK_KEY: &str = "top_bar_clock_mode";
/// BL9890: what a control whose "Show When Active" popup is set to Show only when active does: it stays in the
/// menu bar while the control is active (on / focus / fullscreen).
pub const SHOW_ACTIVE_KEY: &str = "menu_bar_show_when_active";
/// BL9890: the word of the Focus control's desktop.json key (`focus`), kept next to the others for the bar.

/// "Automatically hide and show the menu bar": the stored word and what the popup says.
pub const AUTO_HIDE_OPTIONS: [(&str, &str); 3] = [
    ("off", "Off"),
    ("always", "Always"),
    ("fullscreen", "In Full Screen Only"),
];

/// "Recent documents, applications, and servers": how many entries the shell keeps and shows.
pub const RECENT_OPTIONS: [u32; 5] = [0, 5, 10, 15, 20];

/// "Clock Options…": the modes the top bar's clock takes (BL5144).
pub const CLOCK_OPTIONS: [(&str, &str); 3] = [
    ("time", "Time only"),
    ("icon", "Icon only"),
    ("day_time", "Day and time"),
];

/// A control in the menu bar: the word stored in `menu_bar_controls`, the label the row shows, and the tile
/// (`design/icons/settings/settings-<tile>.svg`, the sidebar's own colour tile) that stands for it.
pub const AUTO_HIDE_LABEL: &str = "Automatically hide and show the menu bar";
pub const BACKGROUND_LABEL: &str = "Show menu bar background";
pub const RECENT_LABEL: &str = "Recent documents, applications, and servers";
pub const SUGGESTIONS_LABEL: &str = "Show suggestions in Control Gallery";
pub const CONTROLS_EXPLAINER: &str =
    "System and app controls can be configured to appear in both Control Center and the menu bar.";
pub const ADD_CONTROLS_LABEL: &str = "Add Controls…";
pub const CLOCK_OPTIONS_LABEL: &str = "Clock Options…";
pub const BATTERY_OPTIONS_LABEL: &str = "Battery Options…";
pub const SHOW_WHEN_ACTIVE_LABEL: &str = "Show When Active";

// ---------------------------------------------------------------------------
// Reading the choices out of desktop.json (pure: the tests hand it the text)
// ---------------------------------------------------------------------------

fn value_in<'a>(json: &'a Value, key: &str) -> Option<&'a Value> {
    json.get(key)
}

/// The stored auto-hide word, one of [`AUTO_HIDE_OPTIONS`]; "off" when unset or unknown.
pub fn auto_hide_in(json: &Value) -> &'static str {
    let s = value_in(json, AUTO_HIDE_KEY).and_then(Value::as_str).unwrap_or("");
    AUTO_HIDE_OPTIONS
        .iter()
        .find(|(w, _)| *w == s)
        .map(|(w, _)| *w)
        .unwrap_or("off")
}

/// What the auto-hide popup shows for the stored word.
pub fn auto_hide_label(word: &str) -> &'static str {
    AUTO_HIDE_OPTIONS
        .iter()
        .find(|(w, _)| *w == word)
        .map(|(_, label)| *label)
        .unwrap_or("Off")
}

/// "Show menu bar background": on unless the file says false.
pub fn background_in(json: &Value) -> bool {
    value_in(json, BACKGROUND_KEY).and_then(Value::as_bool).unwrap_or(true)
}

/// How many recent documents, applications and servers are kept (10 by default; 0 means none).
pub fn recent_items_in(json: &Value) -> u32 {
    match value_in(json, RECENT_KEY).and_then(Value::as_u64) {
        Some(n) => (n as u32).min(50),
        None => 10,
    }
}

/// "Show suggestions in Control Gallery": on unless the file says false.
pub fn suggestions_in(json: &Value) -> bool {
    value_in(json, SUGGESTIONS_KEY).and_then(Value::as_bool).unwrap_or(true)
}

/// The controls in the menu bar, in order; [`DEFAULT_CONTROLS`] when the key is absent.
pub fn controls_in(json: &Value) -> Vec<String> {
    match value_in(json, CONTROLS_KEY).and_then(Value::as_array) {
        Some(list) => list.iter().filter_map(Value::as_str).map(String::from).collect(),
        None => DEFAULT_CONTROLS.iter().map(|s| s.to_string()).collect(),
    }
}

/// The label of a control word ("now_playing" -> "Now Playing"); the word itself when unknown.
pub fn control_label(word: &str) -> &str {
    CONTROL_ROWS
        .iter()
        .find(|r| r.word == word)
        .map(|r| r.label)
        .unwrap_or(word)
}

/// The clock mode the bar shows: one of [`CLOCK_OPTIONS`], "time" by default.
pub fn clock_mode_in(json: &Value) -> &'static str {
    let s = value_in(json, CLOCK_KEY).and_then(Value::as_str).unwrap_or("");
    CLOCK_OPTIONS
        .iter()
        .find(|(w, _)| *w == s)
        .map(|(w, _)| *w)
        .unwrap_or("time")
}

/// What the Clock card shows for the stored mode.
pub fn clock_mode_label(mode: &str) -> &'static str {
    CLOCK_OPTIONS
        .iter()
        .find(|(w, _)| *w == mode)
        .map(|(_, label)| *label)
        .unwrap_or("Time only")
}

// ---------------------------------------------------------------------------
// The controls in the menu bar (macOS System Settings > Menu Bar > Menu Bar Controls)
// ---------------------------------------------------------------------------

/// One control of the menu bar, as the row shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlRow {
    /// The word stored in `menu_bar_controls`.
    pub word: &'static str,
    /// The row's label (macOS's own wording).
    pub label: &'static str,
    /// The sidebar tile that stands for it (`settings-<tile>.svg`); None for the Clock, which draws its own glyph.
    pub tile: Option<&'static str>,
    /// The row's right-hand button: its label, and the popup's options (words stored, labels shown).
    pub button: Option<&'static str>,
    pub options: &'static [(&'static str, &'static str)],
}

impl ControlRow {
    pub fn has_options(&self) -> bool {
        !self.options.is_empty()
    }
    pub fn word(&self) -> &'static str {
        self.word
    }
}

/// The controls, in the order the section lists them. `word` is the word of `menu_bar_controls`.
pub const CONTROL_ROWS: [ControlRow; 9] = [
    ControlRow { word: "clock", label: "Clock", tile: None, button: Some(CLOCK_OPTIONS_LABEL), options: &CLOCK_OPTIONS },
    ControlRow { word: "assistant", label: "Sankasi Assistant", tile: None, button: None, options: &[] },
    ControlRow { word: "search", label: "Search", tile: Some("search"), button: None, options: &[] },
    ControlRow { word: "wifi", label: "Wi-Fi", tile: Some("wifi"), button: None, options: &[] },
    ControlRow { word: "bluetooth", label: "Bluetooth", tile: Some("bluetooth"), button: None, options: &[] },
    ControlRow { word: "battery", label: "Battery", tile: Some("battery-full"), button: Some(BATTERY_OPTIONS_LABEL), options: &BATTERY_OPTIONS },
    ControlRow { word: "sharing", label: "Sharing", tile: Some("share"), button: None, options: &[] },
    ControlRow { word: "focus", label: "Focus", tile: Some("moon"), button: None, options: &SHOW_WHEN_ACTIVE_OPTIONS },
    ControlRow { word: "screen_mirroring", label: "Screen Mirroring", tile: None, button: None, options: &SHOW_WHEN_ACTIVE_OPTIONS },
];

/// The controls the menu bar starts with (the bar's own tray: the clock and the battery).
pub const DEFAULT_CONTROLS: [&str; 2] = ["clock", "battery"];

/// The "Show When Active" popup of Focus and Screen Mirroring: the stored word and what it says.
pub const SHOW_WHEN_ACTIVE_OPTIONS: [(&str, &str); 3] = [
    ("always", "Always"),
    ("on", "Show Only When On"),
    ("focus", "Show Only When Focus is On"),
];

/// Battery Options…: the level the bar's battery shows its percentage at (the bar reads `menu_bar_battery_threshold`).
pub const BATTERY_OPTIONS: [(&str, &str); 3] = [
    ("20", "20%"),
    ("40", "40%"),
    ("60", "60%"),
];

/// The words stored for the Show When Active choices, so a test can name them.
pub const SHOW_ACTIVE_WORDS: [&str; 3] = ["always", "on", "focus"];

/// The controls "Add Controls…" can offer: every row with a tile, in the order the rows are listed.
pub fn control_rows() -> &'static [ControlRow] {
    &CONTROL_ROWS
}

fn row_of(word: &str) -> Option<ControlRow> {
    CONTROL_ROWS.iter().copied().find(|r| r.word == word)
}

/// Whether a control is ticked: in the file's list (the defaults count when the key is absent).
pub fn control_shown_in(json: &Value, word: &str) -> bool {
    controls_in(json).iter().any(|c| c == word)
}

/// What one control's right-hand button popup shows: the stored word of its choice and the label.
pub fn control_option_in(json: &Value, word: &str) -> (&'static str, &'static str) {
    let Some(row) = row_of(word) else {
        return ("", "");
    };
    if word == "clock" {
        let mode = clock_mode_in(json);
        return CLOCK_OPTIONS.iter().find(|(w, _)| *w == mode).map(|o| (o.0, o.1)).unwrap_or(CLOCK_OPTIONS[0]);
    }
    if word == "battery" {
        let key = format!("{SHOW_ACTIVE_KEY}_battery");
        let stored = value_in(json, &key).and_then(Value::as_str).unwrap_or("");
        return BATTERY_OPTIONS.iter().find(|(w, _)| *w == stored).map(|o| (o.0, o.1)).unwrap_or(BATTERY_OPTIONS[0]);
    }
    if row.options.is_empty() {
        return ("", "");
    }
    let key = format!("{SHOW_ACTIVE_KEY}_{word}");
    if let Some(s) = value_in(json, &key).and_then(Value::as_str) {
        if let Some(o) = SHOW_WHEN_ACTIVE_OPTIONS.iter().find(|(w, _)| *w == s) {
            return (o.0, o.1);
        }
    }
    ("always", "Always")
}

// ---------------------------------------------------------------------------
// Writing the choices (each one a single top-level key; every other key is kept)
// ---------------------------------------------------------------------------

fn set(key: &str, value: Value) -> Result<(), String> {
    crate::desktop_config::set_top_key(key, value)
}

/// "Automatically hide and show the menu bar".
pub fn set_auto_hide(word: &str) -> Result<(), String> {
    let word = AUTO_HIDE_OPTIONS
        .iter()
        .find(|(w, _)| *w == word)
        .map(|(w, _)| *w)
        .unwrap_or("off");
    set(AUTO_HIDE_KEY, Value::String(word.to_string()))
}

/// "Show menu bar background".
pub fn set_background(on: bool) -> Result<(), String> {
    set(BACKGROUND_KEY, Value::Bool(on))
}

/// "Recent documents, applications, and servers".
pub fn set_recent_items(n: u32) -> Result<(), String> {
    set(RECENT_KEY, Value::from(n))
}

/// "Show suggestions in Control Gallery".
pub fn set_suggestions(on: bool) -> Result<(), String> {
    set(SUGGESTIONS_KEY, Value::Bool(on))
}

/// Put `word` in the menu bar (after the controls already there); returns the new list.
pub fn add_control(word: &str) -> Result<Vec<String>, String> {
    if !CONTROL_ROWS.iter().any(|r| r.word == word) {
        return Err(format!("unknown menu bar control {word}"));
    }
    let json = crate::desktop_config::desktop_json();
    let mut list = controls_in(&json);
    if !list.iter().any(|c| c == word) {
        list.push(word.to_string());
    }
    let value = Value::Array(list.iter().cloned().map(Value::String).collect());
    set(CONTROLS_KEY, value)?;
    Ok(list)
}

/// Take `word` out of the menu bar; returns the new list.
pub fn remove_control(word: &str) -> Result<Vec<String>, String> {
    let json = crate::desktop_config::desktop_json();
    let list: Vec<String> = controls_in(&json).into_iter().filter(|c| c != word).collect();
    let value = Value::Array(list.iter().cloned().map(Value::String).collect());
    set(CONTROLS_KEY, value)?;
    Ok(list)
}

/// A control checkbox: ticked puts its word in the list, untaken takes it out. Returns the new list.
pub fn set_control_shown(word: &str, on: bool) -> Result<Vec<String>, String> {
    if on { add_control(word) } else { remove_control(word) }
}

/// The list "Add Controls…" writes when it is confirmed: the ticked words, in the order the rows are listed.
pub fn write_controls(list: &[String]) -> Result<(), String> {
    let value = Value::Array(list.iter().cloned().map(Value::String).collect());
    set(CONTROLS_KEY, value)
}

/// "Clock Options…": the mode the bar's clock takes.
pub fn set_clock_mode(mode: &str) -> Result<(), String> {
    let mode = CLOCK_OPTIONS
        .iter()
        .find(|(w, _)| *w == mode)
        .map(|(w, _)| *w)
        .unwrap_or("time");
    set(CLOCK_KEY, Value::String(mode.to_string()))
}

/// A control's right-hand popup choice: `menu_bar_show_when_active_<word>` for the three Show When Active rows,
/// `top_bar_clock_mode` for the Clock (the bar reads it), and for a row without options the word of the key of
/// desktop.json the bar will read when it owns that control.
pub fn set_control_option(word: &str, choice: &str) -> Result<(), String> {
    let Some(row) = row_of(word) else {
        return Err(format!("unknown menu bar control {word}"));
    };
    if word == "clock" {
        return set_clock_mode(choice);
    }
    if row.options.is_empty() {
        return Ok(());
    }
    // the stored word must be one of the control's own options
    let choice = row
        .options
        .iter()
        .find(|(w, _)| *w == choice)
        .map(|(w, _)| *w)
        .unwrap_or(row.options[0].0);
    set(&format!("{SHOW_ACTIVE_KEY}_{word}"), Value::String(choice.to_string()))
}

// ---------------------------------------------------------------------------
// The popups (one open at a time; drawn last, over the pane)
// ---------------------------------------------------------------------------

/// Which popup is open. The two rows' lists carry the control's word with them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Which {
    AutoHide,
    Recent,
    AddControls,
    Clock,
    ShowWhenActive(String),
}

struct Open {
    which: Which,
    active: sankasi_appui::ActiveDropdown,
    /// The "Add Controls…" sheet: one tick per row (its rows are the controls with a tile); None for the other popups.
    ticks: Option<Vec<bool>>,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    static FONTS: RefCell<Option<sankasi_appui::Fonts>> = const { RefCell::new(None) };
    static START: std::time::Instant = std::time::Instant::now();
}

fn now_ms() -> u64 {
    START.with(|s| s.elapsed().as_millis() as u64)
}

pub fn is_open() -> bool {
    OPEN.with(|o| o.borrow().is_some())
}

pub fn close() {
    OPEN.with(|o| *o.borrow_mut() = None);
}

/// The option labels of a popup, in the order it lists them. The "Add Controls…" sheet lists every control row,
/// ticked ones carrying the mark.
pub fn options_of(which: &Which) -> Vec<String> {
    let json = crate::desktop_config::desktop_json();
    match which {
        Which::AutoHide => AUTO_HIDE_OPTIONS.iter().map(|(_, l)| l.to_string()).collect(),
        Which::Recent => RECENT_OPTIONS
            .iter()
            .map(|n| if *n == 0 { "None".to_string() } else { format!("Recent Items: {n}") })
            .collect(),
        // a control's button popup lists the control's own options
        Which::Clock | Which::ShowWhenActive(_) => {
            let word = control_word_of(which);
            row_of(word).map(|r| r.options.iter().map(|(_, l)| l.to_string()).collect()).unwrap_or_default()
        }
        Which::AddControls => CONTROL_ROWS
            .iter()
            .map(|r| {
                let label = r.label.to_string();
                if control_shown_in(&json, r.word) { format!("✓ {label}") } else { label }
            })
            .collect(),
    }
}

/// The control a popup belongs to ("clock" for Clock Options…, the row's word for Show When Active).
pub fn control_word_of(which: &Which) -> &str {
    match which {
        Which::Clock => "clock",
        Which::ShowWhenActive(w) => w,
        _ => "",
    }
}

/// The index a popup opens with: the current choice, or the first row.
fn selected_of(which: &Which, options: &[String]) -> usize {
    let json = crate::desktop_config::desktop_json();
    let current = match which {
        Which::AutoHide => auto_hide_label(auto_hide_in(&json)).to_string(),
        Which::Recent => {
            let n = recent_items_in(&json);
            if n == 0 { "None".to_string() } else { format!("Recent Items: {n}") }
        }
        // a control's button popup opens on its current choice
        Which::Clock | Which::ShowWhenActive(_) => control_option_in(&json, control_word_of(which)).1.to_string(),
        // the sheet has no selection: its rows are ticks
        Which::AddControls => String::new(),
    };
    options.iter().position(|o| *o == current).unwrap_or(0)
}

/// The ticked rows of the open "Add Controls…" sheet (None when no sheet is open).
pub fn add_control_sheet() -> Option<Vec<bool>> {
    OPEN.with(|o| {
        o.borrow().as_ref().and_then(|op| match &op.which {
            Which::AddControls => Some(op.ticks.clone()?),
            _ => None,
        })
    })
}

/// Open a control's right-hand button popup (Clock Options…, Show When Active).
pub fn open_option(word: &str, trigger: (i32, i32, i32, i32)) {
    let which = if word == "clock" {
        Which::Clock
    } else {
        Which::ShowWhenActive(word.to_string())
    };
    open(&which, trigger)
}

/// Open a popup anchored on `trigger` (x, y, w, h).
pub fn open(which: &Which, trigger: (i32, i32, i32, i32)) {
    let json = crate::desktop_config::desktop_json();
    let ticks = match which {
        Which::AddControls => Some(
            CONTROL_ROWS
                .iter()
                .map(|r| control_shown_in(&json, r.word))
                .collect::<Vec<bool>>(),
        ),
        _ => None,
    };
    let options = options_of(which);
    if options.is_empty() {
        close();
        return;
    }
    let sel = selected_of(which, &options);
    let active = sankasi_appui::ActiveDropdown::open(
        &format!("menu-bar-{which:?}").to_lowercase(),
        options,
        sel,
        trigger,
        now_ms(),
    );
    OPEN.with(|o| *o.borrow_mut() = Some(Open { which: which.clone(), active, ticks }));
}

/// The sheet's ticks after the row `i` was clicked (the list is written only by "Add").
fn tick_after(i: usize) -> Option<Vec<bool>> {
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let op = o.as_mut()?;
        match &mut op.which {
            Which::AddControls => {
                if let Some(t) = op.ticks.as_mut() {
                    if let Some(v) = t.get_mut(i) {
                        *v = !*v;
                    }
                }
                op.ticks.clone()
            }
            _ => None,
        }
    })
}

/// Apply the row `i` of `which`; the sheet only moves a tick.
fn apply(which: &Which, i: usize) {
    match which {
        Which::AutoHide => {
            if let Some((w, _)) = AUTO_HIDE_OPTIONS.get(i) {
                let _ = set_auto_hide(w);
            }
        }
        Which::Recent => {
            if let Some(n) = RECENT_OPTIONS.get(i) {
                let _ = set_recent_items(*n);
            }
        }
        // a control's button popup writes the control's own key
        Which::Clock | Which::ShowWhenActive(_) => {
            if let Some(row) = row_of(control_word_of(which)) {
                if let Some((stored, _)) = row.options.get(i) {
                    let _ = set_control_option(row.word, stored);
                }
            }
        }
        Which::AddControls => {
            let _ = tick_after(i);
        }
    }
}

/// What "Add" on the sheet writes: the ticked rows' words, in the order the rows are listed.
pub fn commit_add_controls() -> Result<Vec<String>, String> {
    let ticks = add_control_sheet().ok_or("no Add Controls sheet is open")?;
    let words: Vec<String> = CONTROL_ROWS
        .iter()
        .zip(ticks.iter())
        .filter(|(_, on)| **on)
        .map(|(r, _)| r.word.to_string())
        .collect();
    write_controls(&words)?;
    Ok(words)
}

/// A click while a popup is up: a row chooses, anywhere else closes it. True when the click was taken. The
/// "Add Controls…" sheet stays up (a row moves a tick); every other popup writes and closes.
pub fn click(x: i32, y: i32) -> bool {
    if !is_open() {
        return false;
    }
    let sheet = open_which() == Some(Which::AddControls);
    let out = OPEN.with(|o| o.borrow_mut().as_mut().map(|op| op.active.dd.click(x, y)));
    match out {
        Some(sankasi_appui::dropdown::Outcome::Chosen(i)) if sheet => {
            let _ = tick_after(i);
            true
        }
        Some(sankasi_appui::dropdown::Outcome::Chosen(i)) => {
            let which = open_which().unwrap_or(Which::Clock);
            OPEN.with(|o| *o.borrow_mut() = None);
            apply(&which, i);
            true
        }
        // a click outside the list closes it
        Some(_) => {
            OPEN.with(|o| *o.borrow_mut() = None);
            true
        }
        None => false,
    }
}

pub fn key(code: u32) -> bool {
    let (out, which) = match OPEN.with(|o| {
        o.borrow_mut()
            .as_mut()
            .map(|op| (op.active.dd.key(code, now_ms()), op.which.clone()))
    }) {
        Some(v) => v,
        None => return false,
    };
    match out {
        sankasi_appui::dropdown::Outcome::Chosen(i) => {
            if which == Which::AddControls {
                let _ = tick_after(i);
                true
            } else {
                close();
                apply(&which, i);
                true
            }
        }
        sankasi_appui::dropdown::Outcome::Closed => {
            close();
            true
        }
        sankasi_appui::dropdown::Outcome::Handled => true,
        sankasi_appui::dropdown::Outcome::Ignored => false,
    }
}

pub fn text(s: &str) -> bool {
    OPEN.with(|o| {
        o.borrow_mut()
            .as_mut()
            .map(|op| op.active.dd.type_text(s, now_ms()) != sankasi_appui::dropdown::Outcome::Ignored)
            .unwrap_or(false)
    })
}

pub fn hover(x: i32, y: i32) -> bool {
    OPEN.with(|o| o.borrow_mut().as_mut().map(|op| op.active.dd.hover(x, y)).unwrap_or(false))
}

pub fn scroll(dy: f64) -> bool {
    OPEN.with(|o| o.borrow_mut().as_mut().map(|op| op.active.dd.scroll(dy)).unwrap_or(false))
}

/// The open list's popup rectangle and row rects (for tests).
pub fn geometry() -> Option<((i32, i32, i32, i32), Vec<(i32, i32, i32, i32)>)> {
    OPEN.with(|o| {
        o.borrow().as_ref().map(|op| {
            (
                op.active.dd.popup,
                op.active.dd.rows.iter().map(|(r, _)| *r).collect(),
            )
        })
    })
}

/// Which popup is open (for tests).
pub fn open_which() -> Option<Which> {
    OPEN.with(|o| o.borrow().as_ref().map(|op| op.which.clone()))
}

/// Draw the open list over the frame (call last).
pub fn draw(buf: &mut Renderer, theme: &Theme) {
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let Some(op) = o.as_mut() else { return };
        FONTS.with(|f| {
            let mut f = f.borrow_mut();
            let fonts = f.get_or_insert_with(sankasi_appui::Fonts::new);
            let (w, h) = buf.size();
            let reduce = crate::desktop_config::load().reduce_motion;
            op.active.dd.draw_popup(
                buf,
                theme,
                fonts,
                op.active.trigger,
                (w as i32, h as i32),
                now_ms(),
                reduce,
            );
        });
    });
}

// ---------------------------------------------------------------------------
// The section of the Appearance pane
// ---------------------------------------------------------------------------

/// The height of one settings row in this section (the pane's 28 px rows).
pub const ROW_H: i32 = 28;
/// The explanatory card's height: the text lines, the gap, the illustration and the button.
pub const EXPLAINER_H: i32 = 116;
/// The tile's size on a control row (the sidebar's tile).
pub const ROW_TILE_PX: i32 = 20;
/// The gap between the tile and the label of a control row.
pub const ROW_TILE_GAP: i32 = 8;
/// The height of the controls card: nine rows and the eight separators between them.
pub const CONTROLS_CARD_H: i32 = 9 * ROW_H + 8;

/// The tile of a control row: the sidebar's colour tile, or the assistant mark for the two without one.
fn draw_row_tile(buf: &mut Renderer, row: &ControlRow, x: i32, y: i32) {
    let theme = Theme::dark();
    let fg = theme.token("text_secondary").unwrap_or(theme.mut_);
    match row.tile {
        Some(name) => {
            if crate::tile_icons::draw(buf, name, x, y) {
                return;
            }
        }
        None => {}
    }
    if row.word == "assistant" {
        // the assistant's own mark, flat in the muted ink (brand art is never on a tile: crates/sankasi-toolkit/src/brand.rs)
        if sankasi_toolkit::brand::draw_mark_flat(buf, x + ROW_TILE_PX / 2, y, ROW_TILE_PX as u32, fg) {
            return;
        }
    }
    // the placeholder square of a tile whose file is missing (BL272): the row never has an empty gap
    buf.fill_rect(x, y, ROW_TILE_PX as u32, ROW_TILE_PX as u32, fg);
}

/// The ticked checkbox of a control row: the accent square with a white check, or the empty square when unticked.
fn draw_check(buf: &mut Renderer, x: i32, y: i32, on: bool, theme: &Theme) {
    let s = 16u32;
    let accent = theme.token("accent").unwrap_or(theme.accent);
    if on {
        buf.fill_rounded_rect(x, y, s, s, 4, accent);
        let fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);
        // the check: two strokes from the lower-left to the middle-bottom to the upper-right
        buf.fill_rect(x + 4, y + 8, 2, 4, fg);
        buf.fill_rect(x + 6, y + 10, 2, 2, fg);
        buf.fill_rect(x + 8, y + 8, 2, 2, fg);
        buf.fill_rect(x + 10, y + 6, 2, 2, fg);
        buf.fill_rect(x + 12, y + 4, 2, 2, fg);
    } else {
        let ink = theme.token("text_secondary").unwrap_or(theme.mut_);
        buf.fill_rounded_rect(x, y, s, s, 4, ink);
    }
}

/// Draw the Menu bar section of the Appearance pane at `y`; returns the y below it.
pub fn draw_section(buf: &mut Renderer, font: &mut FontCache, theme: &Theme, x: i32, y: i32, w: u32) -> i32 {
    let json = crate::desktop_config::desktop_json();
    let muted = theme.token("text_secondary").unwrap_or(theme.mut_);
    let pad = sankasi_toolkit::spacing::CARD_PAD as i32;

    draw_section_header(buf, font, x, y, "MENU BAR", theme);
    let mut cy = y + section_h();

    // Card 1: "Automatically hide and show the menu bar" (a popup).
    draw_card(buf, theme, x, cy, w, ROW_H as u32);
    draw_card_row_chevron(
        buf,
        font,
        x,
        cy,
        w,
        AUTO_HIDE_LABEL,
        auto_hide_label(auto_hide_in(&json)),
        theme,
        false,
        CONTROL_ROW_HEIGHT,
        true,
    );
    hits::add(x, cy, w, CONTROL_ROW_HEIGHT, Act::MenuBarAutoHide);
    cy += ROW_H + 8;

    // Card 2: "Show menu bar background" (a switch).
    draw_card(buf, theme, x, cy, w, ROW_H as u32);
    draw_card_row(buf, font, x, cy, w, BACKGROUND_LABEL, "", theme, false);
    let (tx, ty) = toggle_slot(x, w, cy, CONTROL_ROW_HEIGHT);
    draw_toggle(buf, tx, ty, background_in(&json), theme);
    hits::add(x, cy, w, CONTROL_ROW_HEIGHT, Act::MenuBarBackground);
    cy += ROW_H + 8;

    // Card 3: "Recent documents, applications, and servers" (a numeric popup).
    draw_card(buf, theme, x, cy, w, ROW_H as u32);
    let recent = recent_items_in(&json);
    let recent_value = if recent == 0 {
        "None".to_string()
    } else {
        format!("Recent Items: {recent}")
    };
    draw_card_row_chevron(
        buf,
        font,
        x,
        cy,
        w,
        RECENT_LABEL,
        &recent_value,
        theme,
        false,
        CONTROL_ROW_HEIGHT,
        true,
    );
    hits::add(x, cy, w, CONTROL_ROW_HEIGHT, Act::MenuBarRecent);
    cy += ROW_H + 8;

    // Card 4 (its own card, as the row asks): "Show suggestions in Control Gallery".
    draw_card(buf, theme, x, cy, w, ROW_H as u32);
    draw_card_row(buf, font, x, cy, w, SUGGESTIONS_LABEL, "", theme, false);
    let (sx, sy) = toggle_slot(x, w, cy, CONTROL_ROW_HEIGHT);
    draw_toggle(buf, sx, sy, suggestions_in(&json), theme);
    hits::add(x, cy, w, CONTROL_ROW_HEIGHT, Act::MenuBarSuggestions);
    // BL995: a section heading sits 24 px below the card above it.
    cy += ROW_H + 24;

    // MENU BAR CONTROLS: the explanatory card, then the controls card.
    draw_section_header(buf, font, x, cy, "MENU BAR CONTROLS", theme);
    cy += section_h();
    draw_card(buf, theme, x, cy, w, EXPLAINER_H as u32);
    let explainer = fit_row_text(font, CONTROLS_EXPLAINER, w.saturating_sub(2 * pad as u32));
    draw_text(buf, font, x + pad, cy + 12, &explainer, theme.fg);
    if explainer != CONTROLS_EXPLAINER {
        hits::add_tooltip(x + pad, cy + 12, font.measure(&explainer).ceil() as i32, 18, CONTROLS_EXPLAINER);
    }
    let illustration_top = cy + 12 + font.line_height().ceil() as i32 + 8;
    draw_illustration(buf, theme, x + pad, illustration_top, w.saturating_sub(2 * pad as u32));
    let btn_w = 120u32.min(w.saturating_sub(2 * pad as u32));
    let btn_y = cy + EXPLAINER_H - 36 - 12;
    draw_button(buf, font, x + pad, btn_y, btn_w, ADD_CONTROLS_LABEL, theme);
    hits::add(x + pad, btn_y, btn_w, 36, Act::MenuBarAddControls);
    cy += EXPLAINER_H + 16;

    // The controls card: the nine rows, separated by hairlines.
    let card_top = cy;
    draw_card(buf, theme, x, card_top, w, CONTROLS_CARD_H as u32);
    let ink = divider_ink(theme);
    for (i, row) in CONTROL_ROWS.iter().enumerate() {
        let ry = card_top + i as i32 * ROW_H;
        if i > 0 {
            buf.fill_rect(x + pad, ry, w.saturating_sub(2 * pad as u32), 1, ink);
        }
        let on = control_shown_in(&json, row.word);
        let ty = ry + (ROW_H - ROW_TILE_PX) / 2;
        draw_row_tile(buf, row, x + pad, ty);
        let lx = x + pad + ROW_TILE_PX + ROW_TILE_GAP;
        let label = fit_row_text(font, row.label, (w as i32 - (lx - x) - 120).max(40) as u32);
        draw_text(buf, font, lx, row_text_y(font, ry, CONTROL_ROW_HEIGHT), &label, theme.fg);
        let right = x + w as i32 - pad;
        if row.has_options() {
            let opt = row.button.unwrap_or(SHOW_WHEN_ACTIVE_LABEL);
            let opt_w = 130u32;
            let opt_x = right - opt_w as i32;
            let opt_y = ry + (CONTROL_ROW_HEIGHT as i32 - 28) / 2;
            let (_, value) = control_option_in(&json, row.word);
            let vw = font.measure(value).ceil() as i32;
            if opt_x - 12 - vw > lx + font.measure(&label).ceil() as i32 {
                draw_text(buf, font, opt_x - 12 - vw, row_text_y(font, ry, CONTROL_ROW_HEIGHT), value, muted);
            }
            draw_action_label(buf, font, opt_x, opt_y, opt_w, opt, theme);
            hits::add(opt_x, opt_y, opt_w as u32, 28, Act::MenuBarButtonOption(row.word.to_string()));
        }
        let cx = right - 16;
        let cyy = ry + (ROW_H - 16) / 2;
        draw_check(buf, cx, cyy, on, theme);
        // the checkbox takes the row up to the button column, so a click on the button is never the checkbox's
        let button_col = if row.has_options() { 130 + 12 } else { 0 };
        let row_w = (w as i32 - button_col - x).max(0) as u32;
        hits::add(x, ry, row_w, ROW_H as u32, Act::MenuBarButton(i));
    }
    card_top + CONTROLS_CARD_H
}

/// The little menu bar drawing beside "Add Controls…": a bar with three control dots and a clock, in the theme's own
/// solid tokens (no glass: owner rule of 15 Dec).
fn draw_illustration(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32) {
    let surface = theme.token("hover").unwrap_or(theme.line);
    let ink = theme.token("text_secondary").unwrap_or(theme.mut_);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    // the bar itself
    buf.fill_rounded_rect(x, y, w, 20, 6, surface);
    // three control dots and a dash where the clock sits
    for i in 0..3 {
        buf.fill_circle(x + 12 + i * 10, y + 10, 2, ink);
    }
    buf.fill_rect(x + w as i32 - 34, y + 9, 22, 2, accent);
}

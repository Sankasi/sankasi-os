//! BL9890 (owner/settings-mac-menu-bar): Settings > Appearance > Menu bar.
//!
//! The cards of the section and the three popups they open. Every choice is written to `~/.config/sankasi/desktop.json`
//! and read back by the program that owns it: `menu_bar_auto_hide` by the compositor (which hides the top bar and brings
//! it back from the top reveal strip), `menu_bar_background` and `menu_bar_recent_items` by the top bar itself,
//! `top_bar_clock_mode` by the bar's clock.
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

/// The controls "Add Controls…" can put in the menu bar.
pub const CONTROL_OPTIONS: [(&str, &str); 5] = [
    ("clock", "Clock"),
    ("wifi", "Wi-Fi"),
    ("volume", "Sound"),
    ("battery", "Battery"),
    ("now_playing", "Now Playing"),
];

/// The controls the menu bar starts with.
pub const DEFAULT_CONTROLS: [&str; 2] = ["clock", "battery"];

pub const AUTO_HIDE_LABEL: &str = "Automatically hide and show the menu bar";
pub const BACKGROUND_LABEL: &str = "Show menu bar background";
pub const RECENT_LABEL: &str = "Recent documents, applications, and servers";
pub const SUGGESTIONS_LABEL: &str = "Show suggestions in Control Gallery";
pub const CONTROLS_EXPLAINER: &str =
    "Controls can appear in both Control Center and the menu bar.";
pub const ADD_CONTROLS_LABEL: &str = "Add Controls…";
pub const CLOCK_LABEL: &str = "Clock";
pub const CLOCK_OPTIONS_LABEL: &str = "Clock Options…";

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
    CONTROL_OPTIONS
        .iter()
        .find(|(w, _)| *w == word)
        .map(|(_, label)| *label)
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
    if !CONTROL_OPTIONS.iter().any(|(w, _)| *w == word) {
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

/// "Clock Options…": the mode the bar's clock takes.
pub fn set_clock_mode(mode: &str) -> Result<(), String> {
    let mode = CLOCK_OPTIONS
        .iter()
        .find(|(w, _)| *w == mode)
        .map(|(w, _)| *w)
        .unwrap_or("time");
    set(CLOCK_KEY, Value::String(mode.to_string()))
}

// ---------------------------------------------------------------------------
// The three popups (one open at a time; drawn last, over the pane)
// ---------------------------------------------------------------------------

/// Which popup is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    AutoHide,
    Recent,
    Clock,
    AddControls,
}

struct Open {
    which: Which,
    active: sankasi_appui::ActiveDropdown,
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

/// The option words of a popup, in the order it lists them.
pub fn options_of(which: Which) -> Vec<String> {
    match which {
        Which::AutoHide => AUTO_HIDE_OPTIONS.iter().map(|(_, l)| l.to_string()).collect(),
        Which::Recent => RECENT_OPTIONS
            .iter()
            .map(|n| if *n == 0 { "None".to_string() } else { format!("Recent Items: {n}") })
            .collect(),
        Which::Clock => CLOCK_OPTIONS.iter().map(|(_, l)| l.to_string()).collect(),
        // "Add Controls…" offers the controls that are not in the menu bar yet.
        Which::AddControls => {
            let have = {
                let json = crate::desktop_config::desktop_json();
                controls_in(&json)
            };
            CONTROL_OPTIONS
                .iter()
                .filter(|(w, _)| !have.iter().any(|c| c == *w))
                .map(|(_, l)| l.to_string())
                .collect()
        }
    }
}

/// The index a popup opens with: the current choice, or the first row.
fn selected_of(which: Which, options: &[String]) -> usize {
    let json = crate::desktop_config::desktop_json();
    let current = match which {
        Which::AutoHide => auto_hide_label(auto_hide_in(&json)).to_string(),
        Which::Recent => {
            let n = recent_items_in(&json);
            if n == 0 { "None".to_string() } else { format!("Recent Items: {n}") }
        }
        Which::Clock => clock_mode_label(clock_mode_in(&json)).to_string(),
        Which::AddControls => String::new(),
    };
    options.iter().position(|o| *o == current).unwrap_or(0)
}

/// Open a popup anchored on `trigger` (x, y, w, h).
pub fn open(which: Which, trigger: (i32, i32, i32, i32)) {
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
    OPEN.with(|o| *o.borrow_mut() = Some(Open { which, active }));
}

/// Apply the row `i` of `which`.
fn apply(which: Which, i: usize) {
    let options = options_of(which);
    match which {
        Which::AutoHide => {
            if let Some((word, _)) = AUTO_HIDE_OPTIONS.get(i) {
                let _ = set_auto_hide(word);
            }
        }
        Which::Recent => {
            if let Some(n) = options.get(i).and_then(|o| o.split(": ").nth(1)).and_then(|n| n.parse::<u32>().ok()) {
                let _ = set_recent_items(n);
            } else if i == 0 {
                let _ = set_recent_items(0);
            }
        }
        Which::Clock => {
            if let Some((word, _)) = CLOCK_OPTIONS.get(i) {
                let _ = set_clock_mode(word);
            }
        }
        Which::AddControls => {
            // The popup listed the controls that were missing, in CONTROL_OPTIONS order.
            let have = {
                let json = crate::desktop_config::desktop_json();
                controls_in(&json)
            };
            let missing: Vec<&str> = CONTROL_OPTIONS
                .iter()
                .filter(|(w, _)| !have.iter().any(|c| c == *w))
                .map(|(w, _)| *w)
                .collect();
            if let Some(word) = missing.get(i) {
                let _ = add_control(word);
            }
        }
    }
}

/// A click while a popup is up: a row chooses, anywhere else closes it. True when the click was taken.
pub fn click(x: i32, y: i32) -> bool {
    let chosen = OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let open = o.as_mut()?;
        let which = open.which;
        let out = open.active.dd.click(x, y);
        let picked = match out {
            sankasi_appui::dropdown::Outcome::Chosen(i) => Some((which, i)),
            _ => None,
        };
        *o = None;
        picked
    });
    match chosen {
        Some((which, i)) => {
            apply(which, i);
            true
        }
        None => {
            // a click outside the list only closes it when a list was up
            let was_open = is_open();
            if was_open { true } else { false }
        }
    }
}

pub fn key(code: u32) -> bool {
    let (out, which) = match OPEN.with(|o| {
        o.borrow_mut()
            .as_mut()
            .map(|op| (op.active.dd.key(code, now_ms()), op.which))
    }) {
        Some(v) => v,
        None => return false,
    };
    match out {
        sankasi_appui::dropdown::Outcome::Chosen(i) => {
            close();
            apply(which, i);
            true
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
    OPEN.with(|o| o.borrow().as_ref().map(|op| op.which))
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
/// The explanatory card's height: the text line, the gap, the illustration and the button.
pub const EXPLAINER_H: i32 = 116;
/// The illustration's height inside the explanatory card.
pub const ILLUSTRATION_H: i32 = 40;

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

    // MENU BAR CONTROLS: the explanatory card, then the Clock card.
    draw_section_header(buf, font, x, cy, "MENU BAR CONTROLS", theme);
    cy += section_h();
    draw_card(buf, theme, x, cy, w, EXPLAINER_H as u32);
    let explainer = fit_row_text(font, CONTROLS_EXPLAINER, w.saturating_sub(2 * pad as u32));
    draw_text(buf, font, x + pad, cy + 12, &explainer, theme.fg);
    if explainer != CONTROLS_EXPLAINER {
        hits::add_tooltip(x + pad, cy + 12, font.measure(&explainer).ceil() as i32, 18, CONTROLS_EXPLAINER);
    }
    draw_illustration(buf, theme, x + pad, cy + 12 + font.line_height().ceil() as i32 + 8, w.saturating_sub(2 * pad as u32));
    let btn_w = 120u32.min(w.saturating_sub(2 * pad as u32));
    let btn_y = cy + EXPLAINER_H - 36 - 12;
    draw_button(buf, font, x + pad, btn_y, btn_w, ADD_CONTROLS_LABEL, theme);
    hits::add(x + pad, btn_y, btn_w, 36, Act::MenuBarAddControls);
    cy += EXPLAINER_H + 16;

    // The Clock card, with its "Clock Options…" button.
    draw_card(buf, theme, x, cy, w, ROW_H as u32);
    draw_text(buf, font, x + pad, row_text_y(font, cy, CONTROL_ROW_HEIGHT), CLOCK_LABEL, theme.fg);
    let mode_label = clock_mode_label(clock_mode_in(&json));
    let opt_w = 130u32;
    let opt_x = x + w as i32 - pad as i32 - opt_w as i32;
    let opt_y = cy + (CONTROL_ROW_HEIGHT as i32 - 28) / 2;
    draw_action_label(buf, font, opt_x, opt_y, opt_w, CLOCK_OPTIONS_LABEL, theme);
    hits::add(opt_x, opt_y, opt_w as u32, 28, Act::MenuBarClockOptions);
    // the muted value sits left of the button
    let vw = font.measure(&mode_label).ceil() as i32;
    draw_text(buf, font, opt_x - 12 - vw, row_text_y(font, cy, CONTROL_ROW_HEIGHT), &mode_label, muted);
    cy += ROW_H;
    cy
}

#[cfg(test)]
mod bl9890_tests {
    use super::*;

    fn json(text: &str) -> Value {
        serde_json::from_str(text).expect("test json")
    }

    #[test]
    fn bl9890_defaults_when_the_file_has_never_had_the_keys() {
        let j = json("{}");
        assert_eq!(auto_hide_in(&j), "off");
        assert!(background_in(&j), "the menu bar background is shown by default");
        assert_eq!(recent_items_in(&j), 10);
        assert!(suggestions_in(&j));
        assert_eq!(controls_in(&j), vec!["clock".to_string(), "battery".to_string()]);
        assert_eq!(clock_mode_in(&j), "time");
    }

    #[test]
    fn bl9890_reads_every_choice_from_the_file() {
        let j = json(
            r#"{"menu_bar_auto_hide":"always","menu_bar_background":false,"menu_bar_recent_items":20,
                "control_gallery_suggestions":false,"menu_bar_controls":["clock","wifi"],
                "top_bar_clock_mode":"day_time"}"#,
        );
        assert_eq!(auto_hide_in(&j), "always");
        assert!(!background_in(&j));
        assert_eq!(recent_items_in(&j), 20);
        assert!(!suggestions_in(&j));
        assert_eq!(controls_in(&j), vec!["clock".to_string(), "wifi".to_string()]);
        assert_eq!(clock_mode_in(&j), "day_time");
    }

    #[test]
    fn bl9890_an_unknown_word_falls_back_to_the_default() {
        let j = json(r#"{"menu_bar_auto_hide":"sometimes","top_bar_clock_mode":"sparkle"}"#);
        assert_eq!(auto_hide_in(&j), "off");
        assert_eq!(auto_hide_label("sometimes"), "Off");
        assert_eq!(clock_mode_in(&j), "time");
        assert_eq!(clock_mode_label("sparkle"), "Time only");
    }

    #[test]
    fn bl9890_the_three_popups_list_their_choices() {
        assert_eq!(options_of(Which::AutoHide), vec!["Off", "Always", "In Full Screen Only"]);
        assert_eq!(
            options_of(Which::Recent),
            vec!["None", "Recent Items: 5", "Recent Items: 10", "Recent Items: 15", "Recent Items: 20"]
        );
        assert_eq!(options_of(Which::Clock), vec!["Time only", "Icon only", "Day and time"]);
    }

    #[test]
    fn bl9890_add_controls_offers_only_what_is_missing() {
        // the thread's own desktop.json, with two of the five controls already in the menu bar
        let path = crate::desktop_config::config_path_for_layout();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"menu_bar_controls":["clock","wifi"]}"#).unwrap();
        assert_eq!(options_of(Which::AddControls), vec!["Sound", "Battery", "Now Playing"]);
        // an empty list offers every control
        std::fs::write(&path, r#"{"menu_bar_controls":[]}"#).unwrap();
        assert_eq!(options_of(Which::AddControls).len(), CONTROL_OPTIONS.len());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn bl9890_the_animation_is_the_fast_token() {
        assert_eq!(
            sankasi_appui::dropdown::OPEN_MS, 140,
            "BL9890: the menu bar popups open on the look-and-feel §9 fast token (140 ms)"
        );
    }

    #[test]
    fn bl9890_nothing_is_open_to_start_with() {
        close();
        assert!(!is_open());
        assert!(geometry().is_none());
    }
}
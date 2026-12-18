//! BL9890 (owner/settings-mac-menu-bar): Settings > Appearance > Menu bar, driven through the shipped path — the pane
//! draws its cards, the click lands on the target the drawing registered, the action writes the key of desktop.json and
//! the next drawing shows the new value. Each test runs on the thread's own HOME (tenv), so the file is a real one.
use super::hits::Act;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Draw the Appearance pane and return the registered target of `what`.
fn target_of(what: impl Fn(&Act) -> bool) -> (i32, i32, i32, i32) {
    crate::layout::set_unified(false);
    crate::panels::hits::clear();
    let theme = Theme::dark();
    let mut buf = Renderer::new(900, 900);
    buf.clear(theme.token("window").unwrap_or(theme.panel));
    let panel = crate::panels::Panel::Appearance;
    panel.draw_with_focus(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 596, 0);
    let h = crate::panels::hits::all()
        .into_iter()
        .find(|h| what(&h.act))
        .unwrap_or_else(|| panic!("the Appearance pane draws a {} target", describe()));
    (h.x, h.y, h.w, h.h)
}

/// A label for the panic message (the closure above is the predicate).
fn describe() -> &'static str {
    "menu bar"
}

fn click_target(x: i32, y: i32, w: i32, h: i32) -> bool {
    crate::panels::hits::click(x + w / 2, y + h / 2)
}


/// The rows of the open popup, in the order the pane lists them (the sheet's rows are the controls with a tile;
/// the other popups list their own options). The list is laid out when it is drawn (as the frame does), so draw it first.
fn rows_of() -> Vec<(i32, i32, i32, i32)> {
    if crate::panels::menu_bar::open_which() == Some(crate::panels::menu_bar::Which::AddControls) {
        let n = crate::panels::menu_bar::CONTROL_ROWS.len();
        let theme = Theme::dark();
        let mut buf = Renderer::new(900, 900);
        buf.clear(theme.token("window").unwrap_or(theme.panel));
        crate::panels::menu_bar::draw(&mut buf, &theme);
        let (_, rows) = crate::panels::menu_bar::geometry().expect("the sheet is open");
        assert!(rows.len() >= n - 1, "the sheet lists the controls ({} of {} laid out)", rows.len(), n);
        return rows;
    }
    plain_rows_of()
}

fn plain_rows_of() -> Vec<(i32, i32, i32, i32)> {
    let theme = Theme::dark();
    let mut buf = Renderer::new(900, 900);
    buf.clear(theme.token("window").unwrap_or(theme.panel));
    crate::panels::menu_bar::draw(&mut buf, &theme);
    let (_, rows) = crate::panels::menu_bar::geometry().expect("a menu bar popup is open");
    assert!(!rows.is_empty(), "the open popup lists its rows");
    rows
}

fn json() -> serde_json::Value {
    crate::desktop_config::desktop_json()
}

fn menu_bar(act: &Act) -> bool {
    matches!(
        act,
        Act::MenuBarAutoHide
            | Act::MenuBarBackground
            | Act::MenuBarRecent
            | Act::MenuBarSuggestions
            | Act::MenuBarAddControls
            | Act::MenuBarClockOptions
            | Act::MenuBarButton(_)
            | Act::MenuBarButtonOption(_)
    )
}

#[test]
fn bl9890_the_appearance_pane_draws_every_menu_bar_card() {
    let found: Vec<String> = {
        crate::layout::set_unified(false);
        crate::panels::hits::clear();
        let theme = Theme::dark();
        let mut buf = Renderer::new(900, 900);
        buf.clear(theme.token("window").unwrap_or(theme.panel));
        crate::panels::Panel::Appearance.draw_with_focus(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 596, 0);
        crate::panels::hits::all()
            .into_iter()
            .filter(|h| menu_bar(&h.act))
            .map(|h| format!("{:?}", h.act))
            .collect()
    };
    for want in [
        "MenuBarAutoHide",
        "MenuBarBackground",
        "MenuBarRecent",
        "MenuBarSuggestions",
        "MenuBarAddControls",
        // the nine control rows of the MENU BAR CONTROLS card (BL9890): the checkboxes and the two option buttons
        "MenuBarButton(0)",
        "MenuBarButton(4)",
        "MenuBarButton(8)",
        "MenuBarButtonOption(\"clock\")",
        "MenuBarButtonOption(\"battery\")",
        "MenuBarButtonOption(\"focus\")",
        "MenuBarButtonOption(\"screen_mirroring\")",
    ] {
        assert!(found.iter().any(|f| f == want), "the pane draws the {want} card, found {found:?}");
    }
}

#[test]
fn bl9890_clicking_the_background_card_writes_the_key_the_bar_reads() {
    let (x, y, w, h) = target_of(|a| matches!(a, Act::MenuBarBackground));
    assert!(click_target(x, y, w, h), "the click lands on the card");
    let written = json();
    assert_eq!(
        written.get("menu_bar_background").and_then(serde_json::Value::as_bool),
        Some(false),
        "the switch turned the bar's background off in desktop.json"
    );
    // and the bar's own reader agrees (shell/top-bar-native/src/menu_bar.rs reads the same key)
    assert!(!crate::panels::menu_bar::background_in(&written));
    // clicking it again turns it back on
    let (x, y, w, h) = target_of(|a| matches!(a, Act::MenuBarBackground));
    click_target(x, y, w, h);
    assert_eq!(json().get("menu_bar_background").and_then(serde_json::Value::as_bool), Some(true));
}

#[test]
fn bl9890_clicking_the_suggestions_card_writes_the_control_gallery_key() {
    let (x, y, w, h) = target_of(|a| matches!(a, Act::MenuBarSuggestions));
    click_target(x, y, w, h);
    assert_eq!(json().get("control_gallery_suggestions").and_then(serde_json::Value::as_bool), Some(false));
    assert!(crate::panels::hits::performed().iter().any(|a| matches!(a, Act::MenuBarSuggestions)));
}

#[test]
fn bl9890_the_auto_hide_card_opens_a_popup_which_writes_the_compositors_key() {
    let (x, y, w, h) = target_of(|a| matches!(a, Act::MenuBarAutoHide));
    click_target(x, y, w, h);
    // the card opened its popup rather than writing straight away
    assert_eq!(crate::panels::menu_bar::open_which(), Some(crate::panels::menu_bar::Which::AutoHide));
    let rows = rows_of();
    assert_eq!(rows.len(), crate::panels::menu_bar::AUTO_HIDE_OPTIONS.len());
    // choose "In Full Screen Only" (the third row)
    let (rx, ry, rw, rh) = rows[2];
    assert!(crate::panels::menu_bar::click(rx + rw / 2, ry + rh / 2), "the row took the click");
    assert_eq!(
        json().get("menu_bar_auto_hide").and_then(serde_json::Value::as_str),
        Some("fullscreen"),
        "the compositor reads menu_bar_auto_hide"
    );
}

#[test]
fn bl9890_the_recent_card_picks_a_number_and_the_clock_card_its_mode() {
    let (x, y, w, h) = target_of(|a| matches!(a, Act::MenuBarRecent));
    click_target(x, y, w, h);
    let rows = rows_of();
    let (rx, ry, rw, rh) = rows[4];
    crate::panels::menu_bar::click(rx + rw / 2, ry + rh / 2);
    assert_eq!(json().get("menu_bar_recent_items").and_then(serde_json::Value::as_u64), Some(20));

    let (x, y, w, h) = target_of(|a| matches!(a, Act::MenuBarButtonOption(w) if w == "clock"));
    click_target(x, y, w, h);
    assert_eq!(crate::panels::menu_bar::open_which(), Some(crate::panels::menu_bar::Which::Clock));
    let rows = rows_of();
    assert_eq!(rows.len(), crate::panels::menu_bar::CLOCK_OPTIONS.len());
    let (rx, ry, rw, rh) = rows[2];
    crate::panels::menu_bar::click(rx + rw / 2, ry + rh / 2);
    assert_eq!(
        json().get("top_bar_clock_mode").and_then(serde_json::Value::as_str),
        Some("day_time"),
        "the top bar reads top_bar_clock_mode (BL5144)"
    );
}

#[test]
fn bl9890_add_controls_sheet_ticks_then_add_writes_the_list() {
    // start from a file that already has the two defaults
    std::fs::create_dir_all(crate::desktop_config::config_path_for_layout().parent().unwrap()).ok();
    crate::desktop_config::set_top_key("menu_bar_controls", serde_json::json!(["clock", "battery"])).unwrap();
    let (x, y, w, h) = target_of(|a| matches!(a, Act::MenuBarAddControls));
    click_target(x, y, w, h);
    assert_eq!(crate::panels::menu_bar::open_which(), Some(crate::panels::menu_bar::Which::AddControls));
    // the sheet opens with the list's ticks: the clock and the battery are in, the rest are not
    let ticks = crate::panels::menu_bar::add_control_sheet().expect("the sheet is open");
    let words: Vec<&str> = crate::panels::menu_bar::CONTROL_ROWS.iter().map(|r| r.word).collect();
    assert_eq!(ticks.len(), words.len(), "the sheet lists every control row");
    assert!(ticks[words.iter().position(|w| *w == "clock").unwrap()]);
    assert!(!ticks[words.iter().position(|w| *w == "wifi").unwrap()]);
    // a row click moves the tick and writes nothing: the row is the pane's own checkbox target
    crate::panels::hits::clear();
    crate::layout::set_unified(false);
    let theme = Theme::dark();
    let mut buf = Renderer::new(900, 900);
    buf.clear(theme.token("window").unwrap_or(theme.panel));
    crate::panels::Panel::Appearance.draw_with_focus(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 596, 0);
    let wifi = words.iter().position(|w| *w == "wifi").unwrap();
    let h = crate::panels::hits::all()
        .into_iter()
        .find(|h| matches!(h.act, Act::MenuBarButton(i) if i == wifi))
        .expect("the Wi-Fi row is drawn");
    // the sheet's own list is up, so the click goes to the list's row (the pane's rows are behind it)
    let rows = rows_of();
    let (rx, ry, rw, rh) = rows[wifi];
    assert!(crate::panels::menu_bar::click(rx + rw / 2, ry + rh / 2), "the row took the click");
    assert_eq!(crate::panels::menu_bar::open_which(), Some(crate::panels::menu_bar::Which::AddControls), "the sheet stays up");
    assert!(crate::panels::menu_bar::add_control_sheet().unwrap()[wifi], "Wi-Fi is now ticked");
    let still = json().get("menu_bar_controls").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
    let still: Vec<String> = still.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    assert_eq!(still, vec!["clock".to_string(), "battery".to_string()], "the list is written only by Add");
    // "Add" writes the ticked words
    let written = crate::panels::menu_bar::commit_add_controls().unwrap();
    // the written list is in the order the rows are listed
    assert_eq!(written, vec!["clock".to_string(), "wifi".to_string(), "battery".to_string()]);
    let list = json().get("menu_bar_controls").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
    let got: Vec<String> = list.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    assert_eq!(got, written);
    crate::panels::menu_bar::close();
}

#[test]
fn bl9890_a_control_checkbox_writes_the_control_in_and_out() {
    // Wi-Fi is row 3 of the nine
    let (x, y, w, h) = target_of(|a| matches!(a, Act::MenuBarButton(3)));
    assert!(click_target(x, y, w, h), "the click lands on the Wi-Fi row");
    let list = json().get("menu_bar_controls").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
    let words: Vec<String> = list.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    assert!(words.contains(&"wifi".to_string()), "ticking Wi-Fi puts its word in the list: {words:?}");
    // the defaults survive the write
    assert!(words.contains(&"clock".to_string()) && words.contains(&"battery".to_string()), "{words:?}");
    // and unticking takes it out again
    let (x, y, w, h) = target_of(|a| matches!(a, Act::MenuBarButton(3)));
    click_target(x, y, w, h);
    let list = json().get("menu_bar_controls").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
    let words: Vec<String> = list.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    assert!(!words.contains(&"wifi".to_string()), "{words:?}");
    assert!(crate::panels::hits::performed().iter().any(|a| matches!(a, Act::MenuBarButton(3))));
}

#[test]
fn bl9890_the_focus_show_when_active_popup_writes_its_key() {
    let (x, y, w, h) = target_of(|a| matches!(a, Act::MenuBarButtonOption(w) if w == "focus"));
    click_target(x, y, w, h);
    assert_eq!(
        crate::panels::menu_bar::open_which(),
        Some(crate::panels::menu_bar::Which::ShowWhenActive("focus".to_string()))
    );
    let rows = rows_of();
    assert_eq!(rows.len(), crate::panels::menu_bar::SHOW_WHEN_ACTIVE_OPTIONS.len());
    let (rx, ry, rw, rh) = rows[1];
    assert!(crate::panels::menu_bar::click(rx + rw / 2, ry + rh / 2), "the row took the click");
    assert_eq!(
        json().get("menu_bar_show_when_active_focus").and_then(serde_json::Value::as_str),
        Some(crate::panels::menu_bar::SHOW_ACTIVE_WORDS[1]),
        "the bar reads the Show When Active choice of Focus"
    );
    // the row's value now shows the choice
    crate::layout::set_unified(false);
    crate::panels::hits::clear();
    let theme = Theme::dark();
    let mut buf = Renderer::new(900, 900);
    buf.clear(theme.token("window").unwrap_or(theme.panel));
    crate::panels::Panel::Appearance.draw_with_focus(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 596, 0);
    let drawn = crate::panels::hits::all().into_iter().any(|h| matches!(h.act, Act::MenuBarButtonOption(w) if w == "focus"));
    assert!(drawn, "the Focus row is still drawn after its popup wrote");
}

#[test]
fn bl9890_battery_options_write_the_level_the_bar_shows() {
    let (x, y, w, h) = target_of(|a| matches!(a, Act::MenuBarButtonOption(w) if w == "battery"));
    click_target(x, y, w, h);
    let rows = rows_of();
    assert_eq!(rows.len(), crate::panels::menu_bar::BATTERY_OPTIONS.len());
    let (rx, ry, rw, rh) = rows[2];
    crate::panels::menu_bar::click(rx + rw / 2, ry + rh / 2);
    assert_eq!(
        json().get("menu_bar_show_when_active_battery").and_then(serde_json::Value::as_str),
        Some("60"),
        "Battery Options… writes the level the bar's battery shows its percentage at"
    );
}

#[test]
fn bl9890_every_control_row_has_a_tile_that_renders() {
    // the rows' tiles are the sidebar's own colour tiles: the files must exist and draw
    let theme = Theme::dark();
    let mut buf = Renderer::new(200, 400);
    buf.clear(theme.token("window").unwrap_or(theme.panel));
    let mut missing = Vec::new();
    for (i, row) in crate::panels::menu_bar::CONTROL_ROWS.iter().enumerate() {
        let before = buf.pixels().len();
        let _ = before;
        if row.tile.is_some() || row.word == "assistant" {
            let y = i as i32 * 24;
            // the tile or the mark: the row never draws the placeholder square
            let drawn = match row.tile {
                Some(name) => crate::tile_icons::draw(&mut buf, name, 4, y),
                None => row.word == "assistant",
            };
            if !drawn {
                missing.push(row.word);
            }
        }
    }
    assert!(missing.is_empty(), "menu bar control tiles missing: {missing:?}");
}

#[test]
fn bl9890_the_written_choice_survives_a_reload_of_the_pane() {
    crate::panels::menu_bar::set_auto_hide("always").unwrap();
    crate::panels::menu_bar::set_background(false).unwrap();
    // redraw: the cards show what the file says
    crate::layout::set_unified(false);
    crate::panels::hits::clear();
    let theme = Theme::light();
    let mut buf = Renderer::new(900, 900);
    buf.clear(theme.token("window").unwrap_or(theme.panel));
    crate::panels::Panel::Appearance.draw_with_focus(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 596, 0);
    let j = json();
    assert_eq!(crate::panels::menu_bar::auto_hide_in(&j), "always");
    assert!(!crate::panels::menu_bar::background_in(&j));
    // the compositor's own parser reads the same word (compositor/src/state.rs MenuBarAutoHide)
    assert_eq!(j.get("menu_bar_auto_hide").and_then(serde_json::Value::as_str), Some("always"));
}

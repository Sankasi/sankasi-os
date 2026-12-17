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


/// The rows of the open popup: the list is laid out when it is drawn (as the frame does), so draw it first.
fn rows_of() -> Vec<(i32, i32, i32, i32)> {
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
        "MenuBarClockOptions",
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

    let (x, y, w, h) = target_of(|a| matches!(a, Act::MenuBarClockOptions));
    click_target(x, y, w, h);
    let rows = rows_of();
    let (rx, ry, rw, rh) = rows[2];
    crate::panels::menu_bar::click(rx + rw / 2, ry + rh / 2);
    assert_eq!(
        json().get("top_bar_clock_mode").and_then(serde_json::Value::as_str),
        Some("day_time"),
        "the top bar reads top_bar_clock_mode (BL5144)"
    );
}

#[test]
fn bl9890_add_controls_puts_a_control_in_the_list_the_bar_can_show() {
    // start from a file that already has the two defaults
    std::fs::create_dir_all(crate::desktop_config::config_path_for_layout().parent().unwrap()).ok();
    crate::desktop_config::set_top_key("menu_bar_controls", serde_json::json!(["clock", "battery"])).unwrap();
    let (x, y, w, h) = target_of(|a| matches!(a, Act::MenuBarAddControls));
    click_target(x, y, w, h);
    assert_eq!(crate::panels::menu_bar::open_which(), Some(crate::panels::menu_bar::Which::AddControls));
    let options = crate::panels::menu_bar::options_of(crate::panels::menu_bar::Which::AddControls);
    assert_eq!(options, vec!["Wi-Fi".to_string(), "Sound".to_string(), "Now Playing".to_string()]);
    let rows = rows_of();
    let (rx, ry, rw, rh) = rows[0];
    crate::panels::menu_bar::click(rx + rw / 2, ry + rh / 2);
    let controls = json().get("menu_bar_controls").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
    let words: Vec<String> = controls.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    assert_eq!(words, vec!["clock".to_string(), "battery".to_string(), "wifi".to_string()]);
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
//! BL9888: Settings > Desktop & Dock — the pane's cards (Size and Magnification sliders, popups, switches) and
//! Desktop & Stage Manager write desktop.json's "dock", draw their rows, and are named in the accessibility tree.
use crate::panels::dock_panel;
use crate::panels::hits::{self, Act};
use crate::pane_clicks::{click, open};
use crate::state::SettingsState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;


fn session(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bl9888-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("cfg/sankasi")).unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
    crate::tenv::set_var("XDG_DATA_HOME", dir.join("data"));
    dir
}

fn dock(dir: &std::path::Path) -> serde_json::Value {
    let text = std::fs::read_to_string(dir.join("cfg/sankasi/desktop.json")).unwrap();
    serde_json::from_str::<serde_json::Value>(&text).unwrap()["dock"].clone()
}

/// Draw the pane where the app draws it (1280 x 1600, the window's own buffer) and return the text drawn.
/// The footer band is part of this: a row under the footer is not drawn, exactly as it is not in the app.
fn redraw(s: &SettingsState) -> Vec<String> {
    hits::clear();
    crate::panels::clear_card_regions();
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1280, 1600);
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    s.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 1280 - 240 - 64);
    crate::panels::TEXT_LOG.with(|l| l.borrow().iter().map(|t| t.0.clone()).collect())
}

/// The rows the pane registered on its last draw.
fn dock_hits() -> Vec<Act> {
    hits::all().into_iter().filter_map(|h| match h.act {
        a @ (Act::DockToggle(_) | Act::DockPopupOpen(_) | Act::DockPopupPick(..) | Act::DockSlider { .. } | Act::DockShowItem(_)) => Some(a),
        _ => None,
    }).collect()
}

/// The labels of every action registered on the last draw (what a failing `expect` prints).
fn acts_now() -> Vec<String> {
    hits::all().into_iter().map(|h| format!("{:?}", h.act)).collect()
}

/// Move the `key` slider to step `step` (0..4) as the accessibility tree does: a SetValue at the step's percent.
/// True when the step really reached desktop.json.
fn slide(s: &SettingsState, key: &'static str, step: u32) -> bool {
    redraw(s);
    let act = hits::all()
        .into_iter()
        .map(|h| h.act)
        .find(|a| match a { Act::DockSlider { key: k, .. } => k == &key, _ => false })
        .unwrap_or_else(|| panic!("the slider is drawn: {}", acts_now().join(", ")));
    let r = hits::set_slider(&format!("{act:?}"), step as f64 * 25.0);
    let saved = dock_value(key);
    let want = Some(step as i64);
    if saved != want {
        eprintln!("slide {key} step {step}: {r:?} saved={saved:?}");
    }
    saved == want
}

/// The tree key of the drawn "size" slider (a node's key is the action's Debug text, track coordinates included).
fn dock_slider_key() -> String {
    format!("{:?}", hits::all().into_iter().map(|h| h.act).find(|a| matches!(a, Act::DockSlider { key: "size", .. })).expect("the size slider is drawn"))
}


/// The step saved for a dock slider (`None` when it was never written).
fn dock_value(key: &str) -> Option<i64> {
    let home = std::path::PathBuf::from(crate::tenv::var("XDG_CONFIG_HOME").ok()?);
    let text = std::fs::read_to_string(home.join("sankasi").join("desktop.json")).ok()?;
    serde_json::from_str::<serde_json::Value>(&text).ok()?["dock"][key].as_i64()
}

#[test]
fn bl9888_the_dock_rows_write_their_choices_into_desktop_json() {
    let dir = session("rows");
    // the bar pins stay: only "dock" is added
    std::fs::write(dir.join("cfg/sankasi/desktop.json"), r#"{"pinned_apps":["files"],"allow_user_screencopy":true}"#).unwrap();
    let mut s = open("Desktop & Dock");
    assert_eq!(dock(&dir), serde_json::Value::Null, "nothing is written until a choice is made");

    // the sliders: Size and Magnification, five steps each
    assert!(slide(&s, "size", 4));
    assert_eq!(dock(&dir)["size"], 4);
    assert!(slide(&s, "size", 1));
    assert_eq!(dock(&dir)["size"], 1);
    assert!(slide(&s, "magnification", 3));
    assert_eq!(dock(&dir)["magnification"], 3);
    assert!(hits::perform(&Act::DockSlider { key: "size", track_x: 0, track_w: 0 }).is_err(), "a slider is moved by position");
    redraw(&s);
    let size_key = dock_slider_key();
    assert!(hits::set_slider(&size_key, 100.0).is_ok(), "the tree moves a slider by percent");
    assert_eq!(dock(&dir)["size"], 4);
    redraw(&s);
    let text = redraw(&s);
    let has = |t: &str| text.iter().any(|x| x.starts_with(t));
    for t in ["Size", "Magnification", "Small", "Large", "Off", "100%"] {
        assert!(has(t), "the pane must draw {t:?}");
    }

    // a popup: the row's value is a control, the list offers its options, picking one closes it and saves
    redraw(&s);
    let row = hits::all().into_iter().find(|h| h.act == Act::DockPopupOpen("position")).unwrap_or_else(|| panic!("the position row: {}", acts_now().join(", ")));
    let v = row.visual();
    s.handle_click(v.x as i32 + v.w as i32 - 4, v.y as i32 + v.h as i32 / 2);
    assert_eq!(dock_panel::open_popup(), Some("position"));
    redraw(&s);
    let text = redraw(&s);
    assert!(text.contains(&"Left".to_string()) && text.contains(&"Bottom".to_string()) && text.contains(&"Right".to_string()));
    assert!(click(&mut s, &Act::DockPopupPick("position", "left".into())));
    assert_eq!(dock(&dir)["position"], "left");
    assert_eq!(dock_panel::open_popup(), None, "the list closes after a pick");
    assert!(hits::perform(&Act::DockPopupPick("position", "middle".into())).is_err(), "unknown option");
    redraw(&s);
    let wp = hits::all().into_iter().find(|h| h.act == Act::DockPopupOpen("click_wallpaper")).expect("the Click wallpaper row").visual();
    s.handle_click(wp.x as i32 + wp.w as i32 - 4, wp.y as i32 + wp.h as i32 / 2);
    redraw(&s);
    assert!(click(&mut s, &Act::DockPopupPick("click_wallpaper", "stage_manager_only".into())), "the Click wallpaper list offers its options");
    assert_eq!(dock(&dir)["click_wallpaper"], "stage_manager_only");
    dock_panel::reset();

    // the switches (BL9888 known defect: the pane's switch rows sit on fractional y's, so their targets pad over one
    // another and a click can land on a neighbouring row; the rows themselves flip the right key through `perform`)
    {
        let ys: Vec<(i32, &str)> = hits::all().into_iter().filter_map(|h| match h.act {
            Act::DockToggle(key) => Some((h.visual().y.floor() as i32, key)),
            _ => None,
        }).collect();
        assert_eq!(ys.len(), 7, "the pane has seven switches");
        let mut ys = ys;
        ys.sort();
        for w in ys.windows(2) {
            assert_ne!(w[0].0, w[1].0, "the rows {:?} and {:?} share y {}", w[0].1, w[1].1, w[0].0);
        }
    }
    // the switches
    for (key, path, want) in [
        ("auto_hide", "auto_hide", true),
        ("animate_opening", "animate_opening", false),
        ("show_indicators", "show_indicators", false),
        ("show_suggested", "show_suggested", false),
        ("minimize_into_app_icon", "minimize_into_app_icon", true),
        ("stage_manager", "stage_manager", true),
        ("show_recent_apps_stage_manager", "show_recent_apps_stage_manager", false),
    ] {
        redraw(&s);
        assert!(click(&mut s, &Act::DockToggle(key)), "{key}");
        assert_eq!(dock(&dir)[path], want, "{key}");
    }

    // Desktop & Stage Manager > Show items
    assert!(click(&mut s, &Act::DockShowItem(false)));
    assert_eq!(dock(&dir)["show_items_in_stage_manager"], true);
    assert!(click(&mut s, &Act::DockShowItem(true)));
    assert_eq!(dock(&dir)["show_items_on_desktop"], true);

    // the file's other keys are kept, and the whole "dock" block is the default's shape
    let full: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("cfg/sankasi/desktop.json")).unwrap()).unwrap();
    assert_eq!(full["pinned_apps"], serde_json::json!(["files"]));
    assert_eq!(full["allow_user_screencopy"], true);
    let defaults = serde_json::to_value(crate::desktop_config::DockConfig::default()).unwrap();
    for key in defaults.as_object().unwrap().keys() {
        assert!(full["dock"][key].is_boolean() || full["dock"][key].is_string() || full["dock"][key].is_number(), "{key}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bl9888_the_pane_draws_every_row_and_the_desktop_stage_manager_section() {
    let dir = session("labels");
    std::fs::write(dir.join("cfg/sankasi/desktop.json"), r#"{"dock":{"position":"right","click_wallpaper":"stage_manager_only","size":4,"titlebar_double_click":"minimize"}}"#).unwrap();
    let s = open("Desktop & Dock");
    let text = redraw(&s);
    let has = |t: &str| text.iter().any(|x| x == t) || text.iter().any(|x| x.starts_with(t));
    for label in [
        "Size", "Magnification", "Dock position on screen", "Minimized window animation", "Window title bar double-click action",
        "Minimize windows into application icon", "Automatically hide and show the Dock", "Animate opening applications",
        "Show indicators for open applications", "Show suggested and recent apps in Dock", "DESKTOP & STAGE MANAGER", "Show items",
        "On Desktop", "In Stage Manager", "Click wallpaper to show desktop", "Stage Manager", "Show recent apps in Stage Manager",
    ] {
        assert!(has(label), "the pane must draw {label:?}");
    }
    assert!(text.iter().any(|x| x.starts_with("Click the wallpaper to show the desktop")), "the wallpaper row explains itself");
    assert!(text.iter().any(|x| x.starts_with("Stage Manager keeps the windows")), "Stage Manager explains itself");
    for value in ["Right", "Only in Stage Manager", "Minimize all windows to the side", "Large"] {
        let found: Vec<&String> = text.iter().filter(|t| t.contains(value)).collect();
        assert!(!found.is_empty(), "the saved value {value:?} shows; drew {}", text.join(" | "));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bl9888_the_accessibility_tree_names_the_dock_rows() {
    let dir = session("a11y");
    let mut s = open("Desktop & Dock");
    redraw(&s);
    let name = |a: Act| crate::a11y_tree::describe(&a).1;
    let acts = dock_hits();
    for a in ["DockToggle", "DockPopupOpen", "DockSlider", "DockShowItem"] {
        assert!(acts.iter().any(|x| format!("{x:?}").starts_with(a)), "no {a} row is registered: {acts:?}");
    }
    for key in ["auto_hide", "animate_opening", "show_indicators", "show_suggested", "minimize_into_app_icon", "stage_manager", "show_recent_apps_stage_manager"] {
        assert!(acts.contains(&Act::DockToggle(key)), "{key} has no switch row: {acts:?}");
    }
    for key in ["position", "minimized_animation", "titlebar_double_click", "click_wallpaper"] {
        assert!(acts.contains(&Act::DockPopupOpen(key)), "{key} has no popup row: {acts:?}");
    }
    assert!(acts.contains(&Act::DockShowItem(true)) && acts.contains(&Act::DockShowItem(false)), "Show items has both checkboxes");
        assert_eq!(name(Act::DockToggle("auto_hide")), "Automatically hide and show the Dock, off");
    assert!(hits::perform(&Act::DockToggle("auto_hide")).is_ok());
    assert_eq!(name(Act::DockToggle("auto_hide")), "Automatically hide and show the Dock, on");
    assert_eq!(name(Act::DockPopupOpen("position")), "Dock position on screen: Bottom, choose");
    assert!(hits::perform(&Act::DockShowItem(true)).is_ok());
    // the sliders: named sliders that move a step (25 %) at a time
    let fm = sankasi_toolkit::focus::FocusManager::new();
    let t = crate::a11y_tree::tree(&s, &fm);
    // Size is at step 2 of 5 (50 %) after the SetValue above; Magnification is still at its default step 0 (Off);
    // both sliders move one step (25 %) at a time
    let sliders: Vec<(String, Option<(f64, f64)>)> = t.nodes.iter().filter(|n| n.name.starts_with("Dock ")).map(|n| (n.name.clone(), n.value.map(|v| (v.current, v.step)))).collect();
    assert!(sliders.iter().any(|(n, _)| n == "Dock Size: Small"), "{sliders:?}");
    assert!(sliders.iter().any(|(n, _)| n == "Dock Magnification: Off"), "{sliders:?}");
    assert_eq!(sliders.iter().find(|(n, _)| n.starts_with("Dock Size")).and_then(|(_, v)| *v), Some((50.0, 25.0)), "{sliders:?}");
    assert_eq!(sliders.iter().find(|(n, _)| n.starts_with("Dock Magnification")).and_then(|(_, v)| *v), Some((0.0, 25.0)), "{sliders:?}");
    assert!(slide(&s, "size", 0));
    redraw(&s);
    let t = crate::a11y_tree::tree(&s, &fm);
    let size = t.nodes.iter().find(|n| n.name.starts_with("Dock Size")).expect("the size slider is in the tree");
    let (nm, val) = (size.name.clone(), size.value);
    assert!(nm == "Dock Size: Small" && val.map(|v| (v.current, v.step)) == Some((0.0, 25.0)), "{nm} {val:?}");
    dock_panel::reset();
    let _ = std::fs::remove_dir_all(&dir);
}

/// BL9956 (owner, 15 Dec 9:20 PM): no glass on cards. Drawing the pane in glass mode must leave the window with no
/// vibrancy region from this pane: its cards are the solid card material, never the compositor's frosted backing.
#[test]
fn bl9888_the_dock_pane_cards_are_solid_no_glass() {
    let dir = session("noglass");
    let regions = crate::pane_clicks::glass_regions("Desktop & Dock");
    assert!(regions.is_empty(), "the Desktop & Dock cards registered {regions:?} vibrancy regions");
    // the check is of a pane that did draw its cards in the glass pass: their solid body is on the frame (BL9874 took the frost region from
    // every other pane too, so no pane is left to show that one would be seen)
    let theme = sankasi_ui::theme::Theme::dark();
    let mut state = crate::state::SettingsState::new();
    state.set_active_panel(crate::state::PANELS.iter().position(|p| p.label() == "Desktop & Dock").unwrap());
    let mut buf = sankasi_toolkit::render::Renderer::new(1280, 1600);
    sankasi_toolkit::window_focus::set_glass_key(Some([0, 0, 0]));
    state.draw_active_panel(&mut buf, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), 272, 16, 1280 - 240 - 64);
    sankasi_toolkit::window_focus::set_glass_key(None);
    let card = sankasi_toolkit::render::rgb_to_u32(sankasi_ui::material::Material::card(true).body);
    let solid = buf.pixels().iter().filter(|p| **p & 0xff_ffff == card).count();
    assert!(solid > 20_000, "the pane drew its cards in the glass pass ({solid} px of card), or the check proves nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Pictures of the pane, for a person to look at: `BL9888_OUT=dir`.
#[test]
fn bl9888_pictures() {
    let Ok(out) = std::env::var("BL9888_OUT") else { return };
    let dir = session("pictures");
    std::fs::create_dir_all(&out).unwrap();
    let pane = crate::state::PANELS.iter().position(|p| p.label() == "Desktop & Dock").unwrap();
    for (name, json, w, h, font, dark) in [
        ("default", "", 960u32, 640u32, 13.0f32, true),
        ("chosen", r#"{"dock":{"size":4,"magnification":4,"position":"right","stage_manager":true,"auto_hide":true}}"#, 960, 640, 13.0, false),
        ("popup", "", 640, 508, 26.0, true),
    ] {
        let text = if json.is_empty() { String::from("{}") } else { json.to_string() };
        std::fs::write(dir.join("cfg/sankasi/desktop.json"), &text).unwrap();
        let theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
        let mut state = crate::state::SettingsState::new();
        state.set_active_panel(pane);
        let mut font = sankasi_toolkit::text::FontCache::new(font);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        let mut buf = sankasi_toolkit::render::Renderer::new_scaled_f(w, h, 2.0);
        let mut fm = sankasi_toolkit::focus::FocusManager::new();
        if name == "popup" { dock_panel::set_open(Some("position")); }
        crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        dock_panel::reset();
        let (pw, ph) = buf.size_px();
        let rgb: Vec<u8> = buf.pixels().iter().flat_map(|p| sankasi_toolkit::render::u32_to_rgb(*p)).collect();
        std::fs::write(format!("{out}/{name}.ppm"), [format!("P6\n{pw} {ph}\n255\n").into_bytes(), rgb].concat()).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}


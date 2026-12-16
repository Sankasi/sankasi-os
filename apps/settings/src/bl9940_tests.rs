//! BL9940: Settings > Desktop & Dock lists the apps kept in the top bar; add, remove and reorder write the bar's own list.
use crate::pane_clicks::{click, open, redraw};
use crate::panels::hits::{self, Act};

fn session(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bl9940-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("cfg/sankasi")).unwrap();
    std::fs::create_dir_all(dir.join("data/applications")).unwrap();
    for (id, name) in [("sankasi-files", "Files"), ("firefox", "Firefox"), ("org.example.Notes", "Notes"), ("zed", "Zed")] {
        std::fs::write(dir.join(format!("data/applications/{id}.desktop")), format!("[Desktop Entry]\nType=Application\nName={name}\nExec={id}\n")).unwrap();
    }
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
    crate::tenv::set_var("XDG_DATA_HOME", dir.join("data"));
    crate::tenv::set_var("XDG_DATA_DIRS", dir.join("data"));
    dir
}

fn config(dir: &std::path::Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(dir.join("cfg/sankasi/desktop.json")).unwrap()).unwrap()
}

#[test]
fn bl9940_the_bars_apps_are_listed_moved_removed_and_added() {
    let dir = session("ui");
    // (the id "files" is the app sankasi-files.desktop; a key Settings does not know stays)
    std::fs::write(dir.join("cfg/sankasi/desktop.json"), r#"{"pinned_apps":["files","firefox","org.example.Notes"],"allow_user_screencopy":true}"#).unwrap();
    let pins = |dir: &std::path::Path| config(dir)["pinned_apps"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect::<Vec<_>>();
    let mut s = open("Desktop & Dock");
    let at = |a: Act| hits::centre_of(&a);
    // the first has no Move earlier, the last no Move later
    assert!(at(Act::BarAppMove("files".into(), true)).is_none() && at(Act::BarAppMove("files".into(), false)).is_some());
    assert!(at(Act::BarAppMove("org.example.Notes".into(), true)).is_some() && at(Act::BarAppMove("org.example.Notes".into(), false)).is_none());
    assert_eq!(crate::a11y_tree::describe(&Act::BarAppRemove("files".into())).1, "Remove Files from the bar");
    assert_eq!(crate::a11y_tree::describe(&Act::BarAppMove("firefox".into(), true)).1, "Move Firefox earlier in the bar");

    assert!(click(&mut s, &Act::BarAppMove("org.example.Notes".into(), true)));
    assert_eq!(pins(&dir), ["files", "org.example.Notes", "firefox"]);
    redraw(&s);
    assert!(click(&mut s, &Act::BarAppMove("files".into(), false)));
    assert_eq!(pins(&dir), ["org.example.Notes", "files", "firefox"]);
    redraw(&s);
    assert!(click(&mut s, &Act::BarAppRemove("firefox".into())));
    assert_eq!(pins(&dir), ["org.example.Notes", "files"]);

    // the apps to add: those not in the bar, whichever of its ids a kept one goes by
    redraw(&s);
    assert!(at(Act::BarAppAdd("zed".into())).is_none());
    assert!(click(&mut s, &Act::BarAppAdding));
    redraw(&s);
    assert!(at(Act::BarAppAdd("firefox".into())).is_some() && at(Act::BarAppAdd("sankasi-files".into())).is_none());
    assert!(click(&mut s, &Act::BarAppAdd("zed".into())));
    assert_eq!(pins(&dir), ["org.example.Notes", "files", "zed"]);
    redraw(&s);
    assert!(at(Act::BarAppAdd("firefox".into())).is_none(), "the list closes once an app is added");
    assert!(hits::perform(&Act::BarAppAdd("zed".into())).is_err(), "not twice");
    assert_eq!(config(&dir)["allow_user_screencopy"], true);

    // the last one gone: an empty list is a choice, and the pane says so
    for id in ["files", "zed", "org.example.Notes"] {
        redraw(&s);
        assert!(click(&mut s, &Act::BarAppRemove(id.into())));
    }
    assert_eq!(pins(&dir), Vec::<String>::new());
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    redraw(&s);
    assert!(crate::panels::TEXT_LOG.with(|l| l.borrow().iter().any(|t| t.0 == "No apps are kept in the bar")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Pictures of the pane, for a person to look at: `BL9940_OUT=dir`.
#[test]
fn bl9940_pictures() {
    let Ok(out) = std::env::var("BL9940_OUT") else { return };
    let dir = session("pictures");
    std::fs::write(dir.join("cfg/sankasi/desktop.json"), r#"{"pinned_apps":["files","firefox","org.example.Notes"]}"#).unwrap();
    let pane = crate::state::PANELS.iter().position(|p| p.label() == "Desktop & Dock").unwrap();
    for (name, pane, w, h, scale, font, dark) in [
        ("dark", pane, 960u32, 640u32, 2.0f32, 13.0f32, true),
        ("light", pane, 960, 640, 2.0, 13.0, false),
        ("tight", 1, 640, 508, 2.0, 26.0, true),
    ] {
        if name == "light" { crate::panels::desktop_dock::toggle_adding(); }
        let theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
        let mut state = crate::state::SettingsState::new();
        state.set_active_panel(pane);
        let mut font = sankasi_toolkit::text::FontCache::new(font);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        let mut buf = sankasi_toolkit::render::Renderer::new_scaled_f(w, h, scale);
        let mut fm = sankasi_toolkit::focus::FocusManager::new();
        crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let (pw, ph) = buf.size_px();
        let rgb: Vec<u8> = buf.pixels().iter().flat_map(|p| sankasi_toolkit::render::u32_to_rgb(*p)).collect();
        std::fs::write(format!("{out}/{name}.ppm"), [format!("P6\n{pw} {ph}\n255\n").into_bytes(), rgb].concat()).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

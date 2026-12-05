//! Actual Startup controls must reflect and override the session's DE filters.
use super::*;
use crate::state::SettingsState;

fn draw(theme: &Theme) -> Renderer {
    let mut frame = Renderer::new_scaled_f(960, 800, 1.25);
    frame.clear(theme.bg);
    hits::clear();
    draw_startup(&mut frame, theme, &mut FontCache::new(13.0), 272, 10, 640);
    frame
}
fn click(state: &mut SettingsState, action: Act) {
    let (x, y) = hits::centre_of(&action).expect("real drawn control");
    state.pointer_down(x, y);
    state.pointer_up();
}
#[test]
fn bl573_real_startup_switches_honor_and_override_desktop_filters() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config");
    let system = root.path().join("system");
    std::fs::create_dir_all(system.join("autostart")).unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", &config);
    crate::tenv::set_var("XDG_CONFIG_DIRS", &system);
    startup::cancel();
    let mut state = SettingsState::new();
    state.jump_to_panel(
        crate::state::PANELS
            .iter()
            .position(|p| matches!(p, Panel::Startup))
            .unwrap(),
    );
    for (id, filter, expected) in [
        (
            "allow",
            "OnlyShowIn=GNOME;",
            Some("OnlyShowIn=GNOME;Sankasi;"),
        ),
        ("deny", "NotShowIn=Sankasi;GNOME;", Some("NotShowIn=GNOME;")),
        ("deny-only", "NotShowIn=Sankasi;", None),
        (
            "case",
            "OnlyShowIn=sankasi;",
            Some("OnlyShowIn=sankasi;Sankasi;"),
        ),
    ] {
        let text = format!("[Desktop Entry]\nType=Application\nName={id}\nExec=/usr/bin/helper --quiet\n{filter}\n# keep this\nX-Custom=yes\n[Desktop Action extra]\nName=Other\nOnlyShowIn=KDE;\nNotShowIn=Sankasi;\n");
        let source = system.join("autostart").join(format!("{id}.desktop"));
        std::fs::write(&source, &text).unwrap();
        let current = || {
            crate::autostart::list()
                .into_iter()
                .find(|item| item.id == id)
                .unwrap()
        };
        assert!(
            !current().enabled,
            "{id}: an entry excluded from this session must appear off"
        );
        for mut theme in [Theme::dark(), Theme::light()] {
            theme.reduce_motion = true;
            let before = draw(&theme);
            click(&mut state, Act::Autostart(id.into()));
            assert!(current().enabled);
            let saved =
                std::fs::read_to_string(config.join("autostart").join(format!("{id}.desktop")))
                    .unwrap();
            let entry = saved.split("[Desktop Action extra]").next().unwrap();
            match expected {
                Some(expected) => assert!(
                    entry.contains(expected),
                    "enabling must preserve other desktop names: {entry}"
                ),
                None => assert!(
                    !entry.contains("NotShowIn="),
                    "an emptied deny-list is removed"
                ),
            }
            assert!(saved.contains("# keep this\nX-Custom=yes\n"));
            assert!(saved.contains(
                "[Desktop Action extra]\nName=Other\nOnlyShowIn=KDE;\nNotShowIn=Sankasi;\n"
            ));
            let after = draw(&theme);
            assert!(
                before
                    .pixels()
                    .iter()
                    .zip(after.pixels())
                    .filter(|(a, b)| a != b)
                    .count()
                    > 20,
                "the native rendered switch must change"
            );
            click(&mut state, Act::Autostart(id.into()));
            assert!(!current().enabled);
            assert_eq!(
                std::fs::read_to_string(&source).unwrap(),
                text,
                "system files are immutable"
            );
        }
    }
    crate::tenv::remove_var("XDG_CONFIG_HOME");
    crate::tenv::remove_var("XDG_CONFIG_DIRS");
}
#[test]
fn bl573_real_add_editor_saves_custom_command_and_roundtrips_the_switch() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config");
    crate::tenv::set_var("XDG_CONFIG_HOME", &config);
    crate::tenv::set_var("XDG_CONFIG_DIRS", root.path().join("empty-system"));
    startup::cancel();
    let mut state = SettingsState::new();
    state.jump_to_panel(
        crate::state::PANELS
            .iter()
            .position(|p| matches!(p, Panel::Startup))
            .unwrap(),
    );
    let theme = Theme::dark();
    draw(&theme);
    click(&mut state, Act::StartupAdd);
    draw(&theme);
    state.input_text("Café calendar");
    click(&mut state, Act::StartupField(1));
    let marker = root.path().join("must-not-run-during-settings");
    let command = format!("/usr/bin/touch \"{}\"", marker.display());
    state.input_text(&command);
    assert!(
        state.search_query().is_empty(),
        "editor input cannot leak into global search"
    );
    draw(&theme);
    click(&mut state, Act::StartupSave);
    let items = crate::autostart::list();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "Café calendar");
    assert_eq!(items[0].exec, command);
    assert!(items[0].enabled);
    assert!(
        !marker.exists(),
        "saving a startup command never executes it in Settings"
    );
    for enabled in [false, true] {
        draw(&theme);
        click(&mut state, Act::Autostart(items[0].id.clone()));
        assert_eq!(crate::autostart::list()[0].enabled, enabled);
    }
    assert!(!marker.exists());
    crate::tenv::remove_var("XDG_CONFIG_HOME");
    crate::tenv::remove_var("XDG_CONFIG_DIRS");
}

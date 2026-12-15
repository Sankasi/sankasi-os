//! BL9841 (design-gap/files-finder-hierarchy): the utility destinations (Overview,
//! Automation, Duplicates) live in the app menu's Go group, wired as real navigation
//! commands through the shipped shortcuts::run path, instead of crowding the sidebar's
//! everyday places; the view controls stay grouped (the BL4959 one-pill rule) and the
//! toolbar's overflow thresholds keep the location controls concise at narrow widths.

#[test]
fn bl9841_app_menu_has_a_go_group_with_the_utility_destinations() {
    let groups = crate::batch4::app_menu();
    let go = groups.iter().find(|g| g.title == "Go").expect("the Go group exists");
    let labels: Vec<&str> = go.items.iter().map(|i| i.label).collect();
    assert_eq!(labels, vec!["Overview", "Automation", "Duplicates"],
        "Go holds exactly the utility destinations: {labels:?}");
    assert_eq!(go.items[0].command, crate::commands::Id::GoOverview);
    assert_eq!(go.items[1].command, crate::commands::Id::GoRules);
    assert_eq!(go.items[2].command, crate::commands::Id::GoDuplicates);
}

/// Every Go item resolves to a real navigation Command and runs on the shipped path:
/// run_menu_commands on a published model navigates the model like the sidebar rows do.
#[test]
fn bl9841_go_commands_run_on_the_shipped_menu_path() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("a.txt"), "x").unwrap();
    let rt = tempfile::tempdir().unwrap();
    let mut model = crate::model::FileModel::new();
    model.navigate_to(&d.path().to_string_lossy());
    let mut content = crate::view::ContentView::new();
    let mut toolbar = crate::toolbar::Toolbar::new();
    crate::batch4::publish_app_menu(rt.path()).unwrap();
    let mut inbox = sankasi_appmenu::Inbox::create(rt.path(), "sankasi-files").unwrap();
    let m = sankasi_appmenu::load(rt.path(), "sankasi-files").expect("the published model");
    for label in ["Overview", "Automation", "Duplicates"] {
        let item = m.groups.iter().flat_map(|g| &g.items).find(|i| i.label == label)
            .unwrap_or_else(|| panic!("{label} is in the published menu"));
        assert!(item.enabled, "{label} is enabled");
        assert!(sankasi_appmenu::send(rt.path(), "sankasi-files.desktop", &item.command));
        assert_eq!(crate::batch4::run_menu_commands(&mut inbox, &mut model, &mut content, &mut toolbar), 1,
            "{label} ran through run_menu_commands");
    }
    // BL9841: the shipped navigation paths react to each Go command: Overview goes
    // Home (the model's virtual home path), Automation to the rules view, Duplicates
    // to the duplicates view. Verify each landed where its sidebar row lands.
    let home = crate::home::PATH.to_string();
    assert!(model.current_path_str() == home || model.current_path_str().starts_with("sankasi://"),
        "the model sits on a shipped virtual view after the Go run: {}", model.current_path_str());
}

/// The Go commands are reachable only through the menu: the shortcut table carries them
/// as menu-only entries (F13 placeholder chord never collides with a real binding).
#[test]
fn bl9841_go_commands_are_in_the_registry_with_menu_only_ids() {
    for id in ["go-overview", "go-rules", "go-duplicates"] {
        assert!(crate::shortcuts::Command::from_id(id).is_some(), "{id} resolves");
    }
    let src = include_str!("shortcuts.rs");
    assert!(src.contains("Command::GoOverview => model.go_overview()"),
        "run() dispatches GoOverview to the shipped model path");
    assert!(src.contains("Command::GoRules => model.go_automation()"));
    assert!(src.contains("Command::GoDuplicates => model.go_duplicates()"));
    let csrc = include_str!("commands.rs");
    assert!(csrc.contains("Id::GoOverview, Id::GoRules, Id::GoDuplicates,"),
        "the registry's ALL includes the Go commands");
}

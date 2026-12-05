//! BL1990: the planner backend choice in Privacy & Security, with two fixture manifests.
use crate::ask_sankasi_backends as be;
use crate::panels::hits::{self, Act};

fn manifests() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for (name, net, desc) in [("local-fixture", false, "Runs on this computer"), ("cloud-fixture", true, "Asks a hosted model")] {
        std::fs::write(d.path().join(format!("{name}-exe")), "#!/bin/sh\n").unwrap();
        std::fs::write(d.path().join(format!("{name}.json")), format!(r#"{{"name":"{name}","executable":"{name}-exe","protocol":1,"network":{net},"description":"{desc}"}}"#)).unwrap();
    }
    d
}

fn pane_texts(state: &crate::state::SettingsState) -> Vec<String> {
    let theme = sankasi_ui::theme::Theme::dark();
    let mut buf = sankasi_toolkit::render::Renderer::new(1040, 2600);
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    state.draw_active_panel(&mut buf, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), 272, 16, 700);
    crate::panels::TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect())
}

#[test]
fn bl1990_lists_the_backends_defaults_to_the_rule_planner_persists_the_choice_and_disables_the_network_one_until_allowed() {
    let cfg = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", cfg.path());
    let d = manifests();
    be::set_dir(Some(d.path().to_path_buf()));
    let file = cfg.path().join("sankasi/desktop.json");
    let mut state = crate::state::SettingsState::new();
    state.jump_to_panel(crate::state::SettingsState::panel_from_env(Some("Privacy & Security")).unwrap());

    // the list and the default
    let names: Vec<String> = be::rows().iter().map(|r| r.name.clone()).collect();
    assert_eq!(names, ["rule", "cloud-fixture", "local-fixture"], "the built-in planner first, then the manifests by file name");
    assert_eq!(be::chosen(), "rule", "the built-in rule planner is the default");
    let texts = pane_texts(&state);
    for want in ["Built-in rule planner: no model, no network", "local-fixture", "cloud-fixture", "Needs network", "No network", "Allow network backends"] {
        assert!(texts.iter().any(|t| t.contains(want)), "the pane shows {want}: {texts:?}");
    }
    let acts: Vec<Act> = hits::all().into_iter().map(|h| h.act).collect();
    assert!(acts.contains(&Act::AskSankasiBackend("local-fixture".into())) && acts.contains(&Act::AskSankasiBackend("rule".into())));
    assert!(!acts.contains(&Act::AskSankasiBackend("cloud-fixture".into())), "the network backend is disabled until the switch is on");
    assert!(acts.contains(&Act::AskSankasiNetwork));
    assert!(be::choose("cloud-fixture").unwrap_err().contains("Allow network backends"));

    // choosing persists, and the service's own reader sees it
    assert!(crate::pane_clicks::click(&mut state, &Act::AskSankasiBackend("local-fixture".into())));
    assert_eq!(crate::desktop_config::load().ask_sankasi_backend, "local-fixture");
    assert_eq!(be::chosen(), "local-fixture");
    assert_eq!(sankasi_assistant::backends::chosen_backend(&file), "local-fixture", "the service applies it on its next request");
    assert!(!sankasi_assistant::backends::network_allowed(&file));

    // the switch enables the network backend
    assert!(crate::pane_clicks::click(&mut state, &Act::AskSankasiNetwork));
    assert!(be::allow_network() && sankasi_assistant::backends::network_allowed(&file));
    let _ = pane_texts(&state);
    assert!(hits::all().iter().any(|h| h.act == Act::AskSankasiBackend("cloud-fixture".into())), "now it can be chosen");
    assert!(crate::pane_clicks::click(&mut state, &Act::AskSankasiBackend("cloud-fixture".into())));
    assert_eq!(be::chosen(), "cloud-fixture");
    // switching the network off again returns to the built-in planner
    assert!(crate::pane_clicks::click(&mut state, &Act::AskSankasiNetwork));
    assert_eq!(be::chosen(), "rule");
    assert!(be::choose("nothing-installed").is_err());
    be::set_dir(None);
}

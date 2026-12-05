//! BL1978: the Ask Sankasi switch in Privacy & Security. Default off; turning it on saves the setting the service reads and tells the
//! service; turning it off makes the service's Propose return the disabled error; the summary lists the data categories.
use crate::ask_sankasi::{self, Service};
use crate::panels::hits::{self, Act};
use std::cell::RefCell;
use std::rc::Rc;

/// A stand-in for sankasi-assistant: it remembers what Settings told it and refuses Propose while off.
#[derive(Clone, Default)]
struct FakeAssistant(Rc<RefCell<(bool, Vec<bool>)>>);

impl FakeAssistant {
    fn propose(&self, _request: &str) -> Result<&'static str, String> {
        if self.0.borrow().0 {
            Ok("plan")
        } else {
            Err("Ask Sankasi is turned off. Turn it on in Settings > Privacy & Security.".into())
        }
    }
}

impl Service for FakeAssistant {
    fn set_enabled(&self, on: bool) -> Result<(), String> {
        let mut s = self.0.borrow_mut();
        s.0 = on;
        s.1.push(on);
        Ok(())
    }
}

#[test]
fn bl1978_the_switch_defaults_off_enabling_persists_and_tells_the_service_disabling_makes_propose_refuse_and_the_summary_lists_the_data() {
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
    let assistant = FakeAssistant::default();
    ask_sankasi::install_service(Some(Box::new(assistant.clone())));

    // default off, and the service (never told anything) refuses
    assert!(!ask_sankasi::enabled(), "off by default");
    assert!(!crate::desktop_config::load().ask_sankasi_enabled);
    assert!(assistant.propose("rename my photos").is_err());

    // the pane shows the switch (off) and the summary of what the service can see
    let mut state = crate::state::SettingsState::new();
    state.jump_to_panel(crate::state::SettingsState::panel_from_env(Some("Privacy & Security")).unwrap());
    let theme = sankasi_ui::theme::Theme::dark();
    let mut buf = sankasi_toolkit::render::Renderer::new(1040, 1400);
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    state.draw_active_panel(&mut buf, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), 272, 16, 700);
    let texts: Vec<String> = crate::panels::TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect());
    assert!(texts.iter().any(|t| t == "ASK SANKASI") && texts.iter().any(|t| t == "Ask Sankasi"), "{texts:?}");
    for (category, _) in ask_sankasi::DATA_CATEGORIES {
        assert!(texts.iter().any(|t| t.starts_with(&format!("{category}:"))), "the summary names {category}: {texts:?}");
    }
    assert!(hits::centre_of(&Act::AskSankasi).is_some(), "the switch is a control");

    // on: the setting is saved under the key the service reads, and the service is told
    hits::perform(&Act::AskSankasi).unwrap();
    assert!(ask_sankasi::enabled());
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(crate::desktop_config::config_path()).unwrap()).unwrap();
    assert_eq!(json[ask_sankasi::SETTING_KEY], true, "persisted in desktop.json");
    assert_eq!(assistant.0.borrow().1, vec![true], "the service was told");
    assert_eq!(assistant.propose("rename my photos"), Ok("plan"));

    // off again: persisted, told, and Propose returns the disabled error
    hits::perform(&Act::AskSankasi).unwrap();
    assert!(!ask_sankasi::enabled());
    assert_eq!(assistant.0.borrow().1, vec![true, false]);
    assert!(assistant.propose("rename my photos").unwrap_err().contains("turned off"));
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(crate::desktop_config::config_path()).unwrap()).unwrap();
    assert_eq!(json[ask_sankasi::SETTING_KEY], false);

    // the accessibility name says the state
    let (role, name) = crate::a11y_tree::describe(&Act::AskSankasi);
    assert_eq!(role, sankasi_toolkit::focus::Role::Switch);
    assert_eq!(name, "Ask Sankasi, off");
    ask_sankasi::install_service(None);
    crate::tenv::remove_var("XDG_CONFIG_HOME");
}

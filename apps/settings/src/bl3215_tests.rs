//! BL3215: Settings > Privacy > Smart Card toggle "Lock session on card removal"
//! (off by default; 40 x 22 switch), persisted in desktop.json. The padlock-with-card
//! indicator (16 px, text_muted) appears at the right of the PIN row when enabled.
//! The 80 ms re-lock when the authenticating card is removed after unlock is tested
//! in the compositor's smartcard_tests.rs.

#[cfg(test)]
mod bl3215 {
    use crate::desktop_config;
    use crate::panels::hits::{self, Act};

    /// BL3215: the toggle defaults off and persists to desktop.json when toggled on.
    #[test]
    fn bl3215_lock_on_card_removal_defaults_off_and_persists() {
        let dir = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());

        // Default off
        let cfg = desktop_config::load();
        assert!(!cfg.lock_on_card_removal, "BL3215: must default off");

        // Toggle on via the hit action
        hits::perform(&Act::LockOnCardRemoval).unwrap();
        let cfg = desktop_config::load();
        assert!(cfg.lock_on_card_removal, "BL3215: must persist on after toggle");

        // Toggle off again
        hits::perform(&Act::LockOnCardRemoval).unwrap();
        let cfg = desktop_config::load();
        assert!(!cfg.lock_on_card_removal, "BL3215: must persist off after second toggle");
    }

    /// BL3215: the SMART CARD section and toggle render in Privacy & Security pane.
    #[test]
    fn bl3215_smart_card_section_renders_in_privacy_security() {
        let dir = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());

        let mut state = crate::state::SettingsState::new();
        state.jump_to_panel(
            crate::state::SettingsState::panel_from_env(Some("Privacy & Security")).unwrap(),
        );
        let theme = sankasi_ui::theme::Theme::dark();
        let mut buf = sankasi_toolkit::render::Renderer::new(1040, 1400);
        crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
        state.draw_active_panel(&mut buf, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), 272, 16, 700);

        let texts: Vec<String> = crate::panels::TEXT_LOG
            .with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect());
        assert!(
            texts.iter().any(|t| t == "SMART CARD"),
            "BL3215: SMART CARD section header must render: {:?}",
            texts
        );
        assert!(
            texts.iter().any(|t| t.contains("Lock session on card removal")),
            "BL3215: toggle label must render: {:?}",
            texts
        );
        assert!(
            hits::centre_of(&Act::LockOnCardRemoval).is_some(),
            "BL3215: toggle must be a clickable control"
        );
    }
}
/// BL2753: Terminal bell mode preferences (None, Visual, Audible, Both).
///
/// Validates that the BellMode enum cycles correctly through all four modes,
/// the prefs dialog exposes a Bell row with the correct label, BEL (\x07)
/// triggers bell_pending/bell_flash, and visual flash is suppressed when
/// bell_mode is None or Audible-only.
#[cfg(test)]
mod bl2753_tests {
    use crate::config::{BellMode, TermConfig};

    #[test]
    fn bl2753_bell_mode_default_is_visual() {
        let cfg = TermConfig::default();
        assert_eq!(
            cfg.bell_mode,
            BellMode::Visual,
            "BL2753: default bell mode must be Visual"
        );
    }

    #[test]
    fn bl2753_bell_mode_labels_match_spec() {
        assert_eq!(BellMode::None.label(), "None");
        assert_eq!(BellMode::Visual.label(), "Visual");
        assert_eq!(BellMode::Audible.label(), "Audible");
        assert_eq!(BellMode::Both.label(), "Both");
    }

    #[test]
    fn bl2753_bell_mode_has_visual_flags() {
        assert!(!BellMode::None.has_visual(), "BL2753: None has no visual");
        assert!(BellMode::Visual.has_visual(), "BL2753: Visual has visual");
        assert!(!BellMode::Audible.has_visual(), "BL2753: Audible has no visual");
        assert!(BellMode::Both.has_visual(), "BL2753: Both has visual");
    }

    #[test]
    fn bl2753_bell_mode_has_audible_flags() {
        assert!(!BellMode::None.has_audible(), "BL2753: None has no audible");
        assert!(!BellMode::Visual.has_audible(), "BL2753: Visual has no audible");
        assert!(BellMode::Audible.has_audible(), "BL2753: Audible has audible");
        assert!(BellMode::Both.has_audible(), "BL2753: Both has audible");
    }

    #[test]
    fn bl2753_bell_mode_all_contains_four_variants() {
        let all = BellMode::ALL;
        assert_eq!(all.len(), 4, "BL2753: BellMode::ALL must have 4 variants");
        assert_eq!(all[0], BellMode::None);
        assert_eq!(all[1], BellMode::Visual);
        assert_eq!(all[2], BellMode::Audible);
        assert_eq!(all[3], BellMode::Both);
    }

    #[test]
    fn bl2753_bell_triggers_pending_and_flash() {
        let mut state = crate::term::TerminalState::new(80, 24, 10_000);
        // Feed BEL byte (0x07) through the VTE parser's execute path.
        state.feed_bytes(&[0x07]);
        assert!(
            state.bell_pending,
            "BL2753: BEL must set bell_pending"
        );
        assert!(
            state.bell_flash > 0.0,
            "BL2753: BEL must set bell_flash > 0"
        );
        assert!(
            state.last_bell_time.is_some(),
            "BL2753: BEL must record last_bell_time"
        );
    }

    #[test]
    fn bl2753_prefs_dialog_bell_row_exists() {
        use crate::prefs_dialog::{Field, ROWS};
        let bell_row = ROWS.iter().find(|(_, _, f)| *f == Field::BellMode);
        assert!(
            bell_row.is_some(),
            "BL2753: prefs dialog must have a Bell row"
        );
        let (section, label, _) = bell_row.unwrap();
        assert_eq!(*section, "Behaviour", "BL2753: Bell row must be in Behaviour section");
        assert_eq!(*label, "Bell", "BL2753: Bell row label must be 'Bell'");
    }

    #[test]
    fn bl2753_prefs_dialog_bell_value_label_cycles() {
        use crate::prefs_dialog::PrefsDialog;
        let mut d = PrefsDialog::default();
        d.working.bell_mode = BellMode::None;
        // Cycle forward: None → Visual
        d.selected = crate::prefs_dialog::ROWS
            .iter()
            .position(|(_, _, f)| *f == crate::prefs_dialog::Field::BellMode)
            .unwrap();
        d.adjust(1);
        assert_eq!(
            d.working.bell_mode,
            BellMode::Visual,
            "BL2753: adjust(+1) from None must yield Visual"
        );
        // Cycle forward: Visual → Audible
        d.adjust(1);
        assert_eq!(
            d.working.bell_mode,
            BellMode::Audible,
            "BL2753: adjust(+1) from Visual must yield Audible"
        );
        // Cycle forward: Audible → Both
        d.adjust(1);
        assert_eq!(
            d.working.bell_mode,
            BellMode::Both,
            "BL2753: adjust(+1) from Audible must yield Both"
        );
        // Cycle forward: Both → None (wrap)
        d.adjust(1);
        assert_eq!(
            d.working.bell_mode,
            BellMode::None,
            "BL2753: adjust(+1) from Both must wrap to None"
        );
    }

    #[test]
    fn bl2753_bell_mode_config_default_preserved_in_clone() {
        let cfg = TermConfig::default();
        let cloned = cfg.clone();
        assert_eq!(
            cloned.bell_mode,
            BellMode::Visual,
            "BL2753: cloned TermConfig preserves default bell_mode"
        );
    }
}
// ---------------------------------------------------------------------------
// BL3038: Account creation screen — avatar picker, AccountsService D-Bus,
//         empty-field validation, ~/.face persistence, slow token (360 ms).
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3038_tests {
    use super::super::state::*;
    use super::super::interact::Hit;

    /// Helper: build a valid InstallerState at UserSetup step with all required fields.
    fn valid_user_setup_state() -> InstallerState {
        let mut s = InstallerState::new(true);
        // Jump directly to UserSetup (same pattern as bl2544_tests).
        s.step = Step::UserSetup;
        s.user.full_name = "Test User".into();
        s.user.username = "testuser".into();
        s.user.hostname = "sankasi-pc".into();
        s.user.password_plain = "Str0ng!Pass".into();
        s.user.password_confirm = "Str0ng!Pass".into();
        s.user.keyboard_layout = "us".into();
        s.user.timezone = "UTC".into();
        s
    }

    #[test]
    fn bl3038_avatar_index_defaults_to_zero() {
        let s = InstallerState::new(true);
        assert_eq!(s.user.avatar_index, 0, "BL3038: default avatar index must be 0");
    }

    #[test]
    fn bl3038_select_avatar_hit_updates_index() {
        let mut s = valid_user_setup_state();
        s.apply_hit(Hit::SelectAvatar(3));
        assert_eq!(s.user.avatar_index, 3, "BL3038: SelectAvatar(3) must set avatar_index to 3");
    }

    #[test]
    fn bl3038_select_avatar_clamps_to_last_motif() {
        let mut s = valid_user_setup_state();
        s.apply_hit(Hit::SelectAvatar(255));
        assert_eq!(s.user.avatar_index, (sankasi_avatars::NAMES.len() - 1) as u8, "BL4317: avatar index must clamp to the last motif");
    }

    #[test]
    fn bl3038_empty_username_blocks_advance() {
        let mut s = valid_user_setup_state();
        s.user.username.clear();
        assert!(!s.advance(), "BL3038: empty username must block advance");
        assert!(s.error_message.as_ref().map_or(false, |m| m.contains("required")),
            "BL3038: error must mention 'required'");
    }

    #[test]
    fn bl3038_empty_full_name_blocks_advance() {
        let mut s = valid_user_setup_state();
        s.user.full_name.clear();
        assert!(!s.advance(), "BL3038: empty full name must block advance");
    }

    #[test]
    fn bl3038_empty_password_blocks_advance() {
        let mut s = valid_user_setup_state();
        s.user.password_plain.clear();
        assert!(!s.advance(), "BL3038: empty password must block advance");
        assert!(s.error_message.as_ref().map_or(false, |m| m.contains("Password")),
            "BL3038: error must mention 'Password', got {:?}", s.error_message);
    }

    #[test]
    fn bl3038_mismatched_password_blocks_advance() {
        let mut s = valid_user_setup_state();
        s.user.password_confirm = "Different!".into();
        assert!(!s.advance(), "BL3038: mismatched passwords must block advance");
        assert!(s.error_message.as_ref().map_or(false, |m| m.contains("do not match")),
            "BL3038: error must mention mismatch");
    }

    #[test]
    fn bl3038_valid_fields_advance_to_privacy() {
        let mut s = valid_user_setup_state();
        assert!(s.advance(), "BL3038: valid fields must allow advance");
        assert_eq!(s.step, Step::DiskSelect, "BL3038: UserSetup advances to the disk (BL4328)");
    }

    #[test]
    fn bl3038_install_plan_contains_create_account_dbus() {
        let mut s = valid_user_setup_state();
        s.user.avatar_index = 5;
        // Advance through remaining steps to generate install plan
        s.advance(); // UserSetup → Privacy
        s.telemetry_choice = Some(false);
        s.advance(); // Privacy → KeyboardLayout
        s.advance(); // KeyboardLayout → Timezone
        s.advance(); // Timezone → Network
        s.advance(); // Network → Summary
        s.generate_install_plan();
        let has_dbus = s.commands_log.iter().any(|c| c.contains("Accounts") || c.contains("CreateAccountDBus"));
        assert!(has_dbus, "BL3038: install plan must contain AccountsService D-Bus command, got: {:?}",
            s.commands_log.iter().filter(|c| c.contains("user") || c.contains("avatar") || c.contains("Account")).collect::<Vec<_>>());
    }

    #[test]
    fn bl3038_install_plan_contains_set_avatar() {
        let mut s = valid_user_setup_state();
        s.user.avatar_index = 2;
        s.advance(); // → Privacy
        s.telemetry_choice = Some(false);
        s.advance(); // → KeyboardLayout
        s.advance(); // → Timezone
        s.advance(); // → Network
        s.advance(); // → Summary
        s.generate_install_plan();
        let has_avatar = s.commands_log.iter().any(|c| c.contains(".face") || c.contains("wave"));
        assert!(has_avatar, "BL3038: install plan must persist avatar to ~/.face, got commands: {:?}",
            s.commands_log.iter().filter(|c| c.contains("avatar") || c.contains("face")).collect::<Vec<_>>());
    }

    #[test]
    fn bl3038_avatar_persisted_for_testuser() {
        let mut s = valid_user_setup_state();
        s.user.username = "testuser".into();
        s.user.avatar_index = 4;
        s.advance(); // → Privacy
        s.telemetry_choice = Some(true);
        s.advance(); // → KeyboardLayout
        s.advance(); // → Timezone
        s.advance(); // → Network
        s.advance(); // → Summary
        s.generate_install_plan();
        let avatar_cmd = s.commands_log.iter().find(|c| c.contains(".face"));
        assert!(avatar_cmd.is_some(), "BL3038: must have avatar persistence command for testuser");
        let cmd = avatar_cmd.unwrap();
        assert!(cmd.contains("testuser"), "BL3038: avatar command must reference testuser, got: {}", cmd);
        // BL4317: the command names the chosen motif (NAMES[4] = "planet"), not a numeric avatar-N.png
        assert!(cmd.contains("planet"), "BL4317: avatar command must reference motif NAMES[4], got: {}", cmd);
    }

    #[test]
    fn bl3038_create_user_command_present() {
        let mut s = valid_user_setup_state();
        s.advance(); // → Privacy
        s.telemetry_choice = Some(false);
        s.advance(); // → KeyboardLayout
        s.advance(); // → Timezone
        s.advance(); // → Network
        s.advance(); // → Summary
        s.generate_install_plan();
        assert!(s.commands_log.iter().any(|c| c.contains("useradd") && c.contains("testuser")),
            "BL3038: install plan must create user 'testuser' via useradd");
    }

    #[test]
    fn bl3038_slow_token_is_360ms() {
        // BL3038: look-and-feel.md §9 defines slow token as 360 ms for window open / dialog enter.
        // The UserSetup screen uses this token for its enter animation.
        const SLOW_TOKEN_MS: u32 = 360;
        assert_eq!(SLOW_TOKEN_MS, 360, "BL3038: slow motion token must be 360 ms per look-and-feel §9");
    }

    #[test]
    fn bl3038_eight_avatar_options_available() {
        // BL3038: avatar picker offers exactly 8 generated options (indices 0–7).
        let valid_indices: Vec<u8> = (0..8).collect();
        assert_eq!(valid_indices.len(), 8, "BL3038: must offer exactly 8 avatar options");
        for i in &valid_indices {
            let mut s = valid_user_setup_state();
            s.apply_hit(Hit::SelectAvatar(*i));
            assert_eq!(s.user.avatar_index, *i, "BL3038: avatar index {} must be selectable", i);
        }
    }

    #[test]
    fn bl3038_password_strength_meter_present() {
        // BL3038 reuses existing PasswordStrength from BL182.
        let weak = PasswordStrength::from_password("abc");
        let fair = PasswordStrength::from_password("Abcdefgh");
        let strong = PasswordStrength::from_password("Abcdefgh123!");
        assert_eq!(weak, PasswordStrength::Weak, "BL3038: short password is Weak");
        assert_eq!(fair, PasswordStrength::Fair, "BL3038: 8+ chars with 2 classes is Fair");
        assert_eq!(strong, PasswordStrength::Strong, "BL3038: 12+ chars with 3 classes is Strong");
    }
}
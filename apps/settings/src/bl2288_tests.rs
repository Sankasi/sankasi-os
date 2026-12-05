//! BL2288 (settings/users, P1): Users writes go through AccountsService with polkit authorisation.
//!
//! Changing real name, account type, password and automatic login call the matching
//! AccountsService methods with polkit authorisation, and a refusal shows the reason
//! beside the account and leaves the list unchanged.
//!
//! Test: a Settings test with the fake daemon records the calls for each action,
//! with a fake polkit allowing and denying, and asserts values in the list after
//! success and the unchanged value plus in-row reason after denial.

use super::accounts::{self, FakeAccountsService};

fn with_fake<F: FnOnce(&FakeAccountsService)>(f: F) {
    let fa = FakeAccountsService::new();
    accounts::install_fake_accounts(fa.clone());
    f(&fa);
    accounts::remove_fake_accounts();
}

// ── Real name ────────────────────────────────────────────────────────────────

#[test]
fn bl2288_set_real_name_succeeds_with_polkit_allowed() {
    with_fake(|fa| {
        fa.set_polkit_allows(true);
        accounts::set_real_name("robin", "Alice Sankasi").unwrap();

        let users = accounts::list_users();
        let sankasi = users.iter().find(|u| u.username == "robin").unwrap();
        assert_eq!(
            sankasi.real_name, "Alice Sankasi",
            "BL2288: real name must update after successful set_real_name"
        );

        let calls = fa.calls();
        assert!(
            calls.iter().any(|c| c.contains("SetRealName robin Alice Sankasi")),
            "BL2288: SetRealName call must be recorded: {:?}",
            calls
        );
    });
}

#[test]
fn bl2288_set_real_name_denied_leaves_value_unchanged() {
    with_fake(|fa| {
        fa.set_polkit_allows(false);
        let original = accounts::list_users()
            .iter()
            .find(|u| u.username == "robin")
            .unwrap()
            .real_name
            .clone();

        let result = accounts::set_real_name("robin", "Denied Name");
        assert!(result.is_err(), "BL2288: set_real_name must fail when polkit denies");
        assert!(
            result.unwrap_err().contains("refused"),
            "BL2288: denial reason must mention refusal"
        );

        let users = accounts::list_users();
        let sankasi = users.iter().find(|u| u.username == "robin").unwrap();
        assert_eq!(
            sankasi.real_name, original,
            "BL2288: real name must remain unchanged after polkit denial"
        );
    });
}

// ── Account type ─────────────────────────────────────────────────────────────

#[test]
fn bl2288_set_account_type_succeeds_with_polkit_allowed() {
    with_fake(|fa| {
        fa.set_polkit_allows(true);
        // sankasi starts as admin; change to standard.
        accounts::set_account_type("robin", false).unwrap();

        let users = accounts::list_users();
        let sankasi = users.iter().find(|u| u.username == "robin").unwrap();
        assert!(
            !sankasi.is_admin,
            "BL2288: account type must change to standard after successful set_account_type"
        );

        let calls = fa.calls();
        assert!(
            calls.iter().any(|c| c.contains("SetAccountType robin type=0")),
            "BL2288: SetAccountType call must be recorded: {:?}",
            calls
        );
    });
}

#[test]
fn bl2288_set_account_type_denied_leaves_value_unchanged() {
    with_fake(|fa| {
        fa.set_polkit_allows(false);
        let original_admin = accounts::list_users()
            .iter()
            .find(|u| u.username == "robin")
            .unwrap()
            .is_admin;

        let result = accounts::set_account_type("robin", !original_admin);
        assert!(result.is_err(), "BL2288: set_account_type must fail when polkit denies");
        assert!(
            result.unwrap_err().contains("refused"),
            "BL2288: denial reason must mention refusal"
        );

        let users = accounts::list_users();
        let sankasi = users.iter().find(|u| u.username == "robin").unwrap();
        assert_eq!(
            sankasi.is_admin, original_admin,
            "BL2288: account type must remain unchanged after polkit denial"
        );
    });
}

// ── Password ─────────────────────────────────────────────────────────────────

#[test]
fn bl2288_change_password_succeeds_with_correct_old_password() {
    with_fake(|fa| {
        fa.set_polkit_allows(true);
        accounts::change_password("current-pass", "new-secure-pass").unwrap();

        let calls = fa.calls();
        assert!(
            calls.iter().any(|c| c.contains("SetPassword")),
            "BL2288: SetPassword call must be recorded: {:?}",
            calls
        );

        // Verify the new password works for a subsequent change.
        accounts::change_password("new-secure-pass", "another-pass").unwrap();
    });
}

#[test]
fn bl2288_change_password_denied_with_wrong_old_password() {
    with_fake(|fa| {
        fa.set_polkit_allows(true);
        let result = accounts::change_password("wrong-password", "new-pass");
        assert!(result.is_err(), "BL2288: change_password must fail with wrong old password");
        assert!(
            result.unwrap_err().contains("incorrect"),
            "BL2288: denial reason must mention incorrect password"
        );
    });
}

// ── Automatic login ──────────────────────────────────────────────────────────

#[test]
fn bl2288_set_autologin_succeeds_with_polkit_allowed() {
    with_fake(|fa| {
        fa.set_polkit_allows(true);
        accounts::set_autologin_user(Some("robin")).unwrap();

        let autologin = fa.get_autologin_user();
        assert_eq!(
            autologin.as_deref(),
            Some("robin"),
            "BL2288: autologin must be set to robin after successful set_autologin_user"
        );
    });
}

#[test]
fn bl2288_clear_autologin_succeeds() {
    with_fake(|fa| {
        fa.set_polkit_allows(true);
        accounts::set_autologin_user(Some("robin")).unwrap();
        accounts::set_autologin_user(None).unwrap();

        let autologin = fa.get_autologin_user();
        assert!(
            autologin.is_none(),
            "BL2288: autologin must be cleared after set_autologin_user(None)"
        );
    });
}

// ── Combined: all four actions with polkit toggle ────────────────────────────

#[test]
fn bl2288_all_actions_record_calls_and_respect_polkit() {
    with_fake(|fa| {
        // Phase 1: polkit allows — all actions succeed.
        fa.set_polkit_allows(true);

        accounts::set_real_name("robin", "Test User").unwrap();
        accounts::set_account_type("robin", false).unwrap();
        accounts::change_password("current-pass", "test-pass").unwrap();
        accounts::set_autologin_user(Some("robin")).unwrap();

        let users = accounts::list_users();
        let sankasi = users.iter().find(|u| u.username == "robin").unwrap();
        assert_eq!(sankasi.real_name, "Test User");
        assert!(!sankasi.is_admin);
        assert_eq!(fa.get_autologin_user().as_deref(), Some("robin"));

        let calls = fa.calls();
        assert!(calls.iter().any(|c| c.contains("SetRealName")));
        assert!(calls.iter().any(|c| c.contains("SetAccountType")));
        assert!(calls.iter().any(|c| c.contains("SetPassword")));

        // Phase 2: polkit denies — real name and account type changes are refused.
        fa.set_polkit_allows(false);

        let denied_name = accounts::set_real_name("robin", "Denied User");
        assert!(denied_name.is_err());
        assert!(denied_name.unwrap_err().contains("refused"));

        let denied_type = accounts::set_account_type("robin", true);
        assert!(denied_type.is_err());
        assert!(denied_type.unwrap_err().contains("refused"));

        // Values must remain from phase 1.
        let users = accounts::list_users();
        let sankasi = users.iter().find(|u| u.username == "robin").unwrap();
        assert_eq!(
            sankasi.real_name, "Test User",
            "BL2288: real name must not change after polkit denial"
        );
        assert!(
            !sankasi.is_admin,
            "BL2288: account type must not change after polkit denial"
        );
    });
}
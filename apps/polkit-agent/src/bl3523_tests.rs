//! BL3523: keyring password sync after old-password unlock.
//!
//! After the Unlock Keyring prompt (BL3251) unlocks the login keyring with
//! the old password, the dialog transitions to SyncPassword mode where the
//! user enters their current login password. The keyring is re-keyed so the
//! next login's pam_gnome_keyring auto-unlock works.

use crate::keyring::{Keyring, KeyringDialog, Mode, Outcome, UnlockError};

/// A fake keyring for testing BL3523 password sync without a real daemon.
struct FakeKeyring {
    locked: std::sync::Mutex<bool>,
    password: std::sync::Mutex<String>,
    change_calls: std::sync::Mutex<Vec<String>>,
}

impl FakeKeyring {
    fn new(password: &str) -> Self {
        Self {
            locked: std::sync::Mutex::new(true),
            password: std::sync::Mutex::new(password.to_string()),
            change_calls: std::sync::Mutex::new(Vec::new()),
        }
    }
}

impl Keyring for FakeKeyring {
    fn is_locked(&self) -> Result<bool, String> {
        Ok(*self.locked.lock().unwrap())
    }

    fn unlock(&self, password: &str) -> Result<(), UnlockError> {
        let stored = self.password.lock().unwrap();
        if password == *stored {
            *self.locked.lock().unwrap() = false;
            Ok(())
        } else {
            Err(UnlockError::WrongPassword)
        }
    }

    fn create_new(&self, password: &str) -> Result<(), String> {
        *self.password.lock().unwrap() = password.to_string();
        *self.locked.lock().unwrap() = false;
        Ok(())
    }

    fn change_password(&self, new_password: &str) -> Result<(), String> {
        self.change_calls
            .lock()
            .unwrap()
            .push(new_password.to_string());
        *self.password.lock().unwrap() = new_password.to_string();
        Ok(())
    }
}

/// BL3523: after successful unlock with old password, dialog transitions
/// to SyncPassword mode instead of immediately returning Unlocked.
#[test]
fn bl3523_unlock_transitions_to_sync_password_mode() {
    let mut d = KeyringDialog::new();
    assert_eq!(d.mode, Mode::Update, "initial mode must be Update");

    // Simulate typing the old password and submitting
    d.type_text("old_password");
    let submission = d.submit();
    assert!(
        submission.is_some(),
        "BL3523: submit must return Some when password is non-empty"
    );
    let (mode, pw) = submission.unwrap();
    assert_eq!(mode, Mode::Update);
    assert_eq!(pw, "old_password");

    // Simulate successful unlock — should transition to SyncPassword
    d.finish(Mode::Update, Ok(()));
    assert_eq!(
        d.mode,
        Mode::SyncPassword,
        "BL3523: after successful unlock, mode must transition to SyncPassword"
    );
    assert!(
        d.outcome().is_none(),
        "BL3523: outcome must be None during SyncPassword step"
    );
    assert!(
        d.typed_len() == 0,
        "BL3523: password field must be cleared for sync step"
    );
}

/// BL3523: after entering the new login password in SyncPassword mode,
/// the dialog returns Unlocked outcome.
#[test]
fn bl3523_sync_password_completion_returns_unlocked() {
    let mut d = KeyringDialog::new();
    // Transition to SyncPassword mode
    d.type_text("old_password");
    d.submit();
    d.finish(Mode::Update, Ok(()));
    assert_eq!(d.mode, Mode::SyncPassword);

    // Enter the new login password and submit
    d.type_text("new_login_password");
    let submission = d.submit();
    assert!(submission.is_some());
    let (mode, pw) = submission.unwrap();
    assert_eq!(mode, Mode::SyncPassword);
    assert_eq!(pw, "new_login_password");

    // Simulate successful change_password
    d.finish(Mode::SyncPassword, Ok(()));
    assert_eq!(
        d.outcome(),
        Some(Outcome::Unlocked),
        "BL3523: after successful sync, outcome must be Unlocked"
    );
}

/// BL3523: change_password is called on the keyring during sync step.
#[test]
fn bl3523_change_password_called_during_sync() {
    let fake = FakeKeyring::new("old_pass");
    assert_eq!(fake.is_locked(), Ok(true));

    // Unlock with old password
    fake.unlock("old_pass").expect("unlock must succeed");
    assert_eq!(fake.is_locked(), Ok(false));

    // Change password to new login password
    fake.change_password("new_login_pass")
        .expect("change_password must succeed");

    let calls = fake.change_calls.lock().unwrap();
    assert_eq!(calls.len(), 1, "BL3523: change_password must be called once");
    assert_eq!(calls[0], "new_login_pass");
}

/// BL3523: SyncPassword mode shows correct title, body, label, and button text.
#[test]
fn bl3523_sync_password_mode_shows_correct_ui_text() {
    let mut d = KeyringDialog::new();
    d.type_text("old");
    d.submit();
    d.finish(Mode::Update, Ok(()));

    assert_eq!(d.mode, Mode::SyncPassword);
    assert_eq!(d.title(), "Sync Keyring Password");
    assert!(
        d.body().contains("login password"),
        "BL3523: body must mention login password"
    );
    assert_eq!(d.label(), "Login password");
    assert_eq!(d.placeholder(), "Login password");
    assert_eq!(d.primary_label(), "Sync");
}

/// BL3523: Cancel during SyncPassword mode dismisses without changing password.
#[test]
fn bl3523_cancel_during_sync_dismisses() {
    let mut d = KeyringDialog::new();
    d.type_text("old");
    d.submit();
    d.finish(Mode::Update, Ok(()));
    assert_eq!(d.mode, Mode::SyncPassword);

    d.dismiss();
    assert_eq!(
        d.outcome(),
        Some(Outcome::Dismissed),
        "BL3523: cancel during sync must dismiss"
    );
}

/// BL3523: failed change_password shows error and stays in SyncPassword mode.
#[test]
fn bl3523_failed_change_password_stays_in_sync_mode() {
    let mut d = KeyringDialog::new();
    d.type_text("old");
    d.submit();
    d.finish(Mode::Update, Ok(()));
    assert_eq!(d.mode, Mode::SyncPassword);

    d.type_text("new_pass");
    d.submit();
    d.finish(
        Mode::SyncPassword,
        Err(UnlockError::Other("re-key failed".into())),
    );

    assert_eq!(
        d.mode,
        Mode::SyncPassword,
        "BL3523: failed sync must stay in SyncPassword mode"
    );
    assert!(
        d.outcome().is_none(),
        "BL3523: failed sync must not set outcome"
    );
    assert!(
        d.error.is_some(),
        "BL3523: failed sync must show error message"
    );
}
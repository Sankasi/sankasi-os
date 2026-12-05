//! sankasi-keyring-prompt: at session start, if the login keyring is still locked (the login password did not unlock it), ask for the old
//! password or a new keyring (BL3251, docs/design/camera-settings-polkit-keyring.md Part 3). Silent when the keyring is unlocked.

use sankasi_polkit_agent::keyring::{should_prompt, Keyring, Outcome, SecretServiceKeyring};
use std::sync::Arc;

fn main() {
    env_logger::init();
    let keyring = SecretServiceKeyring::default();
    // pam_gnome_keyring has unlocked it by now when the password matched; the Secret Service may need a moment to answer at session start
    let mut locked = false;
    for _ in 0..5 {
        match keyring.is_locked() {
            Ok(l) => {
                locked = l;
                break;
            }
            Err(e) => {
                log::debug!("keyring state not known yet: {e}");
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        }
    }
    if !locked || !should_prompt(&keyring) {
        return;
    }
    let outcome = sankasi_polkit_agent::keyring_ui::run_prompt(Arc::new(keyring));
    log::info!("keyring prompt: {outcome:?}");
    if outcome == Outcome::Dismissed {
        // the keyring stays locked; apps that need secrets fail gracefully
        std::process::exit(0);
    }
}

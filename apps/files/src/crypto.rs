//! BL1677: encrypted volume unlock (files-browser-ux.txt p.19, Disk and encryption). A locked LUKS device in the sidebar
//! has a lock badge; clicking it asks for the passphrase in a Sankasi dialog and hands it to udisks2 over D-Bus, which
//! unlocks it and then mounts it. The passphrase is never put on a command line or in a log; a wrong one is an inline
//! error with the field cleared for another try. Eject unmounts, locks the device again and then ejects the drive.
use crate::dialogs::{ActiveDialog, UnlockDialog};
use crate::drives::udisks::{Client, UnlockError};
use crate::drives::Drive;
use crate::model::FileModel;

impl FileModel {
    /// A locked drive was chosen: ask for its passphrase.
    pub fn open_unlock(&mut self, drive: &Drive) {
        self.error_message = None;
        self.active_dialog = Some(ActiveDialog::Unlock(UnlockDialog { label: drive.label.clone(), object_path: drive.object_path.clone(), passphrase: String::new(), error: None }));
    }

    /// Unlock with what was typed: udisks2 unlocks, then the cleartext volume is mounted and opened.
    pub fn unlock_submit(&mut self) {
        let Some(ActiveDialog::Unlock(d)) = self.active_dialog.as_mut() else { return };
        if d.passphrase.is_empty() {
            d.error = Some("Type the passphrase first.".into());
            return;
        }
        let mut secret = std::mem::take(&mut d.passphrase).into_bytes();
        let (path, label) = (d.object_path.clone(), d.label.clone());
        let result = match Client::system() {
            Err(e) => Err(UnlockError::Failed(e)),
            Ok(client) => {
                let text = String::from_utf8_lossy(&secret).into_owned();
                let r = client.unlock(&path, &text).and_then(|clear| client.mount(&clear).map_err(UnlockError::Failed));
                drop(text);
                r
            }
        };
        secret.fill(0); // the typed secret does not outlive the call
        match result {
            Ok(mount_point) => {
                self.active_dialog = None;
                self.error_message = None;
                self.navigate_to(&mount_point.to_string_lossy());
                self.op_notice = Some(format!("\u{201c}{label}\u{201d} is unlocked."));
            }
            Err(UnlockError::WrongPassphrase) => {
                if let Some(ActiveDialog::Unlock(d)) = self.active_dialog.as_mut() {
                    d.error = Some("That passphrase did not unlock it. Check it and try again.".into());
                }
            }
            Err(UnlockError::Failed(e)) => {
                if let Some(ActiveDialog::Unlock(d)) = self.active_dialog.as_mut() {
                    d.error = Some(format!("Could not unlock {label}: {}", crate::ops::redact(&e)));
                }
            }
        }
    }
}

/// The dialog's keys: Enter unlocks, Escape cancels, Backspace edits. Tab is left to the focus ring.
pub fn key(model: &mut FileModel, key: u32, focused: Option<&str>) -> bool {
    let Some(ActiveDialog::Unlock(d)) = model.active_dialog.as_mut() else { return false };
    if key == 15 {
        return false;
    }
    match key {
        1 => model.close_dialog(),
        28 if focused == Some("UnlockCancel") => model.close_dialog(),
        28 => model.unlock_submit(),
        14 => {
            d.passphrase.pop();
            d.error = None;
        }
        _ => {}
    }
    true
}

/// Typed text goes to the passphrase field.
pub fn text(model: &mut FileModel, text: &str) -> bool {
    let Some(ActiveDialog::Unlock(d)) = model.active_dialog.as_mut() else { return false };
    d.passphrase.extend(text.chars().filter(|c| !c.is_control()).take(512usize.saturating_sub(d.passphrase.chars().count())));
    d.error = None;
    true
}

//! BL2713: which default avatar the signed-in account chose (`~/.config/sankasi/avatar`, the avatar's name). Kept out of the Users pane's
//! own code (BL1589 foreign-values): the pane asks, this keeps the file.
use std::path::PathBuf;

pub(crate) fn file() -> Option<PathBuf> {
    crate::tenv::var("HOME").ok().map(|h| PathBuf::from(h).join(".config/sankasi/avatar"))
}

/// Remember the chosen default (its name).
pub(crate) fn save(name: &str) {
    let Some(f) = file() else { return };
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&f, name);
}

/// Forget it (the person chose a photo of their own).
pub(crate) fn clear() {
    if let Some(f) = file() {
        let _ = std::fs::remove_file(f);
    }
}

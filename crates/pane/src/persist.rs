// SPDX-License-Identifier: Apache-2.0
//! The state file: written whole to a temporary file and renamed over the old one, so a crash leaves the old state or the new
//! one, never half of either; readable by its owner only.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use crate::model::{PaneError, PaneModel};

fn temp_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".tmp");
    path.with_file_name(name)
}

/// Writes `text` to `path` (creating its folder), atomically, readable by its owner only.
pub fn write_text_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = temp_path(path);
    {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

/// Writes `model` to `path` (creating its folder), atomically.
pub fn save_atomic(path: &Path, model: &PaneModel) -> std::io::Result<()> {
    write_text_atomic(path, &model.to_json())
}

/// Reads the state file. `Ok(None)` when there is none (a first start). A file that cannot be read is set aside as
/// `<name>.bad` (so the next start does not trip over it, and the owner can look at it) and reported.
pub fn load(path: &Path) -> Result<Option<PaneModel>, PaneError> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(PaneError::Format(e.to_string())),
    };
    match PaneModel::from_json(&text) {
        Ok(m) => Ok(Some(m)),
        Err(e) => {
            let mut bad = path
                .file_name()
                .map(|n| n.to_os_string())
                .unwrap_or_default();
            bad.push(".bad");
            let _ = std::fs::rename(path, path.with_file_name(bad));
            Err(e)
        }
    }
}

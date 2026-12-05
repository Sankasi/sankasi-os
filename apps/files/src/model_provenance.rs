//! BL1609: files copied in from a remote location (SFTP, SMB, ...) by Files' own paste/transfer path get
//! their origin recorded. A child of `model`.
use super::{ActiveDialog, FileModel};
use std::collections::HashSet;
use std::path::PathBuf;

/// A paste that started from remote sources: what was in the destination before, and where each copy came from.
#[derive(Clone, Debug)]
pub struct RemotePaste {
    dest: PathBuf,
    before: HashSet<PathBuf>,
    /// (source folder entry, remote label) for every remote source.
    sources: Vec<(PathBuf, String)>,
}

fn listing(dir: &std::path::Path) -> HashSet<PathBuf> {
    std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

fn files_under(path: &std::path::Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        if let Ok(rd) = std::fs::read_dir(path) {
            for e in rd.flatten() {
                files_under(&e.path(), out);
            }
        }
    } else if path.is_file() {
        out.push(path.to_path_buf());
    }
}

impl FileModel {
    /// Test helper: put paths on the clipboard as a copy.
    #[cfg(test)]
    pub fn set_clipboard_for_test(&mut self, paths: Vec<PathBuf>) {
        self.clipboard = paths;
        self.clip_op = Some(super::ClipOp::Copy);
    }

    /// Called when a paste starts: remember it when any source is on a remote location.
    pub(super) fn begin_remote_paste_tracking(&mut self) {
        let sources: Vec<(PathBuf, String)> = self.clipboard.iter().filter_map(|s| crate::provenance::remote_label(s).map(|l| (s.clone(), l))).collect();
        if sources.is_empty() {
            return;
        }
        self.remote_paste = Some(RemotePaste { before: listing(&self.current), dest: self.current.clone(), sources });
    }

    /// Once the copy has finished (no transfer running, no conflict or progress sheet open), record the origin of
    /// every file that arrived. Called from the event loop through `poll_transfer`.
    pub(super) fn finish_remote_paste_if_idle(&mut self) {
        if self.remote_paste.is_none() || self.transfer.is_some() {
            return;
        }
        if matches!(self.active_dialog, Some(ActiveDialog::Conflict(_)) | Some(ActiveDialog::CopyProgress(_))) {
            return;
        }
        let Some(rp) = self.remote_paste.take() else { return };
        for new in listing(&rp.dest).difference(&rp.before) {
            // The source it was copied from: the remote entry with the same stem (names may gain " (1)").
            let name = new.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let src = rp.sources.iter().find(|(s, _)| s.file_name().is_some_and(|n| name.starts_with(&*n.to_string_lossy().split('.').next().unwrap_or("")))).or_else(|| rp.sources.first());
            let Some((src, label)) = src else { continue };
            let mut files = vec![];
            files_under(new, &mut files);
            for f in files {
                let source_file = if new.is_dir() { src.join(f.strip_prefix(new).unwrap_or(&f)) } else { src.clone() };
                crate::provenance::adopt_remote_copy(&f, &source_file, label);
            }
        }
    }
}

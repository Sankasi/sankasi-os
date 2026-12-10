//! BL1918: Mount configuration (Linux Expert, admin only). A read view of `/etc/fstab` and the systemd mount units, and edits
//! that are validated with `findmnt --verify` before they are written, authorised through polkit for that exact operation,
//! and rolled back from a backup, byte for byte, when validation or the mount fails.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::dialogs::{PanelDialog, PanelLine, Tone};
use crate::perms::{AuthDecision, Authorizer};
use std::path::{Path, PathBuf};

pub const ACTION: &str = "org.sankasi.files.edit-mount-config";

/// Who may see this view: root, or a member of an administrator group.
pub fn is_admin() -> bool {
    if unsafe { libc::geteuid() } == 0 {
        return true;
    }
    let mut groups = vec![0 as libc::gid_t; 64];
    let n = unsafe { libc::getgroups(groups.len() as i32, groups.as_mut_ptr()) };
    if n <= 0 { return false; }
    groups.truncate(n as usize);
    groups.iter().any(|g| {
        let gr = unsafe { libc::getgrgid(*g) };
        if gr.is_null() { return false; }
        let name = unsafe { std::ffi::CStr::from_ptr((*gr).gr_name) }.to_string_lossy().into_owned();
        matches!(name.as_str(), "sudo" | "wheel" | "admin")
    })
}

/// The validation of a candidate fstab (`findmnt --verify`).
pub trait Verifier {
    fn verify(&self, fstab: &Path) -> Result<(), String>;
}

/// Trying the written configuration (does it mount?).
pub trait Mounter {
    fn mount(&self, fstab: &Path) -> Result<(), String>;
}

pub struct Findmnt;
impl Verifier for Findmnt {
    fn verify(&self, fstab: &Path) -> Result<(), String> {
        let out = std::process::Command::new("findmnt").args(["--verify", "--tab-file"]).arg(fstab).output().map_err(|e| format!("findmnt is not available: {e}"))?;
        if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stdout).trim().to_string() + String::from_utf8_lossy(&out.stderr).trim()) }
    }
}

/// `mount -a --fake -T <fstab>`: every entry is processed as a mount would, without mounting.
pub struct FakeMount;
impl Mounter for FakeMount {
    fn mount(&self, fstab: &Path) -> Result<(), String> {
        let out = std::process::Command::new("mount").args(["-a", "--fake", "-T"]).arg(fstab).output().map_err(|e| format!("mount is not available: {e}"))?;
        if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum EditError {
    /// polkit did not authorise this exact edit: nothing was changed.
    Denied,
    Cancelled,
    /// The candidate failed validation: the file was not touched.
    Invalid(String),
    /// The written configuration did not mount: the backup was restored.
    MountFailed(String),
    Io(String),
}

pub fn fstab_path(root: &Path) -> PathBuf {
    root.join("etc/fstab")
}

/// Replace the fstab under `root` with `new_text`: authorise, validate a candidate, back up, write, try, and restore on failure.
pub fn apply_edit(root: &Path, new_text: &str, auth: &dyn Authorizer, verifier: &dyn Verifier, mounter: &dyn Mounter) -> Result<(), EditError> {
    let fstab = fstab_path(root);
    let details = vec![("file".to_string(), fstab.display().to_string()), ("operation".to_string(), "edit mount configuration".to_string())];
    match auth.decide(ACTION, &details) {
        AuthDecision::Yes => {}
        AuthDecision::No => return Err(EditError::Denied),
        AuthDecision::Cancelled => return Err(EditError::Cancelled),
    }
    let io = |e: std::io::Error| EditError::Io(e.to_string());
    let candidate = fstab.with_extension("sankasi-candidate");
    std::fs::write(&candidate, new_text).map_err(io)?;
    if let Err(why) = verifier.verify(&candidate) {
        let _ = std::fs::remove_file(&candidate);
        return Err(EditError::Invalid(why));
    }
    let backup = fstab.with_extension("sankasi-backup");
    std::fs::copy(&fstab, &backup).map_err(io)?;
    std::fs::rename(&candidate, &fstab).map_err(io)?;
    if let Err(why) = mounter.mount(&fstab) {
        std::fs::rename(&backup, &fstab).map_err(io)?;
        return Err(EditError::MountFailed(why));
    }
    let _ = std::fs::remove_file(&backup);
    Ok(())
}

/// The read view: fstab entries and the mount units.
pub fn panel(root: &Path) -> PanelDialog {
    let mut lines = vec![PanelLine { text: format!("{}", fstab_path(root).display()), tone: Tone::Muted, action: None }];
    match std::fs::read_to_string(fstab_path(root)) {
        Ok(t) => {
            for l in t.lines().filter(|l| !l.trim().is_empty()) {
                let f: Vec<&str> = l.split_whitespace().collect();
                if l.trim_start().starts_with('#') {
                    lines.push(PanelLine { text: l.trim().to_string(), tone: Tone::Muted, action: None });
                } else if f.len() >= 4 {
                    lines.push(PanelLine { text: format!("{} \u{2192} {} \u{b7} {} \u{b7} {}", f[0], f[1], f[2], f[3]), tone: Tone::Normal, action: None });
                } else {
                    lines.push(PanelLine { text: l.trim().to_string(), tone: Tone::Warn, action: None });
                }
            }
        }
        Err(e) => lines.push(PanelLine { text: format!("Could not read fstab: {e}"), tone: Tone::Warn, action: None }),
    }
    let units = root.join("etc/systemd/system");
    let mut names: Vec<String> = std::fs::read_dir(&units).map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".mount")).collect()).unwrap_or_default();
    names.sort();
    lines.push(PanelLine { text: "systemd mount units".into(), tone: Tone::Muted, action: None });
    if names.is_empty() {
        lines.push(PanelLine { text: "none".into(), tone: Tone::Muted, action: None });
    }
    for n in names {
        let what = std::fs::read_to_string(units.join(&n)).ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("Where=").map(String::from))).unwrap_or_default();
        lines.push(PanelLine { text: format!("{n} \u{b7} {what}"), tone: Tone::Normal, action: Some(("Edit".to_string(), crate::controls::Act::MountEditUnit(n.clone()))) });
    }
    PanelDialog { title: "Mount configuration".into(), lines, footer: vec![("Verify now".into(), crate::controls::Act::MountVerify), ("Edit fstab".into(), crate::controls::Act::MountEdit)] }
}

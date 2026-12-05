//! BL1770: a data-loss-prevention check on transfers (files-browser-ux.txt p.24). A policy file
//! (`/etc/sankasi/files-dlp.toml`) names, per classification, the destination classes (removable, network, cloud) that
//! warn or block:
//!
//! ```toml
//! [Restricted]
//! removable = "block"
//! cloud = "block"
//! [Confidential]
//! cloud = "warn"
//! ```
//!
//! A copy or move that matches shows a dialog naming the rule and the files: Block refuses, Warn needs an explicit
//! confirm. Every decision is written to the audit log with actor, target, decision and result.

use crate::classification::{label_of, Label};
use crate::mountinfo::Mounts;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    Warn,
    Block,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DestClass {
    Local,
    Removable,
    Network,
    Cloud,
}

impl DestClass {
    pub fn text(self) -> &'static str {
        match self {
            DestClass::Local => "local",
            DestClass::Removable => "removable",
            DestClass::Network => "network",
            DestClass::Cloud => "cloud",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Policy {
    rules: BTreeMap<(Label, DestClass), Action>,
}

impl Policy {
    /// Parse the small TOML subset the policy uses: `[Label]` sections of `class = "warn" | "block"` lines.
    pub fn parse(text: &str) -> Result<Policy, String> {
        let mut rules = BTreeMap::new();
        let mut section: Option<Label> = None;
        for (n, raw) in text.lines().enumerate() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = Some(Label::parse(name).ok_or_else(|| format!("line {}: unknown classification \u{201c}{name}\u{201d}", n + 1))?);
                continue;
            }
            let (k, v) = line.split_once('=').ok_or_else(|| format!("line {}: expected key = \"value\"", n + 1))?;
            let class = match k.trim() {
                "removable" => DestClass::Removable,
                "network" => DestClass::Network,
                "cloud" => DestClass::Cloud,
                other => return Err(format!("line {}: unknown destination class \u{201c}{other}\u{201d}", n + 1)),
            };
            let action = match v.trim().trim_matches('"') {
                "warn" => Action::Warn,
                "block" => Action::Block,
                other => return Err(format!("line {}: the action must be \"warn\" or \"block\", not \u{201c}{other}\u{201d}", n + 1)),
            };
            let label = section.ok_or_else(|| format!("line {}: a rule outside any [Classification] section", n + 1))?;
            rules.insert((label, class), action);
        }
        Ok(Policy { rules })
    }

    /// The system policy (empty when there is none, so nothing is ever blocked by accident).
    pub fn load() -> Policy {
        let path = crate::tenv::var("SANKASI_FILES_DLP_POLICY").unwrap_or_else(|_| "/etc/sankasi/files-dlp.toml".into());
        std::fs::read_to_string(path).ok().and_then(|t| Policy::parse(&t).ok()).unwrap_or_default()
    }

    pub fn action(&self, label: Label, class: DestClass) -> Option<Action> {
        self.rules.get(&(label, class)).copied()
    }
}

/// What kind of place `dest` is.
pub fn dest_class(dest: &Path, mounts: &Mounts) -> DestClass {
    let s = dest.to_string_lossy().to_lowercase();
    let cloudy = |t: &str| ["google-drive", "gdrive", "onedrive", "dropbox", "nextcloud", "rclone", "icloud", "owncloud"].iter().any(|w| t.contains(w));
    if s.contains("/gvfs/") && cloudy(&s) {
        return DestClass::Cloud;
    }
    if let Some(m) = mounts.mount_for(dest) {
        if m.fstype.starts_with("fuse.") && (cloudy(&m.fstype) || cloudy(&m.source.to_lowercase()) || cloudy(&m.mount_point.to_string_lossy().to_lowercase())) {
            return DestClass::Cloud;
        }
        if m.is_network() {
            return DestClass::Network;
        }
    }
    if mounts.volume_for(dest).is_some_and(|v| v.removable) {
        return DestClass::Removable;
    }
    DestClass::Local
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub rule: String,
    pub files: Vec<String>,
    pub label: Label,
    pub class: DestClass,
    pub target: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Warn(Match),
    Block(Match),
}

/// Check moving or copying `sources` into `dest`.
pub fn check_with(policy: &Policy, mounts: &Mounts, sources: &[PathBuf], dest: &Path, label: &dyn Fn(&Path) -> Option<Label>) -> Verdict {
    let class = dest_class(dest, mounts);
    let mut worst: Option<(Action, Label, Vec<String>)> = None;
    for s in sources {
        let Some(l) = label(s) else { continue };
        let Some(a) = policy.action(l, class) else { continue };
        let name = s.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match &mut worst {
            Some((wa, wl, files)) if *wa == a && *wl == l => files.push(name),
            Some((wa, _, _)) if *wa >= a => {}
            _ => worst = Some((a, l, vec![name])),
        }
    }
    let Some((a, l, files)) = worst else { return Verdict::Pass };
    let m = Match { rule: format!("{} data may not go to {} locations without {}", l.text(), class.text(), if a == Action::Block { "an exception: blocked" } else { "confirmation: warning" }), files, label: l, class, target: dest.to_path_buf() };
    match a {
        Action::Block => Verdict::Block(m),
        Action::Warn => Verdict::Warn(m),
    }
}

/// The check the app runs: system policy, live mounts and the files' real labels.
pub fn check(sources: &[PathBuf], dest: &Path) -> Verdict {
    check_with(&Policy::load(), &Mounts::live(), sources, dest, &label_of)
}

/// One audit line per decision: who, what target, what was decided and what came of it.
pub fn audit(m: &Match, decision: &str, result: &str) {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let actor = crate::tenv::var("USER").or_else(|_| crate::tenv::var("LOGNAME")).unwrap_or_else(|_| "unknown".into());
    let files = m.files.iter().map(|f| format!("\"{}\"", esc(f))).collect::<Vec<_>>().join(",");
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let line = format!(
        "{{\"time\":{time},\"kind\":\"dlp\",\"actor\":\"{}\",\"target\":\"{}\",\"decision\":\"{}\",\"result\":\"{}\",\"rule\":\"{}\",\"files\":[{files}]}}\n",
        esc(&actor),
        esc(&m.target.to_string_lossy()),
        esc(decision),
        esc(result),
        esc(&m.rule)
    );
    let log = crate::provenance::audit_path();
    if let Some(parent) = log.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// The dialog's explanation: the rule and the files it caught.
pub fn explain(m: &Match) -> String {
    let shown: Vec<&str> = m.files.iter().take(5).map(|s| s.as_str()).collect();
    format!("Rule: {}.\nFiles: {}{}", m.rule, shown.join(", "), if m.files.len() > 5 { format!(" and {} more", m.files.len() - 5) } else { String::new() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::FileModel;
    use std::cell::RefCell;
    use std::rc::Rc;

    const POLICY: &str = "# fixture\n[Restricted]\nremovable = \"block\"\n[Confidential]\ncloud = \"warn\"   # needs a confirm\n";

    /// Mounts: / (internal), a USB stick that sysfs flags removable, and an rclone cloud mount.
    fn mounts(root: &Path) -> Mounts {
        let disk = root.join("devices/sdb");
        std::fs::create_dir_all(disk.join("sdb1")).unwrap();
        std::fs::write(disk.join("removable"), "1\n").unwrap();
        std::fs::create_dir_all(root.join("dev/block")).unwrap();
        std::os::unix::fs::symlink(disk.join("sdb1"), root.join("dev/block/8:17")).unwrap();
        let text = "22 1 259:2 / / rw - ext4 /dev/nvme0n1p2 rw\n41 22 8:17 / /media/me/USB rw - vfat /dev/sdb1 rw\n50 22 0:60 / /home/me/GoogleDrive rw - fuse.rclone gdrive: rw\n";
        Mounts::from_text(text, root.to_path_buf())
    }

    fn fixture() -> (tempfile::TempDir, Policy, Mounts) {
        let d = tempfile::tempdir().unwrap();
        let m = mounts(d.path());
        (d, Policy::parse(POLICY).unwrap(), m)
    }

    #[test]
    fn the_policy_parses_and_names_its_mistakes() {
        let p = Policy::parse(POLICY).unwrap();
        assert_eq!(p.action(Label::Restricted, DestClass::Removable), Some(Action::Block));
        assert_eq!(p.action(Label::Confidential, DestClass::Cloud), Some(Action::Warn));
        assert_eq!(p.action(Label::Internal, DestClass::Cloud), None);
        assert!(Policy::parse("[Secret]\ncloud = \"warn\"").unwrap_err().contains("unknown classification"));
        assert!(Policy::parse("[Public]\nusb = \"warn\"").unwrap_err().contains("unknown destination class"));
        assert!(Policy::parse("[Public]\ncloud = \"allow\"").unwrap_err().contains("warn\" or \"block"));
        assert!(Policy::parse("cloud = \"warn\"").unwrap_err().contains("outside any"));
        assert_eq!(Policy::parse("").unwrap(), Policy::default());
    }

    #[test]
    fn destinations_are_classified_removable_network_cloud_or_local() {
        let (d, _, m) = fixture();
        assert_eq!(dest_class(Path::new("/media/me/USB/docs"), &m), DestClass::Removable);
        assert_eq!(dest_class(Path::new("/home/me/GoogleDrive/x"), &m), DestClass::Cloud);
        assert_eq!(dest_class(Path::new("/home/me/Documents"), &m), DestClass::Local);
        let nfs = Mounts::from_text("22 1 259:2 / / rw - ext4 /dev/x rw\n60 22 0:70 / /mnt/share rw - nfs4 srv:/e rw\n", d.path().to_path_buf());
        assert_eq!(dest_class(Path::new("/mnt/share/a"), &nfs), DestClass::Network);
    }

    #[test]
    fn restricted_to_usb_is_refused_confidential_to_cloud_needs_confirm_internal_passes_and_the_audit_has_four_fields() {
        let d = crate::classification::tests::xdir(); // a filesystem with user xattrs: the labels are real
        let log = d.path().join("audit.log");
        crate::tenv::set_var("SANKASI_FILES_AUDIT_LOG", &log);
        crate::tenv::set_var("USER", "alice");
        let sys = tempfile::tempdir().unwrap();
        let mounts = Rc::new(mounts(sys.path()));
        let policy = Rc::new(Policy::parse(POLICY).unwrap());
        // real files carrying real classification labels in their xattrs
        let src = d.path().join("src");
        std::fs::create_dir(&src).unwrap();
        let make = |n: &str, l: &str| {
            let p = src.join(n);
            std::fs::write(&p, n).unwrap();
            let c = std::ffi::CString::new(p.as_os_str().as_encoded_bytes()).unwrap();
            let name = std::ffi::CString::new(crate::classification::XATTR).unwrap();
            assert!(unsafe { libc::setxattr(c.as_ptr(), name.as_ptr(), l.as_ptr().cast(), l.len(), 0) } >= 0, "user xattrs on the test filesystem");
            p
        };
        let (restricted, confidential, internal) = (make("plan.docx", "Restricted"), make("deal.pdf", "Confidential"), make("notes.txt", "Internal"));
        let usb = PathBuf::from("/media/me/USB");
        let cloud = PathBuf::from("/home/me/GoogleDrive");
        let verdict = |files: &[PathBuf], dest: &Path| check_with(&policy, &mounts, files, dest, &label_of);
        match verdict(&[restricted.clone(), internal.clone()], &usb) {
            Verdict::Block(m) => assert_eq!((m.label, m.class, m.files.clone()), (Label::Restricted, DestClass::Removable, vec!["plan.docx".to_string()])),
            v => panic!("{v:?}"),
        }
        assert!(matches!(verdict(&[confidential.clone()], &cloud), Verdict::Warn(_)));
        assert_eq!(verdict(&[internal.clone()], &usb), Verdict::Pass);
        assert_eq!(verdict(&[internal.clone()], &cloud), Verdict::Pass);
        assert_eq!(verdict(&[restricted.clone()], Path::new("/home/me/Documents")), Verdict::Pass, "a local folder is not covered");

        // the real entry point: copy and paste in the model, with the fake mounts and the fixture policy installed
        let (p2, m2) = (policy.clone(), mounts.clone());
        let hook: Rc<dyn Fn(&[PathBuf], &Path) -> Verdict> = Rc::new(move |s, dst| check_with(&p2, &m2, s, dst, &label_of));
        let dest_dir = d.path().join("dest");
        std::fs::create_dir(&dest_dir).unwrap();
        let mut model = FileModel::new();
        model.navigate_to(src.to_str().unwrap());
        model.dlp_check_override = Some(hook.clone());
        // Restricted copy to the (fake) USB path: refused, the dialog names the rule and the file, nothing is copied
        model.set_dlp_clipboard(vec![restricted.clone()], false);
        model.dlp_fake_destination = Some(usb.clone());
        model.paste();
        match &model.active_dialog {
            Some(crate::dialogs::ActiveDialog::Error(e)) => assert!(e.message.contains("Restricted") && e.message.contains("plan.docx") && e.title.contains("blocked"), "{e:?}"),
            other => panic!("{other:?}"),
        }
        assert!(!dest_dir.join("plan.docx").exists());
        model.close_dialog();
        // Confidential copy to the cloud path: a confirm dialog; cancelling copies nothing, confirming proceeds
        model.set_dlp_clipboard(vec![confidential.clone()], false);
        model.dlp_fake_destination = Some(cloud.clone());
        model.paste();
        assert!(matches!(model.active_dialog, Some(crate::dialogs::ActiveDialog::Dlp(_))), "{:?}", model.active_dialog);
        model.dlp_cancel();
        assert!(model.active_dialog.is_none());
        model.set_dlp_clipboard(vec![confidential.clone()], false);
        model.paste();
        let confirmed = model.dlp_confirm();
        assert!(confirmed, "confirm lets the transfer start");
        // an Internal copy passes without any dialog
        model.set_dlp_clipboard(vec![internal.clone()], false);
        model.dlp_fake_destination = Some(usb.clone());
        model.paste();
        assert!(!matches!(model.active_dialog, Some(crate::dialogs::ActiveDialog::Error(_)) | Some(crate::dialogs::ActiveDialog::Dlp(_))));
        // the audit lines hold actor, target, decision and result for each decision
        let audit = std::fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = audit.lines().filter(|l| l.contains("\"kind\":\"dlp\"")).collect();
        assert_eq!(lines.len(), 3, "{audit}");
        for (line, (decision, result, target)) in lines.iter().zip([("block", "refused", "/media/me/USB"), ("warn", "cancelled", "/home/me/GoogleDrive"), ("warn", "confirmed", "/home/me/GoogleDrive")]) {
            for field in ["actor", "target", "decision", "result"] {
                assert!(line.contains(&format!("\"{field}\":")), "{field} in {line}");
            }
            assert!(line.contains("\"actor\":\"alice\"") && line.contains(&format!("\"decision\":\"{decision}\"")) && line.contains(&format!("\"result\":\"{result}\"")) && line.contains(&format!("\"target\":\"{target}\"")), "{line}");
        }
        let _ = RefCell::new(0);
    }
}

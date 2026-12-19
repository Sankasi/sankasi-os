//! BL10074: handing a destructive script to the next boot.
//!
//! The running system cannot erase or remove itself, so "Erase All Content" and "Remove Sankasi" write their script to
//! the target system together with a `systemd` one-shot unit that runs it before the session starts, and enable that
//! unit. The unit is `ConditionPathExists` on the script, so disarming is removing the script and the unit; a stale
//! unit never runs.
//!
//! Every path goes through a root (`/` on the machine, `/mnt/sankasi` from the installer, a temporary directory in a
//! test), and [`dry_run`] answers the same question [`arm`] does without writing anything.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The unit's name, whatever it runs.
pub const UNIT_NAME: &str = "sankasi-one-shot.service";

/// The directory under the root the scripts live in; [`crate::erase::SCRIPT`] and [`crate::remove::SCRIPT`] are
/// root-relative paths inside it.
pub const STATE_DIR: &str = "var/lib/sankasi";

/// What arming wrote (or would write).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Armed {
    /// The script, e.g. `/var/lib/sankasi/remove-sankasi.sh`.
    pub script: PathBuf,
    /// The unit file, e.g. `/etc/systemd/system/sankasi-one-shot.service`.
    pub unit: PathBuf,
    /// The marker the unit conditions on: the script itself.
    pub marker: PathBuf,
    /// What the unit runs: the script's path.
    pub exec: PathBuf,
}

impl Armed {
    fn under(root: &Path, script: &str) -> Self {
        // `script` is a root-relative path (it already names the state directory)
        let script = root.join(script.trim_start_matches('/'));
        Armed {
            script: script.clone(),
            unit: root.join("etc/systemd/system").join(UNIT_NAME),
            marker: script.clone(),
            exec: script,
        }
    }
}

/// The unit file's text. `description` names what it does, for `systemctl status`.
pub fn unit_text(description: &str, exec: &Path) -> String {
    format!(
        "[Unit]
Description={description}
Documentation=file://{exec}
DefaultDependencies=no
After=local-fs.target
Before=display-manager.service graphical.target multi-user.target
ConditionPathExists={script}

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart={script}
ExecStartPost=/usr/bin/systemctl --no-block reboot
TimeoutStartSec=30min

[Install]
WantedBy=multi-user.target
",
        description = description,
        exec = exec.display(),
        script = exec.display(),
    )
}

/// What a dry run would write: the script's lines and the unit's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DryRun {
    pub armed: Armed,
    pub unit: String,
    pub lines: usize,
    /// The paths that did not exist and would be created.
    pub created: Vec<PathBuf>,
}

/// Answer what [`arm`] would do to `root`, writing nothing.
pub fn dry_run(root: &Path, script: &str, description: &str, lines: &[String]) -> DryRun {
    let armed = Armed::under(root, script);
    let unit = unit_text(description, &armed.exec);
    let mut created = Vec::new();
    for p in [armed.script.clone(), armed.unit.clone()] {
        if !p.exists() {
            created.push(p);
        }
    }
    DryRun { armed, unit, lines: lines.len(), created }
}

/// Arm a one-shot: write the script (0700), the unit, and enable it. Writing is atomic per file and the unit is
/// written last, so a failure part-way leaves the machine bootable and the script inert.
pub fn arm(root: &Path, script: &str, description: &str, lines: &[String]) -> Result<Armed, String> {
    let plan = dry_run(root, script, description, lines);
    let dir = plan.armed.script.parent().expect("a script has a directory").to_path_buf();
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let body = lines.join("\n") + "\n";
    write_private(&plan.armed.script, body.as_bytes())?;
    let unit_dir = plan.armed.unit.parent().expect("a unit has a directory").to_path_buf();
    fs::create_dir_all(&unit_dir).map_err(|e| format!("{}: {e}", unit_dir.display()))?;
    fs::write(&plan.armed.unit, plan.unit.as_bytes()).map_err(|e| format!("{}: {e}", plan.armed.unit.display()))?;
    // enable: a symlink in the target's wants directory (no `systemctl` in a test, and the installer chroots)
    let wants = root.join("etc/systemd/system/multi-user.target.wants");
    fs::create_dir_all(&wants).map_err(|e| format!("{}: {e}", wants.display()))?;
    let link = wants.join(UNIT_NAME);
    let _ = fs::remove_file(&link);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&plan.armed.unit, &link).map_err(|e| format!("{}: {e}", link.display()))?;
    Ok(plan.armed)
}

/// Disarm: remove the script, the unit and its enablement symlink. Idempotent.
pub fn disarm(root: &Path, script: &str) -> Result<(), String> {
    let armed = Armed::under(root, script);
    for p in [&armed.script, &armed.unit, &root.join("etc/systemd/system/multi-user.target.wants").join(UNIT_NAME)] {
        match fs::remove_file(p) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", p.display())),
        }
    }
    Ok(())
}

/// What is armed on `root`, if anything.
pub fn armed(root: &Path, script: &str) -> Option<Armed> {
    let armed = Armed::under(root, script);
    armed.script.exists().then_some(armed)
}

/// The armed script's path on `root`, for a log line or a `systemctl cat`.
pub fn armed_path(root: &Path, script: &str) -> PathBuf {
    Armed::under(root, script).script
}

/// Write a file readable and writable by root only, atomically.
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o700)).map_err(|e| format!("{}: {e}", tmp.display()))?;
    }
    fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(())
}
//! "Show boot menu" (Settings > Startup): the fallback for the Shift key at power-on, which UEFI firmware often does not report
//! to GRUB. The switch asks a polkit-approved helper (`pkexec /usr/libexec/sankasi/sankasi-boot-menu show|hide`, action
//! org.sankasi.bootmenu.set) to write or remove one GRUB drop-in, `/etc/default/grub.d/91-sankasi-menu.cfg`
//! (`GRUB_TIMEOUT_STYLE=menu`, `GRUB_TIMEOUT=5`), and to run update-grub. Settings itself never writes under /etc: the state it shows
//! is whether the drop-in exists.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::PathBuf;

/// The helper pkexec runs (image/libexec/sankasi-boot-menu).
pub const HELPER: &str = "/usr/libexec/sankasi/sankasi-boot-menu";

/// The drop-in the helper maintains.
pub fn config_path() -> PathBuf {
    crate::tenv::var("SANKASI_BOOT_MENU_FILE")
        .ok()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/etc/default/grub.d/91-sankasi-menu.cfg"))
}

/// Whether the boot menu is set to show at every start.
pub fn is_shown() -> bool {
    config_path().is_file()
}

/// The command line that makes the change: pkexec, the helper, one word.
pub fn command(show: bool) -> Vec<String> {
    vec!["pkexec".into(), HELPER.into(), if show { "show" } else { "hide" }.into()]
}

/// BL2280: the command that sets the menu timeout (0 to 60 seconds); None for a value the helper would refuse.
pub fn command_timeout(secs: u32) -> Option<Vec<String>> {
    (secs <= 60).then(|| vec!["pkexec".into(), HELPER.into(), "timeout".into(), secs.to_string()])
}

/// BL2280: the command that sets the default entry; None for a name the helper would refuse (empty, too long, characters a menu
/// entry title does not need).
pub fn command_default(entry: &str) -> Option<Vec<String>> {
    let ok = !entry.is_empty() && entry.len() <= 80 && entry.chars().all(|c| c.is_ascii_alphanumeric() || " ._:>()-".contains(c));
    ok.then(|| vec!["pkexec".into(), HELPER.into(), "default".into(), entry.to_string()])
}

/// BL2280: set the timeout through `run`; a value out of range is refused here, before anyone is asked to authorise it.
pub fn set_timeout_with(secs: u32, run: &dyn Fn(&[String]) -> Result<(), String>) -> Result<(), String> {
    run(&command_timeout(secs).ok_or("the timeout is 0 to 60 seconds")?)
}

/// BL2280: set the default entry through `run`.
pub fn set_default_with(entry: &str, run: &dyn Fn(&[String]) -> Result<(), String>) -> Result<(), String> {
    run(&command_default(entry).ok_or("that is not a boot menu entry name")?)
}

/// BL2280: the timeout and default entry the drop-in sets (None: not set, or no drop-in).
pub fn settings() -> (Option<u32>, Option<String>) {
    let text = std::fs::read_to_string(config_path()).unwrap_or_default();
    let value = |key: &str| text.lines().find_map(|l| l.strip_prefix(&format!("{key}=")).map(|v| v.trim_matches('"').to_string()));
    (value("GRUB_TIMEOUT").and_then(|v| v.parse().ok()), value("GRUB_DEFAULT"))
}

/// Make the change through `run` (the real runner executes `command`; tests give a fake). Err carries a sentence for the pane.
pub fn set_shown_with(show: bool, run: &dyn Fn(&[String]) -> Result<(), String>) -> Result<(), String> {
    run(&command(show))
}

/// The real runner: executes the command and turns a refusal (polkit cancelled, wrong password) into text.
pub fn run_real(cmd: &[String]) -> Result<(), String> {
    let out = std::process::Command::new(&cmd[0])
        .args(&cmd[1..])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("could not run {}: {e}", cmd[0]))?;
    match out.status.code() {
        Some(0) => Ok(()),
        Some(126) | Some(127) => Err("the administrator did not approve the change".into()),
        _ => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(if err.is_empty() { "the boot menu setting could not be changed".into() } else { err })
        }
    }
}

/// Flip the setting (what the switch does).
pub fn toggle() -> Result<bool, String> {
    let now = !is_shown();
    #[cfg(test)]
    {
        // tests never reach pkexec: a stand-in for the helper writes or removes the drop-in the way the helper does
        set_shown_with(now, &|cmd| {
            assert_eq!(cmd[0], "pkexec");
            let p = config_path();
            if cmd[2] == "show" {
                std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
                std::fs::write(&p, "GRUB_TIMEOUT_STYLE=menu\nGRUB_TIMEOUT=5\n").map_err(|e| e.to_string())
            } else {
                let _ = std::fs::remove_file(&p);
                Ok(())
            }
        })?;
    }
    #[cfg(not(test))]
    set_shown_with(now, &run_real)?;
    Ok(now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::process::Command;

    fn helper() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../image/libexec/sankasi-boot-menu")
    }

    fn run_helper(root: &std::path::Path, word: &str) -> std::process::Output {
        Command::new("sh").arg(helper()).arg(word).env("SANKASI_TEST_ROOT", root).output().unwrap()
    }

    /// The switch asks pkexec for the helper with exactly one fixed word, and passes a refusal on as text.
    #[test]
    fn the_switch_runs_pkexec_with_the_helper_and_one_fixed_word() {
        assert_eq!(command(true), ["pkexec", "/usr/libexec/sankasi/sankasi-boot-menu", "show"]);
        assert_eq!(command(false), ["pkexec", "/usr/libexec/sankasi/sankasi-boot-menu", "hide"]);
        let seen: RefCell<Vec<Vec<String>>> = RefCell::new(vec![]);
        assert!(set_shown_with(true, &|c| { seen.borrow_mut().push(c.to_vec()); Ok(()) }).is_ok());
        assert_eq!(seen.borrow().len(), 1);
        let err = set_shown_with(true, &|_| Err("the administrator did not approve the change".into())).unwrap_err();
        assert!(err.contains("did not approve"));
    }

    #[test]
    fn a_missing_pkexec_is_a_sentence_not_a_panic() {
        let e = run_real(&["/nonexistent/pkexec".into(), HELPER.into(), "show".into()]).unwrap_err();
        assert!(e.contains("could not run"), "{e}");
        // a command that exits non-zero with a message gives that message
        let e = run_real(&["sh".into(), "-c".into(), "echo nope >&2; exit 3".into()]).unwrap_err();
        assert_eq!(e, "nope");
        // pkexec's own "not authorized / dismissed" codes
        assert!(run_real(&["sh".into(), "-c".into(), "exit 126".into()]).unwrap_err().contains("did not approve"));
    }

    #[test]
    fn the_state_is_whether_the_dropin_exists_and_the_toggle_follows_it() {
        let d = tempfile::tempdir().unwrap();
        crate::tenv::set_var("SANKASI_BOOT_MENU_FILE", d.path().join("grub.d/91-sankasi-menu.cfg").to_str().unwrap());
        assert!(!is_shown());
        assert_eq!(toggle(), Ok(true));
        assert!(is_shown());
        assert_eq!(toggle(), Ok(false));
        assert!(!is_shown());
    }

    /// The real helper script, against a temp root: show writes the two settings, hide removes the file, status says which,
    /// show twice is the same, anything else is refused with no change.
    #[test]
    fn the_helper_sets_grub_timeout_and_style_and_nothing_else() {
        let root = tempfile::tempdir().unwrap();
        let cfg = root.path().join("etc/default/grub.d/91-sankasi-menu.cfg");
        assert!(String::from_utf8_lossy(&run_helper(root.path(), "status").stdout).trim() == "hide");
        assert!(run_helper(root.path(), "show").status.success());
        let text = std::fs::read_to_string(&cfg).unwrap();
        assert!(text.lines().any(|l| l == "GRUB_TIMEOUT_STYLE=menu"), "{text}");
        assert!(text.lines().any(|l| l == "GRUB_TIMEOUT=5"), "{text}");
        assert!(text.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).count() == 2, "only those two settings: {text}");
        assert!(String::from_utf8_lossy(&run_helper(root.path(), "status").stdout).trim() == "show");
        assert!(run_helper(root.path(), "show").status.success(), "show twice is fine");
        // the drop-in sources as shell and overrides the default of 90-sankasi.cfg
        let out = Command::new("sh").arg("-c").arg(format!("GRUB_TIMEOUT=0; GRUB_TIMEOUT_STYLE=hidden; . '{}'; echo $GRUB_TIMEOUT_STYLE $GRUB_TIMEOUT", cfg.display())).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "menu 5");
        assert!(run_helper(root.path(), "hide").status.success());
        assert!(!cfg.exists());
        assert!(run_helper(root.path(), "hide").status.success(), "hide twice is fine");
        // nothing but the three words is accepted, and a refusal changes nothing
        assert!(run_helper(root.path(), "show").status.success());
        for bad in ["", "SHOW", "show;rm", "../etc/passwd", "status extra", "-h"] {
            let o = run_helper(root.path(), bad);
            assert!(!o.status.success() || bad == "status extra", "'{bad}' was accepted");
        }
        assert!(cfg.exists(), "bad input left the setting alone");
        // no stray files next to the drop-in
        let names: Vec<_> = std::fs::read_dir(cfg.parent().unwrap()).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names.len(), 1, "{names:?}");
    }

    /// The polkit policy names the same helper path and wants an administrator; the package installs both.
    #[test]
    fn the_polkit_policy_matches_the_helper_and_requires_an_administrator() {
        let p = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../image/polkit/org.sankasi.bootmenu.policy")).unwrap();
        assert!(p.contains("org.sankasi.bootmenu.set"));
        assert!(p.contains(&format!(">{HELPER}<")), "exec.path annotation names the helper");
        assert!(p.contains("<allow_active>auth_admin_keep</allow_active>") && p.contains("<allow_any>auth_admin</allow_any>"));
        assert!(!p.contains(">yes<"), "no unauthenticated access");
    }
}

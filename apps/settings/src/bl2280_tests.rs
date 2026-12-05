//! BL2280: the boot menu options write the bootloader configuration through the privileged helper: the validated file, a backup of
//! the one it replaced, a refusal of invalid input, and nothing changed when authorisation is denied. The helper is the real script
//! (image/libexec/sankasi-boot-menu) run against a fixture root with a fixture grub.cfg; polkit is a stand-in that either runs it as
//! authorised or answers 126 as pkexec does when the administrator declines. (A file-system fixture, no container: the helper takes
//! its root from SANKASI_TEST_ROOT.)
use crate::boot_menu as bm;
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::process::Command;

const GRUBCFG: &str = "menuentry 'Sankasi OS' --class os {\n  boot /vmlinuz root=/dev/sda1\n}\nmenuentry 'Sankasi OS (recovery mode)' --class os {\n  boot /vmlinuz single\n}\n";

fn helper() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../image/libexec/sankasi-boot-menu")
}

fn run_as_root<'a>(root: &'a Path, authorised: &'a Cell<bool>, asked: &'a Cell<u32>) -> impl Fn(&[String]) -> Result<(), String> + 'a {
    move |cmd: &[String]| {
        assert_eq!(cmd[0], "pkexec");
        asked.set(asked.get() + 1);
        if !authorised.get() {
            return Err("the administrator did not approve the change".into());
        }
        let o = Command::new("sh").arg(helper()).args(&cmd[2..]).env("SANKASI_TEST_ROOT", root).output().map_err(|e| e.to_string())?;
        if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
    }
}

#[test]
fn bl2280_timeout_and_default_entry_are_validated_backed_up_and_refused_without_authorisation() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("boot/grub")).unwrap();
    std::fs::write(root.path().join("boot/grub/grub.cfg"), GRUBCFG).unwrap();
    let cfg = root.path().join("etc/default/grub.d/91-sankasi-menu.cfg");
    crate::tenv::set_var("SANKASI_BOOT_MENU_FILE", cfg.to_str().unwrap());
    let (authorised, asked) = (Cell::new(true), Cell::new(0));
    let run = run_as_root(root.path(), &authorised, &asked);
    let read = || std::fs::read_to_string(&cfg).unwrap();

    // the menu on, then a timeout of 10 s: the file says so, validated, and the 5 s file is kept as the backup
    bm::set_shown_with(true, &run).unwrap();
    let before = read();
    bm::set_timeout_with(10, &run).unwrap();
    let text = read();
    assert!(text.lines().any(|l| l == "GRUB_TIMEOUT=10") && text.lines().any(|l| l == "GRUB_TIMEOUT_STYLE=menu"), "{text}");
    assert_eq!(std::fs::read_to_string(cfg.with_extension("cfg.bak")).unwrap(), before, "the replaced file is the backup");
    assert_eq!(bm::settings(), (Some(10), None));

    // the default entry: a title of the generated menu, written quoted; the timeout stays
    bm::set_default_with("Sankasi OS (recovery mode)", &run).unwrap();
    let text = read();
    assert!(text.lines().any(|l| l == "GRUB_DEFAULT=\"Sankasi OS (recovery mode)\"") && text.lines().any(|l| l == "GRUB_TIMEOUT=10"), "{text}");
    assert_eq!(bm::settings(), (Some(10), Some("Sankasi OS (recovery mode)".into())));
    // the file sources as shell to what Settings shows
    let out = Command::new("sh").arg("-c").arg(format!(". '{}'; echo \"$GRUB_TIMEOUT_STYLE|$GRUB_TIMEOUT|$GRUB_DEFAULT\"", cfg.display())).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "menu|10|Sankasi OS (recovery mode)");
    // and the system still lists its entries
    assert_eq!(std::fs::read_to_string(root.path().join("boot/grub/grub.cfg")).unwrap().matches("menuentry '").count(), 2);

    // invalid input is refused, by the model before anyone is asked and by the helper whatever the model says; nothing changes
    let kept = read();
    let asked_before = asked.get();
    assert!(bm::set_timeout_with(61, &run).is_err());
    assert!(bm::set_default_with("a'; rm -rf /; '", &run).is_err());
    assert!(bm::set_default_with("", &run).is_err());
    assert_eq!(asked.get(), asked_before, "nobody was asked to authorise an invalid change");
    for args in [vec!["timeout", "-1"], vec!["timeout", "abc"], vec!["timeout", "61"], vec!["default", "No such entry"], vec!["default", "9"], vec!["default", "x;y"]] {
        let o = Command::new("sh").arg(helper()).args(&args).env("SANKASI_TEST_ROOT", root.path()).output().unwrap();
        assert!(!o.status.success(), "{args:?} was accepted by the helper");
    }
    assert_eq!(read(), kept, "refused changes left the file as it was");

    // a denied authorisation changes nothing
    authorised.set(false);
    assert!(bm::set_timeout_with(3, &run).unwrap_err().contains("did not approve"));
    assert!(bm::set_default_with("Sankasi OS", &run).unwrap_err().contains("did not approve"));
    assert_eq!(read(), kept);
    assert_eq!(bm::settings(), (Some(10), Some("Sankasi OS (recovery mode)".into())));
}

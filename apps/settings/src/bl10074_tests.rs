//! BL10074 (owner/settings-transfer-or-reset): Settings > Transfer or Reset drives the real pane — the three choices,
//! their sheets, the guards, and what each confirmation actually does (desktop.json back to its defaults, the erase
//! script armed for the next boot, the removal script armed for the recovery boot).
//!
//! The disk layouts are the fixtures of the crate's own tests: a dual boot with Windows and a Sankasi-only disk. The
//! the build host harness (`~/iso-1217`) points `SANKASI_TRANSFER_RESET_ROOT` at a directory it can read back and runs the same
//! clicks against a real machine's probe.

use crate::pane_clicks::{click, open, redraw};
use crate::panels::hits::{self, Act};
use crate::transfer_reset as tr;
use sankasi_transfer_reset::disk;
use sankasi_transfer_reset::Choice;

/// A dual boot: a shared ESP, Windows on ntfs, Sankasi's root and swap.
const DUAL_BOOT_LSBLK: &str = "\
NAME        SIZE TYPE FSTYPE           MOUNTPOINT
sda    465.8G disk
|-sda1   260M part vfat               /boot/vfat/efi
|-sda2    16M part
|-sda3    16M part
|-sda4    32M part
|-sda5   99G  part ntfs
|-sda6    60G part ext4               /
`-sda7     4G part swap
";
const DUAL_BOOT_EFI: &str = "\
BootCurrent: 0001
Timeout: 1 seconds
BootOrder: 0001,0002,2ff5
Boot0001* Windows Boot Manager HD(1,GPT,2222,0x7d8e0,0xfa000)/File(\\EFI\\Microsoft\\Boot\\bootmgfw.efi)WINDOWS.........
Boot0002* sankasi HD(1,GPT,3333,0x80000,0x40000)/File(\\EFI\\sankasi\\shimx64.efi)
";

/// A Sankasi-only disk.
const SANKASI_ONLY_LSBLK: &str = "\
NAME       SIZE TYPE FSTYPE MOUNTPOINT
nvme0n1 232.9G disk
|-nvme0n1p1   260M part vfat    /boot/vfat/efi
`-nvme0n1p3   232G part ext4     /
";
const SANKASI_ONLY_EFI: &str = "\
BootCurrent: 0000
Timeout: 0 seconds
BootOrder: 0000,2ff5
Boot0000* sankasi HD(1,GPT,4444,0x80000,0x40000)/File(\\EFI\\sankasi\\shimx64.efi)
";

fn layout(lsblk: &str, efi: &str, root: &str, disk_name: &str) -> disk::DiskLayout {
    let mut l = disk::DiskLayout::default();
    l.root_device = root.into();
    l.disk = disk_name.into();
    l.partitions = disk::parse_lsblk(lsblk);
    let (entries, order) = disk::parse_efibootmgr(efi);
    l.entries = entries;
    l.order = order;
    l.uefi = true;
    l.esp_mount = Some("/boot/vfat/efi".into());
    l
}

fn dual_boot() -> disk::DiskLayout {
    layout(DUAL_BOOT_LSBLK, DUAL_BOOT_EFI, "/dev/sda6", "sda")
}

fn sankasi_only() -> disk::DiskLayout {
    layout(SANKASI_ONLY_LSBLK, SANKASI_ONLY_EFI, "/dev/nvme0n1p3", "nvme0n1")
}

/// A password helper that accepts one password.
struct FakeHelper(&'static str);

impl sankasi_transfer_reset::admin::PasswordVerifier for FakeHelper {
    fn verify(&self, password: &str) -> Result<bool, String> {
        Ok(password == self.0)
    }
}

/// A clean slate: no sheet, no fixture, the account is an administrator and the helper knows one password.
fn admin_session() -> tempfile::TempDir {
    tr::reset_for_test();
    tr::set_administrator_for_test(true);
    tr::set_verifier_for_test(FakeHelper("hunter2"));
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("SANKASI_TRANSFER_RESET_ROOT", dir.path());
    dir
}

/// Click a control after redrawing the pane: the sheet's buttons only have their rectangles once it is drawn.
fn hit(s: &mut crate::state::SettingsState, act: &Act) -> bool {
    redraw(s);
    click(s, act)
}

fn sheet_text() -> String {
    tr::sheet().map(|s| s.lines.iter().map(|(_, l)| l.as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default()
}

#[test]
fn bl10074_the_pane_lists_the_three_choices_and_each_opens_its_sheet() {
    let _root = admin_session();
    let mut s = open("Transfer & Reset");
    for choice in [Choice::ResetAllSettings, Choice::EraseAllContent, Choice::RemoveSankasi] {
        assert!(
            hits::centre_of(&Act::TrOpen(choice)).is_some(),
            "{} is a registered control of the pane",
            choice.label()
        );
    }
    // the cards are in the order macOS lists them
    let order: Vec<Choice> = hits::all()
        .into_iter()
        .filter_map(|h| match h.act {
            Act::TrOpen(c) => Some(c),
            _ => None,
        })
        .collect();
    assert_eq!(order, vec![Choice::ResetAllSettings, Choice::EraseAllContent, Choice::RemoveSankasi], "{order:?}");

    // clicking one opens its sheet, and closing it leaves nothing open
    assert!(hit(&mut s, &Act::TrOpen(Choice::EraseAllContent)));
    let sh = tr::sheet().expect("the erase sheet is open");
    assert_eq!(sh.title, "Erase All Content and Settings");
    assert_eq!(sh.stage, sankasi_transfer_reset::admin::Stage::Summary);
    assert!(hit(&mut s, &Act::TrCancel));
    assert!(tr::sheet().is_none(), "Cancel closes the sheet");
}

#[test]
fn bl10074_reset_all_settings_puts_every_setting_back_and_keeps_the_files() {
    let dir = admin_session();
    let cfg_home = dir.path().join("config");
    std::fs::create_dir_all(cfg_home.join("sankasi")).unwrap();
    // a person's settings: tap to click off, a rebinding, a wallpaper choice
    std::fs::write(
        cfg_home.join("sankasi/desktop.json"),
        r#"{"tap_to_click":false,"pointer_speed":2.5,"wallpaper":"/some/pic.png","output_positions":{"DP-1":{"x":1920,"y":0}},"allow_user_screencopy":true}"#,
    )
    .unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", &cfg_home);
    // Sound's live settings go to a fake PipeWire, as every sound test does
    let pw = crate::sound::FakePipeWire::new();
    crate::sound::install_fake(pw.clone());

    let mut s = open("Transfer & Reset");
    assert!(hit(&mut s, &Act::TrOpen(Choice::ResetAllSettings)));
    let text = sheet_text();
    for group in sankasi_transfer_reset::reset::Group::ALL {
        assert!(text.contains(group.label()), "{} is listed in the dry run", group.label());
    }
    assert!(text.contains("Your files, folders and downloads"), "{text}");
    assert!(text.contains("Installed apps"), "{text}");

    // the summary leads to the red confirmation, and nothing changes before it
    assert!(hit(&mut s, &Act::TrContinue));
    let sh = tr::sheet().unwrap();
    assert_eq!(sh.stage, sankasi_transfer_reset::admin::Stage::RedConfirm);
    let danger = sh.buttons.iter().find(|b| b.danger).expect("a danger button");
    assert_eq!(danger.label, "Reset All Settings");
    assert_eq!(crate::desktop_config::load().tap_to_click, false, "nothing happened yet");

    assert!(hit(&mut s, &Act::TrConfirm));
    let cfg = crate::desktop_config::load();
    assert!(cfg.tap_to_click, "tap to click is back to its default");
    assert_ne!(cfg.pointer_speed, 2.5, "the pointer speed is back to its default");
    assert!(cfg.wallpaper.is_none(), "the wallpaper choice is back to its default");
    assert!(crate::desktop_config::output_positions().is_empty(), "the display arrangement is gone");
    assert!(
        crate::desktop_config::desktop_json().get("allow_user_screencopy").is_some(),
        "the keys the compositor owns are kept"
    );
    let sh = tr::sheet().unwrap();
    assert_eq!(sh.stage, sankasi_transfer_reset::admin::Stage::Arming);
    assert!(sheet_text().contains("Reset to defaults:"), "{}", sheet_text());
    crate::sound::remove_fake();
}

#[test]
fn bl10074_erase_asks_for_the_administrator_and_arms_the_script_for_the_next_boot() {
    let dir = admin_session();
    let mut s = open("Transfer & Reset");
    assert!(hit(&mut s, &Act::TrOpen(Choice::EraseAllContent)));
    let text = sheet_text();
    for gone in sankasi_transfer_reset::erase::REMOVED {
        assert!(text.contains(gone), "{gone} is listed as removed");
    }
    for kept in sankasi_transfer_reset::erase::KEPT {
        assert!(text.contains(kept), "{kept} is listed as kept");
    }
    assert!(text.contains("first-run Setup Assistant"), "{text}");

    assert!(hit(&mut s, &Act::TrContinue));
    let sh = tr::sheet().unwrap();
    assert_eq!(sh.stage, sankasi_transfer_reset::admin::Stage::Password);
    let field = sh.fields.first().expect("the password field");
    assert!(field.masked, "the password is not drawn in the clear");

    // a wrong password keeps the sheet on the password and says why: the characters go through the pane's real text
    // path (`input_text`), and Continue submits what is in the field
    s.input_text("wrong");
    assert!(hit(&mut s, &Act::TrContinue));
    assert_eq!(tr::sheet().unwrap().stage, sankasi_transfer_reset::admin::Stage::Password, "a wrong password is refused");
    assert!(sheet_text().contains("not an administrator"), "{}", sheet_text());
    // and the right one moves on to the red confirmation
    s.input_text("hunter2");
    assert!(hit(&mut s, &Act::TrContinue));
    assert_eq!(tr::sheet().unwrap().stage, sankasi_transfer_reset::admin::Stage::RedConfirm);

    // the red confirmation arms the one-shot: the script and its unit land in the target root
    let script = dir.path().join(sankasi_transfer_reset::erase::SCRIPT.trim_start_matches('/'));
    assert!(!script.exists(), "nothing is written before the confirmation");
    assert!(hit(&mut s, &Act::TrConfirm));
    assert!(script.exists(), "the erase script is armed; sheet: {}", sheet_text());
    let body = std::fs::read_to_string(&script).unwrap();
    assert!(body.starts_with("#!/bin/sh\n"), "{body}");
    assert!(body.contains("touch /var/lib/sankasi/welcome-done"), "the Setup Assistant is armed");
    let unit = dir.path().join("etc/systemd/system").join(sankasi_transfer_reset::handoff::UNIT_NAME);
    assert!(unit.exists(), "the one-shot unit is installed");
    assert!(std::fs::read_to_string(&unit).unwrap().contains("Before=display-manager.service"));
}

#[test]
fn bl10074_a_standard_account_cannot_erase() {
    let dir = admin_session();
    tr::set_administrator_for_test(false);
    let mut s = open("Transfer & Reset");
    assert!(hit(&mut s, &Act::TrOpen(Choice::EraseAllContent)));
    // Continue is not a registered control at all: the sheet stays on its summary and says why
    assert!(!hit(&mut s, &Act::TrContinue), "Continue is disabled for a standard account");
    let sh = tr::sheet().unwrap();
    assert_eq!(sh.stage, sankasi_transfer_reset::admin::Stage::Summary);
    assert!(sh.buttons.iter().find(|b| b.label == "Continue").unwrap().enabled == false, "Continue is disabled");
    assert!(sheet_text().contains("Only an administrator"), "{}", sheet_text());
    let script = dir.path().join(sankasi_transfer_reset::erase::SCRIPT.trim_start_matches('/'));
    assert!(!script.exists());
}

#[test]
fn bl10074_remove_on_a_dual_boot_deletes_sankasi_and_leaves_windows() {
    let dir = admin_session();
    tr::set_layout_for_test(dual_boot());
    let mut s = open("Transfer & Reset");
    assert!(hit(&mut s, &Act::TrOpen(Choice::RemoveSankasi)));
    let sh = tr::sheet().unwrap();
    let text = sheet_text();
    assert!(text.contains("sda2, sda3, sda4, sda6, sda7"), "{text}");
    assert!(text.contains("Windows Boot Manager"), "{text}");
    assert!(text.contains("Windows and its files"), "{text}");
    assert!(sh.toggles.iter().any(|(label, ..)| label.starts_with("Grow the Windows partition")), "{:?}", sh.toggles);

    // the toggles change the plan the sheet shows
    assert!(hit(&mut s, &Act::TrGrowWindows));
    assert!(sheet_text().contains("Grow the Windows partition into the freed space"), "{}", sheet_text());

    // no typed word on a dual boot, but the password and the red confirmation
    assert!(hit(&mut s, &Act::TrContinue));
    assert_eq!(tr::sheet().unwrap().stage, sankasi_transfer_reset::admin::Stage::Password);
    s.input_text("hunter2");
    assert!(hit(&mut s, &Act::TrContinue));
    assert_eq!(tr::sheet().unwrap().stage, sankasi_transfer_reset::admin::Stage::RedConfirm);
    assert!(hit(&mut s, &Act::TrConfirm));

    let script = dir.path().join(sankasi_transfer_reset::remove::SCRIPT.trim_start_matches('/'));
    let body = std::fs::read_to_string(&script)
        .unwrap_or_else(|e| panic!("the removal script is armed: {e}; sheet: {:?}", sheet_text()));
    assert!(body.contains("efibootmgr -b 0002 -B"), "{body}");
    assert!(body.contains("sgdisk --delete=6 /dev/sda"), "{body}");
    assert!(body.contains("growpart /dev/sda 5"), "{body}");
    assert!(body.contains("rm -rf \"$ESP/EFI/sankasi\""), "{body}");
    assert!(!body.contains("EFI\\Microsoft"), "Windows' boot files stay");
    assert!(body.contains("systemctl reboot --force"), "{body}");
    // the unit runs it once, before the session
    let unit = std::fs::read_to_string(dir.path().join("etc/systemd/system").join(sankasi_transfer_reset::handoff::UNIT_NAME)).unwrap();
    assert!(unit.contains(&format!("ExecStart={}", script.display())), "{unit}");
}

#[test]
fn bl10074_remove_on_a_sankasi_only_disk_needs_the_typed_word() {
    let dir = admin_session();
    tr::set_layout_for_test(sankasi_only());
    let mut s = open("Transfer & Reset");
    assert!(hit(&mut s, &Act::TrOpen(Choice::RemoveSankasi)));
    let text = sheet_text();
    assert!(text.contains("no operating system"), "{text}");
    assert!(text.contains(sankasi_transfer_reset::remove::CONFIRMATION_WORD), "{text}");
    assert!(
        tr::sheet().unwrap().toggles.iter().any(|(l, ..)| l.starts_with("Write a bootable USB installer")),
        "the USB installer is offered first"
    );

    // the USB offer is chosen on the summary, then the password, then the word
    assert!(hit(&mut s, &Act::TrUsbInstaller));
    assert!(hit(&mut s, &Act::TrContinue));
    s.input_text("hunter2");
    assert!(hit(&mut s, &Act::TrContinue));
    let sh = tr::sheet().unwrap();
    assert_eq!(sh.stage, sankasi_transfer_reset::admin::Stage::TypedWord);
    let field = sh.fields.first().unwrap();
    assert!(!field.masked, "the word is drawn as it is typed");
    // the red confirmation is not on the sheet yet: the word comes first
    assert!(sh.buttons.iter().all(|b| !b.danger), "{:?}", sh.buttons);

    let script = dir.path().join(sankasi_transfer_reset::remove::SCRIPT.trim_start_matches('/'));
    assert!(!script.exists());
    s.input_text(sankasi_transfer_reset::remove::CONFIRMATION_WORD);
    // the script waits for the USB installer that was offered on the summary
    assert!(hit(&mut s, &Act::TrContinue));
    assert_eq!(tr::sheet().unwrap().stage, sankasi_transfer_reset::admin::Stage::RedConfirm);
    assert!(hit(&mut s, &Act::TrConfirm));
    let body = std::fs::read_to_string(&script).expect("the removal is armed");
    assert!(body.contains(&format!("[ -e {} ]", sankasi_transfer_reset::remove::USB_MARKER)), "{body}");
    assert!(body.contains("systemctl reboot --firmware-setup"), "{body}");
}

#[test]
fn bl10074_the_word_is_exact_and_a_wrong_one_keeps_the_sheet_open() {
    let dir = admin_session();
    tr::set_layout_for_test(sankasi_only());
    let mut s = open("Transfer & Reset");
    assert!(hit(&mut s, &Act::TrOpen(Choice::RemoveSankasi)));
    assert!(hit(&mut s, &Act::TrContinue));
    s.input_text("hunter2");
    assert!(hit(&mut s, &Act::TrContinue));
    s.input_text("remove sankasi");
    assert!(hit(&mut s, &Act::TrContinue));
    assert_eq!(tr::sheet().unwrap().stage, sankasi_transfer_reset::admin::Stage::TypedWord, "a lower-case word is refused");
    assert!(sheet_text().contains(sankasi_transfer_reset::remove::CONFIRMATION_WORD), "{}", sheet_text());
    // the sheet's Backspace takes it back
    let before = tr::sheet().unwrap().fields[0].value.chars().count();
    for _ in 0..before {
        assert!(s.edit_key(14));
    }
    assert!(tr::sheet().unwrap().fields[0].value.is_empty());
    let script = dir.path().join(sankasi_transfer_reset::remove::SCRIPT.trim_start_matches('/'));
    assert!(!script.exists(), "nothing was armed");
}
//! BL10074: the plans, the guards and the handoff, against the two disk layouts the row names — a dual boot with
//! Windows and a Sankasi-only disk — read through the real parsers from the text a real machine prints.

use crate::disk::{self, CannedRunner, DiskLayout, Kind};
use crate::reset::ResetBackend as _;
use crate::{admin, erase, handoff, remove, reset};

/// `lsblk -b` of a dual-boot disk: a 260 MiB shared ESP, a 16 MiB BIOS boot area, a 16 MiB Microsoft reserved
/// partition, Windows on the rest, and Sankasi's own root and swap.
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

/// `efibootmgr -v` of the same machine: Windows Boot Manager first, Sankasi's shim entry second.
const DUAL_BOOT_EFI: &str = "\
BootCurrent: 0001
Timeout: 1 seconds
BootOrder: 0001,0002,2ff5
Boot0000* Lenovo Dock    HD(1,GPT,1111,0x1000,0x10000)/File(\\EFI\\Lenovo\\Dock.efi)
Boot0001* Windows Boot Manager HD(1,GPT,2222,0x7d8e0,0xfa000)/File(\\EFI\\Microsoft\\Boot\\bootmgfw.efi)WINDOWS.........
Boot0002* sankasi    HD(1,GPT,3333,0x80000,0x40000)/File(\\EFI\\sankasi\\shimx64.efi)
";

/// A Sankasi-only disk: no Windows partition, no Windows entry.
const SANKASI_ONLY_LSBLK: &str = "\
NAME       SIZE TYPE FSTYPE MOUNTPOINT
nvme0n1 232.9G disk
|-nvme0n1p1   260M part vfat    /boot/vfat/efi
|-nvme0n1p2   100M part
|-nvme0n1p3   232G part ext4     /
";

const SANKASI_ONLY_EFI: &str = "\
BootCurrent: 0000
Timeout: 0 seconds
BootOrder: 0000,2ff5
Boot0000* sankasi HD(1,GPT,4444,0x80000,0x40000)/File(\\EFI\\sankasi\\shimx64.efi)
";

fn dual_boot() -> DiskLayout {
    let mut layout = DiskLayout::default();
    layout.root_device = "/dev/sda6".into();
    layout.disk = "sda".into();
    layout.partitions = disk::parse_lsblk(DUAL_BOOT_LSBLK);
    let (entries, order) = disk::parse_efibootmgr(DUAL_BOOT_EFI);
    layout.entries = entries;
    layout.order = order;
    layout.uefi = true;
    layout.esp_mount = Some("/boot/vfat/efi".into());
    layout
}

fn sankasi_only() -> DiskLayout {
    let mut layout = dual_boot();
    layout.root_device = "/dev/nvme0n1p2".into();
    layout.disk = "nvme0n1".into();
    layout.partitions = disk::parse_lsblk(SANKASI_ONLY_LSBLK);
    let (entries, order) = disk::parse_efibootmgr(SANKASI_ONLY_EFI);
    layout.entries = entries;
    layout.order = order;
    layout.esp_mount = Some("/boot/vfat/efi".into());
    layout
}

#[test]
fn lsblk_table_gives_the_partitions_with_their_filesystems() {
    let rows = disk::parse_lsblk(DUAL_BOOT_LSBLK);
    let disk_row = rows.iter().find(|p| p.kind == Kind::Disk).expect("the disk row");
    assert_eq!((disk_row.name.as_str(), disk_row.dev.as_str()), ("sda", "/dev/sda"));
    let parts: Vec<(&str, &str, &str)> = rows
        .iter()
        .filter(|p| p.kind == Kind::Part)
        .map(|p| (p.name.as_str(), p.fstype.as_str(), p.mountpoint.as_str()))
        .collect();
    assert_eq!(
        parts,
        vec![
            ("sda1", "vfat", "/boot/vfat/efi"),
            ("sda2", "", ""),
            ("sda3", "", ""),
            ("sda4", "", ""),
            ("sda5", "ntfs", ""),
            ("sda6", "ext4", "/"),
            ("sda7", "swap", ""),
        ],
        "the tree glyphs are stripped and every column is read"
    );
}

#[test]
fn efibootmgr_gives_the_entries_in_order_with_the_current_one() {
    let (entries, order) = disk::parse_efibootmgr(DUAL_BOOT_EFI);
    assert_eq!(order.order, vec!["0001", "0002", "2ff5"]);
    assert_eq!(order.current.as_deref(), Some("0001"));
    let ids: Vec<&str> = entries.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["0000", "0001", "0002"]);
    let win = entries.iter().find(|e| e.id == "0001").unwrap();
    assert_eq!(win.label, "Windows Boot Manager");
    assert_eq!(win.file, "\\EFI\\Microsoft\\Boot\\bootmgfw.efi");
    assert!(win.current, "BootCurrent is the entry the firmware booted");
    let san = entries.iter().find(|e| e.id == "0002").unwrap();
    assert_eq!(san.file, "\\EFI\\sankasi\\shimx64.efi");
}

#[test]
fn root_disk_of_the_device_names_a_machine_uses() {
    assert_eq!(disk::root_disk("/dev/sda6"), "sda");
    assert_eq!(disk::root_disk("/dev/nvme0n1p2"), "nvme0n1");
    assert_eq!(disk::root_disk("/dev/mmcblk0p1"), "mmcblk0");
    assert_eq!(disk::root_disk("/dev/sda"), "sda");
}

#[test]
fn the_probe_reads_the_machine_through_its_runner() {
    let runner = CannedRunner::new(vec![
        ("findmnt -n -o SOURCE /", "/dev/sda6\n"),
        ("lsblk -b -o NAME,SIZE,TYPE,FSTYPE,MOUNTPOINT /dev/sda", DUAL_BOOT_LSBLK),
        ("efibootmgr -v", DUAL_BOOT_EFI),
    ]);
    let layout = disk::probe(&runner);
    assert_eq!(layout.error, None, "{:?}", layout.error);
    assert_eq!(layout.root_device, "/dev/sda6");
    assert_eq!(layout.disk, "sda");
    assert_eq!(layout.esp_mount.as_deref(), Some("/boot/vfat/efi"));
    assert!(!layout.encrypted);
    assert_eq!(remove::classify(&layout), remove::Setup::DualBootWindows);
    // a probe that cannot read the disk refuses to plan a removal
    let broken = CannedRunner::new(vec![("findmnt -n -o SOURCE /", "/dev/sda6\n")]);
    let layout = disk::probe(&broken);
    assert!(layout.error.is_some());
    assert_eq!(remove::classify(&layout), remove::Setup::Unknown);
}

#[test]
fn an_encrypted_root_is_read_as_luks() {
    let text = "\
NAME        SIZE TYPE FSTYPE        MOUNTPOINT
sda    465.8G disk
|-sda1   521M part vfat            /boot/vfat/efi
|-sda2   233G part crypto_LUKS
`-sda3   232G crypt                /
";
    let rows = disk::parse_lsblk(text);
    let mut layout = DiskLayout::default();
    layout.root_device = "/dev/sda3".into();
    layout.partitions = rows;
    layout.encrypted = layout.partitions.iter().any(|p| p.fstype == "crypto_LUKS");
    layout.luks_device = layout.partitions.iter().find(|p| p.fstype == "crypto_LUKS").map(|p| p.dev.clone());
    assert!(layout.encrypted);
    assert_eq!(layout.luks_device.as_deref(), Some("/dev/sda2"));
    let plan = erase::Plan::new(&layout, &["second".into()]);
    assert_eq!(plan.method, erase::Method::DestroyLuksKey);
    let script = erase::script(&plan);
    assert!(script.iter().any(|l| l.contains("cryptsetup erase") && l.contains("/dev/sda2")), "{script:?}");
    assert!(script.iter().any(|l| l.contains("cryptsetup luksFormat") && l.contains("/dev/sda2")));
}

#[test]
fn dry_run_of_a_dual_boot_removes_sankasi_and_leaves_windows() {
    let layout = dual_boot();
    let scope = layout.removal_scope();
    assert_eq!(scope.partitions, vec!["sda2", "sda3", "sda4", "sda6", "sda7"], "the shared ESP and Windows are not in scope");
    assert_eq!(scope.entries, vec!["0002"], "only Sankasi's NVRAM entry");

    let plan = remove::Plan::new(&layout, remove::Options::default());
    assert_eq!(plan.setup, remove::Setup::DualBootWindows);
    assert!(!plan.requires_typed_word, "a dual boot does not need the typed word");
    let titles: Vec<&str> = plan.steps.iter().map(|s| s.title).collect();
    assert_eq!(
        titles,
        [
            "Delete the Sankasi partitions",
            "Remove Sankasi's files from the EFI partition",
            "Remove Sankasi's boot entries",
            "Make Windows Boot Manager the default",
            "Leave the freed space free",
            "Restart into Windows",
        ],
        "the order macOS removes in"
    );
    let text = plan.summary().to_text();
    assert!(text.contains("sda2, sda3, sda4, sda6, sda7 on sda"), "{text}");
    assert!(text.contains("Windows Boot Manager"), "{text}");
    assert!(text.contains("Windows and its files"), "{text}");

    // the script the one-shot boot runs
    let script = remove::script(&layout, &plan).join("\n");
    assert!(script.contains("efibootmgr -b 0002 -B"), "{script}");
    assert!(script.contains("sgdisk --delete=6 /dev/sda"), "{script}");
    assert!(script.contains("rm -rf \"$ESP/EFI/sankasi\""), "{script}");
    assert!(!script.contains("EFI/Microsoft"), "Windows' boot files are never touched");
    assert!(script.contains("systemctl reboot --force"), "{script}");
    // entries go before the partitions: a half-deleted loader must not be booted
    let entry_at = script.find("efibootmgr -b 0002").unwrap();
    let wipe_at = script.find("wipefs -a /dev/sda2").unwrap();
    assert!(entry_at < wipe_at, "the NVRAM entry is removed first");

    // growing Windows into the freed space is the other choice
    let grown = remove::Plan::new(&layout, remove::Options { grow_windows: true, ..Default::default() });
    assert!(grown.steps.iter().any(|s| s.title == "Grow the Windows partition into the freed space"));
    let grown_script = remove::script(&layout, &grown).join("\n");
    assert!(grown_script.contains("growpart /dev/sda 5"), "{grown_script}");
}

#[test]
fn dry_run_of_a_sankasi_only_disk_says_the_computer_will_have_no_operating_system() {
    let layout = sankasi_only();
    assert_eq!(remove::classify(&layout), remove::Setup::SankasiOnly);
    let plan = remove::Plan::new(&layout, remove::Options::default());
    assert!(plan.requires_typed_word);
    let text = plan.summary().to_text();
    assert!(text.contains("no operating system"), "{text}");
    assert!(text.contains(remove::CONFIRMATION_WORD), "{text}");
    assert!(plan.steps.iter().any(|s| s.title == "Restart into the firmware setup"));

    // the USB installer offered first is a gate the script enforces
    let with_usb = remove::Plan::new(&layout, remove::Options { make_usb_installer: true, ..Default::default() });
    let script = remove::script(&layout, &with_usb).join("\n");
    assert!(script.contains(&format!("[ -e {} ]", remove::USB_MARKER)), "{script}");
    assert!(script.contains("systemctl reboot --firmware-setup"), "{script}");
    let without = remove::script(&layout, &plan).join("\n");
    assert!(!without.contains(remove::USB_MARKER), "the gate is only there when it was offered");

    // the typed word is exact
    assert!(remove::confirmation_ok("REMOVE SANKASI"));
    assert!(!remove::confirmation_ok("remove sankasi"), "case matters");
    assert!(!remove::confirmation_ok("REMOVE  SANKASI"));
    assert_eq!(remove::partition_number("sda7"), Some(7));
    assert_eq!(remove::partition_number("nvme0n1p2"), Some(2));
}

#[test]
fn reset_all_settings_lists_every_group_and_keeps_files_and_apps() {
    let plan = reset::Plan::new();
    let text = plan.summary().to_text();
    for g in reset::Group::ALL {
        assert!(text.contains(g.label()), "{} is listed", g.label());
    }
    assert!(text.contains("Your files, folders and downloads"), "{text}");
    assert!(text.contains("Installed apps"), "{text}");
    assert!(text.contains("not Erase All Content"), "{text}");
}

#[derive(Default)]
struct Recorder {
    done: Vec<reset::Group>,
    fail_on: Option<reset::Group>,
}

impl reset::ResetBackend for Recorder {
    fn reset(&mut self, group: reset::Group) -> Result<(), String> {
        if self.fail_on == Some(group) {
            return Err("the broker is not running".into());
        }
        self.done.push(group);
        Ok(())
    }
}

#[test]
fn a_reset_runs_every_group_and_reports_where_it_stopped() {
    let mut r = Recorder::default();
    let report = r.run(&reset::Plan::new()).unwrap();
    assert_eq!(r.done, reset::Group::ALL.to_vec());
    assert_eq!(report.reset.len(), reset::Group::ALL.len());
    assert!(report.to_text().starts_with("Reset to defaults: Appearance, Desktop & Dock,"), "{}", report.to_text());

    let mut r = Recorder { fail_on: Some(reset::Group::PrivacyGrants), ..Default::default() };
    let e = r.run(&reset::Plan::new()).unwrap_err();
    assert!(e.contains("Privacy & Security could not be reset"), "{e}");
    assert!(e.contains("Appearance, Desktop & Dock, Keyboard & Shortcuts, Mouse & Trackpad, Displays, Notifications already reset"), "{e}");
}

#[test]
fn erase_lists_what_goes_and_what_stays_and_reboots_into_setup() {
    let layout = dual_boot();
    let users: Vec<String> = vec!["maria".to_string(), "test".to_string()];
    let plan = erase::Plan::new(&layout, &users);
    let text = plan.summary().to_text();
    for gone in erase::REMOVED {
        assert!(text.contains(gone), "{gone} is listed as removed");
    }
    for kept in erase::KEPT {
        assert!(text.contains(kept), "{kept} is listed as kept");
    }
    assert!(text.contains("first-run Setup Assistant"), "{text}");
    assert_eq!(plan.method, erase::Method::Wipe);

    let script = erase::script(&plan).join("\n");
    assert!(script.contains("rm -f /etc/NetworkManager/system-connections/*"), "{script}");
    assert!(script.contains("rm -rf /var/lib/bluetooth/*"), "{script}");
    assert!(script.contains("userdel -r --force maria"), "{script}");
    assert!(script.contains("touch /var/lib/sankasi/welcome-done"), "the Setup Assistant is armed");
    assert!(script.contains("rm -f /var/lib/sankasi/welcome-completed"), "{script}");
}

/// A verifier that accepts one password and refuses everything else, the way a helper would.
struct FakeVerifier(&'static str);

impl admin::PasswordVerifier for FakeVerifier {
    fn verify(&self, password: &str) -> Result<bool, String> {
        Ok(password == self.0)
    }
}

#[test]
fn a_destructive_choice_needs_an_administrator_a_password_and_the_word() {
    let mut g = admin::Guard::new(crate::Choice::RemoveSankasi, false);
    g.open(crate::Choice::RemoveSankasi, false, true);
    assert!(g.cont().is_err(), "a standard account cannot erase");
    assert!(g.refusal.is_some());

    let mut g = admin::Guard::new(crate::Choice::RemoveSankasi, true);
    g.open(crate::Choice::RemoveSankasi, true, true);
    assert_eq!(g.cont().unwrap(), admin::Stage::Password);
    // a wrong password does not move the sheet, and the refusal is shown
    assert!(!g.submit_password(&FakeVerifier("hunter2"), "wrong").unwrap());
    assert_eq!(g.stage, admin::Stage::Password);
    assert!(g.refusal.as_deref().unwrap().contains("not an administrator"));
    // the helper that cannot be reached refuses rather than passes
    let refuse = admin::RefuseVerifier("the password helper is not installed");
    assert!(!g.submit_password(&refuse, "hunter2").unwrap());
    assert!(g.refusal.clone().unwrap().contains("not installed"));
    assert!(g.submit_password(&FakeVerifier("hunter2"), "hunter2").unwrap());
    // the word must be typed exactly
    assert!(!g.submit_word("remove").unwrap());
    assert_eq!(g.stage, admin::Stage::TypedWord, "a wrong word keeps the sheet on the word");
    assert!(g.submit_word("REMOVE SANKASI").unwrap());
    assert_eq!(g.stage, admin::Stage::RedConfirm, "the word leads to the red confirmation");
    // and the final red confirmation arms it
    assert_eq!(g.confirm().unwrap(), admin::Stage::Arming);

    // a reset needs no password: its red confirmation is the only guard
    let mut r = admin::Guard::new(crate::Choice::ResetAllSettings, false);
    r.open(crate::Choice::ResetAllSettings, false, false);
    assert_eq!(r.cont().unwrap(), admin::Stage::RedConfirm);
    assert_eq!(r.confirm().unwrap(), admin::Stage::Arming);
}

#[test]
fn arming_writes_a_one_shot_and_disarming_removes_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let layout = dual_boot();
    let plan = remove::Plan::new(&layout, remove::Options::default());
    let lines = remove::script(&layout, &plan);

    let dry = handoff::dry_run(root, remove::SCRIPT, "Remove Sankasi from this computer (BL10074)", &lines);
    assert_eq!(dry.lines, lines.len());
    assert_eq!(dry.created.len(), 2, "the script and the unit did not exist");
    assert!(!root.join("var/lib/sankasi").exists(), "a dry run writes nothing");

    let armed = handoff::arm(root, remove::SCRIPT, "Remove Sankasi from this computer (BL10074)", &lines).unwrap();
    assert!(armed.script.exists());
    assert!(armed.unit.exists());
    let body = std::fs::read_to_string(&armed.script).unwrap();
    assert!(body.starts_with("#!/bin/sh\n"), "{body}");
    let unit = std::fs::read_to_string(&armed.unit).unwrap();
    assert!(unit.contains("ConditionPathExists="), "{unit}");
    assert!(unit.contains(&format!("ExecStart={}", armed.script.display())), "{unit}");
    assert!(unit.contains("Before=display-manager.service"), "the one-shot runs before the session");
    assert!(handoff::armed(root, remove::SCRIPT).is_some());
    // the script is root-only
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&armed.script).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "{mode:o}");
    }
    // erasing uses the same unit name and its own script; the two cannot be armed at once by name
    let er = erase::Plan::new(&layout, &[]);
    let er_lines = erase::script(&er);
    handoff::arm(root, erase::SCRIPT, "Erase all content and settings (BL10074)", &er_lines).unwrap();
    assert!(handoff::armed(root, erase::SCRIPT).is_some());
    assert!(handoff::armed(root, remove::SCRIPT).is_some());
    handoff::disarm(root, remove::SCRIPT).unwrap();
    assert!(handoff::armed(root, remove::SCRIPT).is_none());
    assert!(handoff::armed(root, erase::SCRIPT).is_some(), "the other script is untouched");
    handoff::disarm(root, erase::SCRIPT).unwrap();
    handoff::disarm(root, erase::SCRIPT).unwrap(); // idempotent
    assert!(!root.join("etc/systemd/system").join(handoff::UNIT_NAME).exists());
}
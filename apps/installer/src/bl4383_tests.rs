//! BL4383 (image/no-console-text, P1): the installed system must boot silently.
//!
//! Three facts, driven through the shipped installer code:
//! 1. A laptop install (no /etc/sankasi/test-input marker on the running live
//!    system) keeps NO `console=` argument — carrying the live image's
//!    `console=ttyS0,115200n8` over would make the serial port the LAST (primary)
//!    console, where kernel text prints next to Plymouth.
//! 2. A test image (the marker present) keeps the serial console it was booted
//!    with, so the QEMU e2e and PC checks can still read the boot.
//! 3. Every install writes `splash` into GRUB_CMDLINE_LINUX_DEFAULT (Plymouth
//!    covers the whole boot), not only encrypted installs.

use crate::install::{installed_console_args, live_console_args};

/// BL4383: the live image's cmdline has the serial console; a laptop install
/// (test_image = false) must carry none of it into GRUB_CMDLINE_LINUX_DEFAULT.
#[test]
fn bl4383_laptop_install_keeps_no_console_argument() {
    // what the live image actually boots with (image/build-live.sh grub.cfg)
    let live = "boot=live quiet splash console=ttyS0,115200n8";
    let kept = installed_console_args(live, false);
    assert!(
        kept.is_empty(),
        "BL4383: a laptop install must keep no console= argument, got {kept:?}"
    );
    // sanity: the old helper still finds it (the test-image path uses it)
    assert_eq!(live_console_args(live), vec!["console=ttyS0,115200n8".to_string()]);
}

/// BL4383: a test image (/etc/sankasi/test-input present on the running system)
/// keeps the serial console it was booted with.
#[test]
fn bl4383_test_image_keeps_its_serial_console() {
    let live = "boot=live quiet splash console=ttyS0,115200n8";
    assert_eq!(
        installed_console_args(live, true),
        vec!["console=ttyS0,115200n8".to_string()],
        "BL4383: a test image must keep the serial console"
    );
    // an operator-supplied second console is carried whole, in order
    let two = "quiet console=ttyS0,115200n8 console=tty1";
    assert_eq!(
        installed_console_args(two, true),
        vec!["console=ttyS0,115200n8".to_string(), "console=tty1".to_string()]
    );
}

/// BL4383: the shipped install_bootloader path writes splash for EVERY install
/// (dry-run log carries the sed of GRUB_CMDLINE_LINUX_DEFAULT with splash), and
/// for a non-test dry-run it carries no console= argument at all.
#[test]
fn bl4383_installed_cmdline_has_splash_and_no_serial_console() {
    let mut r = crate::install::Runner::new(true);
    let mut cfg = crate::install::InstallConfig::default();
    // the loop-disk dry-run config: a plain, unencrypted install
    cfg.target_disk = "/dev/loop0".into();
    cfg.offline = true;
    let result = crate::install::run(&mut r, &cfg);
    assert!(result.is_ok(), "BL4383: dry-run install must succeed: {:?}", result.err());

    let log = r.log().join("\n");
    // the GRUB_CMDLINE_LINUX_DEFAULT write
    let grub_line = log
        .lines()
        .find(|l| l.contains("GRUB_CMDLINE_LINUX_DEFAULT"))
        .expect("BL4383: install_bootloader must write GRUB_CMDLINE_LINUX_DEFAULT");
    assert!(
        grub_line.contains("splash"),
        "BL4383: the installed cmdline must have splash (Plymouth covers the boot): {grub_line}"
    );
    assert!(
        !grub_line.contains("console=ttyS0"),
        "BL4383: the installed cmdline must NOT carry the live serial console: {grub_line}"
    );
    assert!(
        grub_line.contains("quiet"),
        "BL4383: the installed cmdline must stay quiet: {grub_line}"
    );
}

/// BL5064: Intel Panel Self Refresh (PSR1) flickers on eDP panels (owner the test laptop,
/// Dell Latitude 7300, UHD 620), so every install's grub cmdline carries
/// i915.enable_psr=0.
#[test]
fn bl5064_installed_cmdline_disables_intel_psr() {
    let mut r = crate::install::Runner::new(true);
    let mut cfg = crate::install::InstallConfig::default();
    cfg.target_disk = "/dev/loop0".into();
    cfg.offline = true;
    let result = crate::install::run(&mut r, &cfg);
    assert!(result.is_ok(), "BL5064: dry-run install must succeed: {:?}", result.err());
    let log = r.log().join("\n");
    let grub_line = log
        .lines()
        .find(|l| l.contains("GRUB_CMDLINE_LINUX_DEFAULT"))
        .expect("BL5064: install_bootloader must write GRUB_CMDLINE_LINUX_DEFAULT");
    assert!(
        grub_line.contains("i915.enable_psr=0"),
        "BL5064: the installed cmdline must disable Intel PSR: {grub_line}"
    );
}

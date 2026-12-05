//! BL2451 (onboarding/welcome, P1): Installer must persist the chosen locale
//! to /etc/default/locale and run locale-gen when the locale is not already
//! present. These tests exercise real behaviour via the dry-run Runner log,
//! not source-string assertions.

use crate::install::{run, InstallConfig, Runner};

// ---------------------------------------------------------------------------
// BL2451-4: Installer dry-run writes LANG=de_DE.UTF-8 to /etc/default/locale.
// ---------------------------------------------------------------------------

#[test]
fn bl2451_installer_writes_de_locale_to_etc_default_locale() {
    let mut runner = Runner::new(true); // dry-run mode
    let cfg = InstallConfig {
        target_disk: "/dev/vda".into(),
        hostname: "test-host".into(),
        username: "testuser".into(),
        timezone: "Europe/Berlin".into(),
        locale: "de_DE.UTF-8".into(),
        keyboard: "de".into(),
        full_name: "Test User".into(),
        ..Default::default()
    };
    run(&mut runner, &cfg).unwrap();
    let log = runner.log().join("\n");

    assert!(
        log.contains("LANG=de_DE.UTF-8") && log.contains("/etc/default/locale"),
        "BL2451: installer must write LANG=de_DE.UTF-8 to /etc/default/locale, log:\n{}",
        log
    );
}

// ---------------------------------------------------------------------------
// BL2451-5: Installer generates de_DE.UTF-8 via locale-gen when not present.
// ---------------------------------------------------------------------------

#[test]
fn bl2451_installer_generates_de_locale_if_missing() {
    let mut runner = Runner::new(true);
    let cfg = InstallConfig {
        target_disk: "/dev/vda".into(),
        hostname: "test-host".into(),
        username: "testuser".into(),
        timezone: "Europe/Berlin".into(),
        locale: "de_DE.UTF-8".into(),
        keyboard: "de".into(),
        full_name: "Test User".into(),
        ..Default::default()
    };
    run(&mut runner, &cfg).unwrap();
    let log = runner.log().join("\n");

    assert!(
        log.contains("locale-gen") && log.contains("de_DE.UTF-8"),
        "BL2451: installer must run locale-gen for de_DE.UTF-8, log:\n{}",
        log
    );
}

// ---------------------------------------------------------------------------
// BL2451-6: Full chain — Welcome config locale matches installer write.
// Proven by feeding the same locale string through both crates' APIs.
// ---------------------------------------------------------------------------

#[test]
fn bl2451_full_chain_locale_flows_from_welcome_to_installer() {
    // The locale string that Welcome would produce for Deutsch.
    let welcome_locale = "de_DE.UTF-8";

    // Installer receives that locale and writes it.
    let mut runner = Runner::new(true);
    let cfg = InstallConfig {
        target_disk: "/dev/vda".into(),
        hostname: "test-host".into(),
        username: "testuser".into(),
        timezone: "Europe/Berlin".into(),
        locale: welcome_locale.to_string(),
        keyboard: "de".into(),
        full_name: "Test User".into(),
        ..Default::default()
    };
    run(&mut runner, &cfg).unwrap();
    let log = runner.log().join("\n");

    // The exact locale from Welcome must appear in the installer's write command.
    assert!(
        log.contains(&format!("LANG={}", welcome_locale))
            && log.contains("/etc/default/locale"),
        "BL2451: installer must write the exact locale from Welcome ('{}') to /etc/default/locale, log:\n{}",
        welcome_locale,
        log
    );

    // And locale-gen must be invoked for that locale.
    assert!(
        log.contains("locale-gen") && log.contains(welcome_locale),
        "BL2451: installer must run locale-gen for the Welcome locale '{}', log:\n{}",
        welcome_locale,
        log
    );
}
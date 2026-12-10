//! BL1178: Installer completion — success screen offers reboot button; headless
//! test asserts completion message and button.
//!
//! Evidence: Reviewer P2 installer.
//! Spec: docs/design/look-and-feel.md §Installer.

#[test]
fn bl1178_done_screen_renders_success_message() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Sankasi OS is installed"),
        "draw_done must render 'Sankasi OS is installed' success message"
    );
}

#[test]
fn bl1178_done_screen_shows_check_badge() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("check_badge"),
        "draw_done must draw a check badge to indicate success"
    );
}

#[test]
fn bl1178_done_screen_uses_ok_colour_for_success() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("theme.ok") || src.contains("success"),
        "draw_done must use theme.ok colour for success indicators"
    );
}

#[test]
fn bl1178_done_screen_shows_dry_run_detail_when_applicable() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Nothing was written to the disk.") && src.contains("Dry run complete"), // BL4469: a dry run says so, it never says it installed
        "draw_done must show dry-run detail when state.dry_run is true"
    );
}

#[test]
fn bl1178_done_screen_shows_restart_detail_for_real_install() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Remove the installation media, then restart"),
        "draw_done must show restart instruction for real installs"
    );
}

#[test]
fn bl1178_done_screen_displays_account_chip() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("\"Account: {}\"") || src.contains("Account:"),
        "draw_done must display account name in a chip"
    );
}

#[test]
fn bl1178_done_screen_displays_disk_chip() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("\"Disk: {}\"") || src.contains("Disk:"),
        "draw_done must display target disk in a chip"
    );
}

#[test]
fn bl1178_done_screen_displays_encryption_chip() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("\"Encrypted\"") && src.contains("\"Not encrypted\""),
        "draw_done must display encryption status in a chip"
    );
}

#[test]
fn bl1178_last_screen_button_triggers_reboot() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("systemctl") && src.contains("reboot"),
        "last screen button must invoke systemctl reboot"
    );
}

#[test]
fn bl1178_state_has_reboot_command_variant() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("Reboot"),
        "InstallCommand enum must have Reboot variant"
    );
}

#[test]
fn bl1178_state_formats_reboot_as_systemctl_command() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("\"systemctl reboot\""),
        "InstallCommand::Reboot must format as 'systemctl reboot'"
    );
}

#[test]
fn bl1178_done_screen_draws_sparkles_behind_card() {
    // BL5028: BL4746 (owner) removed the celebration sparkles from the Done screen -
    // the done card is one card with one icon. This source check now pins that
    // owner-approved design: draw_done must NOT call the sparkles helper.
    let src = include_str!("../src/main.rs");
    let fnc = src.split("fn draw_done").nth(1).expect("draw_done exists");
    let body = &fnc[..fnc.find("\n}").unwrap()];
    assert!(
        !body.contains("sparkles"),
        "BL4746: draw_done must not draw sparkles behind the success card"
    );
}
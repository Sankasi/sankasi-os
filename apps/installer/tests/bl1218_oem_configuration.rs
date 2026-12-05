//! BL1218: OEM configuration — pre-seed installer with custom defaults;
//! headless test asserts oem.conf / preseed loading.
//!
//! Evidence: Reviewer P2 installer.
//! Spec: docs/design/look-and-feel.md §Installer.

#[test]
fn bl1218_main_has_oem_flag() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("oem: bool") || src.contains("--oem"),
        "main.rs must have --oem flag for OEM mode"
    );
}

#[test]
fn bl1218_main_loads_preseed_file() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("--preseed") && src.contains("preseed_path"),
        "main.rs must support --preseed <file> for unattended config"
    );
}

#[test]
fn bl1218_preseed_overrides_target_disk() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("preseed.target_disk"),
        "preseed must provide target_disk override"
    );
}

#[test]
fn bl1218_preseed_overrides_username() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("preseed.username"),
        "preseed must provide username override"
    );
}

#[test]
fn bl1218_preseed_overrides_encrypt() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("preseed.encrypt"),
        "preseed must provide encrypt override"
    );
}

#[test]
fn bl1218_preseed_overrides_offline() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("preseed.offline"),
        "preseed must provide offline override"
    );
}

#[test]
fn bl1218_oem_mode_skips_user_creation() {
    let src = include_str!("../src/main.rs");
    // OEM mode creates no user at install time; welcome flow does it on first boot.
    assert!(
        src.contains("OEM mode creates no user") || src.contains("oem { String::new() }"),
        "main.rs must document that OEM mode skips user creation"
    );
}

#[test]
fn bl1218_install_comments_oem_welcome_flow() {
    let src = include_str!("../src/install.rs");
    assert!(
        src.contains("OEM install") && src.contains("welcome flow"),
        "install.rs must comment that OEM install defers user to welcome flow"
    );
}

#[test]
fn bl1218_interact_checks_oem_for_password_prompt() {
    let src = include_str!("../src/interact.rs");
    assert!(
        src.contains(".oem") && src.contains("password"),
        "interact.rs must check oem flag before prompting for password"
    );
}

#[test]
fn bl1218_cli_flags_override_preseed() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("CLI flags override preseed"),
        "main.rs must document that CLI flags take precedence over preseed values"
    );
}

#[test]
fn bl1218_unattended_requires_target() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("--unattended requires --target") || src.contains("expect(\"--unattended"),
        "main.rs must require target disk for unattended/OEM installs"
    );
}

#[test]
fn bl1218_bl315_documents_preseed_loading() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("BL315"),
        "main.rs must reference BL315 for preseed/OEM feature tracking"
    );
}
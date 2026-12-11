//! BL5118 (qa/upgrade-path, P2): greetd.service must start after dbus.service so the greeter can
//! connect to the system bus. Without this ordering, upgrades from alpha.5 left greetd crashing
//! with "pam_systemd: Failed to connect to system bus: Connection refused" and the session never
//! started. This test reads the packaged unit file and asserts the dependency exists so it cannot
//! regress silently.

use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn bl5118_greetd_unit_orders_after_dbus() {
    let unit = std::fs::read_to_string(repo().join("image/systemd-dropin/greetd.service"))
        .expect("greetd.service unit file must exist in image/systemd-dropin/");

    // The [Unit] section must contain an After= line that includes dbus.service.
    // Multiple After= lines are valid; any one of them may carry the dependency.
    let mut in_unit_section = false;
    let mut has_dbus_after = false;
    for line in unit.lines() {
        let trimmed = line.trim();
        if trimmed == "[Unit]" {
            in_unit_section = true;
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_unit_section = false;
            continue;
        }
        if in_unit_section && trimmed.starts_with("After=") {
            let value = &trimmed["After=".len()..];
            if value.split_whitespace().any(|dep| dep == "dbus.service") {
                has_dbus_after = true;
            }
        }
    }

    assert!(
        has_dbus_after,
        "greetd.service must have After=dbus.service in [Unit] to prevent \
         'Failed to connect to system bus' on upgrade from alpha.5; \
         current [Unit] section:\n{}",
        unit.lines()
            .skip_while(|l| l.trim() != "[Unit]")
            .take_while(|l| !l.trim().starts_with('[') || l.trim() == "[Unit]")
            .collect::<Vec<_>>()
            .join("\n")
    );
}
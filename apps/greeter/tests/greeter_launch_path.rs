//! Headless test: verify the greetd default_session launch path for sankasi-greeter.
//!
//! CA1 acceptance: the greeter must start the compositor in greeter mode with
//! the greeter as its only client. This test verifies the packaging artifacts
//! (wrapper script, greetd config) are correctly wired without requiring a
//! running compositor or display server.

use std::path::Path;

/// The wrapper script must exist in the source tree and be referenced by build-deb.sh.
#[test]
fn greeter_session_wrapper_exists_in_source() {
    let wrapper = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../image/greetd/sankasi-greeter-session.sh");
    assert!(
        wrapper.exists(),
        "sankasi-greeter-session.sh must exist at {:?}",
        wrapper
    );
}

/// The wrapper script must reference both the compositor and greeter binaries.
#[test]
fn greeter_session_wrapper_references_correct_binaries() {
    let wrapper = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../image/greetd/sankasi-greeter-session.sh");
    let content = std::fs::read_to_string(&wrapper).expect("must read wrapper script");

    assert!(
        content.contains("/usr/bin/sankasi-compositor"),
        "wrapper must start sankasi-compositor"
    );
    assert!(
        content.contains("/usr/bin/sankasi-greeter"),
        "wrapper must launch sankasi-greeter"
    );
    assert!(
        content.contains("SANKASI_GREETER_MODE=1"),
        "wrapper must set SANKASI_GREETER_MODE=1 for compositor greeter mode"
    );
}

/// The greetd config must point default_session to the wrapper, not directly to the greeter.
#[test]
fn greetd_config_uses_wrapper_not_direct_greeter() {
    let config = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../image/greetd/sankasi.toml");
    let content = std::fs::read_to_string(&config).expect("must read greetd config");

    assert!(
        content.contains("sankasi-greeter-session"),
        "greetd default_session.command must use the wrapper script, not raw sankasi-greeter"
    );
    // Must NOT point directly to the greeter binary (that would skip compositor startup).
    let lines: Vec<&str> = content.lines().collect();
    for line in &lines {
        if line.contains("command") && line.contains("sankasi-greeter") {
            assert!(
                line.contains("sankasi-greeter-session"),
                "greetd command must reference wrapper, got: {}",
                line
            );
        }
    }
}

/// The wrapper script must be installed by build-deb.sh.
#[test]
fn build_deb_installs_greeter_session_wrapper() {
    let build_script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../image/build-deb.sh");
    let content = std::fs::read_to_string(&build_script).expect("must read build-deb.sh");

    assert!(
        content.contains("sankasi-greeter-session"),
        "build-deb.sh must install the greeter session wrapper"
    );
}

/// The greeter package must depend on sankasi-desktop (which provides the compositor).
#[test]
fn greeter_package_depends_on_compositor() {
    let build_script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../image/build-deb.sh");
    let content = std::fs::read_to_string(&build_script).expect("must read build-deb.sh");

    // Find the greeter package Depends line.
    let mut in_greeter_section = false;
    let mut found_dep = false;
    for line in content.lines() {
        if line.contains("Package: sankasi-greeter") {
            in_greeter_section = true;
        }
        if in_greeter_section && line.starts_with("Depends:") {
            assert!(
                line.contains("sankasi-desktop"),
                "greeter package must depend on sankasi-desktop for compositor, got: {}",
                line
            );
            found_dep = true;
            break;
        }
        // End of greeter section when we hit the next package or EOF marker.
        if in_greeter_section && line.starts_with("Package:") && !line.contains("sankasi-greeter") {
            break;
        }
    }
    assert!(found_dep, "must find Depends line in greeter package section");
}

/// The wrapper script must handle compositor PID lifecycle (start background, kill on greeter exit).
#[test]
fn greeter_session_wrapper_manages_compositor_lifecycle() {
    let wrapper = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../image/greetd/sankasi-greeter-session.sh");
    let content = std::fs::read_to_string(&wrapper).expect("must read wrapper script");

    assert!(
        content.contains("COMPOSITOR_PID"),
        "wrapper must track compositor PID"
    );
    assert!(
        content.contains("kill"),
        "wrapper must kill compositor when greeter exits"
    );
    assert!(
        content.contains("wait"),
        "wrapper must wait for compositor to exit"
    );
}
/// BL411: The session wrapper script contains agreety fallback logic.
#[test]
fn bl411_session_wrapper_has_agreety_fallback() {
    let wrapper = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../image/greetd/sankasi-greeter-session.sh");
    let content = std::fs::read_to_string(&wrapper)
        .expect("sankasi-greeter-session.sh must exist");

    // Must reference agreety as the fallback greeter.
    assert!(
        content.contains("agreety"),
        "BL411: wrapper must contain agreety fallback reference"
    );

    // Must have fallback logic for missing greeter binary.
    assert!(
        content.contains("falling back to agreety"),
        "BL411: wrapper must log fallback message when greeter is missing"
    );

    // Must have fallback logic for greeter crash (non-zero exit).
    assert!(
        content.contains("GREETER_EXIT") && content.contains("-ne 0"),
        "BL411: wrapper must check greeter exit code for crash fallback"
    );

    // Must exec agreety with --command pointing to sankasi-desktop.
    assert!(
        content.contains("--command") && content.contains("sankasi-desktop"),
        "BL411: agreety fallback must launch sankasi-desktop as the user session"
    );
}

/// BL411: The greetd config still points default_session to the wrapper script.
#[test]
fn bl411_greetd_config_uses_wrapper_not_raw_greeter() {
    let config = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../image/greetd/sankasi.toml");
    let content = std::fs::read_to_string(&config)
        .expect("image/greetd/sankasi.toml must exist");

    assert!(
        content.contains("[default_session]"),
        "BL411: greetd config must have [default_session] section"
    );
    assert!(
        content.contains("sankasi-greeter-session"),
        "BL411: default_session.command must use the wrapper script"
    );
    // Must NOT point directly to the greeter binary.
    for line in content.lines() {
        if line.contains("command") && line.contains("sankasi-greeter") {
            assert!(
                line.contains("sankasi-greeter-session"),
                "BL411: command must reference wrapper, not raw greeter: {}",
                line
            );
        }
    }
}

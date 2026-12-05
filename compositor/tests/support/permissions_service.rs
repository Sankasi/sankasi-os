//! Shared by the tests that run the REAL consent service (`sankasi-permissions`): where its binary is, and the signed install of
//! the app they ask about (the fixture of the permissions crate's own tests, `signed_fixture`).
//!
//! The service binary is `SANKASI_PERMISSIONS_BIN` when set, else `sankasi-permissions` next to the test binaries (built here with
//! `cargo build -p sankasi-permissions` when it is not there yet), so these tests run for real in a plain `cargo test` and are
//! never a silent "not run".
#![allow(dead_code)]
use std::path::PathBuf;

#[path = "../../../crates/permissions/tests/signed_fixture/mod.rs"]
pub mod signed_fixture;

pub fn permissions_bin() -> PathBuf {
    if let Some(b) = sankasi_env::var_os("SANKASI_PERMISSIONS_BIN") {
        return PathBuf::from(b);
    }
    let exe = std::env::current_exe().expect("the test binary's path");
    // where the service binary is: next to the test binaries (`target/<profile>`), found from wherever cargo put this one (an integration
    // test sits in `deps/`, a unit test of a binary may sit under `build/<package>/<hash>/out/`), or in CARGO_TARGET_DIR
    let find = || -> Option<PathBuf> {
        let mut dirs: Vec<PathBuf> = exe.ancestors().skip(1).flat_map(|a| [a.to_path_buf(), a.join("debug"), a.join("release")]).collect();
        if let Some(t) = std::env::var_os("CARGO_TARGET_DIR") {
            dirs.extend([PathBuf::from(&t).join("debug"), PathBuf::from(&t).join("release")]);
        }
        dirs.into_iter().map(|d| d.join("sankasi-permissions")).find(|p| p.is_file())
    };
    if let Some(b) = find() {
        return b;
    }
    let release = exe.ancestors().any(|a| a.file_name().is_some_and(|n| n == "release"));
    let mut cmd = std::process::Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cmd.args(["build", "-p", "sankasi-permissions", "--bin", "sankasi-permissions"]);
    if release {
        cmd.arg("--release");
    }
    let status = cmd.current_dir(env!("CARGO_MANIFEST_DIR")).status().expect("cargo build of the permissions service");
    assert!(status.success(), "building the permissions service failed");
    let bin = find();
    assert!(bin.is_some(), "the permissions service binary was not found after building it");
    bin.unwrap()
}

/// The signed install of `notes` (files.read) under `packages`, and the environment the service needs to trust its signer.
pub fn install_notes(packages: &std::path::Path) -> Vec<(&'static str, std::ffi::OsString)> {
    install_app(packages, &serde_json::json!({"id": "notes", "name": "Notes", "permissions": ["files.read"]}))
}

/// The signed install of the app `manifest` names under `packages`, and the environment that makes the service trust its signer.
pub fn install_app(packages: &std::path::Path, manifest: &serde_json::Value) -> Vec<(&'static str, std::ffi::OsString)> {
    signed_fixture::testing::install(packages, manifest, &[]);
    vec![
        ("SANKASI_TRUSTED_SIGNING_KEY", signed_fixture::testing::platform_key_hex().into()),
        // a nonexistent trust directory: the service reads the key above, not /etc/sankasi/trust
        ("SANKASI_TRUST_DIR", packages.join("../trust-does-not-exist").into_os_string()),
    ]
}

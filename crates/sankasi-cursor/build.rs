//! BL2853: the Sankasi XCursor files (design/icon-theme/*/cursors) are not committed (3.6 MB of generated binaries per theme):
//! `tools/icons/gen_cursors.py` draws them. This step runs it when they are missing and Pillow is present, so the pointer tests (and a
//! debug run, which reads the repo's theme) work where they can; without Pillow it says so and the tests skip. Set
//! SANKASI_NO_CURSOR_GEN to keep the build from touching the tree.
use std::path::Path;
use std::process::Command;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let script = root.join("tools/icons/gen_cursors.py");
    let themes = root.join("design/icon-theme");
    println!("cargo:rerun-if-changed={}", script.display());
    println!("cargo:rerun-if-changed={}", themes.join("Sankasi/cursors").display());
    println!("cargo:rerun-if-changed={}", themes.join("Sankasi-Dark/cursors").display());
    println!("cargo:rerun-if-env-changed=SANKASI_NO_CURSOR_GEN");
    if std::env::var_os("SANKASI_NO_CURSOR_GEN").is_some() || !script.exists() || !themes.join("Sankasi").is_dir() {
        return;
    }
    if ["Sankasi", "Sankasi-Dark"].iter().all(|t| themes.join(t).join("cursors").is_dir()) {
        return;
    }
    let pillow = Command::new("python3").args(["-c", "import PIL"]).status().map(|s| s.success()).unwrap_or(false);
    if !pillow {
        println!("cargo:warning=the Sankasi cursor theme is not generated: Pillow is not installed (the pointer tests will skip)");
        return;
    }
    match Command::new("python3").arg(&script).status() {
        Ok(s) if s.success() => {}
        other => println!("cargo:warning=tools/icons/gen_cursors.py did not run cleanly ({other:?}): the pointer tests will skip"),
    }
}

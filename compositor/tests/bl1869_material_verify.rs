//! BL1869: the sk-material-verify tool exits 1 naming the material and the column on a drifted table, 0 on the real one.
use std::process::Command;

fn run(doc: &str) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_sk-material-verify")).arg(doc).output().unwrap();
    (out.status.code().unwrap(), String::from_utf8_lossy(&out.stderr).into_owned() + &String::from_utf8_lossy(&out.stdout))
}

#[test]
fn bl1869_a_fixture_with_popover_blur_class_heavy_exits_1_naming_both() {
    let doc = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/materials_drift.md");
    let (code, text) = run(doc);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("popover") && text.contains("Blur class"), "{text}");
}

#[test]
fn bl1869_the_real_table_exits_0() {
    let doc = concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/design/fluid.md");
    let (code, text) = run(doc);
    assert_eq!(code, 0, "{text}");
}

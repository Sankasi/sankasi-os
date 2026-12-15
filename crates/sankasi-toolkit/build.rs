use std::{env, fs, path::PathBuf};
fn main() {
    let tokens =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../design/tokens.json");
    println!("cargo:rerun-if-changed={}", tokens.display());
    let tokens: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(tokens).unwrap()).unwrap();
    let mut code = String::new();
    for (key, name) in [
        ("1", "S1"),
        ("2", "S2"),
        ("3", "S3"),
        ("4", "S4"),
        ("5", "S5"),
        ("6", "S6"),
        ("8", "S8"),
        ("row", "ROW"),
        ("menu_row", "MENU_ROW"),
        ("row_compact", "ROW_COMPACT"),
        ("card_pad", "CARD_PAD"),
        ("card_pad_top", "CARD_PAD_TOP"),
        ("section_gap", "SECTION_GAP"),
    ] {
        let value = tokens["space"][key]
            .as_u64()
            .expect("required spacing token");
        code += &format!("pub const {name}: u32 = {value};\n");
    }
    fs::write(
        PathBuf::from(env::var("OUT_DIR").unwrap()).join("spacing.rs"),
        code,
    )
    .unwrap();
}

//! The looks of the trusted surface and the folder picker are platform data in JSON files (`src/shell/trusted_surface.json`,
//! `src/shell/folder_picker.json`). The compositor parses no JSON text of its own at run time (CG6) and a look that went
//! through the decoder could be unreadable at the moment a security question is shown, so each file is turned here, at build
//! time, into a `serde_json::json!` expression that `look()` includes: the file stays the one source and nothing can drift.
use std::path::Path;

fn main() {
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    for name in ["trusted_surface", "folder_picker"] {
        let src = format!("src/shell/{name}.json");
        println!("cargo:rerun-if-changed={src}");
        let text = std::fs::read_to_string(&src).unwrap_or_else(|e| panic!("{src}: {e}"));
        let mut look: serde_json::Value =
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("{src} is not valid JSON: {e}"));
        // the file's own note is for people, not part of the look
        look.as_object_mut()
            .unwrap_or_else(|| panic!("{src}: a look is an object"))
            .remove("$comment");
        std::fs::write(
            Path::new(&out).join(format!("{name}_look.rs")),
            format!("serde_json::json!({look})"),
        )
        .unwrap_or_else(|e| panic!("writing the look of {name}: {e}"));
    }
    // S12: full RELRO and a non-executable stack for the compositor's binaries whatever RUSTFLAGS the build is given (a RUSTFLAGS
    // variable replaces the rustflags of .cargo/config.toml, and the deb build's own flags are only one way to be built).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-link-arg-bins=-Wl,-z,relro,-z,now,-z,noexecstack");
    }
    println!("cargo:rerun-if-changed=build.rs");
}

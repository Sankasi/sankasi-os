//! CG6: what the compositor shows from files goes through the sandboxed decoder process, with the same pixels as
//! before, and nothing that parses an image or an SVG is linked into the compositor any more.
use std::path::PathBuf;
use std::process::Command;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The helper as the deb builds it (compositor/decode, its own crate, release: a debug build takes longer than the
/// compositor waits for a 4K wallpaper).
fn helper() -> PathBuf {
    let dir = manifest_dir().join("decode");
    let st = Command::new(env!("CARGO"))
        .args([
            "build",
            "-j",
            "8",
            "--quiet",
            "--release",
            "--bin",
            "sankasi-decode",
            // the crate is a workspace member now: without this the binary lands in the workspace's target directory,
            // not under decode/target where the path below looks
            "--target-dir",
        ])
        .arg(dir.join("target"))
        .current_dir(&dir)
        .env_remove("CARGO_TARGET_DIR")
        .status()
        .expect("run cargo");
    assert!(st.success(), "cargo build sankasi-decode");
    dir.join("target").join("release").join("sankasi-decode")
}

#[test]
fn the_wallpaper_and_icons_come_from_the_helper() {
    std::env::set_var("SANKASI_DECODE_HELPER", helper());
    let jpg = manifest_dir().join("assets/wallpapers/fjord.jpg");
    let px = sankasi_compositor::decode::wallpaper(jpg.to_str().unwrap(), 1280, 720)
        .expect("decoded by the helper");
    assert_eq!(px.len(), 1280 * 720 * 4);
    assert!(px.chunks(4).all(|p| p[3] == 255), "opaque");
    // an SVG, through the helper (the compositor's own launcher and dock icons that drew them are gone, CG7)
    let svg = manifest_dir().join("../design/icons/calendar.svg");
    let bytes = sankasi_compositor::decode::read_capped(&svg).expect("the icon file");
    let icon = sankasi_compositor::decode::svg("calendar", &bytes, 48).expect("drawn by the helper");
    assert_eq!(icon.len(), 48 * 48 * 4);
    assert!(icon.chunks(4).any(|p| p[3] > 0), "something drawn");
    assert!(
        sankasi_compositor::decode::read_capped(std::path::Path::new("/nonexistent.svg")).is_none()
    );
    // a file that is not an image: nothing, not a crash
    assert!(sankasi_compositor::decode::wallpaper(svg.to_str().unwrap(), 64, 64).is_none());
    assert!(sankasi_compositor::decode::wallpaper("/nonexistent.jpg", 64, 64).is_none());
    let s = sankasi_compositor::decode::selftest().unwrap();
    assert!(
        s.contains("open=denied") && s.contains("seccomp=true"),
        "{s}"
    );
}

#[test]
fn no_image_or_svg_parser_is_linked_into_the_compositor() {
    // the compositor's own dependencies: no SVG parser at all
    for krate in ["resvg", "usvg"] {
        let out = Command::new(env!("CARGO"))
            .args(["tree", "-e", "normal", "--offline", "-i", krate])
            .current_dir(manifest_dir())
            .output()
            .unwrap();
        // an absent package is an error in older cargo ("did not match any packages") but exit 0 with "nothing to print" and no
        // tree in newer ones (cargo 1.9x): it is a dependency only when a tree is printed
        let present = out.status.success() && !String::from_utf8_lossy(&out.stdout).trim().is_empty();
        assert!(
            !present,
            "{krate} is a dependency of the compositor again:\n{}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
    // and the binary: the engine (sankasi-ui, for its theme) carries PNG, JPEG and GIF decoders for apps; none of
    // their code may be reachable from the compositor, so none is in what it runs
    let bin = env!("CARGO_BIN_EXE_sankasi-compositor");
    let out = Command::new("nm").args(["-C", bin]).output();
    let Ok(out) = out else {
        eprintln!("nm is not installed; the binary is not checked");
        return;
    };
    let syms = String::from_utf8_lossy(&out.stdout);
    for needle in [
        "zune_jpeg::",
        "jpeg_decoder::",
        "png::decoder::",
        "gif::reader::",
        "resvg::",
        "usvg::",
        "sankasi_ui::imagesrc::",
    ] {
        let hits: Vec<&str> = syms
            .lines()
            .filter(|l| l.contains(needle))
            // a standard library generic named after one of their types is not their code: in a release link, identical
            // functions are folded into one that keeps any one of their names (`<alloc::raw_vec::RawVec<sankasi_ui::text::
            // PlacedGlyph>>::grow_one`, called by nothing, was the grow of another vector of the same element size)
            .filter(|l| {
                let name = l.splitn(3, ' ').nth(2).unwrap_or("");
                !["<alloc::", "<core::", "<std::"]
                    .iter()
                    .any(|p| name.starts_with(p))
            })
            .take(3)
            .collect();
        assert!(
            hits.is_empty(),
            "{needle} code is in the compositor binary: {hits:?}"
        );
    }
}

#[test]
fn the_compositor_reads_json_through_the_helper_and_parses_no_json_text_itself() {
    std::env::set_var("SANKASI_DECODE_HELPER", helper());
    #[derive(serde::Deserialize, Debug, PartialEq)]
    struct Layout {
        schema: u32,
        dock: Dock,
    }
    #[derive(serde::Deserialize, Debug, PartialEq)]
    struct Dock {
        use_package_dock: bool,
    }
    let l: Layout = sankasi_compositor::decode::json(
        "layout.json",
        r#"{"schema": 1, "dock": {"use_package_dock": true}}"#,
    )
    .unwrap();
    assert!(l.dock.use_package_dock);
    assert_eq!(l.schema, 1);
    assert!(sankasi_compositor::decode::json::<Layout>("bad", "{nope").is_err());
    let huge = " ".repeat(sankasi_compositor::decode::MAX_JSON + 1);
    assert!(sankasi_compositor::decode::json_value("huge", huge.as_bytes()).is_err());

    // no production code in compositor/src parses JSON text: everything goes through decode::json. Allowed: the
    // fallback in decode.rs (only when the helper is not installed) and the recovery self-test's own embedded file.
    let mut found = Vec::new();
    let mut stack = vec![manifest_dir().join("src")];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let rel = p
                .strip_prefix(manifest_dir())
                .unwrap()
                .to_string_lossy()
                .into_owned();
            if !rel.ends_with(".rs")
                || rel.ends_with("_tests.rs")
                || rel.ends_with("/tests.rs")
                || rel == "src/decode.rs"
                || rel == "src/bin/recovery-selftest.rs"
            {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap();
            // the unit tests at the end of a file may parse their own literals
            let code = text.split("#[cfg(test)]\nmod ").next().unwrap();
            for (i, line) in code.lines().enumerate() {
                if [
                    "serde_json::from_str",
                    "serde_json::from_slice",
                    "serde_json::from_reader",
                ]
                .iter()
                .any(|n| line.contains(n))
                {
                    found.push(format!("{rel}:{}: {}", i + 1, line.trim()));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "JSON text parsed in the compositor:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_compositor_reads_no_font_from_outside() {
    // CG6 step 3: its one font is compiled in; nothing loads a font file at runtime
    let mut embedded = Vec::new();
    let mut loads = Vec::new();
    let mut stack = vec![manifest_dir().join("src")];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            if p.extension().is_none_or(|x| x != "rs") {
                continue;
            }
            let rel = p
                .strip_prefix(manifest_dir())
                .unwrap()
                .to_string_lossy()
                .into_owned();
            for (i, line) in std::fs::read_to_string(&p).unwrap().lines().enumerate() {
                let l = line.trim();
                if l.starts_with("//") {
                    continue;
                }
                if l.contains("include_bytes!") && (l.contains(".ttf") || l.contains(".otf")) {
                    embedded.push(format!("{rel}:{}", i + 1));
                }
                if [
                    "FontVec",
                    "try_from_vec",
                    "fontconfig",
                    "fontdb",
                    "/usr/share/fonts",
                ]
                .iter()
                .any(|n| l.contains(n))
                {
                    loads.push(format!("{rel}:{}: {l}", i + 1));
                }
            }
        }
    }
    assert_eq!(embedded.len(), 1, "one embedded font (Inter): {embedded:?}");
    assert!(
        loads.is_empty(),
        "a font loaded at runtime:\n{}",
        loads.join("\n")
    );

    // and the engine's text stack (shaping, its font loading, emoji) is not in the binary; ab_glyph, for the
    // embedded Inter, is: the check sees what is there
    let bin = env!("CARGO_BIN_EXE_sankasi-compositor");
    let Ok(out) = Command::new("nm").args(["-C", bin]).output() else {
        eprintln!("nm is not installed; the binary is not checked");
        return;
    };
    let syms = String::from_utf8_lossy(&out.stdout);
    assert!(syms.contains("ab_glyph"), "nm read the binary");
    for needle in ["rustybuzz::", "sankasi_ui::text::", "sankasi_ui::emoji::"] {
        let hits: Vec<&str> = syms
            .lines()
            .filter(|l| l.contains(needle))
            // a standard library generic named after one of their types is not their code: in a release link, identical
            // functions are folded into one that keeps any one of their names (`<alloc::raw_vec::RawVec<sankasi_ui::text::
            // PlacedGlyph>>::grow_one`, called by nothing, was the grow of another vector of the same element size)
            .filter(|l| {
                let name = l.splitn(3, ' ').nth(2).unwrap_or("");
                !["<alloc::", "<core::", "<std::"]
                    .iter()
                    .any(|p| name.starts_with(p))
            })
            .take(3)
            .collect();
        assert!(
            hits.is_empty(),
            "{needle} code is in the compositor binary: {hits:?}"
        );
    }
}

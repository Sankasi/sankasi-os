//! BL5151 (loop44/launcher-frost): verify the launcher uses present_glass so
//! the compositor's frost shows through instead of opaque pixels covering it.
//! The launcher previously drew opaque background via buf.clear(bg) and called
//! window.present(renderer.pixels()), which covered the compositor's frost
//! with opaque pixels — leaving Files names/dates sharp behind the launcher.
//! The fix converts both present sites to use vibrancy::present_glass, which
//! extracts alpha via black/white dual-render and presents ARGB with transparent
//! background where the compositor draws frosted glass.

/// main.rs must call present_glass so the launcher gets frosted glass.
#[test]
fn bl5151_launcher_uses_present_glass() {
    let src = include_str!("main.rs");
    assert!(
        src.contains("present_glass"),
        "BL5151: launcher main.rs must use vibrancy::present_glass for frosted glass"
    );
}

/// main.rs must have a glass_white renderer for the dual-render technique.
#[test]
fn bl5151_launcher_has_glass_white_renderer() {
    let src = include_str!("main.rs");
    assert!(
        src.contains("glass_white"),
        "BL5151: launcher main.rs must have a glass_white renderer for present_glass"
    );
}
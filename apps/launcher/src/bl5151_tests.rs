//! BL5151 (loop44/launcher-frost) — re-derived under BL5317 (reopened) and the
//! owner rule of 15 Dec (BL9956): the launcher is a floating panel and takes the
//! SOLID popover material. The frost dual-render (present_glass + a second
//! "glass_white" renderer extracting alpha from a black/white pair) is gone — it
//! was the translucent path that let the Files names/dates read through the card
//! while the compositor's frost drew behind it. Glass stays on the top bar and
//! sidebars only; the launcher presents one opaque frame.

/// The shipped main() presents one opaque frame: no vibrancy region and no
/// present_glass dual-render anywhere in it.
#[test]
fn bl5151_launcher_uses_present_glass() {
    let src = include_str!("main.rs");
    let main_start = src.find("fn main()").expect("fn main() must exist");
    let main_end = src[main_start..]
        .find("/// Keys the launcher acts on besides typing.")
        .map(|i| main_start + i)
        .unwrap_or(src.len());
    let main_body = &src[main_start..main_end];
    for forbidden in ["present_glass", "set_vibrancy"] {
        assert!(
            !main_body.contains(forbidden),
            "BL5317 (re-derived from BL5151): the shipped main() must not call {} — the \
             launcher is the solid popover material, glass stays on the top bar and sidebars",
            forbidden
        );
    }
}

/// The glass dual-render's second renderer is gone with the frost path: the
/// launcher owns exactly one renderer and presents its pixels opaquely.
#[test]
fn bl5151_launcher_has_glass_white_renderer() {
    let src = include_str!("main.rs");
    let main_start = src.find("fn main()").expect("fn main() must exist");
    let main_end = src[main_start..]
        .find("/// Keys the launcher acts on besides typing.")
        .map(|i| main_start + i)
        .unwrap_or(src.len());
    let main_body = &src[main_start..main_end];
    assert!(
        !main_body.contains("glass_white"),
        "BL5317 (re-derived from BL5151): the glass dual-render renderer must be gone — \
         the launcher presents one opaque frame"
    );
    // BL5315: the frame's root fill is the solid panel (fill_solid_panel in the draw path) and both
    // present sites hand the frame to present_solid_panel(), which packs every presented pixel opaque.
    assert!(
        main_body.contains("present_solid_panel(&mut window, &mut renderer, &theme);")
            && src.contains("fill_solid_panel(buf, theme.dark);")
            && src.contains("window.present(&out);"),
        "BL5317 (re-derived from BL5151): the launcher presents its own opaque pixels"
    );
}
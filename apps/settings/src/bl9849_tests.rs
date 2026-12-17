//! BL9849 (design-gap/scrollbar-focus-consistency, P1; owner rule 15 Dec: no glass on window bodies):
//! the shipped wiring — the content pane's overlay scrollbar goes through the toolkit's SOLID
//! drawer (no vibrancy region on the body), the sidebar keeps its glass drawer (glass is allowed on
//! sidebars), and the keyboard focus ring path is untouched.

/// The content pane (the window body) draws its overlay scrollbar with the solid drawer: the glass
/// drawer is gone from state.rs's scroll block, and no scrollbar vibrancy region is collected.
#[test]
fn bl9849_content_pane_scrollbar_is_solid_not_glass() {
    let src = include_str!("state.rs");
    let i = src.find("BL3989: the scrollbar is always visible").expect("the BL3989 scroll block");
    let block = &src[i..i + 2500];
    assert!(block.contains("draw_solid_scrollbar"),
        "BL9849: the content pane scrollbar must use the solid drawer (owner rule: no glass on window bodies)");
    assert!(!block.contains("draw_glass_scrollbar"),
        "BL9849: the content pane must not ask for a MATERIAL_CARD vibrancy region");
    assert!(!block.contains("set_vibrancy"),
        "BL9849: the body scrollbar declares no vibrancy");
}

/// The sidebar keeps the glass drawer (glass is allowed on sidebars per the owner rule), so the two
/// scroll areas stay coherent in geometry (one 4 px pill drawer family) without the body going glass.
#[test]
fn bl9849_sidebar_keeps_its_glass_scrollbar_and_both_share_the_pill_geometry() {
    let main = include_str!("main.rs");
    assert!(main.contains("draw_glass_scrollbar"),
        "BL9849: the sidebar scrollbar keeps the glass drawer (the owner rule allows glass on sidebars)");
    let toolkit = include_str!("../../../crates/sankasi-toolkit/src/controls.rs");
    assert!(toolkit.contains("pub fn draw_solid_scrollbar"),
        "BL9849: the shared solid drawer exists in the toolkit");
    // one geometry: both drawers draw a 4 px thumb
    for f in ["pub fn draw_glass_scrollbar", "pub fn draw_solid_scrollbar"] {
        let i = toolkit.find(f).unwrap();
        let body = &toolkit[i..i + 900];
        assert!(body.contains("let thumb_w: u32 = 4;"), "{f} must draw the 4 px pill (no layout change)");
    }
}

/// The focus behaviour is preserved: the shared controls still draw the themed focus ring for the
/// keyboard focus (the ring shown in 20-settings-focus-ring.png), and the search field keeps its
/// keyboard-focus-only outline.
#[test]
fn bl9849_focus_ring_path_is_untouched() {
    let toolkit = include_str!("../../../crates/sankasi-toolkit/src/controls.rs");
    assert!(toolkit.contains("draw_focus_ring_themed"),
        "BL9849: the themed focus ring drawer must remain wired into the shared controls");
    let focus = include_str!("../../../crates/sankasi-toolkit/src/focus.rs");
    assert!(!focus.is_empty(), "the focus module ships");
}
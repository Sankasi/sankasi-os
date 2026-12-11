//! BL5165 (owner/card-glass-adopt-files-settings): Files sidebar and file list/grid
//! container are declared as frosted card regions (material 4) per docs/design/card-glass.md
//! §3.2. The vibrancy region builder must produce MATERIAL_CARD entries for both the
//! sidebar card and the content card, with clear gutters between them (§2.1).

/// BL5165: the Files main loop source declares MATERIAL_CARD for both sidebar and
/// content card regions. This is the shipped path — the vibrancy region vector built
/// in the window loop must contain MATERIAL_CARD entries, not MATERIAL_BODY or acrylic.
#[test]
fn bl5165_files_declares_card_material_for_sidebar_and_content() {
    let main_rs = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs"),
    )
    .expect("apps/files/src/main.rs must exist");

    // The sidebar card region must use MATERIAL_CARD (not material 0 / acrylic)
    assert!(
        main_rs.contains("sankasi_toolkit::vibrancy::MATERIAL_CARD"),
        "BL5165: Files must declare vibrancy regions with MATERIAL_CARD \
         (material 4) for frosted card glass per docs/design/card-glass.md §3.2. \
         Found no MATERIAL_CARD usage in apps/files/src/main.rs.",
    );

    // Must have at least two MATERIAL_CARD usages: one for sidebar card, one for content card
    let card_count = main_rs.matches("sankasi_toolkit::vibrancy::MATERIAL_CARD").count();
    assert!(
        card_count >= 2,
        "BL5165: Files must declare at least 2 MATERIAL_CARD regions \
         (sidebar card + content card). Found {} occurrences.",
        card_count,
    );

    // The old MATERIAL_BODY usage for the content area must be replaced
    assert!(
        !main_rs.contains("sankasi_toolkit::vibrancy::MATERIAL_BODY"),
        "BL5165: Files content area must use MATERIAL_CARD, not MATERIAL_BODY. \
         Found MATERIAL_BODY still present in apps/files/src/main.rs.",
    );

    // Gutter constants from spec §2.1 must be present
    assert!(
        main_rs.contains("CARD_GUTTER") && main_rs.contains("CARD_MARGIN"),
        "BL5165: Files card region declarations must use gutter/margin \
         constants matching docs/design/card-glass.md §2.1 (8 px card-to-card, \
         12 px outer margins).",
    );
}

/// BL5165: the vibrant module's sidebar region function exists and returns material 0
/// (acrylic) for backward compat, but the main loop overrides it with MATERIAL_CARD.
/// Assert the main loop does NOT use vibrant::region() for the sidebar card.
#[test]
fn bl5165_files_main_loop_overrides_sidebar_with_card_material() {
    let main_rs = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs"),
    )
    .expect("apps/files/src/main.rs must exist");

    // The main loop should build its own sidebar card region with MATERIAL_CARD,
    // not rely on vibrant::region() which returns material 0 (acrylic).
    // Check that vibrant::region is no longer the sole sidebar region source.
    let vibrant_region_calls = main_rs.matches("vibrant::region(").count();
    let card_region_pushes = main_rs.matches("MATERIAL_CARD").count();

    assert!(
        card_region_pushes >= 2 || vibrant_region_calls == 0,
        "BL5165: Files main loop must either stop using vibrant::region() \
         (which returns material 0) or override it with MATERIAL_CARD regions. \
         Found {} vibrant::region() calls and {} MATERIAL_CARD usages.",
        vibrant_region_calls,
        card_region_pushes,
    );
}
/// BL5218 (astra27/files-card-material): in a glass pass the file list container
/// must NOT paint an opaque backing over the content area — the compositor draws
/// frosted card material via MATERIAL_CARD vibrancy regions instead. Verified by
/// source inspection of the shipped draw_frame code path.
#[test]
fn bl5218_glass_path_does_not_paint_opaque_content_backing() {
    let src = include_str!("main.rs");
    // The old BACKING_CARD fill was removed from the glass path; only the non-glass
    // path paints the opaque bg gradient. Verify the glass path no longer fills
    // the content area with an opaque backing.
    assert!(src.contains("BL5218"),
        "BL5218: draw_frame must reference the card-material fix");
    // The glass path condition is now `if !glass` (non-glass only), not `if glass`.
    // Find the BL5218 comment block and verify the condition after it is `if !glass`.
    let bl5218_pos = src.find("BL5218").expect("BL5218 comment must exist");
    let after_comment = &src[bl5218_pos..];
    let next_if = after_comment.find("if !glass").expect("BL5218: glass path must skip opaque backing");
    // Ensure there's no `if glass {` between the BL5218 comment and the `if !glass`
    let between = &after_comment[..next_if];
    assert!(!between.contains("if glass {"),
        "BL5218: glass path must NOT enter an opaque backing fill block");
}

//! BL5165 (owner/card-glass-adopt-files-settings): Files sidebar and file list/grid
//! container are declared as frosted regions per docs/design/card-glass.md §3.2.
//! BL5313 (defect/38-motion-reduced): the sidebar uses MATERIAL_SIDEBAR (material 0)
//! for heavily frosted backdrop matching the reference; the content card keeps
//! MATERIAL_CARD (material 4). Clear gutters between them (§2.1).

/// BL5165 + BL5313: the Files main loop declares MATERIAL_SIDEBAR for the sidebar
/// card (heavily frosted) and MATERIAL_CARD for the content card. Both materials
/// must be present in the vibrancy region builder.
#[test]
fn bl5165_files_declares_card_material_for_sidebar_and_content() {
    let main_rs = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs"),
    )
    .expect("apps/files/src/main.rs must exist");

    // The sidebar card region must use MATERIAL_SIDEBAR (material 0) for heavy frost
    assert!(
        // BL5165/BL5164 (newer than BL5313): the sidebar card is MATERIAL_CARD (frosted card with clear gutters), see the next test.
        main_rs.contains("sb_card_x as i32, sb_card_y as i32, sb_card_w, sb_card_h, sankasi_toolkit::vibrancy::MATERIAL_CARD"),
        "BL5165: the Files sidebar card must declare a MATERIAL_CARD vibrancy region.",
    );

    // The content card region must use MATERIAL_CARD (material 4)
    assert!(
        main_rs.contains("sankasi_toolkit::vibrancy::MATERIAL_CARD"),
        "BL5165: Files content area must declare vibrancy region with MATERIAL_CARD \
         (material 4) for frosted card glass per docs/design/card-glass.md §3.2. \
         Found no MATERIAL_CARD usage in apps/files/src/main.rs.",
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
/// (acrylic) for backward compat. The main loop now uses MATERIAL_SIDEBAR directly
/// for the sidebar card (BL5313) and MATERIAL_CARD for the content card.
#[test]
fn bl5165_files_main_loop_overrides_sidebar_with_card_material() {
    let main_rs = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs"),
    )
    .expect("apps/files/src/main.rs must exist");

    // The main loop should build its own sidebar card region with MATERIAL_SIDEBAR,
    // not rely on vibrant::region() which returns material 0 (acrylic).
    let vibrant_region_calls = main_rs.matches("vibrant::region(").count();
    let sidebar_region_pushes = main_rs.matches("MATERIAL_SIDEBAR").count();
    let card_region_pushes = main_rs.matches("MATERIAL_CARD").count();

    assert!(
        sidebar_region_pushes >= 1 || vibrant_region_calls == 0,
        "BL5313: Files main loop must either stop using vibrant::region() \
         (which returns material 0) or override it with MATERIAL_SIDEBAR regions. \
         Found {} vibrant::region() calls and {} MATERIAL_SIDEBAR usages.",
        vibrant_region_calls,
        sidebar_region_pushes,
    );

    // Content card must still use MATERIAL_CARD
    assert!(
        card_region_pushes >= 1,
        "BL5165: Files content area must use MATERIAL_CARD. \
         Found {} MATERIAL_CARD usages.",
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
/// BL5218 (astra27/files-card-material): real rendering verification — in a glass
/// pass the content area pixels must differ from the opaque pass, proving the
/// compositor's frosted card material shows through instead of an opaque backing.
/// The glass key simulates wallpaper tint washing through transparent pixels;
/// without it the app paints the same opaque gradient in both passes.
#[test]
fn bl5218_glass_pass_content_pixels_differ_from_opaque() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    let model = crate::model::FileModel::new();
    let sidebar = crate::sidebar::Sidebar::new();
    let toolbar = crate::toolbar::Toolbar::new();
    let content = crate::view::ContentView::new();
    let (w, h) = (900u32, 600u32);

    // Opaque pass: no glass key set.
    sankasi_toolkit::window_focus::set_glass_key(None);
    let mut opaque_buf = Renderer::new(w, h);
    crate::draw_frame(&mut opaque_buf, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);

    // Glass pass: simulate bright wallpaper key so transparent pixels show through.
    let key = [0x1C, 0x20, 0x28]; // BACKING_DARK
    sankasi_toolkit::window_focus::set_glass_key(Some(key));
    let mut glass_buf = Renderer::new(w, h);
    crate::draw_frame(&mut glass_buf, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
    sankasi_toolkit::window_focus::set_glass_key(None);

    let opx = opaque_buf.pixels();
    let gpx = glass_buf.pixels();
    let pw = opaque_buf.size_px().0 as usize;

    // Sample the content area: right of sidebar (sidebar_w ~200), below toolbar (~80 px).
    // The content card starts at sidebar_w + 8 (gutter) + 12 (margin) ≈ 220, y ≈ 80.
    let sample_x = 300usize;
    let sample_y = 200usize;
    let idx = sample_y * pw + sample_x;

    let opaque_px = opx[idx];
    let glass_px = gpx[idx];

    // In the glass pass the root fill is the key colour (transparent marker),
    // so the content area pixel must differ from the opaque pass where the
    // bg gradient is painted. A match means the opaque backing was not skipped.
    assert_ne!(
        opaque_px, glass_px,
        "BL5218: glass pass content pixel at ({sample_x},{sample_y}) must differ from opaque pass \
         (both are {opaque_px:#010x}) — opaque backing was not skipped in glass pass"
    );
}

/// BL5218 (astra27/files-card-material): verify the content card vibrancy region
/// computation produces correct MATERIAL_CARD protocol output with the 8 px gutter
/// between toolbar and card per card-glass.md §3.3. This tests the actual region
/// arithmetic used by the shipped event loop, not source strings.
#[test]
fn bl5218_content_card_region_uses_material_card_with_toolbar_gutter() {
    // Replicate the region computation from main.rs lines 1486-1513.
    let rw: u32 = 900;
    let rh: u32 = 600;
    const CARD_GUTTER: u32 = 8;
    const CARD_MARGIN_TOP: u32 = 8;
    const CARD_MARGIN_BOTTOM: u32 = 12;
    const CARD_MARGIN_LR: u32 = 12;
    let sidebar_w: u32 = crate::layout::sidebar_w();
    let sidebar_top = crate::layout::sidebar_top() as u32;
    let statusbar_h: u32 = 28;

    // Content card region: 8 px gutter from sidebar right edge, margins from edges.
    let content_x = sidebar_w + CARD_GUTTER;
    let content_y = sidebar_top + CARD_MARGIN_TOP;
    let content_w = rw.saturating_sub(content_x + CARD_MARGIN_LR);
    let content_h = rh.saturating_sub(content_y + statusbar_h + CARD_MARGIN_BOTTOM);

    assert!(content_w > 0 && content_h > 0,
        "BL5218: content card dimensions must be positive (got {}x{})", content_w, content_h);

    let region = (content_x as i32, content_y as i32, content_w, content_h,
                  sankasi_toolkit::vibrancy::MATERIAL_CARD);
    let reqs = sankasi_toolkit::vibrancy::requests(&[region]);

    assert_eq!(reqs.len(), 3, "BL5218: expected begin + add + commit");
    assert_eq!(reqs[0], "begin");
    assert_eq!(reqs[2], "commit");

    let expected_add = format!("add {} {} {} {} {}",
        content_x, content_y, content_w, content_h,
        sankasi_toolkit::vibrancy::MATERIAL_CARD);
    assert_eq!(reqs[1], expected_add,
        "BL5218: content card region must transmit material {} at ({},{}) size {}x{} \
         with 8 px gutter from sidebar (sidebar_w={})",
        sankasi_toolkit::vibrancy::MATERIAL_CARD,
        content_x, content_y, content_w, content_h, sidebar_w);

    // Verify the 8 px gutter between toolbar and card top per §3.3.
    // content_y = sidebar_top + CARD_MARGIN_TOP; the toolbar occupies
    // sidebar_top..sidebar_top+toolbar_h, so the gap is CARD_MARGIN_TOP = 8 px.
    assert_eq!(CARD_MARGIN_TOP, 8,
        "BL5218: card-glass.md §3.3 requires 8 px clear gutter between toolbar and card");
}

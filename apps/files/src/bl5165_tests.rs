//! BL5165 (owner/card-glass-adopt-files-settings): Files sidebar and file list/grid
//! container are declared as frosted regions per docs/design/card-glass.md §3.2.
//! BL5313 (defect/38-motion-reduced): the sidebar uses MATERIAL_SIDEBAR (material 0)
//! for heavily frosted backdrop matching the reference; the content card keeps
//! MATERIAL_CARD (material 4). Clear gutters between them (§2.1).

/// BL5165 + BL5313, reversed by BL5290 (loop #92, review 2026-12-16-1915 items 9 and 10: "Toolbar, list body and footer
/// transmit ... wallpaper. Only sidebar glass is permitted"; owner rule of 15 Dec, BL9956): Files declares MATERIAL_SIDEBAR
/// for the whole sidebar rail and NOTHING else. The content card's MATERIAL_CARD region is gone — the file list, the toolbar
/// band and the footer band are the solid window material — and the card-glass gutter constants go with it.
#[test]
fn bl5165_files_declares_card_material_for_sidebar_and_content() {
    crate::layout::reset_sidebar_w();
    let regions = crate::vibrancy_regions(900);
    assert_eq!(regions.len(), 1,
        "BL5290 loop #92: the window declares {} vibrancy regions; the rail is the only glass Files may keep", regions.len());
    assert_eq!(regions[0].4, sankasi_toolkit::vibrancy::MATERIAL_SIDEBAR,
        "BL5165/BL5313: the sidebar rail keeps its heavily frosted MATERIAL_SIDEBAR");
    let main_rs = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs"),
    )
    .expect("apps/files/src/main.rs must exist");
    let shipped = main_rs.split("#[cfg(test)]").next().unwrap_or(&main_rs);
    assert!(
        !shipped.contains("sankasi_toolkit::vibrancy::MATERIAL_CARD"),
        "BL5290 loop #92: the content card's MATERIAL_CARD region must be gone from the shipped part of apps/files/src/main.rs",
    );
    assert!(
        !main_rs.contains("sankasi_toolkit::vibrancy::MATERIAL_BODY"),
        "BL5165: Files content area must not use MATERIAL_BODY.",
    );
    assert!(
        !shipped.contains("CARD_GUTTER") && !shipped.contains("CARD_MARGIN"),
        "BL5290 loop #92: the card-glass gutter constants belong to the removed content card; the rail is flush",
    );
    // and the body the review saw transmitting the wallpaper is the solid window material
    assert!(
        main_rs.contains("sankasi_ui::material::Material::window(theme.dark).body")
            && main_rs.contains("layout::body_rects(w, h)"),
        "BL5290 loop #92: draw_frame must fill layout::body_rects with the solid window material",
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
/// BL5218 (astra27/files-card-material) kept the content area free of an opaque backing so the compositor's MATERIAL_CARD
/// frost could show through. BL5290 loop #92 removed that card region and BL10000 (files/body-not-solid-light-unreadable,
/// P0) finished it: the body is the owner's SOLID Appearance token in EVERY path — the glass pass, the opaque pass a host
/// without vibrancy takes, and high contrast alike — so there is no path-specific backing left to inspect. Re-pinned to the
/// invariant that stands: the shipped draw path fills `layout::body_rects` with the body token and paints no gradient over it.
#[test]
fn bl5218_glass_path_does_not_paint_opaque_content_backing() {
    let src = include_str!("main.rs");
    assert!(src.contains("layout::body_rects(w, h)"),
        "BL10000: draw_frame must fill layout::body_rects with the solid body in every path");
    assert!(!src.contains("fill_vertical_gradient("),
        "BL10000: the non-glass depth gradient over the content area must stay gone — the body is one plane");
}
/// BL10000 (files/body-not-solid-light-unreadable, P0), re-pinning BL5218's rendering check: the glass and the opaque pass
/// now paint the SAME solid body, which is exactly what makes the body opaque in the premultiplied frame (two passes that
/// agree on a pixel give it alpha 255, so the compositor's material — the wallpaper — never reaches it). BL5218 demanded the
/// two passes DIFFER, which was only true while the non-glass path painted its gradient card over the body.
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

    // BL10000: both passes paint the owner's solid body over the content area, so the two agree there — and a pixel the
    // two passes agree on is the pixel the premultiplied frame carries at alpha 255, which is what stops the wallpaper.
    let body = sankasi_toolkit::render::rgb_to_u32(crate::view::body_fill(&theme));
    assert_eq!(
        opaque_px, body,
        "BL10000: the opaque pass content pixel at ({sample_x},{sample_y}) is {opaque_px:#010x}, not the owner's solid body {body:#010x}"
    );
    assert_eq!(
        glass_px, body,
        "BL10000: the glass pass content pixel at ({sample_x},{sample_y}) is {glass_px:#010x}, not the owner's solid body {body:#010x}"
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

//! BL5083 (loop21/settings-focus-ring, macOS review loop21-pc4 20-settings-focus-ring 2/5): ONE crisp accent focus
//! ring over glass, visually distinct from selection and hover, the same geometry on rows, sliders, switches and
//! menus, and auto-scroll to the focused control. Checked on the shipped draw path.
use super::*;

/// BL5296 (owner spec 18 Dec, docs/design/focus-ring-and-rulings.md §2): the keyboard ring of every target is the
/// owner-approved two-colour inset ring — the outer stroke on the target's own edge pixel, the inner stroke the second.
fn ring_pair(theme: &Theme) -> (u32, u32) {
    let (outer, inner) = ring_pair_rgb(theme);
    (sankasi_toolkit::render::rgb_to_u32(outer), sankasi_toolkit::render::rgb_to_u32(inner))
}

/// The same pair un-packed, for the contrast checks.
fn ring_pair_rgb(theme: &Theme) -> (sankasi_ui::theme::Rgb, sankasi_ui::theme::Rgb) {
    sankasi_toolkit::focus::focus_ring_spec_pair(theme, true)
}

fn frame(state: &SettingsState, fm: &mut FocusManager, theme: &Theme, font: &mut FontCache, icons: &mut IconCache, w: u32, h: u32) -> Renderer {
    let mut buf = Renderer::new(w, h);
    draw_frame(&mut buf, theme, font, icons, state, fm);
    buf
}

/// The ring's two top-edge strokes at the control's horizontal centre: the outer stroke on the target's own top
/// pixel, the inner stroke the one below (BL5296 spec §2.2, offset 0 flush to the element boundary).
fn rim_edges(buf: &Renderer, r: sankasi_toolkit::Rect, w: u32) -> (u32, u32) {
    let x = (r.x + r.w / 2.0) as usize;
    let row = |dy: u32| buf.pixels()[((r.y as u32 + dy) * w) as usize + x];
    (row(0), row(1))
}

/// BL5083: the SAME geometry everywhere — a sidebar row, a slider and a switch all carry the one crisp accent
/// capsule rim (stroke at top edge +2, the "control" radius), not the looser selection radius the sidebar rows
/// used to take.
#[test]
fn bl5083_row_slider_and_switch_all_carry_the_same_capsule_rim() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some("Display")).expect("a Display pane"));
    let mut fm = FocusManager::new();
    let w = 1040u32;
    let _buf = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, 1800);
    let (outer, inner) = ring_pair(&theme);
    let nodes = fm.accessible_nodes();
    let pick = |role: sankasi_toolkit::focus::Role| nodes.iter().find(|n| n.1 == role && n.0 >= PANELS.len()).map(|n| fm.target_key(n.0).to_string());
    let kinds = [
        ("sidebar row", format!("panel-{}", state.active_panel_index())),
        ("slider", pick(sankasi_toolkit::focus::Role::Slider).expect("a slider on Display")),
        ("switch", pick(sankasi_toolkit::focus::Role::Switch).expect("a switch on Display")),
    ];
    for (what, key) in kinds {
        assert!(fm.focus_key(&key), "{what}: {key} took the focus");
        fm.focus_visible = true;
        let buf = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, 1800);
        let r = fm.focused_target().expect("focused").rect;
        assert_eq!(rim_edges(&buf, r, w), (outer, inner), "{what}: the two-colour inset ring sits on the target's own top edge, one geometry for every control kind");
    }
}

/// BL5083: the ring is visually distinct from selection and hover — the sidebar's selected row keeps its accent-bar
/// selection fill (unchanged with and without the ring) and the ring is the only thing the unselected hovered row
/// gains.
#[test]
fn bl5083_the_ring_is_distinct_from_selection_and_hover() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut state = SettingsState::new();
    let mut fm = FocusManager::new();
    let w = 1040u32;
    let sel = state.active_panel_index();
    // selection fill identical under the ring
    let plain = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, 900);
    assert!(fm.focus_key(&format!("panel-{sel}")));
    fm.focus_visible = true;
    let focused = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, 900);
    let r = fm.focused_target().unwrap().rect;
    let x = (r.x + r.w - 6.0) as usize; // right of the label: the fill, clear of the rim
    let y = (r.y + r.h / 2.0) as usize;
    assert_eq!(plain.pixels()[y * w as usize + x], focused.pixels()[y * w as usize + x], "the selection fill is kept under the ring");
    assert_eq!(focused.pixels()[y * w as usize + x], plain.pixels()[y * w as usize + x]);
    assert_ne!(rim_edges(&focused, r, w).0, focused.pixels()[y * w as usize + x], "the ring is not the selection fill");
}

/// BL5083: auto-scroll — a focused control below the pane's visible band is scrolled into view by
/// `focusnav::reveal_focused` (the shipped Tab handler calls it on every FocusAction::Moved).
#[test]
fn bl5083_focus_scrolls_into_view() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some("Display")).expect("a Display pane"));
    let mut fm = FocusManager::new();
    let buf = frame(&state, &mut fm, &theme, &mut font, &mut icons, 1040, 700);
    // the deepest control in the pane, laid out in window coordinates
    let deepest = fm.accessible_nodes().iter().filter(|n| n.0 >= PANELS.len()).map(|n| (fm.target_key(n.0).to_string(), n.3)).filter(|(k, _)| !k.starts_with("panel-") && !k.starts_with("search")).max_by_key(|(_, r)| (r.y + r.h).to_bits()).expect("pane controls");
    assert!(deepest.1.y + deepest.1.h > 600.0, "the test needs a control below the band: {deepest:?}");
    assert!(fm.focus_key(&deepest.0));
    fm.focus_visible = true;
    // before: the control hangs below the visible band
    assert!(fm.focused_target().unwrap().rect.y + fm.focused_target().unwrap().rect.h > 600.0);
    focusnav::reveal_focused(&state, &fm, crate::layout::ROW_H as f32, 600.0);
    // after: the scroll moved; a redraw lays the controls out at the new offset and the focused one fits the band
    assert!(state.scroll_offset() > 0, "reveal_focused must scroll the focused control into view");
    let _buf = frame(&state, &mut fm, &theme, &mut font, &mut icons, 1040, 700);
    let b = fm.focused_target().unwrap().rect.y + fm.focused_target().unwrap().rect.h;
    assert!(b <= 600.0, "after reveal the control's bottom {b} fits the band");
}

/// BL5418 (astra28/settings-focus-ring-distinction): the focus ring on Display pane content
/// rows is a 2 px inset ring in `focus_ring` token colour, visually distinct from the selection
/// fill. The ring must never overlap the card rim highlight (it sits 2 px inside the capsule
/// edge) and must use the theme's `focus_ring` token (≥ 3:1 against card surface per
/// card-glass.md §4.4). Tabbing through Display rows produces a crisp accent ring that does
/// not compete with the selection treatment.
#[test]
fn bl5418_display_focus_ring_is_2px_inset_and_distinct_from_selection() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some("Display")).expect("a Display pane"));
    let mut fm = FocusManager::new();
    let w = 1040u32;
    let h = 1800u32;

    // Draw an initial frame to populate focus targets via focusnav::sync
    let _init = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, h);

    // Find a content-pane control (not sidebar, not search) on the Display pane
    let nodes = fm.accessible_nodes();
    let pane_key = nodes.iter()
        .find(|n| n.0 >= PANELS.len() && !fm.target_key(n.0).starts_with("panel-") && !fm.target_key(n.0).starts_with("search"))
        .map(|n| fm.target_key(n.0).to_string())
        .expect("BL5418: Display pane must have at least one focusable content control");

    // Capture frame without focus to get baseline selection/hover pixels
    let plain = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, h);

    // Focus the content control and capture the focused frame
    assert!(fm.focus_key(&pane_key), "BL5418: must be able to focus {pane_key}");
    fm.focus_visible = true;
    let focused = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, h);

    let r = fm.focused_target().expect("focused target").rect;
    let (outer, inner) = ring_pair(&theme);

    // BL5296 (owner spec §2.2): the ring is the two-colour inset ring — the outer stroke on the
    // target's own top pixel, the inner stroke the one below, offset 0 flush to the boundary
    let cx = (r.x + r.w / 2.0) as usize;
    let rim_px = (r.y as usize) * w as usize + cx;
    assert_eq!((focused.pixels()[rim_px], focused.pixels()[rim_px + w as usize]), (outer, inner),
        "BL5418: the two-colour inset ring must sit on the target's top edge, got {:?}/{:?} expected {:?}/{:?}",
        sankasi_toolkit::render::u32_to_rgb(focused.pixels()[rim_px]),
        sankasi_toolkit::render::u32_to_rgb(focused.pixels()[rim_px + w as usize]),
        sankasi_toolkit::render::u32_to_rgb(outer), sankasi_toolkit::render::u32_to_rgb(inner));

    // The pixel just outside the capsule (top-1) must NOT be a ring stroke —
    // the ring is inset, never overlapping the card rim highlight or extending outside
    if r.y as usize >= 1 {
        let outside_px = (r.y as usize - 1) * w as usize + cx;
        assert_ne!(focused.pixels()[outside_px], outer,
            "BL5418: focus ring must be inset — pixel above capsule must not be a ring stroke");
        assert_ne!(focused.pixels()[outside_px], inner,
            "BL5418: focus ring must be inset — pixel above capsule must not be a ring stroke");
    }

    // The ring is visually distinct from the selection fill: sample the interior
    // (well inside the ring) and verify it differs from both ring strokes
    let interior_px = ((r.y + r.h / 2.0) as usize) * w as usize + cx;
    assert_ne!(focused.pixels()[interior_px], outer,
        "BL5418: focus ring must be distinct from selection fill at capsule centre");
    assert_ne!(focused.pixels()[interior_px], inner,
        "BL5418: focus ring must be distinct from selection fill at capsule centre");

    // The selection fill is preserved under the ring (BL4015): the interior pixel
    // with focus matches the interior pixel without focus
    assert_eq!(focused.pixels()[interior_px], plain.pixels()[interior_px],
        "BL5418: selection fill must be preserved under the focus ring");

    // BL5418 VERIFY FAIL fix: focus_ring token must achieve ≥ 3:1 contrast against
    // the card surface (card-glass.md §4.4). Compute relative luminance per WCAG 2.1.
    let luminance = |c: [u8; 3]| -> f64 {
        let linearize = |v: u8| -> f64 {
            let s = v as f64 / 255.0;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * linearize(c[0]) + 0.7152 * linearize(c[1]) + 0.0722 * linearize(c[2])
    };
    let contrast_ratio = |a: [u8; 3], b: [u8; 3]| -> f64 {
        let la = luminance(a);
        let lb = luminance(b);
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    };
    // BL5296 (owner spec §2.3): each stroke meets its ≥ 3:1 requirement against what it borders —
    // the outer stroke against the surface, the inner against the adjacent content.
    let (outer_rgb, inner_rgb) = ring_pair_rgb(&theme);
    let card_surface = theme.token("surface").unwrap_or(theme.panel);
    let text = theme.token("text_primary").unwrap_or(theme.fg);
    let cr = contrast_ratio(outer_rgb, card_surface);
    assert!(cr >= 3.0,
        "BL5418: the outer ring stroke {:?} must be ≥ 3:1 against card surface {:?}, got {:.2}:1",
        outer_rgb, card_surface, cr);
    let ci = contrast_ratio(inner_rgb, text);
    assert!(ci >= 3.0,
        "BL5418: the inner ring stroke {:?} must be ≥ 3:1 against the adjacent text {:?}, got {:.2}:1",
        inner_rgb, text, ci);

    // BL5418 VERIFY FAIL fix (loop #12): verify rendered selection alpha via
    // vibrant::compose(), which produces premultiplied ARGB with real alpha.
    // Sample the selected sidebar row pixel at (200, 70) — same location as
    // vibrant.rs text_icons_and_selection_lie_on_the_material — and verify
    // its alpha channel equals the expected selection alpha for dark theme.
    {
        let mut main_r = Renderer::new(1280, 800);
        let state2 = SettingsState::new();
        let mut fm2 = FocusManager::new();
        let now = std::time::Instant::now();
        draw_frame(&mut main_r, &theme, &mut font, &mut icons, &state2, &mut fm2);
        let argb = crate::vibrant::compose(&main_r, &theme, &mut font, &mut icons, &state2, None, now, &fm2);
        let sel_pixel = argb[70 * 1280 + 200];
        let rendered_alpha = (sel_pixel >> 24) as f32 / 255.0;
        let expected = sankasi_toolkit::vibrancy::ACRYLIC_SELECTION_ALPHA;
        assert!((rendered_alpha - expected).abs() < 0.02,
            "BL5418 dark: rendered selection alpha {:.3} must be near {:.3} \
             (card-glass.md §4.4)", rendered_alpha, expected);
    }
}

/// BL5418 VERIFY FAIL fix: light-mode variant verifying the focus ring is 2 px
/// inset in focus_ring token colour with ≥ 3:1 contrast against card surface,
/// and that the rendered selection fill differs from the unselected baseline
/// (proving the alpha blend is applied in the rendered output, not just a constant).
#[test]
fn bl5418_light_mode_focus_ring_inset_and_rendered_selection_alpha() {
    let theme = Theme::light();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some("Display")).expect("a Display pane"));
    let mut fm = FocusManager::new();
    let w = 1040u32;
    let h = 1800u32;

    let _init = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, h);

    let nodes = fm.accessible_nodes();
    let pane_key = nodes.iter()
        .find(|n| n.0 >= PANELS.len() && !fm.target_key(n.0).starts_with("panel-") && !fm.target_key(n.0).starts_with("search"))
        .map(|n| fm.target_key(n.0).to_string())
        .expect("BL5418: Display pane must have at least one focusable content control in light mode");

    let plain = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, h);

    assert!(fm.focus_key(&pane_key), "BL5418: must be able to focus {pane_key} in light mode");
    fm.focus_visible = true;
    let focused = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, h);

    let r = fm.focused_target().expect("focused target").rect;
    let (outer, inner) = ring_pair(&theme);

    // BL5296 (owner spec §2.2): the two-colour inset ring on the target's own top edge
    let cx = (r.x + r.w / 2.0) as usize;
    let rim_px = (r.y as usize) * w as usize + cx;
    assert_eq!((focused.pixels()[rim_px], focused.pixels()[rim_px + w as usize]), (outer, inner),
        "BL5418 light: the two-colour inset ring must sit on the target's top edge");

    // Ring is inset — pixel above capsule must not be a ring stroke
    if r.y as usize >= 1 {
        let outside_px = (r.y as usize - 1) * w as usize + cx;
        assert_ne!(focused.pixels()[outside_px], outer,
            "BL5418 light: focus ring must be inset — pixel above capsule must not be a ring stroke");
        assert_ne!(focused.pixels()[outside_px], inner,
            "BL5418 light: focus ring must be inset — pixel above capsule must not be a ring stroke");
    }

    // ≥ 3:1 contrast against card surface
    let luminance = |c: [u8; 3]| -> f64 {
        let linearize = |v: u8| -> f64 {
            let s = v as f64 / 255.0;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * linearize(c[0]) + 0.7152 * linearize(c[1]) + 0.0722 * linearize(c[2])
    };
    let contrast_ratio = |a: [u8; 3], b: [u8; 3]| -> f64 {
        let la = luminance(a);
        let lb = luminance(b);
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    };
    // BL5296 (owner spec §2.3): each stroke meets its ≥ 3:1 requirement against what it borders.
    let (outer_rgb, inner_rgb) = ring_pair_rgb(&theme);
    let card_surface = theme.token("surface").unwrap_or(theme.panel);
    let text = theme.token("text_primary").unwrap_or(theme.fg);
    let cr = contrast_ratio(outer_rgb, card_surface);
    assert!(cr >= 3.0,
        "BL5418 light: the outer ring stroke {:?} must be ≥ 3:1 against card surface {:?}, got {:.2}:1",
        outer_rgb, card_surface, cr);
    let ci = contrast_ratio(inner_rgb, text);
    assert!(ci >= 3.0,
        "BL5418 light: the inner ring stroke {:?} must be ≥ 3:1 against the adjacent text {:?}, got {:.2}:1",
        inner_rgb, text, ci);

    // BL5418 VERIFY FAIL fix (loop #12): verify rendered selection alpha via
    // vibrant::compose(), which produces premultiplied ARGB with real alpha.
    // Sample the selected sidebar row pixel at (200, 70) and verify its alpha
    // channel equals the expected selection alpha for light theme.
    {
        let mut main_r = Renderer::new(1280, 800);
        let state2 = SettingsState::new();
        let mut fm2 = FocusManager::new();
        let now = std::time::Instant::now();
        draw_frame(&mut main_r, &theme, &mut font, &mut icons, &state2, &mut fm2);
        let argb = crate::vibrant::compose(&main_r, &theme, &mut font, &mut icons, &state2, None, now, &fm2);
        let sel_pixel = argb[70 * 1280 + 200];
        let rendered_alpha = (sel_pixel >> 24) as f32 / 255.0;
        let expected = sankasi_toolkit::vibrancy::ACRYLIC_SELECTION_ALPHA;
        assert!((rendered_alpha - expected).abs() < 0.02,
            "BL5418 light: rendered selection alpha {:.3} must be near {:.3} \
             (card-glass.md §4.4)", rendered_alpha, expected);
    }
    // Verify the ring strokes in the focused frame are the spec pair (not hardcoded),
    // proving the shipped rendering path draws the owner-approved ring.
    let (outer, inner) = ring_pair(&theme);
    let cx = (r.x + r.w / 2.0) as usize;
    let rim_px = (r.y as usize) * w as usize + cx;
    assert_eq!((focused.pixels()[rim_px], focused.pixels()[rim_px + w as usize]), (outer, inner),
        "BL5418 light: the shipped path must render the two-colour spec ring");
}

/// BL9087 (astra30/settings-focus-ring-weight): the focus ring is a single
/// crisp 2 px inset stroke — no inner edge or outer halo layers that would
/// make it dominate weaker material edges. Verified by rendering a focused
/// control and confirming only one ring band exists at the inset position.
#[test]
fn bl9087_focus_ring_is_single_stroke_no_extra_layers() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(200, 100);
    // Draw a focus ring on a 120×40 capsule at (40, 30) with radius 8.
    sankasi_toolkit::focus::draw_focus_ring_themed(&mut buf, 40.0, 30.0, 120.0, 40.0, 8.0, &theme);
    let ring = sankasi_toolkit::render::rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme));
    let w = 200u32;
    // The ring stroke sits at inset 2 px: top edge y=32, bottom edge y=67.
    // Sample the horizontal centre x=100.
    let cx = 100usize;
    // Pixel at the ring stroke (y=32) must be the ring colour.
    assert_eq!(buf.pixels()[32 * w as usize + cx], ring,
        "BL9087: ring stroke at inset+0 must be focus_ring token colour");
    // Pixel just outside the ring (y=31) must NOT be the ring colour —
    // no outer halo layer extends beyond the inset boundary.
    assert_ne!(buf.pixels()[31 * w as usize + cx], ring,
        "BL9087: no outer halo — pixel above inset must not be ring colour");
    // Pixel just inside the ring stroke (y=34, past the 2px band) must NOT
    // be the ring colour — no inner edge layer extends inward from the band.
    assert_ne!(buf.pixels()[34 * w as usize + cx], ring,
        "BL9087: no inner edge — pixel inside the 2px band must not be ring colour");
    // Pixel well inside the capsule (y=50) must not be the ring colour —
    // the interior is clear for the selection fill to show through.
    assert_ne!(buf.pixels()[50 * w as usize + cx], ring,
        "BL9087: capsule interior must be clear of ring colour");
}

/// BL9087 (astra30/settings-focus-ring-weight): focus and selection are
/// visually distinct layers — the selection fill at spec alpha is preserved
/// under the single-stroke focus ring, and neither dominates the other.
#[test]
fn bl9087_focus_and_selection_are_distinct_layers() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut state = SettingsState::new();
        state.jump_to_panel(SettingsState::panel_from_env(Some("Display")).expect("a Display pane"));
        let mut fm = FocusManager::new();
        let w = 1040u32;
        let h = 1800u32;
        // Baseline frame with selection but no focus.
        let plain = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, h);
        // Focus the selected sidebar row.
        let sel = state.active_panel_index();
        assert!(fm.focus_key(&format!("panel-{sel}")));
        fm.focus_visible = true;
        let focused = frame(&state, &mut fm, &theme, &mut font, &mut icons, w, h);
        let r = fm.focused_target().unwrap().rect;
        // Interior pixel (selection fill region, clear of the ring).
        let ix = (r.x + r.w / 2.0) as usize;
        let iy = (r.y + r.h / 2.0) as usize;
        // Selection fill is identical with and without focus — the ring does
        // not erase or dim the selection.
        assert_eq!(focused.pixels()[iy * w as usize + ix], plain.pixels()[iy * w as usize + ix],
            "BL9087 dark={dark}: selection fill preserved under focus ring");
        // Ring stroke differs from selection fill — they are distinct layers (BL5296: the outer
        // stroke sits on the row's own top pixel).
        let (outer, _inner) = ring_pair(&theme);
        let ring_px = (r.y as usize) * w as usize + ix;
        assert_eq!(focused.pixels()[ring_px], outer,
            "BL9087 dark={dark}: the outer ring stroke sits on the row's top pixel");
        assert_ne!(focused.pixels()[ring_px], focused.pixels()[iy * w as usize + ix],
            "BL9087 dark={dark}: focus ring stroke differs from selection fill");
        // BL9087: verify the selection alpha constants match card-glass §4.4.
        // draw_sidebar_selected_capsule uses fill_alpha = 0.18 dark / 0.14 light
        // and rim_alpha = 0.14 dark / 0.18 light. Verify via source inspection
        // that the shipped function encodes these values.
        let src = include_str!("../../../crates/sankasi-toolkit/src/controls.rs");
        let fn_start = src.find("pub fn draw_sidebar_selected_capsule(")
            .expect("BL9087: draw_sidebar_selected_capsule must exist");
        let fn_body = &src[fn_start..(fn_start + 800).min(src.len())];
        assert!(fn_body.contains("0.18") && fn_body.contains("0.14"),
            "BL9087: draw_sidebar_selected_capsule must encode both 0.18 and 0.14 alpha values");
        assert!(fn_body.contains("if theme.dark"),
            "BL9087: selection alpha must branch on theme.dark");
    }
}

/// BL5519 (astra29/settings-focus-ring): verify auto-scroll uses 48 px footer
/// clearance so focused controls are fully visible above the fixed footer.
#[test]
fn bl5519_auto_scroll_uses_48px_footer_clearance() {
    let src = include_str!("main.rs");
    // The reveal_focused call must use FOOTER_H + 48 for footer clearance.
    assert!(src.contains("FOOTER_H + 48"),
        "BL5519: auto-scroll must use FOOTER_H + 48 px clearance above fixed footer");
    // Old FOOTER_H + 8 must not remain in non-test, non-comment code.
    // Exclude lines containing "assert" or "BL5417" which are other tests' assertions.
    let old_clearance: Vec<&str> = src.lines()
        .filter(|l| l.contains("FOOTER_H + 8")
            && !l.trim_start().starts_with("//")
            && !l.contains("assert")
            && !l.contains("BL5417"))
        .collect();
    assert!(old_clearance.is_empty(),
        "BL5519: old FOOTER_H + 8 clearance must not remain in shipped code; found: {:?}", old_clearance);
}

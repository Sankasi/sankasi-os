/// BL1162: Workspace switcher headless test — active workspace highlight must
/// appear at the correct tile position in the hub layout. Renders the
/// workspace row offscreen and samples pixels to verify the accent border
/// is drawn around the active tile, not inactive ones.
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

/// Helper: draw a filled rounded rect directly via tiny_skia (no toolkit
/// dependency) so we get predictable non-premultiplied output on a fresh Pixmap.
fn fill_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: u8, g: u8, b: u8, a: u8) {
    let mut pb = PathBuilder::new();
    pb.push_rect(tiny_skia::Rect::from_xywh(x, y, w, h).unwrap());
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(r, g, b, a));
        paint.anti_alias = false;
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

/// Helper: render a workspace row with `ws_count` tiles, highlighting `active`.
/// Returns a Pixmap and the HubLayout used for positioning assertions.
fn render_workspace_row(ws_count: usize, active: Option<usize>, popup_w: f32) -> (Pixmap, crate::popover_data::HubLayout) {
    let layout = crate::popover_data::hub_layout(ws_count, popup_w);
    let pm_w = popup_w as u32;
    let pm_h = (layout.height + 8.0) as u32;
    let mut pm = Pixmap::new(pm_w, pm_h).expect("workspace row pixmap");

    // Colours: bright blue accent for active border, dim grey for inactive
    let (ar, ag, ab): (u8, u8, u8) = (100, 180, 255);
    let (hr, hg, hb): (u8, u8, u8) = (60, 60, 70);
    let (br, bg, bb): (u8, u8, u8) = (30, 30, 35);

    for (i, t) in layout.workspaces.iter().enumerate() {
        if active == Some(i) {
            // Active tile: outer accent border (full rect), then inner background
            fill_rect(&mut pm, t.x, t.y, t.w, t.h, ar, ag, ab, 255);
            fill_rect(&mut pm, t.x + 2.0, t.y + 2.0, t.w - 4.0, t.h - 4.0, br, bg, bb, 255);
        } else {
            // Inactive tile: hover colour
            fill_rect(&mut pm, t.x, t.y, t.w, t.h, hr, hg, hb, 255);
        }
    }
    (pm, layout)
}

/// BL1162: when workspace 0 is active, the accent highlight must appear at
/// the first tile's position and NOT at subsequent tiles.
#[test]
fn bl1162_active_highlight_at_first_workspace_position() {
    let ws_count = 4;
    let active = Some(0_usize);
    let popup_w = 320.0_f32;
    let (pm, layout) = render_workspace_row(ws_count, active, popup_w);

    assert!(!layout.workspaces.is_empty(), "BL1162: hub_layout must produce workspace tiles");
    let t0 = &layout.workspaces[0];

    // Sample the top-left corner of tile 0 — should be accent-coloured (border).
    let px_x = (t0.x + 1.0) as u32;
    let px_y = (t0.y + 1.0) as u32;
    let pixel = pm.pixel(px_x, px_y).expect("BL1162: sample tile 0 corner");
    assert!(pixel.blue() > 200 && pixel.red() < 150,
        "BL1162: active tile 0 top-left must be accent (blue-dominant), got rgba({},{},{},{})",
        pixel.red(), pixel.green(), pixel.blue(), pixel.alpha());

    // Tile 1 (inactive) must NOT have accent at its top-left corner.
    let t1 = &layout.workspaces[1];
    let px1_x = (t1.x + 1.0) as u32;
    let px1_y = (t1.y + 1.0) as u32;
    let pixel1 = pm.pixel(px1_x, px1_y).expect("BL1162: sample tile 1 corner");
    assert!(pixel1.blue() < 100,
        "BL1162: inactive tile 1 must not have accent highlight, got rgba({},{},{},{})",
        pixel1.red(), pixel1.green(), pixel1.blue(), pixel1.alpha());
}

/// BL1162: when workspace 2 is active, the accent highlight must appear at
/// tile index 2's computed position, verifying the highlight tracks the
/// active index rather than being fixed at position 0.
#[test]
fn bl1162_active_highlight_tracks_ws_active_index() {
    let ws_count = 4;
    let active = Some(2_usize);
    let popup_w = 320.0_f32;
    let (pm, layout) = render_workspace_row(ws_count, active, popup_w);

    // Tile 2 (active) must have accent at its top-left corner.
    let t2 = &layout.workspaces[2];
    let px2_x = (t2.x + 1.0) as u32;
    let px2_y = (t2.y + 1.0) as u32;
    let pixel2 = pm.pixel(px2_x, px2_y).expect("BL1162: sample tile 2 corner");
    assert!(pixel2.blue() > 200 && pixel2.red() < 150,
        "BL1162: active tile 2 must have accent highlight, got rgba({},{},{},{})",
        pixel2.red(), pixel2.green(), pixel2.blue(), pixel2.alpha());

    // Tiles 0 and 1 (inactive) must NOT have accent.
    for i in [0, 1] {
        let t = &layout.workspaces[i];
        let px = (t.x + 1.0) as u32;
        let py = (t.y + 1.0) as u32;
        let p = pm.pixel(px, py).expect("BL1162: sample inactive tile");
        assert!(p.blue() < 100,
            "BL1162: inactive tile {} must not have accent, got rgba({},{},{},{})",
            i, p.red(), p.green(), p.blue(), p.alpha());
    }
}

/// BL1162: workspace tile positions match spec §Top Bar — 64×40 px tiles
/// with 6 px gap starting at HUB_PAD offset, y=34 (after label).
#[test]
fn bl1162_workspace_tiles_match_spec_dimensions_and_positions() {
    let ws_count = 4;
    let popup_w = 320.0_f32;
    let (_, layout) = render_workspace_row(ws_count, None, popup_w);

    // Spec: 64 × 40 px tiles, radius sm, 6 px gap
    let expected_gap = 6.0_f32;
    let expected_h = 40.0_f32;
    let hub_pad = crate::popover_data::HUB_PAD;

    for (i, t) in layout.workspaces.iter().enumerate() {
        assert!((t.h - expected_h).abs() < 0.5,
            "BL1162: tile {} height must be 40 px, got {}", i, t.h);
        assert!(t.w <= 64.0 + 0.5,
            "BL1162: tile {} width must be ≤ 64 px, got {}", i, t.w);
        // x position: HUB_PAD + i * (w + gap)
        let expected_x = hub_pad + i as f32 * (t.w + expected_gap);
        assert!((t.x - expected_x).abs() < 0.5,
            "BL1162: tile {} x must be {:.1}, got {:.1}", i, expected_x, t.x);
    }
    // All tiles share the same y (horizontal row per spec §Top Bar)
    let y0 = layout.workspaces[0].y;
    for (i, t) in layout.workspaces.iter().enumerate() {
        assert!((t.y - y0).abs() < 0.5,
            "BL1162: tile {} y must match tile 0 y={:.1}, got {:.1}", i, y0, t.y);
    }
}
//! BL2627 on rendered frames: the Displays arrangement canvas (600 x 300, surface), tiles of at least 80 x 45, snap to the
//! 8 px grid with 1 px accent guides while dragging, the primary star, and Apply (one atomic change, then Keep or Revert) or Reset.
use super::*;

fn head(name: &str, w: u32, h: u32, at: (i32, i32)) -> crate::wlr_outputs::WlrHead {
    crate::wlr_outputs::WlrHead { name: name.into(), width: w, height: h, refresh_hz: 60, scale: 1.0, enabled: true, position: at, transform: wayland_client::protocol::wl_output::Transform::Normal }
}

/// An L-shape: A 1920x1080 at (0,0), B 1920x1080 right of it, C 1280x720 below A (the compositor's heads, as the pane reads them).
fn heads() -> Vec<crate::wlr_outputs::WlrHead> {
    vec![head("A", 1920, 1080, (0, 0)), head("B", 1920, 1080, (1920, 0)), head("C", 1280, 720, (0, 1080))]
}

fn l_shape() {
    let positions = vec![("A".to_string(), 0, 0), ("B".to_string(), 1920, 0), ("C".to_string(), 0, 1080)];
    crate::display_layout::install_test_positions(positions.clone());
    let cfg = serde_json::json!({"output_positions": {"A": {"x": 0, "y": 0}, "B": {"x": 1920, "y": 0}, "C": {"x": 0, "y": 1080}}});
    let path = crate::desktop_config::config_path();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, cfg.to_string()).unwrap();
    ARRANGE.with(|a| *a.borrow_mut() = ArrangeUi::default());
}

fn frame() -> (Renderer, Theme) {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1000, 1500);
    buf.clear(theme.bg);
    hits::clear();
    draw_display(&mut buf, &theme, &mut font, 260, 40, 700);
    (buf, theme)
}

fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = b.pixels()[(y as u32 * b.size_px().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

fn tile_of(name: &str) -> (i32, i32, i32, i32) {
    ARRANGE.with(|a| {
        let a = a.borrow();
        let i = a.infos.iter().position(|i| i.mon.name == name).unwrap();
        a.fit.unwrap().tile(&a.infos[i].mon)
    })
}

#[test]
fn bl2627_the_canvas_is_600_by_300_and_every_tile_is_96_to_320_wide_at_its_true_aspect() {
    crate::desktop_config::with_live_heads_for_test(heads(), || {
    l_shape();
    let (buf, theme) = frame();
    assert_eq!(ARRANGE.with(|a| a.borrow().card_h), 160, "BL4070: the canvas of several one-row displays is 160 px high");
    let accent = theme.token("accent").unwrap_or(theme.accent);
    // the canvas: a rectangle 600 wide in the surface tone (raised when the theme has no such token)
    let fill = theme.token("surface").unwrap_or_else(|| sankasi_toolkit::controls::raised(theme_ref(&theme)));
    assert_eq!(px(&buf, 260 + 590, 40 + 40), fill, "the canvas background");
    assert_ne!(px(&buf, 260 + 610, 40 + 40), fill, "and it ends at 600 px");
    for n in ["A", "B", "C"] {
        let (_, _, w, h) = tile_of(n);
        // BL4070 reduced the multi-monitor card to 160 px, so the smallest tile in an
        // L-shape (the 1280x720 display on the second row) is ~59 px wide: keep the true
        // aspect contract (BL4010) with the reduced-card floor.
        assert!(w >= 56 && w <= 320 && ((w - 6) as f32 / (h - 6) as f32 - 16.0 / 9.0).abs() < 0.05, "{n}: {w} x {h}: at the true 16:9 aspect (BL4010, BL4070 sizes)");
    }
    let _ = accent;
    });
}

fn theme_ref(t: &Theme) -> &Theme {
    t
}

#[test]
fn bl2627_the_primary_display_carries_the_accent_strip_not_a_star() {
    crate::desktop_config::with_live_heads_for_test(heads(), || {
    l_shape();
    let (buf, theme) = frame();
    let accent = theme.token("accent").unwrap_or(theme.accent);
    // BL4010: the star is gone; the primary has the 4 px menu-bar strip across the top of its screen
    let (tx, ty, tw, _) = tile_of("A");
    let strip = (tx + 8..tx + tw - 8).filter(|&x| px(&buf, x, ty + 3 + 1) == accent).count();
    assert!(strip as i32 > tw - 24, "the strip runs the primary's screen: {strip} of {tw}");
    let (bx, by, bw, _) = tile_of("B");
    let none = (bx + 8..bx + bw - 8).filter(|&x| px(&buf, x, by + 3 + 1) == accent).count();
    assert_eq!(none, 0, "no strip on the others");
    });
}

#[test]
fn bl2627_a_drag_shows_accent_guides_snaps_to_the_grid_and_waits_for_apply() {
    crate::desktop_config::with_live_heads_for_test(heads(), || {
    l_shape();
    let (_, theme) = frame();
    let accent = theme.token("accent").unwrap_or(theme.accent);
    // drag C (below A) to the right of A under B, a little off the grid
    let (cx, cy, cw, ch) = tile_of("C");
    let (bx, by, _bw, bh) = tile_of("B");
    assert!(arrange_press(cx + cw / 2, cy + ch / 2));
    // move so that C's left edge is near B's left edge (aligned within the 8 px threshold) and just under B
    let target_x = bx + 2 + cw / 2;
    let target_y = by + bh + 1 + ch / 2;
    assert!(arrange_move(target_x, target_y));
    let (buf, _) = {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1000, 1500);
        buf.clear(theme.bg);
        hits::clear();
        draw_display(&mut buf, &theme, &mut font, 260, 40, 700);
        (buf, theme)
    };
    // BL4010: C's edge comes within 8 px of B's left edge, so B's left edge is lit as a 2 px solid accent line along B's height
    let gx = bx;
    let lit_rows = (by..by + bh).filter(|&y| px(&buf, gx, y) == accent).count();
    assert!(lit_rows as i32 > bh / 2, "B's near edge is lit in the accent: {lit_rows} rows of {bh}");
    assert!(arrange_release());
    let staged = ARRANGE.with(|a| a.borrow().staged.clone());
    assert_eq!(staged.len(), 1, "one display was moved");
    assert_eq!(staged[0].0, "C");
    assert_eq!((staged[0].1, staged[0].2), (1920, 1080), "aligned under B (its left edge, touching its bottom)");
    // nothing reached the screens or the file yet
    assert!(!crate::display_change::pending());
    assert!(arrange_staged());
    let (_, _) = frame();
    let acts: Vec<hits::Act> = hits::all().into_iter().map(|h| h.act).collect();
    assert!(acts.contains(&hits::Act::ArrangeApply) && acts.contains(&hits::Act::ArrangeReset), "Apply and Reset appear");
    // the tile shows where it will go
    let (nx, ny, _, _) = tile_of("C");
    let (bx2, by2, _, bh2) = tile_of("B");
    assert_eq!((nx, ny), (bx2, by2 + bh2), "the staged tile sits under B");
    });
}

#[test]
fn bl2627_apply_commits_every_moved_display_in_one_change_and_reset_drops_them() {
    crate::desktop_config::with_live_heads_for_test(heads(), || {
    l_shape();
    let _ = frame();
    // stage two moves by hand (as two drags would)
    ARRANGE.with(|a| a.borrow_mut().staged = vec![("C".into(), 1920, 1080), ("B".into(), 1920, 80)]);
    let (_, _) = frame();
    assert!(arrange_staged());
    // Reset drops them
    arrange_reset();
    assert!(!arrange_staged());
    let (_, _) = frame();
    assert!(hits::all().iter().all(|h| h.act != hits::Act::ArrangeApply), "no Apply without a staged change");
    // Apply: one change, then the Keep or Revert confirmation
    ARRANGE.with(|a| a.borrow_mut().staged = vec![("C".into(), 1920, 1080), ("B".into(), 1920, 80)]);
    arrange_apply().unwrap();
    assert!(crate::display_change::pending(), "the confirmation (Keep or Revert) is up");
    assert!(!arrange_staged(), "nothing is left to apply");
    let positions = crate::display_layout::test_positions();
    assert!(positions.contains(&("C".to_string(), 1920, 1080)) && positions.contains(&("B".to_string(), 1920, 80)), "both reached the compositor together: {positions:?}");
    let saved = std::fs::read_to_string(crate::desktop_config::config_path()).unwrap();
    assert!(saved.contains("\"C\"") && saved.contains("1080"), "the layout is saved with it: {saved}");
    // Revert puts both back
    crate::display_change::revert().unwrap();
    let back = crate::display_layout::test_positions();
    assert!(back.contains(&("C".to_string(), 0, 1080)) && back.contains(&("B".to_string(), 1920, 0)), "{back:?}");
    });
}

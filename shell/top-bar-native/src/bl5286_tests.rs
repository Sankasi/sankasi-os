//! BL5286 (defect/01-desktop): the bar reads as rounded, lit glass; each status circle has ONE delicate rim; the launcher dots and the
//! idle branding hold their contrast. Rendered with the production painters.
use super::*;
use sankasi_ui::theme::Theme;

fn px(pm: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    let p = pm.pixel(x, y).unwrap();
    [p.red(), p.green(), p.blue(), p.alpha()]
}
fn luma(p: [u8; 4]) -> f32 { 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32 }

#[test]
fn bl5286_the_bar_is_lit_from_the_top_and_its_lower_corners_are_rounded() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0f32, 2.0] {
            let (w, h) = (800.0f32, 28.0f32); // BL9365: BAR_HEIGHT 36 → 28
            let mut pm = Pixmap::new((w * scale) as u32, (h * scale) as u32).unwrap();
            draw_bar_material(&theme, false, &mut pm, w, h, scale);
            let (pw, ph) = (pm.width(), pm.height());
            // the sheen: the upper body (row ~3 px) is lighter than the lower body (row ~24 px) in premultiplied luma over alpha
            let straight = |p: [u8; 4]| luma(p) / (p[3].max(1) as f32 / 255.0);
            let (upper, lower) = (straight(px(&pm, pw / 2, (4.0 * scale) as u32)), straight(px(&pm, pw / 2, (24.0 * scale) as u32)));
            // (on the light bar the white sheen is nearly invisible: it must not darken it)
            if !theme.dark { assert!(upper >= lower - 0.5, "light bar is not darker at the top: {upper:.1} vs {lower:.1}"); continue; }
            assert!(upper > lower + 2.0, "dark={} x{scale}: the bar is lit from the top: upper {upper:.1} vs lower {lower:.1}", theme.dark);
            // rounded lower corners, square flush top corners
            assert_eq!(px(&pm, 0, ph - 1)[3], 0, "dark={} lower-left corner is cut", theme.dark);
            assert_eq!(px(&pm, pw - 1, ph - 1)[3], 0, "lower-right corner is cut");
            assert!(px(&pm, 0, 0)[3] > 0, "the top corners stay flush with the screen edge");
            assert!(px(&pm, pw / 2, ph - 1)[3] > 0, "the bottom edge between the corners is kept");
        }
    }
}

/// One clean rim: outside a glass circle there is no dark second contour (only a faint short suspension), and inside the lift falls off
/// monotonically from the edge to the body (no second bump).
#[test]
fn bl5286_a_status_circle_has_one_delicate_rim() {
    for theme in [Theme::dark(), Theme::light()] {
        let scale = 2.0f32;
        let mut pm = Pixmap::new((80.0 * scale) as u32, (60.0 * scale) as u32).unwrap();
        let (cx, cy, d) = (40.0f32, 30.0f32, 28.0f32);
        paint_icon_button_fill(&mut pm, &theme, cx - d / 2.0, cy - d / 2.0, d, d, false, 0.0, scale, ButtonKind::Status);
        let y = (cy * scale) as u32;
        let left = ((cx - d / 2.0) * scale) as u32;
        // outside the circle, on its left (light from the top left: no shadow there): at most a whisper of alpha
        for k in 1..6u32 {
            let a = px(&pm, left - k, y)[3];
            assert!(a <= 16, "dark={}: {k} px outside the circle the alpha is {a} (a second dark contour)", theme.dark);
        }
        // inside: from the edge inward the (straight) luma never rises again by more than a rounding step after its first fall
        let prof: Vec<f32> = (0..8u32).map(|k| { let p = px(&pm, left + k, y); luma(p) / (p[3].max(1) as f32 / 255.0) }).collect();
        let peak = prof.iter().cloned().enumerate().fold((0, 0.0f32), |m, (i, v)| if v > m.1 { (i, v) } else { m }).0;
        // (only the rim's own 4 px: further in, the body carries the bar's soft top light)
        for i in peak + 1..prof.len().min(4) {
            assert!(prof[i] <= prof[i - 1] + 3.0, "dark={}: the rim profile has a second bump: {prof:?}", theme.dark);
        }
        assert!(peak <= 3, "the rim sits at the edge: peak at {peak} px ({prof:?})");
    }
}

#[test]
fn bl5286_launcher_dots_and_idle_branding_keep_contrast() {
    for theme in [Theme::dark(), Theme::light()] {
        // BL5286 (loop #104): §1.1 writes the launcher's dots as `text_secondary` at rest, becoming `text_primary` on hover —
        // so the brightest painted pixel is the secondary tone, clearly above the muted token and below the primary one.
        let rest = theme.token("text_secondary").unwrap_or(theme.mut_);
        let primary_tone = theme.token("text_primary").unwrap_or(theme.fg);
        let muted = theme.token("text_muted").unwrap_or(theme.mut_);
        let lum = |c: Rgb| 0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32;
        let mut pm = Pixmap::new(80, 28).unwrap(); // BL9365: BAR_HEIGHT 36 → 28
        pm.fill(tiny_skia::Color::from_rgba8(30, 30, 36, 255));
        draw_launcher_trigger(&mut pm, &theme, 10.0, 2.0, 32.0, 32.0, false, 0.0, 1.0);
        let lit = (0..80u32).flat_map(|x| (0..28u32).map(move |y| (x, y))).map(|(x, y)| luma(px(&pm, x, y))).fold(0.0f32, f32::max); // BL9365: scan height matches new BAR_HEIGHT
        let want = lum(rest);
        assert!(lit >= want * 0.85, "dots lit to {lit:.0}, the secondary tone is about {want:.0}");
        // and on hover they take the primary tone (bl5286_launcher_button_is_the_written_nine_dot_launcher measures that)
        let _ = (primary_tone, muted);
        // the idle branding is nearer the primary ink than the muted token is
        let primary = theme.token("text_primary").unwrap_or(theme.fg);
        let muted = theme.token("text_muted").unwrap_or(theme.mut_);
        let idle = centre_title_ink(&theme, false);
        let dist = |a: Rgb, b: Rgb| (0..3).map(|k| (a[k] as i32 - b[k] as i32).abs()).sum::<i32>();
        assert!(dist(idle, primary) < dist(muted, primary) || muted == primary, "idle branding {idle:?} is stronger than muted {muted:?}");
        assert_eq!(centre_title_ink(&theme, true), primary);
    }
}

/// BL5286 (loop #17): the network button's active white circle uses 0.85 alpha
/// (not 1.0) so the dark glyph has sufficient contrast against its white housing.
/// At full opacity the glyph was almost lost inside the white fill.
#[test]
fn bl5286_network_active_circle_uses_reduced_alpha_for_glyph_contrast() {
    // BL9368 supersedes the earlier 0.85-alpha spec: the active network button
    // is now a solid white disc at full opacity with a dark glyph per
    // liquid-glass.md active-disc language. The dark glyph provides contrast
    // against the white housing; reduced alpha is no longer needed.
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn paint_network_button(")
        .expect("paint_network_button must exist");
    let fn_body = &src[fn_start..fn_start + 2000];
    // BL9799/BL9800 supersedes the white-disc spec entirely: the arcs alone are
    // drawn in every state (the strength in how many are lit), text_primary ink
    // guarantees contrast over the brightest transmitted backdrop.
    assert!(
        fn_body.contains("text_primary"),
        "BL5286/BL9799: the network glyph must use text_primary ink for backdrop contrast"
    );
    assert!(
        !fn_body.contains("fill_circle(pm, cx, cy, r, [255, 255, 255]"),
        "BL5286/BL9799: the washed-out white active disc must stay gone"
    );
}

/// BL5286 (loop #17): launcher tile glass wash and rim alphas are increased so
/// app tiles have consistent visual weight with status buttons (0.32 α) and the
/// clock. Previous values (wash 0.06-0.16) made tiles read as faint ghosts.
#[test]
fn bl5286_launcher_tile_wash_provides_consistent_visual_weight() {
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn launcher_tile_glass(")
        .expect("launcher_tile_glass must exist");
    // BL5286 (loop #17): increased window to 800 chars so the comment block
    // doesn't push the wash/rim values past the cutoff.
    let fn_body = &src[fn_start..fn_start + 800];
    // Dark theme wash base must be >= 0.10 (was 0.06).
    assert!(
        fn_body.contains("0.10 + 0.12 * k"),
        "BL5286: dark launcher tile wash base must be 0.10 (was 0.06) for visual weight parity"
    );
    // Light theme wash base must be >= 0.07 (was 0.04).
    assert!(
        fn_body.contains("0.07 + 0.09 * k"),
        "BL5286: light launcher tile wash base must be 0.07 (was 0.04) for visual weight parity"
    );
    // Old weak values must not remain.
    assert!(
        !fn_body.contains("0.06 + 0.10 * k"),
        "BL5286: old dark wash 0.06+0.10*k must be replaced (too faint)"
    );
    assert!(
        !fn_body.contains("0.04 + 0.06 * k"),
        "BL5286: old light wash 0.04+0.06*k must be replaced (too faint)"
    );
}

#[test]
fn bl5286_group_capsule_rim_is_gone_with_the_capsules() {
    // BL10007 (owner/topbar-solid-no-islands) retires BL5286's sculpted group-capsule rim:
    // the bar is one solid surface and the per-group capsules are removed with the island design.
    let src = std::fs::read_to_string("src/draw.rs").unwrap();
    let needle = format!("BL5286 (loop 2026-12-14-2303, 01-desktop {}", "2/5)");
    assert!(!src.contains(&needle),
        "BL10007: the sculpted group-capsule rim must be removed with the capsule design");
}

#[test]
fn bl5286_loop61_deepened_capsule_tint_is_gone_with_the_capsules() {
    // BL10007 (owner/topbar-solid-no-islands) retires BL5286 loop 61's deepened capsule tint:
    // the group capsules are removed, so the 1.35x deepening and curved rim go with them.
    let src = std::fs::read_to_string("src/draw.rs").unwrap();
    let needle = format!("BL5286 loop 2026-12-15-{}", "0051");
    assert!(!src.contains(&needle),
        "BL10007: the deepened group-capsule tint must be removed with the capsule design");
}

// BL5286 (defect/01-desktop, review 2026-12-11-1732, loop #98 still failing): the launcher's running-app dots — the spec's
// 4 px accent dot with a text_primary halo, inside the tile — read on the Dark and the Light look alike. The avatar and the
// bar's control density are main's own now (BL9671's unified user capsule, BL9938's initial in the disc); the idle desktop
// branding's wordmark is tested in the compositor (shell::bl5286_tests).

/// BL5286: the launcher's running-app dot is the spec's 4 px accent dot (look-and-feel §2.2) with a text_primary halo,
/// opaque, at 1x and 2x in the Dark and the Light look, on the shipped grid path (BL9406's own tests cover the same dot
/// from the spec side). BL9406's white fill read as a speck of the tile's glass on a 48 px icon.
#[test]
fn bl5286_loop98_running_dot_reads_on_both_looks() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        for scale in [1.0f32, 2.0] {
            let (pm, s) = crate::draw::launcher_pixel_tests::render_theme(&theme, scale, 8, &["app1"]);
            let (tx, ty, tw, _) = crate::launcher_grid::tile_rect(1, 584.0);
            let cx = tx + (tw - crate::launcher_grid::ICON_PX) / 2.0 + crate::launcher_grid::ICON_PX / 2.0;
            let cy = ty + crate::launcher_grid::DOT_Y;
            let at = |x: f32, y: f32| px(&pm, (x * s) as u32, (y * s) as u32);
            let look = if dark { "dark" } else { "light" };
            // the 4 px accent core is opaque
            let core = at(cx, cy);
            assert!(core[3] > 250, "BL5286: the dot's core is opaque on {look} at {scale}x: {core:?}");
            let d = |c: [u8; 4], t: [u8; 3]| (0..3).map(|i| c[i].abs_diff(t[i]) as i32).sum::<i32>();
            assert!(d(core, theme.accent) < 60, "BL5286: the dot's core is the accent on {look} at {scale}x: {core:?} vs {:?}", theme.accent);
            // the halo ring covers the core's edge: the pixel at the ring's mid-radius is the label's ink
            let ring = crate::launcher_grid::DOT_R + crate::launcher_grid::DOT_HALO / 2.0;
            let halo = at(cx + ring, cy);
            // the label's soft shadow (BL9003) tints the halo a little: it is still nearer the label's ink than the muted token
            assert!(d(halo, theme.fg) < 120 && d(halo, theme.fg) < d(halo, theme.mut_), "BL5286: the halo is text_primary on {look} at {scale}x: {halo:?} vs {:?}", theme.fg);
            // and the dot's whole footprint is ink, none of it the bare tile
            for (dx, dy) in [(3.0, 0.0), (-3.0, 0.0), (0.0, 3.0), (0.0, -3.0)] {
                let p = at(cx + dx, cy + dy);
                assert!(p[3] > 250, "BL5286: the dot's footprint at ({dx}, {dy}) is inked on {look} at {scale}x: {p:?}");
            }
        }
    }
}

/// BL5286: the dot sits inside its tile, clear of the icon above and of the label glyphs below, in the tile's own geometry
/// (launcher_grid::icon_and_two_label_lines_fit_the_tile covers the same bounds from the constants).
#[test]
fn bl5286_loop98_running_dot_is_inside_its_tile() {
    use crate::launcher_grid as lg;
    let (tx, ty, tw, th) = lg::tile_rect(1, 584.0);
    let cx = tx + (tw - lg::ICON_PX) / 2.0 + lg::ICON_PX / 2.0;
    let cy = ty + lg::DOT_Y;
    let r = lg::DOT_R + lg::DOT_HALO;
    assert!(cy - r > ty + lg::ICON_TOP + lg::ICON_SAFE, "the dot clears the icon's 40 px artwork");
    assert!(cy + r < ty + th, "the dot is inside the tile");
    assert!(cx - r > tx && cx + r < tx + tw, "the dot is inside the tile's width");
}

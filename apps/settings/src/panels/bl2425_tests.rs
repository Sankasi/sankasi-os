//! BL2425 (settings/power, P2): Power pane session action icons use neutral text_secondary for Suspend
//! and danger for destructive actions (Restart, Shut Down). design review screen 26 found Suspend's blue
//! accent emphasis differs from shell menus where it is neutral. This test captures the Power pane and
//! verifies each action tile's icon tint matches the design decision.

use super::*;

#[test]
fn bl2425_suspend_icon_uses_text_secondary_not_accent() {
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
    for theme in [Theme::dark(), Theme::light()] {
        let mut buf = Renderer::new(1100, 1000);
        buf.clear(theme.bg);
        hits::clear();
        draw_power(&mut buf, &theme, &mut FontCache::new(13.0), 272, 36, 700);

        let text_secondary = theme.token("text_secondary").unwrap_or(theme.fg);
        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
        let danger = theme.token("danger").unwrap_or([255, 116, 121]);
        let raised = sankasi_toolkit::controls::raised(&theme);

        // Find the three session action tiles by their hit regions
        let tiles: Vec<_> = hits::all()
            .into_iter()
            .filter(|h| matches!(h.act, Act::Session(_)))
            .collect();
        assert_eq!(tiles.len(), 3, "must have 3 session action tiles");

        // Tiles are ordered: Suspend, Restart, Shut Down (left to right)
        let suspend_tile = &tiles[0];
        let restart_tile = &tiles[1];
        let shutdown_tile = &tiles[2];

        // The icon chip is a circle centred in the tile at y offset +32 from tile top
        let chip_cy = |tile: &hits::Hit| tile.y + 32;
        let chip_cx = |tile: &hits::Hit| tile.x + tile.w as i32 / 2;

        // Sample the chip centre pixel colour (pixels are packed u32 RGBA)
        let chip_colour = |tile: &hits::Hit| -> [u8; 3] {
            let cx = chip_cx(tile);
            let cy = chip_cy(tile);
            let px = buf.pixels();
            let w = buf.size().0;
            let idx = (cy as u32 * w + cx as u32) as usize;
            let p = px[idx];
            [(p >> 16) as u8, (p >> 8) as u8, p as u8]
        };

        // Compute expected chip colours: mix(raised, tint, 0.18) per the rendering code
        let mix = |base: [u8; 3], tint: [u8; 3], a: f32| -> [u8; 3] {
            std::array::from_fn(|i| ((base[i] as f32 * (1.0 - a) + tint[i] as f32 * a).round() as u8))
        };
        let dist = |a: [u8; 3], b: [u8; 3]| -> i32 {
            a.iter().zip(b.iter()).map(|(x, y)| (*x as i32 - *y as i32).abs()).sum()
        };

        // Suspend chip must be closer to text_secondary blend than accent blend
        let suspend_chip = chip_colour(suspend_tile);
        let expected_secondary_chip = mix(raised, text_secondary, 0.18);
        let expected_accent_chip = mix(raised, accent, 0.18);
        let d_secondary = dist(suspend_chip, expected_secondary_chip);
        let d_accent = dist(suspend_chip, expected_accent_chip);
        assert!(
            d_secondary < d_accent,
            "BL2425: Suspend chip colour {:?} must be closer to text_secondary blend {:?} (dist {}) \
             than accent blend {:?} (dist {}). dark={}",
            suspend_chip, expected_secondary_chip, d_secondary,
            expected_accent_chip, d_accent, theme.dark
        );

        // Restart chip must be closer to danger blend than any other
        let restart_chip = chip_colour(restart_tile);
        let expected_danger_chip = mix(raised, danger, 0.18);
        let d_restart_danger = dist(restart_chip, expected_danger_chip);
        let d_restart_accent = dist(restart_chip, expected_accent_chip);
        assert!(
            d_restart_danger < d_restart_accent,
            "BL2425: Restart chip colour {:?} must be closer to danger blend {:?} (dist {}) \
             than accent blend {:?} (dist {}). dark={}",
            restart_chip, expected_danger_chip, d_restart_danger,
            expected_accent_chip, d_restart_accent, theme.dark
        );

        // Shut Down chip must be closer to danger blend than any other
        let shutdown_chip = chip_colour(shutdown_tile);
        let d_shutdown_danger = dist(shutdown_chip, expected_danger_chip);
        let d_shutdown_accent = dist(shutdown_chip, expected_accent_chip);
        assert!(
            d_shutdown_danger < d_shutdown_accent,
            "BL2425: Shut Down chip colour {:?} must be closer to danger blend {:?} (dist {}) \
             than accent blend {:?} (dist {}). dark={}",
            shutdown_chip, expected_danger_chip, d_shutdown_danger,
            expected_accent_chip, d_shutdown_accent, theme.dark
        );
    }
    crate::tenv::remove_var("XDG_CONFIG_HOME");
}
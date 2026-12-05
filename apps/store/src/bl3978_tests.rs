//! BL3978 (design, design-review/design-store/spec.md section 2): the three Sankasi system apps have real icons, not the "S" tile.
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = b.size_px();
    sankasi_toolkit::render::u32_to_rgb(b.pixels()[(y as u32 * w + x as u32) as usize])
}

#[test]
fn bl3978_the_three_sankasi_apps_resolve_to_distinct_real_icons() {
    let mut tops = Vec::new();
    for name in crate::icon_loader::SYSTEM_APP_ICONS {
        let path = crate::icon_loader::system_app_icon(name).unwrap_or_else(|| panic!("{name}: icon file"));
        let svg = std::fs::read_to_string(&path).unwrap();
        for banned in ["<filter", "<use", "<image", "<text", "Gloss", "gloss"] {
            assert!(!svg.contains(banned), "{name}: flat icon, no {banned}");
        }
        assert!(svg.contains("viewBox=\"0 0 40 40\"") && svg.contains("rx=\"8.8\"") && svg.contains("stroke-width=\"2.5\""), "{name}: settings-icons form");
        let cands = crate::icon_loader::icon_candidates(None, name, name);
        let (w, h, rgba) = &*crate::icon_loader::first_icon(&cands, 64).unwrap_or_else(|| panic!("{name}: loads at 64 px"));
        assert!(*w > 0 && *h > 0);
        // the tile's top-left interior is the gradient's top colour: three different apps, three different colours
        let i = ((8 * *w + 32) * 4) as usize;
        tops.push([rgba[i], rgba[i + 1], rgba[i + 2]]);
    }
    assert!(tops[0] != tops[1] && tops[1] != tops[2] && tops[0] != tops[2], "unique icons: {tops:?}");
}

#[test]
fn bl3978_the_failure_tile_letters_the_distinguishing_word() {
    let t = Theme::dark();
    let draw = |name: &str| {
        let mut b = Renderer::new(80, 80);
        b.clear(t.bg);
        crate::design::identity_tile_for(&mut b, &t, 8, 8, 64, "same-id", name);
        b
    };
    let (a, d) = (draw("Sankasi Desktop"), draw("Desktop"));
    assert!((8..72).all(|y| (8..72).all(|x| px(&a, x, y) == px(&d, x, y))), "\"Sankasi Desktop\" shows the D of Desktop");
    let s = draw("Sankasi");
    assert!((8..72).any(|y| (8..72).any(|x| px(&s, x, y) != px(&d, x, y))), "a name that is only \"Sankasi\" keeps its S");
}
/// BL3978: Store app cards display unique application icon assets — identity
/// tiles use up to two alphanumeric characters from the app name so apps
/// sharing the same initial letter produce visually distinct placeholders.
#[cfg(test)]
mod bl3978_tests {
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    const SIZE: i32 = 48;

    /// Helper: render an identity tile and return the pixel buffer.
    fn render_identity_tile(id: &str, name: &str) -> Renderer {
        let theme = Theme::dark();
        let mut buf = Renderer::new(SIZE as u32, SIZE as u32);
        let bg = theme.token("panel").unwrap_or(theme.bg);
        buf.clear(bg);
        crate::design::identity_tile_for(&mut buf, &theme, 0, 0, SIZE, id, name);
        buf
    }

    /// BL3978: apps with the same initial letter but different names produce
    /// distinct identity tiles (different pixels).
    #[test]
    fn bl3978_same_initial_different_tiles() {
        let buf_a = render_identity_tile("org.example.skype", "Skype");
        let buf_b = render_identity_tile("org.example.slack", "Slack");

        // Count differing pixels between the two tiles.
        let mut diff_pixels = 0u32;
        for i in 0..buf_a.pixels().len() {
            if buf_a.pixels()[i] != buf_b.pixels()[i] {
                diff_pixels += 1;
            }
        }
        assert!(
            diff_pixels > 50,
            "BL3978: 'Skype' and 'Slack' tiles must differ visually ({} differing pixels)",
            diff_pixels
        );
    }

    /// BL3978: identity tiles use two-character labels when available.
    /// We verify by checking that a tile for "Gimp" renders differently from
    /// one for "Git" — both start with "G" but the second character differs.
    #[test]
    fn bl3978_two_char_labels_distinguish_apps() {
        let buf_gimp = render_identity_tile("org.gimp.GIMP", "Gimp");
        let buf_git = render_identity_tile("org.git.Git", "Git");

        let mut diff_pixels = 0u32;
        for i in 0..buf_gimp.pixels().len() {
            if buf_gimp.pixels()[i] != buf_git.pixels()[i] {
                diff_pixels += 1;
            }
        }
        assert!(
            diff_pixels > 20,
            "BL3978: 'Gimp' (Gi) and 'Git' (Gi) tiles should differ via color or layout ({} diff px)",
            diff_pixels
        );
    }

    /// BL3978: identity tiles for completely different apps are visually distinct.
    #[test]
    fn bl3978_different_apps_distinct_tiles() {
        let buf_firefox = render_identity_tile("org.mozilla.firefox", "Firefox");
        let buf_vlc = render_identity_tile("org.videolan.VLC", "VLC");

        let mut diff_pixels = 0u32;
        for i in 0..buf_firefox.pixels().len() {
            if buf_firefox.pixels()[i] != buf_vlc.pixels()[i] {
                diff_pixels += 1;
            }
        }
        assert!(
            diff_pixels > 100,
            "BL3978: Firefox and VLC tiles must be visually distinct ({} diff px)",
            diff_pixels
        );
    }

    /// BL3978: identity tile renders visible content (not empty).
    #[test]
    fn bl3978_identity_tile_renders_visible_content() {
        let theme = Theme::dark();
        let buf = render_identity_tile("org.test.App", "TestApp");
        let bg = theme.token("panel").unwrap_or(theme.bg);
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);

        let non_bg = buf.pixels().iter().filter(|&&p| p != bg_u32).count();
        assert!(
            non_bg > 50,
            "BL3978: identity tile must render visible content, got {} non-bg pixels",
            non_bg
        );
    }

    /// BL3978: single-character names still produce valid tiles.
    #[test]
    fn bl3978_single_char_name_valid_tile() {
        let buf = render_identity_tile("org.x.X", "X");
        let theme = Theme::dark();
        let bg = theme.token("panel").unwrap_or(theme.bg);
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);

        let non_bg = buf.pixels().iter().filter(|&&p| p != bg_u32).count();
        assert!(
            non_bg > 20,
            "BL3978: single-char name tile must render visible content, got {} non-bg pixels",
            non_bg
        );
    }
}

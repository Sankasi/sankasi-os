use crate::term::TerminalState;
use sankasi_toolkit::{
    render::{rgb_to_u32, Renderer},
    text::FontCache,
};
use sankasi_ui::theme::Theme;

fn frame(text: &str, scale: f32, theme: &Theme) -> (TerminalState, Renderer) {
    let mut term = TerminalState::new(20, 3, 20);
    term.cursor_visible = false;
    term.feed_bytes(text.as_bytes());
    let mut image = Renderer::new_scaled_f(220, 80, scale);
    image.clear(theme.bg);
    term.draw_at(&mut image, theme, &mut FontCache::new(13.0), 4, 4);
    (term, image)
}
fn crop(image: &Renderer, x: i32, y: i32, w: i32, h: i32) -> Vec<u32> {
    let stride = image.size_px().0 as usize;
    (image.px(y)..image.px(y + h))
        .flat_map(|py| {
            (image.px(x)..image.px(x + w))
                .map(move |px| image.pixels()[py as usize * stride + px as usize])
        })
        .collect()
}
#[test]
fn bl504_real_cjk_and_color_emoji_are_distinct_from_missing_boxes_at_all_scales() {
    // Required deployment fonts are also test prerequisites; never pass by
    // skipping a missing font or by counting window/chrome pixels as glyphs.
    let cjk = sankasi_toolkit::text::cjk_fallback_font().expect("install fonts-noto-cjk");
    for ch in ['中', '界', 'あ', '한'] {
        assert_ne!(cjk.lookup_glyph_index(ch), 0);
        let (_, alpha) = cjk.rasterize(ch, 13.0);
        assert!(
            alpha.iter().any(|a| *a > 0),
            "Noto must contain actual outline ink for {ch}"
        );
    }
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 2.0] {
            let (state, missing) = frame("\u{10ffff}", scale, &theme);
            let x = 4 + crate::term::TerminalState::LEFT_INSET_CELLS as i32 * state.cell_w as i32; // BL9016: the inset is LEFT_INSET_CELLS (3), not a hard-coded 2
            let w = 2 * state.cell_w as i32;
            let h = state.cell_h as i32;
            let missing = crop(&missing, x, 4, w, h);
            let mut previous = None;
            for text in ["中", "界", "あ", "한", "😀", "🚀", "👩‍💻", "🇯🇵"] {
                let (state, image) = frame(text, scale, &theme);
                assert_eq!(state.cursor, (0, 2), "{text} must occupy exactly two cells");
                let ink = crop(&image, x, 4, w, h);
                let bg = rgb_to_u32(theme.bg);
                assert!(
                    ink.iter().filter(|p| **p != bg).count() > 12,
                    "{text} has real glyph pixels"
                );
                assert_ne!(
                    ink, missing,
                    "{text} cannot be the primary font's missing-glyph box"
                );
                if let Some(prior) = previous {
                    assert_ne!(ink, prior, "fallback glyph identity must be preserved");
                }
                previous = Some(ink.clone());
                if text.contains('😀')
                    || text.contains('🚀')
                    || text.contains('👩')
                    || text.contains('🇯')
                {
                    let colorful = ink
                        .iter()
                        .filter(|p| {
                            let p = **p;
                            let rgb = [(p >> 16) & 255, (p >> 8) & 255, p & 255];
                            rgb.iter().max().unwrap() - rgb.iter().min().unwrap() > 40
                        })
                        .count();
                    assert!(
                        colorful > 8,
                        "{text}: bitmap emoji colors, not a monochrome silhouette or box"
                    );
                }
                assert!(
                    crop(&image, x + w, 4, 8, h).iter().all(|p| *p == bg),
                    "glyph must not paint into the following cell"
                );
                assert!(
                    crop(&image, x, 4 + h, w, h).iter().all(|p| *p == bg),
                    "glyph must not paint into the following row"
                );
            }
        }
    }
}
#[test]
fn bl504_graphemes_keep_cell_positions_wrap_and_streamed_utf8() {
    let mut t = TerminalState::new(20, 3, 20);
    let input = "Ae\u{301}中🫠👩‍💻🇯🇵Z";
    for byte in input.as_bytes() {
        t.feed_bytes(&[*byte]);
    }
    assert_eq!(t.cursor, (0, 11));
    let (accessible, caret) = crate::a11y::screen_text(&t);
    assert_eq!(accessible, input);
    assert_eq!(caret, input.chars().count());
    assert_eq!(t.all_text(), format!("{input}\n"));
    t.copy_visible();
    assert_eq!(t.clipboard, format!("{input}\n"));
    assert_eq!(t.grid[0][1].suffix.as_deref(), Some("\u{301}"));
    assert_eq!(t.grid[0][6].ch, '👩');
    assert_eq!(t.grid[0][6].suffix.as_deref(), Some("\u{200d}💻"));
    assert_eq!(t.grid[0][10].ch, 'Z');
    for col in [3, 5, 7, 9] {
        assert!(t.grid[0][col].continuation);
    }
    let mut margin = TerminalState::new(3, 3, 20);
    margin.feed_bytes("ab❤️X".as_bytes());
    assert_eq!(
        margin.grid[0][2].ch, ' ',
        "the entire widened grapheme must leave the margin"
    );
    assert_eq!(margin.grid[1][0].ch, '❤');
    assert_eq!(margin.grid[1][0].suffix.as_deref(), Some("\u{fe0f}"));
    assert_eq!(margin.grid[1][2].ch, 'X');
    let mut tiny = TerminalState::new(1, 3, 20);
    tiny.feed_bytes("中界".as_bytes());
    assert_eq!(tiny.grid[0][0].ch, '中');
    assert_eq!(tiny.grid[1][0].ch, '界');
}
#[test]
fn bl504_ascii_following_fallback_and_combining_text_does_not_move_or_change() {
    for scale in [1.0, 1.25, 2.0] {
        let theme = Theme::dark();
        for (text, reference, col) in [
            ("中A", "  A", 2),
            ("👩‍💻A", "  A", 2),
            ("e\u{301}A", " A", 1),
            ("❤️A", "  A", 2),
        ] {
            let (state, actual) = frame(text, scale, &theme);
            let (_, expected) = frame(reference, scale, &theme);
            let x = 4 + (crate::term::TerminalState::LEFT_INSET_CELLS as i32 + col) * state.cell_w as i32;
            assert_eq!(
                crop(&actual, x, 4, state.cell_w as i32, state.cell_h as i32),
                crop(&expected, x, 4, state.cell_w as i32, state.cell_h as i32),
                "following ASCII cell must match exactly: {text} scale={scale}"
            );
        }
    }
}
#[test]
fn bl504_noto_script_fallback_and_primary_family_survive_fractional_scaling() {
    let mut primary = FontCache::with_family(16.0, "Noto Sans Mono");
    assert!(primary.has_primary_glyph('M'));
    for scale in [1.0, 1.25, 2.0] {
        let mut expected = FontCache::with_family(16.0 * scale, "Noto Sans Mono");
        sankasi_toolkit::text::with_scaled_font_f(&primary, scale, |scaled| {
            assert_eq!(
                scaled.glyph('M').alpha,
                expected.glyph('M').alpha,
                "configured primary family must survive scaling"
            );
            assert_eq!(scaled.ascent(), expected.ascent());
        });
    }
    // Devanagari is absent in Inter and CJK; this must use another Noto face.
    let inter = FontCache::new(13.0);
    assert!(!inter.has_primary_glyph('क'));
    let theme = Theme::dark();
    let (_, a) = frame("क", 1.0, &theme);
    let (_, b) = frame("\u{10ffff}", 1.0, &theme);
    assert_ne!(crop(&a, 4 + crate::term::TerminalState::LEFT_INSET_CELLS as i32 * 8, 4, 8, 18), crop(&b, 4 + crate::term::TerminalState::LEFT_INSET_CELLS as i32 * 8, 4, 8, 18));
    // Also force another cache at the same size to catch family-key collisions.
    let mut inter = FontCache::new(16.0);
    assert_ne!(primary.glyph('M').alpha, inter.glyph('M').alpha);
}

#[test]
fn bl504_combining_ink_is_visible_and_cell_storage_stays_compact() {
    assert!(
        std::mem::size_of::<crate::term::Cell>() <= 40,
        "Unicode metadata must not inflate the original ASCII cell footprint"
    );
    for scale in [1.0, 1.25, 2.0] {
        let theme = Theme::dark();
        let (_, plain) = frame("e", scale, &theme);
        let (_, marked) = frame("e\u{301}", scale, &theme);
        assert_ne!(
            crop(&plain, 4 + crate::term::TerminalState::LEFT_INSET_CELLS as i32 * 8, 4, 8, 18),
            crop(&marked, 4 + crate::term::TerminalState::LEFT_INSET_CELLS as i32 * 8, 4, 8, 18),
            "the combining accent must produce visible ink"
        );
    }
}

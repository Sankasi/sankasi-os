//! BL1298 / look-and-feel §5: body text has a 13 px face in an exact 18 px line box.
use sankasi_top_bar_native::text::TextRenderer;

#[test]
fn bl1298_body_shaping_uses_exact_18px_line_boxes() {
    let mut text = TextRenderer::new(13.0);
    let buffer = text.shape_line("Files\nSettings\nApplications\nNotifications");
    let runs: Vec<_> = buffer.layout_runs().collect();
    assert_eq!(runs.len(), 4, "exercise actual multi-line shaping");
    for run in &runs {
        assert!(
            !run.glyphs.is_empty(),
            "bundled Inter shapes every body line"
        );
        assert_eq!(
            run.line_height, 18.0,
            "body line boxes must be exactly 18 px"
        );
        assert!(run.glyphs.iter().all(|glyph| glyph.font_size == 13.0));
    }
    for pair in runs.windows(2) {
        assert_eq!(
            pair[1].line_y - pair[0].line_y,
            18.0,
            "successive body baselines must not accumulate 18.2 px spacing"
        );
    }
    assert_eq!(
        runs[3].line_y - runs[0].line_y,
        54.0,
        "three line advances must total 54 logical px (108 px at scale 2)"
    );
    assert_eq!(text.metrics.font_size, 13.0);
    assert_eq!(text.metrics.line_height, 18.0);
}

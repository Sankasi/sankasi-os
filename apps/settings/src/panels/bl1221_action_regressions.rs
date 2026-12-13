use super::*;

#[test]
fn bl1221_settings_primary_action_keeps_accent_and_readable_text() {
    hits::reset_pointer();
    for name in ["obsidian-black", "sankasi-silver"] {
        let theme = Theme::named(name);
        let mut font = FontCache::new(13.0);
        let mut frame = Renderer::new(240, 80);
        frame.clear(theme.panel);
        draw_button(&mut frame, &mut font, 12, 12, 200, "Apply", &theme);
        hits::add(12, 12, 200, 36, hits::Act::TestSound);
        let fill = sankasi_toolkit::render::u32_to_rgb(frame.pixels()[44 * 240 + 120]);
        // BL9005 (BL5458, newer than BL1221): accent at 0.85 alpha over the panel
        assert!(
            (0..3).all(|i| (fill[i] as i32 - theme.accent[i] as i32).abs() <= 40),
            "{name}: real primary action uses the theme accent: {fill:?} vs {:?}", theme.accent
        );
        assert_ne!(
            fill,
            theme.token("selected").unwrap(),
            "primary action differs from persistent navigation"
        );
        // BL9034: the 4.5:1 rule stands on the painted pair: the capsule is the opaque accent where the 0.85 alpha glass would fall short
        assert!(sankasi_ui::theme::contrast(theme.accent_fg, fill) >= 4.5, "{name}: the primary label holds 4.5:1 on the capsule: {fill:?}");
        let text_pixels = (20..42)
            .flat_map(|y| (24..70).map(move |x| (x, y)))
            .filter(|(x, y)| {
                sankasi_toolkit::render::u32_to_rgb(frame.pixels()[y * 240 + x]) == theme.accent_fg
            })
            .count();
        assert!(
            text_pixels > 5,
            "{name}: the primary action label is actually rendered"
        );
    }
}

#[test]
fn bl1221_real_settings_button_follows_pointer_hover_and_press_capture() {
    hits::reset_pointer();
    hits::clear();
    let theme = Theme::named("obsidian-black");
    let mut font = FontCache::new(13.0);
    let mut paint = || {
        hits::clear();
        let mut frame = Renderer::new(240, 80);
        frame.clear(theme.panel);
        draw_button(&mut frame, &mut font, 12, 12, 200, "Apply", &theme);
        hits::add(12, 12, 200, 36, hits::Act::TestSound);
        frame
    };
    let idle = paint();
    assert!(hits::pointer_move(30, 30), "entering a button redraws");
    let hovered = paint();
    assert_ne!(
        idle.pixels(),
        hovered.pixels(),
        "the real button changes on pointer enter"
    );
    assert!(
        !hits::pointer_move(31, 30),
        "moving within a button needs no redundant redraw"
    );
    assert!(hits::pointer_pressed(true));
    let pressed = paint();
    // BL9005 (BL5458): hover and press both draw the active disk; press differs from the idle button
    assert_ne!(
        idle.pixels(),
        pressed.pixels(),
        "press has its own visual state"
    );
    assert!(hits::pointer_move(230, 70));
    let outside = paint();
    assert_eq!(
        idle.pixels(),
        outside.pixels(),
        "dragging outside cancels pressed emphasis"
    );
    assert!(hits::pointer_pressed(false));
    hits::reset_pointer();
    hits::clear();
}

/// BL1406: Notification badge must be a 6 px round dot using the danger token.
/// Headless pixel test renders the notification element with unread > 0 and
/// samples pixels to verify the badge shape, size, colour and position.
use tiny_skia::Pixmap;

/// BL1406: notification badge is a 6 px round dot at the target's upper-right
/// corner with 2 px clearance from the top edge (BL9512), coloured with the
/// danger token. Verifies shape (round not square), exact dimensions, and colour.
#[test]
fn bl1406_notification_badge_is_6px_round_danger_dot() {
    let scale = 1.0_f32;
    let theme = sankasi_ui::theme::Theme::dark();
    let elem_w = 28.0_f32;
    let elem_h = 28.0_f32;
    let pm_w = (elem_w * scale).ceil() as u32 + 8;
    let pm_h = (elem_h * scale).ceil() as u32 + 8;
    let mut pm = Pixmap::new(pm_w, pm_h).expect("BL1406: pixmap");

    // Draw the notification dot at element origin (4, 4) with unread=1.
    crate::glyphs::draw_notification_dot(&mut pm, 4.0, 4.0, elem_w, elem_h, 1, theme.danger, scale);

    // BL9512: dot centre is at (x+w-5, y+5) = (4+28-5, 4+5) = (27, 9), radius 3.
    // Constrained to target's upper-right corner with 2 px clearance from bar top.
    let cx = 27_u32;
    let cy = 9_u32;

    // Centre pixel must be opaque danger colour.
    let centre = pm.pixel(cx, cy).expect("BL1406: centre pixel");
    assert_eq!(
        [centre.red(), centre.green(), centre.blue()],
        [theme.danger[0], theme.danger[1], theme.danger[2]],
        "BL1406: badge centre must be danger token colour, got ({},{},{})",
        centre.red(), centre.green(), centre.blue()
    );
    assert_eq!(centre.alpha(), 255, "BL1406: badge centre must be fully opaque");

    // Collect all non-transparent pixels to measure bounding box.
    let points: Vec<(u32, u32)> = (0..pm.height())
        .flat_map(|y| (0..pm.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| pm.pixel(x, y).unwrap().alpha() > 0)
        .collect();

    assert!(!points.is_empty(), "BL1406: badge must produce visible pixels");

    let minx = points.iter().map(|p| p.0).min().unwrap();
    let maxx = points.iter().map(|p| p.0).max().unwrap();
    let miny = points.iter().map(|p| p.1).min().unwrap();
    let maxy = points.iter().map(|p| p.1).max().unwrap();

    // Exact dimensions: 6 px diameter.
    assert_eq!(maxx - minx + 1, 6,
        "BL1406: badge width must be 6 px, got {}", maxx - minx + 1);
    assert_eq!(maxy - miny + 1, 6,
        "BL1406: badge height must be 6 px, got {}", maxy - miny + 1);

    // Round shape: corner pixels of the bounding box must have low alpha
    // (anti-aliased circle edges), distinguishing from a square.
    let corners = [(minx, miny), (maxx, miny), (minx, maxy), (maxx, maxy)];
    for (cx, cy) in corners {
        let px = pm.pixel(cx, cy).unwrap();
        assert!(px.alpha() < 64,
            "BL1406: corner pixel ({},{}) alpha={} must be < 64 for round badge",
            cx, cy, px.alpha());
    }
}

/// BL1406: badge uses danger token in both dark and light themes, verifying
/// the colour is theme-aware and always matches `theme.danger`.
#[test]
fn bl1406_notification_badge_uses_danger_token_in_both_themes() {
    for theme_fn in [sankasi_ui::theme::Theme::dark, sankasi_ui::theme::Theme::light] {
        let theme = theme_fn();
        let mut pm = Pixmap::new(40, 40).expect("BL1406: pixmap");
        crate::glyphs::draw_notification_dot(&mut pm, 4.0, 4.0, 28.0, 28.0, 1, theme.danger, 1.0);

        // BL9512: centre pixel at target-corner position (27, 9).
        let centre = pm.pixel(27, 9).expect("BL1406: centre pixel");
        assert_eq!(
            [centre.red(), centre.green(), centre.blue()],
            [theme.danger[0], theme.danger[1], theme.danger[2]],
            "BL1406: badge must use danger token {:?}, got ({},{},{})",
            theme.danger, centre.red(), centre.green(), centre.blue()
        );
    }
}

/// BL1406 (BL9512): badge position is constrained to the target's upper-right
/// corner with 2 px clearance from the bar top edge, independent of glyph bounds.
/// Centre at (x+w-5, y+5) for any target size.
#[test]
fn bl1406_notification_badge_position_is_top_right_of_element() {
    let elem_x = 10.0_f32;
    let elem_y = 0.0_f32;
    let (elem_w, elem_h) = (28.0_f32, 28.0_f32);
    // BL9512: dot centre at (x+w-5, y+5) = (10+28-5, 0+5) = (33, 5).
    let expected_cx = (elem_x + elem_w - 5.0) as u32; // 33
    let expected_cy = (elem_y + 5.0) as u32; // 5

    let theme = sankasi_ui::theme::Theme::dark();
    let mut pm = Pixmap::new(60, 40).expect("BL1406: pixmap");
    crate::glyphs::draw_notification_dot(&mut pm, elem_x, elem_y, elem_w, elem_h, 1, theme.danger, 1.0);

    // Centre pixel must be opaque danger colour at the expected position.
    let centre = pm.pixel(expected_cx, expected_cy).expect("BL1406: centre pixel");
    assert_eq!(centre.alpha(), 255,
        "BL1406: badge centre at ({},{}) must be opaque", expected_cx, expected_cy);
    assert_eq!(
        [centre.red(), centre.green(), centre.blue()],
        [theme.danger[0], theme.danger[1], theme.danger[2]],
        "BL1406: badge at expected position must be danger colour"
    );

    // Pixels well outside the badge area must be transparent.
    let far_pixel = pm.pixel(0, 0).expect("BL1406: far pixel");
    assert_eq!(far_pixel.alpha(), 0,
        "BL1406: pixel far from badge must be transparent");
}
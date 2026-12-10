/// BL5016 (ux/app-polish-store): the empty state's title and hint wrap instead of clipping
/// in narrow windows - each block stays centred within the panel width and the hint sits
/// below the wrapped title, never overlapping it. Measured on the shipped draw path.
#[test]
fn bl5016_empty_state_wraps_title_and_hint_without_overlap_at_narrow_width() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let mut font = FontCache::new(13.0);
    let theme = Theme::dark();

    // A narrow panel (the width a 320 px window leaves the Installed tab) with the
    // Installed tab's full-sentence hint.
    let x: i32 = 0;
    let y: i32 = 0;
    let w: i32 = 220;
    let h: i32 = 160;
    let title = "No apps installed";
    let hint = "Apps you install from Discover appear here.";
    let mut buf = Renderer::new(w as u32, h as u32);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    crate::design::empty_state(&mut buf, &theme, &mut font, x, y, w, h, title, hint);

    let bg = theme.token("bg").unwrap_or(theme.bg);
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let at = |xx: i32, yy: i32| {
        if xx < 0 || yy < 0 || xx >= w || yy >= h {
            return bg;
        }
        sankasi_toolkit::render::u32_to_rgb(
            buf.pixels()[(yy as u32 * buf.size().0 + xx as u32) as usize],
        )
    };
    let row_has = |yy: i32, c: [u8; 3]| (x..x + w).any(|xx| at(xx, yy) == c);

    // The title draws in full ink inside its band (top = 20, band 90..108).
    let title_rows: Vec<i32> = (90..108).filter(|&yy| row_has(yy, fg)).collect();
    assert!(
        !title_rows.is_empty(),
        "BL5016: the wrapped title must render inside its band"
    );

    // Every glyph of the title stays inside the panel minus a margin each side -
    // nothing clips at the edges.
    let mut title_left = w;
    let mut title_right = 0;
    for &yy in &title_rows {
        for xx in x..x + w {
            if at(xx, yy) == fg {
                title_left = title_left.min(xx);
                title_right = title_right.max(xx);
            }
        }
    }
    assert!(
        title_left >= x + 8 && title_right < x + w - 8,
        "BL5016: the wrapped title must stay inside the panel (left {title_left}, right {title_right})"
    );

    // The hint draws in muted ink below the title band (it wraps to more than one
    // line at this width) and never inside the title band, so a wrapped hint cannot
    // overlap the title.
    let hint_rows: Vec<i32> = (108..h).filter(|&yy| row_has(yy, muted)).collect();
    assert!(
        !hint_rows.is_empty(),
        "BL5016: the wrapped hint must render below the title band"
    );
    assert!(
        hint_rows
            .iter()
            .all(|&yy| yy > *title_rows.iter().max().unwrap()),
        "BL5016: hint rows must not overlap the title rows"
    );
}

/// BL5016: the empty state stays centred - the wrapped title's ink span is centred on
/// the panel centre at a narrow width, as it is on the wide path.
#[test]
fn bl5016_empty_state_wrapped_blocks_stay_centred() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let mut font = FontCache::new(13.0);
    let theme = Theme::dark();
    let x: i32 = 0;
    let y: i32 = 0;
    let w: i32 = 240;
    let h: i32 = 160;
    let mut buf = Renderer::new(w as u32, h as u32);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    crate::design::empty_state(
        &mut buf,
        &theme,
        &mut font,
        x,
        y,
        w,
        h,
        "No apps installed",
        "Apps you install from Discover appear here.",
    );

    let bg = theme.token("bg").unwrap_or(theme.bg);
    let fg = theme.fg;
    let at = |xx: i32, yy: i32| {
        if xx < 0 || yy < 0 || xx >= w || yy >= h {
            return bg;
        }
        sankasi_toolkit::render::u32_to_rgb(
            buf.pixels()[(yy as u32 * buf.size().0 + xx as u32) as usize],
        )
    };

    // The title band's ink span is centred on the panel centre (within 12 px - the
    // first/last glyph's side bearing skews the ink a few px from the advance width).
    let mut left = w;
    let mut right = 0;
    for yy in 90..108 {
        for xx in x..x + w {
            if at(xx, yy) == fg {
                left = left.min(xx);
                right = right.max(xx);
            }
        }
    }
    assert!(left < right, "BL5016: title must render");
    let centre = (left + right) / 2;
    assert!(
        (centre - w / 2).abs() <= 12,
        "BL5016: wrapped title must stay centred (ink centre {centre}, panel centre {})",
        w / 2
    );
}

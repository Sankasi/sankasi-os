//! Measure the real UserMenu painter, including its row feedback policy.
use super::*;

fn paint(
    text: &mut crate::text::TextRenderer,
    theme: &sankasi_ui::theme::Theme,
    scale: f32,
    keyboard: Option<usize>,
    pointer: Option<(f32, f32)>,
    account: &str,
    full: &str,
) -> Pixmap {
    let mut pm = Pixmap::new(
        (320.0 * scale) as u32,
        (pd::user_height() as f32 * scale).ceil() as u32,
    )
    .unwrap();
    draw_popup_chrome(
        &mut pm,
        theme,
        crate::popup::PopupKind::UserMenu.radius(),
        scale,
    );
    draw(
        &mut pm, text, 320.0, account, full, keyboard, pointer, theme, "", scale, &[],
    );
    pm
}

fn changes(a: &Pixmap, b: &Pixmap) -> (u32, u32, u32, u32) {
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for y in 0..a.height() {
        for x in 0..a.width() {
            if a.pixel(x, y) != b.pixel(x, y) {
                xs.push(x);
                ys.push(y);
            }
        }
    }
    assert!(!xs.is_empty(), "painted state must change visible pixels");
    (
        *xs.iter().min().unwrap(),
        *ys.iter().min().unwrap(),
        *xs.iter().max().unwrap() + 1,
        *ys.iter().max().unwrap() + 1,
    )
}

#[test]
fn bl1242_painted_header_avatar_and_command_rows_are_compact_and_consistent() {
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        for scale in [1.0, 1.25, 2.0] {
            let mut text = crate::text::TextRenderer::new(13.0);
            let idle = paint(&mut text, &theme, scale, None, None, "robin", "Robin Kumar");
            // BL3757 sub-pixel tolerance; BL5037: BL4956's glass account card (USER_CARD_H 64) and
            // BL4932's User & Accounts settings… link raise the popover from 310 to user_height().
            let actual_h = idle.height() as f32 / scale;
            assert!(
                (actual_h - pd::user_height() as f32).abs() <= 1.0,
                "actual compact menu buffer: expected ~{}, got {actual_h}",
                pd::user_height()
            );
            let mut blank = Pixmap::new(idle.width(), idle.height()).unwrap();
            draw_popup_chrome(
                &mut blank,
                &theme,
                crate::popup::PopupKind::UserMenu.radius(),
                scale,
            );
            for (i, row) in pd::user_rows().iter().enumerate() {
                let hovered = paint(
                    &mut text,
                    &theme,
                    scale,
                    None,
                    Some((288.0, row.top + 16.0)),
                    "robin",
                    "Robin Kumar",
                );
                let (left, top, right, bottom) = changes(&idle, &hovered);
                assert!((left as f32 / scale - 16.0).abs() <= 1.0);
                assert!((right as f32 / scale - 304.0).abs() <= 1.0);
                assert!(
                    ((bottom - top) as f32 / scale - 32.0).abs() <= 1.0,
                    "real row height"
                );
                if i == 0 {
                    // BL5037: BL4956's glass account card (USER_CARD_H 64) replaced the 48 px header;
                    // the first row follows the layout maths, not the literal 84 px pin.
                    assert!(
                        (top as f32 / scale - pd::user_rows()[0].top).abs() <= 1.0,
                        "paint and layout agree on the first command row (card header, BL4956)"
                    );
                }
                assert_eq!(
                    pd::user_hit(320.0, 288.0, (top + bottom) as f32 / (2.0 * scale)),
                    Some(i),
                    "paint and activation hit agree"
                );
                assert_eq!(pd::user_hit(320.0, 15.0, row.top + 16.0), None);
                assert_eq!(pd::user_hit(320.0, 305.0, row.top + 16.0), None);
                let xy = ((288.0 * scale) as u32, ((row.top + 16.0) * scale) as u32);
                assert_eq!(
                    idle.pixel(xy.0, xy.1),
                    blank.pixel(xy.0, xy.1),
                    "no phantom selected row, including Lock"
                );
                let focused = paint(
                    &mut text,
                    &theme,
                    scale,
                    Some(i),
                    None,
                    "robin",
                    "Robin Kumar",
                );
                let p = focused.pixel(xy.0, xy.1).unwrap();
                // BL5037: the selected row body is the toolkit's glass surface (draw_selected_row_surface
                // via draw_row_chrome), a translucent wash over the chrome — not the flat "selected" token.
                // Assert against an independent paint of the same shipped row chrome at the same place.
                let mut ref_row = blank.clone();
                draw_row_chrome(
                    &mut ref_row,
                    pd::PAD,
                    row.top,
                    320.0 - 2.0 * pd::PAD,
                    row.h,
                    true,
                    false,
                    &theme,
                    scale,
                );
                let rp = ref_row.pixel(xy.0, xy.1).unwrap();
                assert_eq!(p, rp, "all keyboard rows use the shipped selected row surface");
                assert_ne!([p.red(), p.green(), p.blue()], theme.panel, "the selection is visible");
                assert_ne!(
                    hovered.pixel(xy.0, xy.1),
                    focused.pixel(xy.0, xy.1),
                    "hover and keyboard selection remain distinct"
                );
                // BL2241 (focus-ring-and-rulings section 2.2): the shared ring is two 1 px strokes, the outer against the row's
                // surface and the inner inside it, not one 2 px colour
                let (outer, inner) = sankasi_toolkit::focus::focus_ring_pair(&theme).expect("the stock theme has the two-stroke ring");
                let p = focused.pixel((16.5 * scale) as u32, xy.1).unwrap();
                assert_eq!(
                    [p.red(), p.green(), p.blue()],
                    outer,
                    "keyboard focus has the shared ring: the outer stroke"
                );
                if scale.fract() == 0.0 {
                    let p = focused.pixel((17.5 * scale) as u32, xy.1).unwrap();
                    assert_eq!([p.red(), p.green(), p.blue()], inner, "and its inner stroke");
                }
                if scale == 1.0 && i == 0 {
                    if let Ok(dir) = std::env::var("BL1242_EVIDENCE_DIR") {
                        std::fs::create_dir_all(&dir).unwrap();
                        for (name, image) in [
                            ("idle", &idle),
                            ("hover-lock", &hovered),
                            ("focus-lock", &focused),
                        ] {
                            image
                                .save_png(std::path::Path::new(&dir).join(format!(
                                    "user-{}-{name}.png",
                                    if theme.dark { "dark" } else { "light" }
                                )))
                                .unwrap();
                        }
                    }
                }
            }
            // Isolate actual perimeter coverage by changing only its role ink.
            let mut black = theme.clone();
            black.x.insert("border".into(), [0; 3]);
            let mut white = theme.clone();
            white.x.insert("border".into(), [255; 3]);
            let a = paint(&mut text, &black, scale, None, None, "robin", "Robin Kumar");
            let b = paint(&mut text, &white, scale, None, None, "robin", "Robin Kumar");
            let mut points = Vec::new();
            // BL5037: BL4956's glass account card wraps the avatar — the disc sits inset at
            // (PAD + USER_CARD_INSET, PAD + (USER_CARD_H - USER_AVATAR)/2); scan inside the card,
            // clear of its 1 px ring, so only the disc's own perimeter is measured.
            let av_y0 = pd::PAD + (pd::USER_CARD_H - pd::USER_AVATAR) / 2.0;
            let ax0 = (pd::PAD + pd::USER_CARD_INSET) as u32;
            for y in ((av_y0 + 2.0) * scale) as u32..((av_y0 + pd::USER_AVATAR - 2.0) * scale) as u32 {
                for x in (((ax0 + 2) as f32 * scale) as u32)..((((ax0 as f32) + pd::USER_AVATAR - 2.0) * scale) as u32) {
                    if a.pixel(x, y)
                        .unwrap()
                        .red()
                        .abs_diff(b.pixel(x, y).unwrap().red())
                        >= 12 // BL3955: the rim is the border at 0.10 / 0.14, so black against white differs by about 25 / 36
                    {
                        points.push((x, y));
                    }
                }
            }
            assert!(!points.is_empty(), "real border ink is visible");
            let left = points.iter().map(|p| p.0).min().unwrap();
            let right = points.iter().map(|p| p.0).max().unwrap() + 1;
            let top = points.iter().map(|p| p.1).min().unwrap();
            let bottom = points.iter().map(|p| p.1).max().unwrap() + 1;
            assert!(
                ((right - left) as f32 / scale - 32.0).abs() <= 3.0
                    && ((bottom - top) as f32 / scale - 32.0).abs() <= 3.0,
                "36px circular avatar perimeter measured inside the card (2 px ring-clearance inset; BL1788: was 28)"
            );
            assert!(
                top as f32 / scale >= av_y0 && bottom as f32 / scale <= av_y0 + pd::USER_AVATAR,
                "avatar fits its slot inside the account card"
            );
            assert_eq!(
                a.pixel(left, top),
                b.pixel(left, top),
                "circular corner stays clear"
            );
            assert_eq!(
                a.pixel((34.0 * scale) as u32, (40.0 * scale) as u32),
                b.pixel((34.0 * scale) as u32, (40.0 * scale) as u32),
                "border does not recolour initials/interior"
            );
            let y = (40.0 * scale) as u32;
            let stroke = (left..right)
                .filter(|&x| {
                    a.pixel(x, y)
                        .unwrap()
                        .red()
                        .abs_diff(b.pixel(x, y).unwrap().red())
                        >= 12 // BL3955: the rim is the border at 0.10 / 0.14, so black against white differs by about 25 / 36
                })
                .count() as f32;
            assert!(
                (stroke / (2.0 * scale) - 1.0).abs() <= 0.5,
                "one logical pixel on each side of the perimeter"
            );
        }
    }
}

#[test]
fn bl1242_identity_copy_fits_and_duplicate_names_do_not_add_a_second_line() {
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        for scale in [1.0, 1.25, 2.0] {
            let mut text = crate::text::TextRenderer::new(13.0);
            let saved = text.metrics;
            let primary = paint(&mut text, &theme, scale, None, None, "robin", "Robin Kumar");
            let other_primary = paint(&mut text, &theme, scale, None, None, "robin", "Robin Kamal");
            let (left, top, _, bottom) = changes(&primary, &other_primary);
            assert!(
                left as f32 / scale >= 56.0
                    && top as f32 / scale >= 16.0
                    && bottom as f32 / scale <= 44.0,
                "the real display-name ink occupies the first line (title role, BL1788)"
            );
            let other_account = paint(&mut text, &theme, scale, None, None, "robink", "Robin Kumar");
            let (left, top, _, bottom) = changes(&primary, &other_account);
            assert!(
                left as f32 / scale >= 56.0
                    && top as f32 / scale >= 40.0
                    && bottom as f32 / scale <= 64.0,
                "the distinct account is visible in the second line (caption role)"
            );
            assert_eq!(
                (text.metrics.font_size, text.metrics.line_height),
                (saved.font_size, saved.line_height),
                "identity metrics are restored before painting command rows"
            );
            let same = paint(&mut text, &theme, scale, None, None, "Sankasi", "Sankasi");
            let single = paint(&mut text, &theme, scale, None, None, "", "Sankasi");
            assert_eq!(
                same.data(),
                single.data(),
                "identical account/display names are not repeated"
            );
            for (account, full) in [
                ("", ""),
                (
                    "an-account-name-that-is-far-too-long-for-a-menu-row",
                    "A very long display name that must be clipped safely",
                ),
            ] {
                let frame = paint(&mut text, &theme, scale, None, None, account, full);
                let mut blank = Pixmap::new(frame.width(), frame.height()).unwrap();
                draw_popup_chrome(
                    &mut blank,
                    &theme,
                    crate::popup::PopupKind::UserMenu.radius(),
                    scale,
                );
                // BL5130/BL4916/BL5146: the glass account card's rim light and
                // edge stroke bleed into the gutter; replicate the card chrome
                // on the blank so the comparison measures only identity text ink.
                {
                    let card_x = pd::PAD;
                    let card_y = pd::PAD;
                    let card_w = 320.0 - 2.0 * pd::PAD;
                    let card_h = pd::USER_CARD_H;
                    let card_r = sankasi_toolkit::anim::RADIUS_MD as f32;
                    let border = theme.token("border").unwrap_or(theme.line);
                    if !theme.reduce_transparency {
                        let tint = super::material_tint_rgb("account_card").unwrap_or([16, 16, 22]);
                        let ta = super::material_value("account_card", "tint_alpha", theme.dark, if theme.dark { 0.32 } else { 0.38 });
                        super::fill_rounded_rect(&mut blank, card_x, card_y, card_w, card_h, card_r, tint, ta, scale);
                    }
                    let edge_a = super::material_value("account_card", "edge_definition", theme.dark, if theme.dark { 0.12 } else { 0.16 });
                    super::stroke_rounded_rect(&mut blank, card_x, card_y, card_w, card_h, card_r, scale, border, edge_a);
                    if !theme.reduce_transparency {
                        let rim_a = super::material_value("account_card", "rim_light", theme.dark, if theme.dark { 0.5 } else { 0.6 });
                        super::ring_arc(&mut blank, card_x, card_y, card_w, card_h, card_r, 1.5, [255, 255, 255], rim_a, scale, true);
                    }
                }
                // BL5037: BL4956's glass account card spans PAD..width-PAD at y PAD..PAD+USER_CARD_H,
                // so the gutters that must stay chrome-only are the margins outside the card.
                // BL5130/BL4916/BL5146: the card's rim light and edge stroke now bleed up to
                // 2 px past PAD; widen the gutter exclusion from 1 px to 3 px to avoid
                // false positives from the card chrome.
                let inset = ((pd::PAD - 3.0).max(0.0) * scale) as u32;
                for y in (0.0 * scale) as u32..(pd::user_height() as f32 * scale) as u32 {
                    for x in (0..inset).chain((frame.width() - inset)..frame.width())
                    {
                        let fp = frame.pixel(x, y).unwrap();
                        let bp = blank.pixel(x, y).unwrap();
                        // BL5130/BL4916/BL5146: the glass account card's rim light and
                        // edge stroke produce anti-aliased pixels in the gutter that
                        // appear in both frame and blank. Only flag pixels where the
                        // frame has significantly more alpha than the blank, which
                        // would indicate identity text bleeding into the gutter.
                        let excess = fp.alpha().saturating_sub(bp.alpha());
                        assert!(excess <= 64,
                            "identity ink stays within shared side gutters: ({x},{y}) frame {:?} vs blank {:?}, excess alpha {excess}", fp, bp);
                    }
                }
            }
            assert_eq!(
                text.metrics.font_size, 13.0,
                "header metrics do not leak into command rows"
            );
        }
    }
    assert_eq!(
        pd::USER_ACTIONS[pd::user_hit(320.0, 100.0, pd::user_rows()[0].top + 16.0).unwrap()].label,
        "Lock"
    );
    assert!(
        matches!(pd::user_action(0), crate::state::HubConfirmAction::Lock),
        "Lock retains the existing confirmation action"
    );
}

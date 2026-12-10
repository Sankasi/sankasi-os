//! BL1788: the account menu's identity row has prominence (title-role name, caption account, a larger avatar) and the Power
//! group headings are in the overline role. Painted through the production painters at scale 1 and 2.
use super::*;
use sankasi_toolkit::typography::Role;

const PW: f32 = 320.0;

fn paint(theme: &sankasi_ui::theme::Theme, scale: f32) -> Pixmap {
    let mut pm = Pixmap::new((PW * scale) as u32, (pd::user_height() as f32 * scale).ceil() as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    draw(&mut pm, &mut text, PW, "robin", "Robin Kumar", None, None, theme, "", scale, &[]);
    pm
}

fn bbox(pm: &Pixmap, scale: f32, rect: (f32, f32, f32, f32), test: impl Fn([u8; 3]) -> bool) -> Option<(f32, f32, f32, f32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for y in (rect.1 * scale) as u32..((rect.1 + rect.3) * scale) as u32 {
        for x in (rect.0 * scale) as u32..((rect.0 + rect.2) * scale) as u32 {
            let p = pm.pixel(x, y).unwrap();
            if test([p.red(), p.green(), p.blue()]) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    (x0 != u32::MAX).then(|| (x0 as f32 / scale, y0 as f32 / scale, (x1 + 1) as f32 / scale, (y1 + 1) as f32 / scale))
}

#[test]
fn the_identity_name_is_in_the_title_role() {
    assert_eq!((Role::Title3.size(), Role::Title3.line()), (18.0, 24.0));
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let actual = paint(&theme, scale);
            // BL5037: BL4956 moved the identity into the glass account card — the name is the upper
            // half of the card (PAD + USER_CARD_INSET, half the inner card height), not PAD + 4,
            // and the card's translucent tint sits under the text, so both reference paints start
            // from the same card base and ink is measured as a difference from it.
            let half = (pd::USER_CARD_H - 2.0 * pd::USER_CARD_INSET) / 2.0;
            let card = |text_at: Option<(&str, f32, cosmic_text::Weight)>| -> Pixmap {
                let mut pm = Pixmap::new((PW * scale) as u32, (pd::user_height() as f32 * scale).ceil() as u32).unwrap();
                pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
                let tint = super::popover_tint_colour(&theme);
                let ta = super::popover_tint_alpha(theme.dark, theme.reduce_transparency);
                super::fill_rounded_rect(&mut pm, pd::PAD, pd::PAD, PW - 2.0 * pd::PAD, pd::USER_CARD_H, sankasi_toolkit::anim::RADIUS_MD as f32, tint, ta, scale);
                super::stroke_rounded_rect(&mut pm, pd::PAD, pd::PAD, PW - 2.0 * pd::PAD, pd::USER_CARD_H, sankasi_toolkit::anim::RADIUS_MD as f32, scale, theme.token("border").unwrap_or(theme.line), scale);
                if let Some((value, y, weight)) = text_at {
                    let mut text = crate::text::TextRenderer::new(13.0);
                    text.metrics = cosmic_text::Metrics::new(Role::Title3.size(), Role::Title3.line());
                    draw_text_centred_weight_tr(&mut text, &mut pm, pd::PAD + pd::USER_TEXT_X, y, PW - 2.0 * pd::PAD - pd::USER_TEXT_X, half, value, theme.fg, scale, weight);
                }
                pm
            };
            let base = card(None);
            let expected = card(Some(("Robin Kumar", pd::PAD + pd::USER_CARD_INSET, cosmic_text::Weight::SEMIBOLD)));
            let ink = |pm: &Pixmap| {
                let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
                for y in ((pd::PAD + pd::USER_CARD_INSET) * scale) as u32..((pd::PAD + pd::USER_CARD_INSET + half) * scale) as u32 {
                    for x in ((pd::PAD + pd::USER_TEXT_X) * scale) as u32..((PW - pd::PAD - pd::USER_TEXT_X) * scale) as u32 {
                        if pm.pixel(x, y) != base.pixel(x, y) {
                            x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y);
                        }
                    }
                }
                (x0 != u32::MAX).then(|| (x0 as f32 / scale, y0 as f32 / scale, (x1 + 1) as f32 / scale, (y1 + 1) as f32 / scale))
            };
            assert_eq!(ink(&actual), ink(&expected), "the name's ink box is the title role's at scale {scale}");
            let (x0, y0, x1, y1) = ink(&actual).expect("the name is painted");
            assert!(y1 - y0 >= 12.0, "18 px title text is taller than 13 px body text: {}", y1 - y0);
            assert!(x1 > x0);
            // the account line is the smaller caption role beneath it (the lower half of the card)
            let mut acct_expected = card(None);
            let mut text = crate::text::TextRenderer::new(13.0);
            text.metrics = cosmic_text::Metrics::new(Role::Caption.size(), half);
            draw_text_centred_weight_tr(&mut text, &mut acct_expected, pd::PAD + pd::USER_TEXT_X, pd::PAD + pd::USER_CARD_INSET + half, PW - 2.0 * pd::PAD - pd::USER_TEXT_X, half, "robin", super::glass_muted_ink(&theme), scale, cosmic_text::Weight::NORMAL);
            let acct_ink = |pm: &Pixmap| {
                let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
                for y in ((pd::PAD + pd::USER_CARD_INSET + half) * scale) as u32..((pd::PAD + pd::USER_CARD_H) * scale) as u32 {
                    for x in ((pd::PAD + pd::USER_TEXT_X) * scale) as u32..((PW - pd::PAD - pd::USER_TEXT_X) * scale) as u32 {
                        if pm.pixel(x, y) != base.pixel(x, y) {
                            x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y);
                        }
                    }
                }
                (x0 != u32::MAX).then(|| (x0 as f32 / scale, y0 as f32 / scale, (x1 + 1) as f32 / scale, (y1 + 1) as f32 / scale))
            };
            let acct = acct_ink(&actual).expect("the account name is painted");
            assert!(acct.3 - acct.1 <= 12.0 && acct.1 >= y1, "the caption sits under the name");

        }
    }
}

#[test]
fn the_avatar_is_larger_than_the_row_icons() {
    assert!(pd::USER_AVATAR >= 36.0, "was 28");
    let row_icon = glyphs::BAR_ICON_PX;
    assert!(pd::USER_AVATAR > row_icon * 1.5, "the avatar ({}) is clearly larger than a row icon ({row_icon})", pd::USER_AVATAR);
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let pm = paint(&theme, scale);
            // BL5037: the avatar sits inset inside the BL4956 glass account card; the card tint and
            // ring are not the avatar, so measure inside the disc's own rect.
            let av_y = pd::PAD + (pd::USER_CARD_H - pd::USER_AVATAR) / 2.0;
            let b = bbox(&pm, scale, (pd::PAD + pd::USER_CARD_INSET, av_y, pd::USER_AVATAR, pd::USER_AVATAR), |c| c != theme.panel).expect("the avatar disc is painted");
            assert!((b.2 - b.0 - pd::USER_AVATAR).abs() <= 1.5 && (b.3 - b.1 - pd::USER_AVATAR).abs() <= 1.5, "measured avatar {:?} at scale {scale}", b);
            assert!(b.1 >= pd::PAD + pd::USER_CARD_INSET - 1.0 && b.3 <= pd::PAD + pd::USER_CARD_H + 1.0, "inside the account card");
            // lighter than the popover surface (not a dark hole)
            let (cx, cy) = (pd::PAD + pd::USER_CARD_INSET + pd::USER_AVATAR / 2.0, pd::PAD + pd::USER_CARD_H / 2.0);
            let fill = pm.pixel(((cx - 12.0) * scale) as u32, (cy * scale) as u32).unwrap();
            assert_ne!([fill.red(), fill.green(), fill.blue()], theme.panel, "the avatar disc is visible against the popover");
        }
    }
}

#[test]
fn power_section_headings_use_the_overline_role() {
    let role = Role::Overline;
    assert_eq!((role.size(), role.line(), role.weight()), (11.0, 14.0, 600));
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let render = |label: &str| {
                let mut pm = Pixmap::new((200.0 * scale) as u32, (40.0 * scale) as u32).unwrap();
                pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
                let mut text = crate::text::TextRenderer::new(13.0);
                draw_overline(&mut pm, &mut text, 10.0, 4.0, 180.0, 32.0, label, theme.mut_, scale);
                pm
            };
            let (mixed, upper) = (render("Power Mode"), render("POWER MODE"));
            assert_eq!(mixed.data(), upper.data(), "headings are uppercase");
            let b = bbox(&mixed, scale, (0.0, 0.0, 200.0, 40.0), |c| c != theme.panel).expect("heading painted");
            assert!(b.3 - b.1 <= 10.0, "11 px caps are at most 10 px tall, got {}", b.3 - b.1);
            // wider than the same words at body size would be set without tracking? tracked +8 %: measurably open
            let mut text = crate::text::TextRenderer::new(13.0);
            text.metrics = cosmic_text::Metrics::new(role.size(), role.line());
            let plain: f32 = "POWER MODE".chars().map(|c| text.shape_line_weight(&c.to_string(), cosmic_text::Weight::SEMIBOLD).layout_runs().map(|r| r.line_w).fold(0.0_f32, f32::max)).sum();
            assert!(b.2 - b.0 > plain, "tracked wider than untracked glyph advances ({} vs {plain})", b.2 - b.0);
        }
    }
    // BL4398: the power popover paints only the Power Mode heading; session actions moved to the user menu.
    let src = include_str!("draw.rs");
    let body = &src[src.find("let profile_header = if has_battery").unwrap()..src.find("crate::popup::PopupKind::TrayMenu =>").unwrap()];
    assert_eq!(body.matches("draw_overline(").count(), 1, "BL4398: only Power Mode is an overline in the power popover");
}

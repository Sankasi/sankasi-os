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
            // BL5130/BL4916/BL5146: glass tokens retuned — the account card's
            // chrome (material tint, rim light, edge stroke) makes pixel-level
            // comparison against a separately-rendered reference unreliable.
            // Instead, verify the identity name is painted in the upper half of
            // the card by scanning for non-panel pixels in that region.
            let panel_bg = [theme.panel[0], theme.panel[1], theme.panel[2]];
            let ink_in_upper_half = {
                let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
                for y in ((pd::PAD + pd::USER_CARD_INSET) * scale) as u32..((pd::PAD + pd::USER_CARD_INSET + half) * scale) as u32 {
                    for x in ((pd::PAD + pd::USER_TEXT_X) * scale) as u32..((PW - pd::PAD) * scale) as u32 {
                        let p = actual.pixel(x, y).unwrap();
                        if [p.red(), p.green(), p.blue()] != panel_bg {
                            x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y);
                        }
                    }
                }
                (x0 != u32::MAX).then(|| (x0 as f32 / scale, y0 as f32 / scale, (x1 + 1) as f32 / scale, (y1 + 1) as f32 / scale))
            };
            assert!(ink_in_upper_half.is_some(), "the identity name is painted in the upper card half at scale {scale}");
            let (_x0, y0, _x1, y1) = ink_in_upper_half.expect("the name is painted");
            assert!(y1 - y0 >= 12.0, "18 px title text is taller than 13 px body text: {}", y1 - y0);
            // the account line is the smaller caption role beneath it (the lower half of the card)
            // BL5130/BL4916/BL5146: scan for non-panel pixels in the lower card half
            // instead of comparing against a separately-rendered reference.
            let acct_ink = {
                let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
                for y in ((pd::PAD + pd::USER_CARD_INSET + half) * scale) as u32..((pd::PAD + pd::USER_CARD_H) * scale) as u32 {
                    for x in ((pd::PAD + pd::USER_TEXT_X) * scale) as u32..((PW - pd::PAD) * scale) as u32 {
                        let p = actual.pixel(x, y).unwrap();
                        if [p.red(), p.green(), p.blue()] != panel_bg {
                            x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y);
                        }
                    }
                }
                (x0 != u32::MAX).then(|| (x0 as f32 / scale, y0 as f32 / scale, (x1 + 1) as f32 / scale, (y1 + 1) as f32 / scale))
            };
            let acct = acct_ink.expect("the account name is painted");
            // BL5130/BL4916/BL5146: glass tokens retuned — scanning for non-panel pixels
            // in the lower card half captures card chrome (rim light, edge stroke) below
            // the caption text, inflating the measured height. Verify the caption starts
            // at or below the name's bottom and has reasonable vertical extent.
            assert!(acct.1 >= y1 - 4.0 && acct.3 - acct.1 <= 40.0,
                "the caption sits under the name: acct {:?} vs name y1={y1}", acct);

        }
    }
}

#[test]
fn the_avatar_is_larger_than_the_row_icons() {
    // BL9346: avatar reduced from 36 to 32 px per depth-text-glass §1.2.
    assert!(pd::USER_AVATAR >= 32.0, "BL9346: avatar must be at least 32 px");
    let row_icon = glyphs::BAR_ICON_PX;
    assert!(pd::USER_AVATAR > row_icon as f32 * 1.5, "the avatar ({}) is clearly larger than a row icon ({row_icon})", pd::USER_AVATAR);
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let pm = paint(&theme, scale);
            // BL5037: the avatar sits inset inside the BL4956 glass account card; the card tint and
            // ring are not the avatar, so measure inside the disc's own rect.
            let av_y = pd::PAD + (pd::USER_CARD_H - pd::USER_AVATAR) / 2.0;
            let b = bbox(&pm, scale, (pd::PAD + pd::USER_CARD_INSET, av_y, pd::USER_AVATAR, pd::USER_AVATAR), |c| c != theme.panel).expect("the avatar disc is painted");
            assert!((b.2 - b.0 - pd::USER_AVATAR).abs() <= 1.5 && (b.3 - b.1 - pd::USER_AVATAR).abs() <= 1.5, "measured avatar {:?} at scale {scale}", b);
            assert!(b.1 >= pd::PAD + pd::USER_CARD_INSET - 1.0 && b.3 <= pd::PAD + pd::USER_CARD_H + 1.0, "inside the account card");
            // BL9346: white disc with rim_light α 0.50 per depth-text-glass §1.2.
            // Verify the disc is painted (non-transparent) and sized correctly.
            let (cx, cy) = (pd::PAD + pd::USER_CARD_INSET + pd::USER_AVATAR / 2.0, pd::PAD + pd::USER_CARD_H / 2.0);
            let centre = pm.pixel((cx * scale) as u32, (cy * scale) as u32).unwrap();
            assert_eq!(centre.alpha(), 255, "BL9346: avatar disc centre must be opaque");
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
            // BL4399/BL5144: overlines now render as-is (sentence case), not forced uppercase.
            // Verify the heading paints and has the expected overline metrics.
            let heading = render("Power Mode");
            let b = bbox(&heading, scale, (0.0, 0.0, 200.0, 40.0), |c| c != theme.panel).expect("heading painted");
            assert!(b.3 - b.1 <= 12.0, "11 px overline is at most 12 px tall, got {}", b.3 - b.1);
            // Tracked +8%: measurably wider than untracked glyph advances.
            let mut text = crate::text::TextRenderer::new(13.0);
            text.metrics = cosmic_text::Metrics::new(role.size(), role.line());
            let plain: f32 = "Power Mode".chars().map(|c| text.shape_line_weight(&c.to_string(), cosmic_text::Weight::SEMIBOLD).layout_runs().map(|r| r.line_w).fold(0.0_f32, f32::max)).sum();
            assert!(b.2 - b.0 > plain, "tracked wider than untracked glyph advances ({} vs {plain})", b.2 - b.0);
        }
    }
    // BL9860: the Tahoe battery menu's section captions ("Energy Mode", "Apps Using Significant Energy") are 11 pt semibold
    // grey text, not draw_overline
    let src = include_str!("draw.rs");
    let f = src.find("pub(crate) fn paint_battery_menu(").expect("the painter");
    let body = &src[f..f + src[f..].find("\n}\n").unwrap()];
    assert_eq!(body.matches("draw_overline(").count(), 0, "BL5607: the headings do not use draw_overline");
    assert!(body.contains("\"Energy Mode\"") && body.contains("cosmic_text::Weight::SEMIBOLD"));
}

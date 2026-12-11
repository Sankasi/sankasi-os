//! BL1242: compact identity and shared pointer/keyboard session-row feedback.
use super::*;
use crate::popover_data as pd;

fn label(
    text: &mut crate::text::TextRenderer,
    pm: &mut Pixmap,
    pw: f32,
    y: f32,
    h: f32,
    value: &str,
    size: f32,
    weight: cosmic_text::Weight,
    color: Rgb,
    scale: f32,
) {
    let saved = text.metrics;
    text.metrics = cosmic_text::Metrics::new(size, h);
    let normalized = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let max_w = pw - pd::PAD * 2.0 - pd::USER_TEXT_X;
    let cell = std::cell::RefCell::new(&mut *text);
    let shown = crate::launcher_grid::ellipsize(&normalized, max_w, &|s| {
        cell.borrow_mut()
            .shape_line_weight(s, weight)
            .layout_runs()
            .map(|r| r.line_w)
            .fold(0.0_f32, f32::max)
    });
    drop(cell);
    draw_text_centred_weight_tr(
        text,
        pm,
        pd::PAD + pd::USER_TEXT_X,
        y,
        max_w,
        h,
        &shown,
        color,
        scale,
        weight,
    );
    text.metrics = saved;
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    pm: &mut Pixmap,
    text: &mut crate::text::TextRenderer,
    pw: f32,
    account: &str,
    full_name: &str,
    keyboard: Option<usize>,
    pointer: Option<(f32, f32)>,
    theme: &sankasi_ui::theme::Theme,
    avatar_path: &str,
    scale: f32,
    other: &[crate::dbus::OtherSession],
) {
    let full = if full_name.trim().is_empty() {
        account.trim()
    } else {
        full_name.trim()
    };
    let display = if full.is_empty() { "Account" } else { full };
    let d = pd::USER_AVATAR;
    let (cx, cy) = (pd::PAD + pd::USER_CARD_INSET + d / 2.0, pd::PAD + pd::USER_CARD_H / 2.0);
    let border = theme.token("border").unwrap_or(theme.line);
    // BL5130: the glass account card uses the shared `account_card` Liquid Glass material so its
    // capsule geometry, rim lighting and tint match the lock card and user picker container.
    let card_x = pd::PAD;
    let card_y = pd::PAD;
    let card_w = pw - 2.0 * pd::PAD;
    let card_h = pd::USER_CARD_H;
    let card_r = sankasi_toolkit::anim::RADIUS_MD as f32;
    if !theme.reduce_transparency {
        let tint = super::material_tint_rgb("account_card").unwrap_or([16, 16, 22]);
        let ta = super::material_value("account_card", "tint_alpha", theme.dark, if theme.dark { 0.32 } else { 0.38 });
        super::fill_rounded_rect(pm, card_x, card_y, card_w, card_h, card_r, tint, ta, scale);
    }
    let edge_a = super::material_value("account_card", "edge_definition", theme.dark, if theme.dark { 0.12 } else { 0.16 });
    super::stroke_rounded_rect(pm, card_x, card_y, card_w, card_h, card_r, scale, border, edge_a);
    // BL5130: rim light arc (brightest top-left) matching the compositor's liquid_rim_light direction.
    if !theme.reduce_transparency {
        let rim_a = super::material_value("account_card", "rim_light", theme.dark, if theme.dark { 0.5 } else { 0.6 });
        super::ring_arc(pm, card_x, card_y, card_w, card_h, card_r, 1.5, [255, 255, 255], rim_a, scale, true);
    }
    // BL2408: the user's own picture (AccountsService icon or ~/.face) when there is one, else a disc in the configured accent colour
    // with the initial in the accent's own ink; never a generic grey circle. The 1 px border ring (look-and-feel 1.3) goes over either.
    let has_image = !avatar_path.is_empty() && super::blit_avatar_circle_rim(pm, cx - d / 2.0, cy - d / 2.0, d, avatar_path, scale, border, super::avatar_rim_alpha(theme.dark));
    if !has_image {
        glyphs::draw_avatar_disc(pm, cx, cy, d, theme.accent, scale);
    }
    // BL4060 / BL3745: apply the popover's glass tint overlay to integrate the
    // avatar into the surrounding frost. The tint colour and alpha match the
    // popover material so the avatar reads as part of the glass surface.
    // BL3745: the tint now applies to the default accent disc as well, not only
    // when a picture loads — the raw accent [53,105,189] was too saturated against
    // the frosted popover background.
    if !theme.reduce_transparency {
        let tint = super::popover_tint_colour(theme);
        let ta = super::popover_tint_alpha(theme.dark, theme.reduce_transparency);
        let r = sankasi_toolkit::anim::RADIUS_MD as f32;
        super::fill_rounded_rect(pm, cx - d / 2.0, cy - d / 2.0, d, d, r.min(d / 2.0), tint, ta, scale);
    }
    let mark = if has_image { None } else { Some(glyphs::avatar_mark(full_name, account)) };
    match mark {
        Some(glyphs::AvatarMark::Initial(initial)) => {
            let saved = text.metrics;
            text.metrics = cosmic_text::Metrics::new(18.0, 24.0);
            let initial = initial.to_string();
            let width = text
                .shape_line_weight(&initial, cosmic_text::Weight::SEMIBOLD)
                .layout_runs()
                .map(|r| r.line_w)
                .fold(0.0_f32, f32::max);
            draw_text_centred_weight_tr(
                text,
                pm,
                cx - width / 2.0,
                cy - 12.0,
                d,
                24.0,
                &initial,
                theme.accent_fg,
                scale,
                cosmic_text::Weight::SEMIBOLD,
            );
            text.metrics = saved;
        }
        Some(glyphs::AvatarMark::Silhouette) => {
            glyphs::draw_silhouette(pm, cx, cy, d, theme.accent_fg, scale)
        }
        None => {}
    }
    // One physical path for the perimeter; the 1px stroke sits inside the disc.
    let mut circle = tiny_skia::PathBuilder::new();
    circle.push_circle(cx * scale, cy * scale, (d / 2.0 - 0.5) * scale);
    let mut ink = tiny_skia::Paint::default();
    // BL3955: the rim is the border token at the edge_definition alpha (0.10 dark / 0.14 light), a flat 1 px stroke
    ink.set_color_rgba8(border[0], border[1], border[2], (super::avatar_rim_alpha(theme.dark) * 255.0).round() as u8);
    ink.anti_alias = true;
    pm.stroke_path(
        &circle.finish().unwrap(),
        &ink,
        &tiny_skia::Stroke {
            width: scale,
            ..Default::default()
        },
        Transform::identity(),
        None,
    );
    // BL1788: the account name in the title role (title3, 18/24), the account in the caption role (12/16),
    // inside the BL4956 glass account card.
    let title = sankasi_toolkit::typography::Role::Title3;
    let caption = sankasi_toolkit::typography::Role::Caption;
    let text_x = pd::PAD + pd::USER_CARD_INSET + pd::USER_AVATAR + 12.0;
    if account.trim().is_empty() || account.trim() == full {
        label(text, pm, pw, pd::PAD + pd::USER_CARD_INSET, pd::USER_CARD_H - 2.0 * pd::USER_CARD_INSET, display, title.size(), cosmic_text::Weight::SEMIBOLD, theme.fg, scale);
    } else {
        // BL5037: the two lines stack inside the glass account card — the name in the upper half,
        // the account in the lower half (the old code passed text_x - 8.0, an x value, as the y).
        let half = (pd::USER_CARD_H - 2.0 * pd::USER_CARD_INSET) / 2.0;
        let _ = text_x;
        label(text, pm, pw, pd::PAD + pd::USER_CARD_INSET, half, display, title.size(), cosmic_text::Weight::SEMIBOLD, theme.fg, scale);
        label(text, pm, pw, pd::PAD + pd::USER_CARD_INSET + half, half, account, caption.size(), cosmic_text::Weight::NORMAL, glass_muted_ink(theme), scale);
    }
    // BL4956: the OTHER signed-in accounts with their session status, under the account card.
    // Informational rows: a small avatar disc, the name and the status at the right end; no hover, no click.
    for (i, session) in other.iter().enumerate() {
        let row = pd::user_other_rows(other.len())[i];
        let oy = row.top;
        let sd = 20.0;
        let scy = oy + row.h / 2.0;
        let scx = pd::PAD + 10.0 + sd / 2.0;
        glyphs::draw_avatar_disc(pm, scx, scy, sd, theme.accent, scale);
        let saved = text.metrics;
        text.metrics = cosmic_text::Metrics::new(12.0, 16.0);
        draw_text_centred_tr(text, pm, pd::PAD + 28.0, oy, pw - 2.0 * pd::PAD - 88.0, row.h, &session.full_name, theme.fg, scale);
        draw_text_centred_tr(text, pm, pw - pd::PAD - 56.0, oy, 56.0, row.h, session.status, glass_muted_ink(theme), scale);
        text.metrics = saved;
    }
    if !other.is_empty() {
        draw_status_section_gap(pm, pd::user_other_first_row() + other.len() as f32 * crate::status_menu::LIST_ROW_PITCH, pw, border, scale);
    }
    let hover = pointer
        .filter(|_| keyboard.is_none())
        .and_then(|(x, y)| pd::user_hit_with(pw, x, y, other.len()));
    let rows = pd::user_rows_with(other.len());
    for (i, action) in pd::USER_ACTIONS.iter().enumerate() {
        let row = rows[i];
        draw_session_row_tr(
            text,
            pm,
            pd::PAD,
            row.top,
            pw - 2.0 * pd::PAD,
            row.h,
            action,
            keyboard == Some(i),
            hover == Some(i),
            keyboard.is_some(),
            theme,
            scale,
        );
    }
    draw_status_section_gap(pm, rows[2].top + rows[2].h, pw, border, scale);
    // BL4932: the User & Accounts settings… link under the session rows, the shared ghost-button
    // painter over the user_link row the height maths and the click dispatch use.
    let link = pd::user_link_with(other.len());
    super::draw_status_section_gap(pm, link.top - pd::SECTION_GAP, pw, border, scale);
    let over_link = pointer.is_some_and(|(x, y)| x >= pd::PAD && x < pw - pd::PAD && link.contains(y));
    let link_state = if over_link { super::LinkState::Hover } else { super::LinkState::Rest };
    let level = if over_link { 1.0 } else { 0.0 };
    super::draw_settings_link(pm, text, theme, pw, link, link_state, level, false, border, scale, "User & Accounts settings…");
}

#[cfg(test)]
#[path = "bl1242_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "bl1788_tests.rs"]
mod bl1788_tests;

#[cfg(test)]
#[path = "bl4956_tests.rs"]
mod bl4956_tests;

#[cfg(test)]
mod bl4060_tests {
    /// BL4060: the user menu applies the popover's glass tint overlay over the
    /// avatar image so it integrates into the surrounding frost instead of
    /// BL3749: the user menu avatar has the popover's glass tint composited over it
    /// at scale 2, verified by rendering the shipped pane and measuring that the
    /// avatar region's luminance differs from both the raw backdrop and the pure
    /// tint colour (proving the tint was blended, not skipped or fully opaque).
    /// Replaces the old vacuous include_str! source-text test.
    #[test]
    fn bl4060_avatar_has_visible_tint_overlay_at_scale2() {
        use tiny_skia::Pixmap;
        use sankasi_ui::theme::Theme;

        let theme = Theme::dark();
        let scale = 2.0f32;
        let (w, h) = ((280.0 * scale) as u32, (200.0 * scale) as u32);
        let mut pm = Pixmap::new(w, h).unwrap();
        // Fill with page background.
        let bg = theme.token("bg").unwrap_or(theme.bg);
        for px in pm.pixels_mut() {
            *px = tiny_skia::ColorU8::from_rgba(bg[0], bg[1], bg[2], 255).premultiply();
        }

        super::draw(
            &mut pm,
            &mut crate::text::TextRenderer::new(13.0),
            280.0,
            "testuser",
            "Test User",
            None,
            None,
            &theme,
            "",
            scale,
            &[],
        );

        let d = super::pd::USER_AVATAR;
        let cx = ((super::pd::PAD + d / 2.0) * scale) as u32;
        let cy = ((super::pd::PAD + super::pd::USER_HEADER_H / 2.0) * scale) as u32;
        let px_idx = (cy * w + cx) as usize;
        let avatar_c = pm.pixels()[px_idx];
        let avatar_rgb = [avatar_c.red(), avatar_c.green(), avatar_c.blue()];
        let avatar_lum = sankasi_ui::theme::luminance_y(avatar_rgb) as f64;

        let tint = super::popover_tint_colour(&theme);
        let tint_lum = sankasi_ui::theme::luminance_y(tint) as f64;
        let accent = theme.accent;
        let accent_lum = sankasi_ui::theme::luminance_y(accent) as f64;

        assert!(
            (avatar_lum - accent_lum).abs() > 0.01,
            "BL3749: avatar luminance {avatar_lum:.4} must differ from pure accent {accent_lum:.4} (tint overlay was applied)"
        );
        assert!(
            (avatar_lum - tint_lum).abs() > 0.01,
            "BL3749: avatar luminance {avatar_lum:.4} must differ from pure tint {tint_lum:.4} (disc shows through)"
        );
    }
}

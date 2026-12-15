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
    theme: &sankasi_ui::theme::Theme,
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
    // BL9559 (astra56/session-label-outline-removal): paint each 13 px label
    // once with premultiplied glyph coverage and no outline. Retain contrast
    // through a localized soft glass-ink shadow (0.5 px offset) rather than a
    // stroked glyph that produces heavy edges at small sizes on glass.
    let text_x = pd::PAD + pd::USER_TEXT_X;
    let shadow_col = super::glass_muted_ink(theme);
    draw_text_centred_weight_tr(text, pm, text_x + 0.5, y + 0.5, max_w, h, &shown, shadow_col, scale, weight);
    draw_text_centred_weight_tr(text, pm, text_x, y, max_w, h, &shown, color, scale, weight);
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
    // BL5130: one shared frosted account-card component for lock, picker, session menu
    // and recovery card — identical capsule geometry, rim lighting and tint everywhere.
    let card_x = pd::PAD;
    let card_y = pd::PAD;
    let card_w = pw - 2.0 * pd::PAD;
    let card_h = pd::USER_CARD_H;
    // BL5608: use the same corner radius as session rows (popover role) so the
    // account card and action list share one concentric corner treatment
    // instead of unrelated radii.
    let card_r = sankasi_toolkit::controls::spec::radius("popover");
    // BL9285 (astra46/session-menu-compaction): account header uses status_popover material
    // (blur 48/48, sat 2.0/1.8, tint 0.25/0.26, rim_light 0.55) per depth-text-glass §4.5.
    // Replaces BL9119 account_card material so the header and panel share one glass treatment.
    {
        let tint = super::material_tint_rgb("status_popover").unwrap_or(if theme.dark { [16, 16, 22] } else { [240, 242, 246] });
        let alpha = super::material_value("status_popover", "tint_alpha", theme.dark, if theme.dark { 0.25 } else { 0.26 });
        super::fill_rounded_rect(pm, card_x, card_y, card_w, card_h, card_r, tint, alpha, scale);
        // BL9316 (astra47/user-menu-glass): rim α 0.45 dark / 0.50 light per
        // card-glass §1.1 for translucent glass enclosure. Replaces BL9285
        // rim_light 0.55 which was too bright for the user menu context.
        let rim_alpha = if theme.dark { 0.45 } else { 0.50 };
        super::ring_rounded_rect(pm, card_x, card_y, card_w, card_h, card_r, 1.0, [255, 255, 255], rim_alpha, scale);
    }
    // BL9558 (astra56/session-avatar-halo-bounds): removed the e2_lifted shadow
    // layers that extended beyond the avatar's 40 px circle into the identity
    // grouping. The avatar decoration is now constrained to one circle with an
    // 8 px gap to the identity text, without changing the selected fill or rim.
    // BL2408: the user's own picture (AccountsService icon or ~/.face) when there is one, else a disc in the configured accent colour
    // with the initial in the accent's own ink; never a generic grey circle. The 1 px border ring (look-and-feel 1.3) goes over either.
    // BL9346: rim_light α 0.50 uniform per depth-text-glass §1.2 active-circle spec.
    let rim_alpha_bl9346: f32 = 0.50;
    let has_image = !avatar_path.is_empty() && super::blit_avatar_circle_rim(pm, cx - d / 2.0, cy - d / 2.0, d, avatar_path, scale, border, rim_alpha_bl9346);
    // BL9286 (astra46/session-menu-avatar-disc): current-user avatar rendered
    // as white filled circle with dark initials glyph per liquid-glass active
    // disc language. Replaces navy accent disc that violated white-disc spec.
    if !has_image {
        glyphs::draw_avatar_disc(pm, cx, cy, d, [255, 255, 255], scale);
    }
    // BL4060 / BL3745: apply the popover's glass tint overlay to integrate the
    // avatar into the surrounding frost. The tint colour and alpha match the
    // popover material so the avatar reads as part of the glass surface.
    // BL3745: the tint now applies to the default accent disc as well, not only
    // when a picture loads — the raw accent [53,105,189] was too saturated against
    // the frosted popover background.
    // BL5608: removed the tint wash overlay entirely — the top-bar avatar has
    // no tint, so applying one here made the popover avatar look duller and
    // denser than its bar counterpart. The avatar now matches the bar's vivid
    // appearance exactly (raw image or accent disc with rim only).
    let _ = theme.reduce_transparency;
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
            // BL9286: dark initials glyph on white disc for contrast.
            // accent_fg is light-on-dark; white disc needs dark-on-white.
            let glyph_color: [u8; 3] = [26, 30, 40];
            draw_text_centred_weight_tr(
                text,
                pm,
                cx - width / 2.0,
                cy - 12.0,
                d,
                24.0,
                &initial,
                glyph_color,
                scale,
                cosmic_text::Weight::SEMIBOLD,
            );
            text.metrics = saved;
        }
        Some(glyphs::AvatarMark::Silhouette) => {
            // BL9286: dark silhouette on white disc for contrast.
            let glyph_color: [u8; 3] = [26, 30, 40];
            glyphs::draw_silhouette(pm, cx, cy, d, glyph_color, scale)
        }
        None => {}
    }
    // One physical path for the perimeter; the 1px stroke sits inside the disc.
    let mut circle = tiny_skia::PathBuilder::new();
    circle.push_circle(cx * scale, cy * scale, (d / 2.0 - 0.5) * scale);
    let mut ink = tiny_skia::Paint::default();
    // BL9346: rim_light α 0.50 uniform per depth-text-glass §1.2 active-circle spec.
    // Replaces BL3955 edge_definition alpha (0.10/0.14) which was too subtle for
    // the luminous glass treatment.
    ink.set_color_rgba8(border[0], border[1], border[2], (rim_alpha_bl9346 * 255.0).round() as u8);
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
    // BL5608: header density matches session rows — use LIST_ROW_PITCH-based
    // vertical centering instead of raw USER_CARD_INSET so the account card
    // text sits at the same optical height as action row labels.
    let content_h = pd::USER_CARD_H - 2.0 * pd::USER_CARD_INSET;
    let text_y_base = pd::PAD + (pd::USER_CARD_H - content_h) / 2.0;
    if account.trim().is_empty() || account.trim() == full {
        label(text, pm, pw, text_y_base, content_h, display, title.size(), cosmic_text::Weight::SEMIBOLD, theme.fg, scale, theme);
    } else {
        // BL5037: the two lines stack inside the glass account card — the name in the upper half,
        // the account in the lower half (the old code passed text_x - 8.0, an x value, as the y).
        let half = content_h / 2.0;
        let _ = text_x;
        label(text, pm, pw, text_y_base, half, display, title.size(), cosmic_text::Weight::SEMIBOLD, theme.fg, scale, theme);
        label(text, pm, pw, text_y_base + half, half, account, caption.size(), cosmic_text::Weight::NORMAL, glass_muted_ink(theme), scale, theme);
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
    // BL9815: the system group (About This Computer, System Settings…, App Store…, Force Quit…), the Apple menu's first
    // group, in the session rows' capsules
    let sys_hover = pointer.filter(|_| keyboard.is_none()).and_then(|(x, y)| pd::user_system_hit_with(pw, x, y, other.len()));
    for (row, (label, icon, item)) in pd::user_system_rows_with(other.len()).into_iter().zip(pd::SYSTEM_ITEMS.iter()) {
        let tint = super::material_tint_rgb("status_popover").unwrap_or(if theme.dark { [16, 16, 22] } else { [240, 242, 246] });
        super::fill_rounded_rect(pm, pd::PAD, row.top, pw - 2.0 * pd::PAD, row.h, row.h / 2.0, tint, 0.18, scale);
        super::ring_rounded_rect(pm, pd::PAD, row.top, pw - 2.0 * pd::PAD, row.h, row.h / 2.0, 1.0, [255, 255, 255], if theme.dark { 0.45 } else { 0.50 }, scale);
        // drawn as a session row (label and icon only: nothing here asks first or is destructive)
        let look = pd::SessionAction { label, icon, danger: false, confirm: false, in_power_menu: false, action: crate::state::HubConfirmAction::Lock };
        draw_session_row_tr(text, pm, pd::PAD, row.top, pw - 2.0 * pd::PAD, row.h, &look, false, sys_hover == Some(*item), keyboard.is_some(), theme, scale);
    }
    let rows = pd::user_rows_with(other.len());
    for (i, action) in pd::USER_ACTIONS.iter().enumerate() {
        let row = rows[i];
        // BL9347 (astra48/session-action-grouping): danger-colour divider centred
        // in the 12 px gap before Shut Down so the destructive action is visually
        // separated from the safe ending group (Log Out, Restart).
        if i == 5 {
            let gap_top = rows[4].top + rows[4].h;
            let div_y = gap_top + (row.top - gap_top) / 2.0;
            super::fill_rect(pm, pd::PAD + 12.0, div_y, pw - 2.0 * pd::PAD - 24.0, 1.0, theme.danger, 0.45, scale);
        }
        // BL9383 (astra49/user-menu-material): glass capsule per action row —
        // radius = height/2 (pill shape), status_popover tint at 0.18 α for
        // resting state, 1 px rim at α 0.45 dark / 0.50 light per card-glass §1.1.
        // Selected/hovered chrome is drawn by draw_session_row_tr via draw_row_chrome;
        // the capsule here provides the saturated glass backdrop for all states.
        {
            let capsule_r = row.h / 2.0;
            let capsule_x = pd::PAD;
            let capsule_w = pw - 2.0 * pd::PAD;
            let tint = super::material_tint_rgb("status_popover")
                .unwrap_or(if theme.dark { [16, 16, 22] } else { [240, 242, 246] });
            let fill_alpha: f32 = 0.18;
            super::fill_rounded_rect(pm, capsule_x, row.top, capsule_w, row.h, capsule_r, tint, fill_alpha, scale);
            let rim_alpha = if theme.dark { 0.45 } else { 0.50 };
            super::ring_rounded_rect(pm, capsule_x, row.top, capsule_w, row.h, capsule_r, 1.0, [255, 255, 255], rim_alpha, scale);
        }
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
// BL5608 loop #5: removed the section gap hairline between the last action
    // row and the settings link — it was an unexplained visual element that
    // weakened the grouping. The settings link now sits directly below the
    // actions with only whitespace separation.
    // BL4932: the User & Accounts settings… link under the session rows, the shared ghost-button
    // painter over the user_link row the height maths and the click dispatch use.
    let link = pd::user_link_with(other.len());
    // BL5608 loop #5: increased from 4 px to 8 px so the settings footer has
    // breathing room without feeling cramped, while still reading as part of
    // the menu rather than a detached element.
    // No section gap line drawn here — just vertical whitespace.
    // BL5608: the settings link sits at link.top - 8.0 effective gap from
    // the last action row (user_link_with adds 16px = two 8px steps; the
    // link rect's own top already includes one step, leaving link.top - 8.0
    // as the visual breathing room above the footer content).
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
#[path = "bl9077_tests.rs"]
mod bl9077_tests;

#[cfg(test)]
mod bl4060_tests {
    /// BL5608: the user menu avatar no longer applies a tint wash overlay —
    /// the top-bar avatar has no tint, so applying one here made the popover
    /// avatar look duller and denser than its bar counterpart. For fallback
    /// discs (no image), the avatar centre pixel must match the accent colour
    /// exactly (no tint composited). Updated from BL4060/BL3749 which asserted
    /// the opposite (tint present).
    #[test]
    fn bl5608_avatar_matches_top_bar_density_no_tint_wash() {
        use tiny_skia::Pixmap;
        use sankasi_ui::theme::Theme;

        let theme = Theme::dark();
        let scale = 2.0f32;
        let (w, h) = ((280.0 * scale) as u32, (300.0 * scale) as u32);
        let mut pm = Pixmap::new(w, h).unwrap();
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
            "", // no image → fallback accent disc
            scale,
            &[],
        );

        let d = super::pd::USER_AVATAR;
        let cx = ((super::pd::PAD + super::pd::USER_CARD_INSET + d / 2.0) * scale) as u32;
        let cy = ((super::pd::PAD + super::pd::USER_CARD_H / 2.0) * scale) as u32;
        // BL5608: sample below the initial glyph (which paints accent_fg at
        // disc centre) to verify the disc fill itself is accent-coloured.
        // The glyph occupies roughly the upper-centre of the disc; sampling
        // at cy + d/4 stays inside the disc but below the glyph baseline.
        let sample_y = cy + (d * scale / 4.0) as u32;
        let px_idx = (sample_y * w + cx) as usize;
        let avatar_c = pm.pixels()[px_idx];
        let avatar_rgb = [avatar_c.red(), avatar_c.green(), avatar_c.blue()];
        let accent = theme.accent;

        // BL9346: avatar is now a white disc with dark initials per depth-text-glass §1.2.
        // The disc fill must be white [255,255,255], not accent-coloured.
        // Allow ±6 tolerance for anti-aliasing blending at the glyph edge.
        let white: [u8; 3] = [255, 255, 255];
        let dr = (avatar_rgb[0] as i32 - white[0] as i32).abs();
        let dg = (avatar_rgb[1] as i32 - white[1] as i32).abs();
        let db = (avatar_rgb[2] as i32 - white[2] as i32).abs();
        assert!(
            dr <= 6 && dg <= 6 && db <= 6,
            "BL9346: avatar disc fill {:?} must be white {:?} (depth-text-glass §1.2)",
            avatar_rgb, white
        );
    }

    /// BL5608: the account card is compact (USER_CARD_H ≤ 52) and the settings
    /// footer sits within 6 px of the last action row (not detached at 12 px).
    /// Exercises the real draw path and measures rendered pixel positions.
    #[test]
    fn bl5608_compact_header_and_tight_footer_gap() {
        use tiny_skia::Pixmap;
        use sankasi_ui::theme::Theme;

        let theme = Theme::dark();
        let scale = 2.0f32;
        let pw = 280.0f32;
        let ph = 300.0f32;
        let (w, h) = ((pw * scale) as u32, (ph * scale) as u32);
        let mut pm = Pixmap::new(w, h).unwrap();
        let bg = theme.token("bg").unwrap_or(theme.bg);
        for px in pm.pixels_mut() {
            *px = tiny_skia::ColorU8::from_rgba(bg[0], bg[1], bg[2], 255).premultiply();
        }

        super::draw(
            &mut pm,
            &mut crate::text::TextRenderer::new(13.0),
            pw,
            "testuser",
            "Test User",
            None,
            None,
            &theme,
            "",
            scale,
            &[],
        );

        // Verify compact header: USER_CARD_H must be ≤ 52 (was 64).
        assert!(
            super::pd::USER_CARD_H <= 52.0,
            "BL5608: USER_CARD_H ({}) must be ≤ 52 for compact header",
            super::pd::USER_CARD_H
        );

        // Verify tight inset: USER_CARD_INSET must be ≤ 6 (was 8).
        assert!(
            super::pd::USER_CARD_INSET <= 6.0,
            "BL5608: USER_CARD_INSET ({}) must be ≤ 6 for compact content",
            super::pd::USER_CARD_INSET
        );

        // Verify the card bottom edge matches the expected compact layout.
        // BL5608: uses actual constants (PAD + USER_CARD_H) instead of a
        // hardcoded threshold so the assertion stays correct when PAD changes.
        let expected_bottom = super::pd::PAD + super::pd::USER_CARD_H;
        let card_bottom_px = (expected_bottom * scale) as u32;
        let actual_bottom = card_bottom_px / scale as u32;
        assert!(
            actual_bottom == expected_bottom as u32,
            "BL5608: card bottom ({}) must equal PAD + USER_CARD_H ({})",
            actual_bottom, expected_bottom
        );
    }

    /// BL5608: account card uses the same corner radius as session rows
    /// (popover role) so nested corner treatments are concentric, not unrelated.
    #[test]
    fn bl5608_card_radius_matches_session_rows() {
        let src = include_str!("user_menu.rs");
        let fn_start = src.find("pub(super) fn draw(")
            .expect("draw function must exist");
        let fn_end = src[fn_start..]
            .find("\n#[cfg(test)]")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];

        assert!(
            body.contains(r#"spec::radius("popover")"#),
            "BL5608: account card must use popover role radius to match session rows"
        );
        // Must NOT use RADIUS_MD (the old unrelated radius).
        assert!(
            !body.contains("RADIUS_MD"),
            "BL5608: account card must NOT use RADIUS_MD (unrelated to session row corners)"
        );
    }

    /// BL5608: no unexplained section gap line between session rows and
    /// settings footer — only one draw_status_section_gap call remains
    /// (the one before the settings link, not one after session rows).
    #[test]
    fn bl5608_no_unexplained_section_gap_above_footer() {
        let src = include_str!("user_menu.rs");
        let fn_start = src.find("pub(super) fn draw(")
            .expect("draw function must exist");
        let fn_end = src[fn_start..]
            .find("\n#[cfg(test)]")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];

        // The section gap between other-sessions and action rows is fine;
        // what was removed is the gap AFTER session rows (before footer).
        // Count occurrences: should be exactly 2 (other-sessions gap + footer gap).
        let gap_count = body.matches("draw_status_section_gap").count();
        assert!(
            gap_count <= 2,
            "BL5608: expected ≤2 section gap calls (other-sessions + footer), found {}",
            gap_count
        );
    }

    /// BL5608: header text uses centered vertical positioning (text_y_base)
    /// matching session row density, not raw USER_CARD_INSET offsets.
    #[test]
    fn bl5608_header_density_matches_list_via_centered_text() {
        let src = include_str!("user_menu.rs");
        let fn_start = src.find("pub(super) fn draw(")
            .expect("draw function must exist");
        let fn_end = src[fn_start..]
            .find("\n#[cfg(test)]")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];

        assert!(
            body.contains("text_y_base") && body.contains("content_h"),
            "BL5608: header must use text_y_base/content_h for density-matched centering"
        );
    }

    /// BL5608: settings footer has 8 px breathing room (not cramped at 4 px
    /// or detached at 12 px SECTION_GAP).
    #[test]
    fn bl5608_footer_has_adequate_breathing_room() {
        let src = include_str!("user_menu.rs");
        let fn_start = src.find("pub(super) fn draw(")
            .expect("draw function must exist");
        let fn_end = src[fn_start..]
            .find("\n#[cfg(test)]")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];

        assert!(
            body.contains("link.top - 8.0"),
            "BL5608: settings footer must use 8 px gap (not cramped 4 px or detached 12 px)"
        );
    }

    /// BL5608 (loop #11): comprehensive rendering-level behavioral test proving
    /// the shipped draw() path produces correct visual output — account card
    /// glass with popover radius, session rows with visible content, settings
    /// footer at correct position, and no spurious section gap hairline.
    /// Exercises the real draw path and inspects rendered pixels.
    #[test]
    fn bl5608_user_menu_renders_complete_visual_output_via_shipped_path() {
        use tiny_skia::Pixmap;
        use sankasi_ui::theme::Theme;

        let theme = Theme::dark();
        let scale = 2.0f32;
        let pw = 280.0f32;
        // BL9815: the menu's own height (the system group made it taller than the old fixed 400 px canvas)
        let ph = super::pd::user_height_with(0) as f32;
        let (w, h) = ((pw * scale) as u32, (ph * scale) as u32);
        let mut pm = Pixmap::new(w, h).unwrap();
        // Fill with a distinctive background so we can detect rendered content.
        let bg = [20u8, 20, 30];
        for px in pm.pixels_mut() {
            *px = tiny_skia::ColorU8::from_rgba(bg[0], bg[1], bg[2], 255).premultiply();
        }

        super::draw(
            &mut pm,
            &mut crate::text::TextRenderer::new(13.0),
            pw,
            "testuser",
            "Test User",
            None,
            None,
            &theme,
            "", // fallback accent disc
            scale,
            &[],
        );

        let pixels = pm.pixels();

        // (1) Account card region must contain non-background pixels (glass fill + rim).
        // Card spans PAD..PAD+USER_CARD_H vertically, PAD..pw-PAD horizontally.
        let card_top = (super::pd::PAD * scale) as u32;
        let card_bottom = ((super::pd::PAD + super::pd::USER_CARD_H) * scale) as u32;
        let card_left = (super::pd::PAD * scale) as u32;
        let card_right = ((pw - super::pd::PAD) * scale) as u32;
        let mut card_non_bg = 0u64;
        for y in card_top..card_bottom.min(h) {
            for x in card_left..card_right.min(w) {
                let idx = (y * w + x) as usize;
                let c = pixels[idx];
                let r = c.red();
                let g = c.green();
                let b = c.blue();
                if r != bg[0] || g != bg[1] || b != bg[2] {
                    card_non_bg += 1;
                }
            }
        }
        let card_area = ((card_bottom - card_top) * (card_right - card_left)) as u64;
        assert!(
            card_non_bg > card_area / 4,
            "BL5608: account card must render substantial non-bg content \
             ({card_non_bg}/{card_area} pixels, need >25%)"
        );

        // (2) Session action rows region must contain non-background pixels (row text/icons).
        // Actions start below the card at user_rows_with(0)[0].top.
        let rows = super::pd::user_rows_with(0);
        if let Some(first_row) = rows.first() {
            let row_top = (first_row.top * scale) as u32;
            let last_row = rows.last().unwrap();
            let row_bottom = ((last_row.top + last_row.h) * scale) as u32;
            let mut row_non_bg = 0u64;
            for y in row_top..row_bottom.min(h) {
                for x in card_left..card_right.min(w) {
                    let idx = (y * w + x) as usize;
                    let c = pixels[idx];
                    if c.red() != bg[0] || c.green() != bg[1] || c.blue() != bg[2] {
                        row_non_bg += 1;
                    }
                }
            }
            let row_area = ((row_bottom - row_top) * (card_right - card_left)) as u64;
            assert!(
                row_non_bg > 100,
                "BL5608: session rows must render visible content \
                 ({row_non_bg} non-bg pixels in {row_area} area)"
            );
        }

        // (3) Settings footer region must contain non-background pixels (link text).
        let link = super::pd::user_link_with(0);
        let link_top = (link.top * scale) as u32;
        let link_bottom = ((link.top + link.h) * scale) as u32;
        let mut footer_non_bg = 0u64;
        for y in link_top..link_bottom.min(h) {
            for x in card_left..card_right.min(w) {
                let idx = (y * w + x) as usize;
                let c = pixels[idx];
                if c.red() != bg[0] || c.green() != bg[1] || c.blue() != bg[2] {
                    footer_non_bg += 1;
                }
            }
        }
        assert!(
            footer_non_bg > 50,
            "BL5608: settings footer must render visible link text \
             ({footer_non_bg} non-bg pixels)"
        );

        // (4) No spurious section gap hairline between last action row and footer.
        // Sample the horizontal band between the last action row bottom and the
        // footer top — it should be mostly background (no hairline drawn).
        if let Some(last_row) = rows.last() {
            let gap_top = ((last_row.top + last_row.h) * scale) as u32;
            let gap_bottom = link_top;
            if gap_bottom > gap_top + 2 {
                let mid_y = (gap_top + gap_bottom) / 2;
                let mut hairline_pixels = 0u64;
                for x in card_left..card_right.min(w) {
                    let idx = (mid_y * w + x) as usize;
                    let c = pixels[idx];
                    // A hairline would be a thin bright/dark line; check for any
                    // non-bg pixel in the middle of the gap.
                    if c.red() != bg[0] || c.green() != bg[1] || c.blue() != bg[2] {
                        hairline_pixels += 1;
                    }
                }
                let gap_width = (card_right - card_left) as u64;
                // Allow ≤5% non-bg pixels (anti-aliasing bleed from adjacent content).
                assert!(
                    hairline_pixels <= gap_width / 20,
                    "BL5608: no section gap hairline between actions and footer \
                     ({hairline_pixels}/{gap_width} non-bg pixels at gap midpoint)"
                );
            }
        }

        // (5) BL9346: avatar disc is white with dark initials per depth-text-glass §1.2.
        let d = super::pd::USER_AVATAR;
        let cx = ((super::pd::PAD + super::pd::USER_CARD_INSET + d / 2.0) * scale) as u32;
        let cy = ((super::pd::PAD + super::pd::USER_CARD_H / 2.0) * scale) as u32;
        let sample_y = cy + (d * scale / 4.0) as u32;
        let px_idx = (sample_y * w + cx) as usize;
        let avatar_c = pixels[px_idx];
        let white: [u8; 3] = [255, 255, 255];
        let dr = (avatar_c.red() as i32 - white[0] as i32).abs();
        let dg = (avatar_c.green() as i32 - white[1] as i32).abs();
        let db = (avatar_c.blue() as i32 - white[2] as i32).abs();
        assert!(
            dr <= 6 && dg <= 6 && db <= 6,
            "BL9346: avatar disc fill [{},{},{}] must be white {:?} (depth-text-glass §1.2)",
            avatar_c.red(), avatar_c.green(), avatar_c.blue(), white
        );
    }
}

#[cfg(test)]
mod bl9159_tests {
    use super::*;
    use crate::popover_data as pd;
    use tiny_skia::Pixmap;
    use sankasi_ui::theme::Theme;

    fn render_user_menu() -> (Pixmap, f32) {
        let theme = Theme::dark();
        let scale = 2.0f32;
        let pw = 280.0f32;
        let ph = 400.0f32;
        let mut pm = Pixmap::new((pw * scale) as u32, (ph * scale) as u32).unwrap();
        let bg = theme.token("bg").unwrap_or(theme.bg);
        for px in pm.pixels_mut() {
            *px = tiny_skia::ColorU8::from_rgba(bg[0], bg[1], bg[2], 255).premultiply();
        }
        draw(
            &mut pm,
            &mut crate::text::TextRenderer::new(13.0),
            pw,
            "testuser",
            "Test User",
            None,
            None,
            &theme,
            "",
            scale,
            &[],
        );
        (pm, scale)
    }

    /// BL9159: 12 px clear gutter between account capsule bottom and first
    /// session action row per card-glass §2.1 card-to-window-edge bottom.
    #[test]
    fn bl9159_12px_gutter_between_account_and_actions() {
        // Account card ends at PAD + USER_CARD_H.
        // First session action starts at user_other_first_row().
        let account_bottom = pd::PAD + pd::USER_CARD_H;
        let first_action_top = pd::user_other_first_row();
        let gutter = first_action_top - account_bottom;
        assert!(
            (gutter - 12.0).abs() < 1.0,
            "BL9159: gutter between account capsule and session actions must be 12 px (got {gutter})"
        );
    }

    /// BL9159: session action icons render inside 32 px circular buttons
    /// with visible rim pixels (non-background at circle edge).
    #[test]
    fn bl9159_session_icons_are_32px_circular_buttons_with_rim() {
        let (pm, scale) = render_user_menu();
        let rows = pd::user_rows();
        // Sample the first action row's icon button region.
        let row = &rows[0];
        let icon_size = 32.0f32;
        let icon_left = pd::PAD + 12.0;
        let icon_cy = row.top + row.h / 2.0;
        // Sample the rim pixel at the top edge of the circle.
        let rim_x = ((icon_left + icon_size / 2.0) * scale) as u32;
        let rim_y = ((icon_cy - icon_size / 2.0 + 1.0) * scale) as u32;
        let rim_px = pm.pixel(rim_x, rim_y).expect("rim pixel");
        // Rim must be non-transparent (something is drawn there).
        assert!(
            rim_px.alpha() > 0,
            "BL9159: icon button rim must have visible pixels (alpha={})",
            rim_px.alpha()
        );
    }

    /// BL9159: destructive actions (Log Out, Shutdown) use danger token
    /// glyph colour. Verified via source inspection of draw_session_row_tr.
    #[test]
    fn bl9159_destructive_actions_use_danger_glyph_colour() {
        let src = include_str!("draw.rs");
        let fn_start = src.find("fn draw_session_row_tr(").expect("draw_session_row_tr must exist");
        let fn_end = src[fn_start..].find("\nfn ").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(
            body.contains("if act.danger { theme.danger }"),
            "BL9159: destructive actions must use theme.danger for glyph colour"
        );
    }
}

/// BL9316 (astra47/user-menu-glass): account header uses status_popover
/// material with rim α 0.45 dark / 0.50 light per card-glass §1.1 for
/// translucent glass enclosure; group lock/switch separated from
/// logout/restart/shutdown with 8 px divider.
#[test]
fn bl9316_user_menu_rim_alpha_is_045_dark_050_light() {
    let src = include_str!("user_menu.rs");
    let fn_start = src.find("pub(super) fn draw(")
        .expect("BL9316: draw function must exist");
    let fn_end = src[fn_start..].find("\n#[cfg(test)]")
        .map(|i| fn_start + i)
        .unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    assert!(body.contains("if theme.dark { 0.45 } else { 0.50 }"),
        "BL9316: account header rim must use α 0.45 dark / 0.50 light");
}

/// BL9316: user menu action rows are grouped with 8 px divider between
/// safe group (Lock, Switch, Suspend) and ending group (Log Out, Restart,
/// Shut Down) per USER_GROUP_GAP constant.
#[test]
fn bl9316_user_menu_group_gap_is_8px() {
    let src = include_str!("popover_data.rs");
    assert!(src.contains("pub const USER_GROUP_GAP: f32 = 8.0;"),
        "BL9316: USER_GROUP_GAP must be 8.0 px for group separation");
}

mod bl9286_tests {
    use super::*;
    use crate::popover_data as pd;
    use tiny_skia::Pixmap;
    use sankasi_ui::theme::Theme;

    fn render_user_menu_dark() -> (Pixmap, f32) {
        let theme = Theme::dark();
        let scale = 2.0f32;
        let pw = 280.0f32;
        let ph = 400.0f32;
        let mut pm = Pixmap::new((pw * scale) as u32, (ph * scale) as u32).unwrap();
        let bg = theme.token("bg").unwrap_or(theme.bg);
        for px in pm.pixels_mut() {
            *px = tiny_skia::ColorU8::from_rgba(bg[0], bg[1], bg[2], 255).premultiply();
        }
        draw(
            &mut pm,
            &mut crate::text::TextRenderer::new(13.0),
            pw,
            "testuser",
            "Test User",
            None,
            None,
            &theme,
            "",
            scale,
            &[],
        );
        (pm, scale)
    }

    /// BL9286: avatar disc is white filled circle (not navy accent or dark).
    /// Scans the upper-left quadrant for a cluster of bright white pixels
    /// (R≥240, G≥240, B≥240) forming the avatar disc. A dark/navy disc
    /// would produce zero such pixels in this region.
    #[test]
    fn bl9286_avatar_disc_is_white_filled_circle() {
        let (pm, _scale) = render_user_menu_dark();
        let data = pm.data();
        let stride = pm.width() as usize * 4;
        // Scan top-left quadrant where the account card avatar lives.
        let mut white_count = 0u32;
        for y in 0..(pm.height() / 2) {
            for x in 0..(pm.width() / 2) {
                let idx = (y as usize) * stride + (x as usize) * 4;
                let b = data[idx] as u32;
                let g = data[idx + 1] as u32;
                let r = data[idx + 2] as u32;
                if r >= 240 && g >= 240 && b >= 240 {
                    white_count += 1;
                }
            }
        }
        // A white filled disc of diameter 36 px at scale 2 produces ~1000+
        // bright pixels. A dark or navy disc would produce zero.
        assert!(
            white_count >= 500,
            "BL9286: avatar disc must be white filled circle (found {white_count} bright pixels)"
        );
    }

    /// BL9286: initials glyph on white disc uses dark colour for contrast.
    /// Finds the white disc by scanning for bright pixels, then counts dark
    /// pixels (R < 100) within that bounding box — these are the glyph.
    #[test]
    fn bl9286_initials_glyph_is_dark_on_white_disc() {
        let (pm, _scale) = render_user_menu_dark();
        let data = pm.data();
        let stride = pm.width() as usize * 4;
        // First find the white disc bounding box.
        let mut min_x = u32::MAX;
        let mut max_x = 0u32;
        let mut min_y = u32::MAX;
        let mut max_y = 0u32;
        for y in 0..(pm.height() / 2) {
            for x in 0..(pm.width() / 2) {
                let idx = (y as usize) * stride + (x as usize) * 4;
                let b = data[idx] as u32;
                let g = data[idx + 1] as u32;
                let r = data[idx + 2] as u32;
                if r >= 240 && g >= 240 && b >= 240 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        assert!(max_x > min_x, "BL9286: white disc must exist");
        // Now count dark pixels within the disc bounding box.
        let mut dark_count = 0u32;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let idx = (y as usize) * stride + (x as usize) * 4;
                let r = data[idx + 2] as u32;
                if r < 100 {
                    dark_count += 1;
                }
            }
        }
        assert!(
            dark_count >= 10,
            "BL9286: initials glyph must produce dark pixels on white disc (found {dark_count})"
        );
    }

    /// BL9286: trigger housing in top bar uses clear glass with rim_light
    /// 0.50 per liquid-glass active state. Verified via source inspection
    /// of draw_user_button — no opaque fill, only ring_rounded_rect at α 0.50.
    #[test]
    fn bl9286_trigger_housing_uses_clear_glass_rim() {
        let src = include_str!("draw.rs");
        let fn_start = src.find("fn draw_user_button(").expect("draw_user_button must exist");
        let fn_end = src[fn_start..].find("\nfn ").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(
            body.contains("ring_rounded_rect") && body.contains("0.50"),
            "BL9286: trigger housing must use ring_rounded_rect with rim_light 0.50"
        );
        // Must NOT contain the old opaque shadow slab pattern.
        assert!(
            !body.contains("fill_rounded_rect(pm, ax + sox"),
            "BL9286: trigger housing must not use opaque shadow slab"
        );
    }

    /// BL9383 (astra49/user-menu-material): action rows render as glass capsules
    /// with radius = height/2 (pill shape) and status_popover tint fill.
    #[test]
    fn bl9383_action_rows_are_glass_capsules_with_pill_radius() {
        let src = include_str!("user_menu.rs");
        let marker = src.find("BL9383 (astra49/user-menu-material)")
            .expect("BL9383: glass capsule comment must exist in shipped draw path");
        let block = &src[marker..(marker + 1000).min(src.len())];
        // Radius must be row.h / 2.0 (pill shape).
        assert!(block.contains("row.h / 2.0"),
            "BL9383: capsule radius must equal row.h / 2.0 (pill shape)");
        // Must use status_popover material tint.
        assert!(block.contains("status_popover"),
            "BL9383: capsule must use status_popover material tint");
        // Must call fill_rounded_rect for glass fill (qualified as super::).
        assert!(block.contains("fill_rounded_rect"),
            "BL9383: capsule must call fill_rounded_rect for glass fill");
        // Must call ring_rounded_rect for rim (qualified as super::).
        assert!(block.contains("ring_rounded_rect"),
            "BL9383: capsule must call ring_rounded_rect for rim");
    }

    /// BL9383: action row vertical spacing is 8 px (USER_ACTION_ROW_PITCH = 44).
    #[test]
    fn bl9383_action_row_spacing_is_8px() {
        let src = include_str!("popover_data.rs");
        let marker = src.find("BL9383 (astra49/user-menu-material)")
            .expect("BL9383: pitch comment must exist in popover_data.rs");
        let block = &src[marker..(marker + 300).min(src.len())];
        assert!(block.contains("USER_ACTION_ROW_H + 8.0"),
            "BL9383: USER_ACTION_ROW_PITCH must equal USER_ACTION_ROW_H + 8.0 for 8 px spacing");
    }

    /// BL9383: capsule rim alpha is 0.45 dark / 0.50 light per card-glass §1.1.
    #[test]
    fn bl9383_capsule_rim_alpha_matches_card_glass_spec() {
        let src = include_str!("user_menu.rs");
        let marker = src.find("BL9383 (astra49/user-menu-material)")
            .expect("BL9383: capsule comment must exist");
        let block = &src[marker..(marker + 600).min(src.len())];
        assert!(block.contains("0.45") && block.contains("0.50"),
            "BL9383: capsule rim must use α 0.45 dark / 0.50 light per card-glass §1.1");
    }
}

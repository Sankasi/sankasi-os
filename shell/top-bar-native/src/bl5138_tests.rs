//! BL5138 (loop29/top-bar-diagonal-mark, P1): pixel test asserting the top bar
//! has no stray diagonal mark beside the app cluster. The 2026-12-10-0144 glass
//! review found an unexplained diagonal mark just right of the Settings icon in
//! several captures (e.g. 39-shortcut-overlay), although BL4977 (cursor stray
//! mark) was verified. This test renders the full bar with a representative set
//! of app icons at every supported scale and asserts the gap region between the
//! last app icon and the centre title is pure background — no separator, focus
//! indicator, cursor sprite, damage artefact or glyph rasterisation leak.

use tiny_skia::Pixmap;

/// Build a bar layout with three pinned app icons (including one named "settings")
/// and return it so callers can inspect element positions.
fn bar_layout_with_apps(pw: f32, ph: f32) -> crate::bar::BarLayout {
    let mut layout = crate::bar::BarLayout::new();
    let app_row = vec![
        crate::bar::Element::AppIcon {
            app_id: "org.sankasi.terminal".into(),
            label: "Terminal".into(),
            icon: "terminal".into(),
            active: false,
            running: true,
            pinned: true,
            workspace_count: 0,
            demands_attention: false,
            notification_count: 0,
        },
        crate::bar::Element::AppIcon {
            app_id: "org.sankasi.files".into(),
            label: "Files".into(),
            icon: "folder".into(),
            active: true,
            running: true,
            pinned: true,
            workspace_count: 0,
            demands_attention: false,
            notification_count: 0,
        },
        crate::bar::Element::AppIcon {
            app_id: "org.sankasi.settings".into(),
            label: "Settings".into(),
            icon: "settings".into(),
            active: false,
            running: false,
            pinned: true,
            workspace_count: 0,
            demands_attention: false,
            notification_count: 0,
        },
    ];
    layout.compute_with_power(
        pw,
        ph,
        &app_row,
        "Files",
        &|t: &str| t.len() as f32 * 7.0,
        &|t: &str| t.len() as f32 * 7.0,
        0,
        "us",
        &["us".to_string()],
        crate::bar::ClockFormat::TwentyFour,
        (true, false, 75u8),
    );
    layout
}

/// Find the x-range of the gap between the last app icon and the centre title.
fn app_to_title_gap(layout: &crate::bar::BarLayout) -> Option<(f32, f32)> {
    let last_app = layout
        .elements
        .iter()
        .filter(|(e, ..)| matches!(e, crate::bar::Element::AppIcon { .. }))
        .last()
        .map(|(_, x, _, w)| x + w)?;
    let title_x = layout
        .elements
        .iter()
        .find(|(e, ..)| matches!(e, crate::bar::Element::CentreTitle { .. }))
        .map(|(_, x, ..)| *x)?;
    if title_x > last_app {
        Some((last_app, title_x))
    } else {
        None
    }
}

/// BL5202 (loop47/topbar-diagonal-mark): at every supported scale, the gap
/// between the app cluster and the centre title is pure background even when
/// hover, press and focus states are active on adjacent elements. The original
/// BL5138 test only checked settled state; the diagonal mark reappeared in
/// motion captures because draw_element_states draws hover washes, press fills
/// and focus rings whose anti-aliased rounded-rect edges can bleed 1–2 px into
/// the gap at fractional scales. This test renders those state overlays on the
/// last app icon (hover=1.0, press=0.5, focused=true) and asserts the gap
/// remains clean.
#[test]
fn bl5202_bar_gap_is_clean_with_hover_press_focus_states_active() {
    for dark in [true, false] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let theme = if dark {
                sankasi_ui::theme::Theme::dark()
            } else {
                sankasi_ui::theme::Theme::light()
            };
            let pw = 1920.0_f32;
            let ph = 28.0_f32;

            let layout = bar_layout_with_apps(pw, ph);
            let Some((gap_start, gap_end)) = app_to_title_gap(&layout) else {
                continue;
            };

            let bw = (pw * scale).round() as u32;
            let bh = (ph * scale).round() as u32;
            let mut pm = Pixmap::new(bw.max(1), bh.max(1)).expect("bar pixmap");
            crate::draw::draw_bar_material_for_test(&theme, false, &mut pm, pw, ph, scale);

            // Draw app icons with the shipped paint path
            let accent = theme.accent;
            let warn = theme.warn;
            let mut icons = crate::app_icons::IconCache::default();
            let mut text = crate::text::TextRenderer::new(13.0);
            let mut last_app_idx: Option<usize> = None;
            for (idx, (elem, x, _y, ew)) in layout.elements.iter().enumerate() {
                if let crate::bar::Element::AppIcon {
                    app_id, label, icon, active, running, demands_attention, ..
                } = elem
                {
                    crate::draw::paint_app_icon(
                        &mut icons, &mut text, accent, warn, &mut pm,
                        *x, 0.0, *ew, ph, app_id, label, icon,
                        *active, *running, *demands_attention, scale,
                    );
                    last_app_idx = Some(idx);
                }
            }

            // BL5202: simulate active hover + press + focus on the last app icon
            // to reproduce the motion-capture condition where the diagonal mark
            // appears. draw_element_states paints hover washes, press fills and
            // focus rings whose anti-aliased edges may bleed into the gap.
            if let Some(idx) = last_app_idx {
                let (elem, ex, _ey, ew) = &layout.elements[idx];
                let st = crate::glyphs::ButtonState {
                    hover: 1.0,
                    pressed: 0.5,
                    focused: true,
                    disabled: false,
                };
                let hover_col = theme.token("hover").unwrap_or(theme.hover);
                let selected_col = theme.token("selected").unwrap_or([0x27, 0x3A, 0x56]);
                let ring_col = sankasi_toolkit::controls::focus_ring_outer(&theme);
                crate::glyphs::draw_button_states(
                    &mut pm, *ex, 0.0, *ew, ph, st, hover_col, selected_col, ring_col, scale,
                );
            }

            // Sample background from the centre of the gap
            let bg = {
                let cx = ((gap_start + gap_end) / 2.0 * scale) as u32;
                let cy = (ph / 2.0 * scale) as u32;
                let p = pm.pixel(cx.min(pm.width() - 1), cy.min(pm.height() - 1)).expect("bg pixel");
                [p.red(), p.green(), p.blue(), p.alpha()]
            };

            let top_margin = (2.0 * scale).ceil() as u32;
            let bot_margin = (4.0 * scale).ceil() as u32;
            let y_start = top_margin.max(1);
            let y_end = pm.height().saturating_sub(bot_margin).max(y_start + 1);
            // BL5202: use ceil() for x_start so we skip past the last element's
            // anti-aliased edge at fractional scales. At scale 1.25, gap_start=205
            // logical maps to 256.25 physical; floor() gives 256 which is still
            // inside the element's AA fringe from hover/press fills. ceil() gives
            // 257, the first pixel truly in the gap. The original BL5138 test uses
            // floor() but only checks settled state with no hover/press AA fringe.
            let x_start = (gap_start * scale).ceil() as u32;
            let x_end = (gap_end * scale).floor() as u32;

            let mut stray: Vec<(u32, u32, [u8; 4])> = Vec::new();
            // BL5286/BL5591 (newer): the bar body is lit (a top sheen), so a gap pixel is compared with the gap centre pixel of ITS OWN row
            let gap_cx = (((gap_start + gap_end) / 2.0 * scale) as u32).min(pm.width() - 1);
            for y in y_start..y_end {
                let rbg = { let q = pm.pixel(gap_cx, y).unwrap(); [q.red(), q.green(), q.blue(), q.alpha()] };
                for x in x_start..x_end.min(pm.width()) {
                    let p = pm.pixel(x, y).unwrap();
                    let px = [p.red(), p.green(), p.blue(), p.alpha()];
                    let diff: i32 = (0..3).map(|c| (px[c] as i32 - rbg[c] as i32).abs()).sum();
                    if diff > 24 {
                        stray.push((x, y, px));
                    }
                }
            }
            assert!(
                stray.is_empty(),
                "BL5202: dark={dark} scale={scale}: {} stray non-bg pixels in bar gap ({:.0}-{:.0} px) with hover+press+focus active (first 5: {:?})",
                stray.len(), gap_start, gap_end, &stray[..stray.len().min(5)]
            );
        }
    }
}

/// BL5138: at every supported scale, the gap between the app cluster and the
/// centre title is pure background — no stray diagonal mark, no separator,
/// no focus indicator, no leaked glyph ink. Both dark and light themes.
/// The top 2 px and bottom 4 px are excluded because they carry intentional
/// chrome (rim highlight, hairline, bottom edge).
#[test]
fn bl5138_bar_gap_between_apps_and_title_is_empty() {
    for dark in [true, false] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let theme = if dark {
                sankasi_ui::theme::Theme::dark()
            } else {
                sankasi_ui::theme::Theme::light()
            };
            let pw = 1920.0_f32;
            let ph = 28.0_f32;

            let layout = bar_layout_with_apps(pw, ph);
            let Some((gap_start, gap_end)) = app_to_title_gap(&layout) else {
                continue;
            };

            // Render just the bar material (no elements drawn on top)
            let bw = (pw * scale).round() as u32;
            let bh = (ph * scale).round() as u32;
            let mut pm = Pixmap::new(bw.max(1), bh.max(1)).expect("bar pixmap");
            crate::draw::draw_bar_material_for_test(&theme, false, &mut pm, pw, ph, scale);

            // Now draw each app icon using the shipped paint path
            let accent = theme.accent;
            let warn = theme.warn;
            let mut icons = crate::app_icons::IconCache::default();
            let mut text = crate::text::TextRenderer::new(13.0);

            for (elem, x, _y, ew) in &layout.elements {
                if let crate::bar::Element::AppIcon {
                    app_id,
                    label,
                    icon,
                    active,
                    running,
                    demands_attention,
                    ..
                } = elem
                {
                    crate::draw::paint_app_icon(
                        &mut icons,
                        &mut text,
                        accent,
                        warn,
                        &mut pm,
                        *x,
                        0.0,
                        *ew,
                        ph,
                        app_id,
                        label,
                        icon,
                        *active,
                        *running,
                        *demands_attention,
                        scale,
                    );
                }
            }

            // Sample background from the centre of the gap, mid-height
            let bg = {
                let cx = ((gap_start + gap_end) / 2.0 * scale) as u32;
                let cy = (ph / 2.0 * scale) as u32;
                let p = pm
                    .pixel(cx.min(pm.width() - 1), cy.min(pm.height() - 1))
                    .expect("bg pixel");
                [p.red(), p.green(), p.blue(), p.alpha()]
            };

            // Exclude top 2 px (rim highlight) and bottom 4 px (hairline + edge)
            let top_margin = (2.0 * scale).ceil() as u32;
            let bot_margin = (4.0 * scale).ceil() as u32;
            let y_start = top_margin.max(1);
            let y_end = pm.height().saturating_sub(bot_margin).max(y_start + 1);
            // the last app slot ends at gap_start; at fractional scales its edge anti-aliasing lands on the pixel that straddles it, so start at the next whole pixel
            let x_start = (gap_start * scale).ceil() as u32;
            let x_end = (gap_end * scale).ceil() as u32;

            let mut stray: Vec<(u32, u32, [u8; 4])> = Vec::new();
            // BL5286/BL5591 (newer): the bar body is lit (a top sheen), so a gap pixel is compared with the gap centre pixel of ITS OWN row
            let gap_cx = (((gap_start + gap_end) / 2.0 * scale) as u32).min(pm.width() - 1);
            for y in y_start..y_end {
                let rbg = { let q = pm.pixel(gap_cx, y).unwrap(); [q.red(), q.green(), q.blue(), q.alpha()] };
                for x in x_start..x_end.min(pm.width()) {
                    let p = pm.pixel(x, y).unwrap();
                    let px = [p.red(), p.green(), p.blue(), p.alpha()];
                    let diff: i32 = (0..3)
                        .map(|c| (px[c] as i32 - rbg[c] as i32).abs())
                        .sum();
                    if diff > 24 {
                        stray.push((x, y, px));
                    }
                }
            }
            assert!(
                stray.is_empty(),
                "BL5138: dark={dark} scale={scale}: {} stray non-bg pixels in bar gap ({:.0}-{:.0} px) between apps and title (first 5: {:?})",
                stray.len(),
                gap_start,
                gap_end,
                &stray[..stray.len().min(5)]
            );
        }
    }
}
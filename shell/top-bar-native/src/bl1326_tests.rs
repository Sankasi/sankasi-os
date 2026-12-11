use super::*;
use crate::popover_data::{self as pd, HubItem};
use crate::text::TextRenderer;
use sankasi_ui::theme::Theme;

fn rgb(pm: &Pixmap, x: f32, y: f32, scale: f32) -> Rgb {
    let p = pm
        .pixel((x * scale).floor() as u32, (y * scale).floor() as u32)
        .unwrap();
    [p.red(), p.green(), p.blue()]
}

fn thumbnails(n: usize) -> Vec<Vec<u8>> {
    // BL4395: workspace_thumbnails::blit requires FRAME_BYTES (192×108), not WS_THUMB dims.
    let fw = crate::workspace_thumbnails::WIDTH;
    let fh = crate::workspace_thumbnails::HEIGHT;
    (0..n)
        .map(|i| {
            let color = [
                30 + i as u8 * 20,
                160 - i as u8 * 10,
                70 + i as u8 * 10,
                255,
            ];
            color.repeat((fw * fh) as usize)
        })
        .collect()
}

#[test]
fn bl1326_fixed_tiles_share_a_horizontal_row_and_every_target_scrolls_into_view() {
    for count in [0, 1, 3, 4, 8, 12] {
        let n = count.min(pd::HUB_MAX_WORKSPACES);
        let base = pd::hub_layout(count, 320.0);
        for focus in 0..=n {
            let row = pd::hub_row_layout(count, 320.0, focus);
            let clip = row.workspace_clip.unwrap();
            assert_eq!((clip.x, clip.w, clip.h), (12.0, 296.0, 40.0));
            assert_eq!(row.workspaces.len(), n);
            let targets: Vec<_> = row
                .workspaces
                .iter()
                .chain(std::iter::once(&row.plus))
                .collect();
            for (i, tile) in targets.iter().enumerate() {
                assert_eq!((tile.w, tile.h), (64.0, 40.0), "{count}/{focus}/{i}");
                assert_eq!(
                    tile.y, clip.y,
                    "one horizontal row, no vertical list or wrapping"
                );
                if i > 0 {
                    assert_eq!(tile.x - targets[i - 1].x, 70.0, "6 px gaps");
                }
            }
            let selected = targets[focus];
            assert!(selected.x >= clip.x && selected.x + selected.w <= clip.x + clip.w);
            assert_eq!(
                pd::hub_hit(&row, selected.x + 32.0, selected.y + 20.0),
                Some(focus)
            );
            assert_eq!(
                pd::hub_item(count, focus),
                Some(if focus == n {
                    HubItem::NewWorkspace
                } else {
                    HubItem::Workspace(focus)
                })
            );
            assert_eq!(pd::hub_hit(&row, clip.x - 1.0, clip.y + 20.0), None);
            assert_eq!(pd::hub_hit(&row, clip.x + clip.w, clip.y + 20.0), None);
            assert_eq!(row.height, base.height);
            assert_eq!(row.launch, base.launch);
            assert_eq!(row.system, base.system);
        }
    }
}

#[test]
fn bl1326_actual_row_paints_64_by_40_previews_with_only_the_active_accent_border() {
    let mut text = TextRenderer::new(13.0);
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for count in [1, 3, 4, 8] {
                let thumbs = thumbnails(count);
                for active in 0..count {
                    let layout = pd::hub_row_layout(count, 320.0, active);
                    let mut pm = Pixmap::new(
                        (320.0 * scale) as u32,
                        (layout.height * scale).ceil() as u32,
                    )
                    .unwrap();
                    pm.fill(tiny_skia::Color::from_rgba8(
                        theme.panel[0],
                        theme.panel[1],
                        theme.panel[2],
                        255,
                    ));
                    let before = pm.data().to_vec();
                    draw_hub_workspace_row(
                        &mut text,
                        &mut pm,
                        &layout,
                        Some(active),
                        active,
                        &thumbs,
                        &[],
                        theme.accent,
                        theme.hover,
                        theme.panel,
                        theme.fg,
                        scale,
                    );
                    let clip = layout.workspace_clip.unwrap();
                    for (i, tile) in layout.workspaces.iter().enumerate() {
                        if tile.x >= clip.x && tile.x + tile.w <= clip.x + clip.w {
                            assert_eq!(
                                rgb(&pm, tile.x + 32.0, tile.y + 20.0, scale),
                                [30 + i as u8 * 20, 160 - i as u8 * 10, 70 + i as u8 * 10]
                            );
                            let border = rgb(&pm, tile.x + 32.0, tile.y + 1.0, scale);
                            assert_eq!(
                                border == theme.accent,
                                i == active,
                                "{count}/{active}/{i} at {scale}"
                            );
                            if i == active {
                                assert_eq!(
                                    rgb(&pm, tile.x + 1.0, tile.y + 20.0, scale),
                                    theme.accent
                                );
                                assert_eq!(
                                    rgb(&pm, tile.x + 63.0, tile.y + 20.0, scale),
                                    theme.accent
                                );
                                assert_eq!(
                                    rgb(&pm, tile.x + 32.0, tile.y + 39.0, scale),
                                    theme.accent
                                );
                            }
                        }
                    }
                    // Offscreen tiles must not paint into the padding or other sections.
                    let stride = pm.width() as usize * 4;
                    for y in 0..pm.height() as usize {
                        for x in 0..pm.width() as usize {
                            let lx = (x as f32 + 0.5) / scale;
                            let ly = (y as f32 + 0.5) / scale;
                            if lx < clip.x
                                || lx >= clip.x + clip.w
                                || ly < clip.y
                                || ly >= clip.y + clip.h
                            {
                                let at = y * stride + x * 4;
                                assert_eq!(&pm.data()[at..at + 4], &before[at..at + 4],
                                    "outside clip at ({x},{y}), scale={scale}, count={count}, active={active}, clip={clip:?}");
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn bl1326_fallback_numbers_and_add_action_remain_visible_after_overflow_navigation() {
    let mut text = TextRenderer::new(13.0);
    let theme = Theme::dark();
    let mut selected = 0;
    for expected in 0..=8 {
        assert_eq!(selected, expected);
        let row = pd::hub_row_layout(8, 320.0, selected as usize);
        let mut pm = Pixmap::new(320, row.height as u32).unwrap();
        draw_hub_workspace_row(
            &mut text,
            &mut pm,
            &row,
            None,
            selected as usize,
            &[],
            &[2, 4, 6, 8, 10, 12, 14, 16],
            theme.accent,
            theme.hover,
            theme.panel,
            theme.fg,
            1.0,
        );
        let tile = if expected == 8 {
            row.plus
        } else {
            row.workspaces[expected as usize]
        };
        // An independent reference for the actual numbered fallback / add glyph.
        let label = if expected == 8 {
            "+".to_string()
        } else {
            format!("{}", 3 + expected * 2)
        };
        let mut reference = Pixmap::new(320, row.height as u32).unwrap();
        let mut glyph_mask = reference.clone();
        draw_text_hcentred_tr(
            &mut text,
            &mut glyph_mask,
            tile.x,
            tile.y,
            tile.w,
            tile.h,
            &label,
            theme.fg,
            1.0,
        );
        fill_rounded_rect(
            &mut reference,
            tile.x,
            tile.y,
            tile.w,
            tile.h,
            6.0,
            theme.hover,
            0.9,
            1.0,
        );
        draw_text_hcentred_tr(
            &mut text,
            &mut reference,
            tile.x,
            tile.y,
            tile.w,
            tile.h,
            &label,
            theme.fg,
            1.0,
        );
        let mut ink = 0;
        for y in (tile.y + 8.0) as u32..(tile.y + 32.0) as u32 {
            for x in (tile.x + 8.0) as u32..(tile.x + 56.0) as u32 {
                let glyph = reference.pixel(x, y).unwrap();
                if glyph_mask.pixel(x, y).unwrap().alpha() > 0 {
                    ink += 1;
                    assert_eq!(pm.pixel(x, y).unwrap(), glyph, "fallback {label}");
                }
            }
        }
        assert!(
            ink > 0,
            "the actual fallback glyph must be present: {label}"
        );
        assert_eq!(
            pd::hub_hit(&row, tile.x + 32.0, tile.y + 20.0),
            Some(expected as usize)
        );
        selected = pd::hub_row_step(selected, 1, 8);
    }
    assert_eq!(pd::hub_row_step(0, -1, 8), 0);
    assert_eq!(pd::hub_row_step(8, 1, 8), 8);
    assert_eq!(pd::hub_row_step(8, i32::MAX, 8), 8);
    assert_eq!(pd::hub_row_step(0, i32::MIN, 8), 0);
}

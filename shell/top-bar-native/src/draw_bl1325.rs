//! Render the production HubMenu painter, with native Inter and real material chrome.
use super::*;
use crate::{popover_data as pd, popup::PopupKind};
use sankasi_ui::theme::Theme;
fn paint(
    theme: &Theme,
    count: usize,
    scale: f32,
    workspace_only: bool,
) -> (Pixmap, Pixmap, pd::HubLayout) {
    let width = PopupKind::HubMenu.width();
    let layout = if workspace_only {
        pd::workspace_chooser_layout(count, width as f32)
    } else {
        pd::hub_layout(count, width as f32)
    };
    let height = layout.height.ceil() as u32;
    let (w, h, _, _) = crate::fractional::buffer_plan((width, height), scale, true);
    let mut base = Pixmap::new(w, h).unwrap();
    draw_popup_chrome(&mut base, theme, PopupKind::HubMenu.radius(), scale);
    let mut out = base.clone();
    let mut text = crate::text::TextRenderer::new(13.);
    let ids: Vec<_> = (0..count).collect();
    let mut ctx = HubCtx {
        text: &mut text,
        theme,
        workspaces: (count, if count > 1 { 1 } else { 0 }),
        workspace_indices: &ids,
        thumbnails: &[],
        selected: count + 1,
        workspace_only,
    };
    draw_hub_contents(&mut ctx, &mut out, &layout, width as f32, scale);
    (base, out, layout)
}
fn difference(a: &Pixmap, b: &Pixmap, rect: (f32, f32, f32, f32), scale: f32) -> usize {
    let (x, y, w, h) = rect;
    let x0 = (x * scale).round() as u32;
    let y0 = (y * scale).round() as u32;
    let x1 = ((x + w) * scale).round() as u32;
    let y1 = ((y + h) * scale).round() as u32;
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| a.pixel(x, y) != b.pixel(x, y))
        .count()
}
#[test]
fn bl1325_actual_full_hub_paints_three_sections_at_320_logical_in_both_themes_and_every_scale() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.25, 1.5, 2.] {
            let (base, pm, layout) = paint(&theme, 3, scale, false);
            assert_eq!(
                (pm.width(), pm.height()),
                ((320. * scale).round() as u32, (380. * scale).round() as u32)
            );
            assert_eq!(
                pm.pixel(0, 0).unwrap().alpha(),
                0,
                "rounded material corner remains transparent"
            );
            for (label, y) in [
                ("WORKSPACES", layout.workspaces_label_y),
                ("QUICK ACTIONS", layout.launch_label_y),
                ("SYSTEM", layout.system_label_y),
            ] {
                let rect = (pd::HUB_PAD + 4., y, 200., 14.);
                assert!(
                    difference(&base, &pm, rect, scale) > 20,
                    "actual {label} heading must paint visible Inter strokes"
                );
                let mut expected = base.clone();
                let mut text = crate::text::TextRenderer::new(13.);
                draw_text_centred_tr(
                    &mut text,
                    &mut expected,
                    rect.0,
                    rect.1,
                    rect.2,
                    rect.3,
                    label,
                    glass_muted_ink(&theme),
                    scale,
                );
                assert_eq!(
                    difference(&expected, &pm, rect, scale),
                    0,
                    "the actual heading must say {label}"
                );
            }
            for tile in layout
                .workspaces
                .iter()
                .chain(std::iter::once(&layout.plus))
                .chain(layout.launch.iter())
                .chain(layout.system.iter())
            {
                assert!(
                    difference(&base, &pm, (tile.x, tile.y, tile.w, tile.h), scale) > 15,
                    "actual section item must paint"
                );
                assert!(
                    pd::hub_hit(&layout, tile.x + tile.w / 2., tile.y + tile.h / 2.).is_some(),
                    "painted item must be clickable"
                );
            }
            assert_eq!(
                layout.height - layout.system.last().map(|t| t.y + t.h).unwrap(),
                12.
            );
            if let Ok(dir) = std::env::var("SANKASI_BL1325_EVIDENCE") {
                std::fs::create_dir_all(&dir).unwrap();
                pm.save_png(std::path::Path::new(&dir).join(format!(
                    "hub-{}-{scale}x.png",
                    if theme.dark { "dark" } else { "light" }
                )))
                .unwrap();
            }
        }
    }
}
#[test]
fn bl1325_workspace_only_chooser_keeps_wrapped_tiles_without_legacy_actions() {
    for count in [0, 1, 4, 8, 12, 20] {
        let (base, pm, layout) = paint(&Theme::dark(), count, 1.25, true);
        assert!(layout.launch.is_empty() && layout.system.is_empty());
        assert_eq!(layout.workspaces.len(), count);
        assert_eq!(layout.height, layout.plus.y + layout.plus.h + 16.);
        for tile in layout
            .workspaces
            .iter()
            .chain(std::iter::once(&layout.plus))
        {
            assert!(difference(&base, &pm, (tile.x, tile.y, tile.w, tile.h), 1.25) > 15);
        }
    }
}

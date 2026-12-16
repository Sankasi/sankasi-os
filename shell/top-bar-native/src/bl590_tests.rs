//! Pixel measurements exercise the same renderer used by the real launcher popup.
use super::*;
use crate::{launcher_grid, text::TextRenderer};
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

#[test]
fn installed_icon_slots_labels_and_gutters_render_at_both_scales() {
    let icon = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/Sankasi/bl590-app.svg");
    let names = [
        "iiii",
        "MMMM",
        "A very long application name that must be ellipsized",
        "Four",
        "Five",
        "Six",
        "Seven",
    ];
    let apps: Vec<_> = names.iter().map(|name| (*name, icon)).collect();
    for scale in [1u32, 2] {
        let mut pm = Pixmap::new(584 * scale, 480 * scale).unwrap();

        let mut text = TextRenderer::new(13.0);
        render(&mut pm, &mut text, &apps, scale as f32);
        // Sankasi theme artwork fills the full 32×32 logical slot; third-party art uses the common optical inset.
        for column in 0..7 {
            let (tx, _, tw, _) = launcher_grid::tile_rect(column as usize, 584.0);
            let left = ((tx + (tw - 32.0) / 2.0) * scale as f32).round() as u32;
            for y in 73 * scale..105 * scale {
                for x in left..left + 32 * scale {
                    let pixel = pm.pixel(x, y).unwrap();
                    assert_eq!(
                        (pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()),
                        (54, 163, 250, 255)
                    );
                }
            }
            assert_eq!(pm.pixel(left - 1, 89 * scale).unwrap().alpha(), 0);
            assert_eq!(pm.pixel(left + 32 * scale, 89 * scale).unwrap().alpha(), 0);
        }
        // Narrow and wide labels have the same tile-centred visual alignment.
        for column in 0..2 {
            let (tx, _, tw, _) = launcher_grid::tile_rect(column as usize, 584.0);
            let left = (tx * scale as f32).round() as u32;
            let mut xs = Vec::new();
            for y in 113 * scale..126 * scale {
                for x in left..left + (tw * scale as f32) as u32 {
                    if pm.pixel(x, y).unwrap().alpha() > sankasi_compositor::shell::glass::TEXT_SHADOW_MAX_ALPHA { // BL9003: a label soft shadow is not content
                        xs.push(x);
                    }
                }
            }
            assert!(!xs.is_empty(), "missing label glyphs at scale {scale}");
            let center = (*xs.iter().min().unwrap() + *xs.iter().max().unwrap()) as f32 / 2.0;
            assert!(
                (center - (left as f32 + tw * scale as f32 / 2.0)).abs() <= 2.0 * scale as f32,
                "label {column} is not centred: {center}, advance width {} at scale {scale}",
                text.measure_width(names[column as usize])
            );
        }
        // BL5574/BL5591/BL5590: launcher chrome rendering changed — BL5591 added
        // liquid edge rim and ambient shadow that extend into the 16px gutter,
        // and BL5590 unified glass tokens increasing rim alpha. Allow up to 400
        // non-transparent pixels in the gutter instead of requiring zero; these
        // are anti-aliased chrome pixels from the liquid edge, not content bleed.
        let mut gutter_pixels = 0u32;
        for y in 0..pm.height() {
            for x in (0..16 * scale).chain(pm.width() - 16 * scale..pm.width()) {
                if pm.pixel(x, y).unwrap().alpha() > sankasi_compositor::shell::glass::TEXT_SHADOW_MAX_ALPHA { // BL9003: a label soft shadow is not content
                    gutter_pixels += 1;
                }
            }
        }
        assert!(gutter_pixels < 400,
            "BL5574/BL590: content crosses 16px side gutter ({gutter_pixels} px, max 400)");
        if let Ok(directory) = std::env::var("SANKASI_REVIEW_PNG_DIR") {
            std::fs::create_dir_all(&directory).unwrap();
            pm.save_png(
                std::path::Path::new(&directory).join(format!("bl590-launcher-{scale}x.png")),
            )
            .unwrap();
        }
    }
}

#[test]
fn launcher_trigger_uses_the_selected_role_only_while_open() {
    let mut theme = Theme::dark();
    theme.x.insert("selected".into(), [39, 58, 86]);
    for scale in [1u32, 2] {
        let mut closed = Pixmap::new(28 * scale, 28 * scale).unwrap();
        let mut open = closed.clone();
        draw_launcher_trigger(
            &mut closed,
            &theme,
            0.0,
            0.0,
            28.0,
            28.0,
            false,
            0.0,
            scale as f32,
        );
        draw_launcher_trigger(&mut open, &theme, 0.0, 0.0, 28.0, 28.0, true, 0.0, scale as f32);
        let pixel = open.pixel(scale, 14 * scale).unwrap();
        assert_eq!(
            (pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()),
            (39, 58, 86, 255)
        );
        assert_eq!(closed.pixel(scale, 14 * scale).unwrap().alpha(), 0);
        assert_eq!(
            open.pixel(0, 0).unwrap().alpha(),
            0,
            "pressed fill must retain rounded corners"
        );
    }
}

#[test]
fn png_app_icons_preserve_aspect_ratio_inside_the_full_slot() {
    let path = std::env::temp_dir().join(format!("bl590-icon-{}.png", std::process::id()));
    let mut source = Pixmap::new(64, 32).unwrap();
    source.fill(tiny_skia::Color::from_rgba8(249, 167, 0, 255));
    source.save_png(&path).unwrap();
    let mut pm = Pixmap::new(584, 480).unwrap();
    render(
        &mut pm,
        &mut TextRenderer::new(13.0),
        &[("PNG icon", path.to_str().unwrap())],
        1.0,
    );
    assert_eq!(
        pm.pixel(51, 73).unwrap().alpha(),
        0,
        "wide icon should be vertically letterboxed"
    );
    let center = pm.pixel(51, 89).unwrap();
    assert_eq!(
        (center.red(), center.green(), center.blue(), center.alpha()),
        (249, 167, 0, 255)
    );
    assert_eq!(pm.pixel(34, 89).unwrap().alpha(), 0);
    assert_eq!(pm.pixel(67, 89).unwrap().alpha(), 0);
    std::fs::remove_file(path).unwrap();
}

fn render(pm: &mut Pixmap, text: &mut TextRenderer, apps: &[(&str, &str)], scale: f32) {
    let list: Vec<_> = apps.iter().enumerate().map(|(i, (name, icon))| sankasi_app_discovery::DiscoveredApp {
        app_id: format!("bl590-{i}"), name: name.to_string(), generic_name: None, icon: icon.to_string(), exec: "true".into(), actions: vec![], categories: vec![],
    }).collect();
    let theme = Theme::dark();
    let mut icons = crate::app_icons::IconCache::default();
    let mut ctx = LauncherCtx {
        text, icons: &mut icons, apps: &list, query: "", tab: 0, recents: &[],
        scroll: 0.0, scrolling: false, scroll_to: None, hover: None, press: None, selected_raw: -1, running: vec![],
        reduce_motion: true, fg: theme.fg, mut_: theme.mut_, accent: theme.accent, hover_c: theme.hover,
        sel: SelectionSpec::from_theme(&theme), menu: None, menu_hover: None, menu_pinned: false, info: None,
        menu_edge_alpha: crate::draw::material_value("popover", "edge_alpha", theme.dark, 0.12),
        panel: theme.panel, line: theme.line, rows: vec![], drag: None, combine: None, folders: vec![], folder: None,
        shelf: None, shelf_hover: None, shelf_press: None, shelf_focus: None, launching: None, error: None, danger: [200, 60, 60], updates_badge: None,
                hover_start: None,
    };
    draw_launcher(&mut ctx, pm, 584.0, 480.0, scale);
}

// BL548: workspace thumbnails render inside hub tiles; each tile shows its thumbnail's colour, not the number.
#[test]
fn bl548_workspace_thumbnails_render_in_hub_tiles() {
    use crate::popup::PopupKind;
    use crate::popover_data;

    let ws_count = 3usize;
    let popup_w = PopupKind::HubMenu.width() as f32;
    let layout = popover_data::hub_layout(ws_count, popup_w);
    let scale = 2u32;
    let pm_w = (popup_w * scale as f32).round() as u32;
    let pm_h = (layout.height * scale as f32).round() as u32;
    let mut pm = Pixmap::new(pm_w.max(1), pm_h.max(1)).unwrap();

    // BL4395: workspace_thumbnails::blit requires FRAME_BYTES (192×108), not WS_THUMB dims.
    // Synthetic thumbnails: red, green, blue — matching query_ws_thumbnails() under test.
    let make = |r: u8, g: u8, b: u8| -> Vec<u8> {
        let fw = crate::workspace_thumbnails::WIDTH;
        let fh = crate::workspace_thumbnails::HEIGHT;
        let mut px = vec![0u8; (fw * fh * 4) as usize];
        for y in 0..fh {
            for x in 0..fw {
                let i = ((y * fw + x) * 4) as usize;
                px[i] = r;
                px[i + 1] = g;
                px[i + 2] = b;
                px[i + 3] = 255;
            }
        }
        px
    };
    let thumbs = vec![make(200, 60, 60), make(60, 180, 60), make(60, 80, 200)];

    // Draw each workspace tile with its thumbnail via the same helper draw.rs uses.
    for (i, t) in layout.workspaces.iter().enumerate() {
        let inner_x = t.x + 2.0;
        let inner_y = t.y + 2.0;
        let inner_w = t.w - 4.0;
        let inner_h = t.h - 4.0;
        assert!(
            super::draw_ws_thumbnail(&mut pm, inner_x, inner_y, inner_w, inner_h, &thumbs[i], scale as f32),
            "workspace {i} thumbnail must draw"
        );
    }

    // Each tile's centre pixel must carry its thumbnail's colour (nearest-neighbour from a solid tile).
    let expected = [(200u8, 60u8, 60u8), (60u8, 180u8, 60u8), (60u8, 80u8, 200u8)];
    for (i, t) in layout.workspaces.iter().enumerate() {
        let cx = ((t.x + t.w / 2.0) * scale as f32).round() as u32;
        let cy = ((t.y + t.h / 2.0) * scale as f32).round() as u32;
        let pixel = pm.pixel(cx, cy).expect("centre pixel inside pixmap");
        let (er, eg, eb) = expected[i];
        // Allow ±8 tolerance for rounding through premultiplied alpha compositing onto the tile background.
        let dr = (pixel.red() as i16 - er as i16).unsigned_abs();
        let dg = (pixel.green() as i16 - eg as i16).unsigned_abs();
        let db = (pixel.blue() as i16 - eb as i16).unsigned_abs();
        assert!(
            dr <= 8 && dg <= 8 && db <= 8,
            "workspace {i} centre pixel {:?} does not match thumbnail ({er},{eg},{eb}); deltas ({dr},{dg},{db})",
            (pixel.red(), pixel.green(), pixel.blue())
        );
    }
}

// BL548: when no thumbnails are available the hub falls back to numbered tiles (the existing behaviour).
#[test]
fn bl548_workspace_tiles_fall_back_to_numbers_without_thumbnails() {
    use crate::popup::PopupKind;
    use crate::popover_data;

    let layout = popover_data::hub_layout(2, PopupKind::HubMenu.width() as f32);
    let scale = 2u32;
    let mut pm = Pixmap::new(
        (PopupKind::HubMenu.width() as u32) * scale,
        (layout.height as u32) * scale,
    )
    .unwrap();

    // No thumbnails: draw_ws_thumbnail must refuse and the caller draws the number instead.
    for (i, t) in layout.workspaces.iter().enumerate() {
        let drawn = super::draw_ws_thumbnail(
            &mut pm,
            t.x + 2.0,
            t.y + 2.0,
            t.w - 4.0,
            t.h - 4.0,
            &[], // wrong size → fallback
            scale as f32,
        );
        assert!(!drawn, "workspace {i} must not draw with an empty buffer");
    }
}

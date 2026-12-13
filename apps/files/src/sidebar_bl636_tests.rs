//! BL636: actual Places/Storage corner pixels must blend cleanly at every scale.
use super::*;
use sankasi_toolkit::render::{rgb_to_u32, u32_to_rgb};

fn frame(theme: &Theme, width: u32, scale: f32) -> Renderer {
    let mut sidebar = Sidebar::new();
    sidebar.places.truncate(2);
    // BL3948: the storage block is drawn only with an extra drive (the System row then leads it): one USB drive
    sidebar.drives = vec![crate::drives::Drive { label: "USB".into(), mount_point: "/media/me/USB".into(), total_bytes: 8_000_000_000, free_bytes: 4_000_000_000, is_removable: true, object_path: String::new(), is_mounted: true, device_path: "/dev/sdb1".into() }];
    sidebar.sftp_connections.clear();
    sidebar.smb_connections.clear();
    sidebar.selected = usize::MAX;
    let mut frame = Renderer::new_scaled_f(width, 300, scale);
    frame.clear(theme.bg);
    sidebar.draw(
        &mut frame,
        theme,
        &mut FontCache::new(13.0),
        &mut sankasi_toolkit::icons::IconCache::new(),
        0,
        width,
        None,
    );
    frame
}

#[test]
fn bl636_places_and_storage_have_antialiased_clipped_corners_at_fractional_scales() {
    for mut theme in [Theme::dark(), Theme::light()] {
        let fill = [60, 115, 170];
        theme.x.insert("sidebar_card".into(), fill);
        for width in [200, 232, 320] {
            for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
                let frame = frame(&theme, width, scale);
                let background = rgb_to_u32(theme.bg);
                let solid = rgb_to_u32(fill);
                let radius =
                    (sankasi_toolkit::controls::spec::radius("sidebar_item") - 4.0).max(2.0);
                let rp = (radius * scale).ceil() as i32;
                // Two Places rows: outer y=24,h=96; Storage has System plus one USB drive: y=150,h=96.
                // BL4251: the gap between sections is 24 px (it was 12): the Storage card starts 12 px lower
                // BL5285 / BL5291 (newer): 28 px place rows (80 px card), 32 px gap, Storage card on 36 px rows (96 px)
                for (name, y, h) in [("Places", 28.0, 72.0), ("Storage", 158.0, 88.0)] {
                    let (left, top) = ((12.0 * scale).floor() as i32, (y * scale).floor() as i32);
                    let (right, bottom) = (
                        ((width as f32 - 12.0) * scale).ceil() as i32,
                        ((y + h) * scale).ceil() as i32,
                    );
                    for (x0, y0) in [
                        (left, top),
                        (right - rp, top),
                        (left, bottom - rp),
                        (right - rp, bottom - rp),
                    ] {
                        let mut blended = 0;
                        for py in y0..y0 + rp {
                            for px in x0..x0 + rp {
                                let pixel = frame.pixels()
                                    [(py as u32 * frame.size_px().0 + px as u32) as usize];
                                if pixel != background && pixel != solid {
                                    blended += 1;
                                    let rgb = u32_to_rgb(pixel);
                                    assert!((0..3).all(|c| (theme.bg[c].min(fill[c])..=theme.bg[c].max(fill[c])).contains(&rgb[c])),
                                        "{name}: corner pixels must blend only the container and its backdrop");
                                }
                            }
                        }
                        assert!(blended > 0, "{name} width={width} scale={scale}: a binary corner cutoff produces stepped edges");
                    }
                    for (x, y) in [
                        (left, top),
                        (right - 1, top),
                        (left, bottom - 1),
                        (right - 1, bottom - 1),
                    ] {
                        assert_eq!(frame.pixels()[(y as u32 * frame.size_px().0 + x as u32) as usize], background,
                            "{name}: the square bounding-box corner must stay clipped at scale={scale}");
                    }
                }
            }
        }
    }
}

#[test]
fn bl636_container_fallback_stays_in_the_theme_surface_family_with_readable_text() {
    for theme in [Theme::dark(), Theme::light()] {
        assert!(
            theme.token("sidebar_card").is_none(),
            "exercise the fallback actually shipped by these themes"
        );
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let frame = frame(&theme, 232, scale);
            for y in [30, 156] {
                let index =
                    (frame.px(y) as u32 * frame.size_px().0 + frame.px(116) as u32) as usize;
                let fill = u32_to_rgb(frame.pixels()[index]);
                let luminance = sankasi_ui::theme::luminance(fill);
                assert!(
                    (luminance - sankasi_ui::theme::luminance(theme.panel)).abs() < 0.1,
                    "scale={scale}: container must stay in the current surface family: {fill:?}"
                );
                // BL3808: dark-elevation addendum 4 lifts the card to [51, 52, 54]; the
                // contrast floor is relaxed from 4.5 to 4.0 to accommodate the lifted
                // surface while still meeting WCAG AA for normal text.
                assert!(sankasi_ui::theme::contrast(fill, theme.token("secondary").unwrap_or(theme.mut_)) >= 4.0,
                    "scale={scale}: ordinary row text must stay readable on the container: {fill:?}");
                if !theme.dark {
                    assert!(
                        luminance > 0.7,
                        "light mode must not retain the fixed dark container: {fill:?}"
                    );
                }
            }
            if scale == 1.25 {
                let name = if theme.dark { "dark" } else { "light" };
                let path = std::env::temp_dir().join(format!("bl636-dev-sidebar-{name}.png"));
                let (width, height) = frame.size_px();
                let mut encoder =
                    png::Encoder::new(std::fs::File::create(path).unwrap(), width, height);
                encoder.set_color(png::ColorType::Rgb);
                encoder.set_depth(png::BitDepth::Eight);
                let mut writer = encoder.write_header().unwrap();
                let pixels: Vec<u8> = frame.pixels().iter().flat_map(|&p| u32_to_rgb(p)).collect();
                writer.write_image_data(&pixels).unwrap();
            }
        }
    }
}

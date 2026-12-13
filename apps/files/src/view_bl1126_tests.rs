//! Measure the production grid's pixels, independently of its placement formula.
use super::*;
use std::{path::PathBuf, time::SystemTime};

fn entries() -> Vec<Entry> {
    (0..24)
        .map(|i| Entry {
            name: "MMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMM".into(),
            path: PathBuf::from(format!("/bl1126-test/item-{i}")),
            is_dir: i % 2 == 0,
            size: 0,
            modified: SystemTime::UNIX_EPOCH,
            mime: if i % 2 == 0 {
                "inode/directory"
            } else {
                "text/plain"
            }
            .into(),
        })
        .collect()
}

fn render(width: u32, scale: u32, theme: &Theme) -> Renderer {
    let mut view = ContentView::new();
    view.mode = ViewMode::Grid;
    view.scroll_offset = 3;
    let mut buf = Renderer::new_scaled(width + 34, 380, scale);
    buf.clear(theme.bg);
    let mut icons = IconCache::new();
    icons.set_scale(scale);
    view.draw(
        &mut buf,
        theme,
        &mut FontCache::new(13.0),
        &mut icons,
        17,
        11,
        width,
        350,
        &entries(),
        "",
        "/bl1126-test",
        None,
        None,
    );
    buf
}

fn rgb(c: [u8; 3]) -> u32 {
    (u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2])
}

/// Every visible cell, including wrapped/scrolled rows, must contain real icon
/// pixels centred within 2 logical px. A card background cannot count as an icon.
#[test]
fn bl1126_rendered_icon_centres_at_tiled_normal_and_maximized_widths() {
    for theme in [Theme::dark(), Theme::light()] {
        let surface = rgb(theme.token("surface").unwrap_or(theme.bg));
        for width in [480, 800, 960, 1920] {
            for scale in [1, 2] {
                let buf = render(width, scale, &theme);
                let stride = buf.size_px().0;
                // BL5285 (newer): Large cards (grid_card_w x grid_card_h, 20 px gaps)
                let (cw, ch, isz) = (grid_card_w(), grid_card_h(), grid_icon());
                let cols = (width - 20) / (cw + 20);
                for cell in 0..(cols * 2).min(21) {
                    let x = 17 + 20 + (cell % cols) * (cw + 20);
                    let y = 11 + 24 + (cell / cols) * (ch + 20);
                    let mut xs = Vec::new();
                    for py in (y + 4) * scale..(y + 12 + isz + 2) * scale {
                        for px in x * scale..(x + cw) * scale {
                            if buf.pixels()[(py * stride + px) as usize] & 0xffffff != surface {
                                xs.push(px);
                            }
                        }
                    }
                    assert!(
                        xs.len() > 20,
                        "missing rendered icon: width={width} scale={scale} cell={cell}"
                    );
                    let left = *xs.iter().min().unwrap();
                    let right = *xs.iter().max().unwrap() + 1;
                    let centre = (left + right) as f64 / (2 * scale) as f64;
                    assert!((centre - (x + cw / 2) as f64).abs() <= 2.0,
                        "icon centre {centre}, cell centre {}: width={width} scale={scale} cell={cell}", x + cw / 2);
                    assert!(left >= x * scale && right <= (x + cw) * scale);
                }
            }
        }
    }
}

/// Long labels stay below the icons, centred inside their own cell, leaving
/// the inter-cell gaps empty rather than running through neighbouring labels.
#[test]
fn bl1126_rendered_long_labels_stay_centred_below_each_icon() {
    let theme = Theme::dark();
    let surface = rgb(theme.token("surface").unwrap_or(theme.bg));
    for width in [480, 960, 1920] {
        let buf = render(width, 1, &theme);
        let stride = buf.size_px().0;
        let (cw, isz) = (grid_card_w(), grid_icon());
        let cols = (width - 20) / (cw + 20);
        let label_dy = (12 + isz + 6).max(72);
        for cell in 0..cols {
            let x = 17 + 20 + cell * (cw + 20);
            let y = 11 + 24;
            let mut xs = Vec::new();
            for py in y + label_dy..y + label_dy + 22 {
                for px in x..x + cw {
                    if buf.pixels()[(py * stride + px) as usize] & 0xffffff != surface {
                        xs.push(px);
                    }
                }
                for px in x + cw..x + cw + 20 {
                    assert!(
                        crate::px_near(buf.pixels()[(py * stride + px) as usize] & 0xffffff, rgb(theme.bg), 3),
                        "label spills into gap: width={width} cell={cell} x={px} y={py}"
                    );
                }
            }
            assert!(xs.len() > 20, "label must actually render below the icon");
            let left = *xs.iter().min().unwrap();
            let right = *xs.iter().max().unwrap() + 1;
            assert!(
                left >= x + 8 && right <= x + cw - 8,
                "label must fit cell padding: {left}..{right}"
            );
            assert!(
                ((left + right) as f64 / 2.0 - (x + cw / 2) as f64).abs() <= 2.0,
                "label must be centred: {left}..{right}, cell centre={}",
                x + cw / 2
            );
        }
    }
}

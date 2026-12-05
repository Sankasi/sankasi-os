//! Verification batch 46 (A4): render checks of the Files rows of the owner's colourful-icons request, at 900 x 508 scale 2.
use crate::icon::{draw_file_icon, file_type_for};
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

/// BL4094: a file of each type paints its hue's ink at 16 px (list) and 24 px (grid) at scale 2.
#[test]
fn bl4094_each_file_type_paints_its_hue_at_list_and_grid_sizes() {
    for theme in [Theme::dark(), Theme::light()] {
        for name in ["a.pdf", "a.png", "a.flac", "a.mp4", "a.zip", "a.csv", "a.odp", "a.rs", "a.elf", "a.ttf", "a.unknown"] {
            for size in [16, 24] {
                let mut buf = Renderer::new_scaled(900, 508, 2);
                buf.clear(theme.bg);
                let mut icons = IconCache::new();
                icons.set_scale(2);
                assert!(draw_file_icon(&mut buf, &theme, &mut icons, name, 100, 100, size, false), "{name} at {size}: drawn");
                let (hue, _) = file_type_for(name);
                let (top, _) = theme.icon_hue(hue).unwrap();
                let (w, _) = buf.size_px();
                let ink = (200..200 + 2 * size).flat_map(|y| (200..200 + 2 * size).map(move |x| (x, y))).filter(|&(x, y)| {
                    let p = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[y as usize * w as usize + x as usize]);
                    (0..3).all(|c| p[c].abs_diff(top[c]) <= 24)
                }).count();
                assert!(ink > 8, "{name} at {size}: ink in the {hue} hue: {ink}");
            }
        }
    }
}

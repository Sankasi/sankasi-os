//! BL2259 (depth-text-glass.md 4.3): the launcher's real drawn frame, in its grid state and its search state, composited by the
//! compositor's own CPU path over the located brightest and darkest regions of the shipped default wallpaper at 4K, in both themes.
//! 13 px labels must read at 4.5:1 or better; a failure names state, region, theme and ratio. The table is kept in
//! `$SANKASI_ARTEFACT_DIR/bl2259-launcher-contrast.md`.
use super::*;
use sankasi_compositor::shell::glass_validation as gv;
use sankasi_compositor::state::{Rect, ShellKind};

fn apps() -> Vec<AppEntry> {
    ["Calculator", "Calendar", "Files", "Settings", "Terminal", "Text", "Store", "Browser", "Music", "Photos", "Videos", "Weather"]
        .iter()
        .map(|n| AppEntry { app_id: format!("sankasi-{}", n.to_lowercase()), name: n.to_string(), generic_name: None, icon_png: None, instance_count: 0, update_count: 0 })
        .collect()
}

/// The drawn frame as premultiplied RGBA (the launcher draws opaque).
fn rgba(r: &Renderer) -> Vec<u8> {
    r.pixels().iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect()
}

#[test]
fn bl2259_launcher_labels_keep_4_5_to_1_in_the_grid_and_search_states_over_the_brightest_and_darkest_wallpaper_at_4k() {
    let all = apps();
    let mut rows = Vec::new();
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let img = gv::wallpaper(dark);
        for (region, (rx, ry), m) in gv::located(&img, 400, 500, 80, 28, gv::H) {
            // (state, query, the tiles whose labels are read: index among the matches, what it is)
            for (state, query, reads) in [("grid", "", vec![(3usize, "Settings, unselected"), (0, "Calculator, selected")]), ("search \"settings\"", "settings", vec![(0, "Settings result, selected")])] {
                let mut r = Renderer::new(400, 500);
                draw_frame(&mut r, &theme, &all, query, 0, FocusRegion::Results, CategoryFilter::All);
                let rect = Rect { x: rx as i32, y: ry as i32, width: 400, height: 500 };
                let f = gv::composite(&img, ShellKind::Launcher, "sankasi-launcher", rect, dark, rgba(&r));
                let matches = filter_apps(&all, query);
                // the geometry draw_frame lays out, from the same function: the card, the search bar, the category chips (BL2614), the 72 px
                // tiles at 16 px padding; the label sits under the 32 px icon, which is centred in the tile
                let g = grid_geom(400, 500, query, 6, 5);
                let (card_x, grid_y, cols) = (g.card_x as u32, g.grid_y as u32, g.cols);
                for (i, what) in reads {
                    let (col, row) = (i as u32 % cols, i as u32 / cols);
                    let (tx, ty) = (card_x + g.pad + col * g.tile, grid_y + row * g.tile);
                    let label_w = (matches[i].name.len() as u32 * 6).min(g.tile - 8);
                    let (lx, ly) = (tx + (g.tile - label_w) / 2, ty + (g.tile - 32) / 2 + 32 + 4);
                    let at = |x: u32, y: u32| { let k = (((ry + y) * gv::W + rx + x) * 4) as usize; [f[k], f[k + 1], f[k + 2]] };
                    let (fg, bg) = (at(lx + label_w / 2, ly + 5), at(tx + 2, ly + 5));
                    rows.push(gv::Reading { surface: "launcher".into(), region: format!("{region} (at {rx},{ry}, wallpaper luma {m:.0})"), theme: if dark { "dark" } else { "light" }, text: format!("{state}: {what}"), fg, bg, ratio: sankasi_compositor::shell::material_tier::contrast_ratio(fg, bg) });
                }
            }
        }
    }
    gv::artefact("bl2259-launcher-contrast.md", "BL2259: launcher label contrast in the grid and search states over the located brightest and darkest default-wallpaper regions at 3840 x 2160", &rows);
    let bad = gv::failures(&rows);
    assert!(bad.is_empty(), "BL2259: labels under 4.5:1:\n{}", bad.join("\n"));
}

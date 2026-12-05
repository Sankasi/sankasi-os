//! BL1626: headless render of the sidebar: each row shows its colour tile from the spec palette, centred, flat, white glyph,
//! and the selected row keeps the tile colour.
use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn hex(s: &str) -> [f32; 3] {
    let v = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap();
    [(v >> 16 & 255) as f32, (v >> 8 & 255) as f32, (v & 255) as f32]
}

/// icon name -> (top, bottom) parsed from the palette table of the spec itself.
fn palette() -> std::collections::HashMap<String, ([f32; 3], [f32; 3])> {
    // the palette table of the spec, and the Biometrics addendum's row (BL3526, docs/design/settings-icons-biometrics.md)
    let md = [include_str!("../../../docs/design/settings-icons.md"), include_str!("../../../docs/design/settings-icons-biometrics.md")].join("\n");
    let mut m = std::collections::HashMap::new();
    for line in md.lines() {
        let c: Vec<&str> = line.split('|').map(str::trim).collect();
        if c.len() > 5 && c[3].starts_with('#') && c[4].starts_with('#') && c[1] != "Icon name" {
            m.insert(c[1].to_string(), (hex(c[3]), hex(c[4])));
        }
    }
    m
}

fn near(a: [u8; 3], b: [f32; 3], tol: f32) -> bool {
    (0..3).all(|i| (a[i] as f32 - b[i]).abs() <= tol)
}

#[test]
fn bl1626_sidebar_rows_show_spec_colour_tiles_flat_centred_and_selected_keeps_colour() {
    let pal = palette();
    assert!(pal.len() >= 22, "spec palette parsed: {}", pal.len());
    for name in ["obsidian-black", "sankasi-silver"] {
        for scale in [1.0f32, 2.0] {
            let mut theme = Theme::named(name);
            theme.set_accent([53, 105, 189]);
            layout::set_unified(false);
            let state = SettingsState::new();
            let mut frame = Renderer::new_scaled_f(1040, 1000, scale);
            frame.clear(theme.bg);
            let mut font = FontCache::new(13.0);
            draw_sidebar_layer(&mut frame, &theme, &mut font, &mut IconCache::new(), &state, None, std::time::Instant::now(), false);
            let (bw, _) = frame.size_px();
            let px = |x: f32, y: f32| u32_to_rgb_(frame.pixels()[(y.floor() as u32 * bw + x.floor() as u32) as usize]);
            let k = scale;
            for (i, panel) in PANELS.iter().enumerate() {
                let icon = panel.icon_name();
                let (top, bottom) = pal[icon];
                let row_y = layout::sidebar_top() as f32 + i as f32 * 36.0;
                let (tx, ty, s) = (20.0 * k, (row_y + 8.0) * k, 20.0 * k);
                let ctx = format!("{name} scale={scale} row={i} icon={icon} selected={}", i == state.active_panel_index());
                let want = |f: f32| [0, 1, 2].map(|c| top[c] + (bottom[c] - top[c]) * f);
                // gradient colour on the strip left of the glyph, 30..70 % down, and nothing lighter in the top half (flat tile)
                for f in [0.30f32, 0.40, 0.50, 0.60, 0.70] {
                    assert!(near(px(tx + 0.12 * s, ty + f * s), want(f), 7.0), "{ctx}: tile colour at {f}");
                }
                // no inner border / highlight: the pixel just inside the edge equals the one further in
                let edge = px(tx + 1.2 * k, ty + 0.5 * s);
                assert!(near(edge, want(0.5), 7.0), "{ctx}: no inner border");
                // vertical centring: tile rows measured down a column clear of the glyph and the corners
                let col = tx + 0.12 * s;
                let bgref = |y: f32| px(tx - 3.0 * k, y);
                let diff = |a: [u8; 3], b: [u8; 3]| (0..3).map(|c| (a[c] as i32 - b[c] as i32).abs()).sum::<i32>();
                let rows: Vec<f32> = ((row_y * k) as i32 .. ((row_y + 36.0) * k) as i32).map(|r| r as f32)
                    .filter(|&r| diff(px(col, r), bgref(r)) > 10).collect();
                let (first, last) = (*rows.first().unwrap(), *rows.last().unwrap());
                let centre = (first + last + 1.0) / 2.0;
                assert!((centre - (row_y + 18.0) * k).abs() <= 1.0, "{ctx}: tile rows {first}..{last} centre {centre} vs row centre {}", (row_y + 18.0) * k);
                // glyph pixels are white
                let (mut white, mut pure) = (0, 0);
                for yy in 0..(s as i32) { for xx in 0..(s as i32) {
                    let c = px(tx + xx as f32, ty + yy as f32);
                    if c.iter().all(|&v| v >= 150) { white += 1; }
                    if near(c, [255.0; 3], 55.0) { pure += 1; }
                }}
                assert!(pure >= 1 && white as f32 >= 0.01 * s * s, "{ctx}: white glyph pixels {white} (pure {pure})");
                // top half: no band lighter than the gradient (sampled along the strip, every row)
                for r in 0..(0.5 * s) as i32 {
                    let y = ty + 0.25 * s + r as f32 * 0.5;
                    if y < ty + 0.5 * s { assert!(near(px(tx + 0.12 * s, y), want((y - ty) / s), 8.0), "{ctx}: lighter band at {y}"); }
                }
            }
        }
    }
}

fn u32_to_rgb_(p: u32) -> [u8; 3] { [(p >> 16) as u8, (p >> 8) as u8, p as u8] }

/// BL3969: the Focus pane (icon moon) has its tile in the spec palette and its tile file, so bl1626 no longer skips it.
#[test]
fn bl3969_focus_tile_is_in_the_palette_with_its_indigo_gradient() {
    let doc = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design/settings-icons.md")).unwrap();
    let row = doc.lines().find(|l| l.starts_with("| moon |")).expect("moon row in the palette table");
    assert!(row.contains("#4F46E5") && row.contains("#4338CA") && row.contains("#FFFFFF"), "{row}");
    let svg = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../design/icons/settings/settings-moon.svg")).unwrap();
    assert!(svg.contains("#4F46E5") && svg.contains("#4338CA") && svg.contains("rx=\"8.8\""));
}

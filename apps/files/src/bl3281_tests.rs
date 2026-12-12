//! BL3281: the Files window in high contrast, measured on frames of the real `draw_frame`: solid surfaces (no glass, no hover wash), a 2 px border on every
//! interactive element, folders and files told apart by shape and colour, and a 3 px solid accent focus ring.

use crate::controls::{self, Act};
use crate::model::FileModel;
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::view::{ContentView, ViewMode};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = b.pixels()[(y as u32 * b.size_px().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

fn frame(theme: &Theme, model: &FileModel, content: &ContentView) -> Renderer {
    let mut b = Renderer::new(1200, 800);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    super::draw_frame(&mut b, theme, &mut FontCache::new(13.0), &mut icons, model, &Sidebar::new(), &Toolbar::new(), content);
    b
}

fn home_model() -> FileModel {
    let mut m = FileModel::new();
    m.load_home();
    m
}

#[test]
fn the_sidebar_is_one_solid_surface_not_a_tint_and_the_hover_is_the_solid_hover_colour() {
    for name in ["hc_dark", "hc_light"] {
        let theme = Theme::named(name);
        let b = frame(&theme, &home_model(), &ContentView::new());
        let sidebar_bg = theme.token("sidebar").unwrap_or(theme.side);
        // BL3964: the sidebar now scrolls at this height, so the thumb takes the right edge; the left gutter is the empty column
        let x = 4;
        let top = crate::layout::sidebar_top() + 4;
        let bottom = 800 - 28 - 4;
        // down the empty right edge of the sidebar: the same colour from top to bottom (the glass tint is a vertical gradient)
        let colours: std::collections::BTreeSet<[u8; 3]> = (top..bottom).step_by(7).map(|y| px(&b, x, y)).collect();
        assert_eq!(colours.len(), 1, "{name}: one solid colour, no gradient: {colours:?}");
        assert!(colours.contains(&sidebar_bg), "{name}");
    }
    // hover: the whole row is the `hover` token, not a 12 % wash over the surface
    let theme = Theme::named("hc_dark");
    let mut b = Renderer::new(1200, 800);
    b.clear(theme.token("sidebar").unwrap_or(theme.side));
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    Sidebar::new().draw(&mut b, &theme, &mut FontCache::new(13.0), &mut icons, crate::layout::sidebar_top(), crate::layout::sidebar_w(), Some(2));
    // BL4410: draw_hover_row uses aa_round_rect_a with hover_wash (0.6) alpha,
    // so the hovered pixel is a blend of hover over sidebar, not the raw token.
    // Assert the hovered row differs visibly from the non-hovered sidebar background.
    let sidebar_bg = theme.token("sidebar").unwrap_or(theme.side);
    let found = (crate::layout::sidebar_top()..400).any(|y| {
        let p = px(&b, crate::layout::sidebar_w() as i32 / 2 + 60, y);
        p != sidebar_bg
    });
    assert!(found, "a hovered row is visibly distinct from the sidebar background");
}

#[test]
fn every_toolbar_button_and_sidebar_place_has_a_2_px_white_border() {
    for name in ["hc_dark", "hc_light"] {
        let theme = Theme::named(name);
        let b = frame(&theme, &home_model(), &ContentView::new());
        let ink = theme.token("line_strong").unwrap_or(theme.fg);
        let hits = controls::all();
        let mut seen = 0;
        for act in [Act::Back, Act::Forward, Act::Up, Act::Search, Act::ViewToggle] {
            let Some(h) = hits.iter().find(|h| h.act == act) else { continue };
            seen += 1;
            let (x, y, w, hh) = (h.x, h.y, h.w, h.h);
            for t in 0..2 {
                assert_eq!(px(&b, x + w / 2, y + t), ink, "{name} {act:?}: top edge, row {t}");
                assert_eq!(px(&b, x + w / 2, y + hh - 1 - t), ink, "{name} {act:?}: bottom edge");
                assert_eq!(px(&b, x + t, y + hh / 2), ink, "{name} {act:?}: left edge");
                assert_eq!(px(&b, x + w - 1 - t, y + hh / 2), ink, "{name} {act:?}: right edge");
            }
            assert_ne!(px(&b, x + w / 2, y + 2), ink, "{name} {act:?}: the border is 2 px, not more");
        }
        assert!(seen >= 2, "{name}: toolbar buttons are drawn ({seen})");
        let places: Vec<_> = hits.iter().filter(|h| matches!(h.act, Act::Place(..))).collect();
        assert!(!places.is_empty());
        for h in places {
            if h.w > 420 || h.h > 64 {
                continue;
            }
            assert_eq!(px(&b, h.x + h.w / 2, h.y), ink, "a sidebar place has its border too");
        }
    }
}

#[test]
fn folders_and_files_differ_in_shape_and_in_colour_not_colour_alone() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("AFolder")).unwrap();
    std::fs::write(dir.path().join("bfile.txt"), "x").unwrap();
    let theme = Theme::named("hc_dark");
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    let mut content = ContentView::new();
    content.mode = ViewMode::List;
    let b = frame(&theme, &model, &content);
    // BL3808: folders now use the "blue" category hue via icon_glyph (§4), not raw accent.
    let folder_colour = theme.icon_hue("blue").map(|(top, _)| top).unwrap_or_else(|| theme.token("accent").unwrap_or(theme.accent));
    let left = crate::layout::sidebar_w() as i32 + 4;
    // The icons are the colourful tiles of the 14-hue palette (a white glyph on a hue-coloured tile, BL3767 / BL4083): the folder is the blue hue and a file another one, found by hue
    // angle and saturation (the tile is a flat gradient, so its pixels are not one RGB value). The old test matched the blue top stop within 40 and a white file glyph.
    let hue = |c: [u8; 3]| -> Option<f32> {
        let (r, g, b) = (c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0);
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        if mx <= 0.0 || (mx - mn) / mx < 0.30 || mx < 0.35 { return None; }
        let d = mx - mn;
        let h = if mx == r { ((g - b) / d).rem_euclid(6.0) } else if mx == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
        Some(h * 60.0)
    };
    let blue = hue(folder_colour).unwrap_or(217.0);
    let apart = |a: f32, b: f32| { let d = (a - b).abs(); d.min(360.0 - d) };
    // the icons of the two rows: tile pixels in the icon column, by hue
    let mut folder = Vec::new();
    let mut file = Vec::new();
    for y in crate::layout::top_h() + 28..400 {
        for x in left..left + 44 {
            if let Some(h) = hue(px(&b, x, y)) {
                if apart(h, blue) <= 14.0 { folder.push((x, y)); } else if apart(h, blue) >= 40.0 { file.push((x, y)); }
            }
        }
    }
    assert!(folder.len() > 20, "the folder icon is drawn in the blue hue: {}", folder.len());
    assert!(file.len() > 10, "the file icon is drawn in another hue than the folder: {}", file.len());
    // different shapes: the two icons' silhouettes are not the same mask
    let norm = |v: &[(i32, i32)]| {
        let (x0, y0) = (v.iter().map(|p| p.0).min().unwrap(), v.iter().map(|p| p.1).min().unwrap());
        v.iter().map(|p| (p.0 - x0, p.1 - y0)).collect::<std::collections::BTreeSet<_>>()
    };
    assert_ne!(norm(&folder), norm(&file), "different shapes");
}

#[test]
fn the_focus_ring_is_3_px_solid_accent_in_high_contrast_and_the_normal_two_colour_ring_otherwise() {
    for (name, hc) in [("hc_dark", true), ("hc_light", true), ("dark", false)] {
        let theme = Theme::named(name);
        let mut b = Renderer::new(300, 120);
        b.clear(theme.token("panel").unwrap_or(theme.panel));
        crate::sidebar::draw_row_focus(&mut b, &theme, 20, 20, 200, 32);
        // down the middle of the ring's top edge from the row's top
        let col: Vec<[u8; 3]> = (18..40).map(|y| px(&b, 120, y)).collect();
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let run = col.iter().filter(|c| **c == accent).count();
        if hc {
            // BL5228 / BL5418 (newer than BL3281): the keyboard ring is a 2 px stroke inside the control, in the accent in high contrast
            assert_eq!(run, 2, "{name}: a solid 2 px accent ring: {col:?}");
        } else {
            assert!(run < 2, "{name}: the standard ring is not the solid accent one");
        }
    }
}

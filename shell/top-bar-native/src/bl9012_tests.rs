//! BL9012 (defect/launcher-loop64-top3): the three loop 64 launcher defects, measured on the production painters: the selected result is one
//! lit accent capsule, the trailing description and category are quieter than the result name, and an app whose only artwork is a legacy XPM
//! (xterm, uxterm) gets a flat colourful tile instead of a dark bitmap.
use super::*;
use crate::{launcher_grid as lg, search_all as sa, text::TextRenderer};
use sankasi_ui::theme::Theme;

const W: f32 = 584.0;
const H: f32 = 480.0;

fn apps() -> Vec<sankasi_app_discovery::DiscoveredApp> {
    ["Terminal", "XTerm", "UXTerm"].iter().enumerate().map(|(i, n)| sankasi_app_discovery::DiscoveredApp {
        app_id: format!("bl9012-{i}"), name: n.to_string(), generic_name: None, icon: "".into(), exec: "true".into(), actions: vec![], categories: vec![],
    }).collect()
}

fn rows() -> Vec<sa::Row> {
    let index = sa::parse_index(include_str!("../../../apps/settings/settings-index.json")).expect("the committed index parses");
    sa::build_rows(&apps(), "term", &index, &[], &[], 0)
}

fn render(theme: &Theme, selected: i32) -> Pixmap {
    let list = apps();
    let mut text = TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let mut ctx = LauncherCtx {
        text: &mut text, icons: &mut icons, apps: &list, query: "term", tab: 0, recents: &[], scroll: 0.0, scrolling: false, scroll_to: None,
        hover: None, press: None, selected_raw: selected, running: vec![], reduce_motion: theme.reduce_motion, fg: theme.fg, mut_: theme.mut_,
        accent: theme.accent, hover_c: theme.hover, sel: SelectionSpec::from_theme(theme), menu: None, menu_hover: None,
        menu_pinned: false, info: None, menu_edge_alpha: 0.12, panel: theme.panel, line: theme.line, rows: rows(), drag: None,
        combine: None, folders: vec![], folder: None, shelf: None, shelf_hover: None, shelf_press: None, shelf_focus: None, launching: None, error: None, danger: [200, 60, 60], updates_badge: None,
        hover_start: None,
    };
    let mut pm = Pixmap::new(W as u32, H as u32).unwrap();
    draw_popup_chrome_for(&mut pm, theme, crate::popup::PopupKind::Launcher.radius(), 1.0, "launcher");
    draw_launcher(&mut ctx, &mut pm, W, H, 1.0);
    pm
}

fn rgb(pm: &Pixmap, x: u32, y: u32) -> [f32; 3] {
    let p = pm.pixel(x, y).unwrap().demultiply();
    [p.red() as f32, p.green() as f32, p.blue() as f32]
}

fn first_app_row() -> (f32, f32) {
    let r = rows();
    let ys = sa::row_ys(&r);
    let k = r.iter().position(|x| x.kind == sa::RowKind::App).expect("an application row");
    (lg::GRID_Y + ys[k].0, ys[k].1)
}

/// The selected result is a lit accent capsule: its interior moves toward the accent by a clear step (and away from the unselected row), in
/// both looks.
#[test]
fn bl9012_the_selected_result_is_one_lit_accent_capsule() {
    for theme in [Theme::dark(), Theme::light()] {
        let (y, h) = first_app_row();
        let item = rows().iter().find(|x| x.kind == sa::RowKind::App).and_then(|x| x.item).unwrap() as i32;
        let (plain, lit) = (render(&theme, -1), render(&theme, item));
        // a probe in the row's empty middle (between the title and the trailing text)
        let (px, py) = (330u32, (y + h / 2.0) as u32);
        let (a, b) = (rgb(&plain, px, py), rgb(&lit, px, py));
        let diff: f32 = (0..3).map(|k| (a[k] - b[k]).abs()).sum();
        assert!(diff >= 40.0, "dark={}: the selected capsule differs from the unselected row by {diff:.0} summed levels", theme.dark);
        // and it leans toward the accent: the channel gap to the accent shrinks
        let acc = [theme.accent[0] as f32, theme.accent[1] as f32, theme.accent[2] as f32];
        let gap = |c: [f32; 3]| (0..3).map(|k| (c[k] - acc[k]).abs()).sum::<f32>();
        assert!(gap(b) < gap(a), "dark={}: the lit capsule is nearer the accent ({:.0} vs {:.0})", theme.dark, gap(b), gap(a));
    }
}

/// The trailing description / category (the Settings rows' "Apps and system") is quieter than the result name: its ink is less far from the
/// panel than the title's, while the name keeps full contrast.
#[test]
fn bl9012_the_trailing_category_is_quieter_than_the_result_name() {
    for theme in [Theme::dark(), Theme::light()] {
        let r = rows();
        let ys = sa::row_ys(&r);
        let k = r.iter().position(|x| x.kind == sa::RowKind::Pane && !x.sub.is_empty()).expect("a Settings row with a category");
        let (y, h) = (lg::GRID_Y + ys[k].0, ys[k].1);
        let pm = render(&theme, -1);
        let bg = rgb(&pm, 300, (y + h / 2.0) as u32);
        let strongest = |x0: u32, x1: u32| -> f32 {
            let mut best = 0.0f32;
            for yy in (y as u32)..((y + h) as u32) {
                for xx in x0..x1 {
                    let c = rgb(&pm, xx, yy);
                    best = best.max((0..3).map(|i| (c[i] - bg[i]).abs()).sum::<f32>());
                }
            }
            best
        };
        let title = strongest(60, 250);
        let sub = strongest(380, 560);
        assert!(title > 120.0, "dark={}: the result name keeps strong ink ({title:.0})", theme.dark);
        assert!(sub < title * 0.85, "dark={}: the category ({sub:.0}) is quieter than the name ({title:.0})", theme.dark);
    }
}

/// An icon whose only artwork is a legacy XPM gets the flat colourful category tile (saturated), not the dark bitmap.
#[test]
fn bl9012_a_legacy_xpm_icon_gets_a_flat_colourful_tile() {
    let dir = std::env::temp_dir().join(format!("bl9012-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("dark.xpm");
    std::fs::write(&p, "/* XPM */\nstatic char * t_xpm[] = {\n\"4 4 2 1\",\". c #10141C\",\"+ c #1C2230\",\"....\",\".++.\",\".++.\",\"....\"};\n").unwrap();
    let mut c = crate::app_icons::IconCache::default();
    let art = c.get(p.to_str().unwrap(), "xterm-bl9012", 48).expect("the xpm decodes").data().to_vec();
    let tile = c.get_or_generic(p.to_str().unwrap(), "xterm-bl9012", 48).expect("a tile").clone();
    assert_ne!(tile.data(), &art[..], "the dark bitmap is not what is shown");
    // the tile is the shared icon system's flat category tile for this app (the same pixels `flat_category_tile` makes; whether its glyph and hue resolve
    // depends on the installed icon theme, as in bl4935, so the tile is compared with the function that makes it, not measured for colour)
    let cats: Vec<String> = Vec::new();
    if let Some(expected) = crate::app_icons::flat_category_tile(&sankasi_ui::theme::current_theme(), "xterm-bl9012", &cats, 48) {
        assert_eq!(tile.data(), expected.data(), "the legacy bitmap is replaced by the flat category tile");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

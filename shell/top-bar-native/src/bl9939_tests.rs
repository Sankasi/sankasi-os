//! BL9939 (design review 15 Dec: "I need to see all apps by scrolling"): the launcher's grid as it is drawn at a scroll position: the last
//! apps at the end, the scrollbar only while it is up, no "1-21 of 22" line, and nothing of the grid over the search field.
use super::*;
use crate::{launcher_grid as lg, launcher_scroll as ls};
use tiny_skia::{Color, Pixmap};

const BG: [u8; 3] = [0x22, 0x27, 0x30];
const PW: f32 = 584.0;
const PH: f32 = 480.0;

fn apps(n: usize) -> Vec<sankasi_app_discovery::DiscoveredApp> {
    (1..=n)
        .map(|i| sankasi_app_discovery::DiscoveredApp {
            app_id: format!("bl9939-{i}"),
            name: format!("Fake {i:02}"), generic_name: None,
            icon: String::new(),
            exec: "true".into(),
            actions: vec![],
            categories: vec![],
        })
        .collect()
}

fn render(n: usize, pos: f32, bar: f32, scale: f32) -> Pixmap {
    let (pw, ph, list) = (PW, PH, &apps(n)[..]);
    let mut pm = Pixmap::new((pw * scale) as u32, (ph * scale) as u32).unwrap();
    pm.fill(Color::from_rgba8(BG[0], BG[1], BG[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let sel = SelectionSpec::from_theme(&sankasi_ui::theme::Theme::dark());
    let mut ctx = LauncherCtx {
        text: &mut text, icons: &mut icons, apps: list, query: "", tab: 0, recents: &[],
        scroll: pos, scrolling: false, scroll_to: Some((pos, bar)), hover: None, press: None, selected_raw: -1,
        running: vec![], reduce_motion: true,
        fg: [0xE8, 0xEA, 0xED], mut_: [0x9A, 0xA0, 0xA8], accent: [0x6E, 0xA8, 0xD7],
        hover_c: [0x2A, 0x2F, 0x38],
        sel,
        menu_edge_alpha: material_value("popover", "edge_alpha", true, 0.12),
        menu: None, menu_hover: None, menu_pinned: false, info: None,
        panel: BG, line: [0x3A, 0x40, 0x4A], rows: vec![],
        drag: None, combine: None, shelf: None, shelf_hover: None, shelf_press: None, shelf_focus: None, launching: None, error: None, danger: [200, 60, 60], updates_badge: None,
        folders: vec![], folder: None,
                hover_start: None,
    };
    draw_launcher(&mut ctx, &mut pm, pw, ph, scale);
    pm
}

/// Pixels that are not the background in the logical rectangle.
fn ink(pm: &Pixmap, (x, y, w, h): (f32, f32, f32, f32), scale: f32) -> usize {
    let mut n = 0;
    for py in (y * scale) as u32..(((y + h) * scale) as u32).min(pm.height()) {
        for px in (x * scale) as u32..(((x + w) * scale) as u32).min(pm.width()) {
            let p = pm.pixel(px, py).unwrap();
            n += ([p.red(), p.green(), p.blue()] != BG) as usize;
        }
    }
    n
}

#[test]
fn bl9939_the_grid_is_drawn_to_its_last_app_and_the_bar_only_while_it_is_up() {
    for scale in [1.0_f32, 2.0] {
        let end = ls::max_scroll(PH, 60);
        let gutter = (PW - 12.0, lg::GRID_Y, 12.0, ls::viewport_h(PH));
        let (top, bottom, with_bar) = (render(60, 0.0, 0.0, scale), render(60, end, 0.0, scale), render(60, end, 1.0, scale));
        assert_eq!((ink(&top, gutter, scale), ink(&bottom, gutter, scale)), (0, 0), "no bar at rest");
        let thumb = ls::thumb(PW, PH, 60, end).unwrap();
        assert!(ink(&with_bar, thumb, scale) as f32 > thumb.2 * thumb.3 * scale * scale * 0.8, "the bar stands at the end");
        // the last app's tile: 60 = row 8, column 3
        let (x, _, w, h) = lg::tile_rect(59 % lg::COLS, PW);
        let last = (x, lg::GRID_Y + ((59 / lg::COLS) as f32 - end) * ls::PITCH, w, h);
        assert!(last.1 + h <= PH, "whole: {last:?}");
        assert!(ink(&bottom, last, scale) > 300, "the last app is drawn");
        let beside = (lg::tile_rect(59 % lg::COLS + 1, PW).0, last.1, w, h);
        assert_eq!(ink(&bottom, beside, scale), 0, "and nothing after it");
        // the search field is the same whatever the scroll
        let field = |pm: &Pixmap| pm.data()[..(lg::GRID_Y * scale) as usize * pm.width() as usize * 4].to_vec();
        assert_eq!(field(&top), field(&render(60, 1.5, 0.0, scale)), "the grid passes under nothing of the search field");
        // where the page count stood there is only padding now
        assert_eq!(ink(&bottom, (0.0, PH - lg::PAD + 1.0, PW, lg::PAD - 1.0), scale), 0, "no page count");
    }
}

/// Writes the grid in the middle of a scroll and at its end, scale 2, to `BL9937_OUT`, to look at.
#[test]
#[ignore = "writes a picture"]
fn bl9939_preview() {
    let Ok(dir) = std::env::var("BL9937_OUT") else { return };
    render(60, 2.4, 1.0, 2.0).save_png(format!("{dir}/scroll-mid.png")).unwrap();
    render(60, ls::max_scroll(PH, 60), 1.0, 2.0).save_png(format!("{dir}/scroll-end.png")).unwrap();
}

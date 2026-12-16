//! BL9015 (defect/launcher-grid-names): the launcher grid shows a name on up to two centred lines like macOS Launchpad and shortens only a very long name,
//! in the middle. Measured on the production painter with names of 9, 15 and 28 characters. The launcher popup is 584 px wide on a 1920 and on a 1280 px
//! output alike (`PopupKind::Launcher.width()`), at 1x and 2x.
use super::*;
use crate::{launcher_grid as lg, text::TextRenderer};
use sankasi_ui::theme::Theme;

const NINE: &str = "Documents";
const FIFTEEN: &str = "Document Viewer";
const TWENTY_EIGHT: &str = "Photo Editing Studio Premium";

fn apps() -> Vec<sankasi_app_discovery::DiscoveredApp> {
    [NINE, FIFTEEN, TWENTY_EIGHT].iter().enumerate().map(|(i, n)| sankasi_app_discovery::DiscoveredApp {
        app_id: format!("bl9015-{i}"), name: n.to_string(), generic_name: None, icon: "".into(), exec: "true".into(), actions: vec![], categories: vec![],
    }).collect()
}

fn render(theme: &Theme, scale: f32) -> Pixmap {
    let list = apps();
    let mut text = TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let mut ctx = LauncherCtx {
        text: &mut text, icons: &mut icons, apps: &list, query: "", tab: 0, recents: &[], scroll: 0.0, scrolling: false, scroll_to: None,
        hover: None, press: None, selected_raw: -1, running: vec![], reduce_motion: theme.reduce_motion, fg: theme.fg, mut_: theme.mut_,
        accent: theme.accent, hover_c: theme.hover, sel: SelectionSpec::from_theme(theme), menu: None, menu_hover: None,
        menu_pinned: false, info: None, menu_edge_alpha: 0.12, panel: theme.panel, line: theme.line, rows: vec![], drag: None,
        combine: None, folders: vec![], folder: None, shelf: None, shelf_hover: None, shelf_press: None, shelf_focus: None, launching: None, error: None, danger: [200, 60, 60], updates_badge: None,
        hover_start: None,
    };
    let (w, h) = (crate::popup::PopupKind::Launcher.width() as f32, crate::popup::PopupKind::Launcher.height() as f32);
    let mut pm = Pixmap::new((w * scale) as u32, (h * scale) as u32).unwrap();
    draw_popup_chrome_for(&mut pm, theme, crate::popup::PopupKind::Launcher.radius(), scale, "launcher");
    draw_launcher(&mut ctx, &mut pm, w, h, scale);
    pm
}

fn measurer() -> impl Fn(f32, &str) -> f32 {
    let text = std::cell::RefCell::new(TextRenderer::new(13.0));
    move |_size, t| text.borrow_mut().measure_width(t)
}

/// The label rule: 9 characters fit one line whole, 15 go on two whole lines, 28 are shortened in the middle (two lines at most), every line within the column.
#[test]
fn bl9015_names_of_9_15_and_28_characters_wrap_to_two_lines_and_only_the_long_one_is_shortened() {
    let m = measurer();
    for pw in [584.0f32] {
        let w = lg::label_width(pw);
        let one = lg::wrap_tile_label(NINE, w, &m).0;
        assert_eq!(one, vec![NINE.to_string()], "9 characters: one line, whole");
        let two = lg::wrap_tile_label(FIFTEEN, w, &m).0;
        assert_eq!(two, vec!["Document".to_string(), "Viewer".to_string()], "15 characters: two whole lines");
        let long = lg::wrap_tile_label(TWENTY_EIGHT, w, &m).0;
        assert!(long.len() <= 2 && long.last().unwrap().contains('\u{2026}'), "28 characters: shortened in the middle: {long:?}");
        assert!(long.last().unwrap().ends_with("mium") || long.last().unwrap().ends_with("um"), "the end of the name survives: {long:?}");
        assert_eq!(long.len(), 2, "two lines: {long:?}");
        for line in one.iter().chain(&two).chain(&long) {
            assert!(m(13.0, line) <= w + 0.5, "{line:?} is {:.1} px, the column is {w:.1}", m(13.0, line));
        }
    }
}

/// On a 1920 and a 1280 px output the launcher popup is the same 584 px; rendered at 1x and 2x, the 15 and 28 character names put ink on the second label
/// line of their own tile and none outside their column, while the 9 character name leaves the second line empty.
#[test]
fn bl9015_the_painted_grid_shows_two_label_lines_inside_each_column() {
    assert_eq!(crate::popup::PopupKind::Launcher.width(), 584, "the launcher is 584 px wide on a 1920 and on a 1280 px output");
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0f32, 2.0] {
            let pm = render(&theme, scale);
            let label_y = lg::GRID_Y + lg::ICON_TOP + lg::ICON_PX + lg::ICON_GAP;
            // ink in a band: pixels differing from the band's own most common colour (the frosted backing), over the tile column
            let ink = |x0: f32, x1: f32, y0: f32, y1: f32| -> usize {
                let mut seen = std::collections::HashMap::new();
                for y in (y0 * scale) as u32..(y1 * scale) as u32 {
                    for x in (x0 * scale) as u32..(x1 * scale) as u32 {
                        *seen.entry(pm.pixel(x, y).unwrap().red() / 6).or_insert(0usize) += 1;
                    }
                }
                let total: usize = seen.values().sum();
                total - seen.values().copied().max().unwrap_or(0)
            };
            let line2 = (label_y + lg::LABEL_LINE_H + 1.0, label_y + 2.0 * lg::LABEL_LINE_H - 1.0);
            // the grid is sorted by name: Documents, Document Viewer, Photo Editing Studio Premium
            for (i, expect_two) in [(0usize, false), (1, true), (2, true)] {
                let (tx, _, tw, _) = lg::tile_rect(i, 584.0);
                let second = ink(tx, tx + tw, line2.0, line2.1);
                if expect_two {
                    assert!(second > 10, "{} theme dark={} {scale}x: name {i} has a second label line ({second} ink px; first line {} px)", i, theme.dark, ink(tx, tx + tw, label_y, label_y + lg::LABEL_LINE_H));
                } else {
                    assert!(second <= 2, "{} theme dark={} {scale}x: the 9 character name leaves the second line empty ({second} ink px)", i, theme.dark);
                }
                // nothing of this name outside its column: the gutter to the right of the tile (between it and the next) stays clear of label ink
                let gutter = ink(tx + tw + 1.0, tx + tw + 3.0, label_y, line2.1);
                assert!(gutter <= 4, "name {i} stays inside its column ({gutter} ink px in the gutter)");
            }
        }
    }
}

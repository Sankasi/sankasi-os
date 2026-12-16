//! BL1705: launcher tiles show 32 px artwork (64 px at 2x), names get two lines before any ellipsis, only one
//! emphasis element (the search field's ring) shows at rest, and terminal variants are one entry. Through the
//! production tile painter and label fitter.
use super::*;
use crate::launcher_grid as lg;
use tiny_skia::{Color, Pixmap};

const BG: [u8; 3] = [0x22, 0x27, 0x30];

fn apps(names: &[&str]) -> Vec<sankasi_app_discovery::DiscoveredApp> {
    names
        .iter()
        .enumerate()
        .map(|(i, n)| sankasi_app_discovery::DiscoveredApp {
            app_id: format!("bl1705-{i}"),
            name: n.to_string(), generic_name: None,
            icon: String::new(),
            exec: "true".into(),
            actions: vec![],
            categories: vec![],
        })
        .collect()
}

fn render(list: &[sankasi_app_discovery::DiscoveredApp], scale: f32, selected_raw: i32) -> (Pixmap, Rgb) {
    let (pw, ph) = (584.0_f32, 480.0_f32);
    let mut pm = Pixmap::new((pw * scale) as u32, (ph * scale) as u32).unwrap();
    pm.fill(Color::from_rgba8(BG[0], BG[1], BG[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let sel = SelectionSpec::from_theme(&sankasi_ui::theme::Theme::dark());
    let ring = sel.focus_ring;
    let mut ctx = LauncherCtx {
        text: &mut text, icons: &mut icons, apps: list, query: "", tab: 0, recents: &[],
        scroll: 0.0, scrolling: false, scroll_to: None, hover: None, press: None, selected_raw,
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
    (pm, ring)
}

fn with_ctx<T>(f: impl FnOnce(&mut LauncherCtx) -> T) -> T {
    let list: Vec<sankasi_app_discovery::DiscoveredApp> = vec![];
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let mut ctx = LauncherCtx {
        text: &mut text, icons: &mut icons, apps: &list, query: "", tab: 0, recents: &[],
        scroll: 0.0, scrolling: false, scroll_to: None, hover: None, press: None, selected_raw: -1,
        running: vec![], reduce_motion: true,
        fg: [0xE8, 0xEA, 0xED], mut_: [0x9A, 0xA0, 0xA8], accent: [0x6E, 0xA8, 0xD7],
        hover_c: [0x2A, 0x2F, 0x38],
        sel: SelectionSpec::from_theme(&sankasi_ui::theme::Theme::dark()),
        menu_edge_alpha: material_value("popover", "edge_alpha", true, 0.12),
        menu: None, menu_hover: None, menu_pinned: false, info: None,
        panel: BG, line: [0x3A, 0x40, 0x4A], rows: vec![],
        drag: None, combine: None, shelf: None, shelf_hover: None, shelf_press: None, shelf_focus: None, launching: None, error: None, danger: [200, 60, 60], updates_badge: None,
        folders: vec![], folder: None,
                hover_start: None,
    };
    f(&mut ctx)
}

/// BL9015 (coordinator ruling 12 Dec (BL9015 wins)): every label is one or two centred lines at the 13 px body size, broken at spaces; only a name that
/// does not fit two lines is shortened, in the middle; nothing shrinks (the full name is the tooltip).
#[test]
fn every_tile_label_is_one_or_two_lines_at_13px_shortened_in_the_middle_never_shrunk() {
    let (_, tile_w, _) = lg::columns(584.0);
    let label_w = tile_w - 2.0;
    with_ctx(|ctx| {
        for name in ["Files", "Firefox ESR", "ImageMagick", "NVIDIA X Server Settings", "Supercalifragilistic Expialidocious Application Suite"] {
            let (lines, size) = fit_tile_label(ctx, name, label_w);
            // BL5158 (reopened) supersedes BL2091: tile labels wrap at word boundaries onto up to two lines (macOS Launchpad), at the
            // 13 px body size, and only ellipsize as a last resort
            assert!((1..=2).contains(&lines.len()), "{name}: one or two lines: {lines:?}");
            // BL9015 (coordinator ruling 12 Dec (BL9015 wins)): the one 13 px size, never shrunk (the BL5158 step-down through LABEL_SIZES is retired)
            assert_eq!(size, lg::LABEL_SIZE, "{name}: the one label size");
            ctx.text.metrics = cosmic_text::Metrics::new(size, lg::LABEL_LINE_H);
            for line in &lines {
                assert!(ctx.text.measure_width(line) <= label_w, "{name}: {line:?} fits the label width");
            }
            let ellipsized = lines.iter().any(|l| l.contains('\u{2026}')); // BL9015: shortened in the middle
            if !ellipsized {
                assert_eq!(lines.join(" "), name, "{name}: nothing is lost when no ellipsis is drawn");
            }
        }
        let (long, _) = fit_tile_label(ctx, "Supercalifragilistic Expialidocious Application Suite", label_w);
        assert!(long.iter().any(|l| l.contains('\u{2026}')), "a name that does not fit two lines is shortened (BL9015: in the middle): {long:?}");
        assert!(crate::draw::label_is_cut(ctx.text, "Supercalifragilistic Expialidocious Application Suite", label_w));
        assert!(!crate::draw::label_is_cut(ctx.text, "Files", label_w));
    });
}

/// BL2091: the tooltip carrying a cut label's full name sits under the tile's label inside the popup, above the tile at the bottom.
#[test]
fn the_label_tooltip_stays_inside_the_popup_and_flips_above_at_the_bottom() {
    let (pw, ph) = (584.0, 480.0);
    let (tx, ty, tw, _) = lg::tile_rect(0, pw);
    let (x, y, w, h) = lg::tooltip_rect(tx, ty, tw, 120.0, pw, ph);
    assert!(x >= lg::TIP_EDGE && x + w <= pw - lg::TIP_EDGE, "inside the popup horizontally: {x} {w}");
    assert_eq!(h, lg::TIP_SIZE + 2.0 * lg::TIP_PAD_Y);
    assert!(y > ty + lg::ICON_TOP + lg::ICON_PX + lg::ICON_GAP, "under the label");
    let (_, y2, _, h2) = lg::tooltip_rect(tx, ph - 60.0, tw, 120.0, pw, ph);
    assert!(y2 + h2 <= ph - lg::TIP_EDGE && y2 < ph - 60.0, "flips above the tile near the bottom: {y2}");
    let (x3, _, w3, _) = lg::tooltip_rect(pw - 40.0, ty, 40.0, 300.0, pw, ph);
    assert!(x3 + w3 <= pw - lg::TIP_EDGE);
}

#[test]
fn tile_artwork_is_32px_logical_and_64px_at_2x() {
    assert_eq!(lg::ICON_PX, 32.0);
    for (scale, want) in [(1.0_f32, 32u32), (2.0, 64)] {
        let px = (lg::ICON_PX * scale).round() as u32;
        assert_eq!(px, want);
        // the bitmap the tile asks the icon cache for, when the theme has artwork
        with_ctx(|ctx| {
            if let Some(bitmap) = ctx.icons.get_or_generic("", "bl1705-app", px) {
                assert_eq!((bitmap.width(), bitmap.height()), (want, want), "icon bitmap size at scale {scale}");
            }
        });
        // and what the painted tile shows (the monogram tile when no theme icon exists, which is also 32 px): the artwork box
        let list = apps(&["Files", "Terminal"]);
        let (pm, _) = render(&list, scale, -1);
        let (tx, ty, tw, _) = lg::tile_rect(0, 584.0);
        let label_top = ty + lg::ICON_TOP + lg::ICON_PX + 3.0; // just under the artwork, above the name
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
        for y in ((ty * scale) as u32)..((label_top * scale) as u32) {
            for x in (((tx + 2.0) * scale) as u32)..(((tx + tw - 2.0) * scale) as u32) {
                let p = pm.pixel(x, y).unwrap();
                if [p.red(), p.green(), p.blue()] != BG {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        assert!(x0 != u32::MAX, "artwork is painted at scale {scale}");
        let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
        assert!(w.abs_diff(want) <= 2 && h.abs_diff(want) <= 2, "the artwork is {w} x {h} px at scale {scale}, want {want}");
        let top = (y0 as f32 / scale - ty).round();
        assert!((top - lg::ICON_TOP).abs() <= 1.0, "the artwork starts {top} px below the tile top");
    }
}

#[test]
fn at_rest_only_the_search_field_carries_a_ring() {
    let list = apps(&["Files", "Terminal", "Settings"]);
    for scale in [1.0_f32, 2.0] {
        let (rest, ring) = render(&list, scale, -1);
        let grid_top = (lg::GRID_Y * scale) as u32;
        let count = |pm: &Pixmap, y0: u32, y1: u32| {
            (y0..y1.min(pm.height()))
                .flat_map(|y| (0..pm.width()).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    let p = pm.pixel(x, y).unwrap();
                    [p.red(), p.green(), p.blue()] == ring
                })
                .count()
        };
        // BL5032: count only the tile-EDGE band, where an outline is drawn (2 px ring inset 1).
        // The whole-grid scan false-positives on the BL4935 flat category tiles' artwork: the white
        // glyph's antialiased pixels over the gradient stops can land exactly on the focus_ring
        // colour, and those sit far inside the tile, never on an outline.
        let band = |pm: &Pixmap, y0: u32, y1: u32| {
            let edges = (0..3).flat_map(|vi| {
                let (tx, ty, tw, th) = lg::tile_rect(vi, 584.0);
                let b = 6.0 * scale;
                [(tx, ty, b, th), (tx + tw - b, ty, b, th), (tx, ty, tw, b), (tx, ty + th - b, tw, b)]
            });
            edges.map(|(ex, ey, ew, eh)| {
                ((ey.max(y0 as f32) as u32)..(ey + eh).min(y1 as f32).min(pm.height() as f32) as u32)
                    .flat_map(move |y| ((ex * scale) as u32)..(((ex + ew) * scale) as u32).min(pm.width()))
                    .filter(move |&x| {
                        let p = pm.pixel(x, (ey * scale) as u32).unwrap();
                        [p.red(), p.green(), p.blue()] == ring
                    })
                    .count()
            }).sum::<usize>()
        };
        assert_eq!(band(&rest, grid_top, rest.height()), 0, "no tile outline at rest, scale {scale}");
        // BL5155: the search field now uses glass_control_rgba8 rendering instead of
        // an accent-color ring. Check for non-background pixels in the search area
        // that indicate the glass control surface is painted.
        let glass_pixels = (0..(lg::GRID_Y * scale) as u32)
            .flat_map(|y| (0..rest.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let p = rest.pixel(x, y).unwrap();
                [p.red(), p.green(), p.blue()] != BG
            })
            .count();
        assert!(glass_pixels > 50, "BL5155: the search field's glass control surface is painted ({glass_pixels} non-bg pixels)");
        // a key press selects a tile: then it has its ring (and the control proves the count above can see it)
        let (keyed, _) = render(&list, scale, 0);
        assert!(band(&keyed, grid_top, keyed.height()) > 20, "the keyboard selection shows the ring");
    }
}

#[test]
fn terminal_variants_are_one_folder_when_nothing_is_arranged() {
    use crate::launcher_layout::{group_terminals, resolve, Item, Layout, TERMINAL_FOLDER};
    let mut list = apps(&["Files", "UXTerm", "XTerm", "Zeal"]);
    list[1].categories = vec!["System".into(), "TerminalEmulator".into()];
    list[2].categories = vec!["System".into(), "TerminalEmulator".into()];
    let mut layout = Layout::default();
    assert!(group_terminals(&list, &mut layout));
    assert_eq!(layout.folders.len(), 1);
    assert_eq!(layout.folders[0].name, TERMINAL_FOLDER);
    assert_eq!(layout.folders[0].apps, vec!["bl1705-1".to_string(), "bl1705-2".to_string()]);
    let tiles = resolve(&list, &layout);
    assert_eq!(tiles.len(), 3, "Files, Zeal and one Terminal folder");
    assert!(matches!(tiles.last(), Some(Item::Folder(0))));
    // a saved arrangement is respected, and a single terminal is just an app
    assert!(!group_terminals(&list, &mut layout));
    let mut one = apps(&["Files", "XTerm"]);
    one[1].categories = vec!["TerminalEmulator".into()];
    assert!(!group_terminals(&one, &mut Layout::default()));
}

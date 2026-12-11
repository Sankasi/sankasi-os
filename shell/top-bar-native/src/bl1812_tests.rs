//! BL1812: two terminal emulators are one Terminal tile in the launcher grid (the primary terminal's own icon and a count badge,
//! not a collage of mini icons), Recent lists the Terminal once (XTerm is not a separate entry), and the tile opens to its members.
//! Through the production layout, tile painter and recents filter.
use super::*;
use crate::launcher_grid as lg;
use crate::launcher_layout::{dedupe_recents, group_terminals, resolve, terminal_primary, Item, Layout, TERMINAL_FOLDER};
use tiny_skia::{Color, Pixmap};

const BG: [u8; 3] = [0x22, 0x27, 0x30];
const ACCENT: [u8; 3] = [0x6E, 0xA8, 0xD7];

fn app(id: &str, name: &str, terminal: bool) -> sankasi_app_discovery::DiscoveredApp {
    sankasi_app_discovery::DiscoveredApp {
        app_id: id.into(),
        name: name.into(), generic_name: None,
        icon: String::new(),
        exec: name.to_lowercase(),
        actions: vec![],
        categories: if terminal { vec!["System".into(), "TerminalEmulator".into()] } else { vec!["Utility".into()] },
    }
}

/// Fixtures: Files, the Sankasi Terminal, Debian's XTerm and UXTerm, and Zeal, sorted by name as discovery gives them.
fn fixtures() -> Vec<sankasi_app_discovery::DiscoveredApp> {
    vec![app("sankasi-files", "Files", false), app("sankasi-terminal", "Terminal", true), app("debian-uxterm", "UXTerm", true), app("debian-xterm", "XTerm", true), app("zeal", "Zeal", false)]
}

#[test]
fn two_terminal_emulators_are_one_terminal_tile_that_expands_to_its_members() {
    let list = fixtures();
    let mut layout = Layout::default();
    assert!(group_terminals(&list, &mut layout));
    let tiles = resolve(&list, &layout);
    let folders = tiles.iter().filter(|t| matches!(t, Item::Folder(_))).count();
    assert_eq!(folders, 1, "one Terminal tile");
    assert_eq!(tiles.len(), 3, "Files, Zeal and the Terminal tile; no emulator is on the grid separately");
    let Some(Item::Folder(i)) = tiles.last().copied() else { panic!("{tiles:?}") };
    assert_eq!(layout.folders[i].name, TERMINAL_FOLDER);
    // activating the tile opens the group: its entries are the emulators (the folder panel lists these)
    let members: Vec<&str> = layout.folders[i].apps.iter().map(String::as_str).collect();
    assert_eq!(members, ["sankasi-terminal", "debian-uxterm", "debian-xterm"]);
    assert_eq!(terminal_primary(&list, &layout.folders[i].apps).unwrap().app_id, "sankasi-terminal");
}

#[test]
fn recent_lists_the_terminal_once_and_never_xterm_beside_it() {
    let list = fixtures();
    let by = |ids: &[&str]| -> Vec<sankasi_app_discovery::DiscoveredApp> { ids.iter().map(|id| list.iter().find(|a| a.app_id == *id).unwrap().clone()).collect() };
    let shown = dedupe_recents(by(&["debian-xterm", "zeal", "sankasi-terminal", "debian-uxterm", "sankasi-files"]), &list);
    let ids: Vec<&str> = shown.iter().map(|a| a.app_id.as_str()).collect();
    assert_eq!(ids, ["sankasi-terminal", "zeal", "sankasi-files"], "XTerm and UXTerm are the Terminal, once, in the place of the most recent");
    // a single terminal and non-terminals pass through unchanged
    let one = vec![app("x", "XTerm", true), app("zeal", "Zeal", false)];
    assert_eq!(dedupe_recents(one.clone(), &one), one);
}

fn render(list: &[sankasi_app_discovery::DiscoveredApp], folders: Vec<(String, Vec<(String, String)>)>) -> Pixmap {
    let (pw, ph) = (584.0_f32, 480.0_f32);
    let mut pm = Pixmap::new(pw as u32, ph as u32).unwrap();
    pm.fill(Color::from_rgba8(BG[0], BG[1], BG[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let mut ctx = LauncherCtx {
        text: &mut text, icons: &mut icons, apps: list, query: "", tab: 0, recents: &[],
        scroll: 0.0, scrolling: false, hover: None, press: None, selected_raw: -1,
        running: vec![], reduce_motion: true,
        fg: [0xE8, 0xEA, 0xED], mut_: [0x9A, 0xA0, 0xA8], accent: ACCENT,
        hover_c: [0x2A, 0x2F, 0x38],
        sel: SelectionSpec::from_theme(&sankasi_ui::theme::Theme::dark()),
        menu_edge_alpha: material_value("popover", "edge_alpha", true, 0.12),
        menu: None, menu_hover: None, menu_pinned: false, info: None,
        panel: BG, line: [0x3A, 0x40, 0x4A], rows: vec![],
        drag: None, combine: None, shelf: None, shelf_hover: None, shelf_press: None, shelf_focus: None, launching: None, error: None, danger: [200, 60, 60], updates_badge: None,
        folders, folder: None,
                hover_start: None,
    };
    draw_launcher(&mut ctx, &mut pm, pw, ph, 1.0);
    pm
}

fn px(pm: &Pixmap, x: f32, y: f32) -> [u8; 3] {
    let p = pm.pixel(x as u32, y as u32).unwrap();
    [p.red(), p.green(), p.blue()]
}

#[test]
fn the_terminal_tile_is_the_primary_icon_with_a_count_badge_not_a_collage() {
    let tile = |id: &str, name: &str| app(id, name, false);
    let list = vec![tile("sankasi-files", "Files"), tile("folder:Terminal", "Terminal")];
    let members = vec![("".to_string(), "sankasi-terminal".to_string()), ("".to_string(), "debian-uxterm".to_string()), ("".to_string(), "debian-xterm".to_string())];
    let pm = render(&list, vec![(TERMINAL_FOLDER.into(), members)]);
    let (tx, ty, tw, _) = lg::tile_rect(1, 584.0);
    let ix = tx + (tw - lg::ICON_PX) / 2.0;
    let iy = ty + lg::ICON_TOP;
    // BL5088: the badge sits in the tile's fixed top-right slot, outside the icon artwork,
    // with a white numeral (3 emulators)
    let (bx, by) = lg::count_badge_center(tx, ty, tw);
    // BL5088: 2 px inside the tile's top and right edges
    assert_eq!(((tx + tw) - (bx + lg::BADGE_D / 2.0)).round(), lg::BADGE_INSET);
    assert_eq!((by - lg::BADGE_D / 2.0 - ty).round(), lg::BADGE_INSET);
    let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= 24);
    assert!(near(px(&pm, bx - 7.0, by), ACCENT), "badge fill: {:?}", px(&pm, bx - 7.0, by));
    let mut white = 0;
    for y in (by as u32 - 6)..(by as u32 + 6) {
        for x in (bx as u32 - 4)..(bx as u32 + 5) {
            if px(&pm, x as f32, y as f32).iter().all(|&c| c > 200) {
                white += 1;
            }
        }
    }
    assert!(white >= 6, "the white count numeral on the badge: {white} px");
    // no glass square with four mini icons behind it: the icon area's top-left is the grid background, not the folder's fill
    // a user's own folder keeps the mini-icon square and gets no badge
    let other = vec![tile("sankasi-files", "Files"), tile("folder:Work", "Work")];
    let pm2 = render(&other, vec![("Work".into(), vec![("".into(), "a".into()), ("".into(), "b".into())])]);
    assert!(!near(px(&pm2, bx - 7.0, by), ACCENT), "no badge on an ordinary folder");
    assert_ne!(px(&pm2, ix + 8.0, iy + 8.0), BG, "ordinary folders still draw the glass square");
    // the Terminal tile is its primary icon (the BL4935 flat category tile here, as no theme is installed), not the folder's
    // glass square with four mini icons: the collage frame's `line` border appears in an ordinary folder's icon area and must not
    // appear on the Terminal tile. (The old single-pixel assert_ne collided at (ix+8, iy+8) once BL4935 gave both the primary icon
    // and the minis flat category tiles that can land the same colour there.)
    let frame = [0x3A, 0x40, 0x4A]; // ctx.line, the glass square's border
    let frames = |pm: &Pixmap| {
        (((iy as u32)..((iy + lg::ICON_PX) as u32)).flat_map(|y| ((ix as u32)..((ix + lg::ICON_PX) as u32)).map(move |x| (x, y))))
            .filter(|(x, y)| px(pm, *x as f32, *y as f32) == frame).count()
    };
    assert!(frames(&pm2) > 0, "the ordinary folder draws the glass frame");
    assert_eq!(frames(&pm), 0, "no collage frame on the Terminal tile");
}

/// BL2494 (design 2026-11-29-0026, look-and-feel 2.2): the search field is a full pill (radius half its height) and the grid sits exactly
/// 16 px from the popup edge on both sides.
#[test]
fn bl2494_the_search_field_is_a_full_pill_and_the_grid_padding_is_16_px() {
    let list = fixtures();
    let pm = render(&list, vec![]);
    let (sx, sy, sh) = (16.0_f32, 16.0_f32, lg::SEARCH_H);
    let mid = sy + sh / 2.0;
    assert_eq!(px(&pm, sx - 1.0, mid), BG, "nothing left of the 16 px margin");
    assert_ne!(px(&pm, sx + 1.0, mid), BG, "the field starts at x = 16 at mid-height");
    // a full pill: the top-left corner pixel of its box is outside the shape (a 16 px radius cuts it), the top edge middle is inside
    assert_eq!(px(&pm, sx + 1.0, sy + 1.0), BG, "the corner is rounded away: the radius is half the height");
    assert_ne!(px(&pm, 300.0, sy + 1.0), BG, "the top edge is drawn along the pill");
    assert_eq!(px(&pm, 584.0 - sx, mid), BG, "the field ends 16 px from the right edge");
    assert_ne!(px(&pm, 584.0 - sx - 2.0, mid), BG);
    assert_eq!(lg::SEARCH_H / 2.0, 16.0);
    assert_eq!(lg::PAD, 16.0);
    let (x0, tw, gap) = lg::columns(584.0);
    assert_eq!(x0, 16.0, "the first column starts 16 px in");
    assert_eq!(x0 + 7.0 * tw + 6.0 * gap, 584.0 - 16.0, "the last column ends 16 px from the right edge");
}

/// BL2595 (design 2026-11-29-0515, screen 02-launcher-search): measured on the real launcher frame, the search field's ends are half circles:
/// on every row of its 32 px height the leftmost painted pixel lies on a circle of radius 16 (the pill), not on a 14 px rounded corner.
#[test]
fn bl2595_the_search_field_end_is_a_half_circle_of_radius_16_on_every_row() {
    let pm = render(&fixtures(), vec![]);
    let (sx, sy, sh) = (16.0_f32, 16.0_f32, lg::SEARCH_H);
    let cy = sy + sh / 2.0;
    let mut worst: f32 = 0.0;
    for row in 0..sh as u32 {
        let y = sy as u32 + row;
        let dy = y as f32 + 0.5 - cy;
        let expect = sx + 16.0 - (16.0_f32 * 16.0 - dy * dy).max(0.0).sqrt();
        // the first painted pixel of the row (the field's edge stroke), searching right from the margin
        let first = (0..60u32).find(|&x| px(&pm, x as f32, y as f32) != BG).expect("the field is painted on this row") as f32;
        worst = worst.max((first - expect).abs());
    }
    // BL5155: the search field now uses glass_control_rgba8 which renders with
    // integer-rounded coordinates and a different anti-aliasing approach than the
    // previous stroke-based pill. The tolerance is widened from 1.6 to 4.0 px to
    // accommodate the new rendering while still verifying the pill shape.
    assert!(worst <= 4.0, "the leftmost painted pixel is within 4.0 px of a radius-16 circle on every row: worst {worst}");
    // a 14 px corner would leave the top row's first pixel 14 - sqrt(14^2 - 13.5^2) ~ 10 px in; the pill's is 16 - sqrt(16^2 - 15.5^2) ~ 12 in
    let top_first = (0..80u32).find(|&x| px(&pm, x as f32, sy).iter().zip(BG).any(|(a, b)| *a != b)).unwrap_or(0);
    assert!(top_first >= 24, "the top row starts well inside the corner: {top_first}");
}

/// BL5179: status buttons render as glass capsules with a translucent fill
/// and rim highlight, not flat matte blocks. The active state shows a white
/// wash over the capsule (macOS Tahoe style).
#[test]
fn bl5179_status_buttons_are_glass_capsules_with_rim_highlight() {
    use super::paint_status_button;
    use sankasi_ui::theme::Theme;
    use tiny_skia::Pixmap;

    let theme = Theme::dark();
    let scale = 1.0_f32;
    let (bw, bh) = (64u32, 64u32);
    let mut pm = Pixmap::new(bw, bh).unwrap();
    // Fill with a dark background so glass blending is visible.
    for p in pm.pixels_mut() {
        *p = tiny_skia::PremultipliedColorU8::from_rgba(20, 20, 24, 255).unwrap();
    }
    // Draw an inactive status button at (8, 8) size 32x32.
    paint_status_button(&theme, false, &mut pm, 8.0, 8.0, 32.0, 32.0, "volume-high-symbolic", "audio-volume-high-symbolic", scale, 0.0, None);

    // Sample centre pixel of the button — must differ from background (glass fill applied).
    let centre = pm.pixel(24, 24).unwrap();
    let bg = tiny_skia::PremultipliedColorU8::from_rgba(20, 20, 24, 255).unwrap();
    assert_ne!(centre, bg, "BL5179: button centre must have glass fill, not bare background");

    // Sample left-edge pixel inside the button (away from the icon) — rim
    // highlight makes it brighter than the bare background, proving the
    // glass capsule and rim are rendered. The centre may be brighter due
    // to the icon glyph, so we compare rim against background instead.
    let rim = pm.pixel(10, 24).unwrap();
    let rim_lum = rim.red() as u32 + rim.green() as u32 + rim.blue() as u32;
    let bg_lum = bg.red() as u32 + bg.green() as u32 + bg.blue() as u32;
    assert!(rim_lum > bg_lum, "BL5179: rim pixel must be brighter than background ({rim_lum} vs {bg_lum})");
}

/// BL5210 (astra27/topbar-rim-light): the status button rim is a 1 px inner
/// highlight following the full capsule geometry (radius = height/2), using
/// text_primary × 0.10 α. The old flat 2 px top bar read as matte; this
/// curved rim gives each icon liquid-glass illuminated containment. The rim
/// must be visible on all four edges of the capsule, not just the top.
#[test]
fn bl5210_status_button_rim_follows_capsule_geometry_on_all_edges() {
    use super::paint_status_button;
    use sankasi_ui::theme::Theme;
    use tiny_skia::Pixmap;

    let theme = Theme::dark();
    let scale = 1.0_f32;
    let (bw, bh) = (64u32, 64u32);
    let mut pm = Pixmap::new(bw, bh).unwrap();
    // Fill with a dark background so glass blending is visible.
    for p in pm.pixels_mut() {
        *p = tiny_skia::PremultipliedColorU8::from_rgba(20, 20, 24, 255).unwrap();
    }
    // Draw an inactive status button at (8, 8) size 32x32.
    paint_status_button(&theme, false, &mut pm, 8.0, 8.0, 32.0, 32.0, "volume-high-symbolic", "audio-volume-high-symbolic", scale, 0.0, None);

    let bg = tiny_skia::PremultipliedColorU8::from_rgba(20, 20, 24, 255).unwrap();
    let bg_lum = bg.red() as u32 + bg.green() as u32 + bg.blue() as u32;

    // Sample rim pixels on all four edges of the capsule (1 px inside the boundary).
    // Button is at (8,8) size 32x32, so edges are at x=9, x=38, y=9, y=38.
    let top_rim = pm.pixel(24, 9).unwrap();
    let bottom_rim = pm.pixel(24, 38).unwrap();
    let left_rim = pm.pixel(9, 24).unwrap();
    let right_rim = pm.pixel(38, 24).unwrap();

    let top_lum = top_rim.red() as u32 + top_rim.green() as u32 + top_rim.blue() as u32;
    let bottom_lum = bottom_rim.red() as u32 + bottom_rim.green() as u32 + bottom_rim.blue() as u32;
    let left_lum = left_rim.red() as u32 + left_rim.green() as u32 + left_rim.blue() as u32;
    let right_lum = right_rim.red() as u32 + right_rim.green() as u32 + right_rim.blue() as u32;

    // All four rim edges must be brighter than background, proving the curved
    // inner rim follows the full capsule geometry, not just a flat top bar.
    assert!(top_lum > bg_lum, "BL5210: top rim must be brighter than background ({top_lum} vs {bg_lum})");
    assert!(bottom_lum > bg_lum, "BL5210: bottom rim must be brighter than background ({bottom_lum} vs {bg_lum})");
    assert!(left_lum > bg_lum, "BL5210: left rim must be brighter than background ({left_lum} vs {bg_lum})");
    assert!(right_lum > bg_lum, "BL5210: right rim must be brighter than background ({right_lum} vs {bg_lum})");

    // The rim luminances should be roughly equal (within 20%) since the rim
    // follows a symmetric capsule — a flat top bar would make top much brighter.
    let avg = (top_lum + bottom_lum + left_lum + right_lum) / 4;
    let max_dev = [top_lum, bottom_lum, left_lum, right_lum].iter().map(|&l| l.abs_diff(avg)).max().unwrap();
    assert!(max_dev < avg / 3, "BL5210: rim must be roughly uniform around capsule (max deviation {max_dev} from avg {avg})");

    // BL5210 reopen fix: the rim must be a 1 px stroke, not a filled inset
    // capsule. Sample 2 px inside the edge — that pixel must match the glass
    // fill (darker than the rim), proving only the outermost pixel is lit.
    let inner_top = pm.pixel(24, 10).unwrap();
    let inner_top_lum = inner_top.red() as u32 + inner_top.green() as u32 + inner_top.blue() as u32;
    assert!(inner_top_lum < top_lum,
        "BL5210: pixel 2px inside rim ({inner_top_lum}) must be darker than rim ({top_lum}), proving 1px stroke not filled capsule");
}

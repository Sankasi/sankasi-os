//! BL4925 (ux/launcher-group-badge-all): the Terminal group tile's count badge anchors to the//! icon's bottom-right corner (not the tile's, which dropped it below the label on 88 px tiles),//! the Recent shelf shows no Terminal entry while the Terminal group tile exists (the group is//! the Terminal, never a second "Terminal" tile), and the tab chip ("All ⇥") in the search//! pill is clickable: its hit rect is where draw_launcher paints the chip, and a click returns to//! the All tab with the keyboard selection on the grid's first tile.

use crate::launcher_grid::{self as lg, TABS};
#[allow(unused_imports)] // BL4845 warnings sweep
use crate::launcher_layout::{group_terminals, Layout, TERMINAL_FOLDER};
use sankasi_app_discovery::DiscoveredApp;

fn app(id: &str, name: &str, terminal: bool) -> DiscoveredApp {
    DiscoveredApp {
        app_id: id.into(),
        name: name.into(),
        generic_name: None,
        icon: String::new(),
        exec: format!("{} %U", id),
        actions: vec![],
        categories: if terminal { vec!["System".into(), "TerminalEmulator".into()] } else { vec!["Utility".into()] },
    }
}

/// BL5088 (supersedes BL4925's icon-corner anchor): the badge sits in the tile's FIXED TOP-RIGHT
/// SLOT, outside the icon artwork — its right edge 2 px inside the tile's right edge and its top
/// edge 2 px below the tile's top, so it never overlaps the drawing it counts at any tile height.
#[test]
fn bl5088_badge_anchors_to_the_tile_top_right_slot_outside_the_artwork() {
    let tile_w = lg::TILE_W;
    let (bx, by) = lg::count_badge_center(0.0, 0.0, tile_w);
    assert!(((bx + lg::BADGE_D / 2.0) - (tile_w - lg::BADGE_INSET)).abs() < 0.01,
        "badge right edge {} is 2 px inside the tile's right edge {}", bx + lg::BADGE_D / 2.0, tile_w);
    assert!(((by - lg::BADGE_D / 2.0) - lg::BADGE_INSET).abs() < 0.01,
        "badge top edge {} is 2 px below the tile's top", by - lg::BADGE_D / 2.0);
    // the icon artwork (32 px, centred at ICON_TOP) is never under the badge: the two rectangles
    // do not overlap in 2D (the badge may touch the icon's right edge at most)
    let ix = (tile_w - lg::ICON_PX) / 2.0;
    let iy = lg::ICON_TOP;
    let (badge_l, badge_r, badge_t, badge_b) = (bx - lg::BADGE_D / 2.0, bx + lg::BADGE_D / 2.0, by - lg::BADGE_D / 2.0, by + lg::BADGE_D / 2.0);
    let (icon_r, icon_b) = (ix + lg::ICON_PX, iy + lg::ICON_PX);
    let clear = badge_l >= icon_r - 0.01 || badge_t >= icon_b - 0.01 || badge_r <= ix + 0.01 || badge_b <= iy - 0.01;
    assert!(clear,
        "the badge ({badge_l},{badge_t})-({badge_r},{badge_b}) never overlaps the icon ({ix},{iy})-({icon_r},{icon_b})");
}

/// BL4925: with the Terminal group tile in the grid, no terminal emulator (by any of its ids —
/// the canonical recent id, the folder members, an emulator the folder does not list) lands on
/// the Recent shelf: the group tile is the Terminal, never a duplicate.
#[test]
fn bl4925_no_terminal_entry_on_the_shelf_while_the_group_exists() {
    let apps = vec![
        app("sankasi-files", "Files", false),
        app("sankasi-terminal", "Terminal", true),
        app("debian-xterm", "XTerm", true),
        app("org.gnome.Terminal", "Terminal", true),
        app("zeal", "Zeal", false),
    ];
    let mut layout = Layout::default();
    assert!(group_terminals(&apps, &mut layout), "two emulators make the Terminal group");
    let recents = vec![
        "org.gnome.Terminal".to_string(),
        "sankasi-terminal".to_string(),
        "debian-xterm".to_string(),
        "zeal".to_string(),
    ];
    let shown: Vec<&str> = lg::shelf_recents(&apps, &recents, &layout).iter().map(|a| a.app_id.as_str()).collect();
    assert!(!shown.iter().any(|id| apps.iter().find(|a| a.app_id == *id).is_some_and(|a| a.categories.iter().any(|c| c == "TerminalEmulator"))),
        "no terminal emulator on the shelf while the group tile exists: {shown:?}");
    assert!(shown.contains(&"zeal"), "non-terminal recents stay: {shown:?}");
    // without the group the shelf keeps the emulator (the single-terminal case)
    let empty = Layout::default();
    let shown2: Vec<&str> = lg::shelf_recents(&apps, &recents, &empty).iter().map(|a| a.app_id.as_str()).collect();
    assert!(shown2.contains(&"org.gnome.Terminal"), "no group tile: the terminal recent is shown: {shown2:?}");
}

/// BL4925: the tab chip's hit rect covers where draw_launcher paints the chip (right end of the
/// search pill) and `tab_chip_at` answers it; TABS[0] is All, the full app grid.
#[test]
fn bl4925_tab_chip_hit_rect_matches_the_drawn_chip_and_all_is_tab_zero() {
    let pw = 584.0_f32;
    let (rx, ry, rw, rh) = lg::tab_chip_rect(pw);
    // the chip is inside the search pill, at its right end
    assert!(rx >= lg::PAD && rx + rw <= pw - lg::PAD, "chip inside the pill");
    assert!(ry >= lg::PAD && ry + rh <= lg::PAD + lg::SEARCH_H, "chip inside the pill's height");
    assert!(lg::tab_chip_at(pw, rx + rw / 2.0, ry + rh / 2.0), "the chip's centre hits");
    assert!(lg::tab_chip_at(pw, rx + 2.0, ry + 2.0), "near its left edge hits");
    assert!(!lg::tab_chip_at(pw, rx - 6.0, ry + rh / 2.0), "outside left misses");
    assert!(!lg::tab_chip_at(pw, rx + rw / 2.0, ry + rh + 6.0), "below misses");
    assert_eq!(TABS[0], "All", "the chip's first tab is All — the full app grid");
}

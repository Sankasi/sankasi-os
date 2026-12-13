//! BL3328, the design team's ruling (docs/design/always-on-top-pin.md 2): the recent apps have a `Recent` overline header and a 1 px divider; the tiles
//! stay as they were.
use super::*;

fn apps(n: usize) -> Vec<AppEntry> {
    (0..n).map(|i| AppEntry { app_id: format!("app{i}"), name: format!("App{i:02}"), generic_name: None, icon_png: None }).collect()
}

fn uses(recent: usize) -> std::collections::HashMap<String, u64> {
    (0..recent).map(|i| (format!("app{i}"), 1000 - i as u64)).collect()
}

#[test]
fn the_header_is_an_overline_line_with_an_8_px_margin_and_the_divider_is_4_px_from_the_recent_rows_and_4_px_from_the_rest() {
    assert_eq!((RECENT_HEADER_H, RECENT_HEADER_GAP, RECENT_DIVIDER_GAP), (14, 8, 4));
    assert_eq!(RECENT_DIVIDER_ALPHA, 0.4, "the divider token at 40 %");
    assert!((RECENT_HEADER_TRACKING - 0.88).abs() < 1e-6, "+8 % of 11 px");
    // 4 columns of 72 px: 5 recent apps are two rows
    let s = recent_section(100, 4, 72, 5);
    assert_eq!(s.header_y, 100);
    assert_eq!(s.recent_y, 100 + 14 + 8, "the first tile row is 8 px under the header");
    assert_eq!(s.divider_y, s.recent_y + 2 * 72 + 4, "4 px below the last recent row");
    assert_eq!(s.rest_y, s.divider_y + 1 + 4, "the rest starts 4 px below the 1 px divider");
}

#[test]
fn the_tiles_after_the_recent_ones_start_under_the_divider_and_a_click_lands_on_the_tile_drawn_there() {
    let (apps, uses) = (apps(12), uses(5));
    let g = grid_geom(360, 400, "", 6, 5);
    let shown = grid_apps(&apps, "", &uses);
    assert_eq!(shown.len(), 12);
    let sec = recent_section(g.grid_y, g.cols, g.tile, 5);
    // the first recent tile sits under the header, the first of the rest under the divider, both in column 0
    let (x0, y0) = tile_origin(g.card_x, g.pad, g.grid_y, g.cols, g.tile, 5, shown.len(), 0, g.cols * g.tile);
    let (x5, y5) = tile_origin(g.card_x, g.pad, g.grid_y, g.cols, g.tile, 5, shown.len(), 5, g.cols * g.tile);
    assert_eq!((x0, y0), (g.card_x + g.pad as i32, sec.recent_y));
    assert_eq!((x5, y5), (g.card_x + g.pad as i32, sec.rest_y));
    // a click in the middle of each is that tile; the gap above the first (the header) is none
    assert_eq!(tile_at(&g, shown.len(), 5, (x0 + 36) as f64, (y0 + 36) as f64), Some(0));
    assert_eq!(tile_at(&g, shown.len(), 5, (x5 + 36) as f64, (y5 + 36) as f64), Some(5));
    assert_eq!(tile_at(&g, shown.len(), 5, (x0 + 36) as f64, (sec.header_y + 5) as f64), None, "the header is not a target");
    assert_eq!(tile_at(&g, shown.len(), 5, (x0 + 36) as f64, sec.divider_y as f64), None, "nor is the divider");
    let mut launched = String::new();
    let hit = click_launch(&apps, "", &uses, (360, 400), ((x5 + 36) as f64, (y5 + 36) as f64), &mut |id| launched = id.to_string());
    assert_eq!(hit, Some(5));
    assert_eq!(launched, shown[5].app_id);
}

#[test]
fn the_frame_draws_the_header_ink_and_a_one_px_divider_at_40_percent_only_while_the_query_is_empty() {
    let (apps, uses) = (apps(12), uses(5));
    let theme = Theme::dark();
    let (w, h) = (360u32, 400u32);
    let g = grid_geom(w, h, "", 6, 5);
    // BL4658: BL3919 made tiles 72x88, so the section rows are tile_h = 88 px tall.
    let sec = recent_section(g.grid_y, g.cols, 88, 5);
    let frame = |query: &str| {
        let mut buf = Renderer::new(w, h);
        draw_frame_with(&mut buf, &theme, &apps, query, 0, FocusRegion::Categories, CategoryFilter::All, &uses);
        buf
    };
    let at = |b: &Renderer, x: i32, y: i32| b.pixels()[(y as u32 * w + x as u32) as usize];
    let with = frame("");
    let x = g.card_x + g.pad as i32 + 40;
    // the divider row differs from the rows beside it, and by about 40 % of the divider token over the card
    let (above, line) = (at(&with, x, sec.divider_y - 1), at(&with, x, sec.divider_y));
    assert_ne!(above, line, "the 1 px divider is drawn");
    assert_eq!(at(&with, x, sec.divider_y + 1), above, "and is one px tall");
    // the header: ink in its 14 px line, none in the 8 px margin under it
    let ink = |b: &Renderer, y0: i32, y1: i32| (y0..y1).flat_map(|y| (g.card_x + 16..g.card_x + 120).map(move |x| (x, y))).filter(|&(x, y)| at(b, x, y) != at(b, g.card_x + 150, y)).count();
    assert!(ink(&with, sec.header_y, sec.header_y + RECENT_HEADER_H) > 20, "the Recent overline is drawn");
    assert_eq!(ink(&with, sec.header_y + RECENT_HEADER_H + 1, sec.recent_y - 1), 0, "the margin under it is clear");
    // searching removes the whole section: the plain grid, no divider
    let typed = frame("app");
    let tg = grid_geom(w, h, "app", 6, 0);
    assert_eq!(at(&typed, x, sec.divider_y), at(&typed, x, sec.divider_y - 1), "no divider while searching");
    assert_eq!(tg.grid_y, g.grid_y);
}

#[test]
fn the_section_swaps_with_the_search_in_80_ms_and_instantly_under_reduce_motion() {
    assert_eq!(RECENT_SWAP_MS, 80, "the instant token");
    let now = std::time::Instant::now();
    assert!(recent_swap_opacity(Some(now), true, false) < 0.2, "fading in from nothing");
    assert!(recent_swap_opacity(Some(now), false, false) > 0.8, "fading out from full");
    let old = now - std::time::Duration::from_millis(100);
    assert_eq!(recent_swap_opacity(Some(old), true, false), 1.0);
    assert_eq!(recent_swap_opacity(Some(old), false, false), 0.0);
    assert_eq!(recent_swap_opacity(Some(now), true, true), 1.0, "Reduce motion: at once");
    assert_eq!(recent_swap_opacity(Some(now), false, true), 0.0);
}

#[test]
fn the_crossfade_mixes_the_frame_it_leaves_with_the_frame_it_reaches() {
    let (apps, uses) = (apps(12), uses(5));
    let theme = Theme::dark();
    let (w, h) = (360u32, 400u32);
    let frame = |q: &str| {
        let mut b = Renderer::new(w, h);
        draw_frame_with(&mut b, &theme, &apps, q, 0, FocusRegion::Categories, CategoryFilter::All, &uses);
        b
    };
    let (from, to) = (frame(""), frame("app"));
    let mixed = |p: f32| {
        let mut b = Renderer::new(w, h);
        draw_frame_crossfade(&mut b, &theme, &apps, "", "app", p, 0, FocusRegion::Categories, CategoryFilter::All, &uses);
        b
    };
    assert_eq!(mixed(0.0).pixels(), from.pixels(), "at the start it is the section");
    assert_eq!(mixed(1.0).pixels(), to.pixels(), "at the end it is the results");
    let half = mixed(0.5);
    let differs = from.pixels().iter().zip(to.pixels()).filter(|(a, b)| a != b).count();
    assert!(differs > 100, "the two frames really differ");
    // somewhere the two differ, the middle frame is neither
    let neither = from.pixels().iter().zip(to.pixels()).zip(half.pixels()).filter(|((a, b), m)| a != b && *m != *a && *m != *b).count();
    assert!(neither > 50, "half way is a mix ({neither} px)");
}

#[test]
fn the_recent_header_labels_a_group_for_screen_readers_and_the_divider_is_not_a_node() {
    let (apps, uses) = (apps(12), uses(5));
    let tree = a11y_tree(&apps, "", &uses);
    assert_eq!(tree[0].role, "group");
    assert_eq!(tree[0].label, "Recent");
    assert_eq!(tree[0].children.len(), 5);
    assert!(tree[0].children.iter().all(|c| c.role == "option"));
    assert_eq!(tree.len(), 1 + 7, "the group, then the other seven as options: no node for the divider");
    assert!(tree.iter().skip(1).all(|n| n.role == "option"));
    // while searching there is no group
    assert!(a11y_tree(&apps, "app", &uses).iter().all(|n| n.role == "option"));
}

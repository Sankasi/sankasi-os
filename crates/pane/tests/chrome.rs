use sankasi_pane::chrome::*;
use sankasi_pane::tabs::{hit_strip, layout_strip, TAB_MAX_W, TAB_MIN_W};
use sankasi_pane::*;

fn r(x: i32, y: i32, w: u32, h: u32) -> Rect {
    Rect {
        x,
        y,
        width: w,
        height: h,
    }
}

fn model(n: u64) -> PaneModel {
    let mut m = PaneModel::new();
    for id in 1..=n {
        m.window_opened(id, "org.sankasi.sheets");
    }
    m
}

#[test]
fn the_app_name_is_said_once_by_the_menu_row_and_by_the_title_bar_of_the_others() {
    // 14 Nov: the compositor title bar shows only controls (close/maximize/minimize),
    // never any text regardless of focus state or document title. The top bar's menu
    // row names the app; title_text is always None.
    assert_eq!(
        identity("Sheets", "Budget \u{2014} Sheets", true)
            .title_text
            .as_deref(),
        None
    );
    assert_eq!(
        identity("Sheets", "Sheets: Budget", true)
            .title_text
            .as_deref(),
        None
    );
    assert_eq!(
        identity("Sheets", "Sheets", true).title_text.as_deref(),
        None
    );
    assert_eq!(identity("Sheets", "", true).title_text.as_deref(), None);
    // a window without the keys also has no title bar text (controls only)
    assert_eq!(
        identity("Sheets", "Budget \u{2014} Sheets", false)
            .title_text
            .as_deref(),
        None
    );
    // 14 Nov: title_text is always None regardless of focus or content
    assert_eq!(
        identity("Photos", "Photos", false).title_text.as_deref(),
        None
    );
    assert_eq!(
        identity("Sheets", "", false).title_text.as_deref(),
        None
    );
    assert_eq!(identity("", "", false).title_text, None);
}

#[test]
fn app_header_that_repeats_is_dropped() {
    assert!(header_repeats_identity(
        "Sheets",
        "Sheets",
        "Budget — Sheets"
    ));
    assert!(header_repeats_identity(
        "Budget",
        "Sheets",
        "Budget — Sheets"
    ));
    assert!(header_repeats_identity(" sheets ", "Sheets", "Sheets"));
    assert!(!header_repeats_identity(
        "Q3 forecast",
        "Sheets",
        "Budget — Sheets"
    ));
    assert!(!header_repeats_identity("", "Sheets", "Sheets"));
}

#[test]
fn controls_adapt_to_focus_and_hover() {
    let calm = Pointer::default();
    // BL658: inactive buttons are dimmed (0.3), not invisible.
    assert_eq!(control_alpha(Control::Close, false, calm), 0.3);
    assert!(control_alpha(Control::Close, true, calm) < 1.0);
    let on_row = Pointer {
        over_row: true,
        ..Default::default()
    };
    assert_eq!(control_alpha(Control::Minimise, false, on_row), 1.0);
    assert_eq!(
        control_alpha(
            Control::Tile,
            true,
            Pointer {
                over: Some(Control::Tile),
                over_row: true,
                pressed: None
            }
        ),
        1.0
    );
}

/// BL658: inactive button dimming — three distinct alpha levels for traffic lights.
/// Unfocused resting (0.3) < active resting (0.6) < hover/pointer-on-row (1.0).
/// Tile stays hidden (0.0) when unfocused regardless of pointer state.
#[test]
fn bl658_inactive_buttons_dimmed_distinct_from_active_and_hover() {
    let calm = Pointer::default();
    // Inactive resting: dimmed but visible at 0.3
    for c in [Control::Close, Control::Maximise, Control::Minimise] {
        let a = control_alpha(c, false, calm);
        assert!(
            (a - 0.3).abs() < f32::EPSILON,
            "BL658: inactive {c:?} should be 0.3, got {a}"
        );
    }
    // Active resting: brighter at 0.6
    for c in [Control::Close, Control::Maximise, Control::Minimise] {
        let a = control_alpha(c, true, calm);
        assert!(
            (a - 0.6).abs() < f32::EPSILON,
            "BL658: active {c:?} should be 0.6, got {a}"
        );
    }
    // Hover / pointer-on-row: full brightness at 1.0 even when unfocused
    let on_row = Pointer {
        over_row: true,
        ..Default::default()
    };
    for c in [Control::Close, Control::Maximise, Control::Minimise] {
        assert_eq!(
            control_alpha(c, false, on_row),
            1.0,
            "BL658: inactive {c:?} with pointer on row should be 1.0"
        );
    }
    // Tile is always hidden when unfocused
    assert_eq!(
        control_alpha(Control::Tile, false, calm),
        0.0,
        "BL658: Tile should stay hidden when unfocused"
    );
    // Three-state ordering: inactive < active < hover
    let inactive = control_alpha(Control::Close, false, calm);
    let active = control_alpha(Control::Close, true, calm);
    let hover = control_alpha(Control::Close, false, on_row);
    assert!(
        inactive < active && active < hover,
        "BL658: alpha ordering must be inactive({inactive}) < active({active}) < hover({hover})"
    );
}

fn facts(focused: bool) -> Facts {
    Facts {
        app_name: "Sheets".into(),
        window_title: "Budget — Sheets".into(),
        focused,
        tabs: None,
        tab_titles: vec![],
        tileable: true,
        resizable: true,
    }
}

#[test]
fn row_lays_controls_right_to_left_and_hides_unfocused() {
    let m = Metrics::default();
    let bar = r(0, 0, 800, m.bar_h);
    let row = row(&facts(true), bar, Pointer::default(), m);
    let order: Vec<Control> = row.controls.iter().map(|c| c.control).collect();
    assert_eq!(
        order,
        vec![
            Control::Close,
            Control::Maximise,
            Control::Minimise,
            Control::Tile
        ]
    );
    assert_eq!(row.controls[0].rect.x + 36, 800 - 12);
    assert!(row
        .controls
        .windows(2)
        .all(|w| w[1].rect.x + 36 + 1 == w[0].rect.x));
    assert!(row.controls.iter().all(|c| c.hit));
    assert!(row.text.x + row.text.width as i32 <= row.controls[3].rect.x);
    // BL658: unfocused traffic lights are dimmed but still hit-able; only Tile is hidden.
    let dim = row_unfocused();
    for slot in &dim.controls {
        match slot.control {
            Control::Close | Control::Maximise | Control::Minimise => {
                assert!(slot.hit, "BL658: inactive {:?} should be hit-able", slot.control);
                assert!((slot.alpha - 0.3).abs() < f32::EPSILON,
                    "BL658: inactive {:?} alpha should be 0.3, got {}", slot.control, slot.alpha);
            }
            Control::Tile => {
                assert!(!slot.hit, "BL658: Tile should stay hidden when unfocused");
            }
        }
    }
}

fn row_unfocused() -> Row {
    let m = Metrics::default();
    row(&facts(false), r(0, 0, 800, m.bar_h), Pointer::default(), m)
}

#[test]
fn untileable_and_fixed_windows_have_fewer_controls() {
    let m = Metrics::default();
    let mut f = facts(true);
    f.tileable = false;
    f.resizable = false;
    let row = row(&f, r(0, 0, 400, m.bar_h), Pointer::default(), m);
    let order: Vec<Control> = row.controls.iter().map(|c| c.control).collect();
    assert_eq!(order, vec![Control::Close, Control::Minimise]);
}

#[test]
fn picker_offers_halves_quarters_thirds_inside_screen() {
    let screen = r(0, 0, 1280, 800);
    let p = picker(r(1200, 2, 36, 32), screen);
    assert_eq!(p.cells.len(), TileZone::ALL.len());
    assert!(p.rect.x >= 0 && p.rect.x + p.rect.width as i32 <= 1280);
    for z in [
        TileZone::LeftHalf,
        TileZone::TopRight,
        TileZone::LeftThird,
        TileZone::RightTwoThirds,
    ] {
        assert!(p.cells.iter().any(|c| c.zone == z));
    }
    let c = p.cells[0];
    assert_eq!(p.hit(c.cell.x + 2, c.cell.y + 2), Some(c.zone));
    assert_eq!(p.hit(-5, -5), None);
    // the mini picture sits inside its cell
    for c in &p.cells {
        assert!(
            c.mini.x >= c.cell.x
                && c.mini.x + c.mini.width as i32 <= c.cell.x + c.cell.width as i32
        );
    }
}

#[test]
fn thirds_tile_the_usable_area_exactly() {
    let u = r(0, 28, 1000, 700);
    let a = tile_rect(TileZone::LeftThird, u);
    let b = tile_rect(TileZone::MiddleThird, u);
    let c = tile_rect(TileZone::RightThird, u);
    assert_eq!(a.width + b.width + c.width, 1000);
    assert_eq!(b.x, a.x + a.width as i32);
    assert_eq!(c.x, b.x + b.width as i32);
    let l2 = tile_rect(TileZone::LeftTwoThirds, u);
    assert_eq!(l2.width, a.width + b.width);
    let r1 = tile_rect(TileZone::RightThird, u);
    assert_eq!(l2.width + r1.width, 1000);
}

#[test]
fn tabs_hide_inactive_members_and_survive_close() {
    let mut m = model(3);
    assert!(m.tab_together(1, 2));
    assert!(m.tab_together(1, 3));
    let g = m.tab_groups().group_of(1).unwrap().clone();
    assert_eq!(g.members.len(), 3);
    let shown: Vec<u64> = (1..=3).filter(|&i| m.is_visible(i)).collect();
    assert_eq!(shown, vec![g.active]);
    assert!(m.select_tab(2));
    assert!(m.is_visible(2) && !m.is_visible(3));
    m.window_closed(2);
    // one of the two left becomes the shown one; closing the second dissolves the group
    assert_eq!((1..=3).filter(|&i| i != 2 && m.is_visible(i)).count(), 1);
    m.window_closed(3);
    assert!(m.tab_groups().group_of(1).is_none());
    assert!(m.is_visible(1));
}

#[test]
fn untab_restores_the_window() {
    let mut m = model(2);
    m.tab_together(1, 2);
    let hidden = if m.is_visible(1) { 2 } else { 1 };
    assert!(m.untab(hidden));
    assert!(m.is_visible(1) && m.is_visible(2));
}

#[test]
fn strip_lays_out_and_hits() {
    let mut m = model(3);
    m.tab_together(1, 2);
    m.tab_together(1, 3);
    let g = m.tab_groups().group_of(1).unwrap();
    let bar = r(100, 0, 600, 36);
    let slots = layout_strip(g, bar, 600);
    assert_eq!(slots.len(), 3);
    assert!(slots
        .iter()
        .all(|s| s.rect.width >= TAB_MIN_W && s.rect.width <= TAB_MAX_W));
    assert!(slots
        .windows(2)
        .all(|w| w[0].rect.x + w[0].rect.width as i32 <= w[1].rect.x));
    let s = &slots[1];
    assert_eq!(
        hit_strip(&slots, s.rect.x + 4, s.rect.y + 4),
        Some(TabHit::Select(s.id))
    );
    assert_eq!(
        hit_strip(&slots, s.close.x + 2, s.close.y + 2),
        Some(TabHit::Close(s.id))
    );
    assert_eq!(slots.iter().filter(|s| s.active).count(), 1);
}

#[test]
fn split_view_shares_the_screen_and_drags() {
    let mut m = model(2);
    let u = r(0, 28, 1000, 700);
    assert!(m.split_view(1, 2));
    let (l, rr) = m.splits().of(1).unwrap().rects(u);
    assert_eq!(l.x, 0);
    assert!(l.x + l.width as i32 <= rr.x);
    assert_eq!(rr.x + rr.width as i32, 1000);
    let ops = m.drag_divider(1, u, 700);
    assert_eq!(ops.len(), 2);
    let (l2, _) = m.splits().of(1).unwrap().rects(u);
    assert!(l2.width > l.width);
    // dragging far past the edge keeps both usable
    m.drag_divider(1, u, 5000);
    let (_, r3) = m.splits().of(1).unwrap().rects(u);
    assert!(r3.width >= 150);
    // closing one ends the split
    m.window_closed(2);
    assert!(m.splits().of(1).is_none());
}

#[test]
fn tab_and_split_are_exclusive_and_persist() {
    let mut m = model(3);
    m.split_view(1, 2);
    m.tab_together(1, 3);
    assert!(m.tab_groups().group_of(1).is_some());
    m.tab_together(2, 3); // 3 leaves 1's group for 2's
    m.split_view(1, 2);
    let json = serde_json::to_string(&m).unwrap();
    let back: PaneModel = serde_json::from_str(&json).unwrap();
    assert_eq!(back.splits().partner(1), Some(2));
    // a saved file from before tabs existed still loads
    let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
    v.as_object_mut().unwrap().remove("tab_groups");
    v.as_object_mut().unwrap().remove("splits");
    assert!(serde_json::from_value::<PaneModel>(v).is_ok());
}

#[test]
fn the_picker_has_a_line_for_the_zones_name_under_its_cells() {
    let p = picker(r(1200, 2, 36, 32), r(0, 0, 1280, 800));
    let last = p
        .cells
        .iter()
        .map(|c| c.cell.y + c.cell.height as i32)
        .max()
        .unwrap();
    assert!(p.label.y >= last, "below the cells");
    assert!(
        p.label.y + p.label.height as i32 <= p.rect.y + p.rect.height as i32,
        "inside the box"
    );
    assert!(
        p.label.x >= p.rect.x && p.label.x + p.label.width as i32 <= p.rect.x + p.rect.width as i32
    );
    assert_eq!(TileZone::LeftThird.label(), "left third");
}

/// BL1246: when the window is wide enough for tabs at TAB_MAX_W, each tab
/// must reach that maximum so titles are not truncated prematurely.
#[test]
fn bl1246_tabs_use_full_width_when_space_is_available() {
    let mut m = model(2);
    m.tab_together(1, 2);
    let g = m.tab_groups().group_of(1).unwrap();
    // Two tabs at TAB_MAX_W (200) need 400 px of strip space; with icon
    // (16 + 8 gap) and controls (4 × 36 + 3 × 1 gap + 12 pad = 156) plus
    // icon_gap (8), the bar needs ~572 px. Use 800 to guarantee room.
    let bar = r(0, 0, 800, 36);
    let slots = layout_strip(g, bar, 800);
    assert_eq!(slots.len(), 2, "both tabs must be laid out at 800 px");
    for s in &slots {
        assert_eq!(
            s.rect.width, TAB_MAX_W,
            "BL1246: tab must use TAB_MAX_W ({TAB_MAX_W}) when space allows, got {}",
            s.rect.width
        );
    }
    // Also verify at wider widths — tabs must never exceed TAB_MAX_W.
    for w in [1024u32, 1280, 1920] {
        let slots = layout_strip(g, r(0, 0, w, 36), w);
        for s in &slots {
            assert!(
                s.rect.width <= TAB_MAX_W,
                "BL1246: tab must not exceed TAB_MAX_W at {w} px, got {}",
                s.rect.width
            );
        }
    }
}

/// BL1246: the tab strip must not extend into the traffic lights area;
/// there must be a visible gap between the rightmost tab and the leftmost
/// control (the one closest to the strip).
#[test]
fn bl1246_traffic_lights_are_separated_from_tab_strip() {
    let m_metrics = Metrics::default();
    let mut f = facts(true);
    let mut m = model(2);
    m.tab_together(1, 2);
    let g = m.tab_groups().group_of(1).unwrap().clone();
    f.tabs = Some(g.clone());
    f.tab_titles = vec![(1, "Document A".into()), (2, "Document B".into())];
    // At 800 px there is ample room for both tabs and controls.
    let bar = r(0, 0, 800, m_metrics.bar_h);
    let row = row(&f, bar, Pointer::default(), m_metrics);
    assert!(
        !row.strip.is_empty(),
        "BL1246: strip must have tabs when group is present"
    );
    let rightmost_tab = row
        .strip
        .iter()
        .map(|s| s.rect.x + s.rect.width as i32)
        .max()
        .unwrap();
    // The leftmost control is the last in the vec (controls are laid out
    // right-to-left, so the last pushed is Tile or Minimise at the left).
    let leftmost_control_x = row.controls.last().unwrap().rect.x;
    let gap = leftmost_control_x - rightmost_tab;
    assert!(
        gap > 0,
        "BL1246: there must be a positive gap between the tab strip and \
         traffic lights, got {gap} px (tab right edge={rightmost_tab}, \
         control left edge={leftmost_control_x})"
    );
    // The gap must be at least the icon_gap token (8 px) so the separation
    // is visually distinct, not just a single pixel.
    assert!(
        gap >= m_metrics.icon_gap as i32,
        "BL1246: tab-control gap must be >= icon_gap ({}) px for visible \
         separation, got {gap} px",
        m_metrics.icon_gap
    );
}

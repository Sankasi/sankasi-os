//! BL3923 (design spec 4): a sidebar row that is keyboard-focused AND selected shows the 2-colour focus ring alone: the selection fill
//! stays (BL4015/BL4124: the focus ring does not replace it; the accent marker stays too), and the fill is back when the focus leaves the row.
use super::*;

fn rgb_at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * buf.size().0 + x as u32) as usize])
}

fn frame(active: usize, focus_row: Option<usize>) -> (Renderer, Theme) {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut state = crate::state::SettingsState::new();
    state.set_active_panel(active);
    let mut fm = FocusManager::new();
    let mut buf = Renderer::new(1040, 800);
    // one frame so the focus order exists, then focus the row and draw again
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    if let Some(r) = focus_row {
        fm.focus_key(&format!("panel-{r}"));
        fm.focus_visible = true;
    }
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    (buf, theme)
}

fn row_probe(buf: &Renderer, row: usize) -> [u8; 3] {
    // right of the pill's ring (x 10..12) and the accent marker (x 12..15), left of the icon (x 20): the surface the row sits on
    let y = layout::sidebar_top() + row as i32 * 36 + 18;
    rgb_at(buf, 17, y)
}

#[test]
fn bl3923_keyboard_focused_selected_row_drops_the_selection_fill_and_keeps_the_marker() {
    let (plain, _) = frame(1, None);
    let (focused, theme) = frame(1, Some(1));
    let (other, _) = frame(1, Some(2));
    let unselected = row_probe(&plain, 3);
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(x, y)| (*x as i32 - y as i32).abs() <= 3); // the sidebar tint is a soft vertical gradient
    let selected = row_probe(&plain, 1);
    assert!(!near(selected, unselected), "pointer-selected: the selection fill is drawn");
    // focused AND selected: BL4015/BL4124 reversed the BL3923 drop: the selection fill stays under the keyboard ring, so the row still reads as selected
    assert!(near(row_probe(&focused, 1), selected), "the selection fill stays under the keyboard ring: {:?} vs {:?}", row_probe(&focused, 1), selected);
    assert!(!near(row_probe(&focused, 1), unselected), "and it is not the bare surface of the unselected rows");
    // the ring is there
    let y = layout::sidebar_top() + 36 + 2;
    // BL4963 (loop13/focus-system): the keyboard ring is ONE crisp accent rim inset inside the
    // row capsule, not BL4446's two-stroke external outline - so the accent rim is on the row's
    // left edge (the row starts at x 8) and nothing white/black is painted outside the row.
    // BL5296 (owner spec 18 Dec, focus-ring-and-rulings.md §2): the ring is the two-colour inset
    // ring - the outer stroke on the row's own edge pixel, the inner stroke the second.
    let (outer, inner) = sankasi_toolkit::focus::focus_ring_spec_pair(&theme, true);
    let ring_row: Vec<[u8; 3]> = (4..24).map(|x| rgb_at(&focused, x, y + 16)).collect();
    assert!(ring_row.contains(&outer) || ring_row.contains(&inner),
        "the inset ring's strokes sit inside the row's left edge: outer={outer:?} inner={inner:?} row={:?}", ring_row);
    assert_ne!(ring_row[0], [255, 255, 255], "BL4963: no white external stroke outside the row any more");
    // The accent marker (#5783C8 = [87,131,200]) should appear somewhere in the sampled row.
    let marker = [87u8, 131, 200];
    let has_marker = ring_row.iter().any(|px| *px == marker);
    assert!(has_marker, "the accent marker stays: ring_row={:?}", ring_row);
    // focus on another row: the selected row keeps its fill
    assert_eq!(row_probe(&other, 1), selected, "focus elsewhere: the selection fill is restored");
    let _ = theme;
}

use sankasi_pane::toolbar::*;
use sankasi_pane::Rect;

fn r(x: i32, y: i32, w: u32, h: u32) -> Rect {
    Rect {
        x,
        y,
        width: w,
        height: h,
    }
}

fn act(id: u32, label: &str, icon: &str) -> Action {
    Action::sanitised(id, label, icon, 0).unwrap()
}

/// Every character 7 wide.
fn w(s: &str) -> u32 {
    s.chars().count() as u32 * 7
}

#[test]
fn actions_are_cut_to_what_a_row_can_show() {
    let a = Action::sanitised(1, "  Save\u{7}\nnow  ", "", 0).unwrap();
    assert_eq!(a.label, "Savenow");
    assert!(a.enabled);
    assert!(
        !Action::sanitised(2, "x", "", 1).unwrap().enabled,
        "bit 0 is disabled"
    );
    assert!(
        Action::sanitised(3, " \u{1} ", "", 0).is_none(),
        "nothing to press"
    );
    let long = "x".repeat(200);
    assert_eq!(
        Action::sanitised(4, &long, &long, 0)
            .unwrap()
            .label
            .chars()
            .count(),
        MAX_LABEL
    );
    assert_eq!(
        Action::sanitised(4, &long, &long, 0)
            .unwrap()
            .icon
            .chars()
            .count(),
        MAX_ICON
    );
    assert!(act(5, "Open", "folder").icon_only());
}

#[test]
fn all_fit_right_aligned_in_order() {
    let list = [
        act(1, "New", ""),
        act(2, "", "refresh"),
        act(3, "Share", ""),
    ];
    let l = layout(&list, r(100, 4, 400, 28), &w);
    assert_eq!(l.slots.len(), 3);
    assert!(l.overflow.is_none() && l.hidden.is_empty());
    let last = &l.slots[2].rect;
    assert_eq!(
        last.x + last.width as i32,
        500,
        "the last button ends at the region's right edge"
    );
    assert!(l
        .slots
        .windows(2)
        .all(|p| p[0].rect.x + p[0].rect.width as i32 + GAP as i32 == p[1].rect.x));
    assert_eq!(l.slots[1].rect.width, BUTTON, "an icon is a square button");
    assert_eq!(l.slots[0].rect.width, 3 * 7 + 2 * LABEL_PAD);
}

#[test]
fn what_does_not_fit_goes_to_the_overflow_menu_last_first() {
    let list: Vec<Action> = (0..6).map(|i| act(i, "Action", "")).collect();
    // each is 6*7 + 20 = 62 wide: 3 fit in 220 beside the 32 wide overflow button (3*62 + 2*2 + 2 + 32 = 224 > 220, so 2 do... )
    let l = layout(&list, r(0, 0, 220, 28), &w);
    assert!(l.overflow.is_some());
    let shown = l.slots.len();
    assert!((1..6).contains(&shown));
    assert_eq!(
        l.hidden,
        (shown..6).collect::<Vec<_>>(),
        "the first stay, the last go"
    );
    let o = l.overflow.unwrap();
    assert_eq!(o.x + o.width as i32, 220, "the ... button ends the row");
    assert!(l
        .slots
        .iter()
        .all(|s| s.rect.x + s.rect.width as i32 <= o.x));
    // everything is accounted for once
    let mut all: Vec<usize> = l
        .slots
        .iter()
        .map(|s| s.index)
        .chain(l.hidden.iter().copied())
        .collect();
    all.sort();
    assert_eq!(all, (0..6).collect::<Vec<_>>());
}

#[test]
fn a_region_too_narrow_for_a_button_holds_nothing() {
    let list = [act(1, "A", ""), act(2, "B", "")];
    let l = layout(&list, r(0, 0, 20, 28), &w);
    assert!(l.slots.is_empty() && l.overflow.is_none());
    assert_eq!(
        l.hidden,
        vec![0, 1],
        "they are not lost: the caller may offer them another way"
    );
    assert!(layout(&[], r(0, 0, 300, 28), &w).slots.is_empty());
}

#[test]
fn one_button_wide_shows_only_the_overflow_when_nothing_else_fits() {
    let list = [act(1, "A long label here", ""), act(2, "B", "")];
    let l = layout(&list, r(0, 0, 40, 28), &w);
    assert!(l.slots.is_empty());
    assert_eq!(l.overflow.map(|o| o.width), Some(BUTTON));
    assert_eq!(l.hidden, vec![0, 1]);
}

#[test]
fn a_point_hits_an_action_or_the_overflow_button() {
    let list: Vec<Action> = (0..6).map(|i| act(i, "Action", "")).collect();
    let l = layout(&list, r(0, 0, 220, 28), &w);
    let s = &l.slots[0].rect;
    assert_eq!(hit(&l, s.x + 3, 5), Some(Hit::Action(0)));
    let o = l.overflow.unwrap();
    assert_eq!(hit(&l, o.x + 3, 5), Some(Hit::Overflow));
    assert_eq!(hit(&l, -5, 5), None);
}

#[test]
fn the_menu_holds_the_hidden_actions_inside_the_screen() {
    let m = menu(&[3, 4, 5], r(1200, 2, 32, 28), r(0, 0, 1280, 800));
    assert_eq!(m.rows.len(), 3);
    assert!(m.rect.x >= 0 && m.rect.x + m.rect.width as i32 <= 1280);
    assert!(m
        .rows
        .iter()
        .all(|(_, row)| m.contains(row.x + 1, row.y + 1)));
    let (i, row) = m.rows[1];
    assert_eq!(m.hit(row.x + 2, row.y + 2), Some(i));
    assert_eq!(i, 4);
    assert_eq!(m.hit(-1, -1), None);
}

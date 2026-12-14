//! BL1832 (shell-micro-visuals 1.1 and 1.5): the privacy group sits between the date/time label and Show Desktop, in the order
//! microphone, camera, screen sharing, location; 4 px between items, 8 px from Show Desktop; only active resources take
//! space; the group never overlaps the date/time label, and the centre title gives way instead.
use sankasi_top_bar_native::bar::{BarLayout, ClockFormat, Element, BAR_HEIGHT};
use sankasi_top_bar_native::privacy::{Kind, Use};

fn uses(kinds: &[Kind]) -> Vec<Use> {
    kinds.iter().map(|k| Use { kind: *k, apps: vec!["App".into()], nodes: vec![vec![]] }).collect()
}

fn layout(width: f32, privacy: &[Kind]) -> BarLayout {
    let mut l = BarLayout::new();
    l.privacy = uses(privacy);
    l.compute(width, BAR_HEIGHT as f32, &[], "Files - Sankasi OS", &|s| s.len() as f32 * 7.0, 0, "us", &["us".into()], ClockFormat::TwentyFour);
    l
}

fn x_of(l: &BarLayout, name: &str) -> (f32, f32) {
    l.elements.iter().find(|(e, ..)| BarLayout::kind_name(e) == name).map(|(_, x, _, w)| (*x, *w)).unwrap_or_else(|| panic!("{name} laid out"))
}

#[test]
fn bl1832_group_order_gaps_and_position() {
    for width in [1280.0f32, 1920.0] {
        let l = layout(width, &Kind::ALL);
        let privacy: Vec<(&Element, f32, f32)> = l.elements.iter().filter(|(e, ..)| matches!(e, Element::Privacy { .. })).map(|(e, x, _, w)| (e, *x, *w)).collect();
        let kinds: Vec<Kind> = {
            let mut v = privacy.clone();
            v.sort_by(|a, b| a.1.total_cmp(&b.1));
            v.iter().map(|(e, ..)| match e { Element::Privacy { kind, .. } => *kind, _ => unreachable!() }).collect()
        };
        assert_eq!(kinds, [Kind::Mic, Kind::Camera, Kind::Screen, Kind::Location], "left to right");
        let mut xs: Vec<(f32, f32)> = privacy.iter().map(|(_, x, w)| (*x, *w)).collect();
        xs.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(xs.iter().all(|(_, w)| *w == 28.0), "28 px targets");
        for pair in xs.windows(2) {
            assert_eq!(pair[1].0 - (pair[0].0 + pair[0].1), 4.0, "4 px between indicators");
        }
        let (sx, _) = x_of(&l, "showdesktop");
        let (last_x, last_w) = *xs.last().unwrap();
        assert_eq!(sx - (last_x + last_w), 8.0, "8 px from Show Desktop");
        let (dx, dw) = x_of(&l, "datetime");
        assert!(dx + dw <= xs[0].0, "right of the date/time label, never over it: {dx}+{dw} vs {}", xs[0].0);
    }
}

#[test]
fn bl1832_only_active_resources_take_space_and_an_empty_group_is_zero_width() {
    let none = layout(1280.0, &[]);
    assert!(!none.elements.iter().any(|(e, ..)| matches!(e, Element::Privacy { .. })));
    let (dx0, _) = x_of(&none, "datetime");
    let one = layout(1280.0, &[Kind::Camera]);
    assert_eq!(one.elements.iter().filter(|(e, ..)| matches!(e, Element::Privacy { .. })).count(), 1);
    let (dx1, _) = x_of(&one, "datetime");
    assert_eq!(dx0 - dx1, 28.0 + 4.0 + 4.0, "one indicator pushes the rest of the cluster left by 28 + 4 + the 4 px of the 8 px margin");
    // Show Desktop does not move
    assert_eq!(x_of(&none, "showdesktop"), x_of(&one, "showdesktop"));
    // the label of an element is its tooltip: the resource, then the apps
    let tip = one.elements.iter().find_map(|(e, ..)| matches!(e, Element::Privacy { .. }).then(|| e.tooltip_label())).unwrap();
    assert_eq!(tip, "Camera\nApp");
}

#[test]
fn bl1832_a_crowded_bar_gives_the_title_room_not_the_indicators() {
    let l = layout(768.0, &Kind::ALL);
    let (dx, dw) = x_of(&l, "datetime");
    let mut xs: Vec<f32> = l.elements.iter().filter(|(e, ..)| matches!(e, Element::Privacy { .. })).map(|(_, x, ..)| *x).collect();
    xs.sort_by(f32::total_cmp);
    assert_eq!(xs.len(), 4, "all four stay");
    assert!(dx + dw <= xs[0]);
    if let Some((_, tx, _, tw)) = l.elements.iter().find(|(e, ..)| matches!(e, Element::CentreTitle { .. })) {
        let title_right = tx + tw;
        let cluster_left = l.elements.iter().filter(|(e, ..)| !matches!(e, Element::CentreTitle { .. } | Element::AppGrid | Element::AppMenu | Element::AppIcon { .. } | Element::AppOverflow { .. })).map(|(_, x, ..)| *x).fold(f32::MAX, f32::min);
        assert!(title_right <= cluster_left, "the title ends before the right cluster begins");
    }
}

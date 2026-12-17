//! BL9872 (owner/topbar-icon-zoom-visible, "where is the apps zoom animation in top bar"): the top bar's app icon
//! hover zoom must be VISIBLE. BL9607's magnification grew the icon inside the bar's island, which BL9774 clamped to
//! the island's inner height: a 20 px icon in a 28 px bar could grow ~2 px, so the zoom was invisible on PC5 and the
//! neighbours never scaled. These tests pin the fix (crate::dock_magnify + crate::dock_overlay):
//!
//! * the hovered icon renders at 1.6x (32 px, at least 30 px of ink in its column once the overlay clips nothing
//!   above the output top) and its neighbours at 1.25x (25 px, more than the 20 px rest),
//! * a 160 ms spring runs from rest to the target and back without a jump; Reduce Motion jumps to the target,
//! * the enlarged icons and the app's name hang below the bar in the overlay's picture.
use crate::{
    app_icons::IconCache,
    bar::Element,
    dock_magnify::{self, Badge, Magnify},
    text::TextRenderer,
};
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

/// Three app icon slots 36 px apart (slot i at x = 40 + 36i, 32 px wide), each with an icon that resolves to nothing
/// so the deterministic accent initial tile is drawn.
fn layout() -> Vec<(Element, f32, f32, f32)> {
    (0..3)
        .map(|i| {
            (
                Element::AppIcon {
                    app_id: format!("org.test.no-zoom-{i}"),
                    label: format!("App{i}"),
                    icon: "bl9872-no-such-icon".to_string(),
                    running: false,
                    active: false,
                    pinned: true,
                    workspace_count: 0,
                    demands_attention: false,
                    notification_count: 0,
                },
                40.0 + i as f32 * 36.0,
                0.0,
                32.0,
            )
        })
        .collect()
}

/// The column centre of app slot `i`.
fn slot_cx(i: usize) -> f32 {
    40.0 + i as f32 * 36.0 + 16.0
}

/// Rows of the pixmap at column `x` with any ink.
fn ink_rows(pm: &Pixmap, x: f32) -> usize {
    (0..pm.height())
        .filter(|&y| pm.pixel(x as u32, y).is_some_and(|p| p.alpha() > 0))
        .count()
}

#[test]
fn magnification_is_1_6_hovered_1_25_neighbours() {
    assert!((dock_magnify::magnification(3, Some(3)) - 1.6).abs() < 1e-6);
    assert!((dock_magnify::magnification(2, Some(3)) - 1.25).abs() < 1e-6);
    assert!((dock_magnify::magnification(4, Some(3)) - 1.25).abs() < 1e-6);
    assert!((dock_magnify::magnification(5, Some(3)) - 1.0).abs() < 1e-6);
    assert!((dock_magnify::target_size(3, Some(3)) - 32.0).abs() < 1e-3);
    assert!((dock_magnify::target_size(2, Some(3)) - 25.0).abs() < 1e-3);
    assert!((dock_magnify::target_size(3, None) - 20.0).abs() < 1e-3);
}

#[test]
fn spring_runs_160ms_and_reduce_motion_skips_it() {
    assert_eq!(dock_magnify::DOCK_SPRING_MS, 160, "the owner's spec: a 160 ms spring");
    assert!(dock_magnify::spring(0, false) < 0.01);
    assert!(dock_magnify::spring(80, false) > 0.5, "halfway through the spring it must be well on its way");
    assert!((dock_magnify::spring(160, false) - 1.0).abs() < 1e-9);
    assert!((dock_magnify::spring(0, true) - 1.0).abs() < 1e-9, "Reduce Motion: no motion to follow");
}

#[test]
fn springs_grow_to_target_and_settle_back_at_rest() {
    let now = Instant::now();
    let mut m = Magnify::new();
    m.retarget(Some(1), now, false);
    // At the first frame the icons stand at rest: the spring starts from where they are, never a jump.
    assert!((m.size(1, now) - 20.0).abs() < 0.5);
    assert!(m.running(now));
    std::thread::sleep(Duration::from_millis(200));
    let now = Instant::now();
    assert!((m.size(1, now) - 32.0).abs() < 0.01, "the hovered icon grows to 32 px");
    assert!((m.size(0, now) - 25.0).abs() < 0.01, "the neighbour grows to 25 px");
    // Leaving the row shrinks everything back to 20 px and then settles.
    m.retarget(None, Instant::now(), false);
    std::thread::sleep(Duration::from_millis(200));
    let now = Instant::now();
    assert!((m.size(1, now) - 20.0).abs() < 0.01);
    assert!(m.settled(now), "the overlay may be destroyed once the springs rest");
}

#[test]
fn reduce_motion_jumps_to_the_target_at_once() {
    let mut m = Magnify::new();
    m.retarget(Some(1), Instant::now(), true);
    assert!((m.size(1, Instant::now()) - 32.0).abs() < 0.01);
    assert!((m.size(0, Instant::now()) - 25.0).abs() < 0.01);
    m.retarget(None, Instant::now(), true);
    assert!((m.size(1, Instant::now()) - 20.0).abs() < 0.01);
    assert!(m.settled(Instant::now()));
}

#[test]
fn hit_index_finds_the_app_icon_under_the_pointer() {
    let layout = layout();
    assert_eq!(dock_magnify::hit_index(&layout, slot_cx(1), 14.0), Some(1));
    assert_eq!(dock_magnify::hit_index(&layout, slot_cx(0), 0.0), Some(0));
    assert_eq!(dock_magnify::hit_index(&layout, slot_cx(2), 27.0), Some(2));
    assert_eq!(dock_magnify::hit_index(&layout, slot_cx(1), 40.0), None, "below the bar: no icon");
    assert_eq!(dock_magnify::hit_index(&layout, 5.0, 14.0), None, "left of the app row: no icon");
}

#[test]
fn overlay_box_covers_the_slots_with_clear_glass() {
    let layout = layout();
    let slots = dock_magnify::app_slots(&layout);
    let (left, width) = dock_magnify::overlay_box(&slots, &[1]).unwrap();
    // Slot 1 spans 76..108; 12 px of clear glass on either side: 64 wide 56.
    assert!((left - 64.0).abs() < 1e-3);
    assert!((width - 56.0).abs() < 1e-3);
    assert!(dock_magnify::overlay_box(&slots, &[]).is_none());
}

/// The row's own test: hover the middle icon and paint the overlay's picture — the hovered icon renders at least
/// 30 px tall and the neighbours more than the 20 px rest, and the app's name hangs below the bar.
#[test]
fn hovered_icon_renders_at_least_30px_and_neighbours_past_20px() {
    let layout = layout();
    let mut m = Magnify::new();
    m.retarget(Some(1), Instant::now(), true); // Reduce Motion: the springs are at their targets at once.
    let badges = |i: usize| {
        if i == 1 {
            vec![Badge { caption: "3".to_string(), colour: [220, 50, 47], cx: 27.0, cy: 8.0 }]
        } else {
            Vec::new()
        }
    };
    let pic = dock_magnify::picture(
        &layout,
        &[0, 2, 1], // the hovered icon last: painted on top of its neighbours, as in a dock
        0.0,
        200.0,
        "App1",
        |i| m.size(i, Instant::now()),
        badges,
    );
    let mut icons = IconCache::default();
    let mut text = TextRenderer::new(13.0);
    let theme = sankasi_ui::theme::Theme::dark();
    let pm = dock_magnify::paint(
        &mut icons,
        &mut text,
        &theme,
        &pic,
        200,
        dock_magnify::OVERLAY_H as u32,
        1.0,
    )
    .expect("the overlay's pixmap must be buildable");
    let hovered = ink_rows(&pm, slot_cx(1));
    assert!(
        hovered >= 30,
        "BL9872: the hovered icon must render at least 30 px tall (1.6x of 20 px), got {hovered} px"
    );
    let neighbour = ink_rows(&pm, slot_cx(0));
    assert!(
        neighbour > 20,
        "BL9872: the neighbour must render past the 20 px rest (1.25x), got {neighbour} px"
    );
    // The count badge the bar drew under the enlarged tile is the overlay's.
    let badge = (0..pm.height())
        .filter(|&y| pm.pixel((slot_cx(1) + 11.0) as u32, y).is_some_and(|p| p.alpha() > 200))
        .count();
    assert!(badge > 0, "BL9872: the badge over the enlarged icon must be drawn");
    // The app's name capsule hangs below the bar's bottom edge (28 px) over the windows.
    let caption = (30..pm.height() as i32)
        .filter(|&y| pm.pixel(slot_cx(1) as u32, y as u32).is_some_and(|p| p.alpha() > 100))
        .count();
    assert!(caption > 0, "BL9872: the app's name must hang below the bar");
}

/// With nothing hovered every icon is at rest and the picture has nothing to draw.
#[test]
fn picture_is_empty_when_nothing_is_magnified() {
    let layout = layout();
    let m = Magnify::new();
    let pic = dock_magnify::picture(
        &layout,
        &[0, 1, 2],
        0.0,
        200.0,
        "",
        |i| m.size(i, Instant::now()),
        |_| Vec::new(),
    );
    assert!(pic.icons.is_empty());
    assert!(pic.label.is_empty());
}
/// On a 2x display (PC5) the name's capsule was drawn at 1x: a dark smudge over the neighbour at half the place, and the name without a body.
#[test]
fn the_name_capsule_is_under_its_icon_at_every_scale() {
    let layout = layout();
    let pic = dock_magnify::picture(&layout, &[1], 0.0, 200.0, "App1", |_| 32.0, |_| Vec::new());
    let theme = sankasi_ui::theme::Theme::dark();
    let (x, y, w, h) = pic.label_box;
    for scale in [1.0f32, 1.5, 2.0] {
        let (bw, bh) = ((200.0 * scale) as u32, (dock_magnify::OVERLAY_H * scale) as u32);
        let pm = dock_magnify::paint(&mut IconCache::default(), &mut TextRenderer::new(13.0), &theme, &pic, bw, bh, scale).unwrap();
        // the capsule's left end, clear of the letters, half way down
        let body = (0..(w / 2.0) as i32)
            .filter(|dx| pm.pixel(((x + *dx as f32) * scale) as u32, ((y + h / 2.0) * scale) as u32).is_some_and(|p| p.alpha() >= 200))
            .count();
        assert!(body > 10, "the capsule's body behind the name at {scale}x: {body}");
        // beside the icon, nothing is drawn over the neighbours
        let stray = (0..bh)
            .flat_map(|py| (0..((slot_cx(1) - 22.0) * scale) as u32).map(move |px| (px, py)))
            .filter(|&(px, py)| (py as f32) < (y - 1.0) * scale && pm.pixel(px, py).is_some_and(|p| p.alpha() > 0))
            .count();
        assert_eq!(stray, 0, "ink over the neighbouring icons at {scale}x");
    }
}

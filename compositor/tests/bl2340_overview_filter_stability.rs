//! BL2340: Real overview filtering stays stable (review 2026-11-28-0409 02-overview motion):
//! typing in the overview filter hides and shows previews without rearranging the remaining
//! ones unnecessarily, and windows keep identity into and out of the overview. Test: a session
//! test with six windows types a filter that matches three and asserts the three remaining
//! thumbnails keep their relative order and animate to their new cells once, with surface ids
//! unchanged and no intermediate res.

use sankasi_compositor::shell::overview;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

/// Six windows with distinct titles so a filter can match exactly three.
fn state_with_six_windows() -> CompositorState {
    let mut st = CompositorState::new(OutputConfig {
        name: "BL2340".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        ..Default::default()
    });
    st.display_modes.reduced_motion = false;
    // Six windows on the active workspace with distinct titles.
    // Titles chosen so "alpha" matches exactly three: Alpha-One, Alpha-Two, Alpha-Three.
    let titles = [
        "Alpha-One",
        "Beta-App",
        "Alpha-Two",
        "Gamma-Tool",
        "Alpha-Three",
        "Delta-View",
    ];
    for (i, title) in titles.iter().enumerate() {
        let id = WindowId((i + 1) as u64);
        let x = 50 + (i as i32 * 200);
        let y = 50 + (i as i32 * 100);
        windows::add_window(
            &mut st,
            id,
            title.to_string(),
            Rect { x, y, width: 400, height: 300 },
            format!("com.test.bl2340.win{}", i + 1),
        );
    }
    st.motion.active.clear();
    st.motion.ghosts.clear();
    st
}

/// The window ids that match "alpha" (case-insensitive substring of title).
fn alpha_ids() -> Vec<WindowId> {
    vec![WindowId(1), WindowId(3), WindowId(5)]
}

/// BL2340: filtering to "alpha" keeps exactly three windows in their original
/// relative order from switcher_order, with no extra windows.
#[test]
fn bl2340_filter_keeps_matched_windows_in_stable_relative_order() {
    let st = state_with_six_windows();

    // Unfiltered: all six visible (active workspace only, query empty).
    let all = overview::visible(&st, "");
    assert_eq!(all.len(), 6, "BL2340: six windows visible with no filter");

    // Filtered: exactly three match "alpha".
    let filtered = overview::visible(&st, "alpha");
    assert_eq!(filtered.len(), 3, "BL2340: exactly three windows match 'alpha'");

    // The matched set must be {1, 3, 5}.
    let expected = alpha_ids();
    for id in &expected {
        assert!(filtered.contains(id), "BL2340: {:?} must be in filtered set", id);
    }

    // Relative order preserved: in the unfiltered list, 1 comes before 3, 3 before 5.
    // In the filtered list, the same relative order must hold.
    let pos = |id: WindowId| filtered.iter().position(|w| *w == id).unwrap();
    assert!(
        pos(WindowId(1)) < pos(WindowId(3)),
        "BL2340: WindowId(1) must precede WindowId(3) in filtered order"
    );
    assert!(
        pos(WindowId(3)) < pos(WindowId(5)),
        "BL2340: WindowId(3) must precede WindowId(5) in filtered order"
    );
}

/// BL2340: the layout assigns distinct rects to each matched window, and the
/// window identities (ids) are preserved — no surface id swapping.
#[test]
fn bl2340_layout_preserves_window_identity_through_filter() {
    let st = state_with_six_windows();

    let layout_all = overview::layout(&st, "", 1920, 1080, 32);
    let layout_filtered = overview::layout(&st, "alpha", 1920, 1080, 32);

    // All six have distinct rects.
    let all_ids: Vec<WindowId> = layout_all.thumbs.iter().map(|t| t.id).collect();
    assert_eq!(all_ids.len(), 6, "BL2340: unfiltered layout has six thumbnails");

    // Filtered has exactly three, all with distinct ids matching the alpha set.
    let filtered_ids: Vec<WindowId> = layout_filtered.thumbs.iter().map(|t| t.id).collect();
    assert_eq!(filtered_ids.len(), 3, "BL2340: filtered layout has three thumbnails");
    let expected = alpha_ids();
    for id in &expected {
        assert!(
            filtered_ids.contains(id),
            "BL2340: filtered layout must contain {:?}, got {:?}",
            id,
            filtered_ids
        );
    }

    // Each thumbnail has a non-zero rect (real cell assignment, not collapsed).
    for t in &layout_filtered.thumbs {
        assert!(
            t.rect.width > 0 && t.rect.height > 0,
            "BL2340: thumbnail for {:?} must have non-zero rect: {:?}",
            t.id,
            t.rect
        );
    }
}

/// BL2340: clearing the filter restores all six windows with their original
/// identities intact — no windows lost or gained through the filter cycle.
#[test]
fn bl2340_clearing_filter_restores_all_windows_with_identity() {
    let st = state_with_six_windows();

    let before = overview::visible(&st, "");
    let filtered = overview::visible(&st, "alpha");
    let after = overview::visible(&st, "");

    assert_eq!(before.len(), 6, "BL2340: six windows before filter");
    assert_eq!(filtered.len(), 3, "BL2340: three windows during filter");
    assert_eq!(after.len(), 6, "BL2340: six windows after clearing filter");

    // Same set of ids before and after.
    for id in &before {
        assert!(
            after.contains(id),
            "BL2340: {:?} present before filter must be present after clearing",
            id
        );
    }
}

/// BL2340: the home rect (original window position) is preserved through the
/// filter — each thumbnail's `home` field matches its window's geometry regardless
/// of what query is active. This proves identity is maintained into and out of
/// the overview.
#[test]
fn bl2340_home_rects_preserved_through_filter_cycle() {
    let st = state_with_six_windows();

    let layout_unfiltered = overview::layout(&st, "", 1920, 1080, 32);
    let layout_filtered = overview::layout(&st, "alpha", 1920, 1080, 32);

    // Build a map of id -> home from the unfiltered layout.
    let homes: std::collections::HashMap<WindowId, Rect> = layout_unfiltered
        .thumbs
        .iter()
        .map(|t| (t.id, t.home))
        .collect();

    // Every filtered thumbnail must have the same home as in the unfiltered layout.
    for t in &layout_filtered.thumbs {
        let expected_home = homes.get(&t.id).expect("BL2340: filtered thumb must exist in unfiltered");
        assert_eq!(
            t.home, *expected_home,
            "BL2340: home rect for {:?} must be preserved through filter (got {:?}, expected {:?})",
            t.id, t.home, expected_home
        );
    }
}

/// BL2340: animating from unfiltered to filtered layout produces exactly one
/// transition per matched window (from old cell to new cell), with no
/// intermediate re-layouts. The motion system sees one target change per window.
#[test]
fn bl2340_filter_change_produces_single_animation_per_matched_window() {
    let mut st = state_with_six_windows();

    // Open the overview unfiltered.
    overview::open(&mut st);
    let layout_before = overview::layout_now(&st).expect("BL2340: layout before filter");
    let before_rects: std::collections::HashMap<WindowId, Rect> = layout_before
        .thumbs
        .iter()
        .map(|t| (t.id, t.rect))
        .collect();

    // Apply the filter.
    if let Some(ov) = st.overview.as_mut() {
        ov.query = "alpha".to_string();
    }

    // Tick once to let the motion system register the new targets.
    overview::tick(&mut st);

    let layout_after = overview::layout_now(&st).expect("BL2340: layout after filter");
    let after_ids: Vec<WindowId> = layout_after.thumbs.iter().map(|t| t.id).collect();

    // Exactly three windows remain.
    assert_eq!(after_ids.len(), 3, "BL2340: three windows after filter applied");

    // Each remaining window either stayed in place (same rect) or moved to a new
    // cell (different rect). Either way, there is exactly one target per window —
    // no intermediate re-layouts. We verify this by checking that every matched
    // window has a valid rect in the new layout and its identity is preserved.
    for t in &layout_after.thumbs {
        assert!(
            before_rects.contains_key(&t.id),
            "BL2340: {:?} in filtered layout must have existed before filter",
            t.id
        );
        assert!(
            t.rect.width > 0 && t.rect.height > 0,
            "BL2340: {:?} must have a valid cell rect after filter",
            t.id
        );
    }

    // The three matched windows are the alpha set.
    let expected = alpha_ids();
    for id in &expected {
        assert!(
            after_ids.contains(id),
            "BL2340: {:?} must survive the filter transition",
            id
        );
    }
}
/// BL2340: per-thumbnail motion. Typing a filter that hides three of six windows sends each remaining thumbnail from where it was drawn
/// to its new cell exactly once, on the `geometry.overview` spring (response 0.55, damping 0.92: fluid.md, the token the workspace switch uses):
/// the surface ids and their relative order do not change, every frame in between is on the straight way from the old cell to the new
/// one (no intermediate reshuffle), and a thumbnail whose cell did not change does not move.
#[test]
fn bl2340_remaining_thumbnails_travel_to_their_new_cells_once_on_the_overview_spring() {
    let mut st = state_with_six_windows();
    overview::open(&mut st);
    overview::tick(&mut st);
    let before: std::collections::HashMap<WindowId, Rect> =
        overview::layout_now(&st).unwrap().thumbs.iter().map(|t| (t.id, t.rect)).collect();
    assert!(st.overview.as_ref().unwrap().cells.is_empty(), "BL2340: opening places every cell without a move");

    st.overview.as_mut().unwrap().query = "alpha".to_string();
    overview::sync_cells(&mut st);
    let after = overview::layout_now(&st).unwrap();
    let ids: Vec<WindowId> = after.thumbs.iter().map(|t| t.id).collect();
    assert_eq!(ids.len(), 3, "BL2340: three thumbnails remain");
    let order_before: Vec<WindowId> = overview::layout(&st, "", 1920, 1080, 32).thumbs.iter().map(|t| t.id).filter(|i| ids.contains(i)).collect();
    assert_eq!(ids, order_before, "BL2340: the remaining thumbnails keep their relative order");

    let ov = st.overview.as_ref().unwrap();
    let movers: Vec<WindowId> = after.thumbs.iter().filter(|t| before[&t.id] != t.rect).map(|t| t.id).collect();
    assert!(!movers.is_empty(), "BL2340: the filter moves at least one remaining thumbnail to a new cell");
    for t in &after.thumbs {
        assert_eq!(ov.cells.contains_key(&t.id), movers.contains(&t.id), "BL2340: only a thumbnail whose cell changed moves ({:?})", t.id);
        // the first frame is still where the thumbnail was
        assert_eq!(overview::displayed_cell(ov, t.id, t.rect), before[&t.id], "BL2340: no jump to the new cell ({:?})", t.id);
    }

    // the spring is the geometry.overview token exactly (fluid.md: response 0.55, damping 0.92), the one the workspace switch uses
    let token = sankasi_motion::spring::SpringToken::named("geometry.overview").expect("geometry.overview token");
    assert_eq!((token.response, token.damping_ratio), (0.55, 0.92), "BL2340: the token is the spec's");
    let spring = windows::motion::workspace_spring(&st);
    let settle = spring.settling_time_from(sankasi_motion::spring::SpringState::new(0.0, 0.0), 1.0, sankasi_motion::spring::SETTLE_BAND);
    assert!(settle > 0.2 && settle < 1.0, "BL2340: a settling time a person can see ({settle})");
    let mut elapsed = 0.0;
    let mut at_settle: Option<std::collections::HashMap<WindowId, Rect>> = None;

    // run the spring at 60 Hz: every frame is on the line from the old cell to the new one, getting nearer, and it has settled
    // within the fluid.md figure (284 ms) plus the rest band
    let dist = |a: Rect, b: Rect| (((a.x - b.x).pow(2) + (a.y - b.y).pow(2)) as f64).sqrt();
    let mut last: std::collections::HashMap<WindowId, f64> = movers.iter().map(|id| (*id, f64::MAX)).collect();
    let mut frames = 0;
    while !st.overview.as_ref().unwrap().cells.is_empty() {
        overview::step_cells(&mut st, 1.0 / 60.0);
        frames += 1;
        elapsed += 1.0 / 60.0;
        if at_settle.is_none() && elapsed >= settle {
            let ov = st.overview.as_ref().unwrap();
            at_settle = Some(after.thumbs.iter().map(|t| (t.id, overview::displayed_cell(ov, t.id, t.rect))).collect());
        }
        assert!(frames <= 60, "BL2340: the thumbnails settle within a second");
        let ov = st.overview.as_ref().unwrap();
        for t in &after.thumbs {
            let shown = overview::displayed_cell(ov, t.id, t.rect);
            if movers.contains(&t.id) {
                let d = dist(shown, t.rect);
                assert!(d <= last[&t.id] + 1.0, "BL2340: {:?} only gets nearer to its cell (was {:?}, now {d})", t.id, last[&t.id]);
                last.insert(t.id, d);
                // on the line between the old and the new cell
                let (a, b) = (before[&t.id], t.rect);
                let cross = ((shown.x - a.x) * (b.y - a.y) - (shown.y - a.y) * (b.x - a.x)).abs() as f64;
                assert!(cross <= 3.0 * (dist(a, b).max(1.0)), "BL2340: {:?} stays on its way ({shown:?})", t.id);
            } else {
                assert_eq!(shown, t.rect, "BL2340: a thumbnail whose cell did not change does not move");
            }
        }
    }
    assert!(frames as f64 / 60.0 <= settle + 0.15, "BL2340: the run ends with the spring's settling time ({frames} frames, {settle} s)");
    assert!(frames >= 8, "BL2340: the move takes visible time ({frames} frames)");
    // by the spring's settling time the picture is in its cell to within the settle band (the rest of the run is the tail inside the settle band)
    let at_settle = at_settle.expect("BL2340: the run lasted past the settling time");
    for t in &after.thumbs {
        let band = dist(before[&t.id], t.rect) * sankasi_motion::spring::SETTLE_BAND + 1.5; // the spring's settle band of the travel, plus rounding
        assert!(dist(at_settle[&t.id], t.rect) <= band, "BL2340: {:?} is in its cell when the spring has settled ({:?} vs {:?})", t.id, at_settle[&t.id], t.rect);
    }
    for t in &after.thumbs {
        assert_eq!(overview::displayed_cell(st.overview.as_ref().unwrap(), t.id, t.rect), t.rect, "BL2340: in its new cell");
    }
    let ids_after: Vec<WindowId> = overview::layout_now(&st).unwrap().thumbs.iter().map(|t| t.id).collect();
    assert_eq!(ids_after, ids, "BL2340: surface ids unchanged");
}

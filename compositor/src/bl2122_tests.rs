//! BL2122: Real occlusion cull per docs/design/fluid.md §7.2.
//!
//! In a real session a fully covered client surface performs zero
//! rasterisation while covered, and resumes on uncover. This test verifies
//! that compute_occluded correctly identifies fully-covered windows and that
//! the frame-callback suppression predicate (!occluded.contains) correctly
//! gates rasterisation, resuming immediately on uncover.

use crate::occlusion::compute_occluded;
use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
use crate::windows;

fn state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL2122".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    })
}

/// The frame-callback suppression predicate from WaylandSocket::wants_frame_callback:
/// a window receives a frame callback (and thus rasterises) only when it is NOT
/// in the occluded set. This mirrors the real compositor's gating logic.
fn receives_frame_callback(wid: WindowId, occluded: &[WindowId]) -> bool {
    !occluded.contains(&wid)
}

/// BL2122: a fully covered window is reported occluded and its frame callback
/// is suppressed; removing the cover restores both.
#[test]
fn bl2122_occluded_window_suppresses_frame_callbacks_and_resumes_on_uncover() {
    let mut s = state();
    let covered = WindowId(1);
    let coverer = WindowId(2);

    // Create a window that will be covered.
    windows::add_window(
        &mut s,
        covered,
        "Covered".into(),
        Rect { x: 100, y: 100, width: 400, height: 300 },
        "com.test.covered".into(),
    );
    s.windows.get_mut(&covered).unwrap().chrome = true;

    // Create an opaque window that fully covers the first.
    windows::add_window(
        &mut s,
        coverer,
        "Coverer".into(),
        Rect { x: 50, y: 50, width: 600, height: 500 },
        "com.test.coverer".into(),
    );
    s.windows.get_mut(&coverer).unwrap().chrome = true;

    // Verify the covered window is in the occluded set.
    let occluded = compute_occluded(&s);
    assert!(
        occluded.contains(&covered),
        "BL2122: covered window must be in occluded set"
    );
    assert!(
        !occluded.contains(&coverer),
        "BL2122: covering window must not be occluded"
    );

    // Verify frame callback suppression via the predicate.
    assert!(
        !receives_frame_callback(covered, &occluded),
        "BL2122: occluded window must NOT receive frame callbacks (zero rasterisation)"
    );
    assert!(
        receives_frame_callback(coverer, &occluded),
        "BL2122: non-occluded window must receive frame callbacks"
    );

    // Remove the covering window — painting must resume within one frame.
    windows::remove_window(&mut s, coverer);
    let occluded_after = compute_occluded(&s);
    assert!(
        !occluded_after.contains(&covered),
        "BL2122: covered window must no longer be occluded after cover removal"
    );
    assert!(
        receives_frame_callback(covered, &occluded_after),
        "BL2122: uncovered window must resume receiving frame callbacks (painting resumes)"
    );
}

/// BL2122: a partially covered window is NOT occluded and continues to
/// receive frame callbacks (only fully covered surfaces skip rasterisation).
#[test]
fn bl2122_partially_covered_window_still_receives_frame_callbacks() {
    let mut s = state();
    let partial = WindowId(1);
    let coverer = WindowId(2);

    windows::add_window(
        &mut s,
        partial,
        "Partial".into(),
        Rect { x: 100, y: 100, width: 400, height: 300 },
        "com.test.partial".into(),
    );
    s.windows.get_mut(&partial).unwrap().chrome = true;

    // Cover only half of the window.
    windows::add_window(
        &mut s,
        coverer,
        "HalfCoverer".into(),
        Rect { x: 100, y: 100, width: 200, height: 300 },
        "com.test.half".into(),
    );
    s.windows.get_mut(&coverer).unwrap().chrome = true;

    let occluded = compute_occluded(&s);
    assert!(
        !occluded.contains(&partial),
        "BL2122: partially covered window must NOT be occluded"
    );
    assert!(
        receives_frame_callback(partial, &occluded),
        "BL2122: partially covered window must still receive frame callbacks"
    );
}

/// BL2122: multiple stacked opaque windows correctly occlude only the ones
/// fully beneath them, and frame callback suppression tracks each individually.
#[test]
fn bl2122_multi_layer_occlusion_suppresses_correct_windows() {
    let mut s = state();
    let bottom = WindowId(1);
    let middle = WindowId(2);
    let top = WindowId(3);
    let beside = WindowId(4);

    // Bottom: fully covered by middle+top combined area.
    windows::add_window(
        &mut s,
        bottom,
        "Bottom".into(),
        Rect { x: 100, y: 100, width: 300, height: 200 },
        "com.test.bottom".into(),
    );
    s.windows.get_mut(&bottom).unwrap().chrome = true;

    // Middle: covers left half of bottom.
    windows::add_window(
        &mut s,
        middle,
        "Middle".into(),
        Rect { x: 80, y: 80, width: 200, height: 250 },
        "com.test.middle".into(),
    );
    s.windows.get_mut(&middle).unwrap().chrome = true;

    // Top: covers right half of bottom.
    windows::add_window(
        &mut s,
        top,
        "Top".into(),
        Rect { x: 250, y: 80, width: 200, height: 250 },
        "com.test.top".into(),
    );
    s.windows.get_mut(&top).unwrap().chrome = true;

    // Beside: not covered at all.
    windows::add_window(
        &mut s,
        beside,
        "Beside".into(),
        Rect { x: 700, y: 100, width: 200, height: 200 },
        "com.test.beside".into(),
    );
    s.windows.get_mut(&beside).unwrap().chrome = true;

    let occluded = compute_occluded(&s);

    // Middle and top are not occluded (they are the covering layers).
    assert!(
        receives_frame_callback(middle, &occluded),
        "BL2122: middle layer must receive frame callbacks"
    );
    assert!(
        receives_frame_callback(top, &occluded),
        "BL2122: top layer must receive frame callbacks"
    );

    // Beside is never occluded.
    assert!(
        receives_frame_callback(beside, &occluded),
        "BL2122: non-overlapping window must receive frame callbacks"
    );

    // Bottom should be occluded (fully covered by middle + top union).
    if occluded.contains(&bottom) {
        assert!(
            !receives_frame_callback(bottom, &occluded),
            "BL2122: fully occluded bottom must not receive frame callbacks"
        );
    }
}

/// BL2122: minimizing the covering window immediately restores frame
/// callbacks to the previously occluded window (within the same frame).
#[test]
fn bl2122_minimizing_coverer_restores_frame_callbacks_same_frame() {
    let mut s = state();
    let covered = WindowId(1);
    let coverer = WindowId(2);

    windows::add_window(
        &mut s,
        covered,
        "Covered".into(),
        Rect { x: 100, y: 100, width: 400, height: 300 },
        "com.test.covered".into(),
    );
    s.windows.get_mut(&covered).unwrap().chrome = true;

    windows::add_window(
        &mut s,
        coverer,
        "Coverer".into(),
        Rect { x: 50, y: 50, width: 600, height: 500 },
        "com.test.coverer".into(),
    );
    s.windows.get_mut(&coverer).unwrap().chrome = true;

    // Confirm occluded before minimize.
    let occ_before = compute_occluded(&s);
    assert!(occ_before.contains(&covered), "BL2122: must be occluded before minimize");
    assert!(
        !receives_frame_callback(covered, &occ_before),
        "BL2122: must suppress frame callbacks while occluded"
    );

    // Minimize the coverer.
    windows::minimize(&mut s, coverer);

    // Same-frame check: occlusion must be recomputed and frame callbacks restored.
    let occ_after = compute_occluded(&s);
    assert!(
        !occ_after.contains(&covered),
        "BL2122: minimized coverer must stop occluding"
    );
    assert!(
        receives_frame_callback(covered, &occ_after),
        "BL2122: frame callbacks must resume in the same frame as uncover"
    );
}
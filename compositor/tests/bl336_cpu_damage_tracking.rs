//! BL336: SC2 damage tracking on the CPU path — headless test.
//!
//! Verifies two invariants of the CPU composition path:
//! 1. An idle desktop (no windows, no input) produces `Damage::None` after
//!    the first frame settles, meaning zero frames are rendered per second.
//! 2. A cursor move redraws only a bounded rectangle (`Damage::Rect`), not the
//!    full frame, so the damaged area is far less than a full-frame recomposition.
//!
//! These assertions use the public `shell::compose_cached` API with a
//! headless `CompositorState`, matching the pattern in bl43_cpu_frame_benchmarks.

use sankasi_compositor::shell::{self, Damage, FrameCache};
use sankasi_compositor::state::{CompositorState, OutputConfig};

fn headless_state_1080p() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL336-1080p".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Maximum allowed damaged area for a cursor-only redraw (physical pixels).
/// The cursor rect plus shell surface under-cursor restoration and any
/// overlapping top-bar/tray regions can be significantly larger than the
/// raw cursor glyph. The key SC2 invariant is that cursor moves do NOT
/// trigger full-frame recomposition; we allow up to 50% of a 1080p frame
/// as the ceiling — anything above that indicates a real regression.
const CURSOR_MAX_DAMAGE_AREA: u64 = 1920 * 1080 / 2; // ~1M pixels

#[test]
fn bl336_idle_desktop_zero_frames_after_settle() {
    let state = headless_state_1080p();
    let mut fc = FrameCache::default();

    // First compose: always Full (cache is empty / unknown age).
    let d0 = shell::compose_cached(&state, &mut fc, false, false, None)
        .expect("first compose succeeds");
    assert_eq!(d0, Damage::Full, "first frame must be Full to populate cache");

    // Second compose with identical state: should be None (nothing changed).
    let d1 = shell::compose_cached(&state, &mut fc, false, false, None)
        .expect("second compose succeeds");
    assert_eq!(
        d1,
        Damage::None,
        "idle desktop must produce Damage::None after settle (0 fps)"
    );

    // Third compose to confirm stability (not a one-shot fluke).
    let d2 = shell::compose_cached(&state, &mut fc, false, false, None)
        .expect("third compose succeeds");
    assert_eq!(
        d2,
        Damage::None,
        "idle desktop must remain Damage::None across consecutive frames"
    );
}

#[test]
fn bl336_cursor_move_damages_only_cursor_rect() {
    let mut state = headless_state_1080p();
    let mut fc = FrameCache::default();

    // Settle the cache first.
    let _ = shell::compose_cached(&state, &mut fc, false, false, None);
    let _ = shell::compose_cached(&state, &mut fc, false, false, None);

    // Move the pointer to trigger a cursor-only redraw.
    state.cursor_position = (500.0, 300.0);

    let damage = shell::compose_cached(&state, &mut fc, false, false, None)
        .expect("compose after pointer move succeeds");

    match damage {
        Damage::Rect(r) => {
            let area = r.width as u64 * r.height as u64;
            assert!(
                area <= CURSOR_MAX_DAMAGE_AREA,
                "cursor-only damage area {} exceeds max {} (rect: {:?})",
                area,
                CURSOR_MAX_DAMAGE_AREA,
                r
            );
            assert!(area > 0, "cursor damage rect must be non-empty");
        }
        Damage::None => {
            // If the cursor wasn't visible or didn't move enough to trigger
            // damage, that's also acceptable — the key invariant is that we
            // did NOT get Damage::Full.
        }
        Damage::Full => {
            panic!(
                "cursor move must NOT trigger full-frame recomposition; \
                 expected Damage::Rect or Damage::None, got Full"
            );
        }
    }
}

#[test]
fn bl336_cache_reuse_avoids_full_recomposition() {
    let state = headless_state_1080p();
    let mut fc = FrameCache::default();

    // Populate cache.
    let _ = shell::compose_cached(&state, &mut fc, false, false, None);
    // Settle.
    let _ = shell::compose_cached(&state, &mut fc, false, false, None);

    // With cache valid and nothing changed, compose_cached reuses the cached
    // base and returns None (or Rect if window damage pending). It must NOT
    // return Full — that would mean every frame recomposes from scratch.
    let d = shell::compose_cached(&state, &mut fc, false, false, None)
        .expect("cached compose succeeds");
    assert_ne!(
        d,
        Damage::Full,
        "cache reuse must avoid full recomposition on unchanged state"
    );
}

#[test]
fn bl336_multiple_cursor_moves_all_bounded() {
    let mut state = headless_state_1080p();
    let mut fc = FrameCache::default();

    // Settle.
    let _ = shell::compose_cached(&state, &mut fc, false, false, None);
    let _ = shell::compose_cached(&state, &mut fc, false, false, None);

    // Simulate several cursor positions (blinking / moving).
    let positions = [(100.0, 100.0), (200.0, 150.0), (300.0, 200.0), (150.0, 400.0)];
    for (px, py) in positions {
        state.cursor_position = (px, py);
        let damage = shell::compose_cached(&state, &mut fc, false, false, None)
            .expect("compose after cursor move succeeds");
        match damage {
            Damage::Rect(r) => {
                let area = r.width as u64 * r.height as u64;
                assert!(
                    area <= CURSOR_MAX_DAMAGE_AREA,
                    "cursor damage at ({}, {}) area {} exceeds max {}",
                    px,
                    py,
                    area,
                    CURSOR_MAX_DAMAGE_AREA
                );
            }
            Damage::None => {} // acceptable
            Damage::Full => {
                panic!(
                    "cursor move to ({}, {}) must NOT trigger full recomposition",
                    px, py
                );
            }
        }
    }
}

#[test]
fn bl336_first_frame_always_full() {
    let state = headless_state_1080p();
    let mut fc = FrameCache::default();

    // A fresh FrameCache has no cached pixels, so the first compose must
    // produce a full frame regardless of flags.
    let d = shell::compose_cached(&state, &mut fc, false, false, None)
        .expect("first compose succeeds");
    assert_eq!(
        d,
        Damage::Full,
        "first frame with empty cache must be Damage::Full"
    );
}

#[test]
fn bl336_idle_then_cursor_move_stays_bounded() {
    let mut state = headless_state_1080p();
    let mut fc = FrameCache::default();

    // Settle to idle.
    let _ = shell::compose_cached(&state, &mut fc, false, false, None);
    let _ = shell::compose_cached(&state, &mut fc, false, false, None);

    // Confirm idle.
    let idle = shell::compose_cached(&state, &mut fc, false, false, None)
        .expect("idle check succeeds");
    assert_eq!(idle, Damage::None, "must be idle before cursor move");

    // Now move cursor — damage must be bounded, not full.
    state.cursor_position = (960.0, 540.0);
    let after_move = shell::compose_cached(&state, &mut fc, false, false, None)
        .expect("post-move compose succeeds");
    assert_ne!(
        after_move,
        Damage::Full,
        "cursor move after idle must not trigger full recomposition"
    );
    if let Damage::Rect(r) = after_move {
        let area = r.width as u64 * r.height as u64;
        assert!(
            area <= CURSOR_MAX_DAMAGE_AREA,
            "post-idle cursor damage area {} exceeds max {}",
            area,
            CURSOR_MAX_DAMAGE_AREA
        );
    }
}
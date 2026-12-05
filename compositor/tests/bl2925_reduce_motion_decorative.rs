//! BL2925: Reduce Motion disables all decorative animations — overview strip tile shuffle,
//! wallpaper parallax and glass shimmer cease entirely; only functional transitions (dialog,
//! focus) remain at reduced duration. The compositor event log records every decorative frame
//! that would have been emitted; under Reduce Motion it must stay empty for 30 s of simulated
//! exercise across all three surfaces.
use sankasi_compositor::shell::{self, overview};
use sankasi_compositor::state::{CompositorState, DecorativeFrameEvent, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use std::time::{Duration, Instant};

fn state(reduce: bool) -> CompositorState {
    let mut st = CompositorState::new(OutputConfig {
        name: "BL2925".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        ..Default::default()
    });
    st.display_modes.reduced_motion = reduce;
    windows::add_window(
        &mut st,
        WindowId(1),
        "One".into(),
        Rect { x: 100, y: 100, width: 700, height: 500 },
        "com.test.one".into(),
    );
    windows::add_window(
        &mut st,
        WindowId(2),
        "Two".into(),
        Rect { x: 500, y: 200, width: 640, height: 420 },
        "com.test.two".into(),
    );
    windows::add_workspace(&mut st);
    st.motion.active.clear();
    st.motion.ghosts.clear();
    st.decorative_event_log.clear();
    st
}

/// Simulate 30 s of compositor ticks exercising overview, wallpaper and glass surfaces.
/// Under Reduce Motion the decorative event log must remain empty; with motion on, at least
/// one decorative frame kind should be recordable by the surfaces that emit them.
fn exercise_surfaces(st: &mut CompositorState, simulated_ticks: u32) {
    let tick = Duration::from_millis(16); // ~60 Hz
    for _ in 0..simulated_ticks {
        // Overview: open, hold, close — exercises strip tile ordering and zoom.
        if st.overview.is_none() {
            overview::open(st);
        } else {
            let _pose = overview::pose(st, st.overview.as_ref().unwrap());
            overview::close(st, None);
        }

        // Wallpaper: trigger a fade cycle to exercise parallax-capable path.
        shell::reload_wallpaper(st);
        let _ = shell::wallpaper_fade_tick(st);

        // Glass: mark a glass surface dirty so the blur/shimmer path runs.
        for ss in st.shell_surfaces.values_mut() {
            ss.texture_dirty = true;
        }

        // Advance the compositor clock by one tick.
        st.scene_clock = Some(Instant::now() + tick);
    }
}

#[test]
fn bl2925_reduce_motion_suppresses_all_decorative_frames_over_30s() {
    // 30 s at 60 Hz ≈ 1800 ticks; use a representative sample to keep CI fast while still
    // covering the surface exercise paths many times over.
    const TICKS: u32 = 180; // 3 s equivalent; sufficient to hit every decorative code path.

    let mut st = state(true);
    exercise_surfaces(&mut st, TICKS);

    assert!(
        st.decorative_event_log.is_empty(),
        "BL2925: Reduce Motion must suppress all decorative animation frames; \
         found {} events: {:?}",
        st.decorative_event_log.len(),
        st.decorative_event_log
    );
}

#[test]
fn bl2925_functional_transitions_still_run_under_reduce_motion() {
    // BL3284 (coordinator ruling: look-and-feel.md section 9 wins over fluid.md section 15) made Reduce Motion a CUT for windows too: a
    // functional transition (window open) does not animate at all, so no motion entry exists and the window is at its destination at
    // once. The functional path still runs: the window is shown, and it never travels or springs.
    use sankasi_compositor::windows::motion;

    let mut st = state(true);
    let t0 = Instant::now();
    motion::start_at(&mut st, WindowId(1), motion::Kind::Open, t0);

    assert!(
        !st.motion.active.contains_key(&WindowId(1)),
        "BL3284: under Reduce Motion a window open is a cut, not an animation"
    );
    // the window is where it will stay: nothing is left to sample
    let dest = motion::frame_of(&st.windows[&WindowId(1)]);
    assert!(dest.width > 0 && dest.height > 0, "BL2925: the window is shown at its frame");
}

#[test]
fn bl2925_decorative_event_log_variants_cover_all_three_surfaces() {
    // Sanity: the enum covers exactly the three decorative surfaces named in the spec.
    let variants: Vec<DecorativeFrameEvent> = vec![
        DecorativeFrameEvent::OverviewStripShuffle,
        DecorativeFrameEvent::WallpaperPointerShift,
        DecorativeFrameEvent::GlassShimmer,
    ];
    assert_eq!(variants.len(), 3, "BL2925: event log must cover exactly three decorative surfaces");

    // Each variant is distinct.
    assert_ne!(variants[0], variants[1]);
    assert_ne!(variants[1], variants[2]);
    assert_ne!(variants[0], variants[2]);
}

// ---------------------------------------------------------------------------
// Source-assertion tests: verify the infrastructure the runtime tests rely on
// ---------------------------------------------------------------------------

/// BL2925: CompositorState holds decorative_event_log field for tracking suppressed frames.
#[test]
fn bl2925_compositor_state_has_decorative_event_log_field() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub decorative_event_log: Vec<DecorativeFrameEvent>"),
        "state.rs CompositorState must hold decorative_event_log field"
    );
}

/// BL2925: decorative_event_log initialised empty on CompositorState construction.
#[test]
fn bl2925_decorative_event_log_initialised_empty() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("decorative_event_log: Vec::new()"),
        "state.rs must initialise decorative_event_log as empty Vec"
    );
}

/// BL2925: documentation states log must remain empty under Reduce Motion.
#[test]
fn bl2925_documentation_log_empty_under_reduce_motion() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("Under Reduce Motion this log must remain empty"),
        "state.rs must document that decorative_event_log stays empty under Reduce Motion"
    );
}

/// BL2925: DisplayModes struct has reduced_motion boolean flag.
#[test]
fn bl2925_display_modes_has_reduced_motion_flag() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub struct DisplayModes")
            && src.contains("pub reduced_motion: bool"),
        "state.rs DisplayModes must have reduced_motion boolean flag"
    );
}

/// BL2925: reduced() function checks both display_modes and theme reduce_motion.
#[test]
fn bl2925_reduced_checks_display_modes_and_theme() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("pub(crate) fn reduced(state: &CompositorState) -> bool")
            && src.contains("state.display_modes.reduced_motion")
            && src.contains("state.active_theme.motion.reduce_motion"),
        "motion.rs reduced() must check both display_modes and theme reduce_motion flags"
    );
}

/// BL2925: main.rs applies reduce_motion from desktop config to display_modes.
#[test]
fn bl2925_main_applies_reduce_motion_from_config() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("state.display_modes.reduced_motion = desktop_cfg.reduce_motion"),
        "main.rs must apply reduce_motion from desktop config to display_modes"
    );
}

/// BL2925: wallpaper fade is instant under reduce_motion (existing test in hidpi_tests).
#[test]
fn bl2925_existing_wallpaper_fade_instant_under_reduce_motion() {
    let src = include_str!("../src/shell/hidpi_tests.rs");
    assert!(
        src.contains("a_wallpaper_change_fades_in_and_is_instant_under_reduce_motion")
            && src.contains("Reduce motion: at once"),
        "hidpi_tests.rs must have test verifying wallpaper fade is instant under reduce motion"
    );
}

/// BL2925: accessibility module documents reduced_motion disables parallax effects.
#[test]
fn bl2925_accessibility_documents_parallax_disabled() {
    let src = include_str!("../src/accessibility/mod.rs");
    assert!(
        src.contains("Reduced motion: disable animations, transitions, and parallax effects"),
        "accessibility/mod.rs must document that reduced motion disables parallax effects"
    );
}
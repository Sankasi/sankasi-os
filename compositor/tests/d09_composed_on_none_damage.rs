//! D09: a forced-dirty frame where compose_cached returns Damage::None (static
//! desktop, perf window) must still be counted as composed so fps_log reflects
//! the real presentation rate. Before the fix, idle passes cleared dirty but
//! produced Damage::None and skipped self.composed += 1, giving ~11/60.

#[test]
fn d09_forced_dirty_with_no_pixel_change_counts_as_composed() {
    use sankasi_compositor::backend;
    use sankasi_compositor::state::{CompositorState, OutputConfig};

    // Headless backend only composes when SANKASI_HEADLESS_COMPOSE=1.
    std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");

    let out = OutputConfig {
        name: "HEADLESS-1".to_string(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    let mut handle = backend::init(&mut state).expect("backend init");

    // First frame always composes (frame_count == 0 bypasses dirty check).
    handle.present_frame(&mut state).unwrap();
    let (_, _, _, _, _) = handle.take_compose_stats();
    assert_eq!(handle.frame_count(), 1);

    // A plain dirty mark with no pixel change is NOT a composed frame since SC2 (backend compose: "a frame with no pixel
    // change should NOT be counted as composed unless it was forced"); it is recorded as skipped (BL741/BL749 counters).
    let skipped_before = handle.damage_stats().skipped;
    handle.mark_dirty();
    handle.present_frame(&mut state).unwrap();
    let (plain, _, _, _, _) = handle.take_compose_stats();
    assert_eq!(plain, 0, "SC2: a dirty pass with no pixel change is not composed");
    assert!(handle.damage_stats().skipped > skipped_before, "SC2: it is counted as skipped");

    // Forced (the perf window, a scene change: `mark_dirty_whole`) without any pixel change — the D09 case.
    handle.mark_dirty_whole();
    handle.present_frame(&mut state).unwrap();
    let (composed, _, _, _, _) = handle.take_compose_stats();

    // D09 fix: composed must be >= 1 even though no pixels changed.
    assert!(
        composed >= 1,
        "D09: forced-dirty frame with Damage::None must count as composed, got {composed}"
    );
}

/// CG2PCCheck: validates that tools/pc_checks/CG2.sh ships and is executable,
/// and contains the Ask Sankasi drivability section that types "open launcher"
/// into the Home composer rather than a direct sankasi-open call.
#[test]
fn cg2_pc_script_validates_gpu_composition() {
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tools/pc_checks/CG2.sh");
    assert!(script.exists(), "tools/pc_checks/CG2.sh must exist");
    let meta = std::fs::metadata(&script).expect("cannot stat CG2.sh");
    // The script must be executable (owner-execute bit set).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert!(
            meta.permissions().mode() & 0o111 != 0,
            "tools/pc_checks/CG2.sh must be executable"
        );
    }
    // The script must contain the Ask Sankasi drivability section that types
    // "open launcher" into the Home composer rather than a direct sankasi-open call.
    let content = std::fs::read_to_string(&script).expect("cannot read CG2.sh");
    assert!(
        content.contains("Ask Sankasi") || content.contains("ask_sankasi"),
        "CG2.sh must drive behaviour through the Ask Sankasi prompt"
    );
    assert!(
        content.contains("open launcher"),
        "CG2.sh must type 'open launcher' into the Ask Sankasi prompt"
    );
    assert!(
        content.contains("org.sankasi.launcher"),
        "CG2.sh must reference the launcher app_id"
    );
}

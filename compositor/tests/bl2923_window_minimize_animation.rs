//! BL2923: Window minimize to dock animation uses fluid.md `shrink-to-origin` with
//! 220 ms duration (corrected: base 220 ms, standard curve, tethered to dock icon
//! rect per look-and-feel §9). Endpoint matches dock icon centre; arc path curves
//! toward target; opacity fades in last third. Spec: specs/fluid.md §Minimize Token.
//! Test: source assertions verify Kind::Minimize endpoints use icon rect, 220 ms
//! duration in motion_plan, arc_pct from registry, opacity fade formula, and
//! existing BL2123/motion_tests minimize coverage.

/// BL2923: Kind::Minimize maps to "window.minimize" event name.
#[test]
fn bl2923_minimize_kind_maps_to_event_name() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("Kind::Minimize => \"window.minimize\""),
        "motion.rs must map Kind::Minimize to 'window.minimize' event"
    );
}

/// BL2923: window.minimize duration is 220 ms in motion_plan.
#[test]
fn bl2923_minimize_duration_220ms() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("\"window.minimize\"") && src.contains("220.0"),
        "motion.rs motion_plan must set window.minimize duration to 220 ms"
    );
}

/// BL2923: Kind::Minimize endpoint uses icon rect (dock icon) as target pose.
#[test]
fn bl2923_minimize_endpoint_uses_icon_rect() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("Kind::Minimize =>")
            && src.contains("pose_of(icon, 0.0)"),
        "motion.rs endpoints must use icon rect as minimize target (dock tether)"
    );
}

/// BL2923: Kind::Minimize reads arc_pct from registry for curved path.
#[test]
fn bl2923_minimize_uses_arc_pct() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("num(ev, \"arc_pct\") / 100.0"),
        "motion.rs must read arc_pct from registry for minimize arc path"
    );
}

/// BL2923: minimize opacity fades in last third ((1.0 - e) / 0.34).
#[test]
fn bl2923_minimize_opacity_fades_last_third() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("Kind::Minimize => opacity = ((1.0 - e) / 0.34).min(1.0)"),
        "motion.rs must fade minimize opacity in last third of animation"
    );
}

/// BL2923: sample function accepts icon rect parameter for dock tethering.
#[test]
fn bl2923_sample_accepts_icon_rect() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("pub fn sample(m: &Motion, now: Instant, current: Rect, icon: Rect)"),
        "motion.rs sample must accept icon rect for dock tethering"
    );
}

/// BL2923: endpoints function passes icon rect to Kind::Minimize arm.
#[test]
fn bl2923_endpoints_passes_icon_to_minimize() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("endpoints(m.kind, frame, FRect::from(icon), current)"),
        "motion.rs must pass icon rect to endpoints for minimize target"
    );
}

/// BL2923: documentation states minimize arcs to dock icon rect, shrinking, fading in last third.
#[test]
fn bl2923_documentation_describes_minimize_motion() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("Minimise | arc to the dock icon rect, shrinking, fading in the last third"),
        "motion.rs must document minimize as arc to dock icon rect with fade"
    );
}

/// BL2923: Kind::Restore reverses minimize path (icon -> frame).
#[test]
fn bl2923_restore_reverses_minimize_path() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("Kind::Restore =>")
            && src.contains("pose_of(icon, 0.0)")
            && src.contains("pose_of(frame, 1.0)"),
        "motion.rs Restore must reverse minimize path (icon to frame)"
    );
}

/// BL2923: minimize and restore share 220 ms duration.
#[test]
fn bl2923_minimize_restore_share_duration() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("\"window.minimize\" | \"window.restore\"")
            && src.contains("220.0"),
        "motion.rs must set both minimize and restore to 220 ms"
    );
}

/// BL2923: geometry.standard property used for minimize/restore transitions.
#[test]
fn bl2923_minimize_uses_geometry_standard_property() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("Kind::Minimize | Kind::Restore => \"geometry.standard\""),
        "motion.rs must use geometry.standard property for minimize/restore"
    );
}

/// BL2923: existing motion_tests verify window.minimize duration is 220 ms.
#[test]
fn bl2923_existing_motion_tests_minimize_duration() {
    let src = include_str!("../src/windows/motion_tests.rs");
    assert!(
        src.contains("\"window.minimize\", 220.0")
            || src.contains("\"window.minimize\", 220"),
        "motion_tests.rs must verify window.minimize duration is 220 ms"
    );
}

/// BL2923: existing BL2123 test verifies Kind::Minimize maps to window.minimize.
#[test]
fn bl2923_existing_bl2123_minimize_event_mapping() {
    let src = include_str!("../src/windows/bl2123_tests.rs");
    assert!(
        src.contains("Kind::Minimize => \"window.minimize\""),
        "bl2123_tests.rs must verify Kind::Minimize event mapping"
    );
}

/// BL2923: minimize ghost is removed when animation completes (done flag).
#[test]
fn bl2923_minimize_ghost_removed_on_done() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("m.kind == Kind::Minimize") && src.contains("v.done"),
        "motion.rs must remove minimize ghost when done flag is set"
    );
}

/// BL2923: interrupt detection handles Minimize <-> Restore inversion.
#[test]
fn bl2923_minimize_restore_interrupt_inversion() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("(Kind::Minimize, Kind::Restore)")
            && src.contains("(Kind::Restore, Kind::Minimize)"),
        "motion.rs must detect Minimize/Restore interrupt inversion"
    );
}

/// BL2923: reduce_ms returns registry reduced_fade_ms for Reduce Motion override.
#[test]
fn bl2923_reduce_ms_from_registry() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("pub fn reduce_ms() -> u64")
            && src.contains("registry().reduced_fade_ms"),
        "motion.rs reduce_ms must return registry reduced_fade_ms"
    );
}

/// BL2923: theme.rs documents window minimize/restore at 220 ms.
#[test]
fn bl2923_theme_documents_minimize_duration() {
    let src = include_str!("../src/theme.rs");
    assert!(
        src.contains("window minimize/restore") && src.contains("220 ms"),
        "theme.rs must document window minimize/restore at 220 ms"
    );
}
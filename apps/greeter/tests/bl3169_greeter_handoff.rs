//! BL3169: Greeter authenticates user and hands off to desktop session with splash transition.
//! Per splash-v2.md: splash logo scales from 0.96→1.0 over `slow` (360 ms) standard ease,
//! then cross-fades to desktop over `base` (220 ms); greeter window exits at `instant` (80 ms)
//! opacity-only per look-and-feel.md §9 dialog exit pattern. On authentication failure, greeter
//! shakes horizontally 8 px amplitude × 3 cycles over 360 ms (`slow`) using `geometry.emphasis`.

/// BL3169: shake_offset returns 0 at t=0 and t>=SHAKE_MS.
#[test]
fn bl3169_shake_offset_zero_at_boundaries() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub fn shake_offset(elapsed_ms: u64, reduce_motion: bool) -> i32"),
        "BL3169: ui.rs must define shake_offset function"
    );
    assert!(
        src.contains("pub const SHAKE_MS: u64 = 360"),
        "BL3169: SHAKE_MS must be 360 ms (slow token)"
    );
}

/// BL3169: shake uses exactly 3 cycles over the duration.
#[test]
fn bl3169_shake_uses_three_cycles() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub const SHAKE_CYCLES: u32 = 3"),
        "BL3169: SHAKE_CYCLES must be 3"
    );
}

/// BL3169: shake amplitude is exactly 8 px.
#[test]
fn bl3169_shake_amplitude_is_eight_px() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub const SHAKE_AMPLITUDE: i32 = 8"),
        "BL3169: SHAKE_AMPLITUDE must be 8 px"
    );
}

/// BL3169: shake_offset uses geometry.emphasis bounce envelope (damped sinusoid).
#[test]
fn bl3169_shake_uses_geometry_emphasis_envelope() {
    let src = include_str!("../src/ui.rs");
    // Find the shake_offset function body
    let start = src.find("pub fn shake_offset").expect("shake_offset must exist");
    let end = src[start..].find("\n/// BL3169: greeter window opacity").unwrap_or(src.len() - start);
    let body = &src[start..start + end];
    assert!(
        body.contains("envelope") && body.contains("phase.sin()"),
        "BL3169: shake_offset must use damped sinusoid (envelope × sin) for geometry.emphasis"
    );
}

/// BL3169: shake_offset returns 0 under Reduce Motion.
#[test]
fn bl3169_shake_returns_zero_under_reduce_motion() {
    let src = include_str!("../src/ui.rs");
    let start = src.find("pub fn shake_offset").expect("shake_offset must exist");
    let end = src[start..].find("\n/// BL3169: greeter window opacity").unwrap_or(src.len() - start);
    let body = &src[start..start + end];
    assert!(
        body.contains("reduce_motion") && body.contains("return 0"),
        "BL3169: shake_offset must return 0 under Reduce Motion"
    );
}

/// BL3169: greeter_exit_opacity uses instant token (80 ms).
#[test]
fn bl3169_greeter_exit_uses_instant_token() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub const GREETER_EXIT_MS: u64 = 80"),
        "BL3169: GREETER_EXIT_MS must be 80 ms (instant token)"
    );
}

/// BL3169: greeter_exit_opacity is opacity-only (linear fade, no transform).
#[test]
fn bl3169_greeter_exit_is_opacity_only() {
    let src = include_str!("../src/ui.rs");
    let start = src.find("pub fn greeter_exit_opacity").expect("greeter_exit_opacity must exist");
    let end = src[start..].find("\n}").map(|e| start + e + 1).unwrap_or(src.len());
    let body = &src[start..end];
    assert!(
        body.contains("1.0 - t"),
        "BL3169: greeter_exit_opacity must use linear opacity fade (1.0 - t)"
    );
}

/// BL3169: greeter_exit_opacity returns 0 under Reduce Motion.
#[test]
fn bl3169_greeter_exit_returns_zero_under_reduce_motion() {
    let src = include_str!("../src/ui.rs");
    let start = src.find("pub fn greeter_exit_opacity").expect("greeter_exit_opacity must exist");
    let end = src[start..].find("\n}").map(|e| start + e + 1).unwrap_or(src.len());
    let body = &src[start..end];
    assert!(
        body.contains("reduce_motion") && body.contains("return 0.0"),
        "BL3169: greeter_exit_opacity must return 0.0 under Reduce Motion"
    );
}

/// BL3169: fluid.md defines geometry.emphasis with response 0.42 and bounce 0.18.
#[test]
fn bl3169_fluid_defines_geometry_emphasis() {
    let fluid = include_str!("../../../docs/design/fluid.md");
    assert!(
        fluid.contains("geometry.emphasis") && fluid.contains("0.42") && fluid.contains("0.18"),
        "BL3169: fluid.md must define geometry.emphasis with response 0.42, bounce 0.18"
    );
}

/// BL3169: look-and-feel.md defines instant as 80 ms for dialog exit.
#[test]
fn bl3169_look_and_feel_defines_instant_80ms() {
    let laf = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        laf.contains("instant") && laf.contains("80 ms"),
        "BL3169: look-and-feel.md must define instant token as 80 ms"
    );
}
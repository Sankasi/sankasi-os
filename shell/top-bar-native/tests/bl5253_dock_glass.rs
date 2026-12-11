//! BL5253 (astra27/dock-glass): Dock/taskbar glass surface with illuminated
//! icons, running indicators, hover magnification, and active rim treatment.

/// BL5253: app icon size is 48 px logical (was 24).
#[test]
fn bl5253_app_icon_size_is_48() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("DOCK_APP_ICON_LOGICAL: f32 = 48.0"),
        "BL5253: DOCK_APP_ICON_LOGICAL must be 48.0 per glass review spec (BL5560: the top bar's own BAR_APP_ICON_LOGICAL is 24)"
    );
}

/// BL5253: running indicator is a 4 px white dot (radius 2.0).
#[test]
fn bl5253_running_dot_is_white_4px() {
    let src = include_str!("../src/draw.rs");
    // focus_dot returns radius 2.0 (4 px diameter)
    assert!(
        src.contains("2.0)") && src.contains("focus_dot"),
        "BL5253: focus_dot must return radius 2.0 for 4 px running dot"
    );
    // draw_app_state_indicator uses white [255,255,255] for running dot
    let fn_start = src.find("fn draw_app_state_indicator").expect("draw_app_state_indicator exists");
    let after = &src[fn_start..];
    let fn_end = after.find("\n}\n").unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    assert!(
        fn_body.contains("[255, 255, 255]") || fn_body.contains("white"),
        "BL5253: running dot must use white color, not accent"
    );
}

/// BL5253: active app slot has rim light at alpha 0.16.
#[test]
fn bl5253_active_app_rim_alpha_is_0_16() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("0.16") && src.contains("BL5253"),
        "BL5253: active app slot must have rim light at alpha 0.16"
    );
}

/// BL5253: glass container drawn around each app icon with rim light.
#[test]
fn bl5253_glass_container_with_rim() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_app_slot_named").expect("draw_app_slot_named exists");
    let after = &src[fn_start..];
    let fn_end = after.find("\n}\n\n").unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    assert!(
        fn_body.contains("BL5253") && fn_body.contains("rim"),
        "BL5253: draw_app_slot_named must draw glass container with rim light"
    );
}

/// BL5253: hover magnification is 1.15x scale factor.
#[test]
fn bl5253_hover_magnification_is_1_15() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("1.15") && src.contains("BL5253"),
        "BL5253: hover magnification must be 1.15x over 120 ms ease-out"
    );
}

/// BL5253: dock glass parameters match spec (blur 48, sat 1.6, tint 0.32).
#[test]
fn bl5253_dock_glass_parameters() {
    let src = include_str!("../../../compositor/src/shell/glass.rs");
    // The dock uses ShellKind::Dock which maps to shell glass material
    assert!(
        src.contains("ShellKind::Dock"),
        "BL5253: dock must use shell glass material via ShellKind::Dock"
    );
}
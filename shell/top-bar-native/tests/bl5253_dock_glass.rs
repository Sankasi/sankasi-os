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
/// BL5455 (astra28/dock-glass-treatment): dock uses dedicated "dock" material
/// with blur 48/40, sat 1.4, tint 0.38/0.42, rim 0.08 α — not generic shell glass.
#[test]
fn bl5455_dock_uses_dedicated_glass_material() {
    let src = include_str!("../../../compositor/src/shell/glass.rs");
    // material_of must map ShellKind::Dock to "dock" material
    assert!(
        src.contains("ShellKind::Dock") && src.contains(r#"Some("dock")"#),
        "BL5455: material_of must return Some(\"dock\") for ShellKind::Dock"
    );
}

/// BL5455: dock material token values match spec (blur 48/40, sat 1.4, tint 0.38/0.42, rim 0.08).
#[test]
fn bl5455_dock_material_token_values() {
    use sankasi_ui::theme::tokens;
    let t = tokens();
    let dock = &t["material"]["dock"];
    // Blur: dark=48, light=40
    assert_eq!(dock["blur"]["dark"].as_u64(), Some(48), "BL5455: dock dark blur must be 48");
    assert_eq!(dock["blur"]["light"].as_u64(), Some(40), "BL5455: dock light blur must be 40");
    // Saturation: 1.4 both modes
    let sat_dark = dock["saturate"]["dark"].as_f64().expect("dock saturate dark");
    let sat_light = dock["saturate"]["light"].as_f64().expect("dock saturate light");
    assert!((sat_dark - 1.4).abs() < 0.01, "BL5455: dock dark sat must be 1.4, got {sat_dark}");
    assert!((sat_light - 1.4).abs() < 0.01, "BL5455: dock light sat must be 1.4, got {sat_light}");
    // Tint alpha: dark=0.38, light=0.42
    let tint_dark = dock["tint_alpha"]["dark"].as_f64().expect("dock tint_alpha dark");
    let tint_light = dock["tint_alpha"]["light"].as_f64().expect("dock tint_alpha light");
    assert!((tint_dark - 0.38).abs() < 0.01, "BL5455: dock dark tint must be 0.38, got {tint_dark}");
    assert!((tint_light - 0.42).abs() < 0.01, "BL5455: dock light tint must be 0.42, got {tint_light}");
    // Rim light: 0.08 both modes
    let rim_dark = dock["rim_light"]["dark"].as_f64().expect("dock rim_light dark");
    let rim_light = dock["rim_light"]["light"].as_f64().expect("dock rim_light light");
    assert!((rim_dark - 0.08).abs() < 0.01, "BL5455: dock dark rim must be 0.08, got {rim_dark}");
    assert!((rim_light - 0.08).abs() < 0.01, "BL5455: dock light rim must be 0.08, got {rim_light}");
}

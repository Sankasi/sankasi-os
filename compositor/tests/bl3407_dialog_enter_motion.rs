//! BL3407: All modal dialogs enter with identical motion: scale 0.96→1.0 over 360 ms (slow
//! token) with standard cubic-bezier(0.2, 0.8, 0.2, 1) per look-and-feel.md §9; no app uses
//! spring or overshoot.

/// BL3407: dialog.enter from_scale is 0.96 in motion.json.
#[test]
fn bl3407_dialog_enter_from_scale_is_096() {
    let data = include_str!("../../crates/motion/data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let enter = &v["events"]["dialog.enter"];
    assert_eq!(
        enter["from_scale"].as_f64(),
        Some(0.96),
        "BL3407: dialog.enter from_scale must be 0.96"
    );
}

/// BL3407: dialog.enter duration is 360 ms (slow token per look-and-feel.md §9).
#[test]
fn bl3407_dialog_enter_duration_is_360ms() {
    let data = include_str!("../../crates/motion/data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let enter = &v["events"]["dialog.enter"];
    assert_eq!(
        enter["ms"].as_u64(),
        Some(360),
        "BL3407: dialog.enter ms must be 360 (slow token)"
    );
}

/// BL3407: dialog.enter uses the standard curve.
#[test]
fn bl3407_dialog_enter_uses_standard_curve() {
    let data = include_str!("../../crates/motion/data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let enter = &v["events"]["dialog.enter"];
    assert_eq!(
        enter["curve"].as_str(),
        Some("standard"),
        "BL3407: dialog.enter must use standard curve"
    );
}

/// BL3407: standard curve is cubic-bezier(0.2, 0.8, 0.2, 1).
#[test]
fn bl3407_standard_curve_bezier_parameters() {
    let data = include_str!("../../crates/motion/data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let bezier = v["curves"]["standard"]["bezier"].as_array().expect("standard curve must have bezier array");
    assert_eq!(bezier.len(), 4, "BL3407: bezier must have 4 control points");
    let vals: Vec<f64> = bezier.iter().map(|b| b.as_f64().unwrap()).collect();
    assert!(
        (vals[0] - 0.2).abs() < 0.02 &&
        (vals[1] - 0.8).abs() < 0.02 &&
        (vals[2] - 0.2).abs() < 0.02 &&
        (vals[3] - 1.0).abs() < 0.02,
        "BL3407: standard curve must be cubic-bezier(0.2, 0.8, 0.2, 1) within 0.02 tolerance, got {:?}",
        vals
    );
}

/// BL3407: dialog.enter has overshoot set to false (no spring).
#[test]
fn bl3407_dialog_enter_no_overshoot() {
    let data = include_str!("../../crates/motion/data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let enter = &v["events"]["dialog.enter"];
    assert_eq!(
        enter["overshoot"].as_bool(),
        Some(false),
        "BL3407: dialog.enter must not use overshoot/spring"
    );
}

/// BL3407: system_dialog.rs fallback from_scale matches motion.json (0.96).
#[test]
fn bl3407_system_dialog_fallback_matches_registry() {
    let src = include_str!("../src/shell/system_dialog.rs");
    assert!(
        src.contains("unwrap_or(0.96)"),
        "BL3407: system_dialog.rs from_scale fallback must be 0.96 to match motion.json"
    );
}

/// BL3407: dialog.exit also has no overshoot.
#[test]
fn bl3407_dialog_exit_no_overshoot() {
    let data = include_str!("../../crates/motion/data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let exit = &v["events"]["dialog.exit"];
    assert_eq!(
        exit["overshoot"].as_bool(),
        Some(false),
        "BL3407: dialog.exit must not use overshoot/spring"
    );
}

/// BL3407: standard curve CSS representation matches expected value.
#[test]
fn bl3407_standard_curve_css_matches() {
    let data = include_str!("../../crates/motion/data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let css = v["curves"]["standard"]["css"].as_str().unwrap_or("");
    assert!(
        css.contains("cubic-bezier(0.2,0.8,0.2,1)"),
        "BL3407: standard curve CSS must be cubic-bezier(0.2,0.8,0.2,1), got '{}'",
        css
    );
}

/// BL3407: dialog.enter owner is trusted os shell (consistent across all dialogs).
#[test]
fn bl3407_dialog_enter_owner_is_trusted_shell() {
    let data = include_str!("../../crates/motion/data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let enter = &v["events"]["dialog.enter"];
    assert_eq!(
        enter["owner"].as_str(),
        Some("trusted os shell"),
        "BL3407: dialog.enter owner must be 'trusted os shell' for consistency"
    );
}

/// BL3407: motion.json documents BL3407 context via existing slow token reference.
#[test]
fn bl3407_slow_token_reference_exists() {
    let data = include_str!("../../crates/motion/data/motion.json");
    // The slow token (360 ms) is referenced in the tokens section for dialog enter.
    assert!(
        data.contains("\"slow\"") && data.contains("360"),
        "BL3407: motion.json must define slow token at 360 ms"
    );
}
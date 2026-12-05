//! BL1637: the inspector shows materials and Reduce-motion substitutions (docs/design/fluid.md section 18 bullets 2 and 6).
//! Headless, through the real inspect report (`inspect::report`, the function behind the inspect socket and ai-control).
use sankasi_compositor::inspect::{self, Bounds, Surfaces};
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use serde_json::Value;

fn state(reduce_motion: bool, reduce_transparency: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL1637-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });
    s.display_modes.reduced_motion = reduce_motion;
    s.display_modes.reduced_transparency = reduce_transparency;
    for i in 0..2u64 {
        windows::add_window(&mut s, WindowId(i + 1), format!("W{i}"), Rect { x: 100 + 200 * i as i32, y: 100, width: 400, height: 300 }, "org.sankasi.test".into());
    }
    s
}

fn report(s: &CompositorState) -> Value {
    let mut last = None;
    inspect::report(s, &Surfaces::default(), Bounds { max_depth: 4, max_breadth: 16 }, &mut last)
}

#[test]
fn bl1637_reduce_motion_labels_every_geometry_token_cross_fade_and_every_surface_row_names_its_material() {
    let r = report(&state(true, false));
    let tokens = r["fluid"]["motion_tokens"].as_array().expect("the report lists the motion tokens");
    let geometry: Vec<&Value> = tokens.iter().filter(|t| t["family"] == "geometry").collect();
    assert!(geometry.len() >= 4, "the geometry tokens are in the report: {geometry:?}");
    for t in &geometry {
        assert_eq!(t["resolved"], "cross-fade", "{} resolves to a cross-fade under Reduce motion", t["token"]);
        assert_eq!(t["substituted"], true, "{}", t["token"]);
        let e = &t["event"];
        assert_eq!(e["event"], "AccessibilitySubstituted", "{} carries its audit event", t["token"]);
        assert_eq!(e["token"], t["token"]);
        assert_eq!(e["setting"], "reduce_motion");
        assert_eq!(e["substitute"], "cross-fade", "{} is labelled cross-fade", t["token"]);
    }
    assert!(geometry.iter().any(|t| t["token"] == "geometry.overview"), "the workspace-switch token is among them");
    // every surface row carries its material token, a key of the theme's material tokens
    let materials = sankasi_ui_tokens_material_keys();
    let windows = r["windows"].as_array().unwrap();
    assert!(windows.len() >= 2);
    for w in windows {
        let m = &w["material"];
        let name = m["token"].as_str().unwrap_or_else(|| panic!("window row without a material token: {w}"));
        assert!(materials.contains(&name.to_string()), "{name} is a material token");
        assert!(m["cost_class"].is_string() && m["degraded"].is_boolean(), "cost class and degraded state: {m}");
    }
}

fn sankasi_ui_tokens_material_keys() -> Vec<String> {
    sankasi_ui::theme::tokens()["material"].as_object().unwrap().keys().cloned().collect()
}

#[test]
fn bl1637_without_reduce_motion_nothing_is_substituted_and_reduce_transparency_marks_materials_degraded() {
    let r = report(&state(false, false));
    for t in r["fluid"]["motion_tokens"].as_array().unwrap() {
        assert_eq!(t["substituted"], false, "{} is not substituted", t["token"]);
        assert!(t.get("event").is_none());
    }
    let spring = r["fluid"]["motion_tokens"].as_array().unwrap().iter().find(|t| t["token"] == "geometry.overview").unwrap();
    assert_eq!(spring["resolved"], "spring");
    let w = &r["windows"][0]["material"];
    assert_eq!(w["degraded"], false);
    assert_eq!(w["cost_class"], "backdrop-blur", "the regular material blurs what is under it");
    let d = report(&state(false, true));
    assert_eq!(d["windows"][0]["material"]["degraded"], true);
    assert_eq!(d["windows"][0]["material"]["degraded_to"], "opaque-fallback");
}

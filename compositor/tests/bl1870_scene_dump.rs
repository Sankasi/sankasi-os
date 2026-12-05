//! BL1870: the scene dump of a fixed two-window plus popover scene is exactly the golden JSON, and the same on every run.
use sankasi_compositor::scene_dump::{dump, fixture};

#[test]
fn bl1870_the_dump_of_the_fixed_scene_matches_the_golden_json_and_is_deterministic() {
    let golden: serde_json::Value = serde_json::from_str(include_str!("fixtures/scene_dump_golden.json")).unwrap();
    let a = dump(&fixture());
    let b = dump(&fixture());
    assert_eq!(a, b, "two runs differ");
    assert_eq!(serde_json::to_string(&a).unwrap(), serde_json::to_string(&b).unwrap());
    assert_eq!(a, golden);
    // the exact keys of every surface, and the exact values that the scene fixes
    let surfaces = a["surfaces"].as_array().unwrap();
    assert_eq!(surfaces.len(), 3);
    for s in surfaces {
        let mut keys: Vec<&str> = s.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["animating", "cost_class", "damage", "generation", "id", "kind", "material"]);
    }
    assert_eq!((surfaces[0]["kind"].as_str(), surfaces[0]["material"].as_str(), surfaces[0]["cost_class"].as_u64()), (Some("window"), Some("chrome"), Some(2)));
    assert_eq!(surfaces[1]["material"], "windowBackground");
    assert_eq!((surfaces[2]["kind"].as_str(), surfaces[2]["material"].as_str()), (Some("layer"), Some("popover")));
    assert_eq!(surfaces[2]["damage"], serde_json::json!({"x": 300, "y": 80, "width": 500, "height": 400}));
}

#[test]
fn bl1870_a_window_in_a_focus_fade_lists_the_property_it_animates() {
    use sankasi_compositor::state::WindowId;
    let mut s = fixture();
    let ws = s.windows.get_mut(&WindowId(1)).unwrap();
    ws.focus_ms = 100_000;
    ws.focus_t = Some(std::time::Instant::now());
    assert_eq!(dump(&s)["surfaces"][0]["animating"], serde_json::json!(["focus"]));
}

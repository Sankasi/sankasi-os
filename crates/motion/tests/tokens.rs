//! MO1-MO3, MO6: token conformance. The numbers below are typed from the owner motion document (13 Nov 2026, pages 3, 15-19);
//! the registry must agree with every one of them, and with design/tokens.json, so a drifted token fails here.

use sankasi_motion::{registry, Curve};

/// page 15, Motion tokens
// BL593 (look-and-feel §9): hover is 140 ms on the standard curve, so the micro token is 140 ms standard (was 90 ms
// ease-out in the document); the registry lists tokens shortest first, hence fast (120) before micro (140).
// BL3479 / BL3028 / BL3407: `instant` is 80 ms (look-and-feel §9) and pointer tracking is the 0 ms `tracking` token; `charging` (80 ms)
// and `slow` (360 ms) joined the table. The registry is checked by name, not by position.
const TOKENS: [(&str, f64); 11] = [
    ("instant", 80.0),
    ("charging", 80.0),
    ("fast", 120.0),
    ("micro", 140.0),
    ("normal", 180.0),
    ("window", 220.0),
    ("spatial", 260.0),
    ("slow", 360.0),
    ("workspace", 280.0),
    ("signature", 320.0),
    ("tracking", 0.0),
];

/// pages 17-19 (specification matrices) and pages 3-14 (atlas)
const EVENTS: [(&str, f64); 52] = [
    ("dock.hover", 140.0),
    ("dock.press", 120.0),
    ("dock.launch", 320.0),
    ("dock.ready", 220.0),
    ("dock.launch_failure", 160.0),
    ("dock.reorder", 150.0),
    ("dock.autohide", 175.0),
    ("dock.badge", 140.0),
    ("window.open", 220.0),
    ("window.close", 80.0),
    ("window.minimize", 220.0),
    ("window.restore", 220.0),
    ("window.maximize", 230.0),
    ("window.focus", 140.0),
    ("window.drag", 0.0),
    ("window.resize", 0.0),
    ("window.divider", 0.0),
    ("window.snap_preview", 140.0), // BL1367 (look-and-feel section 9: fast 140 ms); BL9042
    ("window.snap", 400.0), // BL5322 (defect/44-snap-preview-settled): the settle is 400 ms so captures show it; BL9042 made the data say so
    ("window.tab_group", 140.0),
    ("switcher.select", 120.0),
    ("workspace.switch", 220.0),
    ("workspace.create", 170.0),
    ("workspace.move_app", 250.0),
    ("overview.enter", 230.0),
    ("overview.exit", 220.0),
    ("monitor.handoff", 180.0),
    ("menu.context", 115.0),
    ("menu.dropdown", 130.0),
    ("tooltip", 90.0),
    ("sidebar.collapse", 200.0),
    ("search.open", 165.0),
    ("tabs.internal", 125.0),
    ("dialog.enter", 360.0),
    ("dialog.exit", 135.0),
    ("toast.enter", 180.0),
    ("feedback.result", 160.0),
    ("file.select", 115.0),
    ("file.drag_start", 120.0),
    ("file.drop", 190.0),
    ("file.complete", 180.0),
    ("file.trash", 180.0),
    ("file.rename", 110.0),
    ("file.new_folder", 170.0),
    ("file.device", 170.0),
    ("ask.open", 240.0),
    ("ask.attach", 160.0),
    ("ask.proposal", 180.0),
    ("session.login", 220.0),
    ("session.lock", 120.0),
    ("quick_settings", 180.0),
    ("screen_capture", 130.0),
];

#[test]
fn tokens_are_the_documents_tokens_by_name() {
    let r = registry();
    assert_eq!(r.tokens.len(), TOKENS.len(), "exactly the eleven tokens");
    for (name, ms) in TOKENS {
        let t = r.token(name).unwrap_or_else(|| panic!("token {name} missing"));
        assert_eq!(t.ms, ms, "token {name}");
    }
}

#[test]
fn token_curve_classes_follow_the_document() {
    let r = registry();
    let cls = |n: &str| r.token(n).unwrap().class.clone();
    assert_eq!(cls("instant"), "standard", "BL3479: instant is the 80 ms standard-curve token");
    assert_eq!(cls("tracking"), "none");
    assert_eq!(cls("micro"), "standard");
    assert_eq!(cls("fast"), "standard");
    assert_eq!(cls("normal"), "standard");
    assert_eq!(cls("window"), "emphasized");
    assert_eq!(cls("spatial"), "emphasized");
    assert_eq!(cls("workspace"), "emphasized");
    assert_eq!(cls("signature"), "spring");
    assert_eq!(r.token("tracking").unwrap().curve, Curve::Linear);
}

#[test]
fn there_are_four_curves_and_the_documents_beziers() {
    let r = registry();
    // MO2 specifies four physics vocabulary curves; utility curves (linear, ease-out, crisp) may also
    // exist for token classes but are not part of the physics vocabulary. Verify the four specified
    // curves exist with correct values.
    assert!(
        r.curves.len() >= 4,
        "expected at least 4 curves, got {}",
        r.curves.len()
    );
    assert_eq!(r.curves["standard"], Curve::Bezier([0.2, 0.8, 0.2, 1.0]));
    assert_eq!(r.curves["gentle"], Curve::Bezier([0.25, 0.46, 0.45, 0.94]));
    assert_eq!(r.curves["crisp_exit"], Curve::Bezier([0.4, 0.0, 1.0, 1.0]));
    assert!(matches!(r.curves["soft_spring"], Curve::SoftSpring { .. }));
}

#[test]
fn only_the_soft_spring_overshoots_and_by_at_most_five_percent() {
    let r = registry();
    for (name, c) in &r.curves {
        if name == "soft_spring" {
            let over = c.peak() - 1.0;
            assert!(over > 0.01 && over <= 0.05, "soft spring overshoots {over}");
        } else {
            assert!(!c.overshoots(), "{name} must not overshoot");
        }
    }
    // curves start at 0 and end at exactly 1
    for c in r.curves.values() {
        assert_eq!(c.eval(0.0), 0.0);
        assert_eq!(c.eval(1.0), 1.0);
    }
}

/// look-and-feel section 9: "No overshoot." Every shell transition is critically damped or a bezier that ends at 1: no event of the
/// registry uses a curve that passes 1 (the dock's press and launch and the Files drop keep a spring's feel as the `settle` curve).
#[test]
fn no_event_overshoots() {
    for (name, e) in &registry().events {
        assert!(!e.curve.overshoots(), "{name}: peak {}", e.curve.peak());
        assert!(!matches!(e.curve, Curve::SoftSpring { .. }), "{name}: a spring that overshoots");
    }
    for n in ["dialog.enter", "dialog.exit"] {
        let e = registry().event(n).unwrap();
        assert!(!e.curve.overshoots(), "{n}: never overshoots");
        assert!(!e.flag("overshoot"));
    }
}

#[test]
fn every_event_of_the_matrices_has_the_documented_duration() {
    let r = registry();
    for (name, ms) in EVENTS {
        let e = r
            .event(name)
            .unwrap_or_else(|| panic!("event {name} is missing"));
        assert_eq!(e.ms, ms, "event {name}");
    }
    // Ask Sankasi apply is 150-250 ms
    let a = r.event("ask.apply").unwrap();
    assert_eq!((a.min_ms, a.max_ms), (Some(150.0), Some(250.0)));
}

#[test]
fn no_event_is_longer_than_the_longest_token_and_every_one_has_a_reduced_form() {
    for (name, e) in &registry().events {
        // 360 ms is look-and-feel's slow token (dialog enter, sheet slide); nothing is longer
        assert!(e.live || e.ms <= 360.0, "{name} is {} ms", e.ms);
        assert!(
            !e.owner.is_empty() && !e.fallback.is_empty(),
            "{name} needs an owner and a fallback"
        );
        if let sankasi_motion::Reduced::Fade(ms) = e.reduced {
            assert!((80.0..=120.0).contains(&ms), "{name}: reduced fade {ms}");
        }
    }
}

#[test]
fn frequent_feedback_stays_under_about_150_ms() {
    // p.9: pointer hover, keystrokes, inline edits
    for n in [
        "dock.hover",
        "file.select",
        "file.rename",
        "tooltip",
        "menu.context",
        "tabs.internal",
        "window.focus",
    ] {
        assert!(registry().event(n).unwrap().ms <= 150.0, "{n}");
    }
}

#[test]
fn event_numbers_match_the_documents_visible_effects() {
    let r = registry();
    let n = |e: &str, k: &str| r.event(e).unwrap().num(k).unwrap();
    assert_eq!(
        (
            n("dock.hover", "scale"),
            n("dock.hover", "dy_px"),
            n("dock.hover", "neighbor_scale")
        ),
        (1.08, -4.0, 1.025)
    );
    assert_eq!(
        (n("dock.press", "scale"), n("dock.press", "down_ms")),
        (0.95, 65.0)
    );
    assert_eq!(
        (n("dock.launch", "hop_px"), n("dock.launch", "icon_px")),
        (16.0, 36.0)
    );
    assert_eq!(
        (
            n("window.open", "from_scale"),
            n("window.open", "from_dy_px")
        ),
        (0.94, 12.0)
    );
    assert_eq!(n("window.close", "to_scale"), 0.985);
    assert_eq!(
        (
            n("menu.context", "from_scale"),
            n("menu.dropdown", "from_dy_px")
        ),
        (0.985, 5.0)
    );
    assert_eq!(
        (
            n("dialog.enter", "from_scale"),
            n("dialog.enter", "from_dy_px")
        ),
        (0.96, 8.0) // BL3407
    );
    assert_eq!(
        (
            n("dialog.enter", "dim_alpha_min"),
            n("dialog.enter", "dim_alpha_max")
        ),
        (0.24, 0.34)
    );
    assert_eq!(
        r.event("dialog.enter").unwrap().text("dim_rgb"),
        Some("#1F2933")
    );
    assert_eq!(n("toast.enter", "from_dy_px"), 8.0);
    assert_eq!(
        (
            n("dock.autohide", "reveal_px"),
            n("dock.reorder", "lift_px"),
            n("file.drag_start", "lift_px")
        ),
        (10.0, 6.0, 5.0)
    );
    assert_eq!(n("alert.nudge", "nudge_px"), 3.0);
    assert_eq!(r.travel_pct, 12.0);
}

#[test]
fn the_built_data_is_the_one_in_design_tokens_json() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/tokens.json");
    let tokens: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root).expect("design/tokens.json")).unwrap();
    let embedded: serde_json::Value = serde_json::from_str(sankasi_motion::DATA).unwrap();
    // tokens.json keeps events.dock for documentation but motion.json excludes it
    // (motion-check refuses nested event groups; see commit 2d2836938c).
    let mut sankasi = tokens["motion"]["sankasi"].clone();
    if let Some(events) = sankasi.get_mut("events").and_then(|e| e.as_object_mut()) {
        events.remove("dock");
    }
    assert_eq!(sankasi, embedded, "tokens.json motion.sankasi must equal crates/motion/data/motion.json (minus events.dock)");
    // the SDK's CSS names (p.22) exist and carry the same milliseconds
    let css = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runtime/web/tokens.css"),
    )
    .expect("tokens.css");
    for (name, ms) in TOKENS {
        let want = format!("--motion-{name}:{ms}ms");
        assert!(css.contains(&want), "tokens.css lacks {want}");
    }
    assert!(css.contains("--ease-standard:cubic-bezier(0.2,0.8,0.2,1)"));
    assert!(css.contains("--ease-exit:cubic-bezier(0.4,0,1,1)"));
    assert!(css.contains("prefers-reduced-motion"));
    // Reduce motion fades for the registry's css.reduced_fade_ms (0 since the look-and-feel decision of 26 Nov)
    let reduced: serde_json::Value = serde_json::from_str(sankasi_motion::DATA).unwrap();
    let want = format!("opacity {}ms linear", reduced["css"]["reduced_fade_ms"]);
    assert!(css.contains(&want), "tokens.css lacks {want}");
}

// ── FX24: Files motion tokens (p29) ────────────────────────────────────────
// Each files.* event must have ms within the owner-specified range and a
// reduced-motion fallback (reduced.ms <= 80 or reduced.mode == instant).

const FX24_FILES_EVENTS: [(&str, f64, f64); 9] = [
    ("files.open", 180.0, 220.0),
    ("files.menu", 120.0, 160.0),
    ("files.tab", 110.0, 150.0),
    ("files.inspector", 170.0, 220.0),
    ("files.preview", 150.0, 190.0),
    ("files.drag_hover", 80.0, 120.0),
    ("files.toast", 140.0, 180.0),
    ("files.conflict_dialog", 160.0, 220.0),
    ("files.split", 200.0, 260.0),
];

#[test]
fn fx24_files_tokens_exist_with_ms_in_spec_range() {
    let r = registry();
    for (name, lo, hi) in FX24_FILES_EVENTS {
        let e = r
            .event(name)
            .unwrap_or_else(|| panic!("FX24: event {name} missing from registry"));
        assert!(
            e.ms >= lo && e.ms <= hi,
            "FX24: {name} ms={} outside [{lo}, {hi}]",
            e.ms
        );
    }
}

#[test]
fn fx24_files_tokens_have_reduced_motion_fallback() {
    use sankasi_motion::Reduced;
    let r = registry();
    for (name, _, _) in FX24_FILES_EVENTS {
        let e = r.event(name).unwrap();
        match e.reduced {
            Reduced::Fade(ms) => assert!(
                ms <= 80.0,
                "FX24: {name} reduced fade {ms}ms exceeds 80ms ceiling"
            ),
            Reduced::Instant | Reduced::Static => {} // instant/static are acceptable (0 ms)
        }
    }
}

#[test]
fn fx24_files_tokens_owner_is_files() {
    let r = registry();
    for (name, _, _) in FX24_FILES_EVENTS {
        let e = r.event(name).unwrap();
        assert_eq!(
            e.owner, "files",
            "FX24: {name} owner should be 'files', got '{}'",
            e.owner
        );
    }
}

/// Look-and-feel section 9: no overshoot on shell transitions. The window open keeps a spring's feel (a fast start that settles softly)
/// as a critically damped spring: it never passes 1, is monotonic, and has landed (within half a percent) well before the end.
#[test]
fn window_open_is_critically_damped_with_no_overshoot() {
    let e = registry().event("window.open").unwrap();
    assert!(matches!(e.curve, Curve::CriticalSpring { .. }), "window.open uses the settle curve");
    assert!(!e.curve.overshoots(), "no overshoot: peak {}", e.curve.peak());
    let mut prev = 0.0;
    for i in 0..=200 {
        let v = e.curve.eval(i as f64 / 200.0);
        assert!(v >= prev - 1e-12 && v <= 1.0, "monotonic, never past 1: {v} after {prev}");
        prev = v;
    }
    // a spring's feel: well along by a third of the way, soft at the end
    assert!(e.curve.eval(0.33) > 0.6);
    assert!(e.curve.eval(0.9) > 0.98);
    assert_eq!(e.num("from_scale"), Some(0.94));
}

/// BL1620: under reduced motion every files.* event resolves to a 0-80 ms plan with no
/// spatial (translation/scale) motion; the normal plan stays inside the spec range.
#[test]
fn bl1620_files_reduced_motion_plan_is_0_to_80ms_and_never_spatial() {
    use sankasi_motion::Mode;
    let reduced = sankasi_motion::Settings::with_os_reduce(true);
    let normal = sankasi_motion::Settings::with_os_reduce(false);
    for (name, lo, hi) in FX24_FILES_EVENTS {
        let p = sankasi_motion::plan(name, &reduced);
        assert!(p.duration_ms >= 0.0 && p.duration_ms <= 80.0, "{name}: reduced {} ms", p.duration_ms);
        assert!(!matches!(p.mode, Mode::Full), "{name}: reduced motion must not translate or scale");
        let n = sankasi_motion::plan(name, &normal);
        assert!(n.duration_ms >= lo && n.duration_ms <= hi, "{name}: normal {} ms outside [{lo},{hi}]", n.duration_ms);
    }
}

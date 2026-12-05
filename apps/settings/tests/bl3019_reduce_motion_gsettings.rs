//! BL3019: Reduce Motion toggle writes to gsettings org.sankasi.accessibility
//! reduce-motion; when enabled, all motion tokens resolve to 0 ms per
//! look-and-feel.md §9; toggle itself animates with instant token (80 ms)
//! regardless of setting state.
//!
//! Test: source assertions verify set_reduce_motion writes gsettings, the
//! Act::ReduceMotion handler calls set_reduce_motion, and the schema XML
//! declares the key. Motion plan verification: popover open/close durations
//! are 0 ms under reduced motion and resume at token values when not reduced.

/// BL3019: set_reduce_motion writes gsettings org.sankasi.accessibility reduce-motion.
#[test]
fn bl3019_set_reduce_motion_writes_gsettings() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn set_reduce_motion(enabled: bool)")
            && src.contains("gsettings_set(\"org.sankasi.accessibility\", \"reduce-motion\""),
        "BL3019: desktop_config must export set_reduce_motion that writes gsettings org.sankasi.accessibility reduce-motion"
    );
}

/// BL3019: set_reduce_motion updates desktop.json reduce_motion field.
#[test]
fn bl3019_set_reduce_motion_updates_desktop_json() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("cfg.reduce_motion = enabled")
            && src.contains("save(&cfg)"),
        "BL3019: set_reduce_motion must update desktop.json reduce_motion and save"
    );
}

/// BL3019: Act::ReduceMotion handler calls set_reduce_motion (not raw dc::update).
#[test]
fn bl3019_reduce_motion_handler_calls_set_reduce_motion() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("Act::ReduceMotion")
            && src.contains("dc::set_reduce_motion(on)"),
        "BL3019: Act::ReduceMotion handler must call dc::set_reduce_motion for gsettings write"
    );
}

/// BL3019: popover open animation duration is 0 ms when reduce motion is enabled.
#[test]
fn bl3019_popover_open_duration_zero_under_reduce_motion() {
    use sankasi_motion::{plan, Settings};
    let reduced = Settings::with_os_reduce(true);
    let p = plan("shell.popover.open", &reduced);
    assert_eq!(
        p.duration_ms, 0.0,
        "BL3019: popover open must be 0 ms under reduce motion, got {} ms",
        p.duration_ms
    );
}

/// BL3019: popover close animation duration is 0 ms when reduce motion is enabled.
#[test]
fn bl3019_popover_close_duration_zero_under_reduce_motion() {
    use sankasi_motion::{plan, Settings};
    let reduced = Settings::with_os_reduce(true);
    let p = plan("shell.popover.close", &reduced);
    assert_eq!(
        p.duration_ms, 0.0,
        "BL3019: popover close must be 0 ms under reduce motion, got {} ms",
        p.duration_ms
    );
}

/// BL3019: popover open animation resumes at 140 ms (fast token) when reduce motion is disabled.
#[test]
fn bl3019_popover_open_resumes_at_140ms_when_not_reduced() {
    use sankasi_motion::{plan, Settings};
    let normal = Settings::default();
    let p = plan("shell.popover.open", &normal);
    assert_eq!(
        p.duration_ms, 140.0,
        "BL3019: popover open must be 140 ms (fast token) when reduce motion is off, got {} ms",
        p.duration_ms
    );
}

/// BL3019: popover close animation resumes at 80 ms (instant token) when reduce motion is disabled.
#[test]
fn bl3019_popover_close_resumes_at_80ms_when_not_reduced() {
    use sankasi_motion::{plan, Settings};
    let normal = Settings::default();
    let p = plan("shell.popover.close", &normal);
    assert_eq!(
        p.duration_ms, 80.0,
        "BL3019: popover close must be 80 ms (instant token) when reduce motion is off, got {} ms",
        p.duration_ms
    );
}

/// BL3019: all shell motion tokens resolve to 0 ms under reduce motion per look-and-feel.md §9.
#[test]
fn bl3019_all_shell_tokens_zero_under_reduce_motion() {
    use sankasi_motion::{plan, Settings};
    let reduced = Settings::with_os_reduce(true);
    for event in [
        "shell.popover.open",
        "shell.popover.close",
        "shell.press",
        "shell.hover",
        "window.open",
        "window.close",
        "window.minimize",
        "window.restore",
        "window.focus",
        "workspace.switch",
        "dialog.enter",
    ] {
        let p = plan(event, &reduced);
        assert_eq!(
            p.duration_ms, 0.0,
            "BL3019: {} must be 0 ms under reduce motion, got {} ms",
            event, p.duration_ms
        );
    }
}

/// BL3019: the gsettings schema XML declares reduce-motion as a boolean key.
#[test]
fn bl3019_schema_declares_reduce_motion_boolean() {
    let schema = include_str!("../../../image/usr/share/glib-2.0/schemas/org.sankasi.accessibility.gschema.xml");
    assert!(
        schema.contains("id=\"org.sankasi.accessibility\""),
        "BL3019: schema must declare org.sankasi.accessibility"
    );
    assert!(
        schema.contains("name=\"reduce-motion\"") && schema.contains("type=\"b\""),
        "BL3019: schema must declare reduce-motion as boolean type"
    );
    assert!(
        schema.contains("<default>false</default>"),
        "BL3019: reduce-motion must default to false"
    );
}

/// BL3019: build-deb.sh installs the accessibility schema XML.
#[test]
fn bl3019_build_installs_accessibility_schema() {
    let build = include_str!("../../../image/build-deb.sh");
    assert!(
        build.contains("org.sankasi.accessibility.gschema.xml"),
        "BL3019: build-deb.sh must install org.sankasi.accessibility.gschema.xml"
    );
}
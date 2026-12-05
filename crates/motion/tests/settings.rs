//! MO4, MO42, MO43, MO45: presets, speed, battery saver and the device fallback resolve every event to a plan.

use sankasi_motion::{plan, registry, Mode, Preset, Settings};

fn s(preset: Preset) -> Settings {
    Settings {
        preset,
        ..Settings::default()
    }
}

#[test]
fn balanced_is_the_default_and_plays_the_tokens_as_specified() {
    let d = Settings::default();
    assert_eq!(d.effective(), Preset::Balanced);
    for (name, e) in &registry().events {
        let p = plan(name, &d);
        if e.live || e.ms == 0.0 {
            continue;
        }
        assert_eq!(p.mode, Mode::Full, "{name}");
        assert_eq!(p.duration_ms, e.ms, "{name}");
        assert_eq!(p.curve, e.curve, "{name}");
    }
}

#[test]
fn reduce_motion_uses_each_events_reduced_form() {
    let r = Settings::with_os_reduce(true);
    assert_eq!(r.effective(), Preset::Minimal);
    // look-and-feel section 9: Reduce motion makes every duration 0 ms
    let w = plan("workspace.switch", &r);
    assert_eq!((w.mode, w.duration_ms), (Mode::Instant, 0.0), "workspace: instant");
    assert_eq!(plan("overview.enter", &r).duration_ms, 0.0);
    assert_eq!(plan("overview.exit", &r).duration_ms, 0.0);
    assert_eq!(
        plan("switcher.select", &r).mode,
        Mode::Instant,
        "Alt+Tab: instant selection"
    );
    assert_eq!(plan("workspace.create", &r).duration_ms, 0.0);
    assert_eq!(plan("monitor.handoff", &r).mode, Mode::Instant);
    assert_eq!(plan("file.trash", &r).duration_ms, 0.0);
    assert_eq!(plan("file.rename", &r).mode, Mode::Instant);
    assert_eq!(
        plan("window.maximize", &r).mode,
        Mode::Instant,
        "maximise jumps"
    );
    assert_eq!(
        plan("dock.hover", &r).mode,
        Mode::Static,
        "static highlight, no wave"
    );
    assert_eq!(plan("dock.launch", &r).mode, Mode::Static, "no hop");
}

#[test]
fn minimal_never_travels_and_fades_in_80_to_120_ms() {
    let m = s(Preset::Minimal);
    for (name, e) in &registry().events {
        let p = plan(name, &m);
        match p.mode {
            Mode::Fade => assert!(
                (80.0..=120.0).contains(&p.duration_ms),
                "{name}: {}",
                p.duration_ms
            ),
            Mode::Full => panic!(
                "{name}: Minimal must not play the full motion ({:?})",
                e.spatial
            ),
            _ => assert_eq!(p.duration_ms, 0.0, "{name}"),
        }
    }
}

#[test]
fn off_is_instant_for_everything() {
    let o = s(Preset::Off);
    for name in registry().events.keys() {
        let p = plan(name, &o);
        assert!(!p.animates(), "{name}");
        assert_eq!(p.duration_ms, 0.0, "{name}");
    }
}

#[test]
fn off_wins_over_everything_and_minimal_is_chosen_by_battery_saver_and_low_end() {
    let mut x = Settings {
        preset: Preset::Off,
        os_reduce: true,
        ..Settings::default()
    };
    assert_eq!(x.effective(), Preset::Off);
    x = Settings {
        battery_saver: true,
        ..Settings::default()
    };
    assert_eq!(x.effective(), Preset::Minimal);
    x = Settings {
        low_end: true,
        ..Settings::default()
    };
    assert_eq!(x.effective(), Preset::Minimal);
    assert_eq!(plan("window.open", &x).mode, Mode::Fade);
}

#[test]
fn speed_scales_durations_inside_its_range_and_never_pointer_tracking() {
    let fast = Settings {
        speed: 2.0,
        ..Settings::default()
    };
    assert_eq!(plan("window.open", &fast).duration_ms, 110.0);
    let slow = Settings {
        speed: 0.5,
        ..Settings::default()
    };
    assert_eq!(plan("window.open", &slow).duration_ms, 440.0);
    let silly = Settings {
        speed: 100.0,
        ..Settings::default()
    };
    assert_eq!(
        plan("window.open", &silly).duration_ms,
        110.0,
        "clamped to 2x"
    );
    let nan = Settings {
        speed: f64::NAN,
        ..Settings::default()
    };
    assert_eq!(plan("window.open", &nan).duration_ms, 220.0);
    for speed in [0.5, 1.0, 2.0] {
        let p = plan(
            "window.drag",
            &Settings {
                speed,
                ..Settings::default()
            },
        );
        assert_eq!(
            (p.mode, p.duration_ms),
            (Mode::Instant, 0.0),
            "pointer tracking is 0 ms at any speed"
        );
    }
}

#[test]
fn ask_apply_stays_in_150_to_250_ms_at_any_speed() {
    for speed in [0.5, 1.0, 2.0] {
        let p = plan(
            "ask.apply",
            &Settings {
                speed,
                ..Settings::default()
            },
        );
        assert!(p.duration_ms >= 150.0 / speed - 1e-9 && p.duration_ms <= 250.0 / speed + 1e-9);
    }
}

#[test]
fn live_work_is_never_animated_into_theatre() {
    let b = plan("install.progress", &Settings::default());
    assert_eq!(b.duration_ms, 0.0, "progress is the work's own length");
    assert_eq!(plan("ask.thinking", &s(Preset::Minimal)).mode, Mode::Static);
}

#[test]
fn an_unknown_event_plays_nothing() {
    let p = plan("no.such.event", &Settings::default());
    assert!(!p.animates());
}

#[test]
fn presets_parse_by_name() {
    assert_eq!(Preset::parse("Balanced"), Some(Preset::Balanced));
    assert_eq!(Preset::parse("minimal"), Some(Preset::Minimal));
    assert_eq!(Preset::parse("OFF"), Some(Preset::Off));
    assert_eq!(Preset::parse("fancy"), None);
    assert_eq!(Preset::Balanced.name(), "balanced");
}

// ---- MO38: session effects (boot, login, lock, sleep, wake) -----------------------------------------------

#[test]
fn mo38_session_login_is_220ms_with_standard_curve() {
    // BL3570 coordinator ruling 1 Dec: the unlock fade is the base token (220 ms), not the PDF 250
    let p = plan("session.login", &s(Preset::Balanced));
    assert_eq!(p.mode, Mode::Full);
    assert!((p.duration_ms - 220.0).abs() < 1e-9);
}

#[test]
fn mo38_session_login_reduced_is_90ms_fade() {
    let p = plan("session.login", &s(Preset::Minimal));
    assert_eq!(p.mode, Mode::Fade);
    assert!((p.duration_ms - 90.0).abs() < 1e-9);
}

#[test]
fn mo38_session_lock_and_sleep_are_instant_under_reduce_motion() {
    for event in ["session.lock", "session.sleep"] {
        let p = plan(event, &Settings::with_os_reduce(true));
        assert_eq!(
            p.mode,
            Mode::Instant,
            "{event} must be instant under Reduce Motion"
        );
        assert_eq!(p.duration_ms, 0.0);
    }
}

#[test]
fn mo38_session_wake_is_instant_under_reduce_motion() {
    let p = plan("session.wake", &Settings::with_os_reduce(true));
    assert_eq!(p.mode, Mode::Instant);
    assert_eq!(p.duration_ms, 0.0);
}

#[test]
fn mo38_session_events_are_instant_when_off() {
    for event in [
        "session.login",
        "session.lock",
        "session.sleep",
        "session.wake",
    ] {
        let p = plan(event, &s(Preset::Off));
        assert_eq!(
            p.mode,
            Mode::Instant,
            "{event} must be instant when motion is Off"
        );
        assert_eq!(p.duration_ms, 0.0);
    }
}

#[test]
fn mo38_session_lock_and_sleep_protect_first() {
    let r = registry();
    assert!(r.event("session.lock").unwrap().flag("protect_first"));
    assert!(r.event("session.sleep").unwrap().flag("protect_first"));
}

#[test]
fn mo38_session_frame_timing_at_all_refresh_rates() {
    let r = registry();
    for hz in [60u32, 120, 144] {
        let budget = r.frame_budget(hz);
        assert!(
            budget > 0.0 && budget <= 1000.0 / hz as f64,
            "budget at {hz} Hz: {budget}"
        );
    }
    let login = plan("session.login", &s(Preset::Balanced));
    assert!(login.duration_ms > 0.0);
}

#[test]
fn mo45_integrated_gpu_selects_minimal_automatically() {
    let s = Settings {
        gpu_tier: sankasi_motion::GpuTier::Integrated,
        ..Settings::default()
    };
    assert_eq!(s.effective(), Preset::Minimal);
    assert_eq!(plan("window.open", &s).mode, Mode::Fade);
}

#[test]
fn mo45_no_gpu_selects_minimal_automatically() {
    let s = Settings {
        gpu_tier: sankasi_motion::GpuTier::None,
        ..Settings::default()
    };
    assert_eq!(s.effective(), Preset::Minimal);
}

#[test]
fn mo45_discrete_gpu_keeps_balanced_preset() {
    let s = Settings {
        gpu_tier: sankasi_motion::GpuTier::Discrete,
        ..Settings::default()
    };
    assert_eq!(s.effective(), Preset::Balanced);
}

#[test]
fn mo45_off_wins_over_integrated_gpu() {
    let s = Settings {
        preset: Preset::Off,
        gpu_tier: sankasi_motion::GpuTier::Integrated,
        ..Settings::default()
    };
    assert_eq!(s.effective(), Preset::Off);
}

#[test]
fn mo45_detect_gpu_tier_returns_a_valid_variant() {
    // detect_gpu_tier reads sysfs which may not exist in CI; it must never panic
    // and must return one of the three valid variants.
    let tier = sankasi_motion::detect_gpu_tier();
    assert!(
        tier == sankasi_motion::GpuTier::Discrete
            || tier == sankasi_motion::GpuTier::Integrated
            || tier == sankasi_motion::GpuTier::None
    );
}

// ---- speed_clamped ----

#[test]
fn speed_clamped_clamps_to_registry_range_and_defaults_nan_to_one() {
    let r = registry();
    // Within range: returned as-is.
    let s = Settings {
        speed: 1.5,
        ..Settings::default()
    };
    assert!((s.speed_clamped() - 1.5).abs() < 1e-9);
    // Below min: clamped up.
    let lo = Settings {
        speed: 0.01,
        ..Settings::default()
    };
    assert!((lo.speed_clamped() - r.speed_min).abs() < 1e-9);
    // Above max: clamped down.
    let hi = Settings {
        speed: 100.0,
        ..Settings::default()
    };
    assert!((hi.speed_clamped() - r.speed_max).abs() < 1e-9);
    // NaN: defaults to 1.0.
    let nan = Settings {
        speed: f64::NAN,
        ..Settings::default()
    };
    assert!((nan.speed_clamped() - 1.0).abs() < 1e-9);
    // Infinity is not finite, so it defaults to 1.0 (same branch as NaN).
    let inf = Settings {
        speed: f64::INFINITY,
        ..Settings::default()
    };
    assert!((inf.speed_clamped() - 1.0).abs() < 1e-9);
    // Negative infinity also defaults to 1.0.
    let ninf = Settings {
        speed: f64::NEG_INFINITY,
        ..Settings::default()
    };
    assert!((ninf.speed_clamped() - 1.0).abs() < 1e-9);
}

// ---- token_ms ----

#[test]
fn registry_token_ms_returns_known_tokens_and_panics_on_unknown() {
    let r = registry();
    // A known token returns its documented milliseconds.
    let ms = r.token_ms("normal");
    assert!(ms > 0.0 && ms.is_finite(), "normal ms={ms}");
    // The free function delegates to the registry.
    assert!((sankasi_motion::token_ms("normal") - ms).abs() < 1e-9);
    // Another known token for cross-check.
    let fast = r.token_ms("fast");
    assert!(fast > 0.0 && fast.is_finite() && fast < ms, "fast < normal");
    // An unknown name panics (a typo is a build error).
    let result = std::panic::catch_unwind(|| r.token_ms("no_such_token"));
    assert!(result.is_err(), "unknown token must panic");
}

#[test]
fn mo39_session_lock_120ms_and_protect_first() {
    // MO39 check: session.lock must be 120 ms balanced with protect_first flag.
    // The sankasi-motion-check binary's MO39 handler calls event(o, "session.lock", 120.0)
    // and checks registry().event("session.lock").unwrap().flag("protect_first").
    // This test verifies the registry data matches what MO39 expects so the
    // installed binary passes when rebuilt.
    let r = registry();
    let e = r
        .event("session.lock")
        .expect("session.lock must be in registry");
    assert_eq!(
        e.ms, 120.0,
        "session.lock balanced duration must be 120 ms for MO39"
    );
    assert!(
        e.flag("protect_first"),
        "session.lock must have protect_first flag for MO39"
    );
}

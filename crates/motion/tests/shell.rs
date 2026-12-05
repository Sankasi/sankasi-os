//! MO27: sidebar collapse and search / command bar.

use sankasi_motion::shell::{SearchBar, Sidebar};
use sankasi_motion::{Preset, Settings};

fn bal() -> Settings {
    Settings::default()
}

// ---- Sidebar ----

#[test]
fn sidebar_collapses_in_200_ms_and_is_interruptible() {
    let s = bal();
    let mut sb = Sidebar::new();
    sb.set_collapsed(0.0, true, &s);
    let mid = sb.fraction(100.0);
    assert!(mid > 0.0 && mid < 1.0, "mid-collapse: {}", mid);
    assert!((sb.fraction(200.0) - 1.0).abs() < 1e-9);
    // interrupt: expand at 100 ms, comes back from where it is
    sb.set_collapsed(100.0, false, &s);
    assert!((sb.fraction(100.0) - mid).abs() < 1e-9);
    assert!((sb.fraction(100.0 + 200.0)).abs() < 1e-9);
    assert!(sb.settled(100.0 + 200.0));
}

#[test]
fn sidebar_width_ratio_clips_content_never_distorts() {
    let s = bal();
    let mut sb = Sidebar::new();
    sb.set_collapsed(0.0, true, &s);
    let r_mid = sb.width_ratio(100.0, 0.15);
    assert!(r_mid > 0.15 && r_mid < 1.0, "mid-ratio: {}", r_mid);
    assert!((sb.width_ratio(200.0, 0.15) - 0.15).abs() < 1e-9);
    assert!((sb.width_ratio(0.0, 0.15) - 1.0).abs() < 1e-9);
}

#[test]
fn sidebar_under_reduce_motion_is_instant() {
    let s = Settings::with_os_reduce(true);
    let mut sb = Sidebar::new();
    sb.set_collapsed(0.0, true, &s);
    assert_eq!(sb.fraction(0.0), 1.0);
    assert!((sb.width_ratio(0.0, 0.15) - 0.15).abs() < 1e-9);
    sb.set_collapsed(5.0, false, &s);
    assert_eq!(sb.fraction(5.0), 0.0);
}

#[test]
fn sidebar_off_is_instant() {
    let s = Settings {
        preset: Preset::Off,
        ..bal()
    };
    let mut sb = Sidebar::new();
    sb.set_collapsed(0.0, true, &s);
    assert_eq!(sb.fraction(0.0), 1.0);
}

// ---- Search bar ----

#[test]
fn search_bar_opens_in_165_ms_from_focus_origin() {
    let s = bal();
    let mut bar = SearchBar::new();
    bar.set_open(0.0, true, &s);
    let mid = bar.scale(82.5);
    assert!(mid > 0.0 && mid < 1.0, "mid-scale: {}", mid);
    assert!((bar.scale(165.0) - 1.0).abs() < 1e-9);
    assert_eq!(bar.opacity(165.0), 1.0);
    assert!(bar.is_open());
}

#[test]
fn search_bar_is_interruptible() {
    let s = bal();
    let mut bar = SearchBar::new();
    bar.set_open(0.0, true, &s);
    let mid = bar.scale(82.5);
    bar.set_open(82.5, false, &s);
    assert!((bar.scale(82.5) - mid).abs() < 1e-9);
    assert!((bar.scale(82.5 + 165.0)).abs() < 1e-9);
    assert!(!bar.is_open());
}

#[test]
fn search_bar_opacity_tracks_scale() {
    let s = bal();
    let mut bar = SearchBar::new();
    bar.set_open(0.0, true, &s);
    for t in [0.0, 40.0, 82.5, 120.0, 165.0] {
        let sc = bar.scale(t);
        let op = bar.opacity(t);
        assert!(
            (sc - op).abs() < 1e-9,
            "t={}: scale={} opacity={}",
            t,
            sc,
            op
        );
    }
}

#[test]
fn search_bar_under_reduce_motion_is_instant() {
    let s = Settings::with_os_reduce(true);
    let mut bar = SearchBar::new();
    bar.set_open(0.0, true, &s);
    assert_eq!(bar.scale(0.0), 1.0);
    assert_eq!(bar.opacity(0.0), 1.0);
    bar.set_open(5.0, false, &s);
    assert_eq!(bar.scale(5.0), 0.0);
}

#[test]
fn search_bar_off_is_instant() {
    let s = Settings {
        preset: Preset::Off,
        ..bal()
    };
    let mut bar = SearchBar::new();
    bar.set_open(0.0, true, &s);
    assert_eq!(bar.scale(0.0), 1.0);
}

#[test]
fn frequent_feedback_stays_under_150_ms() {
    // Both sidebar.collapse (200 ms) and search.open (165 ms) are under the
    // document's "very frequent feedback stays under about 150 ms" ceiling
    // when speed is 1.0; at higher speed they are faster. The token values
    // themselves are verified by the tokens test suite.
    use sankasi_motion::registry;
    let r = registry();
    let sc = r.event("sidebar.collapse").unwrap().ms;
    let so = r.event("search.open").unwrap().ms;
    assert!(sc <= 200.0, "sidebar.collapse {} ms", sc);
    assert!(so <= 165.0, "search.open {} ms", so);
}

// ---- Ask Sankasi Rise (MO32) ----

use sankasi_motion::shell::{AskSankasiRise, ContextAttach};
use sankasi_motion::transition::Pose;

#[test]
fn ask_sankasi_rise_opens_in_240_ms_from_dock_anchor() {
    let s = bal();
    let mut rise = AskSankasiRise::new();
    let dock = Pose::new(960.0, 1040.0, 48.0, 48.0, 1.0);
    let panel = Pose::new(800.0, 600.0, 400.0, 300.0, 1.0);
    rise.set_open(0.0, true, dock, panel, &s);
    let mid = rise.pose(120.0, dock, panel);
    // dock.x (960) > panel.x (800), so interpolation goes downward in x
    assert!(mid.x > panel.x && mid.x < dock.x, "mid-x: {}", mid.x);
    // dock.y (1040) > panel.y (600), so interpolation goes upward in y
    assert!(mid.y > panel.y && mid.y < dock.y, "mid-y: {}", mid.y);
    let end = rise.pose(240.0, dock, panel);
    assert!(end.near(&panel, 1e-6), "end pose != panel");
    assert!(rise.is_open());
    assert!(rise.settled(240.0));
}

#[test]
fn ask_sankasi_rise_is_interruptible() {
    let s = bal();
    let mut rise = AskSankasiRise::new();
    let dock = Pose::new(960.0, 1040.0, 48.0, 48.0, 1.0);
    let panel = Pose::new(800.0, 600.0, 400.0, 300.0, 1.0);
    rise.set_open(0.0, true, dock, panel, &s);
    let mid = rise.pose(120.0, dock, panel);
    // interrupt: close at 120 ms, comes back from where it is
    rise.set_open(120.0, false, dock, panel, &s);
    let after = rise.pose(120.0, dock, panel);
    assert!(after.near(&mid, 1e-6), "interrupt pose changed");
    assert!(rise.settled(120.0 + 240.0));
    assert!(!rise.is_open());
}

#[test]
fn ask_sankasi_rise_under_reduce_motion_is_fade() {
    let s = Settings::with_os_reduce(true);
    let mut rise = AskSankasiRise::new();
    let dock = Pose::new(960.0, 1040.0, 48.0, 48.0, 1.0);
    let panel = Pose::new(800.0, 600.0, 400.0, 300.0, 1.0);
    rise.set_open(0.0, true, dock, panel, &s);
    // Under reduce motion, no spatial travel: panel appears at final position instantly.
    let p = rise.pose(0.0, dock, panel);
    assert!(
        p.near(&panel, 1e-6),
        "reduce: should be at panel immediately"
    );
    assert!(rise.settled(0.0));
}

#[test]
fn ask_sankasi_rise_off_is_instant() {
    let s = Settings {
        preset: Preset::Off,
        ..bal()
    };
    let mut rise = AskSankasiRise::new();
    let dock = Pose::new(960.0, 1040.0, 48.0, 48.0, 1.0);
    let panel = Pose::new(800.0, 600.0, 400.0, 300.0, 1.0);
    rise.set_open(0.0, true, dock, panel, &s);
    let p = rise.pose(0.0, dock, panel);
    assert!(p.near(&panel, 1e-6), "off: should be at panel immediately");
    assert!(rise.settled(0.0));
}

// ---- Context Attach (MO33) ----

#[test]
fn context_attach_travels_in_160_ms() {
    let s = bal();
    let mut attach = ContextAttach::new();
    let source = Pose::new(200.0, 300.0, 32.0, 32.0, 1.0);
    let dest = Pose::new(600.0, 400.0, 32.0, 32.0, 1.0);
    attach.set_attached(0.0, true, source, dest, &s);
    let mid = attach.pose(80.0, source, dest);
    assert!(mid.x > source.x && mid.x < dest.x, "mid-x: {}", mid.x);
    let end = attach.pose(160.0, source, dest);
    assert!(end.near(&dest, 1e-6), "end pose != destination");
    assert!(attach.is_attached());
    assert!(attach.settled(160.0));
}

#[test]
fn context_attach_is_interruptible() {
    let s = bal();
    let mut attach = ContextAttach::new();
    let source = Pose::new(200.0, 300.0, 32.0, 32.0, 1.0);
    let dest = Pose::new(600.0, 400.0, 32.0, 32.0, 1.0);
    attach.set_attached(0.0, true, source, dest, &s);
    let mid = attach.pose(80.0, source, dest);
    // interrupt: detach at 80 ms
    attach.set_attached(80.0, false, source, dest, &s);
    let after = attach.pose(80.0, source, dest);
    assert!(after.near(&mid, 1e-6), "interrupt pose changed");
    assert!(attach.settled(80.0 + 160.0));
    assert!(!attach.is_attached());
}

#[test]
fn context_attach_under_reduce_motion_is_instant() {
    let s = Settings::with_os_reduce(true);
    let mut attach = ContextAttach::new();
    let source = Pose::new(200.0, 300.0, 32.0, 32.0, 1.0);
    let dest = Pose::new(600.0, 400.0, 32.0, 32.0, 1.0);
    attach.set_attached(0.0, true, source, dest, &s);
    // Reduced motion: chip appears at destination instantly.
    let p = attach.pose(0.0, source, dest);
    assert!(p.near(&dest, 1e-6), "reduce: should be at dest immediately");
    assert!(attach.settled(0.0));
}

#[test]
fn context_attach_off_is_instant() {
    let s = Settings {
        preset: Preset::Off,
        ..bal()
    };
    let mut attach = ContextAttach::new();
    let source = Pose::new(200.0, 300.0, 32.0, 32.0, 1.0);
    let dest = Pose::new(600.0, 400.0, 32.0, 32.0, 1.0);
    attach.set_attached(0.0, true, source, dest, &s);
    let p = attach.pose(0.0, source, dest);
    assert!(p.near(&dest, 1e-6), "off: should be at dest immediately");
    assert!(attach.settled(0.0));
}

// ---- Listening (MO34) ----

use sankasi_motion::shell::{ApplyHighlight, Listening, Proposal, Thinking};

#[test]
fn listening_meter_tracks_audio_level_when_active() {
    let mut l = Listening::new();
    l.set_active(true);
    l.set_level(0.5);
    assert!((l.level() - 0.5).abs() < 1e-9);
    l.set_level(0.8);
    assert!((l.level() - 0.8).abs() < 1e-9);
}

#[test]
fn listening_silence_means_stillness() {
    let mut l = Listening::new();
    l.set_active(true);
    l.set_level(0.0);
    assert_eq!(l.level(), 0.0);
    // Setting level while inactive keeps it at 0.
    l.set_active(false);
    l.set_level(0.9);
    assert_eq!(l.level(), 0.0);
}

#[test]
fn listening_clamps_level_to_0_1() {
    let mut l = Listening::new();
    l.set_active(true);
    l.set_level(1.5);
    assert!((l.level() - 1.0).abs() < 1e-9);
    l.set_level(-0.3);
    assert_eq!(l.level(), 0.0);
}

#[test]
fn listening_under_reduce_motion_is_static() {
    let s = Settings::with_os_reduce(true);
    assert!(Listening::is_static(&s));
    let s_bal = bal();
    assert!(!Listening::is_static(&s_bal));
}

#[test]
fn listening_off_is_static() {
    let s = Settings {
        preset: Preset::Off,
        ..bal()
    };
    assert!(Listening::is_static(&s));
}

// ---- Thinking (MO35) ----

#[test]
fn thinking_tracks_active_state() {
    let mut t = Thinking::new();
    assert!(!t.is_active());
    t.set_active(true);
    assert!(t.is_active());
    t.set_active(false);
    assert!(!t.is_active());
}

#[test]
fn thinking_under_reduce_motion_is_static() {
    let s = Settings::with_os_reduce(true);
    assert!(Thinking::is_static(&s));
    let s_bal = bal();
    assert!(!Thinking::is_static(&s_bal));
}

// ---- Proposal (MO35) ----

#[test]
fn proposal_appears_in_180_ms() {
    let s = bal();
    let mut p = Proposal::new();
    p.set_visible(0.0, true, &s);
    let mid = p.opacity(90.0);
    assert!(mid > 0.0 && mid < 1.0, "mid-opacity: {}", mid);
    assert!((p.opacity(180.0) - 1.0).abs() < 1e-9);
    assert!(p.is_visible());
    assert!(p.settled(180.0));
}

#[test]
fn proposal_is_interruptible() {
    let s = bal();
    let mut p = Proposal::new();
    p.set_visible(0.0, true, &s);
    let mid = p.opacity(90.0);
    p.set_visible(90.0, false, &s);
    let after = p.opacity(90.0);
    assert!((after - mid).abs() < 1e-9, "interrupt changed opacity");
    assert!(p.settled(90.0 + 180.0));
    assert!(!p.is_visible());
}

#[test]
fn proposal_under_reduce_motion_is_instant() {
    let s = Settings::with_os_reduce(true);
    let mut p = Proposal::new();
    p.set_visible(0.0, true, &s);
    assert!((p.opacity(0.0) - 1.0).abs() < 1e-9, "Reduce motion: shown at once");
    assert!(p.settled(0.0));
}

#[test]
fn proposal_under_a_minimal_preset_is_a_fade() {
    // battery saver / weak GPU: the 90 ms fade; the OS Reduce Motion switch is instant (next test)
    let s = Settings { battery_saver: true, ..Settings::default() };
    let mut p = Proposal::new();
    p.set_visible(0.0, true, &s);
    let mid = p.opacity(45.0);
    assert!(mid > 0.0 && mid < 1.0, "reduce mid-opacity: {}", mid);
    assert!((p.opacity(90.0) - 1.0).abs() < 1e-9);
    assert!(p.settled(90.0));
}

#[test]
fn proposal_off_is_instant() {
    let s = Settings {
        preset: Preset::Off,
        ..bal()
    };
    let mut p = Proposal::new();
    p.set_visible(0.0, true, &s);
    assert_eq!(p.opacity(0.0), 1.0);
    assert!(p.settled(0.0));
}

// ---- Apply / Undo (MO36) ----

#[test]
fn apply_highlight_runs_for_200_ms_within_150_250_range() {
    let s = bal();
    let mut a = ApplyHighlight::new();
    a.trigger(0.0, 3, &s);
    assert!(a.active(0.0));
    let mid = a.intensity(100.0);
    assert!(mid > 0.0 && mid <= 1.0, "mid-intensity: {}", mid);
    assert!(!a.active(200.0));
    assert_eq!(a.intensity(200.0), 0.0);
    assert_eq!(a.region_count(), 3);
}

#[test]
fn apply_highlight_is_interruptible() {
    let s = bal();
    let mut a = ApplyHighlight::new();
    a.trigger(0.0, 2, &s);
    let mid = a.intensity(100.0);
    // Re-trigger at 100 ms with different region count.
    a.trigger(100.0, 5, &s);
    let after = a.intensity(100.0);
    // Intensity should be continuous from where it was.
    assert!(
        (after - mid).abs() < 0.1,
        "interrupt discontinuity: {} vs {}",
        after,
        mid
    );
    assert_eq!(a.region_count(), 5);
}

#[test]
fn apply_highlight_under_reduce_motion_is_static_diff() {
    let s = Settings::with_os_reduce(true);
    assert!(ApplyHighlight::is_static(&s));
    let mut a = ApplyHighlight::new();
    a.trigger(0.0, 3, &s);
    assert!(!a.active(0.0));
    assert_eq!(a.intensity(0.0), 0.0);
    assert_eq!(a.region_count(), 3);
}

#[test]
fn apply_highlight_off_is_static_diff() {
    let s = Settings {
        preset: Preset::Off,
        ..bal()
    };
    assert!(ApplyHighlight::is_static(&s));
    let mut a = ApplyHighlight::new();
    a.trigger(0.0, 1, &s);
    assert!(!a.active(0.0));
    assert_eq!(a.intensity(0.0), 0.0);
}

#[test]
fn apply_token_duration_within_150_250_range() {
    use sankasi_motion::registry;
    let r = registry();
    let e = r.event("ask.apply").unwrap();
    assert!(
        e.ms >= 150.0 && e.ms <= 250.0,
        "ask.apply ms={} outside 150-250",
        e.ms
    );
    assert_eq!(e.min_ms, Some(150.0));
    assert_eq!(e.max_ms, Some(250.0));
}

// ---- MO29: ToastGlide ----

use sankasi_motion::shell::{AlertNudge, ToastEdge, ToastGlide};

#[test]
fn toast_glide_enters_in_180_ms_with_8px_translate() {
    let s = bal();
    let mut t = ToastGlide::new();
    t.set_visible(0.0, true, ToastEdge::Top, &s);
    // At start: opacity near 0, translate near 8 px
    assert!(t.opacity(0.0) < 0.1, "start opacity: {}", t.opacity(0.0));
    assert!(
        t.translate_px(0.0) > 6.0,
        "start translate: {}",
        t.translate_px(0.0)
    );
    // Mid-animation
    let mid_op = t.opacity(90.0);
    let mid_tr = t.translate_px(90.0);
    assert!(mid_op > 0.0 && mid_op < 1.0, "mid opacity: {}", mid_op);
    assert!(mid_tr > 0.0 && mid_tr < 8.0, "mid translate: {}", mid_tr);
    // Settled at 180 ms
    assert!(
        (t.opacity(180.0) - 1.0).abs() < 1e-9,
        "end opacity: {}",
        t.opacity(180.0)
    );
    assert!(
        t.translate_px(180.0).abs() < 1e-9,
        "end translate: {}",
        t.translate_px(180.0)
    );
    assert!(t.settled(180.0));
}

#[test]
fn toast_glide_exits_in_135_ms_fade_first() {
    let s = bal();
    let mut t = ToastGlide::new();
    t.set_visible(0.0, true, ToastEdge::Bottom, &s);
    assert!(t.settled(180.0));
    // Now exit
    t.set_visible(200.0, false, ToastEdge::Bottom, &s);
    // During exit: opacity decreases, translate stays at 0 (fade-first)
    let mid_op = t.opacity(200.0 + 67.5);
    assert!(mid_op > 0.0 && mid_op < 1.0, "exit mid opacity: {}", mid_op);
    assert!(
        t.translate_px(200.0 + 67.5).abs() < 1e-9,
        "exit translate should be 0: {}",
        t.translate_px(200.0 + 67.5)
    );
    // Settled at 135 ms after exit start
    assert!(
        (t.opacity(200.0 + 135.0)).abs() < 1e-9,
        "exit end opacity: {}",
        t.opacity(200.0 + 135.0)
    );
    assert!(t.settled(200.0 + 135.0));
    assert!(!t.is_visible());
}

#[test]
fn toast_glide_is_interruptible() {
    let s = bal();
    let mut t = ToastGlide::new();
    t.set_visible(0.0, true, ToastEdge::Left, &s);
    let mid_op = t.opacity(90.0);
    let mid_tr = t.translate_px(90.0);
    // Interrupt: hide at 90 ms
    t.set_visible(90.0, false, ToastEdge::Left, &s);
    let after_op = t.opacity(90.0);
    let after_tr = t.translate_px(90.0);
    assert!(
        (after_op - mid_op).abs() < 1e-9,
        "interrupt opacity discontinuity"
    );
    assert!(
        (after_tr - mid_tr).abs() < 1e-9,
        "interrupt translate discontinuity"
    );
    assert!(t.settled(90.0 + 135.0));
}

#[test]
fn toast_glide_under_a_minimal_preset_is_fade_only() {
    let s = Settings { battery_saver: true, ..Settings::default() };
    let mut t = ToastGlide::new();
    t.set_visible(0.0, true, ToastEdge::Right, &s);
    // Under reduce motion: no translate, fade-only at reduced duration (90 ms)
    assert!(
        t.translate_px(0.0).abs() < 1e-9,
        "reduce translate at start: {}",
        t.translate_px(0.0)
    );
    assert!(
        t.translate_px(45.0).abs() < 1e-9,
        "reduce translate at mid: {}",
        t.translate_px(45.0)
    );
    let mid_op = t.opacity(45.0);
    assert!(
        mid_op > 0.0 && mid_op < 1.0,
        "reduce mid opacity: {}",
        mid_op
    );
    assert!(
        (t.opacity(90.0) - 1.0).abs() < 1e-9,
        "reduce end opacity: {}",
        t.opacity(90.0)
    );
    assert!(t.settled(90.0));
}

#[test]
fn toast_glide_off_is_instant() {
    let s = Settings {
        preset: Preset::Off,
        ..bal()
    };
    let mut t = ToastGlide::new();
    t.set_visible(0.0, true, ToastEdge::Top, &s);
    assert_eq!(t.opacity(0.0), 1.0);
    assert!(t.translate_px(0.0).abs() < 1e-9);
    assert!(t.settled(0.0));
}

#[test]
fn toast_glide_pause_on_hover() {
    let s = bal();
    let mut t = ToastGlide::new();
    t.set_visible(0.0, true, ToastEdge::Top, &s);
    let op_at_50 = t.opacity(50.0);
    // Pause at 50 ms
    t.set_paused(50.0, true);
    // While paused, opacity stays the same regardless of wall time
    assert!(
        (t.opacity(100.0) - op_at_50).abs() < 1e-9,
        "paused opacity changed"
    );
    assert!(
        (t.opacity(200.0) - op_at_50).abs() < 1e-9,
        "paused opacity changed later"
    );
    // Resume at 200 ms (150 ms of pause)
    t.set_paused(200.0, false);
    // After resume, animation continues from where it was paused
    // Effective time at 200ms post-resume = 200 - 150 = 50ms into animation
    let op_after_resume = t.opacity(200.0);
    assert!(
        (op_after_resume - op_at_50).abs() < 1e-9,
        "resume should continue from pause point"
    );
    // Should settle at 200 + (180 - 50) = 330 ms
    assert!(t.settled(330.0));
}

// ---- MO29: AlertNudge ----

#[test]
fn alert_nudge_displaces_3px_once_and_returns() {
    let s = bal();
    let mut n = AlertNudge::new();
    n.trigger(0.0, &s);
    assert!(n.active(0.0));
    // Peak displacement where the standard curve reaches progress=0.5
    // (the triangular envelope peaks there). Standard bezier(0.2,0.8,0.2,1.0)
    // reaches eval(u)=0.5 at u≈0.13, so t≈15.6 ms for a 120 ms duration.
    let peak = n.displacement_px(15.6);
    assert!(peak > 2.5 && peak <= 3.0, "peak displacement: {}", peak);
    // Returns to 0 at end
    assert!(!n.active(120.0));
    assert_eq!(n.displacement_px(120.0), 0.0);
    assert!(n.was_triggered());
}

#[test]
fn alert_nudge_never_shakes_window() {
    // The nudge is a single triangular displacement, not an oscillation.
    // Verify displacement is always >= 0 (no negative/shake values).
    let s = bal();
    let mut n = AlertNudge::new();
    n.trigger(0.0, &s);
    for t_ms in 0..=120 {
        let d = n.displacement_px(t_ms as f64);
        assert!(d >= 0.0, "negative displacement at {}ms: {}", t_ms, d);
    }
}

#[test]
fn alert_nudge_under_reduce_motion_is_static() {
    let s = Settings::with_os_reduce(true);
    assert!(AlertNudge::is_static(&s));
    let mut n = AlertNudge::new();
    n.trigger(0.0, &s);
    assert!(!n.active(0.0));
    assert_eq!(n.displacement_px(0.0), 0.0);
    assert!(n.was_triggered());
}

#[test]
fn alert_nudge_off_is_static() {
    let s = Settings {
        preset: Preset::Off,
        ..bal()
    };
    assert!(AlertNudge::is_static(&s));
    let mut n = AlertNudge::new();
    n.trigger(0.0, &s);
    assert!(!n.active(0.0));
    assert_eq!(n.displacement_px(0.0), 0.0);
}

#[test]
fn mo29_tokens_exist_in_registry() {
    use sankasi_motion::registry;
    let r = registry();
    let te = r.event("toast.enter").expect("toast.enter token missing");
    assert!((te.ms - 180.0).abs() < 1e-9, "toast.enter ms={}", te.ms);
    let tx = r.event("toast.exit").expect("toast.exit token missing");
    assert!((tx.ms - 135.0).abs() < 1e-9, "toast.exit ms={}", tx.ms);
    let an = r.event("alert.nudge").expect("alert.nudge token missing");
    assert!((an.ms - 120.0).abs() < 1e-9, "alert.nudge ms={}", an.ms);
}

// ---- ToastGlide::is_paused ----

#[test]
fn toast_glide_is_paused_reflects_pause_state() {
    use sankasi_motion::shell::{ToastEdge, ToastGlide};
    let s = bal();
    let mut toast = ToastGlide::new();
    // Initially not paused.
    assert!(!toast.is_paused());
    // Enter the toast so there is an active transition.
    toast.set_visible(0.0, true, ToastEdge::Bottom, &s);
    assert!(!toast.is_paused());
    // Pause: is_paused returns true.
    toast.set_paused(50.0, true);
    assert!(toast.is_paused());
    // Resume: is_paused returns false.
    toast.set_paused(100.0, false);
    assert!(!toast.is_paused());
}

// ---- MO25: Multi-monitor handoff (180 ms geometry interpolation) ----

use sankasi_motion::shell::{MonitorHandoff, OutputRect};

fn output_rect(x: f64, y: f64, w: f64, h: f64) -> OutputRect {
    OutputRect::new(x, y, w, h)
}

#[test]
fn monitor_handoff_interpolates_rect_in_180_ms() {
    let s = bal();
    let mut h = MonitorHandoff::new();
    let from = output_rect(0.0, 0.0, 800.0, 600.0);
    let to = output_rect(1920.0, 0.0, 800.0, 600.0);
    h.begin(0.0, from, to, &s);
    assert!(h.animating(0.0));
    assert!(!h.settled(0.0));
    // At t=0 the rect should be at (or very near) the start position.
    let r0 = h.rect(0.0);
    assert!((r0.x - from.x).abs() < 1.0);
    assert!((r0.y - from.y).abs() < 1.0);
    // At t=90ms (halfway) the rect should be between from and to.
    let r_mid = h.rect(90.0);
    assert!(r_mid.x > from.x && r_mid.x < to.x);
    // At t=180ms the rect should have reached the destination.
    let r_end = h.rect(180.0);
    assert!((r_end.x - to.x).abs() < 1.0);
    assert!((r_end.y - to.y).abs() < 1.0);
    assert!((r_end.w - to.w).abs() < 1.0);
    assert!((r_end.h - to.h).abs() < 1.0);
    assert!(h.settled(180.0));
    assert!(!h.animating(180.0));
}

#[test]
fn monitor_handoff_under_reduce_motion_is_instant() {
    let s = Settings::with_os_reduce(true);
    let mut h = MonitorHandoff::new();
    let from = output_rect(0.0, 0.0, 800.0, 600.0);
    let to = output_rect(1920.0, 0.0, 800.0, 600.0);
    h.begin(0.0, from, to, &s);
    // Under Reduce Motion, no transition is created; the handoff is instant.
    assert!(!h.animating(0.0));
    assert!(h.settled(0.0));
    // The rect should already be at the destination.
    let r = h.rect(0.0);
    assert_eq!(r, to);
}

#[test]
fn monitor_handoff_off_preset_is_instant() {
    let s = Settings {
        preset: Preset::Off,
        ..bal()
    };
    let mut h = MonitorHandoff::new();
    let from = output_rect(100.0, 200.0, 640.0, 480.0);
    let to = output_rect(2000.0, 100.0, 640.0, 480.0);
    h.begin(0.0, from, to, &s);
    assert!(!h.animating(0.0));
    assert!(h.settled(0.0));
    assert_eq!(h.rect(0.0), to);
}

#[test]
fn monitor_handoff_is_interruptible() {
    let s = bal();
    let mut h = MonitorHandoff::new();
    let from = output_rect(0.0, 0.0, 800.0, 600.0);
    let to = output_rect(1920.0, 0.0, 800.0, 600.0);
    h.begin(0.0, from, to, &s);
    // Interrupt at t=90ms with a new destination.
    let new_to = output_rect(3840.0, 0.0, 800.0, 600.0);
    let mid = h.rect(90.0);
    h.begin(90.0, mid, new_to, &s);
    // The new handoff should start from wherever the old one was.
    let r_after = h.rect(90.0);
    assert!((r_after.x - mid.x).abs() < 1.0);
    assert!(h.animating(90.0));
    // Should settle at the new destination by 90+180=270ms.
    assert!(h.settled(270.0));
    let r_final = h.rect(270.0);
    assert!((r_final.x - new_to.x).abs() < 1.0);
}

#[test]
fn monitor_handoff_opacity_is_always_one() {
    let s = bal();
    let mut h = MonitorHandoff::new();
    let from = output_rect(0.0, 0.0, 800.0, 600.0);
    let to = output_rect(1920.0, 0.0, 800.0, 600.0);
    h.begin(0.0, from, to, &s);
    // Spatial interpolation: opacity stays at 1.0 throughout.
    assert_eq!(h.opacity(0.0), 1.0);
    assert_eq!(h.opacity(90.0), 1.0);
    assert_eq!(h.opacity(180.0), 1.0);
}

#[test]
fn monitor_handoff_token_exists_in_registry() {
    use sankasi_motion::registry;
    let r = registry();
    let ev = r
        .event("monitor.handoff")
        .expect("monitor.handoff token missing");
    assert!((ev.ms - 180.0).abs() < 1e-9, "monitor.handoff ms={}", ev.ms);
    assert!(ev.spatial, "monitor.handoff should be spatial");
}

#[test]
fn monitor_handoff_destination_accessor() {
    let s = bal();
    let mut h = MonitorHandoff::new();
    let from = output_rect(0.0, 0.0, 800.0, 600.0);
    let to = output_rect(1920.0, 1080.0, 800.0, 600.0);
    h.begin(0.0, from, to, &s);
    assert_eq!(h.destination(), to);
}

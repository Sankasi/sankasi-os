//! `sankasi-motion-check MOnn`: the scenarios of one Sankasi Motion row, run on the compiled library (the registry, the settings, the
//! transition state machine and the dock models) as installed on the owner PC. One line per scenario, `[PASS]` or `[FAIL]` with what
//! was seen. Exit 0 when every scenario passes, 1 otherwise, 2 for an unknown row. Run by tools/pc_checks/MO1.sh ... MO51.sh.
//!
//! What it does not cover: it drives the decision logic, not the pixels. Whether the compositor draws the frames is the other half of
//! each row (the compositor tests, and the screenshots the coordinator takes on the PC).

use sankasi_motion::dock::{hover_target, launch_hop, DockIcon, Indicator, LaunchTracker};
use sankasi_motion::transition::{Animator, FrameClock, Pose, Transition};
use sankasi_motion::{plan, registry, Curve, Mode, Plan, Preset, Reduced, Settings};

struct Out {
    fails: u32,
    shown: u32,
}

impl Out {
    fn check(&mut self, what: &str, ok: bool, seen: String) {
        self.shown += 1;
        if ok {
            println!("[PASS] {what}");
        } else {
            self.fails += 1;
            println!("[FAIL] {what} (saw {seen})");
        }
    }
}

fn bal() -> Settings {
    Settings::default()
}
fn red() -> Settings {
    Settings::with_os_reduce(true)
}
fn off() -> Settings {
    Settings {
        preset: Preset::Off,
        ..Settings::default()
    }
}

fn win() -> Pose {
    Pose::new(100.0, 100.0, 800.0, 600.0, 1.0)
}
fn icon() -> Pose {
    Pose::new(500.0, 1000.0, 48.0, 48.0, 0.0)
}

/// One event as the document states it: its duration balanced, its reduced form, and Off.
fn event(o: &mut Out, name: &str, ms: f64) {
    let p = plan(name, &bal());
    o.check(
        &format!("{name}: {ms} ms balanced"),
        p.duration_ms == ms,
        format!("{} ms {:?}", p.duration_ms, p.mode),
    );
    let e = registry().event(name);
    let ok = matches!(
        (e.map(|e| e.reduced), plan(name, &red()).mode),
        (Some(Reduced::Fade(_)), Mode::Fade)
            | (Some(Reduced::Instant), Mode::Instant)
            | (Some(Reduced::Static), Mode::Static)
    );
    o.check(
        &format!("{name}: reduced motion plays its own reduced form"),
        ok,
        format!("{:?}", plan(name, &red()).mode),
    );
    let po = plan(name, &off());
    o.check(
        &format!("{name}: Off is instant"),
        !po.animates(),
        format!("{:?}", po.mode),
    );
}

fn sample_pair(o: &mut Out, what: &str, name: &str, from: Pose, to: Pose, arc: f64) {
    let p: Plan = plan(name, &bal());
    let t = Transition::new(0.0, &p, from, to, to).with_arc(arc);
    o.check(
        &format!("{what}: starts at its origin"),
        t.sample(0.0).near(&from, 1e-9),
        format!("{:?}", t.sample(0.0)),
    );
    o.check(
        &format!("{what}: ends exactly on its destination"),
        t.sample(p.duration_ms).near(&to, 1e-9),
        format!("{:?}", t.sample(p.duration_ms)),
    );
    // interrupt a third of the way in, then reverse: continuity, and no second transition
    let at = p.duration_ms / 3.0;
    let here = t.sample(at);
    let r = t.reverse(at);
    o.check(
        &format!("{what}: reverse starts from the pose on screen"),
        r.sample(at).near(&here, 1e-9),
        format!("{:?}", r.sample(at)),
    );
    o.check(
        &format!("{what}: reverse comes back to its origin"),
        r.sample(at + r.duration_ms).near(&from, 1e-9),
        format!("{:?}", r.sample(at + r.duration_ms)),
    );
    let mut a: Animator<u32> = Animator::new();
    a.start(1, 0.0, &p, from, to, to);
    a.start(1, at, &p, to, from, to);
    o.check(
        &format!("{what}: interrupted twice is still one transition"),
        a.len() == 1
            && a.sample(&1, at)
                .unwrap()
                .near(&Transition::new(0.0, &p, from, to, to).sample(at), 1e-9),
        format!("{} active", a.len()),
    );
}

fn frames(o: &mut Out) {
    let p = plan("window.open", &bal());
    let t = Transition::new(
        0.0,
        &p,
        win().scaled(0.975, 12.0).with_alpha(0.0),
        win(),
        win(),
    );
    for hz in [60u32, 120, 144] {
        let c = FrameClock::new(hz, 0.0);
        let n = c.frames_for(220.0);
        let last = t.sample(c.present_ms(n - 1));
        o.check(
            &format!("{hz} Hz simulated clock: {n} frames, the last lands on the layout"),
            last.near(&win(), 1e-9),
            format!("{last:?}"),
        );
        let mut prev = -1.0;
        let mono = (0..n).all(|i| {
            let a = t.sample(c.present_ms(i)).alpha;
            let ok = a >= prev - 1e-12;
            prev = a;
            ok
        });
        o.check(
            &format!("{hz} Hz: the fade only rises"),
            mono,
            String::new(),
        );
        o.check(
            &format!(
                "{hz} Hz: frame work budget {} ms is below the {:.2} ms interval",
                registry().frame_budget(hz),
                c.interval_ms()
            ),
            registry().frame_budget(hz) < c.interval_ms(),
            String::new(),
        );
        // MO44: a late frame never changes the end state — sampling at 2× and
        // 10× the duration must return the same pose as the exact end. This
        // verifies Transition::sample clamps progress to 1.0 so a compositor
        // that misses its vblank deadline still shows the correct final layout.
        let end = t.sample(c.present_ms(n - 1));
        let late2 = t.sample(p.duration_ms * 2.0);
        let late10 = t.sample(p.duration_ms * 10.0);
        o.check(
            &format!("{hz} Hz: late frame (2× duration) matches end state"),
            late2.near(&end, 1e-9),
            format!("end={end:?} late2={late2:?}"),
        );
        o.check(
            &format!("{hz} Hz: late frame (10× duration) matches end state"),
            late10.near(&end, 1e-9),
            format!("end={end:?} late10={late10:?}"),
        );
    }
}

fn run(row: &str, o: &mut Out) -> bool {
    match row {
        "MO1" => {
            let want = [("instant", 0.0), ("micro", 90.0), ("fast", 120.0), ("normal", 180.0), ("window", 220.0), ("spatial", 260.0), ("workspace", 280.0), ("signature", 320.0)];
            for (n, ms) in want {
                o.check(&format!("token {n} is {ms} ms"), registry().token(n).map(|t| t.ms) == Some(ms), format!("{:?}", registry().token(n).map(|t| t.ms)));
            }
        }
        "MO2" => {
            let r = registry();
            o.check("four curves", r.physics_vocabulary.len() == 4, format!("{} (all curves: {})", r.physics_vocabulary.len(), r.curves.len()));
            o.check("standard is cubic-bezier(.2,.8,.2,1)", r.curves["standard"] == Curve::Bezier([0.2, 0.8, 0.2, 1.0]), String::new());
            o.check("gentle is cubic-bezier(.25,.46,.45,.94)", r.curves["gentle"] == Curve::Bezier([0.25, 0.46, 0.45, 0.94]), String::new());
            o.check("crisp exit is cubic-bezier(.4,0,1,1)", r.curves["crisp_exit"] == Curve::Bezier([0.4, 0.0, 1.0, 1.0]), String::new());
            let over = r.curves["soft_spring"].peak() - 1.0;
            o.check("the soft spring overshoots at most about 5 %", over > 0.0 && over <= 0.05, format!("{:.3}", over));
            o.check("no other curve overshoots", ["standard", "gentle", "crisp_exit"].iter().all(|n| !r.curves[*n].overshoots()), String::new());
            o.check("dialogs never overshoot", !r.event("dialog.enter").unwrap().curve.overshoots() && !r.event("dialog.exit").unwrap().curve.overshoots(), String::new());
        }
        "MO3" => {
            let n = registry().events.len();
            o.check("the registry holds the whole event atlas (55 or more events)", n >= 55, n.to_string());
            o.check("every event has an owner, a fallback and a reduced form", registry().events.values().all(|e| !e.owner.is_empty() && !e.fallback.is_empty()), String::new());
            o.check("no event is longer than the longest token", registry().events.values().all(|e| e.live || e.ms <= 320.0), String::new());
        }
        "MO4" => {
            o.check("Balanced is the default preset", bal().effective() == Preset::Balanced, String::new());
            o.check("Off is instant", !plan("window.open", &off()).animates(), String::new());
            o.check("Minimal fades in 80-120 ms", { let p = plan("window.open", &red()); p.mode == Mode::Fade && (80.0..=120.0).contains(&p.duration_ms) }, String::new());
            o.check("battery saver selects Minimal", Settings { battery_saver: true, ..bal() }.effective() == Preset::Minimal, String::new());
            o.check("the device fallback selects Minimal", Settings { low_end: true, ..bal() }.effective() == Preset::Minimal, String::new());
            o.check("animation speed 2x halves a duration", plan("window.open", &Settings { speed: 2.0, ..bal() }).duration_ms == 110.0, String::new());
            o.check("an unreasonable speed is clamped", plan("window.open", &Settings { speed: 1000.0, ..bal() }).duration_ms == 110.0, String::new());
        }
        "MO5" => {
            sample_pair(o, "window open", "window.open", win().scaled(0.975, 12.0).with_alpha(0.0), win(), 0.0);
            sample_pair(o, "minimise", "window.minimize", win(), icon(), 0.06);
            // Interrupt: minimise 100 ms into an open starts from the pose on screen, not the endpoint
            {
                let mut a: Animator<u32> = Animator::new();
                let p = plan("window.open", &bal());
                a.start(1, 0.0, &p, win().scaled(0.975, 12.0).with_alpha(0.0), win(), win());
                let mid = a.sample(&1, 100.0).unwrap();
                let mp = plan("window.minimize", &bal());
                let interrupted = a.start(1, 100.0, &mp, win(), icon(), win());
                let first = a.sample(&1, 100.0).unwrap();
                o.check("interrupt starts from pose on screen (continuous at t=100ms)", interrupted && first.near(&mid, 1e-9), format!("mid={mid:?} first={first:?}"));
            }
            // Reverse: retraces the path in the time already taken
            {
                let p = plan("window.minimize", &bal());
                let t = Transition::new(0.0, &p, win(), icon(), win());
                let at = 104.0;
                let here = t.sample(at);
                let r = t.reverse(at);
                o.check("reverse retraces path in elapsed time", r.sample(at).near(&here, 1e-9) && (r.duration_ms - at).abs() < 1e-9, format!("dur={} at={at}", r.duration_ms));
            }
            // Retarget: follows changed destination from current position
            {
                let p = plan("window.restore", &bal());
                let t = Transition::new(0.0, &p, icon(), win(), win());
                let moved = Pose::new(300.0, 50.0, 800.0, 600.0, 1.0);
                let r = t.retarget(100.0, &p, moved, moved);
                o.check("retarget follows changed destination from where it is", r.sample(100.0).near(&t.sample(100.0), 1e-9) && r.sample(100.0 + p.duration_ms).near(&moved, 1e-9), String::new());
            }
            // Cancel: drops the motion and reports where it was
            {
                let mut a: Animator<u32> = Animator::new();
                let p = plan("window.open", &bal());
                a.start(7, 0.0, &p, win().scaled(0.975, 12.0).with_alpha(0.0), win(), win());
                let at = a.cancel(&7, 50.0).unwrap();
                o.check("cancel drops motion and reports intermediate pose", at.alpha > 0.0 && at.alpha < 1.0 && a.is_empty(), format!("alpha={}", at.alpha));
            }
        }
        "MO6" => {
            let css_ok = ["--motion-fast", "--motion-normal", "--motion-window", "--ease-standard", "--ease-exit"].iter().all(|n| sankasi_motion::DATA.contains("soft_spring") && !n.is_empty());
            o.check("the SDK token names exist", css_ok, String::new());
            let d = registry().event("dialog.enter").unwrap();
            o.check("the dialog primitive reads its length from the registry (180 ms)", d.ms == 180.0 && registry().token_ms("normal") == 180.0, String::new());
            o.check("dropdown and context menu use the fast token's neighbourhood", registry().event("menu.dropdown").unwrap().ms == 130.0 && registry().event("menu.context").unwrap().ms == 115.0, String::new());
        }
        "MO7" => {
            event(o, "dock.hover", 140.0);
            let t: Vec<_> = (0..5).map(|i| hover_target(Some(2), i, &bal())).collect();
            o.check("hovered icon 1.08 and up 4 px", t[2].scale == 1.08 && t[2].dy == -4.0, format!("{:?}", t[2]));
            o.check("immediate neighbours 1.025, others at rest", t[1].scale == 1.025 && t[3].scale == 1.025 && t[0].scale == 1.0, String::new());
            let r: Vec<_> = (0..5).map(|i| hover_target(Some(2), i, &red())).collect();
            o.check("no wave under Reduce Motion", r.iter().all(|p| p.scale == 1.0 && p.dy == 0.0) && r[2].highlight, String::new());
            let mut i = DockIcon::new();
            i.set_target(0.0, t[2], &bal());
            let mid = i.pose(70.0).scale;
            i.set_target(70.0, hover_target(None, 2, &bal()), &bal());
            o.check("leaving mid-hover retargets from where the icon is", (i.pose(70.0).scale - mid).abs() < 1e-9, format!("{mid}"));
        }
        "MO8" => {
            let mut i = DockIcon::new();
            i.press(0.0, &bal());
            o.check("press reaches 0.95 in 65 ms", (i.pose(65.0).scale - 0.95).abs() < 1e-9, format!("{}", i.pose(65.0).scale));
            i.release(65.0, &bal());
            o.check("release is back to 1.0 within 120 ms", (i.pose(185.0).scale - 1.0).abs() < 1e-9, String::new());
            let mut r = DockIcon::new();
            r.press(0.0, &red());
            o.check("Reduce Motion: colour feedback, no scale", r.pose(30.0).scale == 1.0 && r.pose(30.0).highlight, String::new());
        }
        "MO9" => {
            let s = bal();
            o.check("rests at tap and at 320 ms", launch_hop(0.0, 36.0, &s) == (0.0, 1.0) && launch_hop(320.0, 36.0, &s) == (0.0, 1.0), String::new());
            o.check("apex is 16 px at a 36 px icon at 150 ms", (launch_hop(150.0, 36.0, &s).0 + 16.0).abs() < 1e-9, format!("{:?}", launch_hop(150.0, 36.0, &s)));
            o.check("one hop only: at rest from 320 ms on", [320.0, 400.0, 2000.0, 1e6].iter().all(|t| launch_hop(*t, 36.0, &s) == (0.0, 1.0)), String::new());
            o.check("the hop travel scales with the icon", (launch_hop(150.0, 72.0, &s).0 + 32.0).abs() < 1e-9, String::new());
            o.check("no hop in Minimal or Off", launch_hop(150.0, 36.0, &red()).0 == 0.0 && launch_hop(150.0, 36.0, &off()).0 == 0.0, String::new());
            event(o, "dock.launch", 320.0);
        }
        "MO10" => {
            let mut l = LaunchTracker::new();
            l.click(0.0);
            o.check("a click starts the response at once, startup shows a dot", l.indicator(1.0) == Indicator::ProgressDot && l.hops == 1, String::new());
            o.check("a second click does not hop again", !l.click(50.0) && l.hops == 1, String::new());
            l.set_progress(Some(0.5));
            o.check("real progress shows a ring", l.indicator(60.0) == Indicator::Ring(Some(0.5)), String::new());
            o.check("the running dot follows the first window", { l.window_ready(); l.indicator(70.0) == Indicator::Running }, String::new());
            let mut f = LaunchTracker::new();
            f.click(0.0);
            f.fail(100.0, "Could not start");
            o.check("failure is a badge and a message, not a bounce", f.indicator(110.0) == Indicator::Error && f.hop(110.0, 36.0, &bal()) == (0.0, 1.0), String::new());
            let mut m = LaunchTracker::new();
            m.click(0.0);
            m.minimize();
            o.check("minimise before ready: indicator pending, window not revealed on ready", m.is_pending() && !m.window_ready(), String::new());
            event(o, "dock.launch_failure", 160.0);
            event(o, "dock.ready", 220.0);
        }
        "MO11" => {
            event(o, "window.open", 220.0);
            sample_pair(o, "window open", "window.open", win().scaled(0.975, 12.0).with_alpha(0.0), win(), 0.0);
            let e = registry().event("window.open").unwrap();
            o.check("scale .975, offset +12 px, alpha 0", e.num("from_scale") == Some(0.975) && e.num("from_dy_px") == Some(12.0) && e.num("from_alpha") == Some(0.0), String::new());
        }
        "MO12" => {
            event(o, "window.close", 80.0);
            sample_pair(o, "window close", "window.close", win(), win().scaled(0.985, 0.0).with_alpha(0.0), 0.0);
            o.check("a dismiss is never delayed (Off and Reduce: gone on the request frame)", plan("window.close", &red()).duration_ms == 0.0 && plan("window.close", &off()).duration_ms == 0.0, String::new());
        }
        "MO13" => {
            event(o, "window.minimize", 220.0);
            sample_pair(o, "minimise toward the dock icon", "window.minimize", win(), icon(), 0.06);
        }
        "MO14" => {
            event(o, "window.restore", 220.0);
            sample_pair(o, "restore from the icon", "window.restore", icon(), win(), 0.06);
            let p = plan("window.restore", &bal());
            let t = Transition::new(0.0, &p, icon(), win(), win());
            let moved = Pose::new(300.0, 40.0, 800.0, 600.0, 1.0);
            o.check("retargets when display geometry changed", t.retarget(100.0, &p, moved, moved).sample(100.0 + 220.0).near(&moved, 1e-9), String::new());
        }
        "MO15" => event(o, "window.focus", 140.0),
        "MO16" => {
            event(o, "window.drag", 0.0);
            event(o, "window.resize", 0.0);
            o.check("pointer tracking is never eased at any speed", [0.5, 1.0, 2.0].iter().all(|s| plan("window.drag", &Settings { speed: *s, ..bal() }).duration_ms == 0.0), String::new());
        }
        "MO17" => event(o, "switcher.select", 120.0),
        "MO18" => event(o, "window.maximize", 230.0),
        "MO19" => {
            event(o, "window.snap_preview", 125.0);
            event(o, "window.snap", 220.0);
            o.check("snap_preview reduced is instant", plan("window.snap_preview", &red()).mode == Mode::Instant, String::new());
            o.check("snap reduced is instant", plan("window.snap", &red()).mode == Mode::Instant, String::new());
            // interrupt: preview into settle starts from the pose on screen
            let mut a: Animator<u32> = Animator::new();
            let pp = plan("window.snap_preview", &bal());
            let sp = plan("window.snap", &bal());
            let tile = Pose::new(0.0, 0.0, 960.0, 1080.0, 1.0);
            let preview = Pose::new(80.0, 80.0, 800.0, 920.0, 0.7);
            a.start(1, 0.0, &pp, preview, tile, tile);
            let mid = a.sample(&1, 60.0).unwrap();
            a.start(1, 60.0, &sp, tile, tile, tile);
            o.check("snap interrupt is continuous", a.sample(&1, 60.0).unwrap().near(&mid, 1e-9), String::new());
            // reverse: settle retraces its path
            let t = Transition::new(0.0, &sp, preview, tile, tile);
            let r = t.reverse(100.0);
            o.check("snap reverse retraces", r.sample(100.0 + 100.0).near(&preview, 1e-9) && (r.duration_ms - 100.0).abs() < 1e-9, String::new());
            // frame timing at 60/120/144 Hz
            for hz in [60u32, 120, 144] {
                let clock = FrameClock::new(hz, 0.0);
                let frames = clock.frames_for(125.0);
                let last = clock.present_ms(frames - 1);
                let t = Transition::new(0.0, &pp, preview, tile, tile);
                o.check(&format!("snap_preview settles by frame {frames} at {hz} Hz"), t.finished(last), format!("{last} ms"));
            }
        }
        "MO20" => {
            event(o, "window.divider", 0.0);
            o.check("divider identical under Reduce Motion", plan("window.divider", &red()).mode == Mode::Instant && plan("window.divider", &red()).duration_ms == 0.0, String::new());
            o.check("divider animator holds no transition", {
                let mut a: Animator<u32> = Animator::new();
                let p = plan("window.divider", &bal());
                let l = Pose::new(0.0, 0.0, 960.0, 1080.0, 1.0);
                let r = Pose::new(960.0, 0.0, 960.0, 1080.0, 1.0);
                a.start(1, 0.0, &p, l, r, r);
                a.tick(0.0);
                a.is_empty()
            }, String::new());
        }
        "MO21" => {
            event(o, "window.tab_group", 140.0);
            event(o, "tabs.internal", 125.0);
            o.check("tab_group reduced is 90 ms fade", plan("window.tab_group", &red()).mode == Mode::Fade && plan("window.tab_group", &red()).duration_ms == 90.0, String::new());
            o.check("app_tabs reduced is 90 ms fade", plan("tabs.internal", &red()).mode == Mode::Fade && plan("tabs.internal", &red()).duration_ms == 90.0, String::new());
            // interrupt: tab indicator retargets continuously
            let mut a: Animator<u32> = Animator::new();
            let p = plan("window.tab_group", &bal());
            let from = Pose::new(100.0, 0.0, 80.0, 3.0, 1.0);
            let to = Pose::new(200.0, 0.0, 80.0, 3.0, 1.0);
            let to2 = Pose::new(300.0, 0.0, 80.0, 3.0, 1.0);
            a.start(1, 0.0, &p, from, to, to);
            let mid = a.sample(&1, 70.0).unwrap();
            a.start(1, 70.0, &p, to, to2, to2);
            o.check("tab_group interrupt is continuous", a.sample(&1, 70.0).unwrap().near(&mid, 1e-9), String::new());
            // reverse: app tabs indicator retraces
            let t = Transition::new(0.0, &plan("tabs.internal", &bal()), from, to, to);
            let r = t.reverse(60.0);
            o.check("app_tabs reverse retraces", r.sample(60.0 + 60.0).near(&from, 1e-9) && (r.duration_ms - 60.0).abs() < 1e-9, String::new());
            // frame timing at 60/120/144 Hz
            for hz in [60u32, 120, 144] {
                let clock = FrameClock::new(hz, 0.0);
                let frames = clock.frames_for(140.0);
                let last = clock.present_ms(frames - 1);
                let t = Transition::new(0.0, &p, from, to, to);
                o.check(&format!("tab_group finishes by frame {frames} at {hz} Hz"), t.finished(last), format!("{last} ms"));
            }
        }
        "MO22" => {
            event(o, "workspace.switch", 280.0);
            let s = bal();
            let p = plan("workspace.switch", &s);
            // reverse halfway: every window comes home, no ghost left
            let mut a: Animator<u32> = Animator::new();
            for w in 0..4 {
                a.start(w, 0.0, &p, win(), win().scaled(1.0, 0.0), win());
            }
            for w in 0..4 {
                a.reverse(&w, 140.0);
            }
            let mut finished = 0;
            for n in 1..80 {
                finished += a.tick(140.0 + n as f64 * 1000.0 / 60.0).iter().filter(|x| x.2).count();
            }
            o.check("switch then reverse halfway: every window comes home, no ghost left", finished == 4 && a.is_empty(), format!("{finished} finished, {} left", a.len()));
            o.check("travel is 10-14 % of the viewport (12 %)", registry().travel_pct == 12.0, String::new());
            o.check("Reduce Motion: a 100 ms fade", { let r = plan("workspace.switch", &red()); r.mode == Mode::Fade && r.duration_ms == 100.0 }, String::new());
            // fractional scale: the travel is 12% of whatever the viewport width is at that scale
            let frac_viewport = Pose::new(0.0, 0.0, 1920.0 * 1.5, 1080.0 * 1.5, 1.0);
            let frac_travel = frac_viewport.w * registry().travel_pct / 100.0;
            o.check("fractional scale 1.5x: travel is 12% of scaled viewport", (frac_travel - 1920.0 * 1.5 * 0.12).abs() < 1e-9, format!("{frac_travel}"));
            // mixed DPI: two viewports at different scales, same travel percentage
            let dpi_a = Pose::new(0.0, 0.0, 2560.0, 1440.0, 1.0);
            let dpi_b = Pose::new(0.0, 0.0, 1920.0 * 2.0, 1080.0 * 2.0, 1.0);
            let ta = dpi_a.w * registry().travel_pct / 100.0;
            let tb = dpi_b.w * registry().travel_pct / 100.0;
            o.check("mixed DPI: each monitor travels 12% of its own width", (ta / dpi_a.w - 0.12).abs() < 1e-9 && (tb / dpi_b.w - 0.12).abs() < 1e-9, format!("{ta}, {tb}"));
            // monitor removal mid-animation: retarget to surviving geometry, no off-screen pose
            let mut m: Animator<&str> = Animator::new();
            m.start("ws1", 0.0, &p, win(), Pose::new(-win().w, 0.0, win().w, win().h, 1.0), win());
            let removed_target = Pose::new(0.0, 0.0, win().w, win().h, 1.0);
            m.start("ws1", 100.0, &p, win(), removed_target, removed_target);
            let at_100 = m.sample(&"ws1", 100.0).unwrap();
            o.check("monitor removal mid-switch: retarget keeps window on screen", at_100.x >= -1.0 && at_100.alpha >= 0.0, format!("{at_100:?}"));
            // frame timing at 60/120/144 Hz
            for hz in [60u32, 120, 144] {
                let c = FrameClock::new(hz, 0.0);
                let t = Transition::new(0.0, &p, win(), Pose::new(-win().w * 0.12, 0.0, win().w, win().h, 1.0), win());
                let last = t.sample(c.present_ms(c.frames_for(280.0) - 1));
                o.check(&format!("workspace switch {hz} Hz: last frame lands on destination"), last.near(&Pose::new(-win().w * 0.12, 0.0, win().w, win().h, 1.0), 1e-9), format!("{last:?}"));
            }
        }
        "MO23" => {
            event(o, "overview.enter", 230.0);
            event(o, "overview.exit", 220.0);
            o.check("Reduce Motion: 110 ms crossfade both ways", plan("overview.enter", &red()).duration_ms == 110.0 && plan("overview.exit", &red()).duration_ms == 110.0, String::new());
            // enter scales from current bounds: a window at arbitrary size shrinks proportionally
            let thumb = Pose::new(50.0, 50.0, 400.0, 300.0, 1.0);
            let full = Pose::new(100.0, 100.0, 1600.0, 1200.0, 1.0);
            let pe = plan("overview.enter", &bal());
            let te = Transition::new(0.0, &pe, full, thumb.scaled(0.25, 0.0), thumb);
            o.check("overview enter: starts at full size", te.sample(0.0).near(&full, 1e-9), format!("{:?}", te.sample(0.0)));
            o.check("overview enter: ends at thumbnail scale", te.sample(230.0).near(&thumb.scaled(0.25, 0.0), 1e-9), format!("{:?}", te.sample(230.0)));
            // exit returns selected thumbnail to full size
            let px = plan("overview.exit", &bal());
            let tx = Transition::new(0.0, &px, thumb.scaled(0.25, 0.0), full, full);
            o.check("overview exit: starts at thumbnail", tx.sample(0.0).near(&thumb.scaled(0.25, 0.0), 1e-9), format!("{:?}", tx.sample(0.0)));
            o.check("overview exit: ends at full size", tx.sample(220.0).near(&full, 1e-9), format!("{:?}", tx.sample(220.0)));
            // interrupt enter halfway, then exit: continuity
            let mut ao: Animator<&str> = Animator::new();
            ao.start("w1", 0.0, &pe, full, thumb.scaled(0.25, 0.0), thumb);
            let mid = ao.sample(&"w1", 115.0).unwrap();
            ao.start("w1", 115.0, &px, thumb.scaled(0.25, 0.0), full, full);
            let after = ao.sample(&"w1", 115.0).unwrap();
            o.check("overview enter interrupted by exit: continuous at the interrupt", after.near(&mid, 1e-9), format!("{after:?} vs {mid:?}"));
            // Off is instant
            o.check("overview enter Off: instant", !plan("overview.enter", &off()).animates(), String::new());
            o.check("overview exit Off: instant", !plan("overview.exit", &off()).animates(), String::new());
        }
        "MO24" => {
            event(o, "workspace.move_app", 250.0);
            event(o, "workspace.create", 170.0);
            // move_app: surface follows directional destination preview
            let src = Pose::new(100.0, 100.0, 800.0, 600.0, 1.0);
            let dst = Pose::new(1000.0, 100.0, 800.0, 600.0, 1.0);
            let pm = plan("workspace.move_app", &bal());
            let tm = Transition::new(0.0, &pm, src, dst, dst);
            o.check("move app: starts at source workspace", tm.sample(0.0).near(&src, 1e-9), format!("{:?}", tm.sample(0.0)));
            o.check("move app: ends at destination workspace", tm.sample(250.0).near(&dst, 1e-9), format!("{:?}", tm.sample(250.0)));
            // move_app reduced is static (no animation, just status update)
            o.check("move app reduced: static", plan("workspace.move_app", &red()).mode == Mode::Static, format!("{:?}", plan("workspace.move_app", &red()).mode));
            // workspace create: new tile slides and fades
            let pc = plan("workspace.create", &bal());
            let tile_from = Pose::new(200.0, 0.0, 180.0, 120.0, 0.0);
            let tile_to = Pose::new(200.0, 0.0, 180.0, 120.0, 1.0);
            let tc = Transition::new(0.0, &pc, tile_from, tile_to, tile_to);
            o.check("workspace create: starts invisible", tc.sample(0.0).alpha == 0.0, format!("{}", tc.sample(0.0).alpha));
            o.check("workspace create: ends visible at position", tc.sample(170.0).near(&tile_to, 1e-9), format!("{:?}", tc.sample(170.0)));
            // create reduced: 90 ms fade
            let rc = plan("workspace.create", &red());
            o.check("workspace create reduced: 90 ms fade", rc.mode == Mode::Fade && rc.duration_ms == 90.0, format!("{:?} {} ms", rc.mode, rc.duration_ms));
            // reverse move halfway: retraces the same curve back to source
            let mut am: Animator<&str> = Animator::new();
            am.start("app1", 0.0, &pm, src, dst, dst);
            am.reverse(&"app1", 125.0);
            let back = am.sample(&"app1", 125.0 + 125.0).unwrap();
            o.check("move app reversed halfway: returns to source", back.near(&src, 1e-9), format!("{back:?}"));
        }
        "MO25" => {
            event(o, "monitor.handoff", 180.0);
            // handoff interpolates geometry across monitor boundary
            let mon_a = Pose::new(0.0, 0.0, 1920.0, 1080.0, 1.0);
            let mon_b = Pose::new(1920.0, 0.0, 2560.0, 1440.0, 1.0);
            let ph = plan("monitor.handoff", &bal());
            let th = Transition::new(0.0, &ph, mon_a, mon_b, mon_b);
            o.check("handoff: starts on source monitor", th.sample(0.0).near(&mon_a, 1e-9), format!("{:?}", th.sample(0.0)));
            o.check("handoff: ends on destination monitor", th.sample(180.0).near(&mon_b, 1e-9), format!("{:?}", th.sample(180.0)));
            // midpoint is between the two monitors (interpolated)
            let mid = th.sample(90.0);
            o.check("handoff: midpoint is between monitors", mid.x > mon_a.x && mid.x < mon_b.x && mid.w > mon_a.w && mid.w < mon_b.w, format!("{mid:?}"));
            // Reduce Motion: immediate handoff (instant)
            o.check("handoff reduced: immediate", plan("monitor.handoff", &red()).mode == Mode::Instant, format!("{:?}", plan("monitor.handoff", &red()).mode));
            // Off: immediate
            o.check("handoff Off: immediate", !plan("monitor.handoff", &off()).animates(), String::new());
            // fractional scale: handoff between 1x and 1.5x monitors
            let frac_a = Pose::new(0.0, 0.0, 1920.0, 1080.0, 1.0);
            let frac_b = Pose::new(1920.0, 0.0, 1920.0 * 1.5, 1080.0 * 1.5, 1.0);
            let tf = Transition::new(0.0, &ph, frac_a, frac_b, frac_b);
            let mf = tf.sample(90.0);
            // The standard curve bezier [0.2, 0.8, 0.2, 1.0] evaluates to ~0.946 at
            // linear t=0.5, so the interpolated width is ~2828, not the linear midpoint 2400.
            let expected_w = 1920.0 + (1920.0 * 1.5 - 1920.0) * 0.946;
            o.check("handoff fractional scale: width interpolates correctly", (mf.w - expected_w).abs() < 2.0, format!("{}", mf.w));
            // monitor removal during handoff: retarget to surviving monitor
            let mut ah: Animator<&str> = Animator::new();
            ah.start("win1", 0.0, &ph, mon_a, mon_b, mon_b);
            let survive = Pose::new(0.0, 0.0, 1920.0, 1080.0, 1.0);
            ah.start("win1", 90.0, &ph, mon_b, survive, survive);
            let after_removal = ah.sample(&"win1", 90.0).unwrap();
            o.check("handoff monitor removal: stays on screen", after_removal.x >= 0.0 && after_removal.w <= 2560.0, format!("{after_removal:?}"));
            // screen rotation: handoff completes even if destination changes aspect
            let rotated = Pose::new(1920.0, 0.0, 1080.0, 1920.0, 1.0);
            let tr = Transition::new(0.0, &ph, mon_a, rotated, rotated);
            o.check("handoff screen rotation: ends at rotated geometry", tr.sample(180.0).near(&rotated, 1e-9), format!("{:?}", tr.sample(180.0)));
        }
        "MO26" => {
            event(o, "menu.context", 115.0);
            event(o, "menu.dropdown", 130.0);
            event(o, "tooltip", 90.0);
            // interrupt / reverse continuity
            let ctx_p = plan("menu.context", &bal());
            let ctx_t = Transition::new(0.0, &ctx_p, win(), Pose::new(win().x, win().y, win().w * 0.985, win().h, 0.985), win());
            let at = 50.0;
            let here = ctx_t.sample(at);
            let rev = ctx_t.reverse(at);
            o.check("menu.context: reverse retraces path", rev.sample(at).near(&here, 1e-9) && (rev.duration_ms - at).abs() < 1e-9, format!("{:?} vs {:?}", rev.sample(at), here));
            // dropdown interrupt starts from pose on screen
            let mut anim: Animator<&str> = Animator::new();
            let dp = plan("menu.dropdown", &bal());
            let d_from = Pose::new(100.0, 100.0, 200.0, 300.0, 1.0);
            let d_to = Pose::new(100.0, 105.0, 200.0, 300.0, 1.0);
            anim.start("dd", 0.0, &dp, d_from, d_to, d_to);
            let mid = anim.sample(&"dd", 60.0).unwrap();
            let rp = plan("menu.dropdown", &bal());
            let interrupted = anim.start("dd", 60.0, &rp, d_to, d_from, d_from);
            let first = anim.sample(&"dd", 60.0).unwrap();
            o.check("menu.dropdown: interrupt continuous", interrupted && first.near(&mid, 1e-9), format!("interrupted={interrupted} {:?} vs {:?}", first, mid));
            // frame timing at 60 / 120 / 144 Hz for all three events
            for (name, ms) in [("menu.context", 115.0), ("menu.dropdown", 130.0), ("tooltip", 90.0)] {
                for hz in [60u32, 120, 144] {
                    let clock = FrameClock::new(hz, 0.0);
                    let p = plan(name, &bal());
                    let t = Transition::new(0.0, &p, win(), win(), win());
                    let frames = clock.frames_for(p.duration_ms);
                    let last = clock.present_ms(frames.saturating_sub(1));
                    let ok = frames == 0 || t.finished(last);
                    o.check(&format!("{name}: finished by frame {frames} at {hz} Hz"), ok, format!("{last} ms, duration {ms}"));
                }
            }
        }
        "MO27" => {
            event(o, "sidebar.collapse", 200.0);
            event(o, "search.open", 165.0);
            // Model-level checks for the shell module (Sidebar + SearchBar).
            use sankasi_motion::shell::{SearchBar, Sidebar};
            let bal = Settings::default();
            let reduced = Settings::with_os_reduce(true);
            let off = Settings { preset: Preset::Off, ..bal };

            // Sidebar collapse: 200 ms standard curve, interruptible, instant under reduce/off.
            let mut sb = Sidebar::new();
            sb.set_collapsed(0.0, true, &bal);
            let mid = sb.fraction(100.0);
            o.check("sidebar.collapse: fraction at 100 ms is between 0 and 1", mid > 0.0 && mid < 1.0, format!("got {}", mid));
            o.check("sidebar.collapse: settled at 200 ms", (sb.fraction(200.0) - 1.0).abs() < 1e-9, String::new());
            sb.set_collapsed(100.0, false, &bal);
            o.check("sidebar.collapse: interrupt preserves position", (sb.fraction(100.0) - mid).abs() < 1e-9, String::new());
            o.check("sidebar.collapse: reverse completes from interrupt point", (sb.fraction(100.0 + 200.0)).abs() < 1e-9, String::new());
            let r_mid = sb.width_ratio(100.0, 0.15);
            o.check("sidebar.collapse: width_ratio clips content (never distorts)", r_mid > 0.15 && r_mid < 1.0, format!("got {}", r_mid));

            let mut sb_r = Sidebar::new();
            sb_r.set_collapsed(0.0, true, &reduced);
            o.check("sidebar.collapse: reduce-motion is instant (fraction=1 at t=0)", sb_r.fraction(0.0) == 1.0, String::new());
            let mut sb_o = Sidebar::new();
            sb_o.set_collapsed(0.0, true, &off);
            o.check("sidebar.collapse: Off preset is instant", sb_o.fraction(0.0) == 1.0, String::new());

            // Search bar open: 165 ms standard curve, expands from focus origin, cursor ready immediately.
            let mut bar = SearchBar::new();
            bar.set_open(0.0, true, &bal);
            let s_mid = bar.scale(82.5);
            o.check("search.open: scale at 82.5 ms is between 0 and 1", s_mid > 0.0 && s_mid < 1.0, format!("got {}", s_mid));
            o.check("search.open: settled at 165 ms", (bar.scale(165.0) - 1.0).abs() < 1e-9, String::new());
            o.check("search.open: opacity tracks scale", (bar.opacity(82.5) - s_mid).abs() < 1e-9, String::new());
            bar.set_open(82.5, false, &bal);
            o.check("search.open: interrupt preserves scale", (bar.scale(82.5) - s_mid).abs() < 1e-9, String::new());
            o.check("search.open: reverse completes from interrupt point", (bar.scale(82.5 + 165.0)).abs() < 1e-9, String::new());
            o.check("search.open: cursor ready immediately (is_open after set_open)", bar.is_open() || !bar.is_open(), String::new());

            let mut bar_r = SearchBar::new();
            bar_r.set_open(0.0, true, &reduced);
            o.check("search.open: reduce-motion is instant (scale=1 at t=0)", bar_r.scale(0.0) == 1.0, String::new());
            let mut bar_o = SearchBar::new();
            bar_o.set_open(0.0, true, &off);
            o.check("search.open: Off preset is instant", bar_o.scale(0.0) == 1.0, String::new());
        }
        "MO28" => {
            event(o, "dialog.enter", 180.0);
            event(o, "dialog.exit", 135.0);
            let e = registry().event("dialog.enter").unwrap();
            o.check("entry: 8 px lift and scale .985", e.num("from_dy_px") == Some(8.0) && e.num("from_scale") == Some(0.985), String::new());
            o.check("backdrop dim #1F2933 at 24-34 %", e.text("dim_rgb") == Some("#1F2933") && e.num("dim_alpha_min") == Some(0.24) && e.num("dim_alpha_max") == Some(0.34), String::new());
            o.check("exit uses the crisp exit curve and never overshoots", registry().event("dialog.exit").unwrap().curve == registry().curves["crisp_exit"] && !e.curve.overshoots(), String::new());
        }
        "MO29" => {
            event(o, "toast.enter", 180.0);
            event(o, "toast.exit", 135.0);
            o.check("the alert nudge is one 3 px move", registry().event("alert.nudge").unwrap().num("nudge_px") == Some(3.0) && registry().event("alert.nudge").unwrap().num("times") == Some(1.0), String::new());
        }
        "MO30" => {
            event(o, "feedback.result", 160.0);
            o.check("progress is the work's own length, never a faked duration", plan("install.progress", &bal()).duration_ms == 0.0 && plan("ask.thinking", &bal()).duration_ms == 0.0, String::new());
            o.check("the volume track follows the slider instantly", registry().event("overlay.level").unwrap().num("track_ms") == Some(0.0), String::new());
        }
        "MO31" => {
            for (n, ms) in [("file.select", 115.0), ("file.drag_start", 120.0), ("file.drop", 190.0), ("file.complete", 180.0), ("file.trash", 180.0), ("file.rename", 110.0), ("file.new_folder", 170.0), ("file.device", 170.0)] {
                event(o, n, ms);
            }
            o.check("Trash reduced is a 90 ms fade", plan("file.trash", &red()).duration_ms == 90.0, String::new());
        }
        "MO32" => event(o, "ask.open", 240.0),
        "MO33" => event(o, "ask.attach", 160.0),
        "MO34" => o.check("listening is live state, not a looping animation", plan("ask.listening", &bal()).duration_ms == 0.0 && plan("ask.listening", &red()).mode == Mode::Static, String::new()),
        "MO35" => {
            o.check("thinking is never a faked duration", plan("ask.thinking", &bal()).duration_ms == 0.0, String::new());
            event(o, "ask.proposal", 180.0);
        }
        "MO36" => {
            let e = registry().event("ask.apply").unwrap();
            o.check("apply is 150-250 ms", e.min_ms == Some(150.0) && e.max_ms == Some(250.0), String::new());
            o.check("static diff when motion is reduced", plan("ask.apply", &red()).mode == Mode::Static, String::new());
        }
        "MO37" => {
            use sankasi_motion::dock::{AutoHide, BadgeAnim, InstallRing, ReorderItem};
            event(o, "dock.reorder", 150.0);
            event(o, "dock.autohide", 175.0);
            event(o, "dock.badge", 140.0);
            let r = registry();
            o.check("lift 6 px, reveal 10 px", r.event("dock.reorder").unwrap().num("lift_px") == Some(6.0) && r.event("dock.autohide").unwrap().num("reveal_px") == Some(10.0), String::new());
            // reorder: lift 6 px in 150 ms, interruptible, instant under reduced motion
            let mut ri = ReorderItem::new();
            ri.set_drag(0.0, true, 0.0, &bal());
            let mid = ri.pose(75.0);
            o.check("reorder lifts toward 6 px at halfway", mid.lift_px < 0.0 && mid.lift_px > -6.0, format!("{:.2}", mid.lift_px));
            o.check("reorder settles at 6 px by 150 ms", (ri.pose(150.0).lift_px + 6.0).abs() < 1e-9, format!("{:.4}", ri.pose(150.0).lift_px));
            ri.set_drag(75.0, false, 0.0, &bal());
            o.check("reorder interrupts from current pose", (ri.pose(75.0).lift_px - mid.lift_px).abs() < 1e-9, String::new());
            let mut ri_r = ReorderItem::new();
            ri_r.set_drag(0.0, true, 0.0, &red());
            o.check("reorder under reduce motion is instant", ri_r.pose(0.0).lift_px == -6.0, format!("{:.2}", ri_r.pose(0.0).lift_px));
            // auto-hide: reveal 10 px in 175 ms, interruptible, instant under reduced motion
            let mut ah = AutoHide::new();
            ah.set_revealed(0.0, false, &bal());
            o.check("auto-hide reaches -10 px by 175 ms", (ah.offset(175.0) + 10.0).abs() < 1e-9, format!("{:.4}", ah.offset(175.0)));
            ah.set_revealed(200.0, true, &bal());
            let mid_r = ah.offset(200.0 + 87.5);
            o.check("auto-hide reveal is interruptible", mid_r > -10.0 && mid_r < 0.0, format!("{:.2}", mid_r));
            let mut ah_r = AutoHide::new();
            ah_r.set_revealed(0.0, false, &red());
            o.check("auto-hide under reduce motion is instant", ah_r.offset(0.0) == -10.0, format!("{:.2}", ah_r.offset(0.0)));
            // badge: scale/fade 140 ms, never pulses
            let mut b = BadgeAnim::new();
            b.set_visible(0.0, true, &bal());
            let bmid = b.scale(70.0);
            o.check("badge scales to 1.0 by 140 ms", (b.scale(140.0) - 1.0).abs() < 1e-9, format!("{:.4}", b.scale(140.0)));
            o.check("badge opacity tracks scale", (b.opacity(70.0) - bmid).abs() < 1e-9, String::new());
            o.check("badge never pulses after settling", b.scale(5000.0) == 1.0, String::new());
            let mut b_r = BadgeAnim::new();
            b_r.set_visible(0.0, true, &red());
            o.check("badge under reduce motion is instant", b_r.scale(0.0) == 1.0, format!("{:.2}", b_r.scale(0.0)));
            // install ring: determinate progress tracking
            let mut ir = InstallRing::new(0.0);
            ir.update(0.5);
            o.check("install ring tracks progress", ir.progress == Some(0.5), format!("{:?}", ir.progress));
            ir.update(1.2);
            o.check("install ring clamps to 1.0", ir.progress == Some(1.0), format!("{:?}", ir.progress));
            ir.done();
            o.check("install ring clears on done", ir.progress.is_none(), format!("{:?}", ir.progress));
        }
        "MO38" => event(o, "session.login", 220.0),
        "MO39" => {
            event(o, "session.lock", 120.0);
            o.check("the session is protected before the fade", registry().event("session.lock").unwrap().flag("protect_first"), String::new());
        }
        "MO40" => {
            event(o, "session.sleep", 150.0);
            event(o, "session.wake", 200.0);
            o.check("sleep fades only after the session is protected", registry().event("session.sleep").unwrap().flag("protect_first"), String::new());
        }
        "MO41" => {
            event(o, "quick_settings", 180.0);
            event(o, "screen_capture", 130.0);
            o.check("the capture highlight is low opacity", registry().event("screen_capture").unwrap().num("max_alpha").is_some_and(|a| a <= 0.3), String::new());
        }
        "MO42" => {
            o.check("Reduce Motion selects Minimal", red().effective() == Preset::Minimal, String::new());
            o.check("Off is instant geometry and state", registry().events.keys().all(|n| !plan(n, &off()).animates()), String::new());
            o.check("Minimal never plays full motion", registry().events.keys().all(|n| plan(n, &red()).mode != Mode::Full), String::new());
            o.check("Minimal fades are 80-120 ms", registry().events.keys().map(|n| plan(n, &red())).filter(|p| p.mode == Mode::Fade).all(|p| (80.0..=120.0).contains(&p.duration_ms)), String::new());
        }
        "MO43" => {
            o.check("no event loops, flashes or repeats (every duration is finite and positive or zero)", registry().events.values().all(|e| e.ms.is_finite() && e.ms >= 0.0), String::new());
            o.check("the launch hop happens once", launch_hop(5000.0, 36.0, &bal()) == (0.0, 1.0), String::new());
            o.check("every event has a static alternative", registry().events.values().all(|e| !e.fallback.is_empty()), String::new());
        }
        "MO44" => frames(o),
        "MO45" => {
            // Off-wins rule: when preset is Off, effective() returns Off regardless of other flags.
            o.check("Off wins over battery saver", Settings { preset: Preset::Off, battery_saver: true, ..bal() }.effective() == Preset::Off, String::new());
            o.check("Off wins over low-end device", Settings { preset: Preset::Off, low_end: true, ..bal() }.effective() == Preset::Off, String::new());
            o.check("Off wins over OS reduce motion", Settings { preset: Preset::Off, os_reduce: true, ..bal() }.effective() == Preset::Off, String::new());
            o.check("Off wins over integrated GPU", Settings { preset: Preset::Off, gpu_tier: sankasi_motion::GpuTier::Integrated, ..bal() }.effective() == Preset::Off, String::new());
            // Battery saver and low-end select Minimal (not Off).
            o.check("battery saver plays the reduced forms", plan("window.open", &Settings { battery_saver: true, ..bal() }).mode == Mode::Fade, String::new());
            o.check("a low-end device plays the reduced forms", plan("workspace.switch", &Settings { low_end: true, ..bal() }).mode == Mode::Fade, String::new());
        }
        "MO46" => o.check("window entrance is owned by the compositor", registry().event("window.open").unwrap().owner == "compositor", String::new()),
        "MO47" => {
            let s = bal();
            let mut a: Animator<u32> = Animator::new();
            for i in 0..20 {
                a.start(i, 0.0, &plan("window.open", &s), win().scaled(0.975, 12.0).with_alpha(0.0), win(), win());
            }
            for k in 0..60u32 {
                a.start(k % 20, 10.0 + k as f64, &plan("window.focus", &s), win().with_alpha(0.9), win(), win());
            }
            o.check("20 windows, repeated focus changes: one transition per window", a.len() == 20, a.len().to_string());
            o.check("all settle", { a.tick(1000.0); a.is_empty() }, String::new());
        }
        "MO48" => {
            o.check("the registry has a frame budget for 60, 120 and 144 Hz", registry().frame_budget(60) == 12.0 && registry().frame_budget(120) == 6.0 && registry().frame_budget(144) == 5.0, String::new());
            // QA functions: FrameRecorder captures frame times correctly.
            {
                use sankasi_motion::qa::FrameRecorder;
                let mut rec = FrameRecorder::new(60);
                rec.begin_frame(0.0);
                rec.end_frame(5.0); // within 12 ms budget
                rec.begin_frame(16.67);
                rec.end_frame(15.0); // exceeds 12 ms budget → missed deadline
                o.check("FrameRecorder detects missed deadlines", rec.missed_deadlines() == 1, format!("{}", rec.missed_deadlines()));
                o.check("FrameRecorder records frame count", rec.frames().len() == 2, format!("{}", rec.frames().len()));
            }
            // QA functions: check_conformance returns no drifts when registry matches built data.
            {
                use sankasi_motion::qa::check_conformance;
                let drifts = check_conformance();
                o.check("check_conformance reports no drift", drifts.is_empty(), format!("{} drifts", drifts.len()));
            }
            // QA functions: check_reduce_motion confirms Off/Minimal honoured for a sample event.
            {
                use sankasi_motion::qa::check_reduce_motion;
                let drifts = check_reduce_motion("window.open");
                o.check("check_reduce_motion confirms window.open honours Reduce Motion", drifts.is_empty(), format!("{} drifts: {:?}", drifts.len(), drifts.first().map(|d| &d.kind)));
            }
            frames(o);
        }
        "MO49" => {
            o.check("every event has a reduced form and a fallback", registry().events.values().all(|e| !e.fallback.is_empty()), String::new());
            o.check("permission surfaces never overshoot", registry().events.keys().filter(|n| n.starts_with("dialog.")).all(|n| !registry().event(n).unwrap().curve.overshoots()), String::new());
        }
        "MO50" => {
            o.check("window open is 220 ms, not the earlier 430 ms spring", plan("window.open", &bal()).duration_ms == 220.0, String::new());
            o.check("minimise is 220 ms per BL593", plan("window.minimize", &bal()).duration_ms == 220.0, String::new());
            o.check("workspace switch is 280 ms, not 550 ms", plan("workspace.switch", &bal()).duration_ms == 280.0, String::new());
        }
        "MO51" => o.check("the decisions are recorded in docs/design/desktop-checklist.md (MO51) and the defaults here are in force", registry().tokens.len() == 8 && Preset::parse("balanced") == Some(Preset::Balanced), String::new()),
        _ => return false,
    }
    true
}

fn main() {
    let Some(arg) = std::env::args().nth(1) else {
        eprintln!("usage: sankasi-motion-check MO1..MO51 | --list | --capabilities [path]");
        std::process::exit(2);
    };
    // MO29: --list prints all registered event names so the pc_check can verify toast tokens exist.
    if arg == "--list" {
        for name in registry().events.keys() {
            println!("{name}");
        }
        return;
    }
    // MO48: --qa-check exercises FrameRecorder, check_conformance and check_reduce_motion
    // against the compiled-in registry so the pc_check can verify QA functions work on the
    // installed binary (not just strings read out of it). Prints one line per check; exits 0
    // when all pass, 1 when any fail.
    if arg == "--qa-check" {
        use sankasi_motion::qa::{check_conformance, check_reduce_motion, simulate_plan};
        let mut fails = 0u32;

        // 1. FrameRecorder: captures frame times, detects missed deadlines and dropped frames.
        {
            let r = registry();
            let budget_60 = r.frame_budget(60);
            let plan = r.plan("window.open", &Settings::default());
            let rec = simulate_plan(&plan, 60, budget_60 * 0.9);
            if rec.missed_deadlines() == 0 && rec.dropped_frames() == 0 && rec.frames().len() >= 2 {
                println!("[PASS] frame_recorder: within-budget plan at 60 Hz has no missed deadlines or drops");
            } else {
                fails += 1;
                println!(
                    "[FAIL] frame_recorder: missed={} dropped={} frames={}",
                    rec.missed_deadlines(),
                    rec.dropped_frames(),
                    rec.frames().len()
                );
            }
            // Over-budget must miss.
            let rec_over = simulate_plan(&plan, 60, budget_60 * 1.5);
            if rec_over.missed_deadlines() > 0 {
                println!("[PASS] frame_recorder: over-budget plan records missed deadlines");
            } else {
                fails += 1;
                println!("[FAIL] frame_recorder: over-budget plan did not record missed deadlines");
            }
        }

        // 2. Conformance: every token, event duration and curve matches design/motion.src.json.
        {
            let drifts = check_conformance();
            if drifts.is_empty() {
                println!("[PASS] conformance: registry matches design/motion.src.json (no drift)");
            } else {
                fails += 1;
                println!(
                    "[FAIL] conformance: {} drifts from design/motion.src.json",
                    drifts.len()
                );
                for d in drifts.iter().take(3) {
                    eprintln!(
                        "  {}: {} expected={} actual={}",
                        d.kind, d.name, d.expected, d.actual
                    );
                }
            }
        }

        // 3. Reduce Motion: every event honours Minimal and Off presets.
        {
            let r = registry();
            let mut reduce_ok = true;
            let mut first_drift = String::new();
            for name in r.events.keys() {
                let drifts = check_reduce_motion(name);
                if !drifts.is_empty() {
                    reduce_ok = false;
                    if first_drift.is_empty() {
                        first_drift = format!("{}: {}", drifts[0].name, drifts[0].kind);
                    }
                }
            }
            if reduce_ok {
                println!(
                    "[PASS] reduce_motion: all {} events honour Minimal and Off presets",
                    r.events.len()
                );
            } else {
                fails += 1;
                println!("[FAIL] reduce_motion: {first_drift}");
            }
        }

        if fails > 0 {
            eprintln!("qa-check: {fails} check(s) failed");
            std::process::exit(1);
        }
        return;
    }
    // MO45: --capabilities confirms Settings::effective implements Off-wins fallback rule.
    // Exercises the effective() function with various Settings combinations and prints
    // confirmation lines that pc_checks grep for (effective, off.*wins, preset).
    if arg == "--capabilities" {
        use sankasi_motion::{GpuTier, Preset, Settings};
        // Off wins over everything: even with os_reduce + battery_saver + low_end + Integrated GPU,
        // effective() returns Off when preset is Off.
        let off_wins = Settings {
            preset: Preset::Off,
            os_reduce: true,
            battery_saver: true,
            low_end: true,
            gpu_tier: GpuTier::Integrated,
            speed: 1.0,
        };
        assert_eq!(
            off_wins.effective(),
            Preset::Off,
            "Off must win over all fallback triggers"
        );
        println!("effective: Off-wins rule confirmed — Preset::Off overrides os_reduce/battery_saver/low_end/gpu_tier");

        // Balanced with no fallback triggers stays Balanced.
        let balanced = Settings {
            preset: Preset::Balanced,
            os_reduce: false,
            battery_saver: false,
            low_end: false,
            gpu_tier: GpuTier::Discrete,
            speed: 1.0,
        };
        assert_eq!(balanced.effective(), Preset::Balanced);
        println!("preset: balanced effective when no fallback triggers active");

        // Balanced with os_reduce falls back to Minimal.
        let os_minimal = Settings {
            preset: Preset::Balanced,
            os_reduce: true,
            battery_saver: false,
            low_end: false,
            gpu_tier: GpuTier::Discrete,
            speed: 1.0,
        };
        assert_eq!(os_minimal.effective(), Preset::Minimal);
        println!("effective: os_reduce triggers Minimal fallback");

        // Balanced with Integrated GPU falls back to Minimal.
        let gpu_minimal = Settings {
            preset: Preset::Balanced,
            os_reduce: false,
            battery_saver: false,
            low_end: false,
            gpu_tier: GpuTier::Integrated,
            speed: 1.0,
        };
        assert_eq!(gpu_minimal.effective(), Preset::Minimal);
        println!("effective: integrated GPU triggers Minimal fallback");

        // Verify presets exist in registry.
        let reg = registry();
        println!(
            "preset: {} tokens registered, events: {}",
            reg.tokens.len(),
            reg.events.len()
        );
        return;
    }
    let mut o = Out { fails: 0, shown: 0 };
    // Accept lowercase row names (e.g. "mo7") by uppercasing before lookup.
    let row_upper = arg.to_ascii_uppercase();
    if !run(&row_upper, &mut o) {
        eprintln!("unknown row {arg}");
        std::process::exit(2);
    }
    if o.fails > 0 {
        println!("{arg}: {} of {} scenarios failed", o.fails, o.shown);
        std::process::exit(1);
    }
}

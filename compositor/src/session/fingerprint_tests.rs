//! BL3507: the fingerprint on the lock screen. The state machine runs on a clock of its own (an `Instant` plus a duration); the reader side is
//! tested with the real `FprintBackend` on `FakeFprint` (the fake fprintd client: the test machine has no fingerprint reader; the real client against a fake
//! fprintd service is tested in crates/sankasi-fprint/tests); the lock path through the real `LockScreenController` and `lifecycle_step`; and the
//! drawing through the real `lock_frame`, measured against docs/design/fingerprint-biometrics.md section 1.
use super::*;
use crate::session::lock_screen::{lifecycle_step, LockScreenController};
use crate::session::smartcard::{CardEvent, CardUi};
use crate::state::{CompositorState, OutputConfig, SessionLockState};
use sankasi_fprint::{FakeFprint, Reader, VerifyEvent};
use std::sync::Mutex;

fn at(base: Instant, ms: u64) -> Instant {
    base + Duration::from_millis(ms)
}

static ENV: Mutex<()> = Mutex::new(());

/// Holds the lock of the tests that use the config directory, which is handed to sankasi-fprint by injection (no environment variable).
struct Guard(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>, #[allow(dead_code)] tempfile::TempDir);

impl Drop for Guard {
    fn drop(&mut self) {
        sankasi_fprint::set_config_dir_override(None);
    }
}

fn env_guard() -> Guard {
    let g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tempfile::tempdir().unwrap();
    sankasi_fprint::set_config_dir_override(Some(d.path().to_path_buf()));
    Guard(g, d)
}

fn ui(present: bool, enrolled: bool, unlock: bool, t: Instant) -> FpUi {
    let mut u = FpUi::default();
    u.apply(&FpEvent::Reader { present, enrolled, unlock }, t);
    u
}

#[test]
fn bl3507_the_five_states_follow_the_reader_the_prints_and_the_sensor() {
    let t = Instant::now();
    assert!(!FpUi::default().visible(), "nothing is drawn before the first probe has answered");
    let mut u = ui(false, false, true, t);
    assert_eq!(u.state, FpState::NoReader);
    assert!(u.visible());
    assert_eq!(u.crossfade(at(t, 10), false), 1.0, "the first picture is not a change: no fade from nothing");
    u.apply(&FpEvent::Reader { present: true, enrolled: false, unlock: true }, at(t, 100));
    assert_eq!(u.state, FpState::NotEnrolled, "a reader plugged in");
    u.apply(&FpEvent::Reader { present: true, enrolled: true, unlock: true }, at(t, 200));
    assert_eq!(u.state, FpState::Listening, "the first print enrolled in Settings");
    u.apply(&FpEvent::NoMatch, at(t, 300));
    assert_eq!(u.state, FpState::Failed);
    // the probe says nothing new while the no-match is on screen: it stays until the sensor listens again
    u.apply(&FpEvent::Reader { present: true, enrolled: true, unlock: true }, at(t, 400));
    assert_eq!(u.state, FpState::Failed);
    u.apply(&FpEvent::Ready, at(t, 500));
    assert_eq!(u.state, FpState::Listening, "retry ready");
    u.apply(&FpEvent::Match, at(t, 600));
    assert_eq!(u.state, FpState::Accepted);
    // the reader unplugged: back to no reader at once
    u.apply(&FpEvent::Reader { present: false, enrolled: false, unlock: true }, at(t, 700));
    assert_eq!(u.state, FpState::NoReader);
}

#[test]
fn bl3507_each_state_has_its_tooltip_and_colour() {
    use crate::shell::lock_fingerprint_paint::colour;
    let words: Vec<&str> = [FpState::NoReader, FpState::NotEnrolled, FpState::Listening, FpState::Failed, FpState::Accepted].iter().map(|s| s.tooltip()).collect();
    assert_eq!(words, ["No fingerprint reader detected", "Enroll fingerprint in Settings", "Touch to unlock", "Not recognized. Try again.", "Authenticated"]);
    assert_eq!(colour(FpState::NoReader), [0x9A, 0xA3, 0xAD]);
    assert_eq!(colour(FpState::NotEnrolled), [0xC8, 0xCC, 0xD2], "text_secondary_on_glass, dark");
    assert_eq!(colour(FpState::Listening), [0x35, 0x69, 0xBD], "accent");
    assert_eq!(colour(FpState::Failed), [0xD9, 0x4F, 0x4F], "danger, dark");
    assert_eq!(colour(FpState::Accepted), [0x35, 0x69, 0xBD]);
}

#[test]
fn bl3507_a_state_change_cross_fades_over_fast_140_ms_and_a_match_holds_400_ms() {
    let t = Instant::now();
    let mut u = ui(true, true, true, t);
    u.apply(&FpEvent::NoMatch, at(t, 1000));
    assert_eq!(u.crossfade(at(t, 1000), false), 0.0);
    assert!((u.crossfade(at(t, 1070), false) - 0.5).abs() < 0.01, "halfway at 70 ms");
    assert_eq!(u.crossfade(at(t, 1140), false), 1.0);
    assert_eq!(u.crossfade(at(t, 1010), true), 1.0, "Reduce motion: at once");
    assert!(u.animating(at(t, 1100), false) && !u.animating(at(t, 1200), false));
    u.apply(&FpEvent::Ready, at(t, 2000));
    u.apply(&FpEvent::Match, at(t, 3000));
    assert!(!u.unlock_due(at(t, 3399)));
    assert!(u.unlock_due(at(t, 3400)), "400 ms hold, as the smart card's");
    assert!(u.animating(at(t, 3300), true), "the hold keeps the frame coming");
}

#[test]
fn bl3507_the_tooltip_waits_400_ms_arrives_in_140_and_leaves_in_80() {
    let t = Instant::now();
    let mut u = ui(true, false, true, t);
    assert!(u.set_hover(true, t, false));
    assert!(!u.set_hover(true, at(t, 5), false), "no change, no redraw");
    assert_eq!(u.tooltip_alpha(at(t, 399), false), 0.0, "nothing for the first 400 ms");
    assert!((u.tooltip_alpha(at(t, 470), false) - 0.5).abs() < 0.01);
    assert_eq!(u.tooltip_alpha(at(t, 540), false), 1.0);
    assert!(u.tooltip_visible(at(t, 450), false));
    assert!(u.set_hover(false, at(t, 1000), false));
    assert!((u.tooltip_alpha(at(t, 1040), false) - 0.5).abs() < 0.01, "out over instant (80 ms)");
    assert_eq!(u.tooltip_alpha(at(t, 1080), false), 0.0);
    // under Reduce motion it is there at 400 ms and gone at once
    let mut r = ui(true, false, true, t);
    r.set_hover(true, t, true);
    assert_eq!(r.tooltip_alpha(at(t, 400), true), 1.0);
    r.set_hover(false, at(t, 500), true);
    assert_eq!(r.tooltip_alpha(at(t, 501), true), 0.0);
    // leaving before the delay never shows it
    let mut q = ui(true, false, true, t);
    q.set_hover(true, t, false);
    q.set_hover(false, at(t, 300), false);
    assert_eq!(q.tooltip_alpha(at(t, 310), false), 0.0);
}

#[test]
fn bl3507_with_a_print_enrolled_but_unlocking_switched_off_the_glyph_is_not_drawn() {
    let t = Instant::now();
    assert!(!ui(true, true, false, t).visible());
    assert!(ui(true, false, false, t).visible(), "no print: the glyph still points to Settings");
    assert!(ui(false, false, false, t).visible());
}

// ---- the reader side: the real backend on the fake fprintd client --------------------------------------------------------------

fn collect(b: &mut FprintBackend, want: usize, secs: u64) -> Vec<FpEvent> {
    let mut v = Vec::new();
    let t0 = Instant::now();
    while v.len() < want && t0.elapsed() < Duration::from_secs(secs) {
        v.extend(b.poll());
        std::thread::sleep(Duration::from_millis(20));
    }
    v
}

#[test]
fn bl3507_the_backend_reports_no_reader_and_a_reader_without_prints() {
    let _g = env_guard();
    let mut b = FprintBackend::with_client("ana", Arc::new(FakeFprint::new(Reader::NotConnected, &[])));
    assert_eq!(collect(&mut b, 1, 5), [FpEvent::Reader { present: false, enrolled: false, unlock: true }]);
    let mut b = FprintBackend::with_client("ana", Arc::new(FakeFprint::new(Reader::Connected("Fake".into()), &[])));
    assert_eq!(collect(&mut b, 1, 5), [FpEvent::Reader { present: true, enrolled: false, unlock: true }]);
}

#[test]
fn bl3507_with_a_print_the_backend_listens_and_reports_a_match() {
    let _g = env_guard();
    let fp = FakeFprint::new(Reader::Connected("Fake".into()), &["right-index-finger"]);
    fp.script_verify(vec![VerifyEvent::Match]);
    let mut b = FprintBackend::with_client("ana", Arc::new(fp.clone()));
    let ev = collect(&mut b, 3, 5);
    assert_eq!(ev, [FpEvent::Reader { present: true, enrolled: true, unlock: true }, FpEvent::Ready, FpEvent::Match]);
    assert!(fp.calls().iter().any(|c| c.0 == "verify" && c.1 == "ana"));
}

#[test]
fn bl3507_a_no_match_is_reported_and_the_sensor_listens_again_after_a_pause() {
    let _g = env_guard();
    let fp = FakeFprint::new(Reader::Connected("Fake".into()), &["right-index-finger"]);
    fp.script_verify(vec![VerifyEvent::NoMatch]);
    let mut b = FprintBackend::with_client("ana", Arc::new(fp));
    let ev = collect(&mut b, 5, 8);
    assert_eq!(&ev[..4], [FpEvent::Reader { present: true, enrolled: true, unlock: true }, FpEvent::Ready, FpEvent::NoMatch, FpEvent::Ready], "{ev:?}");
}

#[test]
fn bl3507_switching_unlock_off_in_settings_stops_the_listening() {
    let _g = env_guard();
    sankasi_fprint::set_unlock_enabled(false).unwrap();
    let fp = FakeFprint::new(Reader::Connected("Fake".into()), &["right-index-finger"]);
    let mut b = FprintBackend::with_client("ana", Arc::new(fp.clone()));
    assert_eq!(collect(&mut b, 1, 5), [FpEvent::Reader { present: true, enrolled: true, unlock: false }]);
    std::thread::sleep(Duration::from_millis(400));
    assert!(fp.calls().iter().all(|c| c.0 != "verify"), "the sensor is not listened to");
}

// ---- the real lock path ----------------------------------------------------------------------------------------------------------

struct Shared(Arc<Mutex<FixtureBackend>>);
impl FingerprintBackend for Shared {
    fn poll(&mut self) -> Vec<FpEvent> {
        self.0.lock().unwrap().poll()
    }
}

fn output() -> OutputConfig {
    OutputConfig { name: "TEST-1".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() }
}

fn locked_state() -> CompositorState {
    let mut s = CompositorState::new(output());
    s.active_user = "tester".into();
    s.session_lock_state = SessionLockState::Locked;
    s.lock_prompt.reset();
    s
}

#[test]
fn bl3507_a_match_through_the_real_lock_path_holds_400_ms_and_opens_the_session() {
    let fixture = Arc::new(Mutex::new(FixtureBackend::new()));
    let mut state = locked_state();
    let mut ctrl = Some(LockScreenController::with_card("tester", None).with_fingerprint(Some(Box::new(Shared(fixture.clone())))));
    fixture.lock().unwrap().push(FpEvent::Reader { present: true, enrolled: true, unlock: true });
    fixture.lock().unwrap().push(FpEvent::Ready);
    lifecycle_step(&mut state, &mut ctrl);
    assert_eq!(state.lock_prompt.fp.state, FpState::Listening);
    fixture.lock().unwrap().push(FpEvent::Match);
    lifecycle_step(&mut state, &mut ctrl);
    assert_eq!(state.lock_prompt.fp.state, FpState::Accepted);
    assert_eq!(state.session_lock_state, SessionLockState::Locked, "the hold comes first");
    std::thread::sleep(Duration::from_millis(450));
    lifecycle_step(&mut state, &mut ctrl);
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked, "the session opens through the same path as a PAM success");
    assert_eq!(state.failed_auth_attempts, 0);
}

#[test]
fn bl3507_a_no_match_never_unlocks() {
    let fixture = Arc::new(Mutex::new(FixtureBackend::new()));
    let mut state = locked_state();
    let mut ctrl = Some(LockScreenController::with_card("tester", None).with_fingerprint(Some(Box::new(Shared(fixture.clone())))));
    fixture.lock().unwrap().push(FpEvent::Reader { present: true, enrolled: true, unlock: true });
    fixture.lock().unwrap().push(FpEvent::NoMatch);
    lifecycle_step(&mut state, &mut ctrl);
    std::thread::sleep(Duration::from_millis(450));
    lifecycle_step(&mut state, &mut ctrl);
    assert_eq!(state.lock_prompt.fp.state, FpState::Failed);
    assert_eq!(state.session_lock_state, SessionLockState::Locked);
}

#[test]
fn bl3507_the_shipped_lock_reaches_the_fingerprint() {
    let src = include_str!("lock_screen.rs");
    assert!(src.contains("FprintBackend::start"), "LockScreenController::new starts the production backend");
    assert!(src.contains("ctrl.tick_fingerprint(state)"), "lifecycle_step (main.rs's call) ticks it");
    let input = include_str!("../input/mod.rs");
    assert!(input.contains("lock_fingerprint_paint::hover") && input.contains("lock_fingerprint_paint::click"), "the pointer reaches the glyph and the link");
    let main = include_str!("../main.rs");
    assert!(main.contains("lock_prompt.fp.animating"), "the loop keeps the fades coming");
    assert!(include_str!("../shell/mod.rs").contains("lock_fingerprint_paint::paint"), "lock_frame draws it");
}

// ---- the drawing ---------------------------------------------------------------------------------------------------------------------

const W: u32 = 1280;
const H: u32 = 800;

fn lock_state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { physical_size: (W, H), ..output() });
    s.active_user = "tester".into();
    s.session_lock_state = SessionLockState::Locked;
    s
}

fn px_at(frame: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * W + x) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2]]
}

fn frame(s: &CompositorState) -> Vec<u8> {
    crate::shell::lock_frame(s, W, H, 1)
}

fn with_state(st: FpState) -> CompositorState {
    let mut s = lock_state();
    let t = Instant::now() - Duration::from_secs(5);
    let (p, e) = match st {
        FpState::NoReader => (false, false),
        FpState::NotEnrolled => (true, false),
        _ => (true, true),
    };
    s.lock_prompt.fp.apply(&FpEvent::Reader { present: p, enrolled: e, unlock: true }, t);
    match st {
        FpState::Failed => s.lock_prompt.fp.apply(&FpEvent::NoMatch, t),
        FpState::Accepted => s.lock_prompt.fp.apply(&FpEvent::Match, t),
        _ => {}
    }
    s
}

#[test]
fn bl3507_nothing_is_drawn_before_the_first_probe() {
    let s = lock_state();
    let a = frame(&s);
    let b = frame(&lock_state());
    assert_eq!(a, b);
    let lay = crate::shell::lock_fingerprint_paint::layout(&s, W, H, 1.0);
    let with = frame(&with_state(FpState::Listening));
    let g = lay.glyph;
    let differs = (g.1 as u32..(g.1 + g.3) as u32).any(|y| (g.0 as u32..(g.0 + g.2) as u32).any(|x| px_at(&a, x, y) != px_at(&with, x, y)));
    assert!(differs, "once known, the glyph is drawn in its box");
}

#[test]
fn bl3507_the_glyph_is_20_px_9_px_inside_the_field_edge_and_centred_in_its_height() {
    let s = with_state(FpState::Listening);
    let lay = crate::shell::lock_fingerprint_paint::layout(&s, W, H, 1.0);
    let f = lay.field;
    assert_eq!(lay.glyph.2, 20.0);
    assert_eq!(lay.glyph.0 - f.0, 9.0, "8 px of space.2 inside the 1 px border");
    assert_eq!(lay.glyph.1 + lay.glyph.3 / 2.0, f.1 + f.3 / 2.0, "centred in the field's height");
    assert_eq!((lay.hit.2, lay.hit.3), (28.0, 28.0), "the 28 px pointer target");
    assert_eq!((lay.hit.0 + 14.0, lay.hit.1 + 14.0), (lay.glyph.0 + 10.0, lay.glyph.1 + 10.0), "centred on the glyph");
    // measured: the ink lies in the 20 px box
    let base = frame(&lock_state());
    let with = frame(&s);
    let mut ink = (u32::MAX, u32::MAX, 0u32, 0u32);
    for y in (f.1 as u32 - 4)..(f.1 + f.3) as u32 + 4 {
        for x in (f.0 as u32)..(f.0 + 60.0) as u32 {
            if px_at(&base, x, y) != px_at(&with, x, y) {
                ink = (ink.0.min(x), ink.1.min(y), ink.2.max(x), ink.3.max(y));
            }
        }
    }
    assert!(ink.0 as f32 >= lay.glyph.0 - 1.0 && ink.2 as f32 <= lay.glyph.0 + 21.0, "ink x {ink:?} within {:?}", lay.glyph);
    assert!(ink.1 as f32 >= lay.glyph.1 - 1.0 && ink.3 as f32 <= lay.glyph.1 + 21.0, "ink y {ink:?} within {:?}", lay.glyph);
}

#[test]
fn bl3507_each_state_is_drawn_in_its_token_colour() {
    use crate::shell::lock_fingerprint_paint::{colour, glyph_coverage};
    let (side, cov) = glyph_coverage(20.0);
    let full: Vec<usize> = (0..cov.len()).filter(|i| cov[*i] == 255).collect();
    assert!(!full.is_empty(), "the 1.5 px outline has full-coverage pixels");
    for st in [FpState::NotEnrolled, FpState::Listening, FpState::Failed, FpState::Accepted] {
        let s = with_state(st);
        let lay = crate::shell::lock_fingerprint_paint::layout(&s, W, H, 1.0);
        let f = frame(&s);
        let i = full[full.len() / 2];
        let (gx, gy) = (lay.glyph.0.round() as i32 - 1 + (i as u32 % side) as i32, lay.glyph.1.round() as i32 - 1 + (i as u32 / side) as i32);
        assert_eq!(px_at(&f, gx as u32, gy as u32), colour(st), "{st:?}");
    }
    // BL4426 (design 17:39: absent hardware is not given prominence): with no reader no glyph is drawn; the frame is the one with no
    // fingerprint at all
    assert_eq!(frame(&with_state(FpState::NoReader)), frame(&lock_state()), "NoReader: nothing of the fingerprint on the card");
}

#[test]
fn bl3507_the_glyph_is_hidden_when_a_smart_card_owns_the_field() {
    let mut s = with_state(FpState::Listening);
    let with = frame(&s);
    let t = Instant::now();
    let mut c = CardUi::new();
    c.apply(CardEvent::Inserted, t);
    c.apply(CardEvent::Read(Ok("ab12".into())), t);
    c.tick(at(t, 450));
    s.lock_prompt.card = c;
    let mut plain = lock_state();
    plain.lock_prompt.card = {
        let mut c = CardUi::new();
        c.apply(CardEvent::Inserted, t);
        c.apply(CardEvent::Read(Ok("ab12".into())), t);
        c.tick(at(t, 450));
        c
    };
    assert_eq!(frame(&s), frame(&plain), "zero glyph pixels with a smart card");
    assert_ne!(frame(&s), with);
}

#[test]
fn bl3507_the_tooltip_shows_after_the_delay_and_the_not_enrolled_one_is_a_link_to_the_pane() {
    let mut s = with_state(FpState::NotEnrolled);
    let hidden = frame(&s);
    let lay = crate::shell::lock_fingerprint_paint::layout(&s, W, H, 1.0);
    // the pointer rests on the glyph for 600 ms
    s.cursor_position = ((lay.hit.0 + 14.0) as f64, (lay.hit.1 + 14.0) as f64);
    s.lock_prompt.fp.hover = true;
    s.lock_prompt.fp.hover_since = Some(Instant::now() - Duration::from_millis(600));
    let shown = frame(&s);
    assert_ne!(hidden, shown, "the tooltip is drawn");
    let (tx, ty, tw, th) = lay.tooltip;
    assert!(ty + th <= lay.field.1, "above the field");
    let ink = (tx as u32..(tx + tw) as u32).filter(|x| (ty as u32..(ty + th) as u32).any(|y| px_at(&shown, *x, y)[2] > 200 && px_at(&shown, *x, y)[0] < 200)).count();
    assert!(ink > 20, "the words are in the link colour: {ink} columns of blue ink");
    // a click on the tooltip is the link (Settings is asked for settings://pane/biometrics); elsewhere it is nothing
    s.cursor_position = ((tx + tw / 2.0) as f64, (ty + th / 2.0) as f64);
    assert!(crate::shell::lock_fingerprint_paint::click(&mut s));
    s.cursor_position = (10.0, 10.0);
    assert!(!crate::shell::lock_fingerprint_paint::click(&mut s));
    assert_eq!(crate::shell::lock_fingerprint_paint::SETTINGS_URL, "settings://pane/biometrics");
    // only the not-enrolled tooltip is a link
    let mut l = with_state(FpState::Listening);
    l.lock_prompt.fp.hover = true;
    l.lock_prompt.fp.hover_since = Some(Instant::now() - Duration::from_millis(600));
    let lay = crate::shell::lock_fingerprint_paint::layout(&l, W, H, 1.0);
    l.cursor_position = ((lay.tooltip.0 + 5.0) as f64, (lay.tooltip.1 + 5.0) as f64);
    assert!(!crate::shell::lock_fingerprint_paint::click(&mut l));
}

#[test]
fn bl3507_the_glyph_comes_from_the_astra_svg() {
    let svg = include_str!("../../../design/icons/shell/fingerprint.svg");
    assert!(svg.contains("viewBox=\"0 0 24 24\"") && svg.contains("stroke-width=\"1.5\"") && svg.contains("currentColor") && svg.contains("round"));
    assert_eq!(svg, include_str!("../../../docs/design/icons/fingerprint.svg"), "one source: the spec's file");
    let (_, cov) = crate::shell::lock_fingerprint_paint::glyph_coverage(20.0);
    assert!(cov.iter().filter(|a| **a > 0).count() > 80, "every path of the SVG draws");
}

// ---- BL4387: the fingerprint's labelled state ----------------------------------------------------------------------------------

/// The rows of the line under Unlock (the error line's place), in frame px.
fn status_band() -> (u32, u32) {
    let field = crate::shell::lock_fingerprint_paint::field_rect(W, H, 1.0);
    // BL5142 replaced Unlock with the inline arrow: the line sits 16 px under the capsule, an 18 px box (the frame draws it at capsule_y1 + 16 k)
    let y = field.1 + field.3 + 16.0;
    (y as u32, (y + 18.0) as u32)
}

#[test]
fn bl4387_every_fingerprint_state_has_words_under_unlock() {
    use crate::shell::lock_fingerprint_paint::{status_label, status_text};
    // BL4426 (design 17:39, coordinator): every state WITH a reader has its words; without a reader the line is free
    assert!(status_label(&with_state(FpState::NoReader)).is_none(), "NoReader: no label under Unlock");
    assert!(!crate::session::lock_switch::status_line(&with_state(FpState::NoReader)), "NoReader: the status line is free");
    for st in [FpState::NotEnrolled, FpState::Listening, FpState::Failed, FpState::Accepted] {
        let t = status_text(st);
        assert!(t.to_lowercase().contains("fingerprint"), "{st:?}: the words name the fingerprint: {t}");
        let s = with_state(st);
        assert_eq!(status_label(&s).map(|l| l.0), Some(t));
        // measured: the words are drawn in the band, which is empty without a reader state
        let (y0, y1) = status_band();
        let with = frame(&s);
        let base = frame(&lock_state());
        let ink = (y0..y1).flat_map(|y| (W / 2 - 140..W / 2 + 140).map(move |x| (x, y))).filter(|&(x, y)| px_at(&with, x, y) != px_at(&base, x, y)).count();
        assert!(ink > 40, "{st:?}: the label is drawn ({ink} px)");
    }
    assert!(status_label(&lock_state()).is_none(), "no label before the first probe");
    // a failed touch reads in the danger colour
    let s = with_state(FpState::Failed);
    assert_eq!(status_label(&s).unwrap().1, crate::shell::lock_fingerprint_paint::colour(FpState::Failed));
}

#[test]
fn bl4387_an_error_takes_the_line_and_switch_user_makes_room_for_the_label() {
    let mut s = with_state(FpState::Listening);
    s.lock_prompt.user_count = 2;
    // the label is on the line: Switch User sits under it, as under an error
    assert!(crate::session::lock_switch::status_line(&s));
    let k = 1.0;
    let with_line = crate::session::lock_switch::layout(W, H, k, true);
    assert_eq!(crate::session::lock_switch::rect(&s, k), Some(with_line.button));
    let (y0, _) = status_band();
    assert!(with_line.button.1 >= y0 as f32 + 18.0, "Switch User is below the label");
    // with no reader state and no error the line is free
    let mut p = lock_state();
    p.lock_prompt.user_count = 2;
    assert!(!crate::session::lock_switch::status_line(&p));
}

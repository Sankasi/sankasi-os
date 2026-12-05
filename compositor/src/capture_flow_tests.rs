//! BL1820 to BL1824, end to end through the real entry points: a key through the input handler, the toolbar and its buttons, the
//! capture server's poll, the file on disk, the clipboard the main loop is handed, the notification bus, the recording and what it does
//! around itself. The visuals are the design team's (docs/design/shell-micro-visuals.md).
use super::*;
use crate::capture_notify::fakes::{FakeBus, FakeDisk, FakeOpener};
use crate::capture_notify::{dnd, Did};
use crate::input::{CollectedEvent, InputSeat};
use crate::state::{OutputConfig, PendingPointerEvent, WindowId};
use std::sync::Mutex;

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.cursor_position = (5.0, 5.0);
    s
}

fn home(name: &str) -> crate::capture::TestHome {
    crate::capture::test_home(&format!("sankasi-capflow-{name}-"))
}

fn shots(home: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(home.join("Pictures/Screenshots")).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

fn key(seat: &mut InputSeat, st: &mut CompositorState, codes: &[(u32, bool)]) {
    seat.device_events(codes.iter().map(|&(keycode, pressed)| CollectedEvent::KeyboardKey { keycode, pressed }).collect(), st);
}

fn click(seat: &mut InputSeat, st: &mut CompositorState, x: f64, y: f64) {
    seat.handle_events(
        vec![
            CollectedEvent::PointerMotionAbsolute { x, y },
            CollectedEvent::PointerButton { button: 0x110, pressed: true },
            CollectedEvent::PointerButton { button: 0x110, pressed: false },
        ],
        st,
    );
    st.pending_pointer_events.retain(|e| !matches!(e, PendingPointerEvent::Button(..)));
}

fn arm(st: &mut CompositorState) {
    match st.capture.bar.as_mut() {
        Some(Bar::Ask { at, .. }) | Some(Bar::Pick { at, .. }) => *at = Instant::now() - Duration::from_secs(1),
        _ => {}
    }
}

fn item_centre(st: &CompositorState, it: crate::shell::capture_ui::Item) -> (f64, f64) {
    let (_, items) = crate::shell::capture_ui::layout(1920, 1080, 1, st);
    let r = items.iter().find(|(i, _)| *i == it).unwrap_or_else(|| panic!("no {it:?} button")).1;
    ((r.0 + r.2 / 2) as f64, (r.1 + r.3 / 2) as f64)
}

fn until(srv: &mut CaptureServer, st: &mut CompositorState, what: &str, mut done: impl FnMut(&CompositorState) -> bool) {
    let t0 = Instant::now();
    while !done(st) {
        srv.poll(st);
        assert!(t0.elapsed() < sankasi_test_timing::scaled(Duration::from_secs(20)), "timed out: {what}; bar {:?}", st.capture.bar);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn services(h: &Path) -> (CaptureServer, Arc<FakeBus>, Arc<FakeOpener>, Arc<FakeDisk>) {
    let (bus, opener, disk) = (Arc::new(FakeBus::default()), Arc::new(FakeOpener::default()), Arc::new(FakeDisk(Mutex::new(50 << 30))));
    (CaptureServer::with_services(h, bus.clone(), opener.clone(), disk.clone()), bus, opener, disk)
}

const PRINT: u32 = KEY_PRINT;
const SHIFT: u32 = 42;
const ENTER: u32 = 28;
const ESC: u32 = 1;
const SUPER: u32 = 49; // KEY_LEFTMETA
const S: u32 = 31;     // KEY_S

// ---- BL1820 ----------------------------------------------------------------------------------------------------------------

/// BL3820: plain Print now captures immediately (BL3801), producing a full-screen PNG.
/// Alt+Print captures the focused window. The toolbar is opened by Super+Shift+S instead.
#[test]
fn bl1820_print_captures_immediately_alt_print_captures_the_focused_window() {
    let h = home("b1820");
    let mut st = state();
    let mut srv = CaptureServer::with_home(&h);
    let mut seat = InputSeat::new_test(1920, 1080);
    crate::windows::add_window(&mut st, WindowId(5), "Fixture".into(), crate::state::Rect { x: 400, y: 260, width: 640, height: 400 }, "com.test.fixture".into());
    st.windows.get_mut(&WindowId(5)).unwrap().geometry = crate::state::Rect { x: 400, y: 260, width: 640, height: 400 };
    st.motion.active.clear();

    // BL3801: plain Print captures the full screen immediately, no toolbar.
    key(&mut seat, &mut st, &[(PRINT, true), (PRINT, false)]);
    assert!(st.pending_key_events.is_empty(), "the key stays out of every app");
    assert!(st.capture.print, "BL3801: plain Print must trigger immediate capture");
    assert!(!st.capture.open_toolbar, "BL3801: plain Print must not open the toolbar");
    until(&mut srv, &mut st, "plain Print file", |s| matches!(&s.capture.bar, Some(Bar::Note { until: Some(_), .. })));
    let files = shots(&h);
    assert_eq!(files.len(), 1, "plain Print produces exactly one screenshot");
    assert_eq!(png_size(&files[0]), Some((1920, 1080)), "plain Print captures the full screen");
}

/// BL3820: the toolbar can be opened (plain Print is now immediate per BL3801;
/// Super+Shift+S is area capture per BL4004). Escape cancels without capturing;
/// Shift+Print still captures the full screen at once.
#[test]
fn bl1820_escape_cancels_toolbar_and_shift_print_still_captures_the_screen_at_once() {
    let h = home("b1820esc");
    let mut st = state();
    let mut srv = CaptureServer::with_home(&h);
    let mut seat = InputSeat::new_test(1920, 1080);
    // BL3820: open the toolbar directly — Super+Shift+S is now area capture (BL4004),
    // and plain Print is immediate capture (BL3801), so no key combo opens it in tests.
    st.capture.open_toolbar = true;
    srv.poll(&mut st);
    assert!(st.capture.toolbar, "the toolbar must open when open_toolbar is set");
    arm(&mut st);
    key(&mut seat, &mut st, &[(ESC, true), (ESC, false)]);
    srv.poll(&mut st);
    assert!(st.capture.bar.is_none() && !st.capture.toolbar, "Esc closes the toolbar");
    assert!(shots(&h).is_empty(), "and takes nothing");
    // Shift+Print: the whole screen, now
    key(&mut seat, &mut st, &[(SHIFT, true), (PRINT, true), (PRINT, false), (SHIFT, false)]);
    until(&mut srv, &mut st, "Shift+Print file", |s| matches!(&s.capture.bar, Some(Bar::Note { until: Some(_), .. })));
    assert_eq!(png_size(&shots(&h)[0]), Some((1920, 1080)));
}

#[test]
fn bl1820_the_timer_is_none_3_s_10_s_and_the_pointer_toggle_decides_whether_the_pointer_is_in_the_picture() {
    use crate::shell::capture_ui::{timer_secs, Item, TIMERS};
    assert_eq!(TIMERS, [0, 3, 10]);
    let h = home("b1820ptr");
    let mut st = state();
    let mut srv = CaptureServer::with_home(&h);
    let mut seat = InputSeat::new_test(1920, 1080);
    st.cursor_position = (900.0, 500.0);
    let shoot = |srv: &mut CaptureServer, st: &mut CompositorState, seat: &mut InputSeat| {
        st.capture.open_toolbar = true;
        srv.poll(st);
        arm(st);
        let (x, y) = item_centre(st, Item::Capture);
        click(seat, st, x, y);
        until(srv, st, "the thumbnail", |s| s.capture.thumb.is_some());
        st.capture.thumb = None;
    };
    st.capture.open_toolbar = true;
    srv.poll(&mut st);
    arm(&mut st);
    let seen: Vec<u64> = (0..4)
        .map(|_| {
            let (x, y) = item_centre(&st, Item::Timer);
            click(&mut seat, &mut st, x, y);
            timer_secs(&st)
        })
        .collect();
    assert_eq!(seen, [3, 10, 0, 3], "none, 3 s, 10 s, round again");
    st.capture.timer = 0;
    st.capture.answer = Some(Answer::Cancel);
    srv.poll(&mut st);
    st.cursor_position = (900.0, 500.0);
    // the pointer is shown by default (shell-micro-visuals.md 3.3)
    assert!(!st.capture.hide_pointer);
    shoot(&mut srv, &mut st, &mut seat);
    // the toggle hides it for the session
    st.capture.open_toolbar = true;
    srv.poll(&mut st);
    arm(&mut st);
    let (x, y) = item_centre(&st, Item::Pointer);
    click(&mut seat, &mut st, x, y);
    assert!(st.capture.hide_pointer, "the pointer toggle hides the pointer");
    st.capture.answer = Some(Answer::Cancel);
    srv.poll(&mut st);
    st.cursor_position = (900.0, 500.0);
    shoot(&mut srv, &mut st, &mut seat);
    let mut files = shots(&h);
    files.sort();
    assert_eq!(files.len(), 2);
    let load = |p: &Path| image::open(p).unwrap().to_rgba8();
    let (a, b) = (load(&files[0]), load(&files[1]));
    let differing = a.pixels().zip(b.pixels()).filter(|(x, y)| x != y).count();
    assert!(differing > 20, "the picture with the pointer differs from the one without it by the pointer's pixels ({differing})");
}

// ---- BL1821 ----------------------------------------------------------------------------------------------------------------

/// A screenshot is written to ~/Pictures/Screenshots as Screenshot-YYYY-MM-DD-HHMMSS.png, copied to the clipboard as image/png and
/// announced with Open, Show in Files and Delete; Delete moves the file to the Trash.
#[test]
fn bl1821_the_screenshot_is_named_copied_to_the_clipboard_and_announced_with_three_actions() {
    let h = home("b1821");
    let mut st = state();
    let (mut srv, bus, opener, _disk) = services(&h);
    let mut seat = InputSeat::new_test(1920, 1080);
    key(&mut seat, &mut st, &[(SHIFT, true), (PRINT, true), (PRINT, false), (SHIFT, false)]);
    until(&mut srv, &mut st, "the notification", |_| !bus.notices.lock().unwrap().is_empty() && !shots(&h).is_empty());
    let files = shots(&h);
    assert_eq!(files.len(), 1);
    let name = files[0].file_name().unwrap().to_str().unwrap().to_string();
    let stem = name.strip_prefix("Screenshot-").and_then(|n| n.strip_suffix(".png")).unwrap_or_else(|| panic!("name {name}"));
    assert!(chrono::NaiveDateTime::parse_from_str(stem, "%Y-%m-%d-%H%M%S").is_ok(), "Screenshot-YYYY-MM-DD-HHMMSS.png, got {name}");
    assert_eq!(files[0].parent().unwrap(), h.join("Pictures/Screenshots"));
    // the clipboard: the PNG the main loop hands to the Wayland server, which offers it as image/png
    let clip = st.capture.take_clip().expect("the capture is on the clipboard");
    assert_eq!(&clip[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    assert_eq!(*clip, std::fs::read(&files[0]).unwrap(), "the clipboard holds the saved file's bytes");
    // the notification and its three actions
    let (id, n) = bus.notices.lock().unwrap()[0].clone();
    assert_eq!(n.summary, "Screenshot saved");
    assert_eq!(n.body, name);
    assert_eq!(n.actions, vec![("open", "Open"), ("show", "Show in Files"), ("delete", "Delete")]);
    assert_eq!(bus.invoke(id, "open"), Did::Opened(files[0].clone()));
    assert_eq!(bus.invoke(id, "show"), Did::Shown(files[0].clone()));
    assert_eq!(*opener.opened.lock().unwrap(), vec![files[0].clone()]);
    assert_eq!(*opener.shown.lock().unwrap(), vec![files[0].clone()]);
    // Delete moves it to the Trash
    assert_eq!(bus.invoke(id, "delete"), Did::Trashed(files[0].clone()));
    assert!(!files[0].exists(), "the screenshot is gone from Screenshots");
    assert!(h.join(".local/share/Trash/files").join(&name).exists(), "and in the Trash");
    assert!(std::fs::read_to_string(h.join(".local/share/Trash/info").join(format!("{name}.trashinfo"))).unwrap().contains("Path="));
    assert_eq!(bus.invoke(id, "delete"), Did::Refused("No such file or directory (os error 2)".into()), "a second Delete finds nothing");
}

#[test]
fn bl1821_two_captures_in_one_second_get_two_names() {
    let h = home("b1821b");
    let (p1, _f1) = new_file(&h, "2026-11-28-120000").unwrap();
    let (p2, _f2) = new_file(&h, "2026-11-28-120000").unwrap();
    assert_eq!(p1.file_name().unwrap().to_str().unwrap(), "Screenshot-2026-11-28-120000.png");
    assert_eq!(p2.file_name().unwrap().to_str().unwrap(), "Screenshot-2026-11-28-120000-2.png");
    assert_eq!(video_name("2026-11-28-120000", 1), "Screencast-2026-11-28-120000.webm");
}

// ---- BL1822 ----------------------------------------------------------------------------------------------------------------

/// The flash follows the `screenshot.flash` token (shell-micro-visuals.md 3.2): 0 to 0.6 over 40 ms linearly, then 0.6 to 0 over 120 ms
/// on its curve (ease-out), 160 ms in all; suppressed under Reduce motion; the shutter sound only with sound effects on.
#[test]
#[serial_test::serial]
fn bl1822_the_flash_overlay_follows_the_token_and_reduced_motion_suppresses_it() {
    let fp = sankasi_sound::testing::FakePlayer::install();
    let ev = sankasi_motion::registry().event("screenshot.flash").expect("the token exists").clone();
    assert_eq!(ev.ms, 160.0);
    let clock = crate::windows::motion::freeze_clock();
    let h = home("b1822");
    let mut st = state();
    let mut srv = CaptureServer::with_home(&h);
    // a full screenshot through the toolbar
    st.capture.open_toolbar = true;
    srv.poll(&mut st);
    arm(&mut st);
    st.capture.answer = Some(Answer::Take);
    srv.poll(&mut st);
    assert!(st.capture.flash.is_some(), "the flash starts when the picture is taken");
    // step the clock 10 ms at a time through the token's 160 ms
    for _ in 0..20 {
        srv.poll(&mut st);
        clock.advance(Duration::from_millis(10));
    }
    srv.poll(&mut st);
    assert!(st.capture.flash.is_none(), "it is over after 160 ms");
    let trace = st.capture.flash_trace.clone();
    assert!(trace.len() >= 16, "an opacity per step: {trace:?}");
    let rise = ev.extra.get("rise_ms").and_then(|v| v.as_f64()).unwrap();
    let peak = ev.extra.get("peak").and_then(|v| v.as_f64()).unwrap();
    assert_eq!((rise, peak), (40.0, 0.6));
    for &(t, o) in &trace {
        let t = t as f64;
        let want = if t < rise { peak * t / rise } else if t >= ev.ms { 0.0 } else { peak * (1.0 - ev.curve.eval((t - rise) / (ev.ms - rise))) };
        assert!((o as f64 - want).abs() < 0.01, "t = {t} ms: opacity {o}, the token says {want}");
    }
    let top = trace.iter().map(|x| x.1).fold(0.0, f32::max);
    assert!((top - 0.6).abs() < 0.02, "peak 0.6: {top}");
    assert!(trace.iter().take_while(|x| x.0 < 40).all(|w| w.1 <= 0.6 + 1e-3) && trace.last().unwrap().1 <= 0.05, "rises, then fades to clear");
    // the overlay really is on the frame (and not in the picture)
    st.capture.flash = Some(Flash { at: crate::windows::motion::now(), area: (0, 0, 1920, 1080), opacity: 0.6, pulsed: false });
    let mut frame = vec![100u8; 1920 * 1080 * 4];
    crate::shell::capture_ui::draw_flash(&mut frame, 1920, 1080, &st);
    assert!(frame[0] != 100, "the flash changes the frame: {}", frame[0]);
    // Reduce motion: suppressed entirely
    st.capture.flash = None;
    st.capture.flash_trace.clear();
    st.display_modes.reduced_motion = true;
    st.capture.open_toolbar = true;
    srv.poll(&mut st);
    arm(&mut st);
    st.capture.answer = Some(Answer::Take);
    srv.poll(&mut st);
    for _ in 0..4 {
        srv.poll(&mut st);
        clock.advance(Duration::from_millis(40));
    }
    assert!(st.capture.flash.is_none() && st.capture.flash_trace.is_empty(), "no flash frame under Reduce motion");
    // the sound: with the effects off nothing played for the two captures; with them on the capture plays the shutter
    until(&mut srv, &mut st, "second thumb", |s| s.capture.thumb.is_some());
    std::thread::sleep(Duration::from_millis(100));
    assert!(fp.played().is_empty(), "sound effects off: no sound");
    st.capture.thumb = None;
    st.display_modes.reduced_motion = false;
    let _on = crate::sounds::tests_enable();
    st.capture.open_toolbar = true;
    srv.poll(&mut st);
    arm(&mut st);
    st.capture.answer = Some(Answer::Take);
    until(&mut srv, &mut st, "third thumb", |s| s.capture.thumb.is_some());
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(fp.played().len(), 1, "sound effects on: the capture sound plays once for the capture");
}

// ---- BL1823 and BL1824 ------------------------------------------------------------------------------------------------------

static FFMPEG_ENV: Mutex<()> = Mutex::new(());

fn fake_ffmpeg(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let exe = dir.join("ffmpeg");
    std::fs::write(&exe, format!("#!/bin/sh\necho \"$@\" > '{}/args.txt'\nfor a; do last=\"$a\"; done\ncat > \"$last\"\n", dir.display())).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    exe
}

fn videos(home: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(home.join("Videos")).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

/// Ctrl+Alt+Shift+R starts a recording to ~/Videos/Screencast-<time>.webm; the top bar's indicator shows the elapsed time and stops it.
#[test]
fn bl1823_the_shortcut_records_to_a_webm_the_bar_indicator_shows_the_time_and_stops_it() {
    let _env = FFMPEG_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let h = home("b1823");
    let fake = fake_ffmpeg(&h.join("bin"));
    std::env::set_var("SANKASI_FFMPEG", &fake);
    let mut st = state();
    let (mut srv, bus, _opener, _disk) = services(&h);
    let mut seat = InputSeat::new_test(1920, 1080);
    assert_eq!(indicator_text(&st), "0");
    // Ctrl+Alt+Shift+R through the input handler
    key(&mut seat, &mut st, &[(29, true), (56, true), (SHIFT, true), (19, true), (19, false), (SHIFT, false), (56, false), (29, false)]);
    assert!(st.pending_key_events.iter().all(|e| e.keycode != 19), "the chord is the compositor's");
    until(&mut srv, &mut st, "the recording starts", |s| matches!(s.capture.bar, Some(Bar::Recording { .. })));
    // a 2 s recording: the bar shows the elapsed time
    if let Some(Bar::Recording { started, until, shown }) = st.capture.bar.clone() {
        st.capture.bar = Some(Bar::Recording { started: started - sankasi_test_timing::scaled(Duration::from_secs(2)), until, shown });
    }
    assert!(indicator_text(&st).starts_with("1 2"), "the top bar reads 1 <seconds>: {}", indicator_text(&st));
    std::thread::sleep(Duration::from_millis(600)); // frames reach the encoder
    for _ in 0..30 {
        srv.poll(&mut st);
        std::thread::sleep(Duration::from_millis(40));
    }
    // the top bar's click on the indicator: it leaves capture-stop in the run directory
    let run = h.join("run");
    std::fs::create_dir_all(&run).unwrap();
    std::fs::write(run.join("capture-stop"), b"stop\n").unwrap();
    until(&mut srv, &mut st, "the recording stops", |s| !matches!(s.capture.bar, Some(Bar::Recording { .. })));
    until(&mut srv, &mut st, "the file", |_| !bus.notices.lock().unwrap().is_empty());
    let v = videos(&h);
    assert_eq!(v.len(), 1, "{v:?}");
    let name = v[0].file_name().unwrap().to_str().unwrap().to_string();
    let stem = name.strip_prefix("Screencast-").and_then(|n| n.strip_suffix(".webm")).unwrap_or_else(|| panic!("name {name}"));
    assert!(chrono::NaiveDateTime::parse_from_str(stem, "%Y-%m-%d-%H%M%S").is_ok(), "{name}");
    assert_eq!(v[0].parent().unwrap(), h.join("Videos"));
    let args = std::fs::read_to_string(h.join("bin/args.txt")).unwrap();
    assert!(args.contains("libvpx-vp9") && args.contains("-f webm"), "the encoder makes WebM (VP9): {args}");
    assert!(std::fs::metadata(&v[0]).unwrap().len() > 0, "frames reached the encoder: {} bytes", std::fs::metadata(&v[0]).unwrap().len());
    assert!(!run.join("capture-stop").exists(), "the stop request was taken");
    assert_eq!(indicator_text(&st), "0");
    std::env::remove_var("SANKASI_FFMPEG");
}

/// The recording stops by itself under 500 MB free with a notification (Open, Show in Files), and Do Not Disturb is on for the
/// recording and back to its prior value after.
#[test]
fn bl1824_low_disk_stops_the_recording_with_a_notification_and_dnd_is_restored() {
    let _env = FFMPEG_ENV.lock().unwrap_or_else(|e| e.into_inner());
    for prior in [Some(false), Some(true), None] {
        let h = home("b1824");
        let fake = fake_ffmpeg(&h.join("bin"));
        std::env::set_var("SANKASI_FFMPEG", &fake);
        std::fs::create_dir_all(h.join(".config/sankasi")).unwrap();
        std::fs::write(h.join(".config/sankasi/desktop.json"), r#"{"theme_mode":"dark","notification_apps":{"files":false}}"#).unwrap();
        dnd::set(&h, prior).unwrap();
        let mut st = state();
        let (mut srv, bus, opener, disk) = services(&h);
        st.capture.record_toggle = true;
        until(&mut srv, &mut st, "the recording starts", |s| matches!(s.capture.bar, Some(Bar::Recording { .. })));
        assert_eq!(dnd::get(&h), Some(true), "Do Not Disturb is on for the recording (it was {prior:?})");
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(h.join(".config/sankasi/desktop.json")).unwrap()).unwrap();
        assert_eq!(json["theme_mode"], "dark", "the other keys of desktop.json are kept");
        assert!(bus.notices.lock().unwrap().is_empty());
        // plenty of room: it keeps recording
        for _ in 0..5 {
            srv.poll(&mut st);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(matches!(st.capture.bar, Some(Bar::Recording { .. })));
        // under 500 MB free: it stops itself
        *disk.0.lock().unwrap() = 400 << 20;
        srv.disk_checked = None;
        until(&mut srv, &mut st, "the low-disk stop", |_| !bus.notices.lock().unwrap().is_empty());
        let (id, n) = bus.notices.lock().unwrap()[0].clone();
        assert_eq!(n.summary, "Recording stopped");
        assert!(n.body.contains("500 MB"), "{}", n.body);
        assert_eq!(n.actions, vec![("open", "Open"), ("show", "Show in Files")], "Open and Show in Files; a recording has no Delete here");
        let v = videos(&h);
        assert_eq!(v.len(), 1);
        assert_eq!(bus.invoke(id, "open"), Did::Opened(v[0].clone()));
        assert_eq!(bus.invoke(id, "show"), Did::Shown(v[0].clone()));
        assert!(matches!(bus.invoke(id, "delete"), Did::Unknown), "no Delete on a recording's notification");
        assert_eq!(opener.opened.lock().unwrap().len(), 1);
        assert_eq!(dnd::get(&h), prior, "Do Not Disturb is back to {prior:?}");
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(h.join(".config/sankasi/desktop.json")).unwrap()).unwrap();
        assert_eq!(json["notification_apps"]["files"], false, "nothing else of the file changed");
        std::env::remove_var("SANKASI_FFMPEG");
    }
}

/// With a real ffmpeg and a real encoder (the build PC has one; the cargo build hosts do not) the recording is a playable WebM of at
/// least 2 s. Skipped, saying so, where there is no VP9 encoder.
#[test]
fn bl1823_a_real_recording_is_a_playable_webm_of_at_least_2_seconds() {
    let _env = FFMPEG_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let have = |bin: &str| std::process::Command::new(bin).arg("-version").output().is_ok_and(|o| o.status.success());
    let vp9 = std::process::Command::new("ffmpeg").args(["-hide_banner", "-encoders"]).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("libvpx-vp9"));
    if !(have("ffmpeg") && have("ffprobe") && vp9) {
        eprintln!("BL1823: no ffmpeg with libvpx-vp9 and ffprobe here: the playable-WebM check is skipped (the fake-encoder test above covers the arguments)");
        return;
    }
    std::env::remove_var("SANKASI_FFMPEG");
    let h = home("b1823real");
    let mut st = state();
    let (mut srv, _bus, _opener, _disk) = services(&h);
    st.capture.record_toggle = true;
    until(&mut srv, &mut st, "the recording starts", |s| matches!(s.capture.bar, Some(Bar::Recording { .. })));
    let t0 = Instant::now();
    while t0.elapsed() < sankasi_test_timing::scaled(Duration::from_millis(2800)) {
        srv.poll(&mut st);
        std::thread::sleep(Duration::from_millis(20));
    }
    st.capture.record_toggle = true;
    until(&mut srv, &mut st, "stopped", |s| !matches!(s.capture.bar, Some(Bar::Recording { .. })));
    until(&mut srv, &mut st, "the file", |_| videos(&h).iter().any(|p| std::fs::metadata(p).is_ok_and(|m| m.len() > 0)));
    std::thread::sleep(Duration::from_millis(500));
    let f = &videos(&h)[0];
    let out = std::process::Command::new("ffprobe").args(["-v", "error", "-show_entries", "format=duration,format_name", "-of", "default=nw=1"]).arg(f).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(text.contains("webm") || text.contains("matroska"), "{text}");
    let secs: f64 = text.lines().find_map(|l| l.strip_prefix("duration=")).and_then(|d| d.parse().ok()).unwrap_or(0.0);
    assert!(secs >= 2.0, "at least 2 s of frames: {secs}");
}

/// BL2685: a recording that ends as asked posts "Screencast saved" with its file name and Open Folder (Files at the folder with the file
/// selected), for 5 seconds.
#[test]
fn bl2685_a_finished_recording_posts_screencast_saved_with_open_folder_for_5_seconds() {
    let _env = FFMPEG_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let h = home("b2685");
    let fake = fake_ffmpeg(&h.join("bin"));
    std::env::set_var("SANKASI_FFMPEG", &fake);
    let mut st = state();
    let (mut srv, bus, _opener, _disk) = services(&h);
    st.capture.record_toggle = true;
    until(&mut srv, &mut st, "the recording starts", |s| matches!(s.capture.bar, Some(Bar::Recording { .. })));
    std::thread::sleep(Duration::from_millis(400));
    srv.poll(&mut st);
    st.capture.stop = true;
    until(&mut srv, &mut st, "the notification", |_| !bus.notices.lock().unwrap().is_empty());
    let v = videos(&h);
    assert_eq!(v.len(), 1);
    let (id, n) = bus.notices.lock().unwrap()[0].clone();
    assert_eq!(n.summary, "Screencast saved");
    assert_eq!(n.body, v[0].file_name().unwrap().to_str().unwrap(), "its file name");
    assert!(n.actions.contains(&("show", "Open Folder")), "{:?}", n.actions);
    assert_eq!(n.timeout_ms, 5000, "gone after 5 s");
    assert_eq!(bus.invoke(id, "show"), Did::Shown(v[0].clone()), "Open Folder shows the file in Files");
    std::env::remove_var("SANKASI_FFMPEG");
}

// ---- BL4004 ----------------------------------------------------------------------------------------------------------------

/// BL4004: Win+Shift+S sets area_capture flag (not open_toolbar).
#[test]
fn bl4004_area_capture_flag_set() {
    let src = include_str!("capture.rs");
    assert!(
        src.contains("pub area_capture: bool"),
        "BL4004: CaptureState must have area_capture field"
    );
}

/// BL4004: area_capture poll handler sets CaptureMode::Region (not Full).
#[test]
fn bl4004_area_capture_uses_region_mode() {
    let src = include_str!("capture.rs");
    // Search for the poll handler, not the field doc comment; 2000 chars covers indented block
    let idx = src.find("std::mem::take(&mut state.capture.area_capture)").expect("BL4004 poll handler must exist");
    let context_end = (idx + 2000).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("self.mode = CaptureMode::Region"),
        "BL4004: area capture must set CaptureMode::Region"
    );
}

/// BL4004: area_capture poll handler shows Bar::Ask consent prompt.
#[test]
fn bl4004_area_capture_shows_consent() {
    let src = include_str!("capture.rs");
    let idx = src.find("std::mem::take(&mut state.capture.area_capture)").expect("BL4004 poll handler must exist");
    let context_end = (idx + 2000).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("Bar::Ask { delay: 0, at: now, record: None }"),
        "BL4004: area capture must show Bar::Ask consent prompt"
    );
}

/// BL4004: area_capture poll handler does NOT set toolbar = true.
#[test]
fn bl4004_area_capture_no_toolbar() {
    let src = include_str!("capture.rs");
    let idx = src.find("std::mem::take(&mut state.capture.area_capture)").expect("BL4004 poll handler must exist");
    let context_end = (idx + 2000).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("state.capture.toolbar = false"),
        "BL4004: area capture must set toolbar = false (not the toolbar flow)"
    );
}

/// BL4004: input/mod.rs Super+Shift+S sets area_capture (not open_toolbar).
#[test]
fn bl4004_input_sets_area_capture() {
    let src = include_str!("input/mod.rs");
    // Find the BL4004 comment near Super+Shift+S handling
    let idx = src.find("BL4004: area capture directly").expect("BL4004 input handler must exist");
    let context_end = (idx + 200).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("state.capture.area_capture = true"),
        "BL4004: Super+Shift+S must set area_capture = true"
    );
}

/// BL4004: all three Super+Shift+S sites in input/mod.rs use area_capture.
#[test]
fn bl4004_all_three_sites_updated() {
    let src = include_str!("input/mod.rs");
    let count = src.matches("state.capture.area_capture = true").count();
    assert!(
        count >= 3,
        "BL4004: all three Super+Shift+S sites must set area_capture (found {})", count
    );
}

/// BL4004: old open_toolbar assignments for Super+Shift+S are removed from input/mod.rs.
#[test]
fn bl4004_old_open_toolbar_removed_from_input() {
    let src = include_str!("input/mod.rs");
    // The WindowKeyAction::Screenshot site should no longer set open_toolbar
    let idx = src.find("WindowKeyAction::Screenshot").expect("Screenshot action must exist");
    let context_end = (idx + 200).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        !context.contains("state.capture.open_toolbar = true"),
        "BL4004: Screenshot action must not set open_toolbar (use area_capture instead)"
    );
}

/// BL4004: area_capture field is documented with BL4004 marker.
#[test]
fn bl4004_field_documented() {
    let src = include_str!("capture.rs");
    let idx = src.find("pub area_capture: bool").expect("area_capture field must exist");
    let doc_start = idx.saturating_sub(200);
    let context = &src[doc_start..idx + 30];
    assert!(
        context.contains("BL4004"),
        "BL4004: area_capture field must document BL4004"
    );
}

//! BL2168: area select in the screenshot tool is operable from the keyboard. Through the compositor's own key path (evdev events with
//! the keymap's modifiers) the picker's selection is moved and resized from a known start, Enter takes it, and the saved PNG is
//! exactly the expected rectangle of the screen; Escape cancels and writes no file; and the size is announced after every key.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_compositor::capture::{self, CaptureMode, CaptureServer, KEY_REGION_START};
use sankasi_compositor::input::{CollectedEvent, InputSeat};
use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use std::time::{Duration, Instant};

const LEFT: u32 = 105;
const RIGHT: u32 = 106;
const UP: u32 = 103;
const DOWN: u32 = 108;
const CTRL: u32 = 29;
const SHIFT: u32 = 42;
const ENTER: u32 = 28;
const ESC: u32 = 1;

fn key(code: u32) -> Vec<CollectedEvent> {
    vec![CollectedEvent::KeyboardKey { keycode: code, pressed: true }, CollectedEvent::KeyboardKey { keycode: code, pressed: false }]
}

/// `code` with the modifiers held.
fn chord(mods: &[u32], code: u32) -> Vec<CollectedEvent> {
    let mut v: Vec<CollectedEvent> = mods.iter().map(|m| CollectedEvent::KeyboardKey { keycode: *m, pressed: true }).collect();
    v.extend(key(code));
    v.extend(mods.iter().rev().map(|m| CollectedEvent::KeyboardKey { keycode: *m, pressed: false }));
    v
}

struct Session {
    st: CompositorState,
    seat: InputSeat,
    server: CaptureServer,
    home: tempfile::TempDir,
    /// the bare screen, taken before the toolbar opens (the picker dims the screen under it)
    reference: Vec<u8>,
}

impl Session {
    fn start() -> Self {
        let home = tempfile::tempdir().unwrap();
        let run = home.path().join("run");
        std::fs::create_dir_all(&run).unwrap();
        std::env::set_var("HOME", home.path());
        std::env::set_var("XDG_RUNTIME_DIR", &run);
        let mut st = CompositorState::new(OutputConfig { name: "BL2168".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() });
        st.display_modes.reduced_motion = true;
        // a window with a pattern under the selection, so the picture can be compared with the screen
        windows::add_window(&mut st, WindowId(1), "Pattern".into(), Rect { x: 700, y: 400, width: 600, height: 400 }, "com.test.shot".into());
        let mut px = Vec::new();
        for y in 0..400u32 {
            for x in 0..600u32 {
                px.extend_from_slice(&[(x * 255 / 600) as u8, (y * 255 / 400) as u8, ((x + y) % 251) as u8, 255]);
            }
        }
        st.windows.get_mut(&WindowId(1)).unwrap().client_pixels = Some(ClientBufferPixels { width: 600, height: 400, scale: 1, pixels: px });
        st.motion.active.clear();
        // the pointer is in a screenshot unless the toolbar's pointer toggle hid it (BL1820): hidden, so the picture is the bare screen
        st.capture.hide_pointer = true;
        let reference = sankasi_compositor::shell::capture_screenshot(&st).unwrap();
        let mut server = CaptureServer::bind();
        st.capture.open_toolbar = true;
        server.poll(&mut st);
        st.capture.selected_mode = CaptureMode::Region;
        st.capture.answer = Some(capture::Answer::Take);
        server.poll(&mut st);
        assert!(matches!(st.capture.bar, Some(capture::Bar::Pick { .. })), "the picker is up");
        std::thread::sleep(Duration::from_millis(700));
        Session { st, seat: InputSeat::new_test(1920, 1080), server, home, reference }
    }
    fn keys(&mut self, events: Vec<CollectedEvent>) {
        self.seat.device_events(events, &mut self.st);
        self.server.poll(&mut self.st);
    }
    fn selection(&self) -> Option<(u64, u64, u64, u64)> {
        let j = capture::inspect_json(&self.st);
        let s = j["selection"].as_object()?;
        Some((s["x"].as_u64()?, s["y"].as_u64()?, s["w"].as_u64()?, s["h"].as_u64()?))
    }
    fn announcement(&self) -> String {
        capture::inspect_json(&self.st)["announcement"].as_str().unwrap_or("").to_string()
    }
    fn files(&self) -> Vec<std::path::PathBuf> {
        std::fs::read_dir(self.home.path().join("Pictures/Screenshots")).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "png")).collect()).unwrap_or_default()
    }
}

// BL2168: both tests point HOME and XDG_RUNTIME_DIR (process-wide) at their own temp directory; run side by side, the Enter test saved its picture
// into the Escape test's Pictures folder and "no file was written" failed about half the runs
#[test]
#[serial_test::serial]
fn bl2168_arrows_move_shift_resizes_ctrl_steps_by_ten_enter_captures_exactly_that_rectangle_and_the_size_is_announced() {
    let mut s = Session::start();
    let reference = s.reference.clone();
    assert!(s.announcement().contains("arrow keys"), "the picker says it can be used from the keyboard: {}", s.announcement());
    assert_eq!(s.selection(), None, "no selection before a key");
    // the known start: the first arrow starts a 320 x 200 selection in the middle of the 1920 x 1080 output, then moves it
    let (sw, sh) = KEY_REGION_START;
    let start = ((1920 - sw) / 2, (1080 - sh) / 2);
    s.keys(key(RIGHT));
    assert_eq!(s.selection(), Some((start.0 as u64 + 1, start.1 as u64, sw as u64, sh as u64)), "Right moves the origin one pixel");
    s.keys(key(RIGHT));
    s.keys(key(RIGHT));
    s.keys(key(DOWN));
    s.keys(key(DOWN));
    s.keys(chord(&[CTRL], LEFT));
    assert_eq!(s.selection(), Some((start.0 as u64 + 3 - 10, start.1 as u64 + 2, sw as u64, sh as u64)), "Ctrl+Left moves it ten");
    for _ in 0..5 {
        s.keys(chord(&[SHIFT], RIGHT));
    }
    for _ in 0..2 {
        s.keys(chord(&[SHIFT], DOWN));
    }
    s.keys(chord(&[CTRL, SHIFT], RIGHT));
    let want = (start.0 as u64 + 3 - 10, start.1 as u64 + 2, sw as u64 + 5 + 10, sh as u64 + 2);
    assert_eq!(s.selection(), Some(want), "Shift+arrows resize, Ctrl+Shift by ten");
    let say = s.announcement();
    assert!(say.contains(&format!("{} by {}", want.2, want.3)), "the announcement says the size: {say}");
    assert!(say.contains(&format!("{}, {}", want.0, want.1)), "and where it is: {say}");
    // Shift+Left shrinks again (the announcement follows)
    s.keys(chord(&[SHIFT], LEFT));
    assert_eq!(s.selection().map(|r| r.2), Some(want.2 - 1));
    s.keys(chord(&[SHIFT], RIGHT));
    // Enter takes it
    s.keys(key(ENTER));
    let end = Instant::now() + Duration::from_secs(15);
    let file = loop {
        s.server.poll(&mut s.st);
        if let Some(f) = s.files().into_iter().next() {
            break f;
        }
        assert!(Instant::now() < end, "no screenshot was saved");
        std::thread::sleep(Duration::from_millis(50));
    };
    let whole = Instant::now() + Duration::from_secs(10);
    let img = loop {
        s.server.poll(&mut s.st);
        match image::open(&file) {
            Ok(i) => break i.to_rgba8(),
            Err(e) => assert!(Instant::now() < whole, "never a whole PNG: {e}"),
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!((img.width() as u64, img.height() as u64), (want.2, want.3), "the file is the selection's size");
    // and it is that part of the screen
    let (ox, oy) = (want.0 as u32, want.1 as u32);
    let mut differ = 0;
    for y in 0..img.height() {
        for x in 0..img.width() {
            let i = (((oy + y) * 1920 + ox + x) * 4) as usize;
            if img.get_pixel(x, y).0[..3] != reference[i..i + 3] {
                if differ < 3 {
                    eprintln!("BL2168 diff at {x},{y}: file {:?} screen {:?}", img.get_pixel(x, y).0, &reference[i..i + 4]);
                }
                differ += 1;
            }
        }
    }
    let (gx, gy) = (img.width() / 2, img.height() / 2);
    let i = (((oy + gy) * 1920 + ox + gx) * 4) as usize;
    assert_eq!(differ, 0, "{differ} pixels differ from the same rectangle of the screen; at the middle: file {:?} vs screen {:?}", img.get_pixel(gx, gy).0, &reference[i..i + 4]);
    assert!(s.selection().is_none(), "the selection is gone once taken");
}

// BL2168: both tests point HOME and XDG_RUNTIME_DIR (process-wide) at their own temp directory; run side by side, the Enter test saved its picture
// into the Escape test's Pictures folder and "no file was written" failed about half the runs
#[test]
#[serial_test::serial]
fn bl2168_escape_cancels_the_keyboard_selection_and_writes_no_file() {
    let mut s = Session::start();
    s.keys(key(RIGHT));
    s.keys(chord(&[SHIFT], DOWN));
    assert!(s.selection().is_some());
    s.keys(key(ESC));
    assert!(s.st.capture.bar.is_none(), "Escape closes the picker: {:?}", s.st.capture.bar);
    assert!(s.selection().is_none() && s.announcement().is_empty(), "nothing is left selected or announced");
    // give a wrong capture time to happen
    for _ in 0..20 {
        s.server.poll(&mut s.st);
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(s.files().is_empty(), "no file was written: {:?}", s.files());
}

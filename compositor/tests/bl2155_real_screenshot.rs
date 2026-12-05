//! BL2155: the real screenshot path on a 1.5 scale output. The toolbar is opened and used as a person would (Region mode, a drag on
//! the screen) through the compositor's own capture state machine (`CaptureServer::poll`), and the saved PNG is read back: its
//! dimensions are the physical size of the region, nothing of the toolbar is in it, and a protected (capture-excluded) window's
//! colour is not in it, while the pattern the test drew is.
use sankasi_compositor::capture::{self, CaptureMode, CaptureServer};
use sankasi_compositor::or10::Protection;
use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use std::time::{Duration, Instant};

const EXCLUDED: [u8; 3] = [13, 222, 77];

fn window(st: &mut CompositorState, id: u64, at: Rect, pixels: impl Fn(u32, u32) -> [u8; 3]) {
    windows::add_window(st, WindowId(id), format!("Window {id}"), at, "com.test.shot".into());
    let mut px = Vec::with_capacity((at.width * at.height * 4) as usize);
    for y in 0..at.height {
        for x in 0..at.width {
            let c = pixels(x, y);
            px.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    st.windows.get_mut(&WindowId(id)).unwrap().client_pixels = Some(ClientBufferPixels { width: at.width, height: at.height, scale: 1, pixels: px });
    st.motion.active.remove(&WindowId(id));
}

#[test]
fn bl2155_a_region_screenshot_on_a_1_5_scale_output_is_physical_size_without_the_toolbar_or_excluded_windows() {
    let home = tempfile::tempdir().unwrap();
    let run = home.path().join("run");
    std::fs::create_dir_all(&run).unwrap();
    std::env::set_var("HOME", home.path());
    std::env::set_var("XDG_RUNTIME_DIR", &run);
    let mut st = CompositorState::new(OutputConfig { name: "BL2155".into(), physical_size: (1920, 1080), scale: 1.5, ..Default::default() });
    st.display_modes.reduced_motion = true;
    // a known pattern: stripes of three colours, 40 logical pixels wide
    let stripes = [[200u8, 30, 30], [30, 200, 30], [30, 30, 200]];
    window(&mut st, 1, Rect { x: 100, y: 120, width: 420, height: 300 }, |x, _| stripes[(x / 40 % 3) as usize]);
    // an excluded surface: a protected window with its own colour, overlapping the region
    window(&mut st, 2, Rect { x: 600, y: 120, width: 300, height: 300 }, |_, _| EXCLUDED);
    st.windows.get_mut(&WindowId(2)).unwrap().protection = Protection::Protected;

    let reference = sankasi_compositor::shell::capture_screenshot(&st).unwrap();
    assert!(!reference.chunks_exact(4).any(|p| p[..3] == EXCLUDED), "the screen itself already leaves the protected window out");

    let mut server = CaptureServer::bind();
    // Super+Shift+S: the toolbar
    st.capture.open_toolbar = true;
    server.poll(&mut st);
    assert!(st.capture.toolbar && st.capture.bar.is_some(), "the toolbar opens");
    let (pw, ph) = st.output.physical_size;
    let (pill, _items) = sankasi_compositor::shell::capture_ui::layout(pw, ph, sankasi_compositor::shell::remote_bar_scale(&st), &st);
    // the toolbar is drawn (a sanity check that "no toolbar pixels" can fail)
    let mut with_toolbar = reference.clone();
    assert!(sankasi_compositor::shell::capture_ui::draw_toolbar(&mut with_toolbar, pw, ph, sankasi_compositor::shell::remote_bar_scale(&st), &st), "the toolbar draws itself");
    assert_ne!(with_toolbar, reference, "and its pixels differ from the bare screen");
    // Region mode, Take: the picker
    st.capture.selected_mode = CaptureMode::Region;
    st.capture.answer = Some(capture::Answer::Take);
    server.poll(&mut st);
    assert!(matches!(st.capture.bar, Some(capture::Bar::Pick { .. })), "Take on Region mode asks for the region");
    std::thread::sleep(Duration::from_millis(700)); // the picker takes no press in its first half second
    // drag from the top left (clear of the toolbar) over the pattern and into the protected window, in logical pixels
    // (wide and tall enough to take in the toolbar, which sits at the bottom of the screen)
    let (x0, y0, x1, y1) = (5.0, 5.0, 1150.0, 700.0);
    assert!(capture::on_button(&mut st, 0x110, true, x0, y0), "the press is the picker's");
    assert!(capture::on_button(&mut st, 0x110, false, x1, y1), "so is the release");
    let region = st.capture.pick.expect("the drag picked a region");
    let k = 1.5;
    let want = ((x0 * k) as u32, (y0 * k) as u32, ((x1 - x0) * k) as u32, ((y1 - y0) * k) as u32);
    assert!(region.0.abs_diff(want.0) <= 1 && region.1.abs_diff(want.1) <= 1 && region.2.abs_diff(want.2) <= 2 && region.3.abs_diff(want.3) <= 2, "the region is in physical pixels: {region:?} vs {want:?}");
    // the capture runs and the file is written
    let shots = home.path().join("Pictures/Screenshots");
    let end = Instant::now() + Duration::from_secs(15);
    let file = loop {
        server.poll(&mut st);
        if let Some(f) = std::fs::read_dir(&shots).ok().and_then(|d| d.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "png"))) {
            break f;
        }
        assert!(Instant::now() < end, "no screenshot was saved");
        std::thread::sleep(Duration::from_millis(50));
    };
    // the file appears while the saving thread is still writing it: read it once it is whole
    let whole = Instant::now() + Duration::from_secs(10);
    let img = loop {
        server.poll(&mut st);
        match image::open(&file) {
            Ok(i) => break i.to_rgba8(),
            Err(e) => assert!(Instant::now() < whole, "the screenshot never became a whole PNG: {e}"),
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!((img.width(), img.height()), (region.2, region.3), "the file is the physical size of the region");
    assert!(img.width() > 1400, "and that is physical, not logical, pixels: {}", img.width());
    // the toolbar's rectangle holds the bare screen, not the toolbar
    let (px0, py0) = (pill.0.max(region.0), pill.1.max(region.1));
    let (px1, py1) = ((pill.0 + pill.2).min(region.0 + region.2), (pill.1 + pill.3).min(region.1 + region.3));
    assert!(px1 > px0 && py1 > py0, "the toolbar lies inside the region: pill {pill:?}, region {region:?}");
    let mut differ = 0;
    for y in py0..py1 {
        for x in px0..px1 {
            let got = img.get_pixel(x - region.0, y - region.1).0;
            let i = ((y * pw + x) * 4) as usize;
            if got[..3] != reference[i..i + 3] {
                differ += 1;
            }
        }
    }
    assert_eq!(differ, 0, "{differ} pixels inside the toolbar's rectangle differ from the bare screen");
    // the excluded window's colour is nowhere in the file; the pattern is
    assert!(!img.pixels().any(|p| p.0[..3] == EXCLUDED), "a protected window's colour is in the screenshot");
    for (i, c) in stripes.iter().enumerate() {
        assert!(img.pixels().any(|p| p.0[..3] == *c), "stripe {i} of the pattern is in the screenshot");
    }
}

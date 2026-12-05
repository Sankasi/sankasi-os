//! BL2154: the overview's entry and exit motion on real windows, frame by frame (60 Hz): each window travels continuously from its
//! own place to its thumbnail over the `overview.enter` run and back over `overview.exit`, never jumping, and a zoom turned round
//! midway continues from the picture on screen and lands exactly on the windows' own places. The clock is simulated (one frame is
//! 16.7 ms of the run whatever the machine is doing); only the overview's own code decides what is drawn at each instant.
use sankasi_compositor::shell::overview;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use std::time::{Duration, Instant};

const FRAME_MS: f64 = 1000.0 / 60.0;

fn state() -> CompositorState {
    let mut st = CompositorState::new(OutputConfig { name: "BL2154".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() });
    st.display_modes.reduced_motion = false;
    for (id, (x, y, w, h)) in [(1u64, (60, 80, 700, 500)), (2, (500, 200, 640, 420)), (3, (1000, 120, 800, 600))] {
        windows::add_window(&mut st, WindowId(id), format!("Window {id}"), Rect { x, y, width: w, height: h }, "com.test.overview".into());
    }
    st.motion.active.clear();
    st.motion.ghosts.clear();
    st
}

type Frame = Vec<(WindowId, Rect)>;

/// How far into its run the overview is (ms since it started opening, and since it started closing).
#[derive(Clone, Copy, Debug)]
struct Clock {
    open: f64,
    close: Option<f64>,
}

/// Read the clock the overview has now (right after a call that set it).
fn read(st: &CompositorState) -> Clock {
    let now = Instant::now();
    let ov = st.overview.as_ref().expect("the overview is up");
    let ms = |t: Instant| now.saturating_duration_since(t).as_secs_f64() * 1000.0;
    Clock { open: ms(ov.opened), close: ov.closing.map(ms) }
}

/// Put the overview's own clock at `c`, as of this instant.
fn freeze(st: &mut CompositorState, c: Clock) {
    let now = Instant::now();
    let back = |ms: f64| now.checked_sub(Duration::from_secs_f64(ms / 1000.0)).unwrap();
    if let Some(ov) = st.overview.as_mut() {
        ov.opened = back(c.open);
        ov.closing = c.close.map(back);
    }
}

/// The rectangle each window is drawn at when the overview's clock reads `c`.
fn rects(st: &mut CompositorState, c: Clock) -> Frame {
    let l = overview::layout_now(st).expect("a layout");
    freeze(st, c);
    let ov = st.overview.as_ref().unwrap();
    let pose = overview::pose(st, ov);
    l.thumbs.iter().map(|t| (t.id, overview::drawn_rect(t, &pose))).collect()
}

fn coords(r: &Rect) -> [f64; 4] {
    [r.x as f64, r.y as f64, r.width as f64, r.height as f64]
}

/// Whether two frames are the same picture to within `px` pixels.
fn close_to(a: &Frame, b: &Frame, px: f64) -> bool {
    a.iter().zip(b.iter()).all(|((_, x), (_, y))| coords(x).iter().zip(coords(y)).all(|(p, q)| (p - q).abs() <= px))
}

/// Sample frame by frame from clock `c` until the overview is gone or `max_ms` has run.
fn run(st: &mut CompositorState, mut c: Clock, max_ms: f64) -> Vec<Frame> {
    let mut frames = Vec::new();
    let mut t = 0.0;
    while t <= max_ms && st.overview.is_some() {
        frames.push(rects(st, c));
        c.open += FRAME_MS;
        c.close = c.close.map(|x| x + FRAME_MS);
        freeze(st, c);
        overview::tick(st);
        t += FRAME_MS;
    }
    frames
}

/// The largest share of the whole travel one frame may cover: the steepest part of the event's curve over one frame of its run, and a
/// quarter on top.
fn frame_share(event: &str, st: &CompositorState) -> f64 {
    let plan = sankasi_motion::plan(event, &windows::motion::settings(st));
    let du = FRAME_MS / plan.duration_ms;
    let steepest = (0..400).map(|i| { let u = i as f64 / 400.0; (plan.curve.eval((u + du).min(1.0)) - plan.curve.eval(u)).abs() }).fold(0.0, f64::max);
    steepest * 1.25
}

/// Every window's travel from the first frame towards `target`: each coordinate monotone, no frame covering more than `share` of the
/// distance (one frame's expected step on the event's curve).
#[track_caller]
fn assert_travels(frames: &[Frame], target: &[(WindowId, Rect)], share: f64, what: &str) {
    for (id, goal) in target {
        let path: Vec<[f64; 4]> = frames.iter().map(|f| coords(&f.iter().find(|(w, _)| w == id).unwrap().1)).collect();
        let (a, b) = (path[0], coords(goal));
        for c in 0..4 {
            let dist = (b[c] - a[c]).abs();
            let dir = (b[c] - a[c]).signum();
            for w in path.windows(2) {
                let step = (w[1][c] - w[0][c]) * dir;
                assert!(step >= -1.0, "{what}: window {id:?} coordinate {c} moves backwards by {step}: {path:?}");
                assert!(step <= dist * share + 1.5, "{what}: window {id:?} coordinate {c} jumps by {step} of {dist} in one frame (allowed {:.0}%): {path:?}", share * 100.0);
            }
        }
    }
}

#[test]
fn bl2154_entering_moves_each_window_continuously_to_its_thumbnail_and_exiting_returns_it_exactly() {
    let mut st = state();
    let geometry: Vec<Rect> = (1..=3).map(|id| st.windows[&WindowId(id)].geometry).collect();
    overview::open(&mut st);
    // where each window is drawn at rest (its frame, the title bar included) and where its thumbnail is
    let l = overview::layout_now(&st).unwrap();
    let home: Frame = l.thumbs.iter().map(|t| (t.id, t.home)).collect();
    let slots: Frame = l.thumbs.iter().map(|t| (t.id, t.rect)).collect();
    let (enter_share, exit_share) = (frame_share("overview.enter", &st), frame_share("overview.exit", &st));
    // enter, from the first instant of the run
    let frames = run(&mut st, Clock { open: 0.0, close: None }, 400.0);
    assert!(frames.len() >= 10, "an animated entry is many frames, not a cut: {}", frames.len());
    assert_eq!(frames[0], home, "the first frame is every window where it is");
    let landed = frames.iter().position(|f| f == &slots).expect("the windows reach their thumbnails");
    let landed_ms = landed as f64 * FRAME_MS;
    assert!((150.0..=260.0).contains(&landed_ms), "the entry takes about its run: landed at {landed_ms:.0} ms");
    assert_travels(&frames[..=landed], &slots, enter_share, "enter");
    // exit
    overview::close(&mut st, None);
    let out = run(&mut st, Clock { open: 1000.0, close: Some(0.0) }, 400.0);
    assert!(out.len() >= 10, "an animated exit: {}", out.len());
    assert_eq!(out[0], slots, "the exit starts from the thumbnails");
    assert_travels(&out, &home, exit_share, "exit");
    assert!(st.overview.is_none(), "the overview is gone once the exit has run");
    assert!(close_to(out.last().unwrap(), &home, 8.0), "the last drawn frame is at the windows' own places: {:?}", out.last());
    for (i, g) in geometry.iter().enumerate() {
        assert_eq!(st.windows[&WindowId(i as u64 + 1)].geometry, *g, "window {} never moved", i + 1);
    }
}

#[test]
fn bl2154_an_entry_turned_round_at_110_ms_continues_from_where_it_is_and_lands_on_the_originals() {
    let mut st = state();
    overview::open(&mut st);
    let home: Frame = overview::layout_now(&st).unwrap().thumbs.iter().map(|t| (t.id, t.home)).collect();
    let exit_share = frame_share("overview.exit", &st);
    // 110 ms in: the windows are part of the way there
    let at_110 = Clock { open: 110.0, close: None };
    let mid = rects(&mut st, at_110);
    assert_ne!(mid, home, "110 ms in, the windows have moved");
    overview::close(&mut st, None);
    let turned = read(&st);
    let out = run(&mut st, turned, 500.0);
    // no jump at the turn: the first frame of the exit is the picture that was on screen
    assert!(close_to(&out[0], &mid, 3.0), "the exit starts from the picture at the turn: {:?} vs {mid:?}", out[0]);
    assert_travels(&out, &home, exit_share, "turned round");
    assert!(st.overview.is_none());
    assert!(close_to(out.last().unwrap(), &home, 8.0), "lands on the windows' own places: {:?}", out.last());

    // and the other way: an exit turned round into an entry again
    let mut st = state();
    overview::open(&mut st);
    let all_in = Clock { open: 400.0, close: None };
    freeze(&mut st, all_in);
    overview::close(&mut st, None);
    let closing = Clock { open: 500.0, close: Some(100.0) };
    let mid = rects(&mut st, closing);
    overview::open(&mut st);
    assert!(overview::is_open(&st));
    let resumed = read(&st);
    let first = rects(&mut st, resumed);
    assert!(close_to(&first, &mid, 3.0), "opening again continues from the picture on screen: {first:?} vs {mid:?}");
}

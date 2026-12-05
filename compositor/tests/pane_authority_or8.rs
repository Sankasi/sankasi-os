//! OR8 step 3b-4 (docs/design/pane-split.md), headless: when the person closes the focused window, an authority Pane decides who
//! gets the focus. The compositor holds the hand-over back for at most `HANDOVER_DEADLINE`, takes Pane's `Focus` transaction when
//! it comes, and makes its own choice when Pane is silent, goes away, is not connected, is only a shadow, or the switch is off.
use sankasi_compositor::layout_tx::{self, HANDOVER_DEADLINE};
use sankasi_compositor::pane_link::PaneLink;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use sankasi_pane::protocol::authority_hello_line;
use sankasi_pane::{Mode, PaneModel, Service};
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

fn state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Three windows, focused in the order 1, 2, 3 (3 has the focus).
fn three() -> CompositorState {
    let mut s = state();
    for (id, app) in [(1u64, "files"), (2, "mail"), (3, "notes")] {
        windows::add_window(
            &mut s,
            WindowId(id),
            app.into(),
            Rect {
                x: 10 * id as i32,
                y: 40,
                width: 640,
                height: 480,
            },
            app.into(),
        );
    }
    for id in [1, 2, 3] {
        windows::set_focus(&mut s, Some(WindowId(id)));
    }
    s
}

fn bind(authority: bool) -> (tempfile::TempDir, PaneLink) {
    let dir = tempfile::tempdir().unwrap();
    let mut link = PaneLink::bind(&dir.path().join("run").join("pane.sock")).unwrap();
    link.set_authority_enabled(authority);
    (dir, link)
}

/// One pass of the main loop.
fn pass(s: &mut CompositorState, link: &mut PaneLink) {
    layout_tx::commit(s);
    link.poll(s);
}

/// Passes until `done` holds, at most five seconds.
fn until(
    s: &mut CompositorState,
    link: &mut PaneLink,
    done: impl Fn(&CompositorState) -> bool,
) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        pass(s, link);
        if done(s) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

/// A real Pane service in authority mode on the link.
fn spawn_authority(link: &PaneLink, dir: &std::path::Path) -> std::thread::JoinHandle<Service> {
    let stream = UnixStream::connect(link.path()).unwrap();
    let reader = std::io::BufReader::new(stream.try_clone().unwrap());
    let state_file = dir.join("pane-state.json");
    let mut writer = stream;
    writer.write_all(authority_hello_line().as_bytes()).unwrap();
    writer.write_all(b"\n").unwrap();
    std::thread::spawn(move || {
        let mut svc = Service::new(PaneModel::new(), Mode::Authority, Some(state_file));
        let _ = sankasi_pane::serve(&mut svc, reader, writer);
        svc
    })
}

#[test]
fn an_authority_pane_decides_who_gets_the_focus_after_a_close() {
    let (d, mut link) = bind(true);
    let mut s = three();
    let handle = spawn_authority(&link, d.path());
    // the service learns the windows and the focus history first
    assert!(until(&mut s, &mut link, |s| s.layout.authority));
    std::thread::sleep(Duration::from_millis(100));
    pass(&mut s, &mut link);
    windows::remove_window(&mut s, WindowId(3));
    assert_eq!(s.focused_window, None, "held back for Pane");
    assert!(s.layout.waiting_for_pane());
    assert!(until(&mut s, &mut link, |s| s.focused_window.is_some()));
    assert_eq!(s.focused_window, Some(WindowId(2)));
    assert!(!s.layout.waiting_for_pane());
    assert_eq!(
        s.layout.handover_fallbacks, 0,
        "Pane answered; the compositor did not decide"
    );
    assert!(s.layout.applied >= 1);
    drop(link);
    let svc = handle.join().unwrap();
    assert_eq!(svc.model().mru().first().copied(), Some(2));
}

#[test]
fn the_switch_is_off_by_default_so_the_compositor_decides_even_for_an_authority_pane() {
    let (d, mut link) = bind(false);
    let mut s = three();
    let handle = spawn_authority(&link, d.path());
    std::thread::sleep(Duration::from_millis(100));
    pass(&mut s, &mut link);
    windows::remove_window(&mut s, WindowId(3));
    assert_eq!(s.focused_window, Some(WindowId(2)), "no waiting");
    assert!(!s.layout.authority);
    assert_eq!(s.layout.handover_fallbacks, 0);
    drop(link);
    let _ = handle.join().unwrap();
}

#[test]
fn nobody_connected_means_the_compositor_decides_at_once() {
    let (_d, mut link) = bind(true);
    let mut s = three();
    pass(&mut s, &mut link);
    windows::remove_window(&mut s, WindowId(3));
    assert_eq!(s.focused_window, Some(WindowId(2)));
    assert!(!s.layout.waiting_for_pane());
}

#[test]
fn a_shadow_pane_never_makes_the_compositor_wait() {
    let (_d, mut link) = bind(true);
    let mut s = three();
    let _shadow = UnixStream::connect(link.path()).unwrap(); // connected, but never said it is the authority
    std::thread::sleep(Duration::from_millis(50));
    pass(&mut s, &mut link);
    assert!(link.connected());
    windows::remove_window(&mut s, WindowId(3));
    assert_eq!(s.focused_window, Some(WindowId(2)));
    assert!(!s.layout.authority);
}

#[test]
fn a_silent_authority_pane_is_waited_for_only_until_the_deadline() {
    let (_d, mut link) = bind(true);
    let mut s = three();
    let mut raw = UnixStream::connect(link.path()).unwrap();
    raw.write_all(authority_hello_line().as_bytes()).unwrap();
    raw.write_all(b"\n").unwrap();
    assert!(until(&mut s, &mut link, |s| s.layout.authority));
    windows::remove_window(&mut s, WindowId(3));
    pass(&mut s, &mut link);
    assert_eq!(s.focused_window, None, "still inside the deadline");
    std::thread::sleep(HANDOVER_DEADLINE + Duration::from_millis(50));
    pass(&mut s, &mut link);
    assert_eq!(
        s.focused_window,
        Some(WindowId(2)),
        "the compositor's own choice"
    );
    assert_eq!(s.layout.handover_fallbacks, 1);
    assert!(!s.layout.waiting_for_pane());
    drop(raw);
}

#[test]
fn a_pane_that_goes_away_while_the_compositor_waits_hands_the_choice_back_at_once() {
    let (_d, mut link) = bind(true);
    let mut s = three();
    let mut raw = UnixStream::connect(link.path()).unwrap();
    raw.write_all(authority_hello_line().as_bytes()).unwrap();
    raw.write_all(b"\n").unwrap();
    assert!(until(&mut s, &mut link, |s| s.layout.authority));
    windows::remove_window(&mut s, WindowId(3));
    assert_eq!(s.focused_window, None);
    drop(raw);
    assert!(until(&mut s, &mut link, |s| s.focused_window.is_some()));
    assert_eq!(s.focused_window, Some(WindowId(2)));
    assert_eq!(s.layout.handover_fallbacks, 1);
}

#[test]
fn a_person_who_takes_the_focus_while_the_compositor_waits_keeps_it() {
    let (_d, mut link) = bind(true);
    let mut s = three();
    let mut raw = UnixStream::connect(link.path()).unwrap();
    raw.write_all(authority_hello_line().as_bytes()).unwrap();
    raw.write_all(b"\n").unwrap();
    assert!(until(&mut s, &mut link, |s| s.layout.authority));
    windows::remove_window(&mut s, WindowId(3));
    windows::set_focus(&mut s, Some(WindowId(1)));
    std::thread::sleep(HANDOVER_DEADLINE + Duration::from_millis(50));
    pass(&mut s, &mut link);
    assert_eq!(s.focused_window, Some(WindowId(1)));
    assert_eq!(s.layout.handover_fallbacks, 0);
    assert!(!s.layout.waiting_for_pane());
}

//! OR8 step 3b (docs/design/pane-split.md), headless: the compositor's end of the Pane link on a real Unix socket. A connecting
//! Pane gets Hello, the windows, the usable area and the focus; after that it gets what changed; the transactions it sends are
//! applied by the layout queue and answered; a restart of Pane (drop and reconnect) moves no window; a Pane that does not read
//! or sends garbage cannot stall the compositor.
use sankasi_compositor::layout_tx;
use sankasi_compositor::pane_link::{PaneLink, MAX_OUTBOX};
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use sankasi_pane::protocol::*;
use sankasi_pane::{Mode, PaneModel, Rect as PRect, Service};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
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

fn add(s: &mut CompositorState, id: u64, app: &str) {
    windows::add_window(
        s,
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

#[derive(Debug, PartialEq)]
enum Msg {
    Ev(Event),
    Rep(Reply),
}

struct Client {
    stream: UnixStream,
    buf: Vec<u8>,
}

impl Client {
    fn connect(link: &PaneLink) -> Client {
        let stream = UnixStream::connect(link.path()).unwrap();
        stream.set_nonblocking(true).unwrap();
        Client {
            stream,
            buf: vec![],
        }
    }

    /// Everything the compositor has sent so far.
    fn messages(&mut self) -> Vec<Msg> {
        let mut tmp = [0u8; 65536];
        loop {
            match self.stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => self.buf.extend_from_slice(&tmp[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => panic!("{e}"),
            }
        }
        let mut out = vec![];
        while let Some(nl) = self.buf.iter().position(|b| *b == b'\n') {
            let rest = self.buf.split_off(nl + 1);
            let line = String::from_utf8(std::mem::replace(&mut self.buf, rest)).unwrap();
            out.push(match decode_line::<Event>(&line) {
                Ok(e) => Msg::Ev(e),
                Err(_) => {
                    Msg::Rep(decode_line::<Reply>(&line).unwrap_or_else(|e| panic!("{line}: {e}")))
                }
            });
        }
        out
    }

    fn send(&mut self, line: &str) {
        self.stream.write_all(line.as_bytes()).unwrap();
        self.stream.write_all(b"\n").unwrap();
    }

    fn closed(&mut self) -> bool {
        let mut b = [0u8; 1];
        matches!(self.stream.read(&mut b), Ok(0))
    }
}

fn events(msgs: Vec<Msg>) -> Vec<Event> {
    msgs.into_iter()
        .filter_map(|m| match m {
            Msg::Ev(e) => Some(e),
            Msg::Rep(_) => None,
        })
        .collect()
}

fn bind() -> (tempfile::TempDir, PaneLink) {
    let dir = tempfile::tempdir().unwrap();
    let link = PaneLink::bind(&dir.path().join("run").join("pane.sock")).unwrap();
    (dir, link)
}

fn geo(id: u64, w: u32, h: u32) -> Op {
    Op::Geometry {
        id,
        rect: PRect {
            x: 5,
            y: 6,
            width: w,
            height: h,
        },
    }
}

#[test]
fn the_socket_is_private() {
    let (dir, link) = bind();
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(link.path()), 0o600);
    assert_eq!(mode(&dir.path().join("run")), 0o700);
    // a second compositor cannot take the socket from a live one
    let err = PaneLink::bind(link.path())
        .err()
        .expect("the socket is in use");
    assert_eq!(err.kind(), ErrorKind::AddrInUse);
}

#[test]
fn a_stale_socket_file_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pane.sock");
    drop(std::os::unix::net::UnixListener::bind(&path).unwrap()); // a listener that went away, leaving its file
    assert!(path.exists());
    let link = PaneLink::bind(&path).unwrap();
    assert!(link.path().exists());
}

#[test]
fn a_connecting_pane_gets_hello_the_windows_the_usable_area_and_the_focus() {
    let (_d, mut link) = bind();
    let mut s = state();
    add(&mut s, 1, "org.sankasi.files");
    add(&mut s, 2, "org.sankasi.mail");
    windows::set_focus(&mut s, Some(WindowId(2)));
    let mut c = Client::connect(&link);
    link.poll(&mut s);
    assert!(link.connected());
    let ev = events(c.messages());
    assert_eq!(
        ev[0],
        Event::Hello {
            protocol: PROTOCOL_VERSION
        }
    );
    match &ev[1] {
        Event::Windows { windows } => {
            let ids: Vec<u64> = windows.iter().map(|w| w.id).collect();
            assert_eq!(ids, [1, 2]);
            assert_eq!(windows[0].app_id, "org.sankasi.files");
            assert_eq!(
                windows[0].geometry,
                PRect {
                    x: 10,
                    y: 40,
                    width: 640,
                    height: 480
                }
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(ev[2], Event::Usable { .. }));
    assert_eq!(ev[3], Event::FocusChanged { id: Some(2) });
    assert_eq!(
        ev.len(),
        4,
        "the focus history here is one window, which is also the focus"
    );
    assert_eq!(link.connects, 1);
}

#[test]
fn the_greeting_replays_the_order_the_focus_came_in_oldest_first() {
    let (_d, mut link) = bind();
    let mut s = state();
    for id in 1..=3 {
        add(&mut s, id, "a");
    }
    for id in [1, 2, 3, 2] {
        windows::set_focus(&mut s, Some(WindowId(id)));
    }
    let mut c = Client::connect(&link);
    link.poll(&mut s);
    let focus: Vec<Option<u64>> = events(c.messages())
        .into_iter()
        .filter_map(|e| match e {
            Event::FocusChanged { id } => Some(id),
            _ => None,
        })
        .collect();
    assert_eq!(
        focus,
        [Some(1), Some(3), Some(2)],
        "newest last: window 2 has it now"
    );
    // with nothing ever focused, one message says nobody has it
    let (_d2, mut link2) = bind();
    let mut s2 = state();
    add(&mut s2, 1, "a");
    let mut c2 = Client::connect(&link2);
    link2.poll(&mut s2);
    let focus: Vec<_> = events(c2.messages())
        .into_iter()
        .filter(|e| matches!(e, Event::FocusChanged { .. }))
        .collect();
    assert_eq!(focus, [Event::FocusChanged { id: None }]);
}

#[test]
fn after_that_it_gets_what_changed_closes_before_the_focus_that_follows() {
    let (_d, mut link) = bind();
    let mut s = state();
    add(&mut s, 1, "a");
    add(&mut s, 2, "b");
    windows::set_focus(&mut s, Some(WindowId(1)));
    windows::set_focus(&mut s, Some(WindowId(2)));
    let mut c = Client::connect(&link);
    link.poll(&mut s);
    c.messages();
    link.poll(&mut s);
    assert!(c.messages().is_empty(), "nothing changed, nothing is sent");
    // a window opens
    add(&mut s, 3, "c");
    link.poll(&mut s);
    assert_eq!(
        events(c.messages()),
        [Event::WindowOpened {
            id: 3,
            app_id: "c".into(),
            geometry: PRect {
                x: 30,
                y: 40,
                width: 640,
                height: 480
            }
        }]
    );
    // one moves, one is minimised
    s.windows.get_mut(&WindowId(1)).unwrap().geometry.x = 99;
    s.windows.get_mut(&WindowId(3)).unwrap().minimized = true;
    link.poll(&mut s);
    assert_eq!(
        events(c.messages()),
        [
            Event::WindowGeometry {
                id: 1,
                geometry: PRect {
                    x: 99,
                    y: 40,
                    width: 640,
                    height: 480
                }
            },
            Event::WindowMinimized {
                id: 3,
                minimized: true
            },
        ]
    );
    // the focused window closes: the compositor hands the focus on; Pane hears the close, then the focus
    windows::remove_window(&mut s, WindowId(2));
    link.poll(&mut s);
    assert_eq!(
        events(c.messages()),
        [
            Event::WindowClosed { id: 2 },
            Event::FocusChanged { id: Some(1) }
        ]
    );
}

#[test]
fn a_transaction_is_applied_on_the_tick_and_the_reply_comes_back() {
    let (_d, mut link) = bind();
    let mut s = state();
    add(&mut s, 1, "a");
    let mut c = Client::connect(&link);
    link.poll(&mut s);
    c.messages();
    let tx = Transaction {
        seq: 1,
        frame: None,
        ops: vec![geo(1, 800, 600)],
    };
    c.send(&encode_line(&tx));
    link.poll(&mut s); // the line is read and queued
    assert_eq!(
        s.windows[&WindowId(1)].geometry.width,
        640,
        "not applied before the tick"
    );
    layout_tx::commit(&mut s); // the layout-commit phase of the frame
    assert_eq!(s.windows[&WindowId(1)].geometry.width, 800);
    link.poll(&mut s); // the reply, and the change the compositor now reports
    let msgs = c.messages();
    assert!(
        msgs.contains(&Msg::Rep(Reply::Applied { seq: 1 })),
        "{msgs:?}"
    );
    assert!(
        msgs.contains(&Msg::Ev(Event::WindowGeometry {
            id: 1,
            geometry: PRect {
                x: 5,
                y: 6,
                width: 800,
                height: 600
            }
        })),
        "{msgs:?}"
    );
}

#[test]
fn a_transaction_that_cannot_be_applied_is_refused_whole_and_answered() {
    let (_d, mut link) = bind();
    let mut s = state();
    add(&mut s, 1, "a");
    let mut c = Client::connect(&link);
    link.poll(&mut s);
    c.messages();
    c.send(&encode_line(&Transaction {
        seq: 1,
        frame: None,
        ops: vec![geo(1, 800, 600), geo(9, 800, 600)],
    }));
    link.poll(&mut s);
    layout_tx::commit(&mut s);
    link.poll(&mut s);
    let msgs = c.messages();
    assert!(
        msgs.contains(&Msg::Rep(Reply::Rejected {
            seq: 1,
            reason: "no window 9".into()
        })),
        "{msgs:?}"
    );
    assert_eq!(s.windows[&WindowId(1)].geometry.width, 640);
}

#[test]
fn lines_that_are_not_transactions_are_counted_and_do_nothing() {
    let (_d, mut link) = bind();
    let mut s = state();
    add(&mut s, 1, "a");
    let mut c = Client::connect(&link);
    link.poll(&mut s);
    c.messages();
    c.send("garbage");
    c.send("{\"seq\":1}");
    c.send("");
    link.poll(&mut s);
    assert_eq!(link.bad_lines, 2);
    assert!(link.connected());
    assert_eq!(s.layout.queued(), 0);
}

#[test]
fn a_new_pane_replaces_the_old_one_and_gets_the_whole_picture_again() {
    let (_d, mut link) = bind();
    let mut s = state();
    add(&mut s, 1, "a");
    let mut first = Client::connect(&link);
    link.poll(&mut s);
    first.messages();
    let before: Vec<_> = s.windows.values().map(|w| (w.id.0, w.geometry)).collect();
    // Pane restarts: a new connection while the old one is still there
    let mut second = Client::connect(&link);
    link.poll(&mut s);
    assert!(first.closed(), "the old connection is closed");
    let ev = events(second.messages());
    assert_eq!(
        ev[0],
        Event::Hello {
            protocol: PROTOCOL_VERSION
        }
    );
    assert!(matches!(&ev[1], Event::Windows { windows } if windows.len() == 1));
    assert_eq!((link.connects, link.dropped), (2, 1));
    let after: Vec<_> = s.windows.values().map(|w| (w.id.0, w.geometry)).collect();
    assert_eq!(before, after, "no window moved");
}

#[test]
fn a_pane_that_goes_away_changes_nothing_and_the_next_one_reattaches() {
    let (_d, mut link) = bind();
    let mut s = state();
    add(&mut s, 1, "a");
    add(&mut s, 2, "b");
    windows::set_focus(&mut s, Some(WindowId(1)));
    let c = Client::connect(&link);
    link.poll(&mut s);
    drop(c);
    link.poll(&mut s);
    assert!(!link.connected());
    // with nobody connected the compositor goes on: windows open, close and move, the focus follows the compositor's own policy
    add(&mut s, 3, "c");
    windows::remove_window(&mut s, WindowId(1));
    layout_tx::submit(
        &mut s,
        Transaction {
            seq: 1,
            frame: None,
            ops: vec![geo(2, 700, 500)],
        },
    );
    link.poll(&mut s);
    assert!(
        s.layout.take_replies().is_empty(),
        "replies nobody can read are not kept"
    );
    // a new Pane gets what is true now
    let mut c2 = Client::connect(&link);
    link.poll(&mut s);
    match &events(c2.messages())[1] {
        Event::Windows { windows } => {
            assert_eq!(windows.iter().map(|w| w.id).collect::<Vec<_>>(), [2, 3])
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_line_that_never_ends_drops_the_connection() {
    let (_d, mut link) = bind();
    let mut s = state();
    let mut c = Client::connect(&link);
    link.poll(&mut s);
    c.messages();
    let chunk = vec![b'x'; 64 * 1024];
    let mut dropped = false;
    for _ in 0..40 {
        if c.stream.write_all(&chunk).is_err() {
            break;
        }
        link.poll(&mut s);
        if !link.connected() {
            dropped = true;
            break;
        }
    }
    assert!(dropped, "a line past the limit is refused");
}

#[test]
fn a_pane_that_never_reads_is_dropped_without_stalling_the_compositor() {
    let (_d, mut link) = bind();
    let mut s = state();
    for id in 1..=2000 {
        add(&mut s, id, "app");
    }
    let _silent = Client::connect(&link); // connects and never reads
    link.poll(&mut s);
    let mut slowest = Duration::ZERO;
    let mut dropped_after = None;
    for round in 0..400u32 {
        for w in s.windows.values_mut() {
            w.geometry.x = round as i32; // every window moves: thousands of events a pass
        }
        let t = Instant::now();
        link.poll(&mut s);
        slowest = slowest.max(t.elapsed());
        if !link.connected() {
            dropped_after = Some(round);
            break;
        }
    }
    assert!(
        dropped_after.is_some(),
        "the unsent bytes passed {MAX_OUTBOX} and the connection was dropped"
    );
    assert!(
        slowest < Duration::from_millis(500),
        "a pass never waited for the reader: {slowest:?}"
    );
    assert_eq!(link.dropped, 1);
}

#[test]
fn the_real_pane_service_against_the_real_link_mirrors_and_predicts() {
    let (_d, mut link) = bind();
    let mut s = state();
    for (id, app) in [(1, "files"), (2, "mail"), (3, "notes")] {
        add(&mut s, id, app);
    }
    for id in [1, 2, 3] {
        windows::set_focus(&mut s, Some(WindowId(id)));
    }
    let stream = UnixStream::connect(link.path()).unwrap();
    let reader = std::io::BufReader::new(stream.try_clone().unwrap());
    let state_file = _d.path().join("pane-state.json");
    let handle = std::thread::spawn(move || {
        let mut svc = Service::new(PaneModel::new(), Mode::Shadow, Some(state_file));
        let _ = sankasi_pane::serve(&mut svc, reader, stream);
        svc
    });
    // drive the compositor: the service sees the windows, then a focused window closes and the compositor hands the focus on
    let deadline = Instant::now() + Duration::from_secs(10);
    link.poll(&mut s);
    std::thread::sleep(Duration::from_millis(100));
    windows::remove_window(&mut s, WindowId(3)); // focused: the compositor gives the focus to 2
    link.poll(&mut s);
    std::thread::sleep(Duration::from_millis(100));
    windows::remove_window(&mut s, WindowId(2)); // and then to 1
    link.poll(&mut s);
    std::thread::sleep(Duration::from_millis(100));
    drop(link); // the compositor goes away: the service's read ends
    assert!(Instant::now() < deadline);
    let svc = handle.join().unwrap();
    let st = svc.stats();
    assert_eq!(
        (st.focus_agreed, st.focus_disagreed),
        (2, 0),
        "Pane predicted both hand-overs: {st:?}"
    );
    assert_eq!(svc.model().mru(), [1]);
    assert_eq!(svc.focused(), Some(1));
}

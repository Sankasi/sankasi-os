use sankasi_pane::protocol::*;
use sankasi_pane::*;
use std::io::{BufRead, BufReader, Cursor, Write};
use std::os::unix::net::UnixListener;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn r(x: i32, y: i32, w: u32, h: u32) -> Rect {
    Rect {
        x,
        y,
        width: w,
        height: h,
    }
}

fn lines(events: &[Event]) -> Vec<u8> {
    let mut out = String::new();
    for e in events {
        out.push_str(&encode_line(e));
        out.push('\n');
    }
    out.into_bytes()
}

fn live(id: WindowId, app: &str) -> LiveWindow {
    LiveWindow {
        id,
        app_id: app.into(),
        geometry: r(0, 0, 640, 480),
        minimized: false,
    }
}

fn run(svc: &mut Service, events: &[Event]) -> Result<Vec<u8>, ServeError> {
    let mut out = Vec::new();
    serve(svc, Cursor::new(lines(events)), &mut out)?;
    Ok(out)
}

fn hello() -> Event {
    Event::Hello {
        protocol: PROTOCOL_VERSION,
    }
}

#[test]
fn the_first_message_must_be_a_hello_of_this_protocol() {
    let mut s = Service::new(PaneModel::new(), Mode::Shadow, None);
    assert!(run(&mut s, &[hello(), Event::Tick { frame: 1 }]).is_ok());
    let mut s = Service::new(PaneModel::new(), Mode::Shadow, None);
    let e = run(&mut s, &[Event::Hello { protocol: 99 }]).unwrap_err();
    assert!(
        matches!(e, ServeError::Handshake(ref m) if m.contains("99")),
        "{e}"
    );
    let e = run(&mut s, &[Event::Tick { frame: 1 }]).unwrap_err();
    assert!(matches!(e, ServeError::Handshake(_)));
    let e = serve(&mut s, Cursor::new(b"garbage\n".to_vec()), Vec::new()).unwrap_err();
    assert!(matches!(e, ServeError::Handshake(_)));
}

#[test]
fn events_build_the_model_and_a_closed_window_leaves_it() {
    let mut s = Service::new(PaneModel::new(), Mode::Shadow, None);
    run(
        &mut s,
        &[
            hello(),
            Event::Usable {
                area: r(0, 30, 1920, 1000),
            },
            Event::WindowOpened {
                id: 1,
                app_id: "org.sankasi.files".into(),
                geometry: r(0, 0, 640, 480),
            },
            Event::WindowOpened {
                id: 2,
                app_id: "org.sankasi.mail".into(),
                geometry: r(0, 0, 640, 480),
            },
            Event::FocusChanged { id: Some(1) },
            Event::FocusChanged { id: Some(2) },
            Event::WindowClosed { id: 1 },
        ],
    )
    .unwrap();
    assert_eq!(s.model().mru(), [2]);
    assert_eq!(s.focused(), Some(2));
    assert_eq!(s.usable(), Some(r(0, 30, 1920, 1000)));
    assert_eq!(s.stats().events, 7);
}

#[test]
fn shadow_mode_answers_nothing_and_the_model_is_saved_when_it_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let mut s = Service::new(PaneModel::new(), Mode::Shadow, Some(path.clone()));
    let out = run(
        &mut s,
        &[
            hello(),
            Event::WindowOpened {
                id: 1,
                app_id: "a".into(),
                geometry: r(0, 0, 640, 480),
            },
            Event::Tick { frame: 1 },
        ],
    )
    .unwrap();
    assert!(out.is_empty(), "a shadow Pane sends no transaction");
    assert_eq!(
        s.stats().saves,
        1,
        "the open changed the model; the hello and the tick did not"
    );
    let back = load(&path).unwrap().unwrap();
    assert_eq!(&back, s.model());
}

#[test]
fn a_restarted_service_reattaches_to_the_windows_the_compositor_sends() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    {
        let mut s = Service::new(PaneModel::new(), Mode::Shadow, Some(path.clone()));
        run(
            &mut s,
            &[
                hello(),
                Event::WindowOpened {
                    id: 1,
                    app_id: "files".into(),
                    geometry: r(0, 0, 640, 480),
                },
                Event::WindowOpened {
                    id: 2,
                    app_id: "mail".into(),
                    geometry: r(0, 0, 640, 480),
                },
                Event::FocusChanged { id: Some(1) },
                Event::FocusChanged { id: Some(2) },
            ],
        )
        .unwrap();
    }
    // Pane restarts: it reads its file, the compositor reconnects and sends the windows; window 1 is gone, 3 is new
    let model = load(&path).unwrap().unwrap();
    assert_eq!(model.mru(), [2, 1]);
    let mut s = Service::new(model, Mode::Shadow, Some(path.clone()));
    run(
        &mut s,
        &[
            hello(),
            Event::Windows {
                windows: vec![live(2, "mail"), live(3, "notes")],
            },
        ],
    )
    .unwrap();
    assert_eq!(
        s.model().mru(),
        [2],
        "the window that went lost its place in the focus order"
    );
    let saved = load(&path).unwrap().unwrap();
    assert_eq!(&saved, s.model(), "the reattachment was saved");
    // and window 3, never heard of, is known now
    let report = s
        .model()
        .clone()
        .reattach(&[(2, "mail".into()), (3, "notes".into())]);
    assert_eq!(report.kept, vec![2, 3]);
}

#[test]
fn a_shadow_service_counts_whether_the_compositor_gave_the_focus_as_it_would_have() {
    let mut s = Service::new(PaneModel::new(), Mode::Shadow, None);
    run(
        &mut s,
        &[
            hello(),
            Event::Windows {
                windows: vec![live(1, "a"), live(2, "b"), live(3, "c")],
            },
            Event::FocusChanged { id: Some(1) },
            Event::FocusChanged { id: Some(2) },
            Event::FocusChanged { id: Some(3) },
            // 3 closes: Pane would give the focus to 2, the most recent; the compositor does
            Event::WindowClosed { id: 3 },
            Event::FocusChanged { id: Some(2) },
            // 2 closes: Pane would pick 1; the compositor picks nobody
            Event::WindowClosed { id: 2 },
            Event::FocusChanged { id: None },
        ],
    )
    .unwrap();
    let st = s.stats();
    assert_eq!((st.focus_agreed, st.focus_disagreed), (1, 1));
}

#[test]
fn a_minimised_window_is_not_predicted_to_take_the_focus() {
    let mut s = Service::new(PaneModel::new(), Mode::Shadow, None);
    let mut minimised = live(2, "b");
    minimised.minimized = true;
    run(
        &mut s,
        &[
            hello(),
            Event::Windows {
                windows: vec![live(1, "a"), minimised, live(3, "c")],
            },
            Event::FocusChanged { id: Some(1) },
            Event::FocusChanged { id: Some(2) },
            Event::FocusChanged { id: Some(3) },
            Event::WindowClosed { id: 3 },
            Event::FocusChanged { id: Some(1) },
        ],
    )
    .unwrap();
    assert_eq!(
        s.stats().focus_agreed,
        1,
        "window 2 is minimised, so the focus goes to 1"
    );
}

#[test]
fn a_line_that_is_not_a_message_is_counted_and_skipped_and_a_huge_one_ends_the_connection() {
    let mut s = Service::new(PaneModel::new(), Mode::Shadow, None);
    let mut input = lines(&[hello()]);
    input.extend_from_slice(b"not json\n\n{\"type\":\"nope\"}\n");
    input.extend(lines(&[Event::Tick { frame: 2 }]));
    serve(&mut s, Cursor::new(input), Vec::new()).unwrap();
    assert_eq!(s.stats().bad_lines, 2);
    assert_eq!(s.stats().events, 2, "the hello and the tick");
    let mut huge = lines(&[hello()]);
    huge.extend(vec![b'x'; MAX_LINE_BYTES + 10]);
    huge.push(b'\n');
    let e = serve(&mut s, Cursor::new(huge), Vec::new()).unwrap_err();
    assert!(matches!(e, ServeError::LineTooLong));
}

// ---- the real binary against a stand-in compositor -------------------------------------------------------------------

struct Pane(Child);

impl Drop for Pane {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn(socket: &std::path::Path, state: &std::path::Path) -> Pane {
    Pane(
        Command::new(env!("CARGO_BIN_EXE_sankasi-pane"))
            .arg("--socket")
            .arg(socket)
            .arg("--state")
            .arg(state)
            .stderr(Stdio::null())
            .spawn()
            .expect("sankasi-pane starts"),
    )
}

fn wait_for(what: &str, mut ok: impl FnMut() -> bool) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        if ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("timed out waiting for {what}");
}

fn saved(state: &std::path::Path) -> Option<PaneModel> {
    load(state).ok().flatten()
}

#[test]
fn the_binary_reconnects_and_a_restart_of_it_loses_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("pane.sock");
    let state = dir.path().join("pane").join("state.json");
    let listener = UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(false).unwrap();

    let pane = spawn(&socket, &state);
    // the compositor: accept, say hello, send the windows and a focus
    let (mut conn, _) = listener.accept().unwrap();
    let send = |c: &mut std::os::unix::net::UnixStream, events: &[Event]| {
        c.write_all(&lines(events)).unwrap()
    };
    send(
        &mut conn,
        &[
            hello(),
            Event::Windows {
                windows: vec![live(1, "files"), live(2, "mail")],
            },
            Event::FocusChanged { id: Some(1) },
            Event::FocusChanged { id: Some(2) },
        ],
    );
    wait_for("the model to be saved", || {
        saved(&state).is_some_and(|m| m.mru() == [2, 1])
    });

    // the compositor drops the connection (it restarts): Pane reconnects by itself
    drop(conn);
    let (mut conn, _) = listener.accept().unwrap();
    send(
        &mut conn,
        &[
            hello(),
            Event::Windows {
                windows: vec![live(2, "mail")],
            },
        ],
    );
    wait_for("window 1 to be dropped after the reconnect", || {
        saved(&state).is_some_and(|m| m.mru() == [2])
    });

    // Pane itself restarts: it starts from its file
    drop(pane);
    drop(conn);
    let _pane = spawn(&socket, &state);
    let (mut conn, _) = listener.accept().unwrap();
    send(
        &mut conn,
        &[
            hello(),
            Event::Windows {
                windows: vec![live(2, "mail")],
            },
        ],
    );
    // it kept window 2's place and wrote nothing new for a window it already knew
    std::thread::sleep(Duration::from_millis(300));
    let m = saved(&state).unwrap();
    assert_eq!(m.mru(), [2]);
    // a new window after the restart is recorded: the connection works end to end
    send(
        &mut conn,
        &[
            Event::WindowOpened {
                id: 5,
                app_id: "notes".into(),
                geometry: r(0, 0, 640, 480),
            },
            Event::FocusChanged { id: Some(5) },
        ],
    );
    wait_for("window 5 after the restart", || {
        saved(&state).is_some_and(|m| m.mru() == [5, 2])
    });
    let mut buf = String::new();
    conn.set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    let _ = BufReader::new(&conn).read_line(&mut buf);
    assert!(
        buf.is_empty(),
        "a shadow Pane sends the compositor nothing: {buf:?}"
    );
}

#[test]
fn replies_from_the_compositor_are_counted_and_are_not_bad_lines() {
    let mut s = Service::new(PaneModel::new(), Mode::Shadow, None);
    let mut input = lines(&[hello()]);
    input.extend(encode_line(&Reply::Applied { seq: 1 }).into_bytes());
    input.push(b'\n');
    input.extend(
        encode_line(&Reply::Rejected {
            seq: 2,
            reason: "busy".into(),
        })
        .into_bytes(),
    );
    input.push(b'\n');
    serve(&mut s, Cursor::new(input), Vec::new()).unwrap();
    let st = s.stats();
    assert_eq!((st.applied, st.rejected, st.bad_lines), (1, 1, 0));
}

#[test]
fn a_window_minimised_after_it_was_listed_is_not_predicted_to_take_the_focus() {
    let mut s = Service::new(PaneModel::new(), Mode::Shadow, None);
    run(
        &mut s,
        &[
            hello(),
            Event::Windows {
                windows: vec![live(1, "a"), live(2, "b"), live(3, "c")],
            },
            Event::FocusChanged { id: Some(1) },
            Event::FocusChanged { id: Some(2) },
            Event::FocusChanged { id: Some(3) },
            Event::WindowMinimized {
                id: 2,
                minimized: true,
            },
            Event::WindowClosed { id: 3 },
            Event::FocusChanged { id: Some(1) },
        ],
    )
    .unwrap();
    assert_eq!(s.stats().focus_agreed, 1);
}

#[test]
fn the_status_file_carries_the_agreement_counts_and_is_written_when_they_change() {
    let dir = tempfile::tempdir().unwrap();
    let status = dir.path().join("pane").join("status.json");
    let mut s = Service::new(PaneModel::new(), Mode::Shadow, None).with_status(status.clone());
    let read = |p: &std::path::Path| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    };
    run(
        &mut s,
        &[
            hello(),
            Event::Windows {
                windows: vec![live(1, "a"), live(2, "b")],
            },
            Event::FocusChanged { id: Some(1) },
            Event::FocusChanged { id: Some(2) },
            Event::WindowClosed { id: 2 },
            Event::FocusChanged { id: Some(1) },
        ],
    )
    .unwrap();
    let v = read(&status);
    assert_eq!(v["version"], 1);
    assert_eq!(v["mode"], "shadow");
    assert_eq!(v["windows"], 1);
    assert_eq!(v["stats"]["focus_agreed"], 1);
    assert_eq!(v["stats"]["focus_disagreed"], 0);
    assert_eq!(v["stats"]["events"], 6);
    // private, and no temporary file is left
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        std::fs::metadata(&status).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!status.with_file_name("status.json.tmp").exists());
}

#[test]
fn a_service_without_a_status_path_writes_none_and_replies_update_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let status = dir.path().join("status.json");
    let mut quiet = Service::new(PaneModel::new(), Mode::Shadow, None);
    run(&mut quiet, &[hello(), Event::Tick { frame: 1 }]).unwrap();
    assert!(!status.exists());
    let mut s = Service::new(PaneModel::new(), Mode::Shadow, None).with_status(status.clone());
    let mut input = lines(&[hello()]);
    input.extend(encode_line(&Reply::Applied { seq: 1 }).into_bytes());
    input.push(b'\n');
    serve(&mut s, Cursor::new(input), Vec::new()).unwrap();
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&status).unwrap()).unwrap();
    assert_eq!(v["stats"]["applied"], 1);
}

#[test]
fn the_status_is_also_written_when_a_connection_ends_and_every_hundred_events() {
    let dir = tempfile::tempdir().unwrap();
    let status = dir.path().join("status.json");
    let mut s = Service::new(PaneModel::new(), Mode::Shadow, None).with_status(status.clone());
    let mut ev = vec![hello()];
    ev.extend((1..=250).map(|f| Event::Tick { frame: f }));
    run(&mut s, &ev).unwrap();
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&status).unwrap()).unwrap();
    assert_eq!(
        v["stats"]["events"], 251,
        "the end of the connection wrote the last count"
    );
}

fn authority() -> Service {
    Service::new(PaneModel::new(), Mode::Authority, None)
}

#[test]
fn an_authority_answers_the_close_of_the_focused_window_with_a_focus_transaction() {
    let mut s = authority();
    let out = run(
        &mut s,
        &[
            hello(),
            Event::Windows {
                windows: vec![live(1, "a"), live(2, "b"), live(3, "c")],
            },
            Event::FocusChanged { id: Some(1) },
            Event::FocusChanged { id: Some(2) },
            Event::FocusChanged { id: Some(3) },
            Event::WindowClosed { id: 3 },
        ],
    )
    .unwrap();
    let line = String::from_utf8(out).unwrap();
    let txs: Vec<Transaction> = line.lines().map(|l| decode_line(l).unwrap()).collect();
    assert_eq!(txs.len(), 1);
    assert_eq!(
        txs[0].ops,
        vec![Op::Focus { id: Some(2) }],
        "the most recently focused window that is left"
    );
    assert_eq!(txs[0].frame, None);
    assert_eq!(txs[0].seq, 1);
}

#[test]
fn an_authority_sends_nothing_when_there_is_nobody_to_give_the_focus_to_or_it_was_not_the_focused_window(
) {
    let mut s = authority();
    let out = run(
        &mut s,
        &[
            hello(),
            Event::Windows {
                windows: vec![live(1, "a")],
            },
            Event::FocusChanged { id: Some(1) },
            Event::WindowClosed { id: 1 },
        ],
    )
    .unwrap();
    assert!(out.is_empty());
    let mut s = authority();
    let out = run(
        &mut s,
        &[
            hello(),
            Event::Windows {
                windows: vec![live(1, "a"), live(2, "b")],
            },
            Event::FocusChanged { id: Some(1) },
            Event::WindowClosed { id: 2 },
        ],
    )
    .unwrap();
    assert!(
        out.is_empty(),
        "a window that did not have the focus closing changes nothing"
    );
}

#[test]
fn an_authority_never_hands_the_focus_to_a_minimised_window_and_numbers_its_transactions() {
    let mut s = authority();
    let mut minimised = live(2, "b");
    minimised.minimized = true;
    let out = run(
        &mut s,
        &[
            hello(),
            Event::Windows {
                windows: vec![live(1, "a"), minimised, live(3, "c"), live(4, "d")],
            },
            Event::FocusChanged { id: Some(1) },
            Event::FocusChanged { id: Some(2) },
            Event::FocusChanged { id: Some(3) },
            Event::FocusChanged { id: Some(4) },
            Event::WindowClosed { id: 4 },
            Event::FocusChanged { id: Some(3) },
            Event::WindowClosed { id: 3 },
        ],
    )
    .unwrap();
    let txs: Vec<Transaction> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| decode_line(l).unwrap())
        .collect();
    assert_eq!(txs.iter().map(|t| t.seq).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(txs[0].ops, vec![Op::Focus { id: Some(3) }]);
    assert_eq!(
        txs[1].ops,
        vec![Op::Focus { id: Some(1) }],
        "2 is minimised"
    );
}

#[test]
fn the_gap_while_the_compositor_waits_for_the_answer_is_not_a_disagreement() {
    let mut s = authority();
    run(
        &mut s,
        &[
            hello(),
            Event::Windows {
                windows: vec![live(1, "a"), live(2, "b")],
            },
            Event::FocusChanged { id: Some(1) },
            Event::FocusChanged { id: Some(2) },
            Event::WindowClosed { id: 2 },
            // the compositor, waiting for Pane, has nobody focused
            Event::FocusChanged { id: None },
            // Pane's answer lands
            Event::FocusChanged { id: Some(1) },
        ],
    )
    .unwrap();
    let st = s.stats();
    assert_eq!((st.focus_agreed, st.focus_disagreed), (1, 0));
}

#[test]
fn a_shadow_service_still_sends_nothing_and_counts_the_gap_as_the_compositors_answer() {
    let mut s = Service::new(PaneModel::new(), Mode::Shadow, None);
    let out = run(
        &mut s,
        &[
            hello(),
            Event::Windows {
                windows: vec![live(1, "a"), live(2, "b")],
            },
            Event::FocusChanged { id: Some(1) },
            Event::FocusChanged { id: Some(2) },
            Event::WindowClosed { id: 2 },
            Event::FocusChanged { id: None },
        ],
    )
    .unwrap();
    assert!(out.is_empty());
    assert_eq!(
        s.stats().focus_disagreed,
        1,
        "in shadow mode the compositor chose nobody and Pane predicted window 1"
    );
}

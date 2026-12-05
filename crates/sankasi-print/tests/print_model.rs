//! BL2471, BL2472, BL2474: the print dialog and the print queue against a fake IPP server (the build hosts have no cupsd: this one
//! speaks real IPP/1.1 over HTTP on a loopback port or a Unix socket, the way cupsd does, and keeps printers and jobs in memory).
use sankasi_print::dialog::{Discovery, PrintDialog, PrinterStatus};
use sankasi_print::ipp::{self, Endpoint, Group, Message, Value};
use sankasi_print::queue::{self, JobState};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone)]
struct FakePrinter {
    name: String,
    location: String,
    state: i32,
    media: String,
    orientation: i32,
}

#[derive(Clone)]
struct FakeJob {
    id: i32,
    name: String,
    user: String,
    pages: i32,
    state: i32,
    printer: String,
}

#[derive(Default)]
struct Cups {
    printers: Vec<FakePrinter>,
    jobs: Vec<FakeJob>,
    next_job: i32,
    /// every operation the server was asked, by id
    seen: Vec<u16>,
    /// how long to hold every answer
    delay: Duration,
}

type Shared = Arc<Mutex<Cups>>;

fn printer(name: &str, location: &str, state: i32, media: &str, orientation: i32) -> FakePrinter {
    FakePrinter { name: name.into(), location: location.into(), state, media: media.into(), orientation }
}

fn handle(mut s: impl Read + Write, cups: &Shared, chunked: bool) {
    let mut buf = vec![];
    let mut tmp = [0u8; 8192];
    let header_end = loop {
        let n = s.read(&mut tmp).unwrap_or(0);
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let len: usize = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap())).unwrap_or(0);
    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < len {
        let n = s.read(&mut tmp).unwrap_or(0);
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    let req = Message::decode(&body).expect("a valid IPP request");
    let delay = cups.lock().unwrap().delay;
    std::thread::sleep(delay);
    let resp = answer(&req, cups);
    let out = resp.encode();
    let reply = if chunked {
        let mut r = b"HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n".to_vec();
        for part in out.chunks(40) {
            r.extend_from_slice(format!("{:x}\r\n", part.len()).as_bytes());
            r.extend_from_slice(part);
            r.extend_from_slice(b"\r\n");
        }
        r.extend_from_slice(b"0\r\n\r\n");
        r
    } else {
        let mut r = format!("HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", out.len()).into_bytes();
        r.extend_from_slice(&out);
        r
    };
    let _ = s.write_all(&reply);
}

fn op_attr(req: &Message, name: &str) -> Option<Value> {
    req.groups_of(ipp::TAG_OPERATION).next()?.get(name)?.values.first().cloned()
}

fn printer_of(req: &Message) -> String {
    op_attr(req, "printer-uri").and_then(|v| v.as_str().map(|s| s.rsplit('/').next().unwrap_or("").to_string())).unwrap_or_default()
}

fn ok(req: &Message) -> Message {
    let mut m = Message::request(0x0000, req.request_id);
    m = m.with_operation(vec![("status-message", Value::Text("successful-ok".into()))]);
    m
}

fn answer(req: &Message, cups: &Shared) -> Message {
    let mut c = cups.lock().unwrap();
    c.seen.push(req.code);
    let mut resp = ok(req);
    match req.code {
        ipp::OP_CUPS_GET_PRINTERS => {
            for p in &c.printers {
                resp.groups.push(
                    Group::new(ipp::TAG_PRINTER)
                        .with("printer-name", vec![Value::Text(p.name.clone())])
                        .with("printer-location", vec![Value::Text(p.location.clone())])
                        .with("printer-state", vec![Value::Enum(p.state)]),
                );
            }
        }
        ipp::OP_GET_PRINTER_ATTRIBUTES => {
            let name = printer_of(req);
            match c.printers.iter().find(|p| p.name == name) {
                Some(p) => resp.groups.push(
                    Group::new(ipp::TAG_PRINTER)
                        .with("media-default", vec![Value::Text(p.media.clone())])
                        .with("orientation-requested-default", vec![Value::Enum(p.orientation)])
                        .with("copies-default", vec![Value::Integer(1)])
                        .with("printer-state", vec![Value::Enum(p.state)]),
                ),
                None => resp.code = 0x0406,
            }
        }
        ipp::OP_PRINT_JOB => {
            c.next_job += 1;
            let id = c.next_job;
            let job = FakeJob {
                id,
                name: op_attr(req, "job-name").and_then(|v| v.as_str().map(String::from)).unwrap_or_default(),
                user: op_attr(req, "requesting-user-name").and_then(|v| v.as_str().map(String::from)).unwrap_or_default(),
                pages: ((req.data.len() / 1000).max(1)) as i32,
                state: 3,
                printer: printer_of(req),
            };
            c.jobs.push(job);
            resp.groups.push(Group::new(ipp::TAG_JOB).with("job-id", vec![Value::Integer(id)]).with("job-state", vec![Value::Enum(3)]));
        }
        ipp::OP_GET_JOBS => {
            let name = printer_of(req);
            for j in c.jobs.iter().filter(|j| j.printer == name && (3..=6).contains(&j.state) || j.printer == name && j.state == 8) {
                resp.groups.push(
                    Group::new(ipp::TAG_JOB)
                        .with("job-id", vec![Value::Integer(j.id)])
                        .with("job-name", vec![Value::Text(j.name.clone())])
                        .with("job-originating-user-name", vec![Value::Text(j.user.clone())])
                        .with("job-state", vec![Value::Enum(j.state)])
                        .with("job-impressions", vec![Value::Integer(j.pages)]),
                );
            }
        }
        ipp::OP_CANCEL_JOB => {
            let id = op_attr(req, "job-id").and_then(|v| v.as_int()).unwrap_or(-1);
            match c.jobs.iter_mut().find(|j| j.id == id) {
                Some(j) => j.state = 7,
                None => resp.code = 0x0406,
            }
        }
        _ => resp.code = 0x0501,
    }
    resp
}

fn serve_tcp(cups: Shared, chunked: bool) -> Endpoint {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let c = cups.clone();
            std::thread::spawn(move || handle(s, &c, chunked));
        }
    });
    Endpoint::Tcp(addr)
}

fn two_printers() -> Shared {
    Arc::new(Mutex::new(Cups {
        printers: vec![printer("Office_Laser", "Second floor, room 4", 3, "na_letter_8.5x11in", 3), printer("Studio_Photo", "Studio", 4, "iso_a4_210x297mm", 4)],
        ..Default::default()
    }))
}

#[test]
fn the_ipp_codec_round_trips_every_value_kind_and_a_multi_valued_attribute() {
    let m = Message::request(ipp::OP_CUPS_GET_PRINTERS, 7)
        .with_operation(vec![("printer-uri", Value::Text("ipp://localhost/".into())), ("requested-attributes", Value::Text("a".into())), ("requested-attributes", Value::Text("b".into())), ("job-id", Value::Integer(9))]);
    let bytes = m.encode();
    let back = Message::decode(&bytes).unwrap();
    assert_eq!(back.code, ipp::OP_CUPS_GET_PRINTERS);
    assert_eq!(back.request_id, 7);
    let g = &back.groups[0];
    assert_eq!(g.get("requested-attributes").unwrap().values, vec![Value::Text("a".into()), Value::Text("b".into())]);
    assert_eq!(g.int("job-id"), Some(9));
    assert_eq!(g.text("attributes-charset").as_deref(), Some("utf-8"));
    assert!(Message::decode(&bytes[..bytes.len() - 3]).is_err() || Message::decode(&bytes[..12]).is_err(), "a cut message is refused");
}

#[test]
fn bl2471_the_dialog_lists_both_printers_within_2s_with_name_location_and_status_and_a_selection_sets_media_and_orientation() {
    let cups = two_printers();
    let ep = serve_tcp(cups.clone(), false);
    let started = Instant::now();
    let mut d = PrintDialog::open(ep);
    assert!(started.elapsed() < Duration::from_secs(2), "opened in {:?}", started.elapsed());
    assert!(d.opened_in < Duration::from_secs(2));
    assert_eq!(d.discovery, Discovery::Ready);
    let names: Vec<&str> = d.printers.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Office_Laser", "Studio_Photo"]);
    assert_eq!(d.printers[0].location, "Second floor, room 4");
    assert_eq!(d.printers[1].location, "Studio");
    assert_eq!((d.printers[0].status, d.printers[1].status), (PrinterStatus::Idle, PrinterStatus::Processing));
    assert_eq!((d.printers[0].status.icon(), d.printers[1].status.icon()), ("printer-ok", "printer-busy"));
    // the first ready printer is chosen, and a US-letter printer defaults to Letter, portrait (orientation-requested 3)
    assert_eq!(d.selected, Some(0));
    let s = d.settings.clone().unwrap();
    assert_eq!((s.media.as_str(), s.orientation_requested), ("Letter", 3));
    assert!(d.print_enabled());
    // selecting the other one follows its own defaults: A4, landscape (4)
    d.select(1);
    let s = d.settings.clone().unwrap();
    assert_eq!((s.media.as_str(), s.orientation_requested, s.copies), ("A4", 4, 1));
    assert!(cups.lock().unwrap().seen.contains(&ipp::OP_CUPS_GET_PRINTERS));
}

#[test]
fn the_dialog_works_over_a_unix_socket_and_through_a_chunked_http_answer() {
    let cups = two_printers();
    let dir = std::env::temp_dir().join(format!("sankasi-print-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("cups.sock");
    let _ = std::fs::remove_file(&path);
    let l = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let c2 = cups.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let c = c2.clone();
            std::thread::spawn(move || handle(s, &c, false));
        }
    });
    let d = PrintDialog::open(Endpoint::Unix(path.clone()));
    assert_eq!(d.printers.len(), 2, "{:?}", d.discovery);
    let tcp = serve_tcp(cups, true);
    let d = PrintDialog::open(tcp);
    assert_eq!(d.printers.len(), 2, "a chunked answer decodes: {:?}", d.discovery);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_cups_that_answers_too_late_does_not_hold_the_dialog_past_its_budget() {
    let cups = two_printers();
    cups.lock().unwrap().delay = Duration::from_secs(4);
    let ep = serve_tcp(cups, false);
    let started = Instant::now();
    let d = PrintDialog::open(ep);
    assert!(started.elapsed() < Duration::from_millis(2600), "the dialog waited {:?}", started.elapsed());
    assert!(matches!(d.discovery, Discovery::Unavailable(_)), "{:?}", d.discovery);
    assert!(d.empty_state().is_none(), "no printers added is not the same as CUPS not answering");
    assert!(!d.print_enabled());
}

#[test]
fn bl2474_with_no_printers_the_dialog_shows_the_empty_state_and_print_is_disabled() {
    let cups = Arc::new(Mutex::new(Cups::default()));
    let ep = serve_tcp(cups, false);
    let d = PrintDialog::open(ep);
    assert_eq!(d.discovery, Discovery::Empty);
    assert!(d.printers.is_empty());
    let e = d.empty_state().expect("the empty state");
    assert_eq!((e.icon, e.heading, e.primary), ("printer", "No printers added", "Add Printer"));
    assert!(!d.print_enabled(), "Print is disabled with no printer");
    assert!(d.settings.is_none());
    // a stopped printer alone: listed, but Print stays disabled
    let cups = Arc::new(Mutex::new(Cups { printers: vec![printer("Jammed", "Hall", 5, "na_letter_8.5x11in", 3)], ..Default::default() }));
    let d = PrintDialog::open(serve_tcp(cups, false));
    assert_eq!(d.printers.len(), 1);
    assert!(d.empty_state().is_none());
    assert!(!d.print_enabled());
}

#[test]
fn bl2472_three_jobs_are_listed_with_their_fields_and_cancelling_the_middle_one_leaves_two_within_a_second() {
    let cups = two_printers();
    let ep = serve_tcp(cups.clone(), false);
    let a = queue::submit(&ep, "Office_Laser", "ada", "Quarterly report.pdf", vec![0u8; 3000]).unwrap();
    let b = queue::submit(&ep, "Office_Laser", "grace", "Invoice 114.pdf", vec![0u8; 1000]).unwrap();
    let c = queue::submit(&ep, "Office_Laser", "ada", "Slides.odp", vec![0u8; 9000]).unwrap();
    // seed the other states the queue can show
    {
        let mut s = cups.lock().unwrap();
        s.jobs.iter_mut().find(|j| j.id as u32 == a).unwrap().state = 5; // processing
        s.jobs.iter_mut().find(|j| j.id as u32 == c).unwrap().state = 4; // held
    }
    let list = queue::jobs(&ep, "Office_Laser").unwrap();
    assert_eq!(list.iter().map(|j| j.id).collect::<Vec<_>>(), [a, b, c]);
    assert_eq!((list[0].document.as_str(), list[0].owner.as_str(), list[0].pages, list[0].state), ("Quarterly report.pdf", "ada", 3, JobState::Printing));
    assert_eq!((list[1].document.as_str(), list[1].owner.as_str(), list[1].pages, list[1].state), ("Invoice 114.pdf", "grace", 1, JobState::Pending));
    assert_eq!((list[2].pages, list[2].state), (9, JobState::Held));
    assert_eq!([JobState::Pending.label(), JobState::Printing.label(), JobState::Held.label(), JobState::Error.label()], ["Pending", "Printing", "Held", "Error"]);
    // an errored job shows as Error
    cups.lock().unwrap().jobs.iter_mut().find(|j| j.id as u32 == c).unwrap().state = 8;
    assert_eq!(queue::jobs(&ep, "Office_Laser").unwrap()[2].state, JobState::Error);
    cups.lock().unwrap().jobs.iter_mut().find(|j| j.id as u32 == c).unwrap().state = 4;

    // cancel the middle one: the list shows two entries within a second, and the server confirms the cancellation
    let started = Instant::now();
    queue::cancel(&ep, "Office_Laser", b).unwrap();
    let after = queue::jobs(&ep, "Office_Laser").unwrap();
    assert!(started.elapsed() < Duration::from_secs(1), "took {:?}", started.elapsed());
    assert_eq!(after.iter().map(|j| j.id).collect::<Vec<_>>(), [a, c]);
    let s = cups.lock().unwrap();
    assert_eq!(s.jobs.iter().find(|j| j.id as u32 == b).unwrap().state, 7, "the server holds the job as canceled");
    assert!(s.seen.contains(&ipp::OP_CANCEL_JOB));
    drop(s);
    // cancelling a job that is not there is an error, not silence
    assert!(queue::cancel(&ep, "Office_Laser", 999).is_err());
}
